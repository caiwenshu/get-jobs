use super::*;
use crate::error::ApiError;
use axum::{
    Json, Router,
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, post},
};

#[test]
fn resume_requires_matching_search_context_or_detail() {
    let search = ResumeTarget::Search {
        keyword: "Rust 工程师".into(),
        city: "101020100".into(),
        salary: None,
    };
    assert!(search.check_url("https://www.zhipin.com/web/geek/jobs?query=Rust%20%E5%B7%A5%E7%A8%8B%E5%B8%88&city=101020100").is_ok());
    for url in [
        "https://www.zhipin.com/",
        "https://www.zhipin.com/web/passport/zp/security.html",
        "https://www.zhipin.com/web/geek/jobs?query=Java&city=101020100",
        "https://www.zhipin.com/web/geek/jobs?query=Rust%20%E5%B7%A5%E7%A8%8B%E5%B8%88&city=101010100",
        "https://example.com/web/geek/jobs?query=Rust&city=101020100",
    ] {
        assert!(search.check_url(url).is_err());
    }
    let detail = ResumeTarget::Detail("https://www.zhipin.com/job_detail/expected.html".into());
    assert!(
        detail
            .check_url("https://www.zhipin.com/job_detail/expected.html?securityId=test-only")
            .is_ok()
    );
    assert!(
        detail
            .check_url("https://www.zhipin.com/job_detail/other.html")
            .is_err()
    );
    assert!(detail.check_url("https://www.zhipin.com/").is_err());
}

#[test]
fn salary_search_url_and_resume_require_the_exact_single_native_band() {
    let target = ResumeTarget::Search {
        keyword: "全栈 工程师".into(),
        city: "101270100".into(),
        salary: Some(boss_salary::Band {
            code: "6007".into(),
            name: "20-50K".into(),
            min_yuan: Some(20000),
            max_yuan: Some(50000),
        }),
    };
    let url = target.search_url().unwrap();
    assert!(target.check_url(url.as_str()).is_ok());
    assert_eq!(
        url.query_pairs().find(|(k, _)| k == "salary").unwrap().1,
        "6007"
    );
    for suffix in [
        "",
        "&salary=0",
        "&salary=6008",
        "&salary=6007%2C6008",
        "&salary=6007&salary=6008",
    ] {
        assert!(target.check_url(&format!("https://www.zhipin.com/web/geek/jobs?query=%E5%85%A8%E6%A0%88%20%E5%B7%A5%E7%A8%8B%E5%B8%88&city=101270100{suffix}")).is_err());
    }
    assert!(
        target.instructions()["message"]
            .as_str()
            .unwrap()
            .contains("20-50K")
    );
}

#[test]
fn multi_band_cursor_resumes_the_exact_keyword_and_salary_before_details() {
    let config = BossConfig {
        keywords: vec!["Rust".into(), "全栈".into()],
        ..Default::default()
    };
    let mut cursor = CollectionCursor::default();
    let bands = vec![
        boss_salary::Band {
            code: "61".into(),
            name: "10-20K".into(),
            min_yuan: Some(10000),
            max_yuan: Some(20000),
        },
        boss_salary::Band {
            code: "62".into(),
            name: "20-50K".into(),
            min_yuan: Some(20000),
            max_yuan: Some(50000),
        },
    ];
    cursor.salary_bands = Some(bands);
    cursor.search_index = 3;
    match cursor.target(&config).unwrap() {
        ResumeTarget::Search {
            keyword, salary, ..
        } => {
            assert_eq!(keyword, "全栈");
            assert_eq!(salary.unwrap().code, "62");
        }
        _ => panic!("expected fourth search"),
    }
    cursor.urls = vec!["https://www.zhipin.com/job_detail/current.html".into()];
    cursor.search_index = 4;
    assert!(matches!(
        cursor.target(&config).unwrap(),
        ResumeTarget::Detail(_)
    ));
}

async fn error_body(error: anyhow::Error) -> Value {
    let response = ApiError::from(error).into_response();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let bytes = axum::body::to_bytes(response.into_body(), 8192)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn collection_rejects_homepage_and_mismatched_inline_details() {
    assert!(check_list_url("https://www.zhipin.com/web/geek/jobs?query=Rust").is_ok());
    assert!(check_list_url("https://www.zhipin.com/").is_err());
    assert!(check_list_url("https://www.zhipin.com/chengdu/").is_err());
    assert!(check_list_url("https://evil.test/web/geek/jobs").is_err());
    let expected = "https://www.zhipin.com/job_detail/job-a.html";
    let home = json!({"page_url":"https://www.zhipin.com/","title":"首页推荐职位","description":"不能作为搜索结果"});
    assert!(check_detail_page(&home, expected, false).is_err());
    let stale = json!({"page_url":"https://www.zhipin.com/web/geek/jobs","job_url":"https://www.zhipin.com/job_detail/job-b.html"});
    assert!(check_detail_page(&stale, expected, true).is_err());
    let inline = json!({"page_url":"https://www.zhipin.com/web/geek/jobs","job_url":expected});
    assert!(check_detail_page(&inline, expected, true).is_ok());
    let detail = json!({"page_url":expected});
    assert!(check_detail_page(&detail, expected, false).is_ok());
    assert!(
        check_detail_page(
            &detail,
            "https://www.zhipin.com/job_detail/job-b.html",
            false
        )
        .is_err()
    );
    assert!(check_detail_page(&json!({}), expected, false).is_err());
}

#[tokio::test]
async fn account_restore_preserves_session_on_status_timeout() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    let failed = Arc::new(AtomicBool::new(false));
    let sessions = Arc::new(AtomicUsize::new(0));
    let created = sessions.clone();
    let failure = failed.clone();
    let app = Router::new()
        .route(
            "/status",
            axum::routing::get(|| async { Json(json!({"value":{"ready":true}})) }),
        )
        .route(
            "/session",
            post(move || {
                created.fetch_add(1, Ordering::SeqCst);
                async { Json(json!({"value":{"sessionId":"restore-test"}})) }
            }),
        )
        .route(
            "/session/restore-test/timeouts",
            post(|| async { Json(json!({"value":null})) }),
        )
        .route(
            "/session/restore-test/goog/cdp/execute",
            post(move |Json(body): Json<Value>| {
                let failure = failure.clone();
                async move {
                    let result = match body["cmd"].as_str().unwrap() {
                        "Runtime.disable" | "Page.bringToFront" => json!({}),
                        "Browser.getWindowForTarget" => json!({"bounds":{"windowState":"normal"}}),
                        "Runtime.evaluate" => {
                            if failure.load(Ordering::SeqCst) {
                                return Json(json!({"value":{"error":"timeout"}}));
                            }
                        json!({"result":{"value":{"url":"https://www.zhipin.com/web/geek/jobs?securityId=private-token","ready_state":"complete","login_state":"logged_in"}}})
                        }
                        method => panic!("unexpected command during account restore: {method}"),
                    };
                    Json(json!({"value":result}))
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let pool = crate::db::DbPoolOptions::new()
        .connect_lazy("sqlite::memory:")
        .unwrap();
    let mut state = AppState::new(pool).unwrap();
    state.browser_engine = crate::config::BrowserEngine::WebDriver;
    state.webdriver_url = base;
    state.data_dir = std::env::temp_dir().join(format!("get-jobs-restore-test-{}", id()));
    let mut slot = None;
    assert_eq!(
        prepare_account_browser(&state, "test-account", &mut slot)
            .await
            .unwrap(),
        "logged_in"
    );
    let snapshot = slot.as_ref().unwrap().log.snapshot();
    assert_eq!(snapshot.actual_url, "https://www.zhipin.com/web/geek/jobs");
    assert_eq!(snapshot.ready_state, "complete");
    assert_eq!(snapshot.login_state, "logged_in");
    failed.store(true, Ordering::SeqCst);
    let error = prepare_account_browser(&state, "test-account", &mut slot)
        .await
        .unwrap_err();
    assert_eq!(error_body(error).await["code"], "WEBDRIVER_TIMEOUT");
    assert!(
        slot.is_some(),
        "a timeout must not discard the existing session"
    );
    assert_eq!(
        sessions.load(Ordering::SeqCst),
        1,
        "a timeout must not create another session"
    );
    state.shutdown.cancel();
    assert!(
        prepare_account_browser(&state, "test-account", &mut slot)
            .await
            .unwrap_err()
            .to_string()
            .contains("服务正在关闭")
    );
    server.abort();
    std::fs::remove_dir_all(state.data_dir).unwrap();
}

#[tokio::test]
async fn missing_driver_preserves_actionable_error_instead_of_generic_502() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let profile = std::env::temp_dir().join(format!("get-jobs-driver-test-{}", id()));
    let error = Driver::connect(&format!("http://{address}"), &profile)
        .await
        .err()
        .unwrap();
    let body = error_body(error.context("打开账户浏览器失败")).await;
    assert_eq!(body["code"], "WEBDRIVER_UNAVAILABLE");
    assert!(body["error"].as_str().unwrap().contains("再次点击扫码登录"));
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains(&address.port().to_string())
    );
    assert!(body["request_id"].is_string());
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn incompatible_session_and_invalid_payload_have_safe_diagnostics() {
    for (payload, expected_code) in [
        (json!({"value":{"error":"session not created","message":"This version of ChromeDriver only supports Chrome version 157; private-path secret-token"}}).to_string(), "WEBDRIVER_VERSION_MISMATCH"),
        (json!({"value":{"error":"session not created","message":"user data directory is already in use: private-path secret-token"}}).to_string(), "WEBDRIVER_PROFILE_IN_USE"),
        (json!({"value":{"error":"session not created","message":"Chrome instance exited. private-path secret-token"}}).to_string(), "WEBDRIVER_CHROME_EXITED"),
        ("<html>private-path secret-token</html>".into(), "WEBDRIVER_INVALID_RESPONSE"),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route("/session", post(move || async move { (StatusCode::INTERNAL_SERVER_ERROR, payload) }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let profile = std::env::temp_dir().join(format!("get-jobs-driver-test-{}", id()));
        let error = Driver::connect(&format!("http://{address}"), &profile).await.err().unwrap();
        let body = error_body(error).await;
        assert_eq!(body["code"], expected_code);
        assert!(!body.to_string().contains("private-path"));
        assert!(!body.to_string().contains("secret-token"));
        server.abort();
        std::fs::remove_dir_all(profile).unwrap();
    }
}

#[tokio::test]
async fn cdp_navigation_waits_for_new_document_and_preserves_account_profile() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    let disabled = Arc::new(AtomicBool::new(false));
    let d = disabled.clone();
    let navigations = Arc::new(AtomicUsize::new(0));
    let n = navigations.clone();
    let polls = Arc::new(AtomicUsize::new(0));
    let p = polls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let profile = std::env::temp_dir().join(format!("get-jobs-cdp-test-{}", id()));
    std::fs::create_dir_all(&profile).unwrap();
    let expected_profile = std::fs::canonicalize(&profile).unwrap();
    let app=Router::new()
        .route("/session",post(move |Json(body):Json<Value>|async move {
            assert!(body["capabilities"]["alwaysMatch"]["goog:chromeOptions"]["args"].as_array().unwrap().contains(&json!(format!("--user-data-dir={}",expected_profile.display()))));
            Json(json!({"value":{"sessionId":"cdp-test"}}))
        }))
        .route("/session/cdp-test/timeouts",post(||async {Json(json!({"value":null}))}))
        .route("/session/cdp-test/goog/cdp/execute",post(move |Json(body):Json<Value>|{
            let d=d.clone();let n=n.clone();let p=p.clone();async move {
                let result=match body["cmd"].as_str().unwrap() {
                    "Runtime.disable"=>{d.store(true,Ordering::SeqCst);json!({})},
                    "Page.navigate"=>{assert!(d.load(Ordering::SeqCst));assert_eq!(body["params"]["url"],"https://www.zhipin.com/web/geek/jobs");n.fetch_add(1,Ordering::SeqCst);json!({"frameId":"main","loaderId":"new"})},
                    "Page.getFrameTree"=>{
                        let poll=p.fetch_add(1,Ordering::SeqCst);
                        json!({"frameTree":{"frame":{"id":"main","loaderId":if n.load(Ordering::SeqCst)==0||poll<2{"old"}else{"new"}}}})
                    },
                    "Runtime.evaluate"=>{assert!(p.load(Ordering::SeqCst)>=3,"must not read previous job DOM");assert_eq!(body["params"]["awaitPromise"],true);json!({"result":{"value":"complete"}})},
                    other=>panic!("unexpected command: {other}"),
                };
                Json(json!({"value":result}))
            }
        }))
        .route("/session/cdp-test",delete(||async {Json(json!({"value":null}))}));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let driver = Driver::connect(&format!("http://{address}"), &profile)
        .await
        .unwrap();
    driver
        .navigate("https://www.zhipin.com/web/geek/jobs")
        .await
        .unwrap();
    assert_eq!(navigations.load(Ordering::SeqCst), 1);
    assert!(disabled.load(Ordering::SeqCst));
    assert!(polls.load(Ordering::SeqCst) >= 3);
    driver.close().await.unwrap();
    assert!(profile.is_dir());
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn login_observes_delayed_blank_and_never_loops_navigation() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    for (target, blank_after, expected_code) in [
        ("https://www.zhipin.com/web/user/", None, None),
        (
            "https://www.zhipin.com/web/user/",
            Some(2),
            Some("WEBDRIVER_PAGE_BLANK"),
        ),
        ("about:blank", None, Some("WEBDRIVER_PAGE_BLANK")),
        (
            "https://example.com/",
            None,
            Some("WEBDRIVER_NAVIGATION_FAILED"),
        ),
    ] {
        let navigations = Arc::new(AtomicUsize::new(0));
        let n = navigations.clone();
        let reads = Arc::new(AtomicUsize::new(0));
        let r = reads.clone();
        let disabled = Arc::new(AtomicBool::new(false));
        let d = disabled.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app=Router::new()
            .route("/session",post(||async {Json(json!({"value":{"sessionId":"login-test"}}))}))
            .route("/session/login-test/timeouts",post(||async {Json(json!({"value":null}))}))
            .route("/session/login-test/goog/cdp/execute",post(move |Json(body):Json<Value>|{
                let n=n.clone();let r=r.clone();let d=d.clone();async move {
                    let result=match body["cmd"].as_str().unwrap() {
                        "Runtime.disable"=>{d.store(true,Ordering::SeqCst);json!({})},
                        "Browser.getWindowForTarget"=>json!({"windowId":1,"bounds":{"windowState":"normal"}}),
                        "Page.bringToFront"=>json!({}),
                        "Page.navigate"=>{assert!(d.load(Ordering::SeqCst));assert_eq!(body["params"]["url"],"https://www.zhipin.com/web/user/");n.fetch_add(1,Ordering::SeqCst);json!({"frameId":"main","loaderId":"new"})},
                        "Page.getFrameTree"=>json!({"frameTree":{"frame":{"id":"main","loaderId":if n.load(Ordering::SeqCst)>0{"new"}else{"old"}}}}),
                        "Runtime.evaluate"=>{
                            let expr=body["params"]["expression"].as_str().unwrap();assert!(d.load(Ordering::SeqCst));
                            let value=if expr.contains("return document.readyState"){"complete"}else{
                                assert!(expr.contains("return location.href"));let read=r.fetch_add(1,Ordering::SeqCst);
                                if n.load(Ordering::SeqCst)==0 || blank_after.is_some_and(|after|read>=after){"about:blank"}else{target}
                            };
                            json!({"result":{"value":value}})
                        },
                        other=>panic!("unexpected command: {other}"),
                    };Json(json!({"value":result}))
                }
            }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let profile = std::env::temp_dir().join(format!("get-jobs-login-test-{}", id()));
        let driver = Driver::connect(&format!("http://{address}"), &profile)
            .await
            .unwrap();
        let result = driver.open_login().await;
        if let Some(code) = expected_code {
            assert_eq!(error_body(result.unwrap_err()).await["code"], code);
        } else {
            result.unwrap();
            assert!(reads.load(Ordering::SeqCst) > 1);
        }
        assert_eq!(navigations.load(Ordering::SeqCst), 1);
        server.abort();
        std::fs::remove_dir_all(profile).unwrap();
    }
}

#[tokio::test]
async fn cdp_script_failures_do_not_expose_exception_details() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app=Router::new()
        .route("/session",post(||async {Json(json!({"value":{"sessionId":"script-test"}}))}))
        .route("/session/script-test/timeouts",post(||async {Json(json!({"value":null}))}))
        .route("/session/script-test/goog/cdp/execute",post(|Json(body):Json<Value>|async move {
            Json(json!({"value":if body["cmd"]=="Runtime.disable"{json!({})}else{json!({"exceptionDetails":{"text":"private-path secret-token"}})}}))
        }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let profile = std::env::temp_dir().join(format!("get-jobs-script-test-{}", id()));
    let driver = Driver::connect(&format!("http://{address}"), &profile)
        .await
        .unwrap();
    let body = error_body(driver.status().await.unwrap_err()).await;
    assert_eq!(body["code"], "WEBDRIVER_SCRIPT_FAILED");
    assert!(!body.to_string().contains("private-path"));
    assert!(!body.to_string().contains("secret-token"));
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn minimized_window_is_restored_and_closing_keeps_login_profile() {
    use std::sync::{Arc, Mutex};
    let commands = Arc::new(Mutex::new(Vec::new()));
    let captured = commands.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/session",
            post(|| async { Json(json!({"value":{"sessionId":"window-test"}})) }),
        )
        .route(
            "/session/window-test/timeouts",
            post(|| async { Json(json!({"value":null})) }),
        )
        .route(
            "/session/window-test",
            delete(|| async { Json(json!({"value":null})) }),
        )
        .route(
            "/session/window-test/goog/cdp/execute",
            post(move |Json(body): Json<Value>| {
                let captured = captured.clone();
                async move {
                    let method = body["cmd"].as_str().unwrap();
                    captured.lock().unwrap().push(method.to_string());
                    let value = match method {
                        "Runtime.disable" | "Page.bringToFront" => json!({}),
                        "Browser.getWindowForTarget" => {
                            json!({"windowId":7,"bounds":{"windowState":"minimized"}})
                        }
                        "Browser.setWindowBounds" => {
                            assert_eq!(
                                body["params"],
                                json!({"windowId":7,"bounds":{"windowState":"normal"}})
                            );
                            json!({})
                        }
                        "Browser.close" => {
                            json!({"error":"disconnected","message":"not connected to DevTools"})
                        }
                        other => panic!("unexpected command: {other}"),
                    };
                    Json(json!({"value":value}))
                }
            }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let profile = std::env::temp_dir().join(format!("get-jobs-window-test-{}", id()));
    let driver = Driver::connect(&format!("http://{address}"), &profile)
        .await
        .unwrap();
    std::fs::write(profile.join("login-sentinel"), "preserved").unwrap();
    driver.focus().await.unwrap();
    driver.close_window().await.unwrap();
    assert_eq!(
        *commands.lock().unwrap(),
        [
            "Runtime.disable",
            "Browser.getWindowForTarget",
            "Browser.setWindowBounds",
            "Page.bringToFront",
            "Browser.close"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(profile.join("login-sentinel")).unwrap(),
        "preserved"
    );
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
#[ignore = "requires BOSS_LOGIN_SMOKE_WEBDRIVER_URL; opens a temporary real Boss login window, never logs in or collects jobs"]
async fn installed_browser_login_stays_open_after_delayed_scripts_and_reconnect() {
    let base =
        std::env::var("BOSS_LOGIN_SMOKE_WEBDRIVER_URL").expect("explicit local driver required");
    let profile = std::env::temp_dir().join(format!("get-jobs-real-login-test-{}", id()));
    let driver = Driver::connect(&base, &profile).await.unwrap();
    let check = async {
        driver.open_login().await?;
        tokio::time::sleep(Duration::from_secs(10)).await;
        ensure!(
            driver.status().await? == "login_required",
            "temporary browser unexpectedly left login page"
        );
        let resumed = Driver::connect(&base, &profile).await?;
        resumed.open_login().await?;
        tokio::time::sleep(Duration::from_secs(10)).await;
        ensure!(
            resumed.status().await? == "login_required",
            "reconnected browser left login page"
        );
        ensure!(
            resumed
                .eval(
                    "return /扫码|登录/.test(document.body?.innerText||'')",
                    json!([])
                )
                .await?
                == true,
            "login UI missing"
        );
        // Simulate the user closing the controlled tab while Chrome may stay in the background.
        let _ = resumed.cdp("Page.close", json!({})).await;
        let reopened = Driver::connect(&base, &profile).await?;
        reopened.open_login().await?;
        tokio::time::sleep(Duration::from_secs(10)).await;
        ensure!(
            reopened.status().await? == "login_required",
            "reopened browser left login page"
        );
        reopened.close_window().await?;
        Ok::<(), anyhow::Error>(())
    }
    .await;
    let closed = driver.close_window().await;
    if closed.is_ok() {
        std::fs::remove_dir_all(&profile).unwrap();
    }
    check.unwrap();
    closed.unwrap();
}
