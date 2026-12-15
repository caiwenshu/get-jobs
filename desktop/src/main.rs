//! Native host owns the HTTP listener, database and account browsers in one process.
use anyhow::{Context, Result, ensure};
use get_jobs::{
    AppState,
    config::{BrowserEngine, Settings},
};
use std::{
    fs::File,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tracing_subscriber::{Layer, layer::SubscriberExt, util::SubscriberInitExt};

struct Runtime {
    state: AppState,
    server: tokio::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    stopping: AtomicBool,
    shutdown_complete: AtomicBool,
    _instance: File,
    _log: tracing_appender::non_blocking::WorkerGuard,
}

impl Runtime {
    async fn stop(&self) {
        self.state.shutdown.cancel();
        self.state.prevent_browser_launches();
        self.state.executions.close();
        if tokio::time::timeout(Duration::from_secs(30), self.state.executions.wait())
            .await
            .is_err()
        {
            tracing::warn!("等待任务退出超时，未确认的投递仍保留占位，请下次人工核对");
        }
        let _ = tokio::time::timeout(Duration::from_secs(10), self.state.close_browsers()).await;
        if let Some(server) = self.server.lock().await.take() {
            // A stale keep-alive connection must not keep the desktop process alive.
            if tokio::time::timeout(Duration::from_secs(3), server)
                .await
                .is_err()
            {
                tracing::warn!("等待本机 HTTP 服务退出超时");
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(3), self.state.pool.close()).await;
        self.shutdown_complete.store(true, Ordering::SeqCst);
    }
}

async fn start(
    data: PathBuf,
    resources: PathBuf,
    logs: PathBuf,
    handle: tauri::AppHandle,
) -> Result<(Arc<Runtime>, String)> {
    std::fs::create_dir_all(&data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700))?;
    }
    let instance = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("desktop.lock"))?;
    instance
        .try_lock()
        .context("Get Jobs 已经运行，请切换到已打开的窗口")?;
    std::fs::create_dir_all(&logs)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o700))?;
    }
    let writer = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("get-jobs")
        .filename_suffix("log")
        .max_log_files(14)
        .build(&logs)?;
    let (writer, guard) = tracing_appender::non_blocking(writer);
    let mut diagnostic_info = get_jobs::diagnostics::RuntimeInfo::current();
    diagnostic_info.app_version = env!("CARGO_PKG_VERSION").into();
    diagnostic_info.build_epoch = option_env!("GET_JOBS_BUILD_EPOCH").and_then(|v| v.parse().ok());
    diagnostic_info.browser_version = std::fs::read(resources.join("browser-manifest.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|v| v["version"].as_str().map(str::to_owned));
    #[cfg(target_os = "macos")]
    {
        diagnostic_info.os_version = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .filter(|v| v.status.success())
            .and_then(|v| String::from_utf8(v.stdout).ok())
            .map(|s| s.trim().to_owned());
    }
    let diagnostics =
        get_jobs::diagnostics::Recorder::new(data.join("diagnostics"), diagnostic_info)?;
    let ordinary_log = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(writer)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,get_jobs::ai_io=off".into()),
        );
    tracing_subscriber::registry()
        .with(ordinary_log)
        .with(
            diagnostics
                .clone()
                .with_filter(tracing_subscriber::filter::filter_fn(
                    get_jobs::diagnostics::recording_enabled,
                )),
        )
        .try_init()
        .map_err(|_| anyhow::anyhow!("诊断日志初始化失败"))?;
    tracing::info!(
        event = "desktop_start_stage",
        stage = "resources",
        "检查桌面资源"
    );
    let frontend = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../frontend/dist")
    } else {
        resources.join("frontend")
    };
    let chrome = resources
        .join("browser/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    tracing::info!(
        event = "desktop_resource_check",
        frontend_present = frontend.join("index.html").is_file(),
        browser_present = chrome.is_file(),
        "桌面资源检查"
    );
    ensure!(
        frontend.join("index.html").is_file(),
        "桌面资源缺少前端，请重新构建安装包"
    );
    ensure!(
        chrome.is_file(),
        "桌面资源缺少浏览器，请先运行 desktop/scripts/prepare-browser.mjs 并重新构建"
    );
    let config = Settings {
        database_url: format!("sqlite://{}", data.join("jobs.sqlite3").display()),
        database_max_connections: 4,
        database_acquire_timeout: Duration::from_secs(10),
        http_bind: "127.0.0.1:0".parse()?,
        data_dir: data,
        webdriver_url: "http://127.0.0.1:9515".into(),
        webdriver_binary: None,
        browser_engine: BrowserEngine::Cdp,
        chrome_binary: Some(chrome),
    };
    tracing::info!(
        event = "desktop_start_stage",
        stage = "database",
        "连接本地数据库"
    );
    let pool = get_jobs::db::connect(&config).await?;
    let mut state = AppState::from_settings(pool, &config)?;
    state.diagnostics = Some(diagnostics);
    state.diagnostic_exporter = Some(Arc::new(move |bundle| {
        let handle = handle.clone();
        Box::pin(async move {
            let name = bundle.filename();
            let selected = tauri::async_runtime::spawn_blocking(move || {
                handle
                    .dialog()
                    .file()
                    .add_filter("JSON诊断文件", &["json"])
                    .set_file_name(name)
                    .blocking_save_file()
            })
            .await?;
            let Some(selected) = selected else {
                return Ok(None);
            };
            let path = selected.into_path().context("请选择本机可写目录")?;
            tauri::async_runtime::spawn_blocking(move || {
                get_jobs::diagnostics::write_export(&path, &bundle)?;
                Ok(Some(path))
            })
            .await?
        })
    }));
    tracing::info!(
        event = "desktop_start_stage",
        stage = "server",
        "启动本机管理服务"
    );
    let listener = tokio::net::TcpListener::bind(config.http_bind).await?;
    let url = format!("http://{}", listener.local_addr()?);
    let cancel = state.shutdown.clone();
    let app = get_jobs::router_with_frontend(state.clone(), frontend);
    let server = tauri::async_runtime::spawn(async move {
        if let Err(error) = axum::serve(listener, app)
            .with_graceful_shutdown(cancel.cancelled_owned())
            .await
        {
            tracing::error!(%error, "本机管理服务已停止");
        }
    });
    tracing::info!(address=%url, "桌面版已启动，SQLite、本机服务与浏览器由应用管理");
    Ok((
        Arc::new(Runtime {
            state,
            server: tokio::sync::Mutex::new(Some(server)),
            stopping: AtomicBool::new(false),
            shutdown_complete: AtomicBool::new(false),
            _instance: instance,
            _log: guard,
        }),
        url,
    ))
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let result = (|| -> Result<()> {
                let override_dir = std::env::var_os("GET_JOBS_DESKTOP_DATA_DIR").map(PathBuf::from);
                if let Some(path) = &override_dir {
                    ensure!(
                        path.is_absolute(),
                        "GET_JOBS_DESKTOP_DATA_DIR 必须为绝对路径"
                    );
                }
                let data = override_dir.clone().unwrap_or(app.path().app_data_dir()?);
                let logs = override_dir
                    .map(|path| path.join("logs"))
                    .unwrap_or(app.path().app_log_dir()?);
                let resources = if cfg!(debug_assertions) {
                    // Development still uses explicit paths and never the user's MySQL .env.
                    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
                    let dev = root.join("resources");
                    std::fs::create_dir_all(&dev)?;
                    dev
                } else {
                    app.path().resource_dir()?
                };
                let (runtime, url) = tauri::async_runtime::block_on(start(
                    data,
                    resources,
                    logs,
                    app.handle().clone(),
                ))?;
                app.manage(runtime.clone());
                let origin = url.clone();
                WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                    .title("Get Jobs · 求职工作台")
                    .inner_size(1380., 900.)
                    .min_inner_size(1000., 680.)
                    // Keep platform links outside the management WebView. No Tauri IPC is exposed.
                    .on_navigation(move |target| {
                        if target.as_str().starts_with(&format!("{origin}/")) {
                            return true;
                        }
                        open_link(target);
                        false
                    })
                    .on_new_window(|target, _| {
                        open_link(&target);
                        tauri::webview::NewWindowResponse::Deny
                    })
                    .build()?;
                Ok(())
            })();
            if let Err(error) = result {
                tracing::error!(
                    event = "desktop_start_failed",
                    error_code = "DESKTOP_START_FAILED",
                    "桌面启动未完成，详细原因见本机对话框"
                );
                let handle = app.handle().clone();
                app.dialog()
                    .message(format!("{error:#}"))
                    .title("Get Jobs 启动失败")
                    .show(move |_| handle.exit(1));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("无法初始化桌面应用");
    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, .. } = event
            && let Some(runtime) = app.try_state::<Arc<Runtime>>()
        {
            if runtime.shutdown_complete.load(Ordering::SeqCst) {
                return;
            }
            api.prevent_exit();
            if runtime.stopping.swap(true, Ordering::SeqCst) {
                return;
            }
            let runtime = runtime.inner().clone();
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                runtime.stop().await;
                handle.exit(0);
            });
        }
    });
}

fn open_link(url: &tauri::Url) {
    if matches!(url.scheme(), "https" | "http")
        && url.username().is_empty()
        && url.password().is_none()
    {
        // Exact URL is an argument, never interpreted by a shell.
        let _ = std::process::Command::new("/usr/bin/open")
            .arg(url.as_str())
            .spawn();
    }
}
