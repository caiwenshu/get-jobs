//! A stale review must not recreate records removed by account collection cleanup.
#[path = "support/database.rs"]
mod test_database;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use get_jobs::{
    AppState,
    ai::types::PromptSnapshot,
    db::{AccountRepository, CollectionDataRepository},
    model::*,
    router,
    service::persistence,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use tower::ServiceExt;

async fn api(
    app: &Router,
    token: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("host", "localhost")
                .header("x-app-token", token)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn clearing_records_wins_over_an_already_loaded_review() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    let app = router(AppState::new(pool.clone()).unwrap());
    let (_, boot) = api(&app, "", "GET", "/api/bootstrap", Value::Null).await;
    let token = boot["token"].as_str().unwrap().to_string();
    let (status, account) = api(
        &app,
        &token,
        "POST",
        "/api/accounts",
        json!({"name":"并发审计测试","config":BossConfig::default()}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let aid = account["id"].as_str().unwrap().to_string();
    let (status,resume)=api(&app,&token,"POST","/api/resumes",json!({"account_id":aid,"title":"模拟简历","content":"负责Rust服务、接口开发与数据库测试，此为虚构测试资料。".repeat(4)})).await;
    assert_eq!(status, StatusCode::OK);
    let task = Task {
        id: id(),
        account_id: aid.clone(),
        kind: "score".into(),
        state: "completed".into(),
        details: Json(json!({})),
        created_at: now(),
        updated_at: now(),
    };
    sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,'score','completed',NULL,'{}',?,?)").bind(&task.id).bind(&aid).bind(task.created_at).bind(task.updated_at).execute(&pool).await.unwrap();
    let job = JobInput {
        platform_job_id: "audit-race-job".into(),
        title: "并发核对职位".into(),
        company: "模拟公司".into(),
        url: "https://www.zhipin.com/job_detail/audit-race-job.html".into(),
        description:
            "负责Rust服务开发、接口维护、数据库访问和自动化测试，要求具备真实的后端项目经历。"
                .into(),
        ..Default::default()
    };
    let (job_id, _) = persistence::save_job(&pool, &task, &job).await.unwrap();
    let record = MatchRecord {
        id: id(),
        account_id: aid.clone(),
        job_id,
        resume_id: resume["id"].as_str().unwrap().into(),
        resume_hash: resume["content_hash"].as_str().unwrap().into(),
        job_hash: job.content_hash(),
        rules_hash: Rules::default().cache_hash(),
        ai_hash: PromptSnapshot::builtin().cache_hash(&AiConfig::default()),
        score: 88.0,
        recommendation: "eligible_preview".into(),
        result: Json(json!({"score":88})),
        evaluated_at: now(),
        expires_at: now().checked_add_months(chrono::Months::new(12)).unwrap(),
    };
    persistence::save_match(&pool, &task, &record)
        .await
        .unwrap();
    let path = format!("/api/score-audits/match:{}/review", record.id);
    // First materialize a normal legacy review; the original match is still present.
    let body = json!({"account_id":aid,"reviewed":true});
    let (status, _) = api(&app, &token, "PUT", &path, body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let mut clear_tx = get_jobs::db::begin(&pool).await.unwrap();
    AccountRepository::lock(&mut clear_tx, &aid)
        .await
        .unwrap()
        .unwrap();
    let pending_app = app.clone();
    let pending_token = token.clone();
    let pending =
        tokio::spawn(async move { api(&pending_app, &pending_token, "PUT", &path, body).await });
    // BEGIN IMMEDIATE holds the SQLite writer lock until cleanup commits.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(
        !pending.is_finished(),
        "review must wait for the cleanup writer"
    );
    CollectionDataRepository::clear(&mut clear_tx, &aid)
        .await
        .unwrap();
    clear_tx.commit().await.unwrap();
    let (status, body) = tokio::time::timeout(std::time::Duration::from_secs(5), pending)
        .await
        .unwrap()
        .unwrap();
    assert!(!status.is_success());
    assert!(body["error"].as_str().unwrap().contains("清空"));
    let audits: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM score_audits WHERE account_id=?")
        .bind(&aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audits, 0);
    let matches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM matches WHERE account_id=?")
        .bind(aid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(matches, 0);
}
