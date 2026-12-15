use anyhow::Result;
use get_jobs::{AppState, config::Settings, router};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::from_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env")).ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let config = Settings::from_env()?;
    let pool = get_jobs::db::connect(&config).await?;
    let address = config.http_bind;
    let state = AppState::from_settings(pool, &config)?;
    let closing = state.clone();
    let executions = state.executions.clone();
    let cleanup = state.clone();
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address,browser_engine=config.browser_engine.label(), "采集、评分与首次投递服务已启动；仅由管理端手动启动任务");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async move {
            if let Err(error) = get_jobs::shutdown_signal().await {
                tracing::error!(%error, "退出信号监听失败");
            }
            tracing::info!(
                event = "server_shutdown",
                close_reason = "server_exit",
                "服务退出，停止任务并关闭账户专属浏览器，登录目录保留"
            );
            closing.shutdown.cancel();
            closing.prevent_browser_launches();
            closing.executions.close();
        })
        .await?;
    let finished =
        tokio::time::timeout(std::time::Duration::from_secs(30), executions.wait()).await;
    let _ =
        tokio::time::timeout(std::time::Duration::from_secs(10), cleanup.close_browsers()).await;
    finished?;
    Ok(())
}
