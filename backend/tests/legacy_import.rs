#![cfg(feature = "developer-transfer")]
//! Optional migration-only coverage. Explicit empty MySQL fixture, no Boss/AI calls.
#[path = "support/legacy_mysql.rs"]
mod legacy_mysql;
use get_jobs::{developer_transfer, model::id, service::configuration};
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires EMPTY LEGACY_IMPORT_TEST_DATABASE_URL; source is a disposable MySQL fixture"]
async fn full_import_preserves_scores_delivery_and_database_keys() {
    let pool = MySqlPool::connect(
        &std::env::var("LEGACY_IMPORT_TEST_DATABASE_URL").expect("explicit empty MySQL fixture"),
    )
    .await
    .unwrap();
    legacy_mysql::initialize_empty_fixture(&pool).await;
    sqlx::raw_sql(r#"
        INSERT INTO accounts VALUES('account-fixture','虚构迁移账户','2026-12-10 00:00:00');
        INSERT INTO ai_configs(id,account_id,base_url,model,api_key_env,batch_size,timeout_seconds,prompt_version,api_key) VALUES
          ('global-ai',NULL,'https://example.test/v1','offline-model','default_ai',3,90,'evidence-v1','synthetic-direct-key'),
          ('own-ai','account-fixture','https://example.test/v1','offline-model','DEFAULT_AI',3,90,'evidence-v1',NULL);
        INSERT INTO ai_credentials VALUES('default_ai','synthetic-lower-key','2026-12-10','2026-12-10'),('DEFAULT_AI','synthetic-upper-key','2026-12-10','2026-12-10');
        INSERT INTO jobs(id,account_id,platform_job_id,recruiter_id,title,company,recruiter,salary,location,url,description,content_hash,status,first_seen_at,last_seen_at) VALUES
          ('job-fixture','account-fixture','CaseSensitiveJob','recruiter-fixture','模拟职位','模拟公司','模拟招聘者','20-30K','成都','https://www.zhipin.com/job_detail/test.html','仅供迁移验证的虚构职位说明',REPEAT('a',64),'active','2026-12-10','2026-12-10');
        INSERT INTO resumes(id,account_id,title,content,content_hash,created_at) VALUES ('resume-fixture','account-fixture','模拟简历','仅供迁移验证的虚构简历信息',REPEAT('b',64),'2026-12-10');
        INSERT INTO matches(id,account_id,job_id,resume_id,resume_hash,job_hash,rules_hash,ai_hash,score,recommendation,result,evaluated_at,expires_at) VALUES
          ('match-fixture','account-fixture','job-fixture','resume-fixture',REPEAT('b',64),REPEAT('a',64),REPEAT('c',64),REPEAT('d',64),88,'eligible_preview','{}','2026-12-10','2027-12-10');
    "#).execute(&pool).await.unwrap();
    for state in ["sent", "unknown"] {
        sqlx::query("INSERT INTO delivery_attempts(id,account_id,task_id,job_id,platform_job_id,match_id,resume_id,recruiter_key,job_guard,contact_guard,state,quota_day,quota_consumed,greeting,job_snapshot,policy_snapshot,created_at,updated_at) VALUES(?,'account-fixture','old-task','job-fixture',?,'match-fixture','resume-fixture',?,?,?,?, '2026-12-10',TRUE,'模拟问候','{}','{}','2026-12-10','2026-12-10')")
          .bind(format!("attempt-{state}")).bind(state).bind(format!("recruiter-{state}")).bind(format!("job-{state}")).bind(format!("contact-{state}")).bind(state).execute(&pool).await.unwrap();
    }
    let root = std::env::temp_dir().join(format!("get-jobs-legacy-import-test-{}", id()));
    std::fs::create_dir_all(&root).unwrap();
    let url = std::env::var("LEGACY_IMPORT_TEST_DATABASE_URL").unwrap();
    let full = root.join("full.sqlite3");
    let manifest = developer_transfer::export_full(&url, &full).await.unwrap();
    assert_eq!(manifest.version, 2);
    assert!(manifest.credentials_sha256.is_some());
    developer_transfer::verify(&full).await.unwrap();
    let destination = root.join("web");
    developer_transfer::activate(&full, &destination)
        .await
        .unwrap();
    let local = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        destination.join("jobs.sqlite3").display()
    ))
    .await
    .unwrap();
    let keys = get_jobs::ai_keys::Store::new(local.clone());
    assert_eq!(
        configuration::global_ai(&local)
            .await
            .unwrap()
            .key(&keys)
            .await
            .unwrap(),
        "synthetic-direct-key"
    );
    let own = get_jobs::db::ConfigRepository::new(local.clone())
        .ai("account-fixture")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(own.key(&keys).await.unwrap(), "synthetic-upper-key");
    for (table, count) in [("jobs", 1), ("matches", 1), ("delivery_attempts", 2)] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}"))
                .fetch_one(&local)
                .await
                .unwrap(),
            count
        );
    }
    local.close().await;
    assert!(
        developer_transfer::activate(&full, &destination)
            .await
            .unwrap()
            .already_imported
    );
    let local = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        destination.join("jobs.sqlite3").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE ai_configs SET api_key='synthetic-rotated-key' WHERE id='global-ai'")
        .execute(&local)
        .await
        .unwrap();
    local.close().await;
    assert!(
        developer_transfer::activate(&full, &destination)
            .await
            .is_err(),
        "different target keys must not be overwritten"
    );
    let history = root.join("history.sqlite3");
    assert_eq!(
        developer_transfer::export(&url, &history)
            .await
            .unwrap()
            .version,
        1
    );
    developer_transfer::verify(&history).await.unwrap();
    sqlx::query("ALTER TABLE ai_configs DROP COLUMN api_key")
        .execute(&pool)
        .await
        .unwrap();
    let legacy = root.join("legacy.sqlite3");
    developer_transfer::export_full(&url, &legacy)
        .await
        .unwrap();
    let old = sqlx::SqlitePool::connect(&format!("sqlite://{}", legacy.display()))
        .await
        .unwrap();
    let config = configuration::global_ai(&old).await.unwrap();
    assert_eq!(
        config
            .key(&get_jobs::ai_keys::Store::new(old.clone()))
            .await
            .unwrap(),
        "synthetic-lower-key"
    );
    old.close().await;
    pool.close().await;
    std::fs::remove_dir_all(root).unwrap();
}
