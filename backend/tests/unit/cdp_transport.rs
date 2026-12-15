use super::*;
#[test]
fn only_same_port_loopback_browser_sockets_are_allowed() {
    assert!(socket_url("ws://127.0.0.1:9222/devtools/browser/test-browser", 9222).is_ok());
    for url in [
        "ws://example.com:9222/devtools/browser/test",
        "ws://127.0.0.1:9223/devtools/browser/test",
        "ws://user:secret@127.0.0.1:9222/devtools/browser/test",
        "ws://127.0.0.1:9222/devtools/page/test",
        "ws://127.0.0.1:9222/devtools/browser/test?token=secret",
        "ws://127.0.0.1:9222/devtools/browser/",
    ] {
        assert!(socket_url(url, 9222).is_err());
    }
}
#[tokio::test]
async fn delivery_child_is_attached_only_when_opener_and_origin_match() {
    use axum::{
        Router,
        extract::ws::{Message as WsMessage, WebSocketUpgrade},
        routing::get,
    };
    use std::sync::{Arc, atomic::AtomicUsize};
    let evaluations = Arc::new(AtomicUsize::new(0));
    let evaluated = evaluations.clone();
    let app=Router::new().route("/devtools/browser/test",get(move|ws:WebSocketUpgrade|{
        let evaluated=evaluated.clone();
        async move {ws.on_upgrade(move|mut socket|async move {
            while let Some(Ok(WsMessage::Text(text)))=socket.recv().await {
                let r:Value=serde_json::from_str(text.as_ref()).unwrap();
                let result=match r["method"].as_str().unwrap(){
                    "Browser.getVersion"=>json!({"product":"Chrome/150.0"}),
                    "Target.getTargets"=>json!({"targetInfos":[{"targetId":"parent","type":"page","url":"https://www.zhipin.com/job_detail/current.html"}]}),
                    "Target.getTargetInfo"=>json!({"targetInfo":{"targetId":r["params"]["targetId"],"type":"page","openerId":if r["params"]["targetId"]=="owned"{"parent"}else{"other-account"},"url":"https://www.zhipin.com/web/geek/chat"}}),
                    "Target.attachToTarget"=>json!({"sessionId":format!("session-{}",r["params"]["targetId"].as_str().unwrap())}),
                    "Target.detachFromTarget"=>{assert_eq!(r["params"]["sessionId"],"session-owned");json!({})},
                    "Runtime.evaluate"=>{assert_eq!(r["sessionId"],"session-owned");evaluated.fetch_add(1,Ordering::Relaxed);json!({"result":{"value":{"state":"prepared"}}})},
                    other=>panic!("unexpected command {other}")
                };
                socket.send(WsMessage::Text(json!({"id":r["id"],"result":result}).to_string().into())).await.unwrap();
            }
        })}
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let url = socket_url(
        &format!("ws://127.0.0.1:{port}/devtools/browser/test"),
        port,
    )
    .unwrap();
    let session = CdpSession::connect(&url).await.unwrap();
    assert_eq!(
        session.eval_child("owned", "1".into()).await.unwrap()["result"]["value"]["state"],
        "prepared"
    );
    assert!(
        session
            .eval_child("unrelated", "1".into())
            .await
            .unwrap_err()
            .to_string()
            .contains("不属于当前账户")
    );
    assert_eq!(
        evaluations.load(Ordering::Relaxed),
        1,
        "unrelated pages never receive a script"
    );
    server.abort();
}
