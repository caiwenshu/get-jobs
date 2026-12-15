//! Disposable SQLite with mocked WebDriver and AI; never visits Boss or sends a message.
#[path = "support/maintenance.rs"]
mod maintenance;
#[path = "support/database.rs"]
mod test_database;
use axum::response::IntoResponse;
use axum::{
    Json, Router,
    extract::{Path, State, WebSocketUpgrade, ws::Message as WsMessage},
    http::{Request, StatusCode},
    routing::{get, post},
};
use get_jobs::{
    AppState,
    db::JobRepository,
    model::*,
    router,
    service::persistence,
    service::scoring::{Assessment, DIMENSIONS, Dimension},
};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tower::ServiceExt;
const TEST_AI_KEY: &str = "local-test-only";

#[derive(Clone, Default)]
struct Mock {
    null_year_conflict: Arc<AtomicBool>,
    empty_education_conflict: Arc<AtomicBool>,
    slow_score: Arc<AtomicBool>,
    force_score_error: Arc<AtomicBool>,
    profile_calls: Arc<AtomicUsize>,
    sessions: Arc<AtomicUsize>,
    calls: Arc<AtomicUsize>,
    navigations: Arc<AtomicUsize>,
    current_url: Arc<std::sync::Mutex<String>>,
    login_status: Arc<std::sync::Mutex<String>>,
    stale_session: Arc<AtomicBool>,
    redirect_details: Arc<AtomicBool>,
    inline_details: Arc<AtomicBool>,
    incomplete_detail: Arc<AtomicBool>,
    security_jump: Arc<AtomicBool>,
    extra_job: Arc<AtomicBool>,
    security_second_job: Arc<AtomicBool>,
    debugger_address: Arc<std::sync::Mutex<String>>,
    page_events: Arc<std::sync::Mutex<Vec<tokio::sync::mpsc::UnboundedSender<Value>>>>,
}
async fn session(State(mock): State<Mock>) -> Json<Value> {
    mock.sessions.fetch_add(1, Ordering::SeqCst);
    Json(
        json!({"value":{"sessionId":"test-session","capabilities":{"goog:chromeOptions":{"debuggerAddress":*mock.debugger_address.lock().unwrap()}}}}),
    )
}
async fn webdriver(
    State(mock): State<Mock>,
    Path((_id, command)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let value = match command.as_str() {
        "goog/cdp/execute" => match body["cmd"].as_str().unwrap() {
            "Runtime.disable" => json!({}),
            "Target.getTargetInfo" => json!({"targetInfo":{"targetId":"mock-target"}}),
            "Browser.getWindowForTarget" => json!({"windowId":1,"bounds":{"windowState":"normal"}}),
            "Page.bringToFront" | "Browser.close" => json!({}),
            "Page.navigate" => {
                assert!(
                    body["params"]["url"]
                        .as_str()
                        .unwrap()
                        .starts_with("https://www.zhipin.com/")
                );
                let url = body["params"]["url"].as_str().unwrap();
                if mock.security_jump.load(Ordering::SeqCst)
                    || (url.contains("/second-job.html")
                        && mock.security_second_job.swap(false, Ordering::SeqCst))
                {
                    mock.page_events.lock().unwrap().retain(|sender| sender.send(json!({"method":"Page.frameNavigated","params":{"frame":{"id":"main","url":"https://www.zhipin.com/web/passport/zp/security.html?token=test-only"}}})).is_ok());
                }
                *mock.current_url.lock().unwrap() = if mock.redirect_details.load(Ordering::SeqCst)
                    && url.contains("/job_detail/")
                {
                    "https://www.zhipin.com/".into()
                } else {
                    url.into()
                };
                let n = mock.navigations.fetch_add(1, Ordering::SeqCst) + 1;
                json!({"frameId":"main","loaderId":format!("loader-{n}")})
            }
            "Page.getFrameTree" => {
                json!({"frameTree":{"frame":{"id":"main","loaderId":format!("loader-{}",mock.navigations.load(Ordering::SeqCst))}}})
            }
            "Runtime.evaluate" => {
                if mock.stale_session.swap(false, Ordering::SeqCst) {
                    return Json(json!({"value":{"error":"invalid session id"}}));
                }
                let script = body["params"]["expression"].as_str().unwrap();
                assert!(
                    !script.contains("btn-startchat")
                        && !script.contains("setInputFiles")
                        && !script.contains("send-message")
                );
                let value = if script.contains("return document.readyState") {
                    json!("complete")
                } else if script.contains("return 'verification'") {
                    if *mock.current_url.lock().unwrap() == "about:blank" {
                        json!("page_blank")
                    } else {
                        let status = mock.login_status.lock().unwrap();
                        json!(if status.is_empty() {
                            "logged_in"
                        } else {
                            &status
                        })
                    }
                } else if script.contains("return location.href") {
                    json!(*mock.current_url.lock().unwrap())
                } else if script.contains("page_salary_list") {
                    json!({"source":"page_salary_list","options":[{"code":"0","name":"不限"},{"code":"91","name":"20K以下"},{"code":"92","name":"20-50K"},{"code":"93","name":"50K以上"}]})
                } else if script.contains("target.click()") {
                    json!(true)
                } else if script.contains("const cards=") {
                    if mock.inline_details.load(Ordering::SeqCst) {
                        json!([{"url":null,"inline":true,"index":0}])
                    } else if mock.extra_job.load(Ordering::SeqCst) {
                        json!([{"url":"https://www.zhipin.com/job_detail/test-job.html","index":0},{"url":"https://www.zhipin.com/job_detail/second-job.html","index":1}])
                    } else {
                        json!([{"url":"https://www.zhipin.com/job_detail/test-job.html","index":0}])
                    }
                } else if script.contains("const body=") {
                    let current = mock.current_url.lock().unwrap().clone();
                    let detail_url = if current.contains("/job_detail/") {
                        current.clone()
                    } else {
                        "https://www.zhipin.com/job_detail/test-job.html".into()
                    };
                    json!({"status":"active","page_url":current,"job_url":detail_url,"title":"Rust开发工程师","company":"模拟公司","recruiter":"模拟HR","recruiter_id":"","salary":"20-30K","location":"上海","description":if mock.incomplete_detail.load(Ordering::SeqCst){""}else{"负责Rust后端服务开发，使用Rust完成业务接口、数据库访问、测试及服务维护。此为模拟职位，不是真实招聘数据。"}})
                } else {
                    json!(true)
                };
                json!({"result":{"value":value}})
            }
            method => panic!("unexpected CDP command: {method}"),
        },
        "timeouts" => Value::Null,
        _ => panic!("unexpected WebDriver command: {command}"),
    };
    Json(json!({"value":value}))
}
async fn ai(State(mock): State<Mock>, Json(body): Json<Value>) -> axum::response::Response {
    if body["model"] == "audit-http-error" {
        return (StatusCode::BAD_GATEWAY,Json(json!({"error":{"message":format!("provider failed {TEST_AI_KEY}"),"reasoning_content":"mock-hidden-reasoning"}}))).into_response();
    }
    let input: Value = serde_json::from_str(
        body["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    if input["purpose"] == "extract_resume_profile" {
        mock.profile_calls.fetch_add(1, Ordering::SeqCst);
        assert!(input.get("resume").is_none());
        let segment = input["resume_segments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["text"].as_str().unwrap().contains("Rust服务开发经验"))
            .unwrap();
        let evidence_id = segment["id"].as_u64().unwrap();
        let facts = if body["model"] == "bad-profile" {
            json!([{"kind":"skill","keywords":["Go"],"evidence_id":999999}])
        } else if body["model"] == "education-profile" {
            let academic = input["resume_segments"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["text"].as_str().unwrap().contains("中南林业科技大学"))
                .unwrap();
            json!([{"kind":"skill","keywords":["Rust"],"evidence_id":evidence_id},{"kind":"project","keywords":["本科","信息与计算科学"],"evidence_id":academic["id"]}])
        } else if body["model"] == "keyword-profile" {
            json!([{"kind":"skill","keywords":["Rust","Go","Java","Rust"],"evidence_id":evidence_id},{"kind":"project","keywords":["虚构行业"],"evidence_id":evidence_id}])
        } else if body["model"] == "retry-profile" && input["validation_feedback"].is_null() {
            json!([{"kind":"skill","keywords":["Rust"],"evidence_id":999999}])
        } else {
            json!([{"kind":"skill","keywords":["Rust","数据库"],"evidence_id":evidence_id},{"kind":"project","keywords":["自动化测试"],"evidence_id":evidence_id}])
        };
        return Json(
            json!({"choices":[{"message":{"content":json!({"facts":facts}).to_string()}}],"usage":{"prompt_tokens":100,"completion_tokens":30}}),
        ).into_response();
    }
    mock.calls.fetch_add(1, Ordering::SeqCst);
    if body["model"] == "split-model" {
        let count = input["batch"]["jobs"].as_array().unwrap().len();
        assert!(count <= 3);
        if count > 1 {
            return Json(json!({"choices":[{"message":{"content":"{\"results\":["},"finish_reason":"length"}],"usage":{"prompt_tokens":60,"completion_tokens":100}})).into_response();
        }
    }
    if mock.force_score_error.swap(false, Ordering::SeqCst) {
        return (StatusCode::BAD_GATEWAY,Json(json!({"error":{"message":format!("provider failed {TEST_AI_KEY}"),"reasoning_content":"mock-hidden-reasoning"}}))).into_response();
    }
    if mock.slow_score.swap(false, Ordering::SeqCst) {
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
    }
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("jd_evidence_id")
    );
    assert!(
        !body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("不返回证据编号")
    );
    if body["model"] == "keyword-profile" {
        assert_eq!(input["resume_profile"]["facts"][0][1], json!(["Rust"]));
        assert_eq!(input["resume_profile"]["facts"][1][1], json!([]));
        assert!(!input["resume_profile"].to_string().contains("虚构行业"));
    }
    assert!(
        input.get("resume").is_none(),
        "matching must not resend the full resume"
    );
    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    assert_eq!(
        input["resume_profile"]["evidence"]
            .as_array()
            .unwrap()
            .len(),
        if body["model"] == "education-profile" {
            2
        } else if body["model"] == "split-model" {
            1 + input["resume_profile"]["facts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| {
                    matches!(
                        f[0].as_str(),
                        Some("declared_technology" | "declared_practice")
                    )
                })
                .count()
        } else {
            1
        },
        "evidence must be shared across facts"
    );
    assert!(!body.to_string().contains("以上内容为集成测试模拟简历"));
    let results: Vec<Assessment> = input["batch"]["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| Assessment {
            job_id: j["job_id"].as_str().unwrap().into(),
            dimensions: DIMENSIONS
                .iter()
                .map(|name| {
                    let year_conflict =
                        *name == "experience" && mock.null_year_conflict.load(Ordering::SeqCst);
                    let education_conflict = *name == "education"
                        && mock.empty_education_conflict.load(Ordering::SeqCst);
                    let applicable = matches!(*name, "skills" | "responsibilities")
                        || year_conflict
                        || education_conflict;
                    Dimension {
                        name: name.to_string(),
                        applicable,
                        rating: if education_conflict {
                            2
                        } else if year_conflict {
                            3
                        } else if applicable {
                            4
                        } else {
                            0
                        },
                        reason: if applicable {
                            "有明确Rust经验".into()
                        } else {
                            "JD未要求".into()
                        },
                        jd_evidence: if applicable {
                            "Rust".into()
                        } else {
                            String::new()
                        },
                        resume_evidence: if applicable {
                            Some(if body["model"] == "bad-evidence" {
                                "虚构不存在的技能".into()
                            } else {
                                "Rust".into()
                            })
                        } else {
                            None
                        },
                    }
                })
                .collect(),
            required_years: None,
            relevant_periods: vec![],
            core_skill_coverage: 100,
            core_skills: vec![get_jobs::ai::core_skills::Skill {
                name: "Rust".into(),
                status: get_jobs::ai::core_skills::Status::Matched,
                reason: "简历中有Rust开发证据".into(),
                jd_evidence: "Rust".into(),
                resume_evidence: Some("Rust".into()),
            }],
            hard_constraints: vec![],
            education_checks: ["degree", "major"]
                .into_iter()
                .map(|name| get_jobs::ai::education::EducationCheck {
                    name: name.into(),
                    requirement: "none".into(),
                    status: "not_applicable".into(),
                    reason: "JD未要求".into(),
                    candidate: None,
                    jd_evidence: String::new(),
                    resume_evidence: None,
                })
                .collect(),
            gaps: vec![],
            greeting: "您好，我有Rust后端服务项目经验，希望进一步了解该岗位。".into(),
        })
        .collect();
    let results: Vec<Value> = results
        .into_iter()
        .map(|result| {
            let mut value = serde_json::to_value(result).unwrap();
            value.as_object_mut().unwrap().remove("core_skill_coverage");
            if body["model"] == "split-model" {
                value["core_skills"] = json!([{"name":"Python","status":"missing","reason":"PDF正文未写Python，用于验证本人补充","jd_evidence_id":0,"resume_evidence_id":null}]);
            }
            for skill in value["core_skills"].as_array_mut().unwrap() {
                let object = skill.as_object_mut().unwrap();
                object.remove("jd_evidence");
                object.remove("resume_evidence");
                object.insert("jd_evidence_id".into(), json!(0));
                if body["model"] != "split-model" { object.insert("resume_evidence_id".into(), json!(0)); }
            }
            if body["model"] != "bad-evidence" {
                for dimension in value["dimensions"].as_array_mut().unwrap() {
                    let applies = dimension["applicable"] == true;
                    let empty_education=dimension["name"]=="education" && mock.empty_education_conflict.load(Ordering::SeqCst);
                    let object = dimension.as_object_mut().unwrap();
                    object.remove("jd_evidence");
                    object.remove("resume_evidence");
                    object.insert(
                        "jd_evidence_id".into(),
                        if applies && !empty_education { json!(0) } else { Value::Null },
                    );
                    object.insert(
                        "resume_evidence_id".into(),
                        if applies && !empty_education { json!(0) } else { Value::Null },
                    );
                }
            }
            if body["model"] == "education-profile" {
                value["education_checks"] = json!([
                    {"name":"degree","requirement":"required","status":"pass","candidate":"本科","reason":"本科满足最低学历","jd_evidence_id":1,"resume_evidence_id":1},
                    {"name":"major","requirement":"required","status":"fail","candidate":"信息与计算科学","reason":"没有证明JD要求的机械领域专业背景","jd_evidence_id":1,"resume_evidence_id":1}
                ]);
                value["dimensions"][4] = json!({"name":"education","applicable":true,"rating":4,"reason":"故意返回满等级以验证Rust上限","jd_evidence_id":1,"resume_evidence_id":1});
                assert_eq!(input["resume_profile"]["facts"][1][0], "education");
            }
            value
        })
        .collect();
    Json(
        json!({"choices":[{"message":{"content":json!({"results":results}).to_string(),"reasoning_content":"mock-hidden-reasoning"}}],"usage":{"prompt_tokens":60,"completion_tokens":20}}),
    ).into_response()
}
async fn call(
    app: &Router,
    token: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "127.0.0.1:8080")
        .header("content-type", "application/json")
        .header("x-app-token", token)
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let r = app.clone().oneshot(request).await.unwrap();
    let status = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
async fn ok(app: &Router, token: &str, method: &str, path: &str, mut body: Value) -> Value {
    // Each independent mock configuration now stores its own credential.
    if matches!(method, "POST" | "PUT")
        && path.starts_with("/api/accounts")
        && body["config"]["ai_override"].is_object()
    {
        body["config"]["ai_override"]["api_key"] = json!(TEST_AI_KEY);
    }
    let (s, v) = call(app, token, method, path, body).await;
    assert!(s.is_success(), "{path}: {s}: {v}");
    v
}
async fn wait_state(pool: &sqlx::SqlitePool, id: &str, expected: Option<&str>) -> Task {
    let result=tokio::time::timeout(std::time::Duration::from_secs(40), async { loop {
        let t: Task=sqlx::query_as("SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE id=?").bind(id).fetch_one(pool).await.unwrap();
        if expected.map_or_else(|| !["running", "waiting_verification"].contains(&t.state.as_str()), |state| t.state == state) { return t; }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }}).await;
    match result {
        Ok(task) => task,
        Err(_) => {
            let task:Task=sqlx::query_as("SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE id=?").bind(id).fetch_one(pool).await.unwrap();
            panic!(
                "test task {id} timed out after 40s: kind={}, state={}, expected={expected:?}, progress={}",
                task.kind, task.state, task.details["progress"]
            );
        }
    }
}
async fn wait(pool: &sqlx::SqlitePool, id: &str) -> Task {
    wait_state(pool, id, None).await
}
async fn start_and_wait(
    app: &Router,
    token: &str,
    pool: &sqlx::SqlitePool,
    account: &str,
    kind: &str,
) -> Task {
    let t = ok(
        app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":account,"kind":kind}),
    )
    .await;
    let done = wait(pool, t["id"].as_str().unwrap()).await;
    if done.state == "failed" {
        let e = ok(
            app,
            token,
            "GET",
            &format!("/api/tasks/{}/events", done.id),
            Value::Null,
        )
        .await;
        panic!("task failed: {e}");
    }
    done
}

#[tokio::test]
async fn collection_and_matching_pipeline() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    let mock = Mock::default();
    let server = Router::new()
        .route("/json/list", get(|State(mock):State<Mock>| async move {
            Json(json!([{"id":"mock-target","type":"page","webSocketDebuggerUrl":format!("ws://{}/devtools/page/mock-target",mock.debugger_address.lock().unwrap())}]))
        }))
        .route("/devtools/page/mock-target", get(|State(mock):State<Mock>,ws:WebSocketUpgrade|async move {
            ws.on_upgrade(move |mut socket|async move {
                let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
                mock.page_events.lock().unwrap().push(sender);
                loop {
                    tokio::select! {
                        message=socket.recv()=> {
                            let Some(Ok(WsMessage::Text(text)))=message else { break };
                            let request:Value=serde_json::from_str(text.as_ref()).unwrap();
                            assert_eq!(request["method"],"Page.enable");
                            if socket.send(WsMessage::Text(json!({"id":request["id"],"result":{}}).to_string().into())).await.is_err(){break;}
                        }
                        event=events.recv()=> {
                            let Some(event)=event else {break};
                            if socket.send(WsMessage::Text(event.to_string().into())).await.is_err(){break;}
                        }
                    }
                }
            })
        }))
        .route(
            "/status",
            get(|| async { Json(json!({"value":{"ready":true}})) }),
        )
        .route("/session", post(session))
        .route("/session/{id}/{*command}", post(webdriver))
        .route("/v1/chat/completions", post(ai))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    *mock.debugger_address.lock().unwrap() = address.to_string();
    let handle = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let mut state = AppState::new(pool.clone()).unwrap();
    state.browser_engine = get_jobs::config::BrowserEngine::WebDriver;
    state.webdriver_url = format!("http://{address}");
    let profile_dir = std::env::temp_dir().join(format!("get-jobs-test-{}", id()));
    state.data_dir = profile_dir.clone();
    let mut app = router(state);
    let boot = ok(&app, "", "GET", "/api/bootstrap", Value::Null).await;
    let token = boot["token"].as_str().unwrap();
    let c = BossConfig {
        max_jobs: 1,
        max_scrolls: 1,
        delay_min_seconds: 5,
        delay_max_seconds: 5,
        ..Default::default()
    };
    let collecting_config = BossConfig {
        salary_min_yuan: Some(31000),
        ..c.clone()
    };
    let account = ok(
        &app,
        token,
        "POST",
        "/api/accounts",
        json!({"name":"模拟账户","config":collecting_config}),
    )
    .await;
    let aid = account["id"].as_str().unwrap();
    let initial_status = ok(
        &app,
        token,
        "GET",
        &format!("/api/accounts/{aid}/login-status"),
        Value::Null,
    )
    .await;
    assert_eq!(initial_status["status"], "browser_closed");
    assert_eq!(mock.sessions.load(Ordering::SeqCst), 0);
    // An explicit collection start restores the profile without a separate login API call.
    let collect = start_and_wait(&app, token, &pool, aid, "collect").await;
    let before_reopen = mock.navigations.load(Ordering::SeqCst);
    let reopened = ok(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/login"),
        json!({}),
    )
    .await;
    assert_eq!(reopened["login_status"], "logged_in");
    assert_eq!(
        mock.sessions.load(Ordering::SeqCst),
        1,
        "repeat login must reuse the account session"
    );
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        before_reopen,
        "logged-in page must not reload"
    );
    assert_eq!(collect.state, "completed");
    assert_eq!(collect.details["progress"]["salary_filtered"], 1);

    // Reconstruct all runtime state as after a backend restart, keeping the account profile.
    let marker = profile_dir
        .join("browsers")
        .join(aid)
        .join("test-login-marker");
    std::fs::write(&marker, "test-only persisted login").unwrap();
    let mut restarted = AppState::new(pool.clone()).unwrap();
    restarted.browser_engine = get_jobs::config::BrowserEngine::WebDriver;
    restarted.webdriver_url = format!("http://{address}");
    restarted.data_dir = profile_dir.clone();
    app = router(restarted);
    let restarted_boot = ok(&app, "", "GET", "/api/bootstrap", Value::Null).await;
    let token = restarted_boot["token"].as_str().unwrap();
    *mock.current_url.lock().unwrap() = "about:blank".into();
    start_and_wait(&app, token, &pool, aid, "collect").await;
    let collection_navigations = mock.navigations.load(Ordering::SeqCst);
    assert_eq!(mock.sessions.load(Ordering::SeqCst), 2);
    assert!(
        marker.exists(),
        "restoration must preserve the account profile"
    );
    let j = JobRepository::new(pool.clone()).list(aid).await.unwrap();
    assert_eq!(j.len(), 1);
    let snapshots: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM job_snapshots WHERE job_id=?")
        .bind(&j[0].id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(snapshots.0, 1);
    // 已落库的20～30K岗位与期望25～45K部分重叠，应直接恢复显示及评分资格，无需重采。
    let overlapping_config = BossConfig {
        salary_min_yuan: Some(25000),
        salary_max_yuan: Some(45000),
        ..c.clone()
    };
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/accounts/{aid}"),
        json!({"name":"模拟账户","config":overlapping_config}),
    )
    .await;
    let resume = "我是一名后端工程师，具备Rust服务开发经验，负责Rust业务接口、数据库访问、自动化测试和服务维护。熟悉项目协作与问题排查，以上内容为集成测试模拟简历。";
    ok(
        &app,
        token,
        "POST",
        "/api/resumes",
        json!({"account_id":aid,"title":"模拟简历","content":resume}),
    )
    .await;
    let config = AiConfig {
        base_url: format!("http://{address}/v1"),
        model: "mock".into(),
        api_key_env: "GET_JOBS_TEST_AI_KEY".into(),
        ..Default::default()
    };
    let mut input = json!(config);
    input["api_key"] = json!(TEST_AI_KEY);
    ok(&app, token, "PUT", "/api/settings/ai", input).await;
    ok(
        &app,
        token,
        "PUT",
        "/api/settings/rules",
        json!(Rules::default()),
    )
    .await;
    mock.null_year_conflict.store(true, Ordering::SeqCst);
    mock.empty_education_conflict.store(true, Ordering::SeqCst);
    let scored = start_and_wait(&app, token, &pool, aid, "score").await;
    mock.null_year_conflict.store(false, Ordering::SeqCst);
    mock.empty_education_conflict.store(false, Ordering::SeqCst);
    assert_eq!(scored.state, "completed");
    assert_eq!(mock.calls.load(Ordering::SeqCst), 1);
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), 1);
    assert_eq!(scored.details["progress"]["ai_requests"], 2);
    assert_eq!(scored.details["progress"]["ai_usage"]["input_tokens"], 160);
    assert_eq!(scored.details["progress"]["ai_usage"]["output_tokens"], 50);
    assert!(scored.details["snapshot"]["resume_id"].is_string());
    assert_eq!(scored.details["progress"]["scored"], 1);
    assert_eq!(scored.details["progress"]["salary_filtered"], 0);
    let views = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(views["items"][0]["eligible_preview"], true);
    assert_eq!(views["items"][0]["salary_filter"]["status"], "matched");
    assert!(views["items"][0]["salary_filter"]["reason"].is_null());
    let matching = &views["items"][0]["matching"];
    assert_eq!(
        matching["result"]["core_coverage"]["protocol"],
        "core-skills-v1"
    );
    assert_eq!(matching["result"]["core_coverage"]["earned"], 1.);
    assert_eq!(matching["result"]["core_coverage"]["total"], 1);
    assert_eq!(matching["result"]["core_coverage"]["percentage"], 100);
    assert_eq!(matching["result"]["core_coverage"]["passed"], true);
    assert!(
        matching["result"]["assessment"]["core_skills"][0]["jd_evidence"]
            .as_str()
            .unwrap()
            .contains("Rust")
    );
    assert_eq!(
        matching["result"]["assessment"]["dimensions"][2]["applicable"],
        false
    );
    assert_eq!(matching["result"]["adjustments"][0]["previous_rating"], 3);
    assert_eq!(
        matching["result"]["adjustments"][0]["code"],
        "EXPERIENCE_NOT_QUANTIFIED"
    );
    assert_eq!(
        matching["result"]["adjustments"][1]["code"],
        "EDUCATION_NOT_REQUIRED"
    );
    assert_eq!(
        matching["result"]["assessment"]["dimensions"][4]["applicable"],
        false
    );
    let audit_key = matching["result"]["audit_key"].as_str().unwrap();
    let audit = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{audit_key}?account_id={aid}"),
        Value::Null,
    )
    .await;
    let raw: Value = serde_json::from_str(
        audit["call"]["response_json"]["choices"][0]["message"]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        raw["results"][0]["dimensions"][2]["applicable"], true,
        "audit keeps original AI output"
    );
    assert_eq!(raw["results"][0]["dimensions"][4]["applicable"], true);
    assert!(raw["results"][0]["dimensions"][4]["jd_evidence_id"].is_null());
    assert_eq!(
        audit["audit"]["result_json"]["assessment"]["dimensions"][2]["applicable"], false,
        "audit result shows actual scoring"
    );
    assert_eq!(
        audit["audit"]["result_json"]["assessment"]["dimensions"][4]["applicable"],
        false
    );
    // Salary preferences are candidate gates, not AI score identity. Apply them even to cached scores.
    let mut filtered_config = c.clone();
    filtered_config.salary_min_yuan = Some(31000);
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/accounts/{aid}"),
        json!({"name":"模拟账户","config":filtered_config}),
    )
    .await;
    let filtered = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(filtered["items"][0]["eligible_preview"], false);
    assert_eq!(filtered["items"][0]["current"], true);
    assert_eq!(filtered["items"][0]["salary_filter"]["status"], "excluded");
    let salary_task = start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(salary_task.details["progress"]["salary_filtered"], 1);
    assert_eq!(
        mock.calls.load(Ordering::SeqCst),
        1,
        "salary-rejected jobs must not call AI, even with a cached score"
    );
    let marked = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", salary_task.id),
        Value::Null,
    )
    .await;
    assert!(
        marked
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "salary_filtered")
    );
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/accounts/{aid}"),
        json!({"name":"模拟账户","config":overlapping_config}),
    )
    .await;
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(
        mock.calls.load(Ordering::SeqCst),
        1,
        "valid cache must avoid AI"
    );
    // Threshold changes do not invalidate the score identity.
    let rules = Rules {
        minimum_core_coverage: 100,
        ..Default::default()
    };
    ok(&app, token, "PUT", "/api/settings/rules", json!(rules)).await;
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(mock.calls.load(Ordering::SeqCst), 1);
    ok(&app,token,"POST","/api/resumes",json!({"account_id":aid,"title":"模拟新版本","content":format!("{resume} 另有接口优化经历。")})).await;
    let views = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(views["items"][0]["current"], false);
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(mock.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        mock.profile_calls.load(Ordering::SeqCst),
        2,
        "new resume version must be extracted once"
    );
    sqlx::query("UPDATE matches SET expires_at='2020-01-01 00:00:00' WHERE account_id=?")
        .bind(aid)
        .execute(&pool)
        .await
        .unwrap();
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(mock.calls.load(Ordering::SeqCst), 3);
    assert_eq!(
        mock.profile_calls.load(Ordering::SeqCst),
        2,
        "expired score must reuse the same resume profile"
    );
    // Adding a blacklist after collection excludes the job from matching and current eligibility.
    let b = Blacklist {
        id: id(),
        account_id: aid.into(),
        kind: "company".into(),
        value: "模拟公司".into(),
        reason: "测试".into(),
    };
    sqlx::query("INSERT INTO blacklists(id,account_id,kind,value,reason) VALUES (?,?,?,?,?)")
        .bind(&b.id)
        .bind(aid)
        .bind(&b.kind)
        .bind(&b.value)
        .bind(&b.reason)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        collection_navigations,
        "scoring and local edits must not navigate Boss"
    );
    start_and_wait(&app, token, &pool, aid, "collect").await;
    let collection_navigations = mock.navigations.load(Ordering::SeqCst);
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(mock.calls.load(Ordering::SeqCst), 3);
    let views = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(views["items"][0]["eligible_preview"], false);
    // Separate account does not inherit jobs/resume/history.
    let other = ok(
        &app,
        token,
        "POST",
        "/api/accounts",
        json!({"name":"另一账户","config":BossConfig::default()}),
    )
    .await;
    assert!(
        JobRepository::new(pool.clone())
            .list(other["id"].as_str().unwrap())
            .await
            .unwrap()
            .is_empty()
    );
    let daily = ok(
        &app,
        token,
        "GET",
        &format!("/api/stats?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(daily["events"]["viewed"], 1);
    assert_eq!(daily["delivery"]["sent"], 0);
    let (status, _) = call(
        &app,
        token,
        "POST",
        "/api/delivery",
        json!({"account_id":aid}),
    )
    .await;
    assert!(
        !status.is_success(),
        "blocked/invalid jobs cannot start a delivery"
    );
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        collection_navigations,
        "scoring, local queries and rejected delivery must not navigate Boss"
    );
    // Case-sensitive platform identifiers and changed descriptions remain distinct and auditable.
    sqlx::query("DELETE FROM blacklists WHERE id=?")
        .bind(&b.id)
        .execute(&pool)
        .await
        .unwrap();
    let restored = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(
        restored["items"][0]["eligible_preview"], true,
        "blacklist removal restores eligibility"
    );
    let mut original: JobInput =
        serde_json::from_value(serde_json::to_value(&j[0]).unwrap()).unwrap();
    original.description.push_str(" 新增服务监控职责。");
    persistence::save_job(&pool, &collect, &original)
        .await
        .unwrap();
    let mut upper = original.clone();
    upper.platform_job_id = "TEST-JOB".into();
    upper.url = "https://www.zhipin.com/job_detail/TEST-JOB.html".into();
    persistence::save_job(&pool, &collect, &upper)
        .await
        .unwrap();
    assert_eq!(
        JobRepository::new(pool.clone())
            .list(aid)
            .await
            .unwrap()
            .len(),
        2,
        "platform ID case must not collapse"
    );
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(mock.calls.load(Ordering::SeqCst), 4);
    let before: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM matches WHERE account_id=?")
        .bind(aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut bad = config.clone();
    bad.model = "bad-evidence".into();
    ok(&app, token, "PUT", "/api/settings/ai", json!(bad)).await;
    let t = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"score"}),
    )
    .await;
    let failed = wait(&pool, t["id"].as_str().unwrap()).await;
    assert_eq!(failed.state, "failed");
    let after: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM matches WHERE account_id=?")
        .bind(aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        before, after,
        "fabricated evidence must not persist a score"
    );
    let profile_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM resume_profiles WHERE account_id=?")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
    let matching_calls = mock.calls.load(Ordering::SeqCst);
    let mut broken_profile = config.clone();
    broken_profile.model = "bad-profile".into();
    ok(
        &app,
        token,
        "PUT",
        "/api/settings/ai",
        json!(broken_profile),
    )
    .await;
    let rejected = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"score"}),
    )
    .await;
    let rejected = wait(&pool, rejected["id"].as_str().unwrap()).await;
    assert_eq!(rejected.state, "failed");
    assert_eq!(
        mock.calls.load(Ordering::SeqCst),
        matching_calls,
        "invalid profile must not fall back to full-resume matching"
    );
    let after_profiles: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM resume_profiles WHERE account_id=?")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        after_profiles, profile_count,
        "invented resume facts must not enter the cache"
    );
    let mut input = json!(config);
    input["api_key"] = json!(TEST_AI_KEY);
    ok(&app, token, "PUT", "/api/settings/ai", input).await;
    // Duplicate starts cannot acquire a second task; stop finishes without a detail visit.
    let t = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let (status, _) = call(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"score"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (close_status, _) = call(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/browser/close"),
        json!({}),
    )
    .await;
    assert_eq!(
        close_status,
        StatusCode::BAD_REQUEST,
        "running tasks must prevent closing the browser"
    );
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{}/stop", t["id"].as_str().unwrap()),
        json!({}),
    )
    .await;
    assert_eq!(
        wait(&pool, t["id"].as_str().unwrap()).await.state,
        "cancelled"
    );
    let closed = ok(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/browser/close"),
        json!({}),
    )
    .await;
    assert_eq!(closed["status"], "browser_closed");
    let login_state = ok(
        &app,
        token,
        "GET",
        &format!("/api/accounts/{aid}/login-status"),
        Value::Null,
    )
    .await;
    assert_eq!(login_state["status"], "browser_closed");
    let sessions_before = mock.sessions.load(Ordering::SeqCst);
    start_and_wait(&app, token, &pool, aid, "score").await;
    assert_eq!(
        mock.sessions.load(Ordering::SeqCst),
        sessions_before,
        "scoring must remain independent of browser restoration"
    );
    let tasks_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE account_id=?")
        .bind(aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    // A retained profile is not proof of valid login. Leave the window open for manual action.
    *mock.current_url.lock().unwrap() = "about:blank".into();
    *mock.login_status.lock().unwrap() = "login_required".into();
    let (expired_status, expired) = call(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    assert_eq!(expired_status, StatusCode::BAD_REQUEST);
    assert!(
        expired["error"]
            .as_str()
            .unwrap()
            .contains("账户浏览器已打开，未检测到有效登录")
    );
    assert_eq!(mock.sessions.load(Ordering::SeqCst), sessions_before + 1);
    assert!(marker.exists());
    let navigations_before = mock.navigations.load(Ordering::SeqCst);
    *mock.login_status.lock().unwrap() = "verification".into();
    let (verify_status, verification) = call(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    assert_eq!(verify_status, StatusCode::BAD_REQUEST);
    assert!(
        verification["error"]
            .as_str()
            .unwrap()
            .contains("Boss要求安全验证")
    );
    assert_eq!(mock.navigations.load(Ordering::SeqCst), navigations_before);
    assert_eq!(mock.sessions.load(Ordering::SeqCst), sessions_before + 1);
    let tasks_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE account_id=?")
        .bind(aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        tasks_before, tasks_after,
        "failed login checks must not create tasks"
    );
    // A stale in-memory session is also recoverable on the next explicit start.
    *mock.login_status.lock().unwrap() = "logged_in".into();
    mock.stale_session.store(true, Ordering::SeqCst);
    let resumed = start_and_wait(&app, token, &pool, aid, "collect").await;
    assert_eq!(resumed.state, "completed");
    assert_eq!(mock.sessions.load(Ordering::SeqCst), sessions_before + 2);
    mock.redirect_details.store(true, Ordering::SeqCst);
    let redirected = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let redirected = wait(&pool, redirected["id"].as_str().unwrap()).await;
    assert_eq!(redirected.state, "failed");
    assert_eq!(redirected.details["progress"]["failed"], 1);
    let errors = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", redirected.id),
        Value::Null,
    )
    .await;
    assert!(errors.as_array().unwrap().iter().any(|e| {
        e["detail"]["error"]
            .as_str()
            .is_some_and(|s| s.contains("Boss未进入目标职位详情"))
    }));
    // Modern list panels can be saved without visiting the public detail URL that redirects home.
    mock.inline_details.store(true, Ordering::SeqCst);
    let before_inline = mock.navigations.load(Ordering::SeqCst);
    let inline = start_and_wait(&app, token, &pool, aid, "collect").await;
    assert_eq!(inline.state, "completed");
    assert_eq!(inline.details["progress"]["saved"], 1);
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        before_inline + 2,
        "load the native salary dictionary and filtered search, then save inline without a public detail navigation"
    );
    mock.incomplete_detail.store(true, Ordering::SeqCst);
    let invalid = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let invalid = wait(&pool, invalid["id"].as_str().unwrap()).await;
    assert_eq!(invalid.state, "failed");
    assert_eq!(invalid.details["progress"]["failed"], 1);
    let invalid_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", invalid.id),
        Value::Null,
    )
    .await;
    let invalid_error = invalid_events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "task_error")
        .unwrap();
    assert_eq!(
        invalid_error["detail"]["browser"]["cause"]["step"],
        "validate_job"
    );
    assert_eq!(
        invalid_error["detail"]["browser"]["cause"]["error_code"],
        "BOSS_INVALID_JOB_DATA"
    );
    mock.incomplete_detail.store(false, Ordering::SeqCst);
    mock.inline_details.store(false, Ordering::SeqCst);
    mock.redirect_details.store(false, Ordering::SeqCst);
    *mock.current_url.lock().unwrap() = "https://www.zhipin.com/".into();
    mock.security_jump.store(true, Ordering::SeqCst);
    let blocked = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let blocked_id = blocked["id"].as_str().unwrap();
    let blocked = wait_state(&pool, blocked_id, Some("waiting_verification")).await;
    assert_eq!(blocked.details["progress"]["saved"], 0);
    let navigation_count = mock.navigations.load(Ordering::SeqCst);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        navigation_count,
        "waiting must not navigate or retry searches"
    );
    let blocked_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", blocked.id),
        Value::Null,
    )
    .await;
    let required = blocked_events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "verification_required")
        .unwrap();
    assert_eq!(
        required["detail"]["code"],
        "BOSS_SECURITY_VERIFICATION_REQUIRED"
    );
    assert_eq!(
        required["detail"]["browser"]["cause"]["step"],
        "prepare_salary_search"
    );
    assert!(!required.to_string().contains("token="));
    let (busy, _) = call(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"score"}),
    )
    .await;
    assert!(
        !busy.is_success(),
        "waiting task must retain the account's execution slot"
    );
    *mock.current_url.lock().unwrap() = "https://www.zhipin.com/".into();
    let (not_ready, rejection) = call(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{}/continue", blocked.id),
        Value::Null,
    )
    .await;
    assert_eq!(not_ready, StatusCode::BAD_REQUEST);
    assert_eq!(rejection["code"], "INVALID_ARGUMENT");
    assert!(rejection["error"].as_str().unwrap().contains("首页"));
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{}/browser/focus", blocked.id),
        Value::Null,
    )
    .await;
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        navigation_count,
        "manual checks and focus must not navigate"
    );
    *mock.current_url.lock().unwrap() =
        "https://www.zhipin.com/web/geek/jobs?query=wrong&city=101010100".into();
    let (mismatch, _) = call(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{}/continue", blocked.id),
        Value::Null,
    )
    .await;
    assert_eq!(mismatch, StatusCode::BAD_REQUEST);
    let mut search = reqwest::Url::parse("https://www.zhipin.com/web/geek/jobs").unwrap();
    search
        .query_pairs_mut()
        .append_pair("query", &c.keywords[0])
        .append_pair("city", &c.city_code);
    *mock.current_url.lock().unwrap() = search.to_string();
    mock.security_jump.store(false, Ordering::SeqCst);
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{}/continue", blocked.id),
        Value::Null,
    )
    .await;
    let resumed = wait(&pool, &blocked.id).await;
    assert_eq!(resumed.state, "completed");
    assert_eq!(resumed.details["progress"]["total"], 1);
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        navigation_count + 2,
        "resume discovers salary bands, applies the filtered search and opens its pending detail"
    );
    let resumed_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", blocked.id),
        Value::Null,
    )
    .await;
    assert!(
        resumed_events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "verification_resumed")
    );
    mock.security_jump.store(true, Ordering::SeqCst);
    let cancelling = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let cancelling_id = cancelling["id"].as_str().unwrap();
    wait_state(&pool, cancelling_id, Some("waiting_verification")).await;
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{cancelling_id}/stop"),
        Value::Null,
    )
    .await;
    assert_eq!(wait(&pool, cancelling_id).await.state, "cancelled");
    let (ended, _) = call(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{cancelling_id}/continue"),
        Value::Null,
    )
    .await;
    assert_eq!(ended, StatusCode::BAD_REQUEST);
    // Resume a pending detail after one job is committed. The count and max_jobs budget must survive.
    mock.security_jump.store(false, Ordering::SeqCst);
    mock.extra_job.store(true, Ordering::SeqCst);
    mock.security_second_job.store(true, Ordering::SeqCst);
    let two_jobs = BossConfig {
        max_jobs: 2,
        ..c.clone()
    };
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/accounts/{aid}"),
        json!({"name":"模拟账户","config":two_jobs}),
    )
    .await;
    *mock.current_url.lock().unwrap() = search.to_string();
    let manual_start_navigations = mock.navigations.load(Ordering::SeqCst);
    let mid = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let mid_id = mid["id"].as_str().unwrap();
    let paused = wait_state(&pool, mid_id, Some("waiting_verification")).await;
    assert_eq!(paused.details["progress"]["total"], 2);
    assert_eq!(paused.details["progress"]["saved"], 1);
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        manual_start_navigations + 2,
        "an already open matching search must be reused; only two detail navigations are expected"
    );
    assert_eq!(
        paused.details["verification"]["expected_state"],
        "matching_job_detail_read"
    );
    let paused_navigations = mock.navigations.load(Ordering::SeqCst);
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{mid_id}/continue"),
        Value::Null,
    )
    .await;
    let finished = wait(&pool, mid_id).await;
    assert_eq!(finished.state, "completed");
    assert_eq!(finished.details["progress"]["total"], 2);
    assert_eq!(finished.details["progress"]["saved"], 2);
    assert_eq!(
        mock.navigations.load(Ordering::SeqCst),
        paused_navigations,
        "resume must read the manually recovered detail without replaying navigation"
    );
    // A restart leaves no in-memory worker. Only an explicit stop clears the old active slot.
    let orphan_id = id();
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?, 'collect', 'waiting_verification',?,JSON_OBJECT(),STRFTIME('%Y-%m-%d %H:%M:%f','now'),STRFTIME('%Y-%m-%d %H:%M:%f','now'))").bind(&orphan_id).bind(aid).bind(aid).execute(&pool).await.unwrap();
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{orphan_id}/stop"),
        Value::Null,
    )
    .await;
    assert_eq!(wait(&pool, &orphan_id).await.state, "cancelled");
    // 独立账户验证原文编号纠错、任务职位关联及历史评分/JD对应，不接触真实平台。
    let retry_ai = AiConfig {
        model: "retry-profile".into(),
        ..config.clone()
    };
    let audit_account=ok(&app,token,"POST","/api/accounts",json!({"name":"任务审计测试","config":BossConfig{ai_override:Some(retry_ai.clone()),rules_override:Some(Rules::default()),..c.clone()}})).await;
    let audit_id = audit_account["id"].as_str().unwrap();
    ok(
        &app,
        token,
        "POST",
        "/api/resumes",
        json!({"account_id":audit_id,"title":"审计简历","content":resume}),
    )
    .await;
    let seed = Task {
        id: id(),
        account_id: audit_id.into(),
        kind: "collect".into(),
        state: "completed".into(),
        details: sqlx::types::Json(json!({})),
        created_at: now(),
        updated_at: now(),
    };
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,'collect','completed',NULL,'{}',?,?)").bind(&seed.id).bind(audit_id).bind(seed.created_at).bind(seed.updated_at).execute(&pool).await.unwrap();
    let mut input = JobInput {
        platform_job_id: "audit-test".into(),
        title: "任务审计职位".into(),
        company: "审计测试公司".into(),
        salary: "20-30K".into(),
        location: "上海".into(),
        description: j[0].description.clone(),
        url: "https://www.zhipin.com/job_detail/audit-test.html".into(),
        ..Default::default()
    };
    let (audit_job, _) = persistence::save_job(&pool, &seed, &input).await.unwrap();
    let profile_calls = mock.profile_calls.load(Ordering::SeqCst);
    let match_calls = mock.calls.load(Ordering::SeqCst);
    let audit = start_and_wait(&app, token, &pool, audit_id, "score").await;
    assert_eq!(audit.state, "completed");
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), profile_calls + 2);
    assert_eq!(mock.calls.load(Ordering::SeqCst), match_calls + 1);
    assert_eq!(audit.details["progress"]["ai_requests"], 3);
    assert_eq!(audit.details["progress"]["ai_usage"]["input_tokens"], 260);
    assert_eq!(audit.details["progress"]["ai_usage"]["output_tokens"], 80);
    let audit_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", audit.id),
        Value::Null,
    )
    .await;
    let rows = audit_events.as_array().unwrap();
    let error = rows
        .iter()
        .find(|e| e["kind"] == "profile_validation_failed")
        .unwrap();
    assert!(error["job_id"].is_null());
    assert_eq!(error["detail"]["attempt"], 1);
    assert_eq!(error["detail"]["will_retry"], true);
    assert!(
        rows.iter()
            .any(|e| e["kind"] == "score_queued" && e["job_id"] == audit_job)
    );
    let scored_event = rows.iter().find(|e| e["kind"] == "scored").unwrap();
    assert_eq!(scored_event["job_id"], audit_job);
    assert_eq!(scored_event["job_title"], input.title);
    assert_eq!(scored_event["job_company"], input.company);
    assert_eq!(scored_event["job_url"], input.url);
    assert_eq!(scored_event["platform_job_id"], "audit-test");
    let match_id = scored_event["detail"]["match_id"].as_str().unwrap();
    let exact_path = format!("/api/jobs/{audit_job}?account_id={audit_id}&match_id={match_id}");
    let exact = ok(&app, token, "GET", &exact_path, Value::Null).await;
    assert_eq!(exact["matching"]["id"], match_id);
    assert_eq!(exact["matching"]["score"], scored_event["detail"]["score"]);
    assert_eq!(exact["historical_job"], false);
    let old_title = input.title.clone();
    let old_jd = input.description.clone();
    input.title = "已经变更的职位名称".into();
    input
        .description
        .push_str(" 后续新增要求，不属于旧评分的输入。");
    persistence::save_job(&pool, &seed, &input).await.unwrap();
    let historical = ok(&app, token, "GET", &exact_path, Value::Null).await;
    assert_eq!(historical["job"]["title"], old_title);
    assert_eq!(historical["job"]["description"], old_jd);
    assert_eq!(historical["historical_job"], true);
    assert_eq!(historical["current"], false);
    let historic_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", audit.id),
        Value::Null,
    )
    .await;
    assert_eq!(
        historic_events
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "scored")
            .unwrap()["job_title"],
        old_title
    );
    let (denied, _) = call(
        &app,
        token,
        "GET",
        &format!("/api/jobs/{audit_job}?account_id={aid}&match_id={match_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(denied, StatusCode::BAD_REQUEST);
    let (denied, _) = call(
        &app,
        token,
        "GET",
        &format!(
            "/api/jobs/{audit_job}?account_id={audit_id}&match_id={}",
            id()
        ),
        Value::Null,
    )
    .await;
    assert_eq!(denied, StatusCode::BAD_REQUEST);
    // JD变化会重评岗位，当前简历资料继续复用。
    let rescored = start_and_wait(&app, token, &pool, audit_id, "score").await;
    assert_eq!(rescored.details["progress"]["profile_reused"], true);
    assert_eq!(rescored.details["progress"]["ai_requests"], 1);
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), profile_calls + 2);
    let cached = start_and_wait(&app, token, &pool, audit_id, "score").await;
    let cached_events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", cached.id),
        Value::Null,
    )
    .await;
    assert!(
        cached_events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "score_reused" && e["detail"]["match_id"].is_string())
    );
    assert_eq!(mock.calls.load(Ordering::SeqCst), match_calls + 2);
    // 关键词未命中不丢弃原文，不重试提取，不让猜测词进入缓存或评分请求。
    let keyword_ai = AiConfig {
        model: "keyword-profile".into(),
        ..config.clone()
    };
    let keyword_account=ok(&app,token,"POST","/api/accounts",json!({"name":"关键词证据测试","config":BossConfig{ai_override:Some(keyword_ai),rules_override:Some(Rules::default()),..c.clone()}})).await;
    let keyword_id = keyword_account["id"].as_str().unwrap();
    ok(
        &app,
        token,
        "POST",
        "/api/resumes",
        json!({"account_id":keyword_id,"title":"关键词简历","content":resume}),
    )
    .await;
    let keyword_seed = Task {
        id: id(),
        account_id: keyword_id.into(),
        ..seed.clone()
    };
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,'collect','completed',NULL,'{}',?,?)").bind(&keyword_seed.id).bind(keyword_id).bind(keyword_seed.created_at).bind(keyword_seed.updated_at).execute(&pool).await.unwrap();
    persistence::save_job(&pool, &keyword_seed, &input)
        .await
        .unwrap();
    let profile_before = mock.profile_calls.load(Ordering::SeqCst);
    let scored_keywords = start_and_wait(&app, token, &pool, keyword_id, "score").await;
    assert_eq!(scored_keywords.state, "completed");
    assert_eq!(
        mock.profile_calls.load(Ordering::SeqCst),
        profile_before + 1
    );
    assert_eq!(scored_keywords.details["progress"]["ai_requests"], 2);
    assert_eq!(
        scored_keywords.details["progress"]["ai_usage"]["input_tokens"],
        160
    );
    let events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", scored_keywords.id),
        Value::Null,
    )
    .await;
    let notice = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "profile_keywords_filtered")
        .unwrap();
    assert!(notice["job_id"].is_null());
    assert_eq!(notice["detail"]["filtered_keywords"], 4);
    assert!(!notice["detail"].to_string().contains("虚构行业"));
    let data: sqlx::types::Json<Value> =
        sqlx::query_scalar("SELECT data FROM resume_profiles WHERE account_id=?")
            .bind(keyword_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(data["facts"].as_array().unwrap().len(), 2);
    assert_eq!(data["facts"][0]["keywords"], json!(["Rust"]));
    assert_eq!(data["facts"][1]["keywords"], json!([]));
    assert_eq!(data["facts"][0]["evidence"], data["facts"][1]["evidence"]);
    assert!(!data.to_string().contains("虚构行业"));
    start_and_wait(&app, token, &pool, keyword_id, "score").await;
    assert_eq!(
        mock.profile_calls.load(Ordering::SeqCst),
        profile_before + 1
    );
    // 新审计覆盖实际请求、版本不可变、人工意见与历史缺失信息。
    let listing = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(listing["total"], 1);
    let audit_key = listing["items"][0]["source_key"]
        .as_str()
        .unwrap()
        .to_string();
    let audit_path = format!("/api/score-audits/{audit_key}?account_id={keyword_id}");
    let detail = ok(&app, token, "GET", &audit_path, Value::Null).await;
    assert_eq!(detail["audit"]["outcome"], "success");
    assert_eq!(detail["historical_io_missing"], false);
    assert!(
        detail["call"]["request_json"]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("jd_evidence_id")
    );
    assert!(
        !detail["call"]["response_json"]
            .to_string()
            .contains("mock-hidden-reasoning")
    );
    assert_eq!(detail["call"]["input_tokens"], 60);
    let old_request = detail["call"]["request_json"].clone();
    let old_score = detail["audit"]["score"].clone();
    let (denied, _) = call(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{audit_key}?account_id={audit_id}"),
        Value::Null,
    )
    .await;
    assert!(!denied.is_success());
    let review_path = format!("/api/score-audits/{audit_key}/review");
    ok(
        &app,
        token,
        "PUT",
        &review_path,
        json!({"account_id":keyword_id,"reviewed":true}),
    )
    .await;
    let reviewed = ok(&app, token, "GET", &audit_path, Value::Null).await;
    assert_eq!(reviewed["audit"]["score"], old_score);
    assert_eq!(reviewed["audit"]["review_state"], "checked");
    assert!(reviewed["audit"].get("expected_score").is_none());
    assert!(reviewed["audit"].get("review_note").is_none());
    assert!(reviewed["audit"]["reviewed_at"].is_string());
    let calls_before_review = mock.calls.load(Ordering::SeqCst);
    ok(
        &app,
        token,
        "PUT",
        &review_path,
        json!({"account_id":keyword_id,"reviewed":false}),
    )
    .await;
    let unchecked = ok(&app, token, "GET", &audit_path, Value::Null).await;
    assert_eq!(unchecked["audit"]["review_state"], "pending");
    assert!(unchecked["audit"]["reviewed_at"].is_null());
    assert_eq!(unchecked["audit"]["score"], old_score);
    // Historical manual opinions are neither exposed nor fed to scoring; only checked progress remains.
    sqlx::query("UPDATE score_audits SET review_state='needs_adjustment',expected_score=72,review_note='旧版意见，不参与评分' WHERE account_id=? AND source_key=?").bind(keyword_id).bind(audit_key).execute(&pool).await.unwrap();
    let historical_review = ok(&app, token, "GET", &audit_path, Value::Null).await;
    assert_eq!(historical_review["audit"]["review_state"], "checked");
    assert!(historical_review["audit"].get("review_note").is_none());
    let filtered = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={keyword_id}&review_state=checked"),
        Value::Null,
    )
    .await;
    assert_eq!(filtered["total"], 1);
    assert!(filtered["items"][0].get("expected_score").is_none());
    assert_eq!(mock.calls.load(Ordering::SeqCst), calls_before_review);
    let bad_review = Request::builder().method("PUT").uri(&review_path).header("host","127.0.0.1:8080").header("content-type","application/json").header("x-app-token",token).body(axum::body::Body::from(json!({"account_id":keyword_id,"reviewed":true,"expected_score":101,"review_note":"旧意见不再接受"}).to_string())).unwrap();
    let rejected = app.clone().oneshot(bad_review).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let prompts = ok(
        &app,
        token,
        "GET",
        &format!("/api/ai/prompts?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    let base = prompts["active"]["content"].as_str().unwrap();
    let prompt_a=ok(&app,token,"POST","/api/ai/prompts",json!({"account_id":keyword_id,"title":"职责校准A","content":format!("{base}\n补充：优先核对实际职责证据。A") })).await;
    let calls_before = mock.calls.load(Ordering::SeqCst);
    let profiles_before = mock.profile_calls.load(Ordering::SeqCst);
    mock.slow_score.store(true, Ordering::SeqCst);
    let t = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":keyword_id,"kind":"score"}),
    )
    .await;
    let prompt_b=ok(&app,token,"POST","/api/ai/prompts",json!({"account_id":keyword_id,"title":"职责校准B","content":format!("{base}\n补充：优先核对实际职责证据。B") })).await;
    let first = wait(&pool, t["id"].as_str().unwrap()).await;
    assert_eq!(first.state, "completed");
    assert_eq!(
        first.details["snapshot"]["prompt"]["id"],
        prompt_a["version"]["id"]
    );
    let frozen: sqlx::types::Json<Value> = sqlx::query_scalar(
        "SELECT request_json FROM ai_score_calls WHERE account_id=? AND task_id=?",
    )
    .bind(keyword_id)
    .bind(&first.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        frozen["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("实际职责证据。A")
    );
    assert!(
        !frozen["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("实际职责证据。B")
    );
    let second = start_and_wait(&app, token, &pool, keyword_id, "score").await;
    assert_eq!(
        second.details["snapshot"]["prompt"]["id"],
        prompt_b["version"]["id"]
    );
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), profiles_before);
    assert_eq!(mock.calls.load(Ordering::SeqCst), calls_before + 2);
    let old_detail = ok(&app, token, "GET", &audit_path, Value::Null).await;
    assert_eq!(old_detail["call"]["request_json"], old_request);
    ok(
        &app,
        token,
        "POST",
        &format!(
            "/api/ai/prompts/{}/activate",
            prompt_a["version"]["id"].as_str().unwrap()
        ),
        json!({"account_id":keyword_id}),
    )
    .await;
    let reused_prompt = start_and_wait(&app, token, &pool, keyword_id, "score").await;
    assert_eq!(reused_prompt.details["progress"]["reused"], 1);
    assert_eq!(mock.calls.load(Ordering::SeqCst), calls_before + 2);
    let rolled_back_view = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(rolled_back_view["items"][0]["current"], true);
    let (denied, _) = call(
        &app,
        token,
        "POST",
        &format!(
            "/api/ai/prompts/{}/activate",
            prompt_a["version"]["id"].as_str().unwrap()
        ),
        json!({"account_id":audit_id}),
    )
    .await;
    assert!(!denied.is_success());
    // 没有原始交互的旧评分照实展示，人工审计后不会在列表重复。
    let mut legacy: MatchRecord =
        sqlx::query_as("SELECT * FROM matches WHERE account_id=? ORDER BY evaluated_at LIMIT 1")
            .bind(keyword_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    legacy.id = id();
    legacy.result.0.as_object_mut().unwrap().remove("audit_key");
    persistence::save_match(&pool, &keyword_seed, &legacy)
        .await
        .unwrap();
    let legacy_key = format!("match:{}", legacy.id);
    let legacy_detail = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{legacy_key}?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(legacy_detail["historical_io_missing"], true);
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/score-audits/{legacy_key}/review"),
        json!({"account_id":keyword_id,"reviewed":true}),
    )
    .await;
    let count_after = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(count_after["total"], 4);
    let original_failures = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={aid}&outcome=failed"),
        Value::Null,
    )
    .await;
    assert!(original_failures["total"].as_u64().unwrap() > 0);
    // HTTP失败仍保存脱敏响应，旧失败事件与停止中的调用均可审计。
    input.description.push_str(" HTTP失败模拟要求。");
    persistence::save_job(&pool, &keyword_seed, &input)
        .await
        .unwrap();
    mock.force_score_error.store(true, Ordering::SeqCst);
    let failure = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":keyword_id,"kind":"score"}),
    )
    .await;
    assert_eq!(
        wait(&pool, failure["id"].as_str().unwrap()).await.state,
        "failed"
    );
    let failed_list = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={keyword_id}&outcome=failed"),
        Value::Null,
    )
    .await;
    let failed_key = failed_list["items"][0]["source_key"].as_str().unwrap();
    let failed_detail = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{failed_key}?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(failed_detail["call"]["state"], "failed");
    assert!(
        failed_detail["call"]["response_json"]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("[REDACTED]")
    );
    assert!(
        !failed_detail["call"]["response_json"]
            .to_string()
            .contains("mock-hidden-reasoning")
    );
    persistence::event(
        &pool,
        &keyword_seed,
        Some(failed_detail["audit"]["job_id"].as_str().unwrap()),
        "score_failed",
        json!({"error":"历史失败，无原始交互"}),
    )
    .await
    .unwrap();
    let old_event: i64 =
        sqlx::query_scalar("SELECT MAX(id) FROM events WHERE account_id=? AND kind='score_failed'")
            .bind(keyword_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let old_failure_key = format!("event:{old_event}");
    let old_failed = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{old_failure_key}?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(old_failed["historical_io_missing"], true);
    assert_eq!(
        old_failed["audit"]["job_snapshot"]["description"],
        Value::Null
    );
    ok(
        &app,
        token,
        "PUT",
        &format!("/api/score-audits/{old_failure_key}/review"),
        json!({"account_id":keyword_id,"reviewed":true}),
    )
    .await;
    mock.slow_score.store(true, Ordering::SeqCst);
    let cancel_task = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":keyword_id,"kind":"score"}),
    )
    .await;
    let cancel_id = cancel_task["id"].as_str().unwrap();
    let mut started = false;
    for _ in 0..100 {
        let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM ai_score_calls WHERE account_id=? AND task_id=? AND state='running'").bind(keyword_id).bind(cancel_id).fetch_one(&pool).await.unwrap();
        if n > 0 {
            started = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(started);
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{cancel_id}/stop"),
        Value::Null,
    )
    .await;
    assert_eq!(wait(&pool, cancel_id).await.state, "cancelled");
    let cancelled: String =
        sqlx::query_scalar("SELECT outcome FROM score_audits WHERE account_id=? AND task_id=?")
            .bind(keyword_id)
            .bind(cancel_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cancelled, "cancelled");
    // 按账户清理包括原始AI交互和审计，提示词版本与别的账户保留。
    let preview = ok(
        &app,
        token,
        "GET",
        &format!("/api/accounts/{keyword_id}/collection-data"),
        Value::Null,
    )
    .await;
    assert_eq!(preview["counts"]["ai_calls"], 5);
    assert_eq!(preview["counts"]["score_audits"], 7);
    ok(
        &app,
        token,
        "DELETE",
        &format!("/api/accounts/{keyword_id}/collection-data"),
        json!({"confirmation":"清空"}),
    )
    .await;
    let clean = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(clean["total"], 0);
    let kept = ok(
        &app,
        token,
        "GET",
        &format!("/api/ai/prompts?account_id={keyword_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(kept["versions"].as_array().unwrap().len(), 2);
    // The user's misplaced PDF education example: repair once, gate by major, audit, then reuse.
    let education_ai = AiConfig {
        model: "education-profile".into(),
        ..config.clone()
    };
    let education_account = ok(&app, token, "POST", "/api/accounts", json!({"name":"教育专业门槛测试","config":BossConfig{ai_override:Some(education_ai.clone()),rules_override:Some(Rules::default()),..c.clone()}})).await;
    let education_id = education_account["id"].as_str().unwrap();
    let academic = "中南林业科技大学 本科 信息与计算科学 2005-2009";
    ok(&app,token,"POST","/api/resumes",json!({"account_id":education_id,"title":"教育错位模拟简历","content":format!("{resume}\n项目经历\n{academic}")})).await;
    let education_resume: Resume = sqlx::query_as("SELECT * FROM resumes WHERE account_id=?")
        .bind(education_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let previous_ai = AiConfig {
        model: "previous-profile-model".into(),
        ..education_ai.clone()
    };
    let previous_profile = ResumeProfileRecord {
        id: id(),
        account_id: education_id.into(),
        resume_id: education_resume.id.clone(),
        resume_hash: education_resume.content_hash.clone(),
        extractor_hash: get_jobs::ai::resume_profile::extractor_hash(&previous_ai),
        data: sqlx::types::Json(
            json!({"facts":[{"kind":"skill","keywords":["Rust"],"evidence":resume},{"kind":"education","keywords":["本科"],"evidence":academic}]}),
        ),
        source_chars: education_resume.content.chars().count() as u32,
        profile_chars: 300,
        input_tokens: None,
        output_tokens: None,
        created_at: now(),
    };
    persistence::save_profile(&pool, &previous_profile)
        .await
        .unwrap();
    let education_seed = Task {
        id: id(),
        account_id: education_id.into(),
        kind: "collect".into(),
        state: "completed".into(),
        details: sqlx::types::Json(json!({})),
        created_at: now(),
        updated_at: now(),
    };
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,'collect','completed',NULL,'{}',?,?)").bind(&education_seed.id).bind(education_id).bind(education_seed.created_at).bind(education_seed.updated_at).execute(&pool).await.unwrap();
    let education_job = JobInput {
        platform_job_id: "education-major-test".into(),
        title: "木工刀具研发总监".into(),
        description: "Rust。\n本科及以上学历，机械等相关领域专业背景。\n这是模拟的机械研发岗位，仅用于验证学历已满足但专业不符时不会成为高匹配候选。".into(),
        salary: "30-50K".into(),
        url: "https://www.zhipin.com/job_detail/education-major-test.html".into(),
        ..Default::default()
    };
    persistence::save_job(&pool, &education_seed, &education_job)
        .await
        .unwrap();
    let profile_calls_before = mock.profile_calls.load(Ordering::SeqCst);
    let task = start_and_wait(&app, token, &pool, education_id, "score").await;
    assert_eq!(task.state, "completed");
    assert_eq!(task.details["progress"]["scored"], 1);
    assert_eq!(task.details["progress"]["profile_reused"], false);
    assert_eq!(
        mock.profile_calls.load(Ordering::SeqCst),
        profile_calls_before + 1
    );
    let views = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={education_id}"),
        Value::Null,
    )
    .await;
    let view = &views["items"][0];
    assert_eq!(view["current"], true);
    assert_eq!(view["eligible_preview"], false);
    assert_eq!(view["matching"]["recommendation"], "blocked");
    assert_eq!(
        view["matching"]["result"]["assessment"]["education_checks"][1]["candidate"],
        "信息与计算科学"
    );
    let key = view["matching"]["result"]["audit_key"].as_str().unwrap();
    let audit = ok(
        &app,
        token,
        "GET",
        &format!("/api/score-audits/{key}?account_id={education_id}"),
        Value::Null,
    )
    .await;
    assert_eq!(
        audit["audit"]["result_json"]["assessment"]["education_checks"][1]["status"],
        "fail"
    );
    let data: sqlx::types::Json<Value> = sqlx::query_scalar(
        "SELECT data FROM resume_profiles WHERE account_id=? AND extractor_hash=?",
    )
    .bind(education_id)
    .bind(get_jobs::ai::resume_profile::extractor_hash(&education_ai))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(data["facts"][1]["kind"], "education");
    assert_eq!(data["facts"][1]["evidence"], academic);
    let events = ok(
        &app,
        token,
        "GET",
        &format!("/api/tasks/{}/events", task.id),
        Value::Null,
    )
    .await;
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "profile_education_repaired")
    );
    let calls = mock.calls.load(Ordering::SeqCst);
    let profiles = mock.profile_calls.load(Ordering::SeqCst);
    let reused = start_and_wait(&app, token, &pool, education_id, "score").await;
    assert_eq!(reused.details["progress"]["reused"], 1);
    assert_eq!(mock.calls.load(Ordering::SeqCst), calls);
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), profiles);
    assert_skills_pipeline(&app, token, &pool, &mock, &config, &c, resume).await;
    // Run the documented manual cleanup only against this disposable database.
    ok(&app,token,"POST","/api/blacklists",json!({"account_id":education_id,"kind":"company","value":"保留黑名单复位测试","reason":"模拟配置，不随职位清理"})).await;
    let preserved_tables = [
        "accounts",
        "boss_configs",
        "boss_keywords",
        "ai_configs",
        "scoring_rules",
        "blacklists",
        "ai_prompt_versions",
    ];
    let runtime_tables = [
        "score_audits",
        "ai_score_calls",
        "matches",
        "events",
        "tasks",
        "resume_profiles",
        "resumes",
        "jobs",
    ];
    let mut preserved_counts = Vec::new();
    for table in preserved_tables {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM `{table}`"))
            .fetch_one(&pool)
            .await
            .unwrap();
        preserved_counts.push(count);
    }
    let mut outside_counts = Vec::new();
    for table in runtime_tables {
        let count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM `{table}` WHERE account_id<>?"
        ))
        .bind(education_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        outside_counts.push(count);
    }
    let script = maintenance::reset_resume_and_jobs();
    let outside_snapshots: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM job_snapshots s JOIN jobs j ON j.id=s.job_id WHERE j.account_id<>?",
    )
    .bind(education_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let targeted = script.replace(
        "INSERT INTO reset_scope VALUES (NULL);",
        &format!("INSERT INTO reset_scope VALUES ('{education_id}');"),
    );
    assert_ne!(targeted, script);
    let mut connection = pool.acquire().await.unwrap();
    sqlx::raw_sql(&targeted)
        .execute(&mut *connection)
        .await
        .unwrap();
    for (i, table) in runtime_tables.into_iter().enumerate() {
        let count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM `{table}` WHERE account_id=?"
        ))
        .bind(education_id)
        .fetch_one(&mut *connection)
        .await
        .unwrap();
        assert_eq!(count, 0, "selected account must be cleared: {table}");
        let outside: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM `{table}` WHERE account_id<>?"
        ))
        .bind(education_id)
        .fetch_one(&mut *connection)
        .await
        .unwrap();
        assert_eq!(
            outside, outside_counts[i],
            "other accounts must survive: {table}"
        );
    }
    let snapshots: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM job_snapshots WHERE job_id=?")
        .bind(view["job"]["id"].as_str().unwrap())
        .fetch_one(&mut *connection)
        .await
        .unwrap();
    assert_eq!(snapshots, 0);
    let remaining_outside_snapshots: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM job_snapshots s JOIN jobs j ON j.id=s.job_id WHERE j.account_id<>?",
    )
    .bind(education_id)
    .fetch_one(&mut *connection)
    .await
    .unwrap();
    assert_eq!(remaining_outside_snapshots, outside_snapshots);
    for _ in 0..2 {
        sqlx::raw_sql(script)
            .execute(&mut *connection)
            .await
            .unwrap();
    }
    for table in runtime_tables.into_iter().chain(["job_snapshots"]) {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM `{table}`"))
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(count, 0, "all runtime data must be cleared: {table}");
    }
    for (i, table) in preserved_tables.into_iter().enumerate() {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM `{table}`"))
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(
            count, preserved_counts[i],
            "configuration must survive: {table}"
        );
    }
    handle.abort();
    let _ = std::fs::remove_dir_all(profile_dir);
    // Only configuration fixtures remain after verifying the documented cleanup.
}

async fn assert_skills_pipeline(
    app: &Router,
    token: &str,
    pool: &sqlx::SqlitePool,
    mock: &Mock,
    config: &AiConfig,
    c: &BossConfig,
    resume: &str,
) {
    // Declared skills are versioned, do not require a second body extraction, and survive split retries.
    let supplementary_ai = AiConfig {
        model: "split-model".into(),
        batch_size: 10,
        ..(*config).clone()
    };
    let supplementary_account=ok(app,token,"POST","/api/accounts",json!({"name":"本人补充与拆批测试","config":BossConfig{ai_override:Some(supplementary_ai),rules_override:Some(Rules::default()),..(*c).clone()}})).await;
    let supplementary_id = supplementary_account["id"].as_str().unwrap();
    let original=ok(app,token,"POST","/api/resumes",json!({"account_id":supplementary_id,"title":"模拟资料","content":resume,"technical_skills":"python, Python","skill_practices":"移动端自动化构建与分发。"})).await;
    assert_eq!(original["technical_skills"], "Python");
    let same=ok(app,token,"POST","/api/resumes",json!({"account_id":supplementary_id,"title":"模拟资料","content":resume,"technical_skills":"Python","skill_practices":"移动端自动化构建与分发。"})).await;
    assert_eq!(same["id"], original["id"]);
    let supplementary_seed = Task {
        id: id(),
        account_id: supplementary_id.into(),
        kind: "collect".into(),
        state: "completed".into(),
        details: sqlx::types::Json(json!({})),
        created_at: now(),
        updated_at: now(),
    };
    get_jobs::db::TaskRepository::insert(&mut pool.acquire().await.unwrap(), &supplementary_seed)
        .await
        .unwrap();
    get_jobs::db::TaskRepository::new(pool.clone())
        .finish(&supplementary_seed.id, "completed")
        .await
        .unwrap();
    for i in 0..4 {
        let input = JobInput {
            platform_job_id: format!("split-job-{i}"),
            title: "Rust Python 工程师".into(),
            company: "模拟公司".into(),
            description:
                "负责Rust接口开发，要求熟悉Python，参与项目维护和持续交付，具备良好的项目协作能力。"
                    .into(),
            url: format!("https://www.zhipin.com/job_detail/split-job-{i}.html"),
            ..Default::default()
        };
        persistence::save_job(pool, &supplementary_seed, &input)
            .await
            .unwrap();
    }
    let started_calls = mock.calls.load(Ordering::SeqCst);
    let run = start_and_wait(app, token, pool, supplementary_id, "score").await;
    assert_eq!(run.state, "completed");
    assert_eq!(run.details["progress"]["scored"], 4);
    assert_eq!(run.details["progress"]["failed"], 0);
    assert_eq!(run.details["progress"]["effective_batch_size"], 3);
    assert_eq!(mock.calls.load(Ordering::SeqCst) - started_calls, 6);
    let views = ok(
        app,
        token,
        "GET",
        &format!("/api/jobs?account_id={supplementary_id}"),
        Value::Null,
    )
    .await;
    for view in views["items"].as_array().unwrap() {
        assert_eq!(
            view["matching"]["result"]["core_coverage"]["percentage"],
            100
        );
        assert_eq!(
            view["matching"]["result"]["core_skill_sources"][0],
            "declared_technology"
        );
        assert_eq!(
            view["matching"]["result"]["skill_adjustments"][0]["previous_status"],
            "missing"
        );
    }
    let attempts:Vec<(String,i64)>=sqlx::query_as("SELECT outcome,COUNT(*) FROM score_audits WHERE account_id=? GROUP BY outcome ORDER BY outcome").bind(supplementary_id).fetch_all(pool).await.unwrap();
    assert_eq!(attempts, [("failed".into(), 5), ("success".into(), 4)]);
    let profile_calls = mock.profile_calls.load(Ordering::SeqCst);
    let revised=ok(app,token,"POST","/api/resumes",json!({"account_id":supplementary_id,"title":"模拟资料","content":resume,"technical_skills":"Python,Docker","skill_practices":"移动端自动化构建与分发。"})).await;
    assert_ne!(revised["id"], original["id"]);
    let rerun = start_and_wait(app, token, pool, supplementary_id, "score").await;
    assert_eq!(rerun.state, "completed");
    assert_eq!(rerun.details["progress"]["profile_reused"], true);
    assert_eq!(mock.profile_calls.load(Ordering::SeqCst), profile_calls);
    let revised_id = revised["id"].as_str().unwrap();
    let copied:i64=sqlx::query_scalar("SELECT COUNT(*) FROM resume_profiles WHERE account_id=? AND resume_id=? AND input_tokens IS NULL AND output_tokens IS NULL").bind(supplementary_id).bind(revised_id).fetch_one(pool).await.unwrap();
    assert_eq!(copied, 1);
}

#[tokio::test]
async fn resume_skills_and_truncation_pipeline() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    let mock = Mock::default();
    let server = Router::new()
        .route("/v1/chat/completions", post(ai))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let state = AppState::new(pool.clone()).unwrap();
    let app = router(state);
    let boot = ok(&app, "", "GET", "/api/bootstrap", Value::Null).await;
    let token = boot["token"].as_str().unwrap();
    let config = AiConfig {
        base_url: format!("http://{address}/v1"),
        model: "split-model".into(),
        api_key_env: "GET_JOBS_TEST_AI_KEY".into(),
        ..Default::default()
    };
    let resume = "我是一名后端工程师，具备Rust服务开发经验，负责Rust业务接口、数据库访问、自动化测试和服务维护。熟悉项目协作与问题排查，以上内容为集成测试模拟简历。";
    assert_skills_pipeline(
        &app,
        token,
        &pool,
        &mock,
        &config,
        &BossConfig::default(),
        resume,
    )
    .await;
    handle.abort();
}
