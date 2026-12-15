use super::*;
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::post,
};
use futures_util::StreamExt;
use std::sync::{Arc, Mutex};

fn code(error: &anyhow::Error) -> &str {
    error.downcast_ref::<DependencyError>().unwrap().code
}

#[test]
fn deepseek_structured_requests_are_non_streaming_and_non_thinking() {
    let mut config = AiConfig {
        model: "deepseek-flash".into(),
        base_url: "https://api.deepseek.com".into(),
        ..Default::default()
    };
    let extraction = json!({"purpose":"extract_resume_profile"});
    let body = payload(&config, json!([]), &extraction);
    assert_eq!(body["stream"], false);
    assert_eq!(body["thinking"]["type"], "disabled");
    assert_eq!(body["max_tokens"], 8192);
    assert_eq!(
        payload(&config, json!([]), &json!({"test":true}))["max_tokens"],
        128
    );
    let matching = payload(&config, json!([]), &json!({"jobs":[]}));
    assert_eq!(matching["thinking"]["type"], "disabled");
    assert!(matching.get("max_tokens").is_none());
    config.base_url = "https://api.example.test/v1".into();
    assert!(
        payload(&config, json!([]), &extraction)
            .get("thinking")
            .is_none()
    );
}

#[test]
fn ai_json_logs_keep_actual_payload_but_exclude_credentials_and_reasoning() {
    use std::io::Write;
    #[derive(Clone)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let sink = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || Capture(sink.clone()))
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let span = tracing::info_span!("ai_call", ai_request_id = "call-test");
        let _entered = span.enter();
        log_json(
            "ai_request_json",
            &json!({"thinking":{"type":"disabled"},"messages":[{"content":"visible-request"}],"api_key":"do-not-print","echo":"configured-secret"}),
            "configured-secret",
        );
        log_json(
            "ai_response_json",
            &json!({"choices":[{"message":{"content":"visible-response","reasoning_content":"private-thinking"}}],"authorization":"private-auth"}),
            "configured-secret",
        );
    });
    let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
    for expected in [
        "call-test",
        "ai_request_json",
        "ai_response_json",
        "visible-request",
        "visible-response",
        "disabled",
    ] {
        assert!(output.contains(expected), "missing {expected}");
    }
    for secret in [
        "configured-secret",
        "do-not-print",
        "private-thinking",
        "private-auth",
    ] {
        assert!(!output.contains(secret));
    }
}

#[test]
fn html_sse_empty_and_invalid_responses_are_classified_without_body_leaks() {
    for (body, description) in [
        ("<html>secret-response-do-not-log</html>", "HTML页面"),
        ("data: secret-response-do-not-log\n\n", "SSE流式响应"),
        ("\r\n  ", "空响应"),
        ("{\"secret-response-do-not-log\":", "不完整或无效JSON"),
    ] {
        let error = decode(body.as_bytes(), "text/plain", 200).unwrap_err();
        assert_eq!(code(&error), "AI_HTTP_NON_JSON");
        assert!(error.to_string().contains(description));
        assert!(!error.to_string().contains("secret-response-do-not-log"));
    }
    assert!(decode(b"\n\n{\"choices\":[]}", "text/plain", 200).is_ok());
    assert!(
        decode(
            "\n\u{feff}{\"choices\":[]}".as_bytes(),
            "application/json",
            200
        )
        .is_ok()
    );
    let error = decode(
        br#"{"error":{"message":"secret-response-do-not-log"}}"#,
        "application/json",
        200,
    )
    .unwrap_err();
    assert_eq!(code(&error), "AI_PROVIDER_ERROR");
    assert!(!error.to_string().contains("secret-response-do-not-log"));
}

#[tokio::test]
async fn http_boundary_checks_headers_sizes_status_and_body_timeout() {
    let recorded = Arc::new(Mutex::new(None));
    let captured = recorded.clone();
    let app = Router::new()
        .route(
            "/ok/chat/completions",
            post(
                move |headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
                    let captured = captured.clone();
                    async move {
                        assert_eq!(headers.get("accept").unwrap(), "application/json");
                        assert_eq!(headers.get("accept-encoding").unwrap(), "identity");
                        *captured.lock().unwrap() = Some(body);
                        Response::builder()
                            .header("content-type", "text/plain")
                            .body(Body::from(
                                "\n\n{\"choices\":[{\"message\":{\"content\":\"{}\"}}]} ",
                            ))
                            .unwrap()
                    }
                },
            ),
        )
        .route(
            "/html/chat/completions",
            post(|| async {
                Response::builder()
                    .header("content-type", "text/html")
                    .body(Body::from("<html>private-body-not-for-output</html>"))
                    .unwrap()
            }),
        )
        .route(
            "/gzip/chat/completions",
            post(|| async {
                Response::builder()
                    .header("content-encoding", "gzip")
                    .body(Body::from("private-body-not-for-output"))
                    .unwrap()
            }),
        )
        .route(
            "/error/chat/completions",
            post(|| async { (StatusCode::UNAUTHORIZED, "private-body-not-for-output") }),
        )
        .route(
            "/slow/chat/completions",
            post(|| async {
                let (tx, rx) = tokio::sync::oneshot::channel::<
                    std::result::Result<&'static [u8], std::io::Error>,
                >();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    let _ = tx.send(Ok(b"{}"));
                });
                let stream = futures_util::stream::once(async {
                    Ok::<&'static [u8], std::io::Error>(b"\n")
                })
                .chain(futures_util::stream::once(async { rx.await.unwrap() }));
                Response::builder()
                    .header("content-type", "application/json")
                    .body(Body::from_stream(stream))
                    .unwrap()
            }),
        )
        .route(
            "/large/chat/completions",
            post(|| async { "x".repeat(MAX_RESPONSE_BYTES + 1) }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let config = |path: &str| AiConfig {
        base_url: format!("http://{address}/{path}"),
        model: "test".into(),
        timeout_seconds: 1,
        ..Default::default()
    };
    let c = config("ok");
    let input = json!({"test":true});
    let body = payload(&c, json!([]), &input);
    assert!(send(&c, "test-only-key", body).await.is_ok());
    assert_eq!(recorded.lock().unwrap().as_ref().unwrap()["stream"], false);
    for (path, expected) in [
        ("html", "AI_HTTP_NON_JSON"),
        ("gzip", "AI_RESPONSE_ENCODING"),
        ("error", "AI_HTTP_ERROR"),
        ("slow", "AI_RESPONSE_TIMEOUT"),
        ("large", "AI_RESPONSE_TOO_LARGE"),
    ] {
        let error = send(&config(path), "test-only-key", json!({}))
            .await
            .unwrap_err();
        assert_eq!(code(&error), expected, "{path}: {error}");
        assert!(!error.to_string().contains("private-body-not-for-output"));
        assert!(!error.to_string().contains("test-only-key"));
    }
    server.abort();
}

#[tokio::test]
#[ignore = "requires AI_CONNECTION_ACCOUNT_ID and AI_CONNECTION_TASK_ID; one <=128-output-token synthetic request, no resume/jobs"]
async fn saved_config_connection_smoke_without_resume() {
    let account = std::env::var("AI_CONNECTION_ACCOUNT_ID").expect("provide account id");
    let task_id = std::env::var("AI_CONNECTION_TASK_ID").expect("provide task id");
    dotenvy::from_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env")).ok();
    let tasks: Value = reqwest::Client::new()
        .get("http://127.0.0.1:8080/api/tasks")
        .query(&[("account_id", account)])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let task = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task_id)
        .expect("task not found");
    let config: AiConfig =
        serde_json::from_value(task["details"]["snapshot"]["ai"].clone()).unwrap();
    assert_eq!(
        reqwest::Url::parse(&config.base_url).unwrap().host_str(),
        Some("api.deepseek.com")
    );
    let started = std::time::Instant::now();
    let reply = crate::service::ai::request_measured(
        &config,
        &crate::ai_keys::Store::new(crate::db::connect(&crate::config::Settings::from_env().unwrap()).await.unwrap()).read(&config).await.unwrap(),
        "只返回JSON对象{\"ok\":true}，不要解释。",
        None,
        json!({"test":true}),
    )
    .await
    .unwrap_or_else(|error| panic!("small synthetic connection check failed: {error}"));
    reply.validate_output().unwrap();
    let parsed: Value =
        serde_json::from_str(&reply.text).expect("synthetic response content not JSON");
    assert_eq!(parsed.get("ok"), Some(&Value::Bool(true)));
    println!(
        "synthetic_connection_ok elapsed_ms={} input_tokens={:?} output_tokens={:?}",
        started.elapsed().as_millis(),
        reply.usage.as_ref().map(|u| u.input_tokens),
        reply.usage.as_ref().map(|u| u.output_tokens)
    );
}
