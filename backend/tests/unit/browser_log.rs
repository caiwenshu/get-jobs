use super::*;
use std::io::Write;

#[test]
fn diagnostics_remove_credentials_queries_and_fragments() {
    let address = "https://private-user:private-password@www.zhipin.com/web/passport/zp/security.html?token=private-token#private-fragment";
    assert_eq!(
        safe_url(address),
        "https://www.zhipin.com/web/passport/zp/security.html"
    );
    assert_eq!(safe_url("data:text/plain,private-resume"), "unknown");
    assert_eq!(safe_url("not a url private-token"), "unknown");
    let log = Arc::new(BrowserLog::default());
    log.begin_task("task-1");
    log.page(Some(address), Some("complete"), Some("verification"));
    let mut step = log.step("open_search", "打开搜索", "job_list_ready", Some(address));
    step.fail(&DependencyError::new("BOSS_SECURITY_VERIFICATION_REQUIRED", "平台安全校验").into());
    let failure = log.failure_for("task-1").unwrap().to_string();
    assert!(!failure.contains("private-"));
    assert_eq!(log.snapshot().page_kind, "verification");
    assert!(log.failure_for("another-task").is_none());
    log.begin_task("task-2");
    assert!(log.failure_for("task-2").is_none());
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

#[test]
fn invalid_page_payload_is_not_copied_into_diagnostics() {
    let log = Arc::new(BrowserLog::default());
    log.begin_task("task-1");
    let error = serde_json::from_value::<Vec<u32>>(json!("private-resume-and-job-description"))
        .unwrap_err();
    let mut step = log.step("read_job_cards", "读取卡片", "job_list_with_cards", None);
    step.fail(&error.into());
    let failure = log.failure_for("task-1").unwrap();
    assert_eq!(failure["error_code"], "INVALID_PAGE_DATA");
    assert!(!failure.to_string().contains("private-resume"));
}
impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[test]
fn emitted_logs_show_expected_actual_step_and_error_without_tokens() {
    // Match production's global subscriber without racing other tests' thread-local callsites.
    if std::env::var_os("GET_JOBS_LOG_CAPTURE_CHILD").is_none() {
        let output=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","service::browser_log::tests::emitted_logs_show_expected_actual_step_and_error_without_tokens","--nocapture"])
            .env("GET_JOBS_LOG_CAPTURE_CHILD","1").output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    }
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    {
        let log = Arc::new(BrowserLog::default());
        let mut step = log.step(
            "open_search",
            "打开搜索",
            "job_list_ready",
            Some("https://www.zhipin.com/web/geek/jobs?query=private-query"),
        );
        log.navigation(
            "https://www.zhipin.com/web/passport/zp/security.html?token=private-token",
            "Page.frameNavigated",
            true,
        );
        step.fail(
            &DependencyError::new("BOSS_SECURITY_VERIFICATION_REQUIRED", "平台要求人工处理").into(),
        );
    }
    let output = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    for expected in [
        "browser_step",
        "browser_navigation",
        "open_search",
        "job_list_ready",
        "actual_url=",
        "duration_ms=",
        "BOSS_SECURITY_VERIFICATION_REQUIRED",
        "result=\"failed\"",
    ] {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
    assert!(!output.contains("private-"));
}

#[tokio::test]
async fn nested_failures_keep_the_failing_child_and_restore_the_parent() {
    let log = Arc::new(BrowserLog::default());
    log.begin_task("task-1");
    let result: Result<()> = log
        .step("open_search", "打开搜索", "job_list_ready", None)
        .run(async {
            log.step("navigate", "页面导航", "document_ready", None)
                .run(async {
                    Err(DependencyError::new("WEBDRIVER_TIMEOUT", "等待页面超时").into())
                })
                .await
        })
        .await;
    assert_eq!(error_code(&result.unwrap_err()), "WEBDRIVER_TIMEOUT");
    let failure = log.failure_for("task-1").unwrap();
    assert_eq!(failure["step"], "open_search");
    assert_eq!(failure["cause"]["step"], "navigate");
    assert!(log.state.lock().unwrap().active.is_none());
}

#[tokio::test]
async fn cancelled_operations_record_the_interrupted_step() {
    let log = Arc::new(BrowserLog::default());
    log.begin_task("task-1");
    let mut pending = Box::pin(
        log.step("read_job_detail", "读取详情", "complete_jd", None)
            .run(std::future::pending::<Result<()>>()),
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(1), &mut pending)
            .await
            .is_err()
    );
    drop(pending);
    assert_eq!(log.failure_for("task-1").unwrap()["result"], "interrupted");
    assert!(log.state.lock().unwrap().active.is_none());
}

#[tokio::test]
async fn nested_cancellation_does_not_leave_an_active_parent() {
    let log = Arc::new(BrowserLog::default());
    log.begin_task("task-1");
    let mut pending = Box::pin(
        log.step("open_search", "打开搜索", "job_list_ready", None)
            .run(async {
                log.step("navigate", "页面导航", "document_ready", None)
                    .run(std::future::pending::<Result<()>>())
                    .await
            }),
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(1), &mut pending)
            .await
            .is_err()
    );
    drop(pending);
    assert!(log.state.lock().unwrap().active.is_none());
    let step = log.step("check_login", "检查登录", "login_state_known", None);
    assert!(step.info.parent_step_id.is_none());
}
