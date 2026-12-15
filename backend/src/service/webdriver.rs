//! Lazily manage ChromeDriver when a user opens an account browser; no work at server startup.
use crate::error::DependencyError;
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    path::PathBuf,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
};

pub struct WebDriverProcess {
    binary: Option<PathBuf>,
    child: Mutex<Option<Child>>,
    stopping: AtomicBool,
}

impl WebDriverProcess {
    pub fn new(binary: Option<PathBuf>) -> Self {
        Self {
            binary,
            child: Mutex::new(None),
            stopping: AtomicBool::new(false),
        }
    }

    pub fn prevent_launches(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub async fn ensure_running(&self, base: &str) -> Result<()> {
        let url = reqwest::Url::parse(base)?;
        ensure!(
            url.scheme() == "http"
                && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "ChromeDriver仅允许本机HTTP地址"
        );
        let port = url
            .port_or_known_default()
            .filter(|port| *port > 0)
            .ok_or_else(|| {
                DependencyError::new(
                    "WEBDRIVER_START_FAILED",
                    "本机浏览器驱动端口无效，请检查WEBDRIVER_URL",
                )
            })?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(1))
            .build()?;
        // Shared across accounts: concurrent login clicks must not spawn duplicate processes.
        let mut owned = self.child.lock().await;
        ensure!(
            !self.stopping.load(Ordering::SeqCst),
            "服务正在关闭，请稍后重新打开账户浏览器"
        );
        if let Some(child) = owned.as_mut()
            && child.try_wait()?.is_some()
        {
            *owned = None;
        }
        if ready(&client, base).await? {
            ensure!(
                !self.stopping.load(Ordering::SeqCst),
                "服务正在关闭，请稍后重新打开账户浏览器"
            );
            tracing::debug!(port, "复用本机浏览器驱动");
            return Ok(());
        }
        ensure!(
            url.path().trim_matches('/').is_empty(),
            "配置的浏览器驱动不可用；自动唤起只支持本机根路径，请检查WEBDRIVER_URL"
        );
        if let Some(child) = owned.as_mut() {
            let _ = child.kill().await;
        }
        *owned = None;
        let binary = self.resolve_binary();
        let child = Command::new(&binary).arg(format!("--port={port}"))
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true)
            .spawn().map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    DependencyError::new("WEBDRIVER_NOT_INSTALLED", "未找到浏览器驱动。请在部署时将匹配的ChromeDriver安装到backend/tools，或设置CHROMEDRIVER_BINARY；安装后在管理端点击扫码登录即可自动唤起")
                } else { DependencyError::new("WEBDRIVER_START_FAILED", "无法自动启动浏览器驱动，请检查CHROMEDRIVER_BINARY的执行权限和系统架构") }
            })?;
        *owned = Some(child);
        let deadline = Instant::now() + Duration::from_secs(10);
        let result = loop {
            if self.stopping.load(Ordering::SeqCst) {
                break Err(DependencyError::new(
                    "WEBDRIVER_START_FAILED",
                    "服务正在关闭，已取消浏览器唤起",
                )
                .into());
            }
            if owned.as_mut().expect("owned process").try_wait()?.is_some() {
                // Another local service may have won a port race; never stop that process.
                *owned = None;
                break if ready(&client, base).await? {
                    Ok(())
                } else {
                    Err(DependencyError::new(
                        "WEBDRIVER_START_FAILED",
                        "浏览器驱动启动后退出，请检查端口占用、驱动安装和系统架构",
                    )
                    .into())
                };
            }
            match ready(&client, base).await {
                Ok(true) => break Ok(()),
                Ok(false) => {}
                Err(error)
                    if error
                        .downcast_ref::<DependencyError>()
                        .is_some_and(|failure| failure.code == "WEBDRIVER_NOT_READY") => {}
                Err(error) => break Err(error),
            }
            if Instant::now() >= deadline {
                break Err(DependencyError::new(
                    "WEBDRIVER_START_TIMEOUT",
                    "自动唤起浏览器驱动超时，请检查驱动安装后重试",
                )
                .into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let result = result.and_then(|()| {
            ensure!(
                !self.stopping.load(Ordering::SeqCst),
                "服务正在关闭，已取消浏览器唤起"
            );
            Ok(())
        });
        if result.is_err()
            && let Some(mut child) = owned.take()
        {
            let _ = child.kill().await;
        }
        if result.is_ok() {
            tracing::info!(port, "已由管理端操作唤起本机浏览器驱动");
        }
        result
    }

    fn resolve_binary(&self) -> PathBuf {
        if let Some(binary) = &self.binary {
            return binary.clone();
        }
        let name = if cfg!(windows) {
            "chromedriver.exe"
        } else {
            "chromedriver"
        };
        let local = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tools")
            .join(name);
        if local.is_file() {
            local
        } else {
            PathBuf::from(name)
        }
    }

    pub async fn shutdown(&self) {
        self.prevent_launches();
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
    }
}

/// false means no listener. A live but invalid/busy service must never trigger another spawn.
async fn ready(client: &reqwest::Client, base: &str) -> Result<bool> {
    let response = match client
        .get(format!("{}/status", base.trim_end_matches('/')))
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) if error.is_connect() => return Ok(false),
        Err(_) => {
            return Err(DependencyError::new(
                "WEBDRIVER_NOT_READY",
                "本机浏览器驱动暂未响应，请稍后再次点击扫码登录",
            )
            .into());
        }
    };
    if !response.status().is_success() {
        return Err(DependencyError::new(
            "WEBDRIVER_INVALID_RESPONSE",
            "浏览器驱动端口被其他服务占用，请检查WEBDRIVER_URL；未启动新的驱动进程",
        )
        .into());
    }
    let value: Value = response.json().await.map_err(|_| {
        DependencyError::new(
            "WEBDRIVER_INVALID_RESPONSE",
            "浏览器驱动端口返回非预期内容，请检查WEBDRIVER_URL",
        )
    })?;
    match value.pointer("/value/ready").and_then(Value::as_bool) {
        Some(true) => Ok(true),
        Some(false) => Err(DependencyError::new(
            "WEBDRIVER_NOT_READY",
            "浏览器驱动正在准备，请稍后再次点击扫码登录",
        )
        .into()),
        None => Err(DependencyError::new(
            "WEBDRIVER_INVALID_RESPONSE",
            "浏览器驱动状态不符合预期，请检查WEBDRIVER_URL",
        )
        .into()),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/webdriver.rs"]
mod tests;
