//! Start/recover an account Chrome without ChromeDriver. No cookie access or fingerprint scripts.
use super::{
    browser_recovery,
    cdp_transport::{CdpSession, socket_url},
};
use crate::error::DependencyError;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Record {
    pid: u32,
    port: u16,
}
fn record_path(profile: &Path) -> PathBuf {
    profile.with_extension("cdp.json")
}
fn read_record(profile: &Path) -> Option<Record> {
    let path = record_path(profile);
    if std::fs::metadata(&path).ok()?.len() > 1024 {
        return None;
    }
    let record: Record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (record.pid > 0 && record.port > 0).then_some(record)
}
fn save_record(profile: &Path, record: &Record) -> Result<()> {
    use std::io::Write;
    let path = record_path(profile);
    let temporary = path.with_extension(format!("{}.tmp", crate::model::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(&serde_json::to_vec(record)?)?;
        file.sync_all()?;
        std::fs::rename(&temporary, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}
fn argument_matches(command: &str, argument: &str) -> bool {
    command.match_indices(argument).any(|(i, _)| {
        (i == 0 || command[..i].ends_with(char::is_whitespace))
            && command[i + argument.len()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace)
    })
}
fn launch_matches(command: &str, profile: &Path, port: u16) -> bool {
    // ps renders arguments with spaces. Match the full sequence emitted by this launcher,
    // including the following flags, so a profile whose path contains spaces cannot prefix-match another account.
    argument_matches(
        command,
        &format!(
            "--user-data-dir={} --remote-debugging-address=127.0.0.1 --remote-debugging-port={port}",
            profile.display()
        ),
    )
}

/// Check both the account's actual process arguments and ownership of its loopback listener.
#[cfg(unix)]
async fn owned(profile: &Path, record: &Record) -> bool {
    let check = async {
        let process = Command::new(if cfg!(target_os = "macos") { "/bin/ps" } else { "ps" })
            .args(["-ww", "-p", &record.pid.to_string(), "-o", "command="])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output()
            .await?;
        let arguments = String::from_utf8_lossy(&process.stdout);
        if !process.status.success() || !launch_matches(&arguments, profile, record.port) {
            return Ok::<bool, anyhow::Error>(false);
        }
        let listener = Command::new(if cfg!(target_os = "macos") { "/usr/sbin/lsof" } else { "lsof" })
            .args([
                "-a",
                "-p",
                &record.pid.to_string(),
                "-nP",
                &format!("-iTCP:{}", record.port),
                "-sTCP:LISTEN",
                "-Fn",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output()
            .await?;
        let rows = String::from_utf8_lossy(&listener.stdout);
        let addresses: Vec<_> = rows
            .lines()
            .filter_map(|row| row.strip_prefix('n'))
            .collect();
        Ok(listener.status.success()
            && !addresses.is_empty()
            && addresses.iter().all(|address| {
                *address == format!("127.0.0.1:{}", record.port)
                    || *address == format!("[::1]:{}", record.port)
            }))
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(2), check).await,
        Ok(Ok(true))
    )
}
#[cfg(not(unix))]
async fn owned(_profile: &Path, _record: &Record) -> bool {
    false
}

pub(super) struct AccountChrome {
    pub(super) session: CdpSession,
    pub(super) address: String,
    profile: PathBuf,
    record: Record,
}
impl AccountChrome {
    pub(super) async fn close(&self) -> Result<()> {
        if let Err(error) = self
            .session
            .command("Browser.close", serde_json::json!({}))
            .await
            && error
                .downcast_ref::<DependencyError>()
                .is_none_or(|e| e.code != "BROWSER_CLOSED")
        {
            return Err(error);
        }
        if read_record(&self.profile).as_ref() == Some(&self.record) {
            let _ = std::fs::remove_file(record_path(&self.profile));
        }
        Ok(())
    }
}

pub struct ChromeProcess {
    binary: Option<PathBuf>,
    children: Mutex<HashMap<PathBuf, Child>>,
    stopping: AtomicBool,
}
impl ChromeProcess {
    pub fn new(binary: Option<PathBuf>) -> Self {
        Self {
            binary,
            children: Mutex::new(HashMap::new()),
            stopping: AtomicBool::new(false),
        }
    }
    pub fn prevent_launches(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }
    fn available(&self) -> Result<()> {
        ensure!(
            !self.stopping.load(Ordering::SeqCst),
            "服务正在关闭，暂不打开账户浏览器"
        );
        Ok(())
    }
    fn binary(&self) -> PathBuf {
        if let Some(binary) = &self.binary {
            return binary.clone();
        }
        #[cfg(target_os = "macos")]
        {
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        }
        #[cfg(not(target_os = "macos"))]
        {
            PathBuf::from("google-chrome")
        }
    }
    async fn attach(
        client: &reqwest::Client,
        profile: &Path,
        record: &Record,
    ) -> Result<Arc<AccountChrome>> {
        ensure!(
            owned(profile, record).await,
            "account Chrome ownership could not be verified"
        );
        let response = client
            .get(format!("http://127.0.0.1:{}/json/version", record.port))
            .send()
            .await?
            .error_for_status()?;
        let value: Value = response.json().await?;
        let url = socket_url(
            value["webSocketDebuggerUrl"]
                .as_str()
                .context("missing account browser websocket")?,
            record.port,
        )?;
        ensure!(
            owned(profile, record).await,
            "account Chrome listener changed"
        );
        let session = CdpSession::connect(&url).await?;
        Ok(Arc::new(AccountChrome {
            session,
            address: format!("127.0.0.1:{}", record.port),
            profile: profile.into(),
            record: record.clone(),
        }))
    }
    pub(super) async fn connect(
        &self,
        client: &reqwest::Client,
        profile: &Path,
    ) -> Result<Arc<AccountChrome>> {
        ensure!(
            cfg!(unix),
            "当前直接CDP启动支持macOS/Linux，请在其他系统选择BROWSER_ENGINE=webdriver"
        );
        self.available()?;
        std::fs::create_dir_all(profile)?;
        let profile = std::fs::canonicalize(profile)?;
        let mut children = self.children.lock().await;
        self.available()?;
        if let Some(record) = read_record(&profile)
            && owned(&profile, &record).await
        {
            let chrome = Self::attach(client, &profile, &record).await.map_err(|_| {
                DependencyError::new(
                    "CHROME_RECOVERY_FAILED",
                    "账户Chrome仍在运行，但无法恢复控制；请关闭该账户旧窗口后重试，保留登录目录",
                )
            })?;
            self.available()?;
            tracing::info!(browser_engine="cdp",browser_version=%chrome.session.product,"已恢复账户原有Chrome，未重新导航");
            return Ok(chrome);
        }
        if browser_recovery::occupied(&profile).await
            || browser_recovery::find(client, &profile).await.is_some()
        {
            return Err(DependencyError::new("CHROME_PROFILE_IN_USE","该账户旧Chrome仍在运行。切换浏览器方式前请关闭该账户旧窗口，再重新打开；不要删除登录目录").into());
        }
        if let Some(child) = children.get_mut(&profile) {
            ensure!(
                child.try_wait()?.is_some(),
                "该账户Chrome进程仍在退出，请稍后重新打开窗口"
            );
        }
        children.remove(&profile);
        // Choose a concrete loopback port. The child PID and actual listener are verified afterwards.
        let reservation = std::net::TcpListener::bind("127.0.0.1:0")?;
        let port = reservation.local_addr()?.port();
        drop(reservation);
        self.available()?;
        let mut child = Command::new(self.binary())
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("--remote-debugging-address=127.0.0.1")
            .arg(format!("--remote-debugging-port={port}"))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "about:blank",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| {
                DependencyError::new(
                    "CHROME_START_FAILED",
                    "无法启动账户Chrome，请检查Chrome安装或CHROME_BINARY路径与执行权限",
                )
            })?;
        let record = Record {
            pid: child.id().context("missing Chrome process id")?,
            port,
        };
        // Cold first launch of the bundled macOS browser can take longer than a warm system Chrome.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            if self.available().is_err()
                || child.try_wait()?.is_some()
                || tokio::time::Instant::now() >= deadline
            {
                break;
            }
            if owned(&profile, &record).await
                && let Ok(chrome) = Self::attach(client, &profile, &record).await
            {
                if let Err(error) = self
                    .available()
                    .and_then(|()| save_record(&profile, &record))
                {
                    let _ = child.kill().await;
                    return Err(error);
                }
                children.insert(profile, child);
                tracing::info!(browser_engine="cdp",browser_version=%chrome.session.product,"已直接启动账户Chrome并连接CDP");
                return Ok(chrome);
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let _ = child.kill().await;
        Err(DependencyError::new("CHROME_START_FAILED","账户Chrome启动或归属校验未成功，请确认旧账户窗口已关闭、本机ps/lsof可用且Chrome安装正常").into())
    }
    pub async fn shutdown(&self) {
        self.prevent_launches();
        for (_, mut child) in self.children.lock().await.drain() {
            let _ = child.kill().await;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/chrome_cdp.rs"]
mod tests;
