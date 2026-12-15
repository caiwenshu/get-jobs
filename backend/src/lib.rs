use crate::db::DbPool;
pub mod ai;
pub mod ai_keys;
pub mod api;
mod common;
pub mod db;
pub mod delivery_types;
#[cfg(all(feature = "desktop", target_os = "macos"))]
pub mod desktop;
#[cfg(feature = "developer-transfer")]
pub mod developer_transfer;
pub mod diagnostics;
pub mod model;
pub mod service;
pub use api::{router, router_with_frontend};
pub use common::{config, error};

use service::browser::Driver;
use service::chrome_cdp::ChromeProcess;
use service::webdriver::WebDriverProcess;

use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

type BrowserSlot = Arc<Mutex<Option<Driver>>>;
#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub accounts: db::AccountRepository,
    pub configs: db::ConfigRepository,
    pub jobs: db::JobRepository,
    pub resumes: db::ResumeRepository,
    pub resume_profiles: db::ResumeProfileRepository,
    pub blacklists: db::BlacklistRepository,
    pub tasks: db::TaskRepository,
    pub events: db::EventRepository,
    pub matches: db::MatchRepository,
    pub cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    pub(crate) verifications: Arc<Mutex<HashMap<String, service::verification::RequestSender>>>,
    pub executions: TaskTracker,
    pub shutdown: CancellationToken,
    pub ai_keys: ai_keys::Store,
    pub diagnostics: Option<diagnostics::Recorder>,
    pub diagnostic_exporter: Option<diagnostics::Exporter>,
    browsers: Arc<Mutex<HashMap<String, BrowserSlot>>>,
    pub data_dir: PathBuf,
    pub webdriver_url: String,
    pub browser_engine: config::BrowserEngine,
    driver_process: Arc<WebDriverProcess>,
    pub(crate) chrome_process: Arc<ChromeProcess>,
    pub(crate) csrf: String,
}
impl AppState {
    /// 使用默认本机配置构造共享句柄；不读取环境或执行SQL。
    pub fn new(pool: DbPool) -> anyhow::Result<Self> {
        Self::with_runtime(
            pool,
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data"),
            "http://127.0.0.1:9515".into(),
            None,
            config::BrowserEngine::default(),
            None,
        )
    }
    pub fn from_settings(pool: DbPool, settings: &config::Settings) -> anyhow::Result<Self> {
        Self::with_runtime(
            pool,
            settings.data_dir.clone(),
            settings.webdriver_url.clone(),
            settings.webdriver_binary.clone(),
            settings.browser_engine,
            settings.chrome_binary.clone(),
        )
    }
    fn with_runtime(
        pool: DbPool,
        data_dir: PathBuf,
        webdriver_url: String,
        webdriver_binary: Option<PathBuf>,
        browser_engine: config::BrowserEngine,
        chrome_binary: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self {
            accounts: db::AccountRepository::new(pool.clone()),
            configs: db::ConfigRepository::new(pool.clone()),
            jobs: db::JobRepository::new(pool.clone()),
            resumes: db::ResumeRepository::new(pool.clone()),
            resume_profiles: db::ResumeProfileRepository::new(pool.clone()),
            blacklists: db::BlacklistRepository::new(pool.clone()),
            tasks: db::TaskRepository::new(pool.clone()),
            events: db::EventRepository::new(pool.clone()),
            matches: db::MatchRepository::new(pool.clone()),
            ai_keys: ai_keys::Store::new(pool.clone()),
            pool,
            data_dir,
            webdriver_url,
            browser_engine,
            driver_process: Arc::new(WebDriverProcess::new(webdriver_binary)),
            chrome_process: Arc::new(ChromeProcess::new(chrome_binary)),
            cancels: Default::default(),
            verifications: Default::default(),
            browsers: Default::default(),
            executions: TaskTracker::new(),
            shutdown: CancellationToken::new(),
            diagnostics: None,
            diagnostic_exporter: None,
            csrf: model::id(),
        })
    }
    pub async fn browser_slot(&self, account_id: &str) -> BrowserSlot {
        self.browsers
            .lock()
            .await
            .entry(account_id.into())
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone()
    }

    pub async fn ensure_webdriver(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.shutdown.is_cancelled(),
            "服务正在关闭，请稍后重新打开账户浏览器"
        );
        self.driver_process
            .ensure_running(&self.webdriver_url)
            .await
    }

    pub fn prevent_browser_launches(&self) {
        self.driver_process.prevent_launches();
        self.chrome_process.prevent_launches();
    }

    pub async fn close_browsers(&self) {
        self.prevent_browser_launches();
        let slots: Vec<_> = self.browsers.lock().await.values().cloned().collect();
        for slot in slots {
            if let Ok(mut driver) = slot.try_lock()
                && let Some(driver) = driver.take()
            {
                let _ = driver.close().await;
            }
        }
        self.driver_process.shutdown().await;
        self.chrome_process.shutdown().await;
    }
}

/// Ctrl+C或SIGTERM只通知当前进程关闭，不扫描或修正数据库历史任务。
pub async fn shutdown_signal() -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! { result=tokio::signal::ctrl_c()=>result?, _=terminate.recv()=>{} }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}
