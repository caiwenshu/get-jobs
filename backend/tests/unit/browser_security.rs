use super::*;
use axum::{
    Json, Router, extract::WebSocketUpgrade, extract::ws::Message as WsMessage, routing::get,
};

#[test]
fn recognizes_security_documents_without_treating_job_query_tokens_as_verification() {
    assert_eq!(
        security_path("https://www.zhipin.com/web/passport/zp/security.html?token=private"),
        Some("/web/passport/zp/security.html".into())
    );
    assert!(security_path("https://www.zhipin.com/web/common/security-check").is_some());
    assert!(
        security_path("https://www.zhipin.com/job_detail/id.html?securityId=verify-token")
            .is_none()
    );
    assert!(security_path("https://evil.test/web/passport/zp/security.html").is_none());
    assert!(security_path("https://www.zhipin.com/job_detail/verify-token.html").is_none());
    let mut alert = None;
    record(
        &json!({"method":"Page.frameRequestedNavigation","params":{"url":"https://www.zhipin.com/web/passport/zp/security.html?token=private"}}),
        &mut alert,
    );
    record(
        &json!({"method":"Page.frameNavigated","params":{"frame":{"url":"https://www.zhipin.com/"}}}),
        &mut alert,
    );
    assert!(
        matches!(alert,Some(Alert::Verification(ref path)) if path=="/web/passport/zp/security.html")
    );
}

#[tokio::test]
async fn observes_transient_security_and_rejects_unowned_page_targets() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/json/list",get(move ||async move {
            Json(json!([{"id":"own-target","type":"page","webSocketDebuggerUrl":format!("ws://{address}/devtools/page/own-target")}]))
        }))
        .route("/devtools/page/own-target",get(|ws:WebSocketUpgrade|async move {
            ws.on_upgrade(|mut socket|async move {
                let Some(Ok(WsMessage::Text(text)))=socket.recv().await else {return};
                let request:Value=serde_json::from_str(text.as_ref()).unwrap();
                assert_eq!(request["method"],"Page.enable");
                for value in [
                    json!({"method":"Page.frameNavigated","params":{"frame":{"url":"https://www.zhipin.com/web/passport/zp/security.html?token=private"}}}),
                    json!({"method":"Page.frameNavigated","params":{"frame":{"url":"https://www.zhipin.com/"}}}),
                    json!({"id":request["id"],"result":{}}),
                ] {socket.send(WsMessage::Text(value.to_string().into())).await.unwrap();}
                let _ = socket.recv().await;
            })
        }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let watch = SecurityWatch::start(
        &client,
        &address.to_string(),
        "own-target",
        Arc::new(BrowserLog::default()),
    )
    .await
    .unwrap();
    let error = watch.check().unwrap_err();
    assert_eq!(
        error.downcast_ref::<DependencyError>().unwrap().code,
        "BOSS_SECURITY_VERIFICATION_REQUIRED"
    );
    assert!(!error.to_string().contains("token="));
    assert!(!error.to_string().contains("private"));
    drop(watch);
    assert!(
        SecurityWatch::start(
            &client,
            &address.to_string(),
            "other-account-target",
            Arc::new(BrowserLog::default())
        )
        .await
        .is_err()
    );
    server.abort();
}
