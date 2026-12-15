//! Recover only Chrome instances whose actual user-data-dir matches this account.
use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Recovery {
    pub debugger_address: String,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub webdriver_base: Option<String>,
}

pub fn record_path(profile: &Path) -> PathBuf {
    profile.with_extension("browser.json")
}

fn local_debugger(address: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(&format!("http://{address}")).ok()?;
    (matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        && url.port().is_some_and(|p| p > 0)
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn read_record(profile: &Path) -> Option<Recovery> {
    let path = record_path(profile);
    if std::fs::metadata(&path).ok()?.len() > 8192 {
        return None;
    }
    let record: Recovery = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    local_debugger(&record.debugger_address)?;
    if record.session_id.as_ref().is_some_and(|id| {
        id.is_empty()
            || id.len() > 200
            || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) {
        return None;
    }
    Some(record)
}

pub fn save(profile: &Path, record: &Recovery) -> Result<()> {
    anyhow::ensure!(
        local_debugger(&record.debugger_address).is_some(),
        "浏览器恢复地址必须是本机调试端口"
    );
    let path = record_path(profile);
    let temporary = path.with_extension(format!("{}.tmp", crate::model::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let result = (|| -> Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(&serde_json::to_vec(record)?)?;
        file.sync_all()?;
        std::fs::rename(&temporary, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

pub fn remove_if_session(profile: &Path, session: &str) {
    if read_record(profile).is_some_and(|record| record.session_id.as_deref() == Some(session)) {
        let _ = std::fs::remove_file(record_path(profile));
    }
}

async fn browser_socket(client: &reqwest::Client, address: &str) -> Result<Socket> {
    let base = local_debugger(address).context("invalid debugger address")?;
    let response = client
        .get(base.join("json/version")?)
        .send()
        .await?
        .error_for_status()?;
    let value: Value = response.json().await?;
    let socket_url = reqwest::Url::parse(
        value["webSocketDebuggerUrl"]
            .as_str()
            .context("missing websocket")?,
    )?;
    anyhow::ensure!(
        socket_url.scheme() == "ws"
            && matches!(
                socket_url.host_str(),
                Some("localhost" | "127.0.0.1" | "[::1]")
            )
            && socket_url.port_or_known_default() == base.port_or_known_default()
            && socket_url.username().is_empty()
            && socket_url.password().is_none()
            && socket_url.query().is_none()
            && socket_url.fragment().is_none()
            && socket_url.path().starts_with("/devtools/browser/"),
        "invalid browser websocket"
    );
    let (socket, _) = connect_async(socket_url.as_str()).await?;
    Ok(socket)
}

async fn command(socket: &mut Socket, id: u32, method: &str, params: Value) -> Result<Value> {
    socket
        .send(Message::Text(
            json!({"id":id,"method":method,"params":params})
                .to_string()
                .into(),
        ))
        .await?;
    while let Some(message) = socket.next().await {
        let message = message?;
        if let Message::Text(text) = message {
            let response: Value = serde_json::from_str(text.as_ref())?;
            if response["id"] == id {
                anyhow::ensure!(
                    response.get("error").is_none(),
                    "browser recovery command failed"
                );
                return response
                    .get("result")
                    .cloned()
                    .context("missing CDP result");
            }
        }
    }
    anyhow::bail!("browser recovery connection closed")
}

async fn profile_matches(socket: &mut Socket, profile: &Path) -> Result<bool> {
    let result = command(socket, 1, "Browser.getBrowserCommandLine", json!({})).await?;
    let expected = format!("--user-data-dir={}", profile.display());
    Ok(result
        .get("arguments")
        .and_then(Value::as_array)
        .is_some_and(|args| {
            args.iter()
                .any(|arg| arg.as_str() == Some(expected.as_str()))
        }))
}

/// Verify over CDP before attaching. A stale/reused port must never attach another account's Chrome.
async fn verify(client: &reqwest::Client, address: &str, profile: &Path) -> Result<bool> {
    let mut socket = browser_socket(client, address).await?;
    let matched = profile_matches(&mut socket, profile).await?;
    let _ = socket.close(None).await;
    Ok(matched)
}

/// A background Chrome can retain the profile lock with zero tabs; ChromeDriver cannot attach then.
pub async fn ensure_window(
    client: &reqwest::Client,
    record: &Recovery,
    profile: &Path,
) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut socket = browser_socket(client, &record.debugger_address).await?;
        anyhow::ensure!(
            profile_matches(&mut socket, profile).await?,
            "account browser changed"
        );
        let result = command(&mut socket, 2, "Target.getTargets", json!({})).await?;
        let targets = result
            .get("targetInfos")
            .and_then(Value::as_array)
            .context("missing browser targets")?;
        if !targets.iter().any(|target| target["type"] == "page") {
            let created = command(
                &mut socket,
                3,
                "Target.createTarget",
                json!({"url":"about:blank","newWindow":true}),
            )
            .await?;
            anyhow::ensure!(
                created["targetId"]
                    .as_str()
                    .is_some_and(|id| !id.is_empty()),
                "missing browser page"
            );
            tracing::info!("已为账户后台 Chrome 恢复可见窗口");
        }
        let _ = socket.close(None).await;
        Ok(())
    })
    .await
    .context("browser window recovery timed out")?
}

pub async fn verified(client: &reqwest::Client, record: &Recovery, profile: &Path) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            verify(client, &record.debugger_address, profile)
        )
        .await,
        Ok(Ok(true))
    )
}

pub async fn find(client: &reqwest::Client, profile: &Path) -> Option<Recovery> {
    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(record) = read_record(profile) {
        seen.insert(record.debugger_address.clone());
        if verified(client, &record, profile).await {
            return Some(record);
        }
    }
    if let Ok(text) = std::fs::read_to_string(profile.join("DevToolsActivePort"))
        && let Some(port) = text
            .lines()
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|p| *p > 0)
    {
        let record = Recovery {
            debugger_address: format!("127.0.0.1:{port}"),
            session_id: None,
            webdriver_base: None,
        };
        if seen.insert(record.debugger_address.clone()) && verified(client, &record, profile).await
        {
            return Some(record);
        }
    }
    // Legacy versions did not save a recovery record, and failed launches can remove DevToolsActivePort.
    // On Unix, inspect only the PID from this account's own lock, never all system processes.
    #[cfg(unix)]
    if let Some(pid) = active_profile_pid(profile).await {
        use std::process::Stdio;
        if let Ok(Ok(output)) = tokio::time::timeout(
            Duration::from_secs(1),
            tokio::process::Command::new("lsof")
                .args([
                    "-a",
                    "-p",
                    &pid.to_string(),
                    "-nP",
                    "-iTCP",
                    "-sTCP:LISTEN",
                    "-Fn",
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        {
            for line in String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|s| s.strip_prefix('n'))
                .take(4)
            {
                if local_debugger(line).is_some() {
                    candidates.push(Recovery {
                        debugger_address: line.into(),
                        session_id: None,
                        webdriver_base: None,
                    });
                }
            }
        }
    }
    for candidate in candidates {
        if seen.insert(candidate.debugger_address.clone())
            && verified(client, &candidate, profile).await
        {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
pub async fn active_profile_pid(profile: &Path) -> Option<u32> {
    use std::process::Stdio;
    let lock = std::fs::read_link(profile.join("SingletonLock")).ok()?;
    let pid = lock
        .to_str()?
        .rsplit('-')
        .next()?
        .parse::<u32>()
        .ok()
        .filter(|p| *p > 0)?;
    let output = tokio::time::timeout(
        Duration::from_secs(1),
        tokio::process::Command::new("ps")
            .args(["-ww", "-p", &pid.to_string(), "-o", "command="])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let command = String::from_utf8_lossy(&output.stdout);
    let argument = format!("--user-data-dir={}", profile.display());
    let matched = command
        .split_once(&argument)
        .is_some_and(|(_, rest)| rest.is_empty() || rest.starts_with(char::is_whitespace));
    (output.status.success() && matched).then_some(pid)
}

pub async fn occupied(profile: &Path) -> bool {
    #[cfg(unix)]
    {
        active_profile_pid(profile).await.is_some()
    }
    #[cfg(not(unix))]
    {
        let _ = profile;
        false
    }
}

#[cfg(test)]
#[path = "../../tests/unit/browser_recovery.rs"]
mod tests;
