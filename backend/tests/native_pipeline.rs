#![cfg(unix)]
#[path = "support/database.rs"]
mod test_database;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use get_jobs::{
    AppState,
    config::{BrowserEngine, Settings},
    model::{BossConfig, Task, id},
    router,
};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tower::ServiceExt;
#[path = "support/native_chrome.rs"]
mod fake_chrome;

async fn call(app: &Router, token: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("host", "127.0.0.1:8080")
                .header("x-app-token", token)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    (status, value)
}
async fn ok(app: &Router, token: &str, method: &str, path: &str, body: Value) -> Value {
    let (status, value) = call(app, token, method, path, body).await;
    assert!((200..300).contains(&status), "{path}: {status}: {value}");
    value
}
async fn wait(pool: &sqlx::SqlitePool, id: &str, target: &str) -> Task {
    tokio::time::timeout(Duration::from_secs(30),async {loop{
        let task:Task=sqlx::query_as("SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE id=?").bind(id).fetch_one(pool).await.unwrap();
        if task.state==target{return task;}
        assert!(["running","waiting_verification"].contains(&task.state.as_str()),"unexpected task result: {task:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }}).await.unwrap()
}
fn navigations(profile: &Path) -> usize {
    std::fs::read_to_string(profile.join("commands.log"))
        .unwrap()
        .lines()
        .filter(|line| *line == "Page.navigate")
        .count()
}

#[tokio::test]
async fn native_collection_login_recovery_and_verification() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    let directory = std::env::temp_dir().join(format!("get-jobs-native-pipeline-{}", id()));
    std::fs::create_dir_all(&directory).unwrap();
    let script = fake_chrome::script(&directory, "fake_chrome::child");
    let settings = Settings {
        database_url: format!(
            "sqlite://{}",
            pool.connect_options().get_filename().display()
        ),
        database_max_connections: 8,
        database_acquire_timeout: Duration::from_secs(5),
        http_bind: "127.0.0.1:8080".parse().unwrap(),
        data_dir: directory.join("data"),
        webdriver_url: "http://127.0.0.1:1".into(),
        webdriver_binary: None,
        browser_engine: BrowserEngine::Cdp,
        chrome_binary: Some(script),
    };
    let state = AppState::from_settings(pool.clone(), &settings).unwrap();
    let app = router(state.clone());
    let bootstrap = ok(&app, "", "GET", "/api/bootstrap", Value::Null).await;
    let token = bootstrap["token"].as_str().unwrap();
    assert_eq!(bootstrap["browser_engine"], "cdp");
    let config = BossConfig {
        keywords: vec!["Rust后端".into(), "第二个关键词不应访问".into()],
        max_jobs: 1,
        max_scrolls: 1,
        delay_min_seconds: 5,
        delay_max_seconds: 5,
        salary_min_yuan: Some(35000),
        salary_max_yuan: Some(55000),
        ..Default::default()
    };
    let account = ok(
        &app,
        token,
        "POST",
        "/api/accounts",
        json!({"name":"CDP本机模拟账户","config":config}),
    )
    .await;
    let aid = account["id"].as_str().unwrap();
    let profile = settings.data_dir.join("browsers").join(aid);
    assert!(
        !profile.exists(),
        "bootstrap and account creation must not launch a browser"
    );
    let opened = ok(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/login"),
        Value::Null,
    )
    .await;
    assert_eq!(opened["browser_engine"], "cdp");
    assert_eq!(opened["login_status"], "logged_in");
    let before = navigations(&profile);
    ok(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/login"),
        Value::Null,
    )
    .await;
    assert_eq!(
        navigations(&profile),
        before,
        "reopening an existing account does not navigate"
    );
    std::fs::write(profile.join("test-login-marker"), "preserved").unwrap();
    let task = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let completed = wait(&pool, task["id"].as_str().unwrap(), "completed").await;
    assert_eq!(completed.details["progress"]["saved"], 1);
    assert_eq!(completed.details["progress"]["total"], 1);
    assert_eq!(completed.details["snapshot"]["boss_config"]["max_jobs"], 1);
    assert_eq!(
        navigations(&profile),
        before + 3,
        "薪资选项初始化一次；30张卡片、多关键词、限额1时，仅执行一个薪资搜索并读取一个详情"
    );
    let jobs = ok(
        &app,
        token,
        "GET",
        &format!("/api/jobs?account_id={aid}"),
        Value::Null,
    )
    .await;
    assert_eq!(jobs["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        jobs["items"][0]["job"]["platform_job_id"],
        "native-test-job"
    );
    assert_eq!(jobs["items"][0]["job"]["salary"], "35-55K");
    assert_eq!(
        jobs["items"][0]["salary_filter"]["monthly"]["min_yuan"],
        35000
    );
    assert_eq!(
        jobs["items"][0]["salary_filter"]["monthly"]["max_yuan"],
        55000
    );
    assert_eq!(jobs["items"][0]["salary_filter"]["status"], "matched");
    std::fs::write(profile.join("security-on-search"), "").unwrap();
    let task = ok(
        &app,
        token,
        "POST",
        "/api/tasks",
        json!({"account_id":aid,"kind":"collect"}),
    )
    .await;
    let task_id = task["id"].as_str().unwrap();
    wait(&pool, task_id, "waiting_verification").await;
    let clear_path = format!("/api/accounts/{aid}/collection-data");
    let preview = ok(&app, token, "GET", &clear_path, Value::Null).await;
    assert_eq!(preview["can_clear"], false);
    assert_eq!(
        call(
            &app,
            token,
            "DELETE",
            &clear_path,
            json!({"confirmation":"清空"})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        preview["counts"]["jobs"], 1,
        "等待人工处理时不能清空已保存职位"
    );
    let paused = navigations(&profile);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(navigations(&profile), paused);
    let (rejected, _) = call(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{task_id}/continue"),
        Value::Null,
    )
    .await;
    assert_eq!(rejected, 400);
    std::fs::remove_file(profile.join("security-on-search")).unwrap();
    let mut search = reqwest::Url::parse("https://www.zhipin.com/web/geek/jobs").unwrap();
    search
        .query_pairs_mut()
        .append_pair("query", &config.keywords[0])
        .append_pair("city", &config.city_code);
    std::fs::write(profile.join("manual-url"), search.as_str()).unwrap();
    ok(
        &app,
        token,
        "POST",
        &format!("/api/tasks/{task_id}/continue"),
        Value::Null,
    )
    .await;
    assert_eq!(
        wait(&pool, task_id, "completed").await.details["progress"]["saved"],
        1
    );
    assert_eq!(
        navigations(&profile),
        paused + 2,
        "manual recovery applies the salary filter before opening the pending detail"
    );
    assert_eq!(
        std::fs::read_to_string(profile.join("launches.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let commands = std::fs::read_to_string(profile.join("commands.log")).unwrap();
    assert!(
        !commands.contains("Runtime.enable")
            && !commands.contains("Console.enable")
            && !commands.contains("Browser.getBrowserCommandLine")
    );
    ok(
        &app,
        token,
        "POST",
        &format!("/api/accounts/{aid}/browser/close"),
        Value::Null,
    )
    .await;
    assert_eq!(
        std::fs::read_to_string(profile.join("test-login-marker")).unwrap(),
        "preserved"
    );
    // 为两个账户构造关联记录，验证清理范围、确认及账户锁；不访问平台或AI。
    let other = ok(
        &app,
        token,
        "POST",
        "/api/accounts",
        json!({"name":"应保留的第二账户","config":config}),
    )
    .await;
    let bid = other["id"].as_str().unwrap();
    let ajob = jobs["items"][0]["job"]["id"].as_str().unwrap();
    let bjob = id();
    sqlx::query("INSERT INTO jobs(id,account_id,platform_job_id,recruiter_id,title,company,recruiter,salary,location,url,description,content_hash,status,first_seen_at,last_seen_at) SELECT ?,?,platform_job_id,recruiter_id,title,company,recruiter,salary,location,url,description,content_hash,status,first_seen_at,last_seen_at FROM jobs WHERE id=?")
        .bind(&bjob).bind(bid).bind(ajob).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO job_snapshots(id,job_id,content_hash,payload,created_at) SELECT ?,?,content_hash,payload,created_at FROM job_snapshots WHERE job_id=? LIMIT 1")
        .bind(id()).bind(&bjob).bind(ajob).execute(&pool).await.unwrap();
    let btask = id();
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,'collect','completed',NULL,'{}',STRFTIME('%Y-%m-%d %H:%M:%f','now'),STRFTIME('%Y-%m-%d %H:%M:%f','now'))")
        .bind(&btask).bind(bid).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO events(task_id,account_id,job_id,kind,detail,created_at) VALUES (?,?,?,'viewed','{}',STRFTIME('%Y-%m-%d %H:%M:%f','now'))")
        .bind(&btask).bind(bid).bind(&bjob).execute(&pool).await.unwrap();
    for (account, job) in [(aid, ajob), (bid, bjob.as_str())] {
        let resume = ok(&app, token, "POST", "/api/resumes", json!({"account_id":account,"title":"保留简历","content":"Rust后端开发经验，负责业务系统开发、MySQL数据库设计和自动化测试。此简历仅用于本机测试，清理职位记录后仍应保留，避免反复上传和提取。"})).await;
        let rid = resume["id"].as_str().unwrap();
        sqlx::query("INSERT INTO resume_profiles(id,account_id,resume_id,resume_hash,extractor_hash,data,source_chars,profile_chars,created_at) VALUES (?,?,?,?,?,'{}',100,50,STRFTIME('%Y-%m-%d %H:%M:%f','now'))")
            .bind(id()).bind(account).bind(rid).bind(resume["content_hash"].as_str().unwrap()).bind("0".repeat(64)).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO matches(id,account_id,job_id,resume_id,resume_hash,job_hash,rules_hash,ai_hash,score,recommendation,result,evaluated_at,expires_at) VALUES (?,?,?,?,?,?,?,?,90,'eligible_preview','{}',STRFTIME('%Y-%m-%d %H:%M:%f','now'),STRFTIME('%Y-%m-%d %H:%M:%f','now','+1 year'))")
            .bind(id()).bind(account).bind(job).bind(rid).bind("0".repeat(64)).bind("0".repeat(64)).bind("0".repeat(64)).bind("0".repeat(64)).execute(&pool).await.unwrap();
        ok(
            &app,
            token,
            "POST",
            "/api/blacklists",
            json!({"account_id":account,"kind":"company","value":"保留黑名单","reason":"测试"}),
        )
        .await;
    }
    assert_eq!(
        call(
            &app,
            token,
            "DELETE",
            &clear_path,
            json!({"confirmation":""})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(
            &app,
            "wrong-token",
            "DELETE",
            &clear_path,
            json!({"confirmation":"清空"})
        )
        .await
        .0,
        403
    );
    assert_eq!(
        call(
            &app,
            token,
            "GET",
            &format!("/api/accounts/{}/collection-data", id()),
            Value::Null
        )
        .await
        .0,
        400
    );

    // 模拟正在提交的新任务：清理必须等待账户锁，并在提交后发现活动任务而拒绝。
    let mut tx = get_jobs::db::begin(&pool).await.unwrap();
    get_jobs::service::relations::account(&mut tx, aid)
        .await
        .unwrap();
    let mut racing_task = completed.clone();
    racing_task.id = id();
    racing_task.state = "running".into();
    get_jobs::db::TaskRepository::insert(&mut tx, &racing_task)
        .await
        .unwrap();
    let racing_clear = {
        let (app, token, path) = (app.clone(), token.to_owned(), clear_path.clone());
        tokio::spawn(async move {
            call(
                &app,
                &token,
                "DELETE",
                &path,
                json!({"confirmation":"清空"}),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!racing_clear.is_finished(), "清理必须与创建任务共享账户锁");
    tx.commit().await.unwrap();
    assert_eq!(racing_clear.await.unwrap().0, 400);
    state
        .tasks
        .finish(&racing_task.id, "cancelled")
        .await
        .unwrap();
    let before_clear = ok(&app, token, "GET", &clear_path, Value::Null).await;
    assert_eq!(before_clear["can_clear"], true);
    assert_eq!(before_clear["counts"]["jobs"], 1);
    assert_eq!(before_clear["counts"]["snapshots"], 1);
    assert_eq!(before_clear["counts"]["matches"], 1);
    // 让第三步失败，验证此前删除的评分和快照也全部回滚。
    sqlx::raw_sql("CREATE TRIGGER test_clear_rollback BEFORE DELETE ON events BEGIN SELECT RAISE(ABORT,'test-only rollback'); END")
        .execute(&pool).await.unwrap();
    let (status, _) = call(
        &app,
        token,
        "DELETE",
        &clear_path,
        json!({"confirmation":"清空"}),
    )
    .await;
    assert!(status >= 500);
    let rolled_back = ok(&app, token, "GET", &clear_path, Value::Null).await;
    assert_eq!(rolled_back["counts"], before_clear["counts"]);
    sqlx::raw_sql("DROP TRIGGER test_clear_rollback")
        .execute(&pool)
        .await
        .unwrap();
    let cleared = ok(
        &app,
        token,
        "DELETE",
        &clear_path,
        json!({"confirmation":"清空"}),
    )
    .await;
    assert_eq!(cleared["deleted"], before_clear["counts"]);
    let after = ok(&app, token, "GET", &clear_path, Value::Null).await;
    for table in ["jobs", "snapshots", "matches", "tasks", "events"] {
        assert_eq!(after["counts"][table], 0);
    }
    let preserved = ok(
        &app,
        token,
        "GET",
        &format!("/api/accounts/{bid}/collection-data"),
        Value::Null,
    )
    .await;
    for table in ["jobs", "snapshots", "matches", "tasks", "events"] {
        assert_eq!(preserved["counts"][table], 1, "其他账户的{table}必须保留");
    }
    for account in [aid, bid] {
        for table in ["boss_configs", "resumes", "resume_profiles", "blacklists"] {
            let count: i64 =
                sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE account_id=?"))
                    .bind(account)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(count, 1, "必须保留{table}");
        }
    }
    assert_eq!(
        std::fs::read_to_string(profile.join("test-login-marker")).unwrap(),
        "preserved"
    );
    state.close_browsers().await;
    std::fs::remove_dir_all(directory).unwrap();
}
