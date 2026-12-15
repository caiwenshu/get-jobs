//! Boss登录和只读采集适配器；发送动作仅由独立boss_delivery模块调用。
use super::{
    boss_salary,
    browser_log::BrowserLog,
    browser_recovery::{self, Recovery},
    browser_security::SecurityWatch,
    configuration, filtering, persistence, salary,
};
use crate::{AppState, error::DependencyError, model::*};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Driver {
    client: reqwest::Client,
    control: BrowserControl,
    profile: PathBuf,
    debugger_address: Option<String>,
    log: Arc<BrowserLog>,
}
#[derive(Clone)]
enum BrowserControl {
    WebDriver { base: String, session: String },
    Cdp(Arc<super::chrome_cdp::AccountChrome>),
}
impl Driver {
    pub(super) async fn delivery_eval(
        &self,
        target: Option<&str>,
        script: &str,
        args: Value,
    ) -> Result<Value> {
        let Some(target) = target else {
            return self.eval(script, args).await;
        };
        let BrowserControl::Cdp(chrome) = &self.control else {
            anyhow::bail!(
                "ChromeDriver模式暂不支持投递新弹窗，请改用原生Chrome模式；本次需人工核验，不会重发"
            );
        };
        let response = chrome
            .session
            .eval_child(
                target,
                format!("(function(){{{script}\n}}).apply(null,{args})"),
            )
            .await?;
        ensure!(
            response.get("exceptionDetails").is_none(),
            "投递弹窗脚本执行失败，结果需人工核验"
        );
        Ok(response["result"]["value"].clone())
    }
    async fn connect_cdp(
        process: &super::chrome_cdp::ChromeProcess,
        profile: &Path,
    ) -> Result<Self> {
        let log = Arc::new(BrowserLog::default());
        log.step(
            "connect_browser",
            "直接启动或恢复账户Chrome",
            "browser_connected",
            None,
        )
        .run(async {
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(2))
                .build()?;
            let chrome = process.connect(&client, profile).await?;
            Ok(Self {
                client,
                debugger_address: Some(chrome.address.clone()),
                control: BrowserControl::Cdp(chrome),
                profile: std::fs::canonicalize(profile)?,
                log: log.clone(),
            })
        })
        .await
    }
    pub(super) fn diagnostics(&self) -> Arc<BrowserLog> {
        self.log.clone()
    }
    pub async fn connect(base: &str, profile: &Path) -> Result<Self> {
        let log = Arc::new(BrowserLog::default());
        log.step(
            "connect_browser",
            "恢复或创建账户窗口",
            "browser_connected",
            None,
        )
        .run(Self::connect_inner(base, profile, log.clone()))
        .await
    }
    async fn connect_inner(base: &str, profile: &Path, log: Arc<BrowserLog>) -> Result<Self> {
        let url = reqwest::Url::parse(base)?;
        ensure!(
            url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "ChromeDriver 仅允许本机 HTTP 地址"
        );
        std::fs::create_dir_all(profile)?;
        let profile = std::fs::canonicalize(profile)?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(45))
            .build()?;
        let base = base.trim_end_matches('/');
        let recovery = browser_recovery::find(&client, &profile).await;
        if let Some(record) = &recovery
            && record.webdriver_base.as_deref() == Some(base)
            && let Some(session) = &record.session_id
        {
            let driver = Self {
                client: client.clone(),
                control: BrowserControl::WebDriver {
                    base: base.into(),
                    session: session.clone(),
                },
                profile: profile.clone(),
                debugger_address: Some(record.debugger_address.clone()),
                log: log.clone(),
            };
            if driver
                .command("timeouts", json!({"pageLoad":30000,"script":10000}))
                .await
                .is_ok()
            {
                let healthy = async {
                    driver.cdp("Runtime.disable", json!({})).await?;
                    driver.cdp("Page.getFrameTree", json!({})).await?;
                    Ok::<(), anyhow::Error>(())
                }
                .await;
                match healthy {
                    Ok(()) => {
                        tracing::info!("已恢复账户原有浏览器会话");
                        return Ok(driver);
                    }
                    Err(error) if browser_closed(&error) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        let options = if let Some(record) = &recovery {
            browser_recovery::ensure_window(&client, record, &profile).await.map_err(|_| DependencyError::new("WEBDRIVER_RECOVERY_FAILED", "无法恢复该账户旧浏览器窗口。请关闭该账户旧 Chrome 后重新点击扫码登录；不要删除登录目录"))?;
            json!({"debuggerAddress":record.debugger_address})
        } else {
            if browser_recovery::occupied(&profile).await {
                return Err(DependencyError::new("WEBDRIVER_PROFILE_IN_USE", "该账户旧浏览器仍在运行，但暂时无法恢复控制。请关闭该账户旧窗口后重新点击扫码登录；不要删除登录目录").into());
            }
            json!({"args":[format!("--user-data-dir={}",profile.display()),"--remote-debugging-port=0","--no-first-run","--no-default-browser-check"]})
        };
        let response=client.post(format!("{base}/session")).json(&json!({"capabilities":{"alwaysMatch":{"browserName":"chrome","goog:chromeOptions":options}}})).send().await.map_err(|error| transport_error(error, base))?;
        let status = response.status();
        let value = response_json(response).await?;
        if !status.is_success() || value.pointer("/value/error").is_some() {
            return Err(session_error(&value).into());
        }
        let session = value
            .pointer("/value/sessionId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                DependencyError::new(
                    "WEBDRIVER_INVALID_RESPONSE",
                    "ChromeDriver 未返回有效会话，请检查驱动地址和版本",
                )
            })?
            .to_string();
        let debugger_address = value
            .pointer("/value/capabilities/goog:chromeOptions/debuggerAddress")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                recovery
                    .as_ref()
                    .map(|record| record.debugger_address.clone())
            });
        let driver = Self {
            client,
            control: BrowserControl::WebDriver {
                base: base.into(),
                session: session.clone(),
            },
            profile,
            debugger_address: debugger_address.clone(),
            log,
        };
        driver
            .command("timeouts", json!({"pageLoad":30000,"script":10000}))
            .await?;
        // Keep lifecycle management in ChromeDriver, but do not subscribe to Runtime events.
        // Standard execute/sync depends on those events, so all page reads below use CDP instead.
        driver.cdp("Runtime.disable", json!({})).await?;
        if let Some(debugger_address) = debugger_address {
            let record = Recovery {
                debugger_address,
                session_id: Some(session),
                webdriver_base: Some(base.into()),
            };
            if browser_recovery::save(&driver.profile, &record).is_err() {
                tracing::warn!("浏览器已连接，但本机恢复信息未能保存，请检查数据目录写入权限");
            }
        }
        if recovery.is_some() {
            tracing::info!("已接管该账户遗留的浏览器窗口，保留登录数据");
        }
        Ok(driver)
    }
    async fn command(&self, endpoint: &str, body: Value) -> Result<Value> {
        let operation = body
            .get("cmd")
            .and_then(Value::as_str)
            .unwrap_or(endpoint)
            .to_owned();
        self.log
            .poll("webdriver_command", operation, "command_ok")
            .run(self.execute_command(endpoint, body))
            .await
    }
    async fn execute_command(&self, endpoint: &str, body: Value) -> Result<Value> {
        let BrowserControl::WebDriver { base, session } = &self.control else {
            anyhow::bail!("当前账户使用直接CDP，不支持WebDriver命令");
        };
        let response = self
            .client
            .post(format!("{}/session/{}/{}", base, session, endpoint))
            .json(&body)
            .send()
            .await
            .map_err(|error| transport_error(error, base))?;
        let status = response.status();
        let value = response_json(response).await?;
        if !status.is_success() || value.pointer("/value/error").is_some() {
            let disconnected = value
                .pointer("/value/message")
                .and_then(Value::as_str)
                .is_some_and(|m| {
                    m.contains("not connected to DevTools")
                        || m.contains("target window already closed")
                });
            let upstream = if disconnected {
                Some("disconnected")
            } else {
                value.pointer("/value/error").and_then(Value::as_str)
            };
            let (code, message) = match upstream {
                Some("invalid session id" | "no such window" | "disconnected") => (
                    "WEBDRIVER_BROWSER_CLOSED",
                    "账户浏览器已关闭或断开，请重新点击扫码登录",
                ),
                Some("timeout") => (
                    "WEBDRIVER_TIMEOUT",
                    "浏览器操作超时，请检查 Chrome 中的 Boss 页面和网络后重试",
                ),
                _ => (
                    "WEBDRIVER_COMMAND_FAILED",
                    "ChromeDriver 执行浏览器操作失败，请检查账户浏览器及驱动版本",
                ),
            };
            if code == "WEBDRIVER_BROWSER_CLOSED" {
                self.log
                    .page(None, Some("unavailable"), Some("browser_closed"));
            }
            return Err(DependencyError::new(code, message).into());
        }
        Ok(value["value"].clone())
    }
    pub async fn navigate(&self, url: &str) -> Result<()> {
        self.log
            .step(
                "navigate",
                "导航并等待新页面文档",
                "document_ready",
                Some(url),
            )
            .run(self.navigate_inner(url))
            .await
    }
    async fn navigate_inner(&self, url: &str) -> Result<()> {
        let u = reqwest::Url::parse(url)?;
        ensure!(
            u.scheme() == "https"
                && u.host_str() == Some("www.zhipin.com")
                && u.username().is_empty()
                && u.password().is_none(),
            "浏览器仅允许导航 Boss 页面"
        );
        let previous = self.cdp("Page.getFrameTree", json!({})).await?;
        let navigation = self.cdp("Page.navigate", json!({"url":url})).await?;
        if navigation["frameId"].as_str().is_none_or(str::is_empty)
            || previous["frameTree"]["frame"]["loaderId"]
                .as_str()
                .is_none()
        {
            return Err(DependencyError::new(
                "WEBDRIVER_INVALID_RESPONSE",
                "浏览器未返回有效页面导航信息，请检查驱动版本",
            )
            .into());
        }
        if navigation.get("errorText").is_some() || navigation["isDownload"] == true {
            return Err(DependencyError::new(
                "WEBDRIVER_NAVIGATION_FAILED",
                "Boss 页面导航失败，请检查账户浏览器和网络",
            )
            .into());
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let tree = self.cdp("Page.getFrameTree", json!({})).await?;
            let frame = &tree["frameTree"]["frame"];
            // Await a new document, including redirects. Never read the previous job's DOM.
            let committed = navigation.get("loaderId").is_none()
                || frame["loaderId"] != previous["frameTree"]["frame"]["loaderId"];
            if committed && frame["id"] == navigation["frameId"] {
                let ready = self.eval("return document.readyState", json!([])).await?;
                self.log.page(frame["url"].as_str(), ready.as_str(), None);
                if matches!(ready.as_str(), Some("interactive" | "complete")) {
                    return Ok(());
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(DependencyError::new(
                    "WEBDRIVER_TIMEOUT",
                    "等待 Boss 页面加载超时，请检查账户浏览器和网络",
                )
                .into());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    pub async fn open_login(&self) -> Result<()> {
        self.log
            .step(
                "open_login",
                "打开账户登录入口并确认页面稳定",
                "boss_login_page_or_logged_in",
                Some("https://www.zhipin.com/web/user/"),
            )
            .run(self.open_login_inner())
            .await
    }
    async fn open_login_inner(&self) -> Result<()> {
        if !self.login_page_open().await.unwrap_or(false) {
            self.navigate("https://www.zhipin.com/web/user/").await?;
        }
        self.focus().await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let actual = self.eval("return location.href", json!([])).await?;
            self.log.page(actual.as_str(), None, None);
            if actual.as_str() == Some("about:blank") {
                return Err(page_blank_error().into());
            }
            if !actual
                .as_str()
                .and_then(|url| reqwest::Url::parse(url).ok())
                .is_some_and(|url| {
                    url.scheme() == "https" && url.host_str() == Some("www.zhipin.com")
                })
            {
                return Err(DependencyError::new(
                    "WEBDRIVER_NAVIGATION_FAILED",
                    "账户窗口未停留在 Boss 页面，请检查浏览器和网络后重新打开",
                )
                .into());
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    pub async fn login_page_open(&self) -> Result<bool> {
        let value = self.eval("return location.href", json!([])).await?;
        Ok(value
            .as_str()
            .and_then(|v| reqwest::Url::parse(v).ok())
            .is_some_and(|u| {
                u.scheme() == "https"
                    && u.host_str() == Some("www.zhipin.com")
                    && u.path().starts_with("/web/user")
            }))
    }
    pub async fn focus(&self) -> Result<()> {
        self.log
            .step("focus_window", "恢复并置前账户窗口", "window_visible", None)
            .run(self.focus_inner())
            .await
    }
    async fn focus_inner(&self) -> Result<()> {
        let window = self.cdp("Browser.getWindowForTarget", json!({})).await?;
        if window["bounds"]["windowState"] == "minimized" {
            self.cdp(
                "Browser.setWindowBounds",
                json!({"windowId":window["windowId"],"bounds":{"windowState":"normal"}}),
            )
            .await?;
        }
        self.cdp("Page.bringToFront", json!({})).await?;
        Ok(())
    }
    pub async fn close_window(&self) -> Result<()> {
        self.log
            .step(
                "close_window",
                "关闭账户窗口并保留登录目录",
                "browser_closed",
                None,
            )
            .run(self.close_window_inner())
            .await
    }
    async fn close_window_inner(&self) -> Result<()> {
        let result = self.cdp("Browser.close", json!({})).await;
        if let Err(error) = result
            && !browser_closed(&error)
        {
            return Err(error);
        }
        let _ = self.close().await;
        if let BrowserControl::WebDriver { session, .. } = &self.control {
            browser_recovery::remove_if_session(&self.profile, session);
        }
        self.log.page(None, Some("closed"), Some("browser_closed"));
        Ok(())
    }
    pub async fn close(&self) -> Result<()> {
        self.log
            .step(
                "close_session",
                "结束账户浏览器会话",
                "browser_closed",
                None,
            )
            .run(self.close_inner())
            .await
    }
    async fn close_inner(&self) -> Result<()> {
        let BrowserControl::WebDriver { base, session } = &self.control else {
            if let BrowserControl::Cdp(chrome) = &self.control {
                chrome.close().await?;
            }
            self.log.page(None, Some("closed"), Some("browser_closed"));
            return Ok(());
        };
        self.client
            .delete(format!("{}/session/{}", base, session))
            .timeout(Duration::from_secs(3))
            .send()
            .await?
            .error_for_status()?;
        browser_recovery::remove_if_session(&self.profile, session);
        self.log.page(None, Some("closed"), Some("browser_closed"));
        Ok(())
    }
    pub(super) async fn eval(&self, script: &str, args: Value) -> Result<Value> {
        ensure!(args.is_array(), "浏览器脚本参数必须是数组");
        let response = self
            .cdp(
                "Runtime.evaluate",
                json!({
                    "expression":format!("(function(){{{script}\n}}).apply(null,{args})"),
                    "returnByValue":true,"awaitPromise":true,"timeout":10000
                }),
            )
            .await?;
        if response.get("exceptionDetails").is_some()
            || response["result"].get("unserializableValue").is_some()
        {
            return Err(DependencyError::new(
                "WEBDRIVER_SCRIPT_FAILED",
                "Boss 页面读取失败，请检查页面是否正常加载；未继续采集",
            )
            .into());
        }
        let value = response["result"]["value"].clone();
        if script.trim() == "return location.href" {
            self.log.page(value.as_str(), None, None);
        }
        Ok(value)
    }
    pub(super) async fn cdp(&self, method: &str, params: Value) -> Result<Value> {
        let result = match &self.control {
            BrowserControl::WebDriver { .. } => {
                self.command("goog/cdp/execute", json!({"cmd":method,"params":params}))
                    .await
            }
            BrowserControl::Cdp(chrome) => {
                self.log
                    .poll("browser_command", method, "command_ok")
                    .run(chrome.session.command(method, params))
                    .await
            }
        };
        if result.as_ref().is_err_and(browser_closed) {
            self.log
                .page(None, Some("unavailable"), Some("browser_closed"));
        }
        let value = result?;
        if method == "Page.getFrameTree" {
            self.log.page(
                value
                    .pointer("/frameTree/frame/url")
                    .and_then(Value::as_str),
                None,
                None,
            );
        }
        Ok(value)
    }
    async fn watch_security(&self) -> Result<SecurityWatch> {
        self.log
            .step(
                "watch_navigation",
                "监听当前账户窗口跳转",
                "navigation_monitor_ready",
                None,
            )
            .run(self.watch_security_inner())
            .await
    }
    async fn watch_security_inner(&self) -> Result<SecurityWatch> {
        let debugger = self.debugger_address.as_deref().ok_or_else(||
            DependencyError::new("WEBDRIVER_NAVIGATION_MONITOR_FAILED", "ChromeDriver未提供账户调试地址，无法确认安全跳转；请检查驱动版本后重新打开账户窗口"))?;
        let target = self.cdp("Target.getTargetInfo", json!({})).await?;
        let target_id = target["targetInfo"]["targetId"]
            .as_str()
            .context("浏览器未返回当前账户页面标识")?;
        SecurityWatch::start(&self.client, debugger, target_id, self.log.clone()).await
    }
    pub async fn status(&self) -> Result<String> {
        self.log
            .poll("check_login", "读取当前页面和登录状态", "login_state_known")
            .run(self.status_inner())
            .await
    }
    async fn status_inner(&self) -> Result<String> {
        let script = format!(
            "const login_state=(function(){{{LOGIN_STATUS}}})(); return {{url:location.href,ready_state:document.readyState,login_state}};"
        );
        let value = self.eval(&script, json!([])).await?;
        let state = value.get("login_state").unwrap_or(&value);
        self.log.page(
            value["url"].as_str(),
            value["ready_state"].as_str(),
            state.as_str(),
        );
        if state.as_str() == Some("page_blank") {
            return Err(page_blank_error().into());
        }
        Ok(state.as_str().unwrap_or("login_required").into())
    }
}

/// Called only by explicit login/collection actions, after validating the account.
/// A missing in-memory session says nothing about the persisted profile's login state.
#[tracing::instrument(name = "account_browser", skip_all, fields(account_id))]
pub(super) async fn prepare_account_browser(
    state: &AppState,
    account_id: &str,
    slot: &mut Option<Driver>,
) -> Result<String> {
    ensure!(
        !state.shutdown.is_cancelled(),
        "服务正在关闭，请稍后重新打开账户浏览器"
    );
    let current = if let Some(driver) = slot.as_ref() {
        match restorable_status(driver).await {
            Ok(status) => Some(status),
            Err(error)
                if browser_closed(&error)
                    || error
                        .downcast_ref::<DependencyError>()
                        .is_some_and(|e| e.code == "WEBDRIVER_UNAVAILABLE") =>
            {
                // Do not close surviving windows when only the controlled tab/driver was lost.
                *slot = None;
                None
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    if slot.is_none() {
        if state.browser_engine == crate::config::BrowserEngine::WebDriver {
            Arc::new(BrowserLog::default())
                .step(
                    "ensure_webdriver",
                    "检查并按需启动ChromeDriver",
                    "webdriver_ready",
                    None,
                )
                .run(state.ensure_webdriver())
                .await?;
        }
        ensure!(
            !state.shutdown.is_cancelled(),
            "服务正在关闭，请稍后重新打开账户浏览器"
        );
        let profile = state.data_dir.join("browsers").join(account_id);
        *slot = Some(match state.browser_engine {
            crate::config::BrowserEngine::WebDriver => {
                Driver::connect(&state.webdriver_url, &profile).await?
            }
            crate::config::BrowserEngine::Cdp => {
                Driver::connect_cdp(&state.chrome_process, &profile).await?
            }
        });
    }
    let driver = slot.as_ref().context("账户浏览器未能恢复")?;
    let status = match current {
        Some(status) => status,
        None => restorable_status(driver).await?,
    };
    if matches!(status.as_str(), "logged_in" | "verification") {
        driver.focus().await?;
        return Ok(status);
    }
    // A reopened Chrome starts at about:blank. Load Boss to verify its saved login cookies.
    // This is a single explicit navigation, never a refresh/re-login loop.
    driver.open_login().await?;
    driver.status().await
}

async fn restorable_status(driver: &Driver) -> Result<String> {
    match driver.status().await {
        Err(error)
            if error
                .downcast_ref::<DependencyError>()
                .is_some_and(|e| e.code == "WEBDRIVER_PAGE_BLANK") =>
        {
            Ok("page_blank".into())
        }
        result => result,
    }
}

pub fn browser_closed(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<DependencyError>()
        .is_some_and(|e| matches!(e.code, "WEBDRIVER_BROWSER_CLOSED" | "BROWSER_CLOSED"))
}

fn page_blank_error() -> DependencyError {
    DependencyError::new(
        "WEBDRIVER_PAGE_BLANK",
        "Boss 页面已退回空白页，当前无法登录或采集，请重新打开账户浏览器；不会循环刷新",
    )
}

fn transport_error(error: reqwest::Error, base: &str) -> DependencyError {
    let (code, message) = if error.is_connect() {
        (
            "WEBDRIVER_UNAVAILABLE",
            format!(
                "本机浏览器驱动连接中断（{base}）。请回到账户配置页再次点击扫码登录，后端会自动检查并唤起驱动。"
            ),
        )
    } else if error.is_timeout() {
        (
            "WEBDRIVER_TIMEOUT",
            "等待 ChromeDriver 响应超时，请检查 Chrome 是否正常启动以及驱动版本是否匹配".into(),
        )
    } else {
        (
            "WEBDRIVER_UNAVAILABLE",
            "与本机 ChromeDriver 通信失败，请检查驱动地址及运行状态".into(),
        )
    };
    DependencyError::new(code, message).caused_by(error)
}

async fn response_json(response: reqwest::Response) -> Result<Value> {
    response.json().await.map_err(|error| {
        DependencyError::new(
            "WEBDRIVER_INVALID_RESPONSE",
            "ChromeDriver 返回的内容不是有效 JSON，请确认 WEBDRIVER_URL 指向 ChromeDriver 服务",
        )
        .caused_by(error)
        .into()
    })
}

fn session_error(value: &Value) -> DependencyError {
    // Inspect known phrases locally; never return the upstream message, paths or stacktrace.
    let message = value
        .pointer("/value/message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let (code, message) = if message.contains("only supports chrome version")
        || message.contains("current browser version is")
    {
        (
            "WEBDRIVER_VERSION_MISMATCH",
            "ChromeDriver 与 Chrome 版本不匹配，请安装与本机 Chrome 匹配的驱动后重启 ChromeDriver",
        )
    } else if message.contains("user data directory is already in use")
        || message.contains("profile appears to be in use")
    {
        (
            "WEBDRIVER_PROFILE_IN_USE",
            "当前账户的 Chrome 数据目录正被其他浏览器占用，请先关闭该账户旧窗口后重试；不要删除登录数据",
        )
    } else if message.contains("cannot find chrome binary") || message.contains("no chrome binary")
    {
        (
            "WEBDRIVER_CHROME_MISSING",
            "ChromeDriver 未找到 Chrome，请先安装 Google Chrome",
        )
    } else if message.contains("chrome instance exited") || message.contains("devtoolsactiveport") {
        (
            "WEBDRIVER_CHROME_EXITED",
            "Chrome 启动后退出。请检查账户旧窗口是否仍打开、Chrome 是否可正常运行；不要删除登录目录",
        )
    } else {
        (
            "WEBDRIVER_SESSION_FAILED",
            "ChromeDriver 无法启动账户浏览器，请检查 Chrome 安装、驱动版本及账户目录是否被占用",
        )
    };
    DependencyError::new(code, message)
}

pub(super) async fn pause(c: &BossConfig, cancel: &CancellationToken) -> Result<()> {
    let seconds = rand::random_range(c.delay_min_seconds..=c.delay_max_seconds);
    tokio::select! { _=cancel.cancelled()=>anyhow::bail!("任务已取消"), _=tokio::time::sleep(Duration::from_secs(seconds))=>Ok(()) }
}
fn check_cancel(cancel: &CancellationToken) -> Result<()> {
    ensure!(!cancel.is_cancelled(), "任务已取消");
    Ok(())
}
#[derive(Clone, serde::Deserialize)]
struct Card {
    url: Option<String>,
    index: usize,
    #[serde(default)]
    inline: bool,
}
const LOGIN_STATUS: &str = r#"
if(location.href==='about:blank') return 'page_blank';
if (location.pathname.startsWith('/web/') && /verify|security-check|captcha|\/web\/passport\/zp\/security\.html/.test(location.pathname)) return 'verification';
if (document.querySelector('li.nav-figure,.nav-figure .label-text,.user-nav .user-name')) return 'logged_in';
return 'login_required';
"#;
const CARDS: &str = r#"
const cards=[...document.querySelectorAll('ul.rec-job-list li.job-card-box, .job-list-box .job-card-wrapper, .job-card-box')];
if (cards.length) return cards.map((e,index)=>({index,inline:e.matches('li.job-card-box'),url:e.querySelector('a[href*="/job_detail/"]')?.href||null}));
return [...document.querySelectorAll('.job-list-box a[href*="/job_detail/"],.rec-job-list a[href*="/job_detail/"]')].map((a,index)=>({index,url:a.href,inline:false}));
"#;
const CLICK_CARD: &str = r#"
const cards=[...document.querySelectorAll('ul.rec-job-list li.job-card-box, .job-list-box .job-card-wrapper, .job-card-box')];
const card=cards[arguments[0]]; if(!card) return false;
card.scrollIntoView({block:'center'});
const target=card.querySelector('.job-card-body,.job-title')||card;
target.click(); return true;
"#;
const SALARY_OPTIONS: &str = r#"
// Only read the current page's salary dictionary, not the store or request contents as a whole.
if(location.origin!=='https://www.zhipin.com'||!/^\/web\/geek\/jobs?\/?$/.test(location.pathname))return {options:[],source:'wrong_page'};
for(const node of document.querySelectorAll('#app,.c-filter-condition')){
 const vm=node.__vue__;
 const list=vm?.$store?.state?.jobRecommend?.allConditions?.salaryList||vm?.salaryList;
 if(Array.isArray(list)&&list.length&&list.length<=32){
  return {source:'page_salary_list',options:list.map(row=>({code:typeof row.code==='number'||typeof row.code==='string'?String(row.code):'',name:typeof row.name==='string'?row.name:''}))};
 }
}
return {options:[],source:'missing'};
"#;
const EMPTY_SEARCH: &str = r#"
if(location.origin!=='https://www.zhipin.com'||!/^\/web\/geek\/jobs?\/?$/.test(location.pathname))return false;
const vm=document.querySelector('.page-jobs-main')?.__vue__;
if(vm?.$options?.name!=='PageJobs'||vm.loading!==false||!Array.isArray(vm.jobList)||vm.jobList.length!==0||typeof vm.currentLid!=='string'||!vm.currentLid||vm.hasMore!==false)return false;
const params=new URL(location.href).searchParams;
return ['query','city','salary'].every(key=>String(vm.formData?.[key]||'')===(params.get(key)||''));
"#;
const DETAIL: &str = r#"
const visible=e=>!!(e.getClientRects().length&&getComputedStyle(e).visibility!=='hidden'&&!e.closest('[hidden],[aria-hidden="true"]'));
const textIn=(root,s)=>[...(root?.querySelectorAll(s)||[])].filter(visible).map(e=>(e.innerText||e.textContent||'').trim()).find(Boolean)||'';
const text=s=>textIn(document,s);
const body=document.body.innerText;
const inline=/^\/web\/geek\/jobs?\/?$/.test(location.pathname);
const panels=[...document.querySelectorAll('.job-detail-container,.job-detail-box')].filter(visible);
const panel=panels.find(e=>e.matches('.job-detail-container'))||panels[0]||null;
const panelText=s=>textIn(panel,s);
const field=(local,global)=>inline?panelText(local):text(global);
const jobDescriptionNode=e=>{
 if(inline)return true;
 if(e.closest('.job-detail-company,.company-info-box'))return false;
 const section=e.closest('.job-detail-section,.job-sec');
 const heading=[...(section?.children||[])].find(e=>e.matches('h2,h3,h4')&&visible(e));
 const label=(heading?.innerText||heading?.textContent||'').replace(/\s+/g,'').replace(/[:：]$/,'');
 return !label||/^(职位描述|岗位描述|岗位职责|工作职责|任职要求|任职资格|岗位要求|职位要求|工作内容|职位详情)$/.test(label);
};
const descriptionText=(root,selector)=>{
 const nodes=[...(root?.querySelectorAll(selector)||[])].filter(e=>visible(e)&&jobDescriptionNode(e));
 const roots=nodes.filter(e=>!nodes.some(other=>other!==e&&other.contains(e)));
 return [...new Set(roots.map(e=>(e.innerText||e.textContent||'').trim()).filter(Boolean))].join('\n\n');
};
let description='',description_source='missing',description_selector='';
const descriptionRoot=inline?panel:document;
for(const selector of ['.job-detail-body p.desc','.job-detail-body .desc','.job-sec-text','.job-desc','.job-description','.job-detail-section .text','.job-detail .text']){
 const value=descriptionText(descriptionRoot,selector);
 if(value){description=value;description_source=inline?'inline_dom':'public_dom';description_selector=selector;break;}
}
let posting=null;
for(const node of inline?[]:document.querySelectorAll('script[type="application/ld+json"]')){
 try{const raw=JSON.parse(node.textContent);const rows=Array.isArray(raw)?raw:[raw,...(raw['@graph']||[])];posting=rows.find(j=>j['@type']==='JobPosting');if(posting)break;}catch{}
}
const fromHtml=value=>{const dom=new DOMParser().parseFromString(String(value||''),'text/html');return dom.body.textContent?.trim()||'';};
if(!description&&!inline&&posting?.description){description=fromHtml(posting.description);description_source='json_ld';}
const address=posting?.jobLocation?.address||{};
const status=/职位已关闭|职位已下线|该职位已停止招聘/.test(panel?.innerText||body)?'closed':'active';
const job_url=panel?.querySelector('a.more-job-btn[href*="/job_detail/"]')?.href||'';
const jobId=raw=>{try{const u=new URL(raw,location.href);return u.origin==='https://www.zhipin.com'?u.pathname.match(/^\/job_detail\/([^/]+)\.html$/)?.[1]||'':'';}catch{return '';}};
const expectedJob=jobId(inline?job_url:location.href);
const detailBox=panel?.matches('.job-detail-box')?panel:[...(panel?.querySelectorAll('.job-detail-box')||[])].find(visible);
const detailData=detailBox?.__vue__?.$props?.data;
const jobInfo=detailData?.jobInfo;
const detail_identity_match=typeof jobInfo?.encryptId==='string'&&!!expectedJob?jobInfo.encryptId===expectedJob:null;
const salary_identity_match=detail_identity_match;
const salaryRoot=inline?panel:document;
const salarySelectors=inline?['.job-detail-header .job-salary','.job-detail-header .salary','.job-salary','.salary']:['.job-banner .job-salary','.job-banner .salary','.job-name .job-salary','.job-name .salary','.job-detail-header .job-salary','.job-detail-header .salary'];
let salaryDom='',salary_selector='';
for(const selector of salarySelectors){const value=textIn(salaryRoot,selector);if(value){salaryDom=value;salary_selector=selector;break;}}
const privateGlyph=text=>/[\uE000-\uF8FF\u{F0000}-\u{FFFFD}\u{100000}-\u{10FFFD}]/u.test(text);
const readableSalary=value=>typeof value==='string'&&!!value.trim()&&[...value.trim()].length<=100&&!privateGlyph(value);
let salary='',salary_source='missing';
if(salary_identity_match===false){salary_source='job_mismatch';}
else if(salary_identity_match===true&&readableSalary(jobInfo.salaryDesc)){salary=jobInfo.salaryDesc.trim();salary_source=inline?'inline_component':'public_component';}
else if(readableSalary(salaryDom)){salary=salaryDom;salary_source=inline?'inline_dom':'public_dom';}
else if(privateGlyph(salaryDom)){salary_source='unreadable_font';}
const readableLocation=value=>typeof value==='string'&&!!value.trim()&&[...value.trim()].length<=200&&!privateGlyph(value)&&!/[\u0000-\u001F\u007F]/.test(value);
const cleanLocation=value=>typeof value==='string'?value.replace(/\s+/g,' ').trim():'';
const location_identity_match=detail_identity_match;
let job_location='',location_source='missing',location_selector='';
const componentAddress=cleanLocation(jobInfo?.address),componentCity=cleanLocation(jobInfo?.locationName);
const componentLocation=componentAddress&&readableLocation(componentCity)&&!componentAddress.includes(componentCity)?`${componentCity} ${componentAddress}`:componentAddress;
const locationRoot=inline?panel:document;
const addressSelectors=inline?['.job-address-desc']:['.job-location .location-address','.job-address-desc'];
const citySelectors=inline?['.job-detail-header .job-area','.job-detail-header .text-city','.job-area','.text-city']:['.job-banner .job-area','.job-banner .text-city','.job-primary .info-primary .job-area'];
const locationFromDom=selectors=>{for(const selector of selectors){for(const node of locationRoot?.querySelectorAll(selector)||[]){if(!visible(node)||node.closest('.job-card-box,.job-card-wrapper'))continue;const value=cleanLocation(node.innerText||node.textContent||'');if(readableLocation(value)){job_location=value;location_source=inline?'inline_dom':'public_dom';location_selector=selector;return true;}}}return false;};
if(location_identity_match===false){location_source='job_mismatch';}
else if(location_identity_match===true&&readableLocation(componentLocation)){job_location=componentLocation;location_source=inline?'inline_component':'public_component';}
else if(locationFromDom(addressSelectors)){}
else if(location_identity_match===true&&readableLocation(componentCity)){job_location=componentCity;location_source=inline?'inline_component':'public_component';}
else if(locationFromDom(citySelectors)){}
else if(!inline){const value=cleanLocation([address.addressRegion,address.addressLocality,address.streetAddress].filter(v=>typeof v==='string').join(' '));if(readableLocation(value)){job_location=value;location_source='json_ld';}}
const readableCompany=value=>typeof value==='string'&&!!value.trim()&&[...value.trim()].length<=300&&!privateGlyph(value)&&!/[\u0000-\u001F\u007F]/.test(value);
const companyRoot=inline?panel:document;
const company_identity_match=detail_identity_match;
let company='',company_source='missing',company_selector='';
if(company_identity_match===false){company_source='job_mismatch';}
else {
 if(company_identity_match===true){for(const value of [detailData?.brandComInfo?.brandName,detailData?.bossInfo?.brandName]){const name=cleanLocation(value);if(readableCompany(name)){company=name;company_source=inline?'inline_component':'public_component';break;}}}
 if(!company){const selectors=inline?['.company-name']:['.sider-company .company-name','.company-info .company-name','.company-name a'];for(const selector of selectors){for(const node of companyRoot?.querySelectorAll(selector)||[]){if(!visible(node)||node.closest('.job-card-box,.job-card-wrapper'))continue;const name=cleanLocation(node.innerText||node.textContent||'');if(readableCompany(name)){company=name;company_source=inline?'inline_dom':'public_dom';company_selector=selector;break;}}if(company)break;}}
 if(!company){for(const node of companyRoot?.querySelectorAll('.boss-info-attr')||[]){if(!visible(node)||node.closest('.job-card-box,.job-card-wrapper'))continue;const row=cleanLocation(node.innerText||node.textContent||'');const separators=[...row.matchAll(/\s+[·•|｜]\s+/g)];const separator=separators.at(-1);if(!separator)continue;const name=row.slice(0,separator.index).trim(),role=row.slice(separator.index+separator[0].length).trim();if(readableCompany(name)&&role&&[...role].length<=100){company=name;company_source=inline?'inline_dom':'public_dom';company_selector='.boss-info-attr';break;}}}
 if(!company&&!inline){const name=cleanLocation(posting?.hiringOrganization?.name);if(readableCompany(name)){company=name;company_source='json_ld';}}
}
// Read only the name needed for recipient verification; never export the whole bossInfo object.
const recruiter_identity_match=detail_identity_match;
const readableRecruiter=value=>typeof value==='string'&&!!value.trim()&&[...value.trim()].length<=100&&!privateGlyph(value)&&!/[\u0000-\u001F\u007F]/.test(value);
const recruiterNameText=node=>{
 const walker=document.createTreeWalker(node,NodeFilter.SHOW_TEXT),parts=[];
 while(walker.nextNode()){
  const parent=walker.currentNode.parentElement;
  if(parent&&visible(parent)&&!parent.closest('.boss-online-tag,.boss-active-time,.icon-vip'))parts.push(walker.currentNode.textContent||'');
 }
 return cleanLocation(parts.join(''));
};
let recruiter='',recruiter_source='missing',recruiter_selector='';
if(recruiter_identity_match===false){recruiter_source='job_mismatch';}
else {
 const name=cleanLocation(detailData?.bossInfo?.name);
 if(recruiter_identity_match===true&&readableRecruiter(name)){recruiter=name;recruiter_source=inline?'inline_component':'public_component';}
 if(!recruiter){for(const selector of ['.boss-name','.boss-info .name','.boss-info-attr .name','.job-boss-info .name']){for(const node of companyRoot?.querySelectorAll(selector)||[]){if(!visible(node)||node.closest('.job-card-box,.job-card-wrapper'))continue;const name=recruiterNameText(node);if(readableRecruiter(name)){recruiter=name;recruiter_source=inline?'inline_dom':'public_dom';recruiter_selector=selector;break;}}if(recruiter)break;}}
}
// Selector lists are tried in priority order. A comma selector returns document order,
// so a broad .name parent can otherwise win over its h1 and include the salary.
const title=inline?panelText('.job-name,h1,.job-title'):['.job-name h1','h1.job-name','.name h1','.job-banner h1'].map(selector=>text(selector)).find(Boolean)||'';
return {status,page_url:location.origin+location.pathname,ready_state:document.readyState,job_url,
title:title||posting?.title||'',
company,company_source,company_selector,company_identity_match,
recruiter,recruiter_id:'',recruiter_source,recruiter_selector,recruiter_identity_match,
salary,salary_source,salary_selector,salary_identity_match,salary_dom_encoded:privateGlyph(salaryDom),
location:job_location,location_source,location_selector,location_identity_match,
description,description_source,description_selector,detail_panel_found:!!panel,detail_panel_count:panels.length};
"#;

fn check_list_url(actual: &str) -> Result<()> {
    let url = reqwest::Url::parse(actual)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("www.zhipin.com")
            && matches!(
                url.path().trim_end_matches('/'),
                "/web/geek/jobs" | "/web/geek/job"
            ),
        "Boss未停留在职位搜索列表（当前路径：{}），本轮停止；请在该账户窗口手动确认搜索是否正常，不能从首页推荐链接采集",
        url.path()
    );
    Ok(())
}

fn check_detail_page(value: &Value, expected_url: &str, inline: bool) -> Result<()> {
    let actual = value["page_url"]
        .as_str()
        .context("详情缺少实际页面地址，无法核对职位归属")?;
    if inline {
        check_list_url(actual)?;
        ensure!(
            job_id_from_url(value["job_url"].as_str().unwrap_or(""))
                == job_id_from_url(expected_url),
            "列表详情尚未切换至当前职位，拒绝将上一职位内容写入当前职位"
        );
    } else {
        ensure!(
            job_id_from_url(actual).is_some()
                && job_id_from_url(actual) == job_id_from_url(expected_url),
            "Boss未进入目标职位详情（当前路径：{}），本轮停止；页面可能已跳回首页或要求人工验证",
            reqwest::Url::parse(actual)?.path()
        );
    }
    Ok(())
}

pub(super) async fn read_detail(
    driver: &Driver,
    expected_url: &str,
    inline: bool,
) -> Result<Value> {
    driver
        .log
        .step(
            "read_job_detail",
            "读取并核对职位详情和JD",
            "detail_fields_read",
            Some(expected_url),
        )
        .run(read_detail_inner(driver, expected_url, inline))
        .await
}
async fn read_detail_inner(driver: &Driver, expected_url: &str, inline: bool) -> Result<Value> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut previous_fields = None;
    loop {
        let value = driver.eval(DETAIL, json!([])).await?;
        driver.log.page(
            value["page_url"].as_str(),
            value["ready_state"].as_str(),
            None,
        );
        if let Err(error) = check_detail_page(&value, expected_url, inline) {
            if !inline
                || check_list_url(value["page_url"].as_str().unwrap_or("")).is_err()
                || tokio::time::Instant::now() >= deadline
            {
                return Err(error);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }
        let title_chars = value["title"].as_str().unwrap_or("").chars().count();
        let jd_chars = value["description"]
            .as_str()
            .unwrap_or("")
            .trim()
            .chars()
            .count();
        let description_source = value["description_source"]
            .as_str()
            .filter(|s| ["inline_dom", "public_dom", "json_ld", "missing"].contains(s))
            .unwrap_or("unknown");
        let description_selector = value["description_selector"]
            .as_str()
            .filter(|s| {
                [
                    ".job-detail-body p.desc",
                    ".job-detail-body .desc",
                    ".job-sec-text",
                    ".job-desc",
                    ".job-description",
                    ".job-detail-section .text",
                    ".job-detail .text",
                    "",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let salary_text = value["salary"].as_str().unwrap_or("");
        let salary_source = value["salary_source"]
            .as_str()
            .filter(|s| {
                [
                    "inline_component",
                    "public_component",
                    "inline_dom",
                    "public_dom",
                    "missing",
                    "job_mismatch",
                    "unreadable_font",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let salary_selector = value["salary_selector"]
            .as_str()
            .filter(|s| {
                [
                    ".job-detail-header .job-salary",
                    ".job-detail-header .salary",
                    ".job-salary",
                    ".salary",
                    ".job-banner .job-salary",
                    ".job-banner .salary",
                    ".job-name .job-salary",
                    ".job-name .salary",
                    "",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let monthly = salary::parse_monthly(salary_text);
        let location_chars = value["location"].as_str().unwrap_or("").chars().count();
        let location_source = value["location_source"]
            .as_str()
            .filter(|s| {
                [
                    "inline_component",
                    "public_component",
                    "inline_dom",
                    "public_dom",
                    "json_ld",
                    "missing",
                    "job_mismatch",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let location_selector = value["location_selector"]
            .as_str()
            .filter(|s| {
                [
                    ".job-address-desc",
                    ".job-location .location-address",
                    ".job-detail-header .job-area",
                    ".job-detail-header .text-city",
                    ".job-area",
                    ".text-city",
                    ".job-banner .job-area",
                    ".job-banner .text-city",
                    ".job-primary .info-primary .job-area",
                    "",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let company_chars = value["company"].as_str().unwrap_or("").chars().count();
        let company_source = value["company_source"]
            .as_str()
            .filter(|s| {
                [
                    "inline_component",
                    "public_component",
                    "inline_dom",
                    "public_dom",
                    "json_ld",
                    "missing",
                    "job_mismatch",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let company_selector = value["company_selector"]
            .as_str()
            .filter(|s| {
                [
                    ".company-name",
                    ".sider-company .company-name",
                    ".company-info .company-name",
                    ".company-name a",
                    ".boss-info-attr",
                    "",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let recruiter_chars = value["recruiter"].as_str().unwrap_or("").chars().count();
        let recruiter_source = value["recruiter_source"]
            .as_str()
            .filter(|s| {
                [
                    "inline_component",
                    "public_component",
                    "inline_dom",
                    "public_dom",
                    "missing",
                    "job_mismatch",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let recruiter_selector = value["recruiter_selector"]
            .as_str()
            .filter(|s| {
                [
                    ".boss-name",
                    ".boss-info .name",
                    ".boss-info-attr .name",
                    ".job-boss-info .name",
                    "",
                ]
                .contains(s)
            })
            .unwrap_or("unknown");
        let fields = (
            title_chars,
            jd_chars,
            description_source.to_string(),
            description_selector.to_string(),
            salary_text.chars().take(100).collect::<String>(),
            salary_source.to_string(),
            salary_selector.to_string(),
            location_chars,
            location_source.to_string(),
            location_selector.to_string(),
            (
                company_chars,
                company_source.to_string(),
                company_selector.to_string(),
                recruiter_chars,
                recruiter_source.to_string(),
                recruiter_selector.to_string(),
            ),
        );
        if previous_fields.as_ref() != Some(&fields) {
            tracing::info!(
                event = "browser_detail_fields",
                step = "read_job_detail",
                title_chars,
                jd_chars,
                description_source,
                description_selector,
                salary_text=?salary::diagnostic_text(salary_text),
                salary_source,
                salary_selector,
                salary_dom_encoded=value["salary_dom_encoded"].as_bool(),
                salary_identity_match=value["salary_identity_match"].as_bool(),
                monthly_min_yuan=monthly.as_ref().map(|r|r.min_yuan),
                monthly_max_yuan=monthly.as_ref().map(|r|r.max_yuan),
                location_chars,
                location_source,
                location_selector,
                location_identity_match=value["location_identity_match"].as_bool(),
                company_chars,
                company_source,
                company_selector,
                company_identity_match=value["company_identity_match"].as_bool(),
                recruiter_chars,
                recruiter_source,
                recruiter_selector,
                recruiter_identity_match=value["recruiter_identity_match"].as_bool(),
                detail_panel_found = value["detail_panel_found"].as_bool(),
                detail_panel_count = value["detail_panel_count"].as_u64(),
                "读取当前职位字段摘要"
            );
            previous_fields = Some(fields);
        }
        if value["status"] == "closed"
            || (!value["title"].as_str().unwrap_or("").trim().is_empty()
                && value["description"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .count()
                    >= 30
                && !salary_text.trim().is_empty())
            || tokio::time::Instant::now() >= deadline
        {
            if value["status"] != "closed" && (title_chars == 0 || jd_chars < 30) {
                tracing::warn!(
                    event = "browser_detail_incomplete",
                    step = "read_job_detail",
                    title_chars,
                    jd_chars,
                    description_source,
                    description_selector,
                    "等待详情后字段仍不完整，将交由完整性校验拒绝入库"
                );
            }
            if value["status"] != "closed" && salary_text.trim().is_empty() {
                tracing::warn!(
                    event = "browser_salary_unavailable",
                    step = "read_job_detail",
                    salary_source,
                    salary_selector,
                    "等待后仍无法核验岗位薪资；保留待确认状态，启用月薪过滤时不参与评分和候选"
                );
            }
            if value["status"] != "closed" && location_chars == 0 {
                tracing::warn!(
                    event = "browser_location_unavailable",
                    step = "read_job_detail",
                    location_source,
                    location_selector,
                    "未取得可核验的职位地点，保留待确认状态，不使用搜索城市代填"
                );
            }
            if value["status"] != "closed" && company_chars == 0 {
                tracing::warn!(
                    event = "browser_company_unavailable",
                    step = "read_job_detail",
                    company_source,
                    company_selector,
                    "未取得可核验的公司名称，保留待补充状态，不使用招聘者职务或其他职位公司代填"
                );
            }
            if value["status"] != "closed" && recruiter_chars == 0 {
                tracing::warn!(
                    event = "browser_recruiter_unavailable",
                    step = "read_job_detail",
                    recruiter_source,
                    recruiter_selector,
                    "未取得可核验的招聘者姓名，保留职位用于评分；缺少招聘者标识和姓名时禁止首次投递"
                );
            }
            return Ok(value);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn read_inline_card(
    driver: &Driver,
    expected: Option<&str>,
    seen: &HashSet<String>,
) -> Result<(String, Value)> {
    driver
        .log
        .step(
            "wait_inline_detail",
            "等待列表详情切换到当前职位",
            "matching_inline_detail",
            expected,
        )
        .run(read_inline_card_inner(driver, expected, seen))
        .await
}
async fn read_inline_card_inner(
    driver: &Driver,
    expected: Option<&str>,
    seen: &HashSet<String>,
) -> Result<(String, Value)> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let value = driver.eval(DETAIL, json!([])).await?;
        driver.log.page(
            value["page_url"].as_str(),
            value["ready_state"].as_str(),
            None,
        );
        check_list_url(
            value["page_url"]
                .as_str()
                .context("列表详情缺少实际页面地址")?,
        )?;
        if let Some(href) = value["job_url"].as_str()
            && let Some(id) = job_id_from_url(href)
            && !seen.contains(&id)
            && expected.is_none_or(|url| job_id_from_url(url).as_deref() == Some(&id))
        {
            let value = read_detail(driver, href, true).await?;
            return Ok((href.to_string(), value));
        }
        ensure!(
            tokio::time::Instant::now() < deadline,
            "列表详情10秒内未切换到可核验的新职位，本轮停止，避免读取上一职位或猜测标识"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[derive(Default, serde::Serialize)]
struct CollectionCounts {
    total: usize,
    saved: usize,
    #[serde(rename = "new")]
    fresh: usize,
    filtered: usize,
    salary_filtered: usize,
    failed: usize,
    #[serde(skip)]
    consecutive_failures: usize,
}

#[derive(Default)]
struct CollectionCursor {
    seen: HashSet<String>,
    urls: Vec<String>,
    counts: CollectionCounts,
    search_index: usize,
    salary_bands: Option<Vec<boss_salary::Band>>,
    detail_index: usize,
    scrolls_used: usize,
}

enum ResumeTarget {
    Search {
        keyword: String,
        city: String,
        salary: Option<boss_salary::Band>,
    },
    Detail(String),
}
impl CollectionCursor {
    fn target(&self, config: &BossConfig) -> Result<ResumeTarget> {
        let variants = self.salary_bands.as_ref().map_or(1, |b| b.len().max(1));
        if let Some(keyword) = config.keywords.get(self.search_index / variants) {
            Ok(ResumeTarget::Search {
                keyword: keyword.clone(),
                city: config.city_code.clone(),
                salary: self
                    .salary_bands
                    .as_ref()
                    .and_then(|b| b.get(self.search_index % variants))
                    .cloned(),
            })
        } else {
            Ok(ResumeTarget::Detail(
                self.urls
                    .get(self.detail_index)
                    .context("没有可继续的职位详情")?
                    .clone(),
            ))
        }
    }
}

impl ResumeTarget {
    fn search_url(&self) -> Result<reqwest::Url> {
        let Self::Search {
            keyword,
            city,
            salary,
        } = self
        else {
            anyhow::bail!("当前目标不是职位搜索");
        };
        let mut url = reqwest::Url::parse("https://www.zhipin.com/web/geek/jobs")?;
        url.query_pairs_mut()
            .append_pair("query", keyword)
            .append_pair("city", city);
        if let Some(band) = salary {
            url.query_pairs_mut().append_pair("salary", &band.code);
        }
        Ok(url)
    }
    fn instructions(&self) -> Value {
        match self {
            Self::Search {
                keyword,
                city,
                salary,
            } => {
                let salary_hint = salary
                    .as_ref()
                    .map(|b| format!("，薪资选择“{}”", b.name))
                    .unwrap_or_else(|| "，薪资不限".into());
                json!({"expected_state":"job_list_with_cards", "expected_path":"/web/geek/jobs", "keyword":keyword,"city_code":city,"salary_band":salary,"message":format!("请在同一账户窗口处理平台校验，并手动搜索“{keyword}”（城市代码{city}{salary_hint}）；看到职位列表后点击“检查并继续”。若一直循环跳转，请停止任务。")})
            }
            Self::Detail(url) => {
                json!({"expected_state":"matching_job_detail_read","expected_path":super::browser_log::safe_url(url),"message":"请在同一账户窗口处理平台校验，并打开原目标职位详情后点击“检查并继续”；若仍循环跳转，请停止任务。"})
            }
        }
    }
    fn check_url(&self, raw: &str) -> Result<()> {
        match self {
            Self::Search {
                keyword,
                city,
                salary,
            } => {
                check_list_url(raw).map_err(|_| {
                    anyhow::anyhow!("尚未回到职位搜索列表；首页、登录页和安全页均不能继续")
                })?;
                let url = reqwest::Url::parse(raw)?;
                ensure!(
                    url.query_pairs()
                        .any(|(k, v)| k == "query" && v == keyword.as_str())
                        && url
                            .query_pairs()
                            .any(|(k, v)| k == "city" && v == city.as_str()),
                    "当前搜索条件与暂停任务不一致，请使用该任务的关键词和城市搜索后重试"
                );
                let actual: Vec<_> = url
                    .query_pairs()
                    .filter(|(k, _)| k == "salary")
                    .map(|(_, v)| v.into_owned())
                    .collect();
                ensure!(
                    match salary {
                        Some(band) => actual.len() == 1 && actual[0] == band.code,
                        None =>
                            actual.is_empty()
                                || (actual.len() == 1 && matches!(actual[0].as_str(), "" | "0")),
                    },
                    "当前搜索薪资与本轮档位不一致，请按任务提示选择薪资后重试"
                );
            }
            Self::Detail(expected) => ensure!(
                job_id_from_url(raw).is_some() && job_id_from_url(raw) == job_id_from_url(expected),
                "当前不是暂停任务的目标职位详情，请打开原职位后重试"
            ),
        }
        Ok(())
    }
}

async fn verify_resume_page(driver: &Driver, target: &ResumeTarget) -> Result<()> {
    let security = driver.watch_security().await?;
    ensure!(
        driver.status().await? == "logged_in",
        "账户窗口仍未通过登录或安全校验，请先人工处理"
    );
    let actual = driver.eval("return location.href", json!([])).await?;
    target.check_url(actual.as_str().context("无法确认当前页面")?)?;
    match target {
        ResumeTarget::Search { .. } => {
            let cards: Vec<Card> = serde_json::from_value(driver.eval(CARDS, json!([])).await?)
                .map_err(|_| anyhow::anyhow!("职位卡片数据格式异常，请检查账户窗口"))?;
            ensure!(
                !cards.is_empty() || driver.eval(EMPTY_SEARCH, json!([])).await? == true,
                "当前页面尚未显示有效职位卡片，请等待列表加载后重试"
            );
        }
        ResumeTarget::Detail(url) => {
            let value = read_detail(driver, url, false).await?;
            ensure!(
                value["status"] == "closed"
                    || value["description"]
                        .as_str()
                        .is_some_and(|v| v.chars().count() >= 30),
                "目标职位详情尚未加载完整，请等待后重试"
            );
        }
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    security.check()?;
    let actual = driver.eval("return location.href", json!([])).await?;
    target.check_url(actual.as_str().context("无法确认当前页面")?)?;
    ensure!(
        driver.status().await? == "logged_in",
        "页面仍处于登录或安全校验状态"
    );
    security.check()
}

fn require_collection_login(status: &str) -> Result<()> {
    match status {
        "logged_in" => Ok(()),
        "verification" => Err(DependencyError::new(
            "BOSS_SECURITY_VERIFICATION_REQUIRED",
            "Boss要求安全校验，等待本人在同一账户窗口处理",
        )
        .into()),
        _ => anyhow::bail!("登录失效，请在账户窗口登录后重新开启采集"),
    }
}

async fn read_job_cards(
    driver: &Driver,
    security: &SecurityWatch,
    cancel: &CancellationToken,
) -> Result<Vec<Card>> {
    driver.log.step("read_job_cards", "确认搜索页面并等待职位卡片", "job_list_with_cards", None).run(async {
        let login_status=driver.status().await;
        security.check()?;
        require_collection_login(&login_status?)?;
        let actual=driver.eval("return location.href",json!([])).await?;
        check_list_url(actual.as_str().context("搜索页地址读取失败")?)?;
        let deadline=tokio::time::Instant::now()+Duration::from_secs(10);
        loop {
            check_cancel(cancel)?;
            security.check()?;
            let cards:Vec<Card>=serde_json::from_value(driver.eval(CARDS,json!([])).await?)?;
            if !cards.is_empty(){return Ok(cards);}
            // An empty, successful search can proceed to the next bounded band/keyword.
            // Merely missing DOM or loading/error states remain failures.
            if driver.eval(EMPTY_SEARCH,json!([])).await? == true { security.check()?; return Ok(cards); }
            let actual=driver.eval("return location.href",json!([])).await?;
            check_list_url(actual.as_str().context("搜索页地址读取失败")?)?;
            ensure!(tokio::time::Instant::now()<deadline,"职位搜索列表10秒内未加载出卡片，本轮停止；请在账户窗口检查空结果、登录状态或平台限制，不会反复刷新首页");
            tokio::select!{
                _=cancel.cancelled()=>anyhow::bail!("任务已取消"),
                _=tokio::time::sleep(Duration::from_millis(500))=>{}
            }
        }
    }).await
}
impl CollectionCounts {
    async fn progress(&self, state: &AppState, task: &Task, phase: &str) -> Result<()> {
        let mut value = serde_json::to_value(self)?;
        value["phase"] = json!(phase);
        state.tasks.progress(&task.id, value).await?;
        Ok(())
    }
}

struct CollectionContext<'a> {
    state: &'a AppState,
    task: &'a Task,
    log: &'a Arc<BrowserLog>,
}
async fn store_collected_job(
    context: &CollectionContext<'_>,
    config: &BossConfig,
    blacklist: &[Blacklist],
    url: &str,
    mut value: Value,
    counts: &mut CollectionCounts,
) -> Result<()> {
    let (state, task) = (context.state, context.task);
    context.log.page(
        value["page_url"].as_str(),
        value["ready_state"].as_str(),
        None,
    );
    let platform_id = job_id_from_url(url).context("职位链接无效")?;
    value["url"] = json!(url);
    value["platform_job_id"] = json!(platform_id);
    if value["status"] == "closed" {
        counts.consecutive_failures = 0;
        context
            .log
            .step(
                "mark_job_closed",
                "记录职位已关闭",
                "job_marked_closed",
                Some(url),
            )
            .run(async {
                state
                    .jobs
                    .mark_closed(&task.account_id, &platform_id)
                    .await?;
                Ok(())
            })
            .await?;
        persistence::event(
            &state.pool,
            task,
            None,
            "closed",
            json!({"url":super::browser_log::safe_url(url)}),
        )
        .await?;
        counts.progress(state, task, "reading_detail").await?;
        return Ok(());
    }
    let input: JobInput = serde_json::from_value(value)?;
    tracing::info!(
        event = "browser_check",
        step = "validate_job",
        title_chars = input.title.chars().count(),
        jd_chars = input.description.chars().count(),
        minimum_jd_chars = 30,
        "检查职位字段完整性"
    );
    let validated = context
        .log
        .step(
            "validate_job",
            "校验职位标识、标题和JD",
            "valid_job_payload",
            Some(url),
        )
        .run(async {
            input.validate().map_err(|error| {
                DependencyError::new("BOSS_INVALID_JOB_DATA", error.to_string()).into()
            })
        })
        .await;
    let saved = match validated {
        Ok(()) => {
            context
                .log
                .step(
                    "save_job",
                    "提交职位、快照和浏览记录",
                    "job_committed",
                    Some(url),
                )
                .run(persistence::save_job(&state.pool, task, &input))
                .await
        }
        Err(error) => Err(error),
    };
    match saved {
        Ok((job_id, fresh)) => {
            counts.saved += 1;
            counts.fresh += usize::from(fresh);
            counts.consecutive_failures = 0;
            if let Some(reason) = filtering::blocked(&input, blacklist) {
                counts.filtered += 1;
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job_id),
                    "blacklisted",
                    json!({"reason":reason}),
                )
                .await?;
            }
            let salary = salary::check(&input.salary, config);
            tracing::info!(event="salary_check",job_id=%job_id,salary_text=?salary::diagnostic_text(&input.salary),monthly_min_yuan=salary.monthly.as_ref().map(|r|r.min_yuan),monthly_max_yuan=salary.monthly.as_ref().map(|r|r.max_yuan),expected_min_yuan=config.salary_min_yuan,expected_max_yuan=config.salary_max_yuan,salary_status=salary.status,"按岗位与期望月薪区间是否有交集执行判断（包含边界）");
            if let Some(reason) = salary.reason {
                counts.salary_filtered += 1;
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job_id),
                    "salary_filtered",
                    json!({"reason":reason,"salary":input.salary,"status":salary.status}),
                )
                .await?;
            }
            tracing::info!(
                saved = counts.saved,
                fresh,
                title_chars = input.title.chars().count(),
                jd_chars = input.description.chars().count(),
                "职位已落库"
            );
        }
        Err(error) => {
            counts.failed += 1;
            counts.consecutive_failures += 1;
            tracing::warn!(error=%error, title_chars=input.title.chars().count(), jd_chars=input.description.chars().count(), "职位未通过完整性校验，未落库");
            persistence::event(&state.pool, task, None, "collection_failed", json!({"url":super::browser_log::safe_url(url),"error":error.to_string(),"title_chars":input.title.chars().count(),"jd_chars":input.description.chars().count()})).await?;
        }
    }
    counts.progress(state, task, "reading_detail").await?;
    ensure!(
        counts.consecutive_failures < 3,
        "连续3个职位详情不完整，本轮已停止；请核对任务事件中的实际页面和字段长度"
    );
    Ok(())
}

pub async fn collect(state: &AppState, task: &Task, cancel: &CancellationToken) -> Result<()> {
    let account = configuration::account(&state.pool, &task.account_id).await?;
    let config: BossConfig =
        serde_json::from_value(task.details.0["snapshot"]["boss_config"].clone())?;
    config.validate()?;
    let slot = state.browser_slot(&account.id).await;
    let guard = slot.lock().await;
    let driver = guard.as_ref().context("请先打开账户浏览器并扫码登录")?;
    driver.log.begin_task(&task.id);
    let mut cursor = CollectionCursor::default();
    let mut resuming = false;
    loop {
        let result = driver
            .log
            .step("collect_jobs", "执行本轮职位采集", "jobs_saved", None)
            .run(collect_in_browser(
                state,
                task,
                cancel,
                driver,
                &config,
                &mut cursor,
                resuming,
            ))
            .await;
        match result {
            Err(error)
                if super::browser_log::error_code(&error)
                    == "BOSS_SECURITY_VERIFICATION_REQUIRED" =>
            {
                let target = cursor.target(&config)?;
                let mut detail = target.instructions();
                detail["code"] = json!("BOSS_SECURITY_VERIFICATION_REQUIRED");
                detail["browser"] = json!(driver.log.failure_for(&task.id));
                super::verification::wait(state, task, driver, cancel, detail, || {
                    verify_resume_page(driver, &target)
                })
                .await?;
                resuming = true;
            }
            result => return result,
        }
    }
}

async fn prepare_salary_search(
    state: &AppState,
    task: &Task,
    driver: &Driver,
    config: &BossConfig,
    cursor: &mut CollectionCursor,
    security: &SecurityWatch,
    cancel: &CancellationToken,
) -> Result<()> {
    if cursor.salary_bands.is_some() {
        return Ok(());
    }
    if !boss_salary::enabled(config) {
        cursor.salary_bands = Some(Vec::new());
        return Ok(());
    }
    let target = cursor.target(config)?;
    let url = target.search_url()?;
    cursor
        .counts
        .progress(state, task, "opening_search")
        .await?;
    let bands = driver
        .log
        .step(
            "prepare_salary_search",
            "读取页面薪资档位并准备搜索条件",
            "salary_search_ready",
            Some(url.as_str()),
        )
        .run(async {
            let actual = driver.eval("return location.href", json!([])).await?;
            if actual.as_str().is_none_or(|v| check_list_url(v).is_err()) {
                let navigation = driver.navigate(url.as_str()).await;
                security.check()?;
                navigation?;
                pause(config, cancel).await?;
            }
            let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
            loop {
                check_cancel(cancel)?;
                security.check()?;
                let actual = driver.eval("return location.href", json!([])).await?;
                check_list_url(actual.as_str().context("无法确认薪资筛选所在页面")?)?;
                let value = driver.eval(SALARY_OPTIONS, json!([])).await?;
                security.check()?;
                if value["source"] == "page_salary_list" {
                    let rows = serde_json::from_value(value["options"].clone())
                        .context("Boss薪资选项结构已变化，未继续采集")?;
                    break boss_salary::select(rows, config);
                }
                ensure!(
                    tokio::time::Instant::now() < deadline,
                    "未读取到当前页面的Boss薪资档位，未退回不限薪资采集；请确认账户搜索页已加载完整"
                );
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        })
        .await?;
    tracing::info!(event="boss_salary_search_plan", salary_min_yuan=config.salary_min_yuan,salary_max_yuan=config.salary_max_yuan,bands=?bands,"已按页面档位准备薪资搜索，每个档位独立搜索并共享本轮预算");
    let labels = bands
        .iter()
        .map(|band| band.name.as_str())
        .collect::<Vec<_>>()
        .join(" → ");
    persistence::event(&state.pool,task,None,"salary_search_prepared",json!({"message":format!("搜索薪资档位：{labels}；按此顺序逐档搜索，共享本轮数量和时长；详情仍按月薪区间交集复核"),"salary_min_yuan":config.salary_min_yuan,"salary_max_yuan":config.salary_max_yuan,"bands":bands})).await?;
    cursor.salary_bands = Some(bands);
    Ok(())
}

async fn collect_in_browser(
    state: &AppState,
    task: &Task,
    cancel: &CancellationToken,
    driver: &Driver,
    config: &BossConfig,
    cursor: &mut CollectionCursor,
    resuming: bool,
) -> Result<()> {
    let context = CollectionContext {
        state,
        task,
        log: &driver.log,
    };
    let security = driver.watch_security().await?;
    let status = driver.status().await?;
    security.check()?;
    require_collection_login(&status)?;
    let resumed_with_salary_plan = resuming && cursor.salary_bands.is_some();
    prepare_salary_search(state, task, driver, config, cursor, &security, cancel).await?;
    let blacklist = state.blacklists.list(&task.account_id).await?;
    let resume_search = cursor.search_index;
    let bands = cursor.salary_bands.clone().unwrap_or_default();
    let variants = bands.len().max(1);
    let search_count = config.keywords.len() * variants;
    let resume_detail = resuming && resume_search >= search_count;
    let resume_detail_index = cursor.detail_index;
    let CollectionCursor {
        seen,
        urls,
        counts,
        search_index: checkpoint_search,
        detail_index,
        scrolls_used,
        ..
    } = cursor;
    for search_index in resume_search..search_count {
        *checkpoint_search = search_index;
        let keyword_index = search_index / variants;
        let keyword = &config.keywords[keyword_index];
        check_cancel(cancel)?;
        security.check()?;
        if seen.len() >= config.max_jobs {
            break;
        }
        counts.progress(state, task, "opening_search").await?;
        let target = ResumeTarget::Search {
            keyword: keyword.clone(),
            city: config.city_code.clone(),
            salary: bands.get(search_index % variants).cloned(),
        };
        let url = target.search_url()?;
        tracing::info!(keyword_index=keyword_index+1,search_index=search_index+1,search_count,city=%config.city_code,salary_band=?bands.get(search_index%variants),"正在打开职位搜索列表");
        let mut initial_cards = Some(
            driver
                .log
                .step(
                    "open_search",
                    "打开搜索并等待结果",
                    "job_list_ready",
                    Some(url.as_str()),
                )
                .run(async {
                    let reuse_current = if search_index == resume_search {
                        let actual = driver.eval("return location.href", json!([])).await?;
                        actual
                            .as_str()
                            .is_some_and(|url| target.check_url(url).is_ok())
                    } else {
                        false
                    };
                    if resumed_with_salary_plan && search_index == resume_search {
                        ensure!(
                            reuse_current,
                            "人工处理后的搜索页面已变化，请重新确认后开启采集"
                        );
                    }
                    if !reuse_current {
                        let navigation = driver.navigate(url.as_str()).await;
                        security.check()?;
                        navigation?;
                        pause(config, cancel).await?;
                    }
                    security.check()?;
                    let cards = read_job_cards(driver, &security, cancel).await?;
                    let actual = driver.eval("return location.href", json!([])).await?;
                    target.check_url(actual.as_str().context("无法确认搜索页面")?)?;
                    Ok(cards)
                })
                .await?,
        );
        let mut no_new = 0;
        if initial_cards.as_ref().is_some_and(Vec::is_empty) {
            let band_name = bands
                .get(search_index % variants)
                .map(|band| band.name.as_str())
                .unwrap_or("不限");
            persistence::event(&state.pool,task,None,"search_empty",json!({"message":format!("关键词“{keyword}”、薪资“{band_name}”没有职位，继续下一项有限搜索"),"keyword_index":keyword_index+1,"salary_band":bands.get(search_index%variants)})).await?;
            if (search_index + 1) % variants == 0 {
                *scrolls_used = 0;
            }
            continue;
        }
        for scroll in 0..config.max_scrolls {
            check_cancel(cancel)?;
            security.check()?;
            let cards = if let Some(cards) = initial_cards.take() {
                cards
            } else {
                read_job_cards(driver, &security, cancel).await?
            };
            tracing::info!(
                keyword_index = keyword_index + 1,
                scroll = scroll + 1,
                list_cards = cards.len(),
                round_limit = config.max_jobs,
                round_identified = seen.len(),
                round_saved = counts.saved,
                "已识别列表卡片元数据，将按本轮剩余额度读取详情"
            );
            let before = seen.len();
            for card in cards {
                check_cancel(cancel)?;
                security.check()?;
                if seen.len() >= config.max_jobs {
                    break;
                }
                if card
                    .url
                    .as_deref()
                    .and_then(job_id_from_url)
                    .is_some_and(|id| seen.contains(&id))
                {
                    continue;
                }
                let (href, inline_value) = match (card.inline, card.url) {
                    (false, Some(href)) => (href, None),
                    (_, expected) => {
                        let (href, value) = driver
                            .log
                            .step(
                                "open_job_card",
                                "打开并读取当前职位卡片",
                                "matching_job_detail_read",
                                expected.as_deref(),
                            )
                            .run(async {
                                ensure!(
                                    driver.eval(CLICK_CARD, json!([card.index])).await? == true,
                                    "职位卡片已变化，本轮停止，请重新采集"
                                );
                                pause(config, cancel).await?;
                                security.check()?;
                                let detail =
                                    read_inline_card(driver, expected.as_deref(), seen).await;
                                security.check()?;
                                detail
                            })
                            .await?;
                        (href, Some(value))
                    }
                };
                if let Some(id) = job_id_from_url(&href)
                    && seen.insert(id)
                {
                    counts.total += 1;
                    if let Some(value) = inline_value {
                        store_collected_job(&context, config, &blacklist, &href, value, counts)
                            .await?;
                    } else {
                        urls.push(href);
                        counts.progress(state, task, "collecting_links").await?;
                    }
                }
            }
            if seen.len() == before {
                no_new += 1;
            } else {
                no_new = 0;
            }
            if no_new >= 2 || seen.len() >= config.max_jobs {
                break;
            }
            if *scrolls_used >= config.max_scrolls.saturating_sub(1) {
                break;
            }
            *scrolls_used += 1;
            driver
                .log
                .step(
                    "scroll_job_list",
                    "滚动搜索列表并等待加载",
                    "job_list_ready",
                    None,
                )
                .run(async {
                    driver
                        .eval(
                            "window.scrollBy(0,Math.floor(window.innerHeight*0.9)); return true;",
                            json!([]),
                        )
                        .await?;
                    pause(config, cancel).await?;
                    security.check()?;
                    Ok(())
                })
                .await?;
        }
        if (search_index + 1) % variants == 0 {
            *scrolls_used = 0;
        }
    }
    *checkpoint_search = search_count;
    ensure!(!seen.is_empty(), "未取得可验证的职位标识，不能可靠落库");
    for (index, url) in urls.iter().enumerate().skip(resume_detail_index) {
        check_cancel(cancel)?;
        security.check()?;
        tracing::info!(index = index + 1, total = urls.len(), "正在读取职位详情");
        counts.progress(state, task, "reading_detail").await?;
        let detail = driver
            .log
            .step(
                "open_job_detail",
                "进入目标职位并读取详情",
                "matching_job_detail_read",
                Some(url),
            )
            .run(async {
                if !(resume_detail && index == resume_detail_index) {
                    let navigation = driver.navigate(url).await;
                    security.check()?;
                    navigation?;
                    pause(config, cancel).await?;
                }
                security.check()?;
                require_collection_login(&driver.status().await?)?;
                let detail = read_detail(driver, url, false).await;
                security.check()?;
                detail
            })
            .await;
        let value = match detail {
            Ok(value) => value,
            Err(error) => {
                if super::browser_log::error_code(&error) == "BOSS_SECURITY_VERIFICATION_REQUIRED" {
                    return Err(error);
                }
                counts.failed += 1;
                counts.progress(state, task, "failed").await?;
                persistence::event(
                    &state.pool,
                    task,
                    None,
                    "collection_failed",
                    json!({"url":super::browser_log::safe_url(url),"error":error.to_string()}),
                )
                .await?;
                return Err(error);
            }
        };
        store_collected_job(&context, config, &blacklist, url, value, counts).await?;
        *detail_index = index + 1;
    }
    ensure!(counts.saved > 0, "没有职位通过完整性校验，请查看任务事件");
    counts.progress(state, task, "completed").await?;
    tracing::info!(
        round_limit = config.max_jobs,
        identified = counts.total,
        saved = counts.saved,
        fresh = counts.fresh,
        failed = counts.failed,
        "职位采集完成"
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/browser.rs"]
mod tests;
