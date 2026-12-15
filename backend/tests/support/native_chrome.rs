//! A separate local process implementing the small CDP surface used by the adapter.
use axum::{
    Json, Router,
    extract::{State, WebSocketUpgrade, ws::Message},
    routing::get,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
pub fn script(directory: &Path, child_filter: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(directory).unwrap();
    let script = directory.join("fake-chrome");
    let quote = |p: &Path| format!("'{}'", p.to_str().unwrap().replace('\'', "'\\''"));
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nexec {} --exact '{}' --nocapture --test-threads=1 -- \"$@\"\n",
            quote(&std::env::current_exe().unwrap()),
            child_filter
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

struct Fake {
    port: u16,
    profile: PathBuf,
    url: Mutex<String>,
    loader: AtomicUsize,
    shutdown: CancellationToken,
    events: Mutex<Vec<tokio::sync::mpsc::UnboundedSender<Value>>>,
}
async fn socket(state: Arc<Fake>, ws: WebSocketUpgrade, page: bool) -> axum::response::Response {
    ws.on_upgrade(move |mut socket| async move {
        let(tx,mut rx)=tokio::sync::mpsc::unbounded_channel();
        if page {state.events.lock().unwrap().push(tx);}
        loop {
            tokio::select!{
                _=state.shutdown.cancelled()=>break,
                event=rx.recv(), if page => {
                    if let Some(event)=event && socket.send(Message::Text(event.to_string().into())).await.is_err(){break;}
                }
                message=socket.recv()=>{
                    let Some(Ok(Message::Text(text)))=message else {break};
                    let request:Value=serde_json::from_str(text.as_ref()).unwrap();
                    let method=request["method"].as_str().unwrap();
                    use std::io::Write;
                    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(state.profile.join("commands.log")).unwrap(),"{method}").unwrap();
                    if !page && (method.starts_with("Page.")||method.starts_with("Runtime.")) {assert_eq!(request["sessionId"],"page-session");}
                    if method.starts_with("Browser.")||method.starts_with("Target.") {assert!(request.get("sessionId").is_none());}
                    let result=match method {
                        "Browser.getVersion"=>json!({"product":"Chrome/158.0.0.0"}),
                        "Target.getTargets"=>json!({"targetInfos":[{"targetId":"account-page","type":"page","url":state.url.lock().unwrap().clone()}]}),
                        "Target.attachToTarget"=>{assert_eq!(request["params"]["targetId"],"account-page");assert_eq!(request["params"]["flatten"],true);json!({"sessionId":"page-session"})},
                        "Target.getTargetInfo"=>{assert_eq!(request["params"]["targetId"],"account-page");json!({"targetInfo":{"targetId":"account-page"}})},
                        "Browser.getWindowForTarget"=>{assert_eq!(request["params"]["targetId"],"account-page");json!({"windowId":1,"bounds":{"windowState":"normal"}})},
                        "Browser.setWindowBounds"|"Page.bringToFront"|"Page.enable"=>json!({}),
                        "Page.getFrameTree"=>json!({"frameTree":{"frame":{"id":"main","url":state.url.lock().unwrap().clone(),"loaderId":format!("loader-{}",state.loader.load(Ordering::SeqCst))}}}),
                        "Page.navigate"=>{
                            let url=request["params"]["url"].as_str().unwrap().to_owned();
                            let url=if url.contains("/web/geek/jobs") && state.profile.join("security-on-search").exists(){"https://www.zhipin.com/web/passport/zp/security.html".to_owned()}else{url};
                            *state.url.lock().unwrap()=url.clone();
                            let n=state.loader.fetch_add(1,Ordering::SeqCst)+1;
                            state.events.lock().unwrap().retain(|tx|tx.send(json!({"method":"Page.frameNavigated","params":{"frame":{"id":"main","url":url}}})).is_ok());
                            json!({"frameId":"main","loaderId":format!("loader-{n}")})
                        },
                        "Runtime.evaluate"=>{
                            let script=request["params"]["expression"].as_str().unwrap_or("");
                            if let Ok(manual)=std::fs::read_to_string(state.profile.join("manual-url")){*state.url.lock().unwrap()=manual;let _=std::fs::remove_file(state.profile.join("manual-url"));}
                            let current=state.url.lock().unwrap().clone();
                            let value=if script.contains("return document.readyState"){json!("complete")}
                            else if script.contains("login_state"){json!({"url":current,"ready_state":"complete","login_state":if current=="about:blank"{"login_required"}else if current.contains("security.html"){"verification"}else{"logged_in"}})}
                            else if script.contains("return location.href"){json!(current)}
                            else if script.contains("page_salary_list"){json!({"source":"page_salary_list","options":[{"code":"0","name":"不限"},{"code":"91","name":"20K以下"},{"code":"92","name":"20-50K"},{"code":"93","name":"50K以上"}]})}
                            else if script.contains("const cards="){json!((0..30).map(|index|json!({"url":format!("https://www.zhipin.com/job_detail/{}.html",if index==0{"native-test-job".to_string()}else{format!("unused-job-{index}")}),"index":index})).collect::<Vec<_>>())}
                            else if script.contains("const body="){json!({"status":"active","page_url":current,"job_url":"https://www.zhipin.com/job_detail/native-test-job.html","title":"Rust后端工程师","company":"CDP模拟公司","recruiter":"模拟招聘者","recruiter_id":"","salary":"35-55K","location":"上海","description":"负责Rust后端服务开发、数据库建模、接口设计与自动化测试，协作完成业务系统维护和性能优化。仅用于本机模拟测试，无真实招聘数据。"})}
                            else {json!(true)};
                            json!({"result":{"value":value}})
                        },
                        "Browser.close"=>json!({}),
                        "Test.fail"=>{
                            let response=json!({"id":request["id"],"error":{"message":"private-response-token-do-not-log"}});
                            let _=socket.send(Message::Text(response.to_string().into())).await; continue;
                        },
                        unexpected=>panic!("unexpected CDP method: {unexpected}"),
                    };
                    if socket.send(Message::Text(json!({"id":request["id"],"result":result}).to_string().into())).await.is_err(){break;}
                    if method=="Browser.close" {state.shutdown.cancel();break;}
                }
            }
        }
    })
}

#[test]
pub fn child() {
    let args: Vec<String> = std::env::args().collect();
    let Some(profile) = args.iter().find_map(|a| a.strip_prefix("--user-data-dir=")) else {
        return;
    };
    let profile = PathBuf::from(profile);
    let port: u16 = args
        .iter()
        .find_map(|a| a.strip_prefix("--remote-debugging-port="))
        .unwrap()
        .parse()
        .unwrap();
    assert!(port > 0);
    assert!(!args.iter().any(|a| a == "--enable-automation"
        || a.starts_with("--headless")
        || a.contains("AutomationControlled")));
    std::fs::create_dir_all(&profile).unwrap();
    use std::io::Write;
    writeln!(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(profile.join("launches.log"))
            .unwrap(),
        "launched"
    )
    .unwrap();
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(
        format!("testhost-{}", std::process::id()),
        profile.join("SingletonLock"),
    );
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let state=Arc::new(Fake {port,profile:profile.clone(),url:Mutex::new("about:blank".into()),loader:AtomicUsize::new(0),shutdown:CancellationToken::new(),events:Mutex::new(Vec::new())});
        let shutdown=state.shutdown.clone();
        let app=Router::new()
            .route("/json/version",get(|State(s):State<Arc<Fake>>|async move{Json(json!({"Browser":"Chrome/158.0.0.0","webSocketDebuggerUrl":format!("ws://127.0.0.1:{}/devtools/browser/account-browser",s.port)}))}))
            .route("/json/list",get(|State(s):State<Arc<Fake>>|async move{Json(json!([{"id":"account-page","type":"page","url":s.url.lock().unwrap().clone(),"webSocketDebuggerUrl":format!("ws://127.0.0.1:{}/devtools/page/account-page",s.port)}]))}))
            .route("/devtools/browser/account-browser",get(|State(s):State<Arc<Fake>>,ws:WebSocketUpgrade|async move{socket(s,ws,false).await}))
            .route("/devtools/page/account-page",get(|State(s):State<Arc<Fake>>,ws:WebSocketUpgrade|async move{socket(s,ws,true).await}))
            .with_state(state);
        let listener=tokio::net::TcpListener::bind(("127.0.0.1",port)).await.unwrap();
        axum::serve(listener,app).with_graceful_shutdown(shutdown.cancelled_owned()).await.unwrap();
    });
    let _ = std::fs::remove_file(profile.join("SingletonLock"));
}
