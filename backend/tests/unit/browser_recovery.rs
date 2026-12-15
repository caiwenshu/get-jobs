use super::*;
use crate::service::browser::Driver;
use axum::{
    Json, Router,
    extract::{Path as ApiPath, State, WebSocketUpgrade, ws::Message as WsMessage},
    http::StatusCode,
    routing::{delete, get, post},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

struct MockChrome {
    address: String,
    profile: PathBuf,
    created: AtomicUsize,
    attached: AtomicUsize,
    has_window: AtomicBool,
    windows_opened: AtomicUsize,
}

async fn mock_chrome(profile: &Path) -> (Arc<MockChrome>, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let state = Arc::new(MockChrome {
        address: listener.local_addr().unwrap().to_string(),
        profile: profile.into(),
        created: AtomicUsize::new(0),
        attached: AtomicUsize::new(0),
        has_window: AtomicBool::new(true),
        windows_opened: AtomicUsize::new(0),
    });
    let router=Router::new()
        .route("/json/version",get(|State(s):State<Arc<MockChrome>>|async move {
            Json(json!({"webSocketDebuggerUrl":format!("ws://{}/devtools/browser/mock",s.address)}))
        }))
        .route("/devtools/browser/mock",get(|State(s):State<Arc<MockChrome>>,ws:WebSocketUpgrade|async move {
            ws.on_upgrade(move |mut socket|async move {
                while let Some(Ok(WsMessage::Text(message)))=socket.recv().await {
                    let request:Value=serde_json::from_str(message.as_ref()).unwrap();
                    let result=match request["method"].as_str().unwrap() {
                        "Browser.getBrowserCommandLine"=>json!({"arguments":[format!("--user-data-dir={}",s.profile.display())]}),
                        "Target.getTargets"=>json!({"targetInfos":if s.has_window.load(Ordering::SeqCst){vec![json!({"type":"page"})]}else{vec![]}}),
                        "Target.createTarget"=>{
                            assert_eq!(request["params"],json!({"url":"about:blank","newWindow":true}));
                            s.windows_opened.fetch_add(1,Ordering::SeqCst);
                            s.has_window.store(true,Ordering::SeqCst);
                            json!({"targetId":"restored-page"})
                        },
                        method=>panic!("unexpected CDP command: {method}"),
                    };
                    socket.send(WsMessage::Text(json!({"id":request["id"],"result":result}).to_string().into())).await.unwrap();
                }
            })
        }))
        .route("/session",post(|State(s):State<Arc<MockChrome>>,Json(body):Json<Value>|async move {
            s.created.fetch_add(1,Ordering::SeqCst);
            let options=&body["capabilities"]["alwaysMatch"]["goog:chromeOptions"];
            assert_eq!(options["debuggerAddress"],s.address);
            assert!(options.get("args").is_none(),"reattachment must not launch a second Chrome");
            assert!(s.has_window.load(Ordering::SeqCst),"ChromeDriver needs an existing page");
            s.attached.fetch_add(1,Ordering::SeqCst);
            Json(json!({"value":{"sessionId":"recovered-session","capabilities":{"goog:chromeOptions":{"debuggerAddress":s.address}}}}))
        }))
        .route("/session/{id}/timeouts",post(|ApiPath(id):ApiPath<String>|async move {
            if id=="recovered-session" {(StatusCode::OK,Json(json!({"value":null})))}
            else {(StatusCode::NOT_FOUND,Json(json!({"value":{"error":"invalid session id"}})))}
        }))
        .route("/session/recovered-session/goog/cdp/execute",post(|Json(body):Json<Value>|async move {
            Json(json!({"value":match body["cmd"].as_str().unwrap(){"Runtime.disable"=>json!({}),"Page.getFrameTree"=>json!({"frameTree":{"frame":{"id":"main"}}}),"Runtime.evaluate"=>json!({"result":{"value":"logged_in"}}),other=>panic!("unexpected command: {other}")}}))
        }))
        .route("/session/recovered-session",delete(||async {Json(json!({"value":null}))}))
        .with_state(state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (state, server)
}

fn temporary_profile() -> PathBuf {
    let path = std::env::temp_dir().join(format!("get-jobs recovery {}", crate::model::id()));
    std::fs::create_dir_all(&path).unwrap();
    std::fs::canonicalize(path).unwrap()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

#[tokio::test]
async fn legacy_window_attaches_once_then_reuses_session_without_touching_login_data() {
    let profile = temporary_profile();
    std::fs::write(profile.join("login-sentinel"), "preserved").unwrap();
    let (chrome, server) = mock_chrome(&profile).await;
    let port = chrome.address.rsplit(':').next().unwrap();
    std::fs::write(
        profile.join("DevToolsActivePort"),
        format!("{port}\n/devtools/browser/mock"),
    )
    .unwrap();
    let base = format!("http://{}", chrome.address);
    let driver = Driver::connect(&base, &profile).await.unwrap();
    assert_eq!(driver.status().await.unwrap(), "logged_in");
    assert_eq!(
        read_record(&profile).unwrap().session_id.as_deref(),
        Some("recovered-session")
    );
    drop(driver); // Simulate lost in-memory AppState while Chrome and ChromeDriver remain alive.
    std::fs::remove_file(profile.join("DevToolsActivePort")).unwrap();
    let driver = Driver::connect(&base, &profile).await.unwrap();
    assert_eq!(chrome.created.load(Ordering::SeqCst), 1);
    assert_eq!(chrome.attached.load(Ordering::SeqCst), 1);
    assert_eq!(chrome.windows_opened.load(Ordering::SeqCst), 0);
    driver.close().await.unwrap();
    assert!(!record_path(&profile).exists());
    assert_eq!(
        std::fs::read_to_string(profile.join("login-sentinel")).unwrap(),
        "preserved"
    );
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn background_chrome_with_no_tabs_gets_a_window_before_driver_attachment() {
    let profile = temporary_profile();
    let (chrome, server) = mock_chrome(&profile).await;
    chrome.has_window.store(false, Ordering::SeqCst);
    save(
        &profile,
        &Recovery {
            debugger_address: chrome.address.clone(),
            session_id: None,
            webdriver_base: None,
        },
    )
    .unwrap();
    let driver = Driver::connect(&format!("http://{}", chrome.address), &profile)
        .await
        .unwrap();
    assert_eq!(chrome.windows_opened.load(Ordering::SeqCst), 1);
    assert_eq!(chrome.attached.load(Ordering::SeqCst), 1);
    assert_eq!(driver.status().await.unwrap(), "logged_in");
    driver.close().await.unwrap();
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn missing_old_session_attaches_to_verified_chrome_on_replacement_driver() {
    let profile = temporary_profile();
    let (chrome, server) = mock_chrome(&profile).await;
    let base = format!("http://{}", chrome.address);
    save(
        &profile,
        &Recovery {
            debugger_address: chrome.address.clone(),
            session_id: Some("expired-session".into()),
            webdriver_base: Some(base.clone()),
        },
    )
    .unwrap();
    let driver = Driver::connect(&base, &profile).await.unwrap();
    assert_eq!(driver.status().await.unwrap(), "logged_in");
    assert_eq!(chrome.attached.load(Ordering::SeqCst), 1);
    assert_eq!(
        read_record(&profile).unwrap().session_id.as_deref(),
        Some("recovered-session")
    );
    driver.close().await.unwrap();
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn reused_debug_port_cannot_attach_to_a_different_accounts_profile() {
    let profile = temporary_profile();
    let other = temporary_profile();
    let (chrome, server) = mock_chrome(&other).await;
    save(
        &profile,
        &Recovery {
            debugger_address: chrome.address.clone(),
            session_id: None,
            webdriver_base: None,
        },
    )
    .unwrap();
    assert!(find(&client(), &profile).await.is_none());
    assert_eq!(chrome.created.load(Ordering::SeqCst), 0);
    std::fs::remove_file(record_path(&profile)).unwrap();
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
    std::fs::remove_dir_all(other).unwrap();
}

#[test]
fn recovery_records_are_private_and_only_removed_by_the_matching_session() {
    let profile = temporary_profile();
    save(
        &profile,
        &Recovery {
            debugger_address: "127.0.0.1:9222".into(),
            session_id: Some("my-session".into()),
            webdriver_base: None,
        },
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(record_path(&profile))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    remove_if_session(&profile, "another-session");
    assert!(record_path(&profile).exists());
    remove_if_session(&profile, "my-session");
    assert!(!record_path(&profile).exists());
    std::fs::remove_dir_all(profile).unwrap();
}

#[test]
fn remote_or_malformed_debuggers_and_session_paths_are_rejected() {
    for address in [
        "example.com:9222",
        "127.0.0.1:0",
        "127.0.0.1:9222/path",
        "user@localhost:9222",
        "localhost:9222?secret=value",
        "localhost:9222#fragment",
    ] {
        assert!(local_debugger(address).is_none(), "{address}");
    }
    for address in ["127.0.0.1:9222", "localhost:9222", "[::1]:9222"] {
        assert!(local_debugger(address).is_some(), "{address}");
    }
    let profile = temporary_profile();
    std::fs::write(
        record_path(&profile),
        serde_json::to_vec(&Recovery {
            debugger_address: "127.0.0.1:9222".into(),
            session_id: Some("../other".into()),
            webdriver_base: None,
        })
        .unwrap(),
    )
    .unwrap();
    assert!(read_record(&profile).is_none());
    std::fs::remove_file(record_path(&profile)).unwrap();
    std::fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn debugger_cannot_redirect_verification_to_remote_websocket() {
    let profile = temporary_profile();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let app = Router::new().route(
        "/json/version",
        get(|| async {
            Json(json!({"webSocketDebuggerUrl":"ws://example.com:9222/devtools/browser/mock"}))
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let record = Recovery {
        debugger_address: address,
        session_id: None,
        webdriver_base: None,
    };
    assert!(!verified(&client(), &record, &profile).await);
    server.abort();
    std::fs::remove_dir_all(profile).unwrap();
}
