//! Empty per-test local files only. No platform or real AI requests.
use get_jobs::{
    AppState,
    ai::{
        prompts,
        types::{Call, PromptSnapshot, ScoreAudit},
    },
    config::{BrowserEngine, Settings},
    db::{
        self, AccountRepository, AiAuditRepository, DeliveryRepository, MatchCache, TaskRepository,
    },
    delivery_types::Candidate,
    model::*,
    service::{collection_data, configuration, delivery, management, persistence},
};
use serde_json::{Value, json};
use sqlx::types::Json;

async fn setup() -> (AppState, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("get-jobs-sqlite-test-{}", id()));
    let config = Settings {
        database_url: format!("sqlite://{}", dir.join("jobs.sqlite3").display()),
        database_max_connections: 4,
        database_acquire_timeout: std::time::Duration::from_secs(5),
        http_bind: "127.0.0.1:0".parse().unwrap(),
        data_dir: dir.join("data"),
        webdriver_url: "http://127.0.0.1:9515".into(),
        webdriver_binary: None,
        browser_engine: BrowserEngine::Cdp,
        chrome_binary: None,
    };
    let pool = db::connect(&config).await.unwrap();
    (AppState::from_settings(pool, &config).unwrap(), dir)
}
fn task(account: &str, kind: &str) -> Task {
    Task {
        id: id(),
        account_id: account.into(),
        kind: kind.into(),
        state: "running".into(),
        details: Json(json!({})),
        created_at: now(),
        updated_at: now(),
    }
}
async fn account(s: &AppState) -> Account {
    let a = Account {
        id: id(),
        name: "SQLite测试账户".into(),
        config: BossConfig {
            daily_delivery_limit: 1,
            ..Default::default()
        },
        created_at: now(),
    };
    configuration::save_account(&s.pool, &a, true)
        .await
        .unwrap();
    a
}
async fn stats(s: &AppState, a: &str) -> Value {
    management::stats(s, serde_json::from_value(json!({"account_id":a})).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn missing_relative_database_creates_directories_and_preserves_records_on_restart() {
    let relative_dir =
        std::path::PathBuf::from("target").join(format!("sqlite-init-test-{}", id()));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&relative_dir);
    let relative_file = relative_dir.join("nested/jobs.sqlite3");
    let file = root.join("nested/jobs.sqlite3");
    assert!(!root.exists());
    let config = Settings {
        database_url: format!("sqlite://./{}", relative_file.display()),
        database_max_connections: 2,
        database_acquire_timeout: std::time::Duration::from_secs(5),
        http_bind: "127.0.0.1:0".parse().unwrap(),
        data_dir: root.join("other-data"),
        webdriver_url: "http://127.0.0.1:1".into(),
        webdriver_binary: None,
        browser_engine: BrowserEngine::Cdp,
        chrome_binary: None,
    };
    let pool = db::connect(&config).await.unwrap();
    assert!(file.is_file());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        17
    );
    for table in ["accounts", "matches", "delivery_attempts"] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}"))
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
    sqlx::query("INSERT INTO accounts VALUES ('synthetic-account','仅供初始化测试','2026-12-15')")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let reopened = db::connect(&config).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM accounts WHERE id='synthetic-account'")
            .fetch_one(&reopened)
            .await
            .unwrap(),
        1
    );
    reopened.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn complete_schema_can_be_imported_into_an_empty_database_then_opened_by_the_app() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../sql/get_jobs_sqlite.sql"))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(&pool)
            .await
            .unwrap(),
        3
    );
    db::sqlite::initialize(&pool).await.unwrap();
    db::sqlite::initialize(&pool).await.unwrap();
    pool.close().await;
}

#[tokio::test]
async fn sqlite_business_state_cache_audit_and_delivery_guards_survive_reopening() {
    let (s, dir) = setup().await;
    db::sqlite::initialize(&s.pool).await.unwrap();
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(tables, 17);
    let a = account(&s).await;
    let b = account(&s).await;
    let mut updated = a.clone();
    updated.config.keywords = vec!["Rust".into(), "全栈".into()];
    configuration::save_account(&s.pool, &updated, false)
        .await
        .unwrap();
    assert_eq!(
        configuration::account(&s.pool, &a.id)
            .await
            .unwrap()
            .config
            .keywords,
        updated.config.keywords
    );
    let ai = AiConfig {
        model: "sqlite-offline".into(),
        ..Default::default()
    };
    configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &ai)
        .await
        .unwrap();
    configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &ai)
        .await
        .unwrap();
    configuration::save_rules(
        &mut s.pool.acquire().await.unwrap(),
        None,
        &Rules::default(),
    )
    .await
    .unwrap();
    let r = Resume {
        id: id(),
        account_id: a.id.clone(),
        title: "测试简历".into(),
        content: "熟悉Rust后端、SQL数据库和接口开发。".repeat(5),
        technical_skills: "Rust".into(),
        skill_practices: "接口交付".into(),
        content_hash: hash("sqlite-resume"),
        created_at: now(),
    };
    persistence::save_resume(&s.pool, &r).await.unwrap();
    assert_eq!(
        s.resumes
            .latest(&a.id)
            .await
            .unwrap()
            .unwrap()
            .technical_skills,
        "Rust"
    );
    assert!(s.resumes.latest(&b.id).await.unwrap().is_none());
    let profile = ResumeProfileRecord {
        id: id(),
        account_id: a.id.clone(),
        resume_id: r.id.clone(),
        resume_hash: r.content_hash.clone(),
        extractor_hash: "extractor".into(),
        data: Json(json!({"facts":[]})),
        source_chars: 120,
        profile_chars: 20,
        input_tokens: Some(12),
        output_tokens: Some(4),
        created_at: now(),
    };
    persistence::save_profile(&s.pool, &profile).await.unwrap();
    assert!(
        s.resume_profiles
            .same_body(&a.id, &r.content, "extractor")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        s.resume_profiles
            .same_body(&b.id, &r.content, "extractor")
            .await
            .unwrap()
            .is_none()
    );
    let t = task(&a.id, "deliver");
    TaskRepository::insert(&mut s.pool.acquire().await.unwrap(), &t)
        .await
        .unwrap();
    s.tasks.progress(&t.id, json!({"scored":2})).await.unwrap();
    s.tasks
        .verification(&t.id, true, json!({"state":"waiting"}))
        .await
        .unwrap();
    let saved = s.tasks.find(&t.id).await.unwrap().unwrap();
    assert_eq!(saved.details["progress"]["scored"], 2);
    assert_eq!(saved.details["verification"]["state"], "waiting");
    s.tasks.verification(&t.id, false, json!({})).await.unwrap();
    let input=JobInput{platform_job_id:"same-job".into(),title:"Rust工程师".into(),company:"测试公司".into(),recruiter:"测试招聘者".into(),salary:"25-35K".into(),location:"成都".into(),url:"https://www.zhipin.com/job_detail/same-job.html".into(),description:"负责Rust后端服务的开发和接口设计；熟悉SQL数据库维护与自动化测试，具备完整项目交付经验。".into(),..Default::default()};
    let (jid, _) = persistence::save_job(&s.pool, &t, &input).await.unwrap();
    assert_eq!(
        persistence::save_job(&s.pool, &t, &input).await.unwrap().0,
        jid
    );
    assert_eq!(stats(&s, &a.id).await["totals"]["jobs"], 1);
    assert_eq!(stats(&s, &b.id).await["totals"]["jobs"], 0);
    let ctx = delivery::context(&s, &a.id).await.unwrap();
    let m = MatchRecord {
        id: id(),
        account_id: a.id.clone(),
        job_id: jid.clone(),
        resume_id: r.id.clone(),
        resume_hash: r.content_hash.clone(),
        job_hash: input.content_hash(),
        rules_hash: ctx.rules.cache_hash(),
        ai_hash: ctx.ai_hash.clone(),
        score: 90.,
        recommendation: "eligible_preview".into(),
        result: Json(
            json!({"assessment":{"core_skill_coverage":90,"hard_constraints":[],"education_checks":[{"name":"degree","requirement":"none","status":"not_applicable"},{"name":"major","requirement":"none","status":"not_applicable"}],"greeting":"您好，我有Rust后端开发经验，希望交流。"}}),
        ),
        evaluated_at: now(),
        expires_at: now() + chrono::Duration::days(365),
    };
    persistence::save_match(&s.pool, &t, &m).await.unwrap();
    assert!(
        s.matches
            .cached(MatchCache {
                job_id: &jid,
                account_id: &a.id,
                resume_id: &r.id,
                resume_hash: &r.content_hash,
                job_hash: &m.job_hash,
                rules_hash: &m.rules_hash,
                ai_hash: &m.ai_hash,
                now: now(),
                cutoff: now() - chrono::Duration::days(365)
            })
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        s.matches
            .delivery_records(&a.id, &r.id, &m.rules_hash, &m.ai_hash)
            .await
            .unwrap()
            .len(),
        1
    );
    let item = Candidate {
        job: s.jobs.find(&a.id, &jid).await.unwrap().unwrap(),
        matching: m.clone(),
    };
    let (one, two) = tokio::join!(
        delivery::reserve(&s, &t, &ctx, &item),
        delivery::reserve(&s, &t, &ctx, &item)
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let first = one.or(two).unwrap();
    DeliveryRepository::finish(&s.pool, &first.id, "failed", "no action", json!({}))
        .await
        .unwrap();
    let second = delivery::reserve(&s, &t, &ctx, &item).await.unwrap();
    assert_eq!(
        DeliveryRepository::error(&s.pool, &second.id, "preflight")
            .await
            .unwrap(),
        "failed"
    );
    let released = DeliveryRepository::history(&s.pool, &a.id).await.unwrap();
    assert!(
        released
            .iter()
            .all(|d| d.job_guard.is_none() && !d.quota_consumed)
    );
    let third = delivery::reserve(&s, &t, &ctx, &item).await.unwrap();
    delivery::begin(&s, &third, &ctx).await.unwrap();
    DeliveryRepository::finish_task(&s.pool, &t.id)
        .await
        .unwrap();
    let unknown = DeliveryRepository::history(&s.pool, &a.id)
        .await
        .unwrap()
        .into_iter()
        .find(|d| d.id == third.id)
        .unwrap();
    assert_eq!(unknown.state, "unknown");
    assert!(unknown.job_guard.is_some() && unknown.quota_consumed);
    assert!(delivery::reserve(&s, &t, &ctx, &item).await.is_err());
    s.tasks.finish(&t.id, "completed").await.unwrap();
    let mut tx = db::begin(&s.pool).await.unwrap();
    AccountRepository::lock(&mut tx, &a.id).await.unwrap();
    DeliveryRepository::resolve(&mut tx, &a.id, &third.id, true)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(stats(&s, &a.id).await["totals"]["delivery_sent"], 1);
    let black = Blacklist {
        id: id(),
        account_id: a.id.clone(),
        kind: "company".into(),
        value: "测试公司".into(),
        reason: "测试".into(),
    };
    persistence::save_blacklist(&s.pool, &black).await.unwrap();
    persistence::save_blacklist(&s.pool, &black).await.unwrap();
    assert_eq!(s.blacklists.list(&a.id).await.unwrap().len(), 1);
    let prompt=prompts::save(&s.pool,serde_json::from_value(json!({"account_id":a.id,"title":"本地规则","content":"按真实简历与JD证据评估岗位，不推测缺失技能，输出明确的分项理由并遵循固定字段和证据契约。对每条核心技能列出对应原文，并说明满足程度。"})).unwrap()).await.unwrap();
    assert_eq!(
        prompts::active(&s.pool, &a.id).await.unwrap().id,
        Some(prompt.id)
    );
    let call = Call {
        id: id(),
        account_id: a.id.clone(),
        task_id: t.id.clone(),
        batch_no: 1,
        resume_id: r.id.clone(),
        profile_id: profile.id.clone(),
        prompt_id: None,
        prompt_hash: "hash".into(),
        prompt_name: "fixture".into(),
        prompt_content: "fixture".into(),
        model: "mock".into(),
        endpoint: "http://127.0.0.1/mock".into(),
        timeout_seconds: 30,
        state: "succeeded".into(),
        request_json: Json(json!({"test":true})),
        response_json: Some(Json(json!({"results":[]}))),
        rules_json: Json(json!({})),
        error_code: None,
        error_message: None,
        input_tokens: Some(12),
        output_tokens: Some(4),
        cached_input_tokens: Some(3),
        elapsed_ms: Some(7),
        created_at: now(),
        updated_at: now(),
    };
    let audit = ScoreAudit {
        id: id(),
        account_id: a.id.clone(),
        source_key: format!("call:{}:{}", call.id, jid),
        call_id: Some(call.id.clone()),
        task_id: Some(t.id.clone()),
        job_id: jid.clone(),
        resume_id: Some(r.id.clone()),
        match_id: Some(m.id.clone()),
        legacy_event_id: None,
        outcome: "success".into(),
        score: Some(90.),
        error_code: None,
        error_message: None,
        job_snapshot: Json(serde_json::to_value(&item.job).unwrap()),
        result_json: Some(m.result.clone()),
        review_state: "pending".into(),
        reviewed_at: None,
        created_at: now(),
        updated_at: now(),
    };
    let mut tx = db::begin(&s.pool).await.unwrap();
    AiAuditRepository::insert_call(&mut tx, &call)
        .await
        .unwrap();
    AiAuditRepository::insert_audit(&mut tx, &audit)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    AiAuditRepository::finish_call(&s.pool, &call)
        .await
        .unwrap();
    assert_eq!(
        AiAuditRepository::call(&s.pool, &a.id, &call.id)
            .await
            .unwrap()
            .unwrap()
            .cached_input_tokens,
        Some(3)
    );
    // Reproduce the installed schema-1 state after real fixture work, then upgrade.
    sqlx::query("ALTER TABLE ai_configs DROP COLUMN api_key")
        .execute(&s.pool)
        .await
        .unwrap();
    sqlx::query("PRAGMA user_version=1")
        .execute(&s.pool)
        .await
        .unwrap();
    db::sqlite::initialize(&s.pool).await.unwrap();
    let (rows, total) = AiAuditRepository::list(&s.pool, &a.id, "Rust", "success", "", 1)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        s.events.list(&t.id).await.unwrap()[0].job_title.as_deref(),
        Some("Rust工程师")
    );
    let cleared = collection_data::clear(
        &s,
        &a.id,
        serde_json::from_value(json!({"confirmation":"清空"})).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(cleared["deleted"]["jobs"], 1);
    assert_eq!(
        stats(&s, &a.id).await["totals"],
        json!({"jobs":0,"delivery_sent":1})
    );
    assert!(s.resumes.latest(&a.id).await.unwrap().is_some());
    assert!(
        s.resume_profiles
            .latest_for_resume(&a.id, &r.id, &r.content_hash)
            .await
            .unwrap()
            .is_some()
    );
    s.pool.close().await;
    let reopened = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&format!("sqlite://{}", dir.join("jobs.sqlite3").display()))
        .await
        .unwrap();
    db::sqlite::initialize(&reopened).await.unwrap();
    assert_eq!(
        DeliveryRepository::total_sent(&reopened, &a.id)
            .await
            .unwrap(),
        1
    );
    reopened.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn unknown_or_newer_local_schema_is_not_overwritten() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::query("CREATE TABLE keep_me(value TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(db::sqlite::initialize(&pool).await.is_err());
    sqlx::query("PRAGMA user_version=99")
        .execute(&pool)
        .await
        .unwrap();
    assert!(db::sqlite::initialize(&pool).await.is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sqlite_master WHERE name='keep_me'")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    pool.close().await;
}

#[cfg(all(feature = "desktop", target_os = "macos"))]
#[tokio::test]
async fn desktop_backup_is_consistent_and_secret_endpoint_requires_page_token() {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    let (s, dir) = setup().await;
    let a = account(&s).await;
    let config = AiConfig {
        model: "backup-model".into(),
        api_key: Some(get_jobs::ai_keys::SecretInput(
            "synthetic-backup-key".into(),
        )),
        ..Default::default()
    };
    configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &config)
        .await
        .unwrap();
    let app = get_jobs::router(s.clone());
    let make = |path: &str| Request::builder().uri(path).header("host", "127.0.0.1");
    let response = app
        .clone()
        .oneshot(make("/api/bootstrap").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let boot: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(boot["desktop"], true);
    let denied = app
        .clone()
        .oneshot(
            make("/api/settings/ai")
                .method("PUT")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"model":"x","api_key":"fake"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let invalid = app
        .clone()
        .oneshot(
            make("/api/settings/ai")
                .method("PUT")
                .header("content-type", "application/json")
                .header("x-app-token", boot["token"].as_str().unwrap())
                .body(Body::from(r#"{"model":"x","api_key":"invalid\nkey"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let response = app
        .oneshot(
            make("/api/desktop/backup")
                .method("POST")
                .header("x-app-token", boot["token"].as_str().unwrap())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let data: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    let backup = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&format!(
            "sqlite://{}?mode=ro",
            data["path"].as_str().unwrap()
        ))
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
            .fetch_one(&backup)
            .await
            .unwrap(),
        "ok"
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT id FROM accounts")
            .fetch_one(&backup)
            .await
            .unwrap(),
        a.id
    );
    assert_eq!(
        get_jobs::ai_keys::Store::new(backup.clone())
            .read(&configuration::global_ai(&backup).await.unwrap())
            .await
            .unwrap(),
        "synthetic-backup-key"
    );
    backup.close().await;
    s.pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(all(feature = "desktop", target_os = "macos"))]
#[tokio::test]
async fn desktop_diagnostic_export_requires_token_and_preserves_business_records() {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use get_jobs::diagnostics::{Recorder, RuntimeInfo, write_export};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tower::ServiceExt;
    let (mut s, dir) = setup().await;
    let a = account(&s).await;
    s.diagnostics = Some(Recorder::new(dir.join("diagnostics"), RuntimeInfo::current()).unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_exporter = calls.clone();
    let output = dir.join("shared.json");
    let saved_path = output.clone();
    s.diagnostic_exporter = Some(Arc::new(move |bundle| {
        let calls = calls_for_exporter.clone();
        let path = saved_path.clone();
        Box::pin(async move {
            if calls.fetch_add(1, Ordering::SeqCst) > 0 {
                return Ok(None);
            }
            write_export(&path, &bundle)?;
            Ok(Some(path))
        })
    }));
    let app = get_jobs::router(s.clone());
    let make = |token: Option<&str>| {
        let mut request = Request::builder()
            .uri("/api/desktop/diagnostics/export")
            .method("POST")
            .header("host", "127.0.0.1");
        if let Some(token) = token {
            request = request.header("x-app-token", token);
        }
        request.body(Body::empty()).unwrap()
    };
    let denied = app.clone().oneshot(make(None)).await.unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!output.exists());
    let boot = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/bootstrap")
                .header("host", "127.0.0.1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let boot: Value =
        serde_json::from_slice(&to_bytes(boot.into_body(), 10000).await.unwrap()).unwrap();
    let response = app
        .clone()
        .oneshot(make(boot["token"].as_str()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let result: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(result["saved"], true);
    assert_eq!(result["cancelled"], false);
    assert!(
        result.get("events").is_none(),
        "API returns a receipt, not the exported body"
    );
    let shared = std::fs::read_to_string(&output).unwrap();
    let bundle: Value = serde_json::from_str(&shared).unwrap();
    assert_eq!(bundle["schema_version"], 3);
    assert_eq!(bundle["database"], "sqlite");
    assert!(!shared.contains(&a.name));
    assert!(!shared.contains(dir.to_str().unwrap()));
    let cancelled = app.oneshot(make(boot["token"].as_str())).await.unwrap();
    let cancelled: Value =
        serde_json::from_slice(&to_bytes(cancelled.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(cancelled["saved"], false);
    assert_eq!(cancelled["cancelled"], true);
    assert_eq!(
        configuration::account(&s.pool, &a.id).await.unwrap().name,
        a.name
    );
    s.pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn score_start_reports_the_missing_key_for_the_selected_ai_scope() {
    let (s, dir) = setup().await;
    let mut account = account(&s).await;
    let error = get_jobs::service::tasks::start(s.clone(), &account.id, "score")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("全局未保存 API Key"));

    let global = AiConfig {
        model: "global-model".into(),
        api_key: Some(get_jobs::ai_keys::SecretInput("synthetic-global".into())),
        ..Default::default()
    };
    configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &global)
        .await
        .unwrap();
    account.config.ai_override = Some(AiConfig {
        base_url: "https://independent.example.test/v1".into(),
        model: "account-model".into(),
        ..Default::default()
    });
    configuration::save_account(&s.pool, &account, false)
        .await
        .unwrap();
    let error = get_jobs::service::tasks::start(s.clone(), &account.id, "score")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("当前账户启用了独立 AI"));
    assert!(error.to_string().contains("关闭「单独配置 AI」"));

    account.config.ai_override = None;
    configuration::save_account(&s.pool, &account, false)
        .await
        .unwrap();
    let error = get_jobs::service::tasks::start(s.clone(), &account.id, "score")
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "请先为账户保存简历文字");
    s.pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn ai_configuration_saves_key_atomically_without_exposing_it() {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    let (s, dir) = setup().await;
    let secret = "synthetic-http-secret-only";
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = axum::Router::new().route(
        "/chat/completions",
        axum::routing::post(move |headers: axum::http::HeaderMap| async move {
            assert_eq!(headers["authorization"], format!("Bearer {secret}"));
            axum::Json(
                json!({"choices":[{"message":{"content":"{\"ok\":true}"},"finish_reason":"stop"}]}),
            )
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let app = get_jobs::router(s.clone());
    let make = |path: &str, method: &str, token: Option<&str>, body: Value| {
        let mut request = Request::builder()
            .uri(path)
            .method(method)
            .header("host", "127.0.0.1")
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("x-app-token", token);
        }
        request.body(Body::from(body.to_string())).unwrap()
    };
    let boot = app
        .clone()
        .oneshot(make("/api/bootstrap", "GET", None, Value::Null))
        .await
        .unwrap();
    let boot: Value =
        serde_json::from_slice(&to_bytes(boot.into_body(), 10000).await.unwrap()).unwrap();
    let token = boot["token"].as_str().unwrap();
    let input =
        json!({"model":"offline-model","base_url":format!("http://{address}"),"api_key":secret});
    let denied = app
        .clone()
        .oneshot(make("/api/settings/ai", "PUT", None, input.clone()))
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let saved = app
        .clone()
        .oneshot(make("/api/settings/ai", "PUT", Some(token), input))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    let raw =
        String::from_utf8(to_bytes(saved.into_body(), 10000).await.unwrap().to_vec()).unwrap();
    assert!(!raw.contains(secret));
    let ai = configuration::global_ai(&s.pool).await.unwrap();
    assert!(ai.has_api_key);
    assert_eq!(ai.key(&s.ai_keys).await.unwrap(), secret);
    assert!(
        !format!(
            "{:?}",
            serde_json::from_value::<AiConfig>(json!({"api_key":secret})).unwrap()
        )
        .contains(secret)
    );
    assert!(!serde_json::to_string(&ai).unwrap().contains("\"api_key\""));
    let connected = app
        .clone()
        .oneshot(make("/api/ai/test", "POST", Some(token), Value::Null))
        .await
        .unwrap();
    assert_eq!(connected.status(), StatusCode::OK);
    let mut blank = serde_json::to_value(&ai).unwrap();
    blank["api_key"] = json!("");
    blank["model"] = json!("new-model");
    let saved = app
        .clone()
        .oneshot(make("/api/settings/ai", "PUT", Some(token), blank.clone()))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    assert_eq!(ai.key(&s.ai_keys).await.unwrap(), secret);
    blank["api_key"] = json!("invalid\nkey");
    blank["model"] = json!("must-not-save");
    let invalid = app
        .clone()
        .oneshot(make("/api/settings/ai", "PUT", Some(token), blank))
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        configuration::global_ai(&s.pool).await.unwrap().model,
        "new-model"
    );
    let a = account(&s).await;
    let mut own = a.clone();
    own.config.ai_override = Some(AiConfig {
        model: "own-model".into(),
        api_key: Some(get_jobs::ai_keys::SecretInput("synthetic-account".into())),
        ..Default::default()
    });
    configuration::save_account(&s.pool, &own, false)
        .await
        .unwrap();
    let own_ai = configuration::account(&s.pool, &a.id)
        .await
        .unwrap()
        .config
        .ai_override
        .unwrap();
    assert_eq!(own_ai.key(&s.ai_keys).await.unwrap(), "synthetic-account");
    let rotated = AiConfig {
        api_key: Some(get_jobs::ai_keys::SecretInput("synthetic-rotated".into())),
        ..ai.clone()
    };
    configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &rotated)
        .await
        .unwrap();
    assert_eq!(own_ai.key(&s.ai_keys).await.unwrap(), "synthetic-account");
    let prompt = PromptSnapshot::builtin();
    assert_eq!(prompt.cache_hash(&ai), prompt.cache_hash(&rotated));
    let settings = app
        .oneshot(make("/api/settings", "GET", None, Value::Null))
        .await
        .unwrap();
    let raw = String::from_utf8(
        to_bytes(settings.into_body(), 10000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!raw.contains("synthetic-"));
    s.pool.close().await;
    handle.abort();
    let reopened =
        sqlx::SqlitePool::connect(&format!("sqlite://{}", dir.join("jobs.sqlite3").display()))
            .await
            .unwrap();
    assert_eq!(
        ai.key(&get_jobs::ai_keys::Store::new(reopened.clone()))
            .await
            .unwrap(),
        "synthetic-rotated"
    );
    reopened.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn old_sqlite_versions_upgrade_and_preserve_keys_and_accounts() {
    for version in [1, 2] {
        let (s, dir) = setup().await;
        let a = account(&s).await;
        let ai = AiConfig {
            model: "legacy-model".into(),
            ..Default::default()
        };
        configuration::save_ai(&mut s.pool.acquire().await.unwrap(), None, &ai)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE ai_configs DROP COLUMN api_key")
            .execute(&s.pool)
            .await
            .unwrap();
        if version == 2 {
            // Synthetic pre-release v2 fixture; no upgrade SQL is distributed.
            sqlx::raw_sql(
                "CREATE TABLE ai_credentials (key_name TEXT PRIMARY KEY, api_key TEXT NOT NULL,
                 created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
            )
            .execute(&s.pool)
            .await
            .unwrap();
            sqlx::query("INSERT INTO ai_credentials VALUES ('default_ai','synthetic-legacy','2026-12-10','2026-12-10'),('DEFAULT_AI','synthetic-other','2026-12-10','2026-12-10')").execute(&s.pool).await.unwrap();
        }
        sqlx::query(&format!("PRAGMA user_version={version}"))
            .execute(&s.pool)
            .await
            .unwrap();
        db::sqlite::initialize(&s.pool).await.unwrap();
        db::sqlite::initialize(&s.pool).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("PRAGMA user_version")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            configuration::account(&s.pool, &a.id).await.unwrap().name,
            a.name
        );
        let saved = configuration::global_ai(&s.pool).await.unwrap();
        if version == 2 {
            assert_eq!(saved.key(&s.ai_keys).await.unwrap(), "synthetic-legacy");
        } else {
            assert!(!saved.has_api_key);
        }
        s.pool.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}
