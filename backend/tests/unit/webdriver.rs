use super::*;
use axum::{Json, Router, routing::get};
use std::sync::Arc;

async fn unused_url() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

#[tokio::test]
async fn reuses_external_driver_without_starting_or_stopping_it() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new().route(
        "/status",
        get(|| async { Json(serde_json::json!({"value":{"ready":true}})) }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let process = WebDriverProcess::new(Some(PathBuf::from("/missing-driver-must-not-run")));
    process.ensure_running(&base).await.unwrap();
    assert!(process.child.lock().await.is_none());
    process.shutdown().await;
    assert!(
        ready(
            &reqwest::Client::builder().no_proxy().build().unwrap(),
            &base
        )
        .await
        .unwrap()
    );
    server.abort();
}

#[tokio::test]
async fn refuses_missing_driver_and_unrelated_listener_without_spawning() {
    let process = WebDriverProcess::new(Some(PathBuf::from("/missing-driver-must-not-run")));
    let error = process
        .ensure_running(&unused_url().await)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<DependencyError>().unwrap().code,
        "WEBDRIVER_NOT_INSTALLED"
    );
    assert!(!error.to_string().contains("start-chromedriver.sh"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route("/status", get(|| async { "other service" })),
        )
        .await
        .unwrap()
    });
    let error = process.ensure_running(&base).await.unwrap_err();
    assert_eq!(
        error.downcast_ref::<DependencyError>().unwrap().code,
        "WEBDRIVER_INVALID_RESPONSE"
    );
    assert!(process.child.lock().await.is_none());
    process.prevent_launches();
    assert!(
        process
            .ensure_running(&base)
            .await
            .unwrap_err()
            .to_string()
            .contains("服务正在关闭")
    );
    server.abort();
}

// Run this same test binary as an isolated fake driver process, without Node, Python or Chrome.
#[test]
fn fake_driver_child() {
    let Ok(port) = std::env::var("GET_JOBS_FAKE_DRIVER_PORT") else {
        return;
    };
    let marker = std::env::var("GET_JOBS_FAKE_DRIVER_MARKER").unwrap();
    use std::io::Write;
    writeln!(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(marker)
            .unwrap(),
        "started"
    )
    .unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}"))
            .await
            .unwrap();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let app = Router::new().route("/status", get(move || {
            let calls = calls.clone();
            async move { Json(serde_json::json!({"value":{"ready":calls.fetch_add(1, Ordering::SeqCst) > 0}})) }
        }));
        axum::serve(listener, app).await.unwrap();
    });
}

#[cfg(unix)]
#[tokio::test]
async fn login_trigger_starts_once_restarts_after_exit_and_reaps_owned_process() {
    use std::os::unix::fs::PermissionsExt;
    let directory =
        std::env::temp_dir().join(format!("get-jobs-managed-driver-{}", crate::model::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let directory = std::fs::canonicalize(directory).unwrap();
    let marker = directory.join("starts");
    let script = directory.join("driver");
    let shell_quote =
        |path: &std::path::Path| format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"));
    let executable = std::env::current_exe().unwrap();
    let content = format!(
        "#!/bin/sh\nGET_JOBS_FAKE_DRIVER_PORT=\"${{1#--port=}}\" GET_JOBS_FAKE_DRIVER_MARKER={} exec {} --exact service::webdriver::tests::fake_driver_child --nocapture --test-threads=1\n",
        shell_quote(&marker),
        shell_quote(&executable)
    );
    std::fs::write(&script, content).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let process = Arc::new(WebDriverProcess::new(Some(script)));
    assert!(
        !marker.exists(),
        "constructing server state must not start a driver"
    );
    let base = unused_url().await;
    let (first, second) =
        tokio::join!(process.ensure_running(&base), process.ensure_running(&base));
    first.unwrap();
    second.unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    process
        .child
        .lock()
        .await
        .as_mut()
        .unwrap()
        .kill()
        .await
        .unwrap();
    process.ensure_running(&base).await.unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 2);
    process.shutdown().await;
    assert!(process.child.lock().await.is_none());
    assert!(
        !ready(
            &reqwest::Client::builder().no_proxy().build().unwrap(),
            &base
        )
        .await
        .unwrap()
    );
    assert!(process.ensure_running(&base).await.is_err());
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
#[ignore = "requires CHROMEDRIVER_SMOKE_BINARY; starts only an isolated driver, never Chrome or Boss"]
async fn installed_driver_lifecycle_smoke() {
    let binary = PathBuf::from(
        std::env::var("CHROMEDRIVER_SMOKE_BINARY").expect("provide an installed driver path"),
    );
    assert!(binary.is_file());
    let process = WebDriverProcess::new(Some(binary));
    let base = unused_url().await;
    process.ensure_running(&base).await.unwrap();
    assert!(process.child.lock().await.is_some());
    process.shutdown().await;
    assert!(
        !ready(
            &reqwest::Client::builder().no_proxy().build().unwrap(),
            &base
        )
        .await
        .unwrap()
    );
}
