//! Observe document navigation only. No Runtime subscriptions, response bodies or cookies.
use super::browser_log::BrowserLog;
use crate::error::DependencyError;
use anyhow::{Context, Result, ensure};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::Instrument;

pub(super) fn security_path(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let path = url.path().to_ascii_lowercase();
    (url.scheme() == "https"
        && url.host_str() == Some("www.zhipin.com")
        && path.starts_with("/web/")
        && (path == "/web/passport/zp/security.html"
            || path.contains("security-check")
            || path.contains("verify")
            || path.contains("captcha")))
    .then(|| url.path().to_owned())
}

enum Alert {
    Verification(String),
    Disconnected,
}
pub(super) struct SecurityWatch {
    alert: Arc<Mutex<Option<Alert>>>,
    task: tokio::task::JoinHandle<()>,
}
impl SecurityWatch {
    pub(super) async fn start(
        client: &reqwest::Client,
        debugger: &str,
        target_id: &str,
        log: Arc<BrowserLog>,
    ) -> Result<Self> {
        tokio::time::timeout(
            Duration::from_secs(5),
            Self::connect(client, debugger, target_id, log),
        )
        .await
        .map_err(|_| monitor_error())?
        .map_err(|_| monitor_error().into())
    }

    async fn connect(
        client: &reqwest::Client,
        debugger: &str,
        target_id: &str,
        log: Arc<BrowserLog>,
    ) -> Result<Self> {
        let base = reqwest::Url::parse(&format!("http://{debugger}"))?;
        ensure!(
            matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                && base.port().is_some()
                && base.username().is_empty()
                && base.password().is_none()
                && base.path() == "/"
                && base.query().is_none()
                && base.fragment().is_none(),
            "invalid debugger address"
        );
        let pages: Vec<Value> = client
            .get(base.join("json/list")?)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let page = pages
            .iter()
            .find(|page| page["id"].as_str() == Some(target_id) && page["type"] == "page")
            .context("account target missing")?;
        let url = reqwest::Url::parse(
            page["webSocketDebuggerUrl"]
                .as_str()
                .context("missing page socket")?,
        )?;
        ensure!(
            url.scheme() == "ws"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                && url.port_or_known_default() == base.port_or_known_default()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.path() == format!("/devtools/page/{target_id}"),
            "invalid page socket"
        );
        let (mut socket, _) = connect_async(url.as_str()).await?;
        socket
            .send(Message::Text(
                json!({"id":1,"method":"Page.enable","params":{}})
                    .to_string()
                    .into(),
            ))
            .await?;
        let mut initial = None;
        loop {
            let message = socket.next().await.context("page socket closed")??;
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(text.as_ref())?;
                navigation_log(&value, &log);
                record(&value, &mut initial);
                if value["id"] == 1 {
                    ensure!(value.get("error").is_none(), "Page.enable failed");
                    break;
                }
            }
        }
        let alert = Arc::new(Mutex::new(initial));
        let output = alert.clone();
        let task = tokio::spawn(
            async move {
                while let Some(Ok(message)) = socket.next().await {
                    if let Message::Text(text) = message {
                        let Ok(value) = serde_json::from_str::<Value>(text.as_ref()) else {
                            break;
                        };
                        navigation_log(&value, &log);
                        if let Ok(mut guard) = output.lock() {
                            record(&value, &mut guard);
                        }
                    }
                }
                if let Ok(mut guard) = output.lock()
                    && guard.is_none()
                {
                    *guard = Some(Alert::Disconnected);
                    log.page(None, Some("unavailable"), Some("unknown"));
                    tracing::warn!(
                        event = "browser_monitor",
                        step = "watch_navigation",
                        result = "disconnected",
                        error_code = "WEBDRIVER_NAVIGATION_MONITOR_FAILED",
                        "账户窗口跳转监听已断开"
                    );
                }
            }
            .instrument(tracing::Span::current()),
        );
        Ok(Self { alert, task })
    }

    pub(super) fn check(&self) -> Result<()> {
        let alert = self.alert.lock().map_err(|_| monitor_error())?;
        match alert.as_ref() {
            Some(Alert::Verification(path)) => {
                tracing::warn!(verification_path=%path, "Boss触发安全校验，暂停自动访问");
                Err(DependencyError::new("BOSS_SECURITY_VERIFICATION_REQUIRED", format!(
                    "Boss触发安全校验（{path}），自动访问已暂停；平台随后返回首页也不代表校验通过。请在管理端显示同一账户窗口，人工处理后点击检查并继续，不能仅凭此判断扫码登录失效"
                )).into())
            }
            Some(Alert::Disconnected) => Err(monitor_error().into()),
            None => Ok(()),
        }
    }
}
impl Drop for SecurityWatch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn record(value: &Value, alert: &mut Option<Alert>) {
    if alert.is_some() {
        return;
    }
    let raw = match value["method"].as_str() {
        Some("Page.frameNavigated") => value.pointer("/params/frame/url"),
        Some("Page.frameRequestedNavigation") => value.pointer("/params/url"),
        _ => None,
    };
    if let Some(path) = raw.and_then(Value::as_str).and_then(security_path) {
        *alert = Some(Alert::Verification(path));
    }
}

fn navigation_log(value: &Value, log: &BrowserLog) {
    match value["method"].as_str() {
        Some("Page.frameNavigated") if value.pointer("/params/frame/parentId").is_none() => {
            if let Some(url) = value.pointer("/params/frame/url").and_then(Value::as_str) {
                log.navigation(url, "Page.frameNavigated", true);
            }
        }
        Some("Page.frameRequestedNavigation") => {
            if let Some(url) = value.pointer("/params/url").and_then(Value::as_str)
                && reqwest::Url::parse(url)
                    .is_ok_and(|url| url.host_str() == Some("www.zhipin.com"))
            {
                log.navigation(url, "Page.frameRequestedNavigation", false);
            }
        }
        _ => {}
    }
}

fn monitor_error() -> DependencyError {
    DependencyError::new(
        "WEBDRIVER_NAVIGATION_MONITOR_FAILED",
        "账户页面跳转监听不可用，本轮停止；请重新打开该账户浏览器后再试，不会将未知页面当作正常职位继续读取",
    )
}

#[cfg(test)]
#[path = "../../tests/unit/browser_security.rs"]
mod tests;
