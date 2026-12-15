//! Browser-scoped CDP connection. Page commands are scoped to one explicit target session.
use crate::error::DependencyError;
use anyhow::{Context, Result, ensure};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

pub(super) fn socket_url(raw: &str, port: u16) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(raw)?;
    ensure!(
        url.scheme() == "ws"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
            && url.port_or_known_default() == Some(port)
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url
                .path()
                .strip_prefix("/devtools/browser/")
                .is_some_and(|id| !id.is_empty()
                    && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
        "invalid account browser socket"
    );
    Ok(url)
}

fn closed() -> anyhow::Error {
    DependencyError::new(
        "BROWSER_CLOSED",
        "账户受控页面已关闭或连接断开，请先停止任务，再重新打开账户窗口",
    )
    .into()
}

async fn exchange(
    socket: &mut Socket,
    id: u64,
    method: &str,
    params: Value,
    session: Option<&str>,
) -> Result<Value> {
    let mut request = json!({"id":id,"method":method,"params":params});
    if let Some(session) = session {
        request["sessionId"] = json!(session);
    }
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .map_err(|_| closed())?;
    while let Some(message) = socket.next().await {
        match message.map_err(|_| closed())? {
            Message::Text(text) => {
                let value: Value = serde_json::from_str(text.as_ref()).map_err(|_| {
                    DependencyError::new(
                        "CDP_INVALID_RESPONSE",
                        "账户浏览器返回了无法解析的控制响应",
                    )
                })?;
                if value["id"] != id {
                    continue;
                }
                if let Some(error) = value.get("error") {
                    let message = error["message"].as_str().unwrap_or("").to_ascii_lowercase();
                    if [
                        "closed",
                        "not found",
                        "no session",
                        "no target",
                        "not attached",
                    ]
                    .iter()
                    .any(|s| message.contains(s))
                    {
                        return Err(closed());
                    }
                    return Err(DependencyError::new(
                        "CDP_COMMAND_FAILED",
                        "Chrome执行页面控制命令失败，请检查账户窗口及浏览器版本",
                    )
                    .into());
                }
                return value
                    .get("result")
                    .cloned()
                    .context("CDP response missing result");
            }
            Message::Close(_) => return Err(closed()),
            _ => {}
        }
    }
    Err(closed())
}

pub(super) struct CdpSession {
    socket: Mutex<Option<Socket>>,
    next_id: AtomicU64,
    target: String,
    session: String,
    pub(super) product: String,
}
impl CdpSession {
    /// Only a direct popup of this account page can receive delivery commands.
    pub(super) async fn eval_child(&self, target: &str, expression: String) -> Result<Value> {
        let action = async {
            let mut guard = self.socket.lock().await;
            let mut socket = guard.take().ok_or_else(closed)?;
            let next = || self.next_id.fetch_add(1, Ordering::Relaxed);
            let info = exchange(
                &mut socket,
                next(),
                "Target.getTargetInfo",
                json!({"targetId":target}),
                None,
            )
            .await?;
            let info = &info["targetInfo"];
            ensure!(
                info["openerId"] == self.target
                    && info["type"] == "page"
                    && info["url"]
                        .as_str()
                        .is_some_and(|s| reqwest::Url::parse(s).is_ok_and(|u| u.scheme()
                            == "https"
                            && u.host_str() == Some("www.zhipin.com"))),
                "投递弹窗不属于当前账户页面，停止操作"
            );
            let attached = exchange(
                &mut socket,
                next(),
                "Target.attachToTarget",
                json!({"targetId":target,"flatten":true}),
                None,
            )
            .await?;
            let session = attached["sessionId"]
                .as_str()
                .context("未获得投递弹窗会话")?;
            let result=exchange(&mut socket,next(),"Runtime.evaluate",json!({"expression":expression,"returnByValue":true,"awaitPromise":true,"timeout":10000}),Some(session)).await?;
            exchange(
                &mut socket,
                next(),
                "Target.detachFromTarget",
                json!({"sessionId":session}),
                None,
            )
            .await?;
            *guard = Some(socket);
            Ok(result)
        };
        tokio::time::timeout(std::time::Duration::from_secs(15), action)
            .await
            .context("投递弹窗操作超时")?
    }
    pub(super) async fn connect(url: &reqwest::Url) -> Result<Self> {
        tokio::time::timeout(std::time::Duration::from_secs(8), Self::connect_inner(url))
            .await
            .map_err(|_| {
                DependencyError::new(
                    "CDP_CONNECT_TIMEOUT",
                    "连接账户Chrome超时，请检查该账户窗口",
                )
            })?
    }
    async fn connect_inner(url: &reqwest::Url) -> Result<Self> {
        let (mut socket, _) = connect_async(url.as_str()).await.map_err(|_| closed())?;
        let version = exchange(&mut socket, 1, "Browser.getVersion", json!({}), None).await?;
        let product = version["product"]
            .as_str()
            .filter(|s| {
                s.len() < 80
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "/.-".contains(c))
            })
            .context("missing browser version")?
            .to_owned();
        let targets = exchange(&mut socket, 2, "Target.getTargets", json!({}), None).await?;
        let targets = targets["targetInfos"]
            .as_array()
            .context("missing browser pages")?;
        let usable = |t: &&Value| {
            t["type"] == "page"
                && t["url"].as_str().is_some_and(|raw| {
                    raw == "about:blank"
                        || reqwest::Url::parse(raw).is_ok_and(|u| {
                            u.scheme() == "https" && u.host_str() == Some("www.zhipin.com")
                        })
                })
        };
        let target = if let Some(target) = targets
            .iter()
            .filter(usable)
            .find(|t| t["url"].as_str() != Some("about:blank"))
            .or_else(|| targets.iter().find(usable))
        {
            target["targetId"]
                .as_str()
                .context("missing account page target")?
                .to_owned()
        } else {
            exchange(
                &mut socket,
                3,
                "Target.createTarget",
                json!({"url":"about:blank","newWindow":true}),
                None,
            )
            .await?["targetId"]
                .as_str()
                .context("missing new account page")?
                .to_owned()
        };
        ensure!(!target.is_empty(), "empty account target");
        let attached = exchange(
            &mut socket,
            4,
            "Target.attachToTarget",
            json!({"targetId":target,"flatten":true}),
            None,
        )
        .await?;
        let session = attached["sessionId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .context("missing account page session")?
            .to_owned();
        Ok(Self {
            socket: Mutex::new(Some(socket)),
            next_id: AtomicU64::new(5),
            target,
            session,
            product,
        })
    }
    pub(super) async fn command(&self, method: &str, mut params: Value) -> Result<Value> {
        let browser_command = method.starts_with("Browser.") || method.starts_with("Target.");
        if matches!(
            method,
            "Browser.getWindowForTarget" | "Target.getTargetInfo"
        ) {
            params["targetId"] = json!(self.target);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let action = async {
            let mut guard = self.socket.lock().await;
            let mut socket = guard.take().ok_or_else(closed)?;
            let result = exchange(
                &mut socket,
                id,
                method,
                params,
                (!browser_command).then_some(self.session.as_str()),
            )
            .await;
            // Errors and cancellation discard this connection. Recovery must attest ownership again.
            if result.is_ok() {
                *guard = Some(socket);
            }
            result
        };
        tokio::time::timeout(std::time::Duration::from_secs(15), action)
            .await
            .map_err(|_| {
                DependencyError::new(
                    "CDP_TIMEOUT",
                    "账户浏览器操作超时，连接已停止使用；请检查窗口后重试",
                )
            })?
    }
}

#[cfg(test)]
#[path = "../../tests/unit/cdp_transport.rs"]
mod tests;
