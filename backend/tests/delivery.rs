//! Empty disposable DB only. No browser, Boss or AI connections are made.
#[path = "support/maintenance.rs"]
mod maintenance;
#[path = "support/database.rs"]
mod test_database;
use get_jobs::{
    AppState,
    db::{DeliveryRepository, TaskRepository},
    delivery_types::Candidate,
    model::*,
    service::{configuration, delivery, persistence},
};
use serde_json::json;
use sqlx::types::Json;

async fn candidate(
    s: &AppState,
    t: &Task,
    c: &delivery::ContextSnapshot,
    platform: &str,
    recruiter: &str,
) -> Candidate {
    let input = JobInput {
        platform_job_id: platform.into(),
        title: "Rust工程师".into(),
        company: "测试公司".into(),
        recruiter: recruiter.into(),
        salary: "25-35K".into(),
        location: "上海".into(),
        url: format!("https://www.zhipin.com/job_detail/{platform}.html"),
        description:
            "负责Rust后端服务的开发、接口设计、数据库维护、自动化测试和代码评审；熟悉异步运行时。"
                .into(),
        ..Default::default()
    };
    let (jid, _) = persistence::save_job(&s.pool, t, &input).await.unwrap();
    let matching = MatchRecord {
        id: id(),
        account_id: t.account_id.clone(),
        job_id: jid.clone(),
        resume_id: c.resume.id.clone(),
        resume_hash: c.resume.content_hash.clone(),
        job_hash: input.content_hash(),
        rules_hash: c.rules.cache_hash(),
        ai_hash: c.ai_hash.clone(),
        score: 90.,
        recommendation: "eligible_preview".into(),
        result: Json(
            json!({"assessment":{"core_skill_coverage":90,"hard_constraints":[],"education_checks":[{"name":"degree","requirement":"none","status":"not_applicable"},{"name":"major","requirement":"none","status":"not_applicable"}],"greeting":"您好，我有Rust后端开发经验，希望交流岗位。"}}),
        ),
        evaluated_at: now(),
        expires_at: now() + chrono::Duration::days(365),
    };
    persistence::save_match(&s.pool, t, &matching)
        .await
        .unwrap();
    Candidate {
        job: s.jobs.find(&t.account_id, &jid).await.unwrap().unwrap(),
        matching,
    }
}
#[tokio::test]
async fn journal_quota_dedup_cancellation_cooldown_and_reset() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    sqlx::query("DROP TABLE delivery_attempts")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        DeliveryRepository::require_schema(&pool)
            .await
            .unwrap_err()
            .to_string()
            .contains("SQLite")
    );
    let ddl = include_str!("../sql/get_jobs_sqlite.sql")
        .split("-- delivery_attempts")
        .nth(1)
        .unwrap();
    sqlx::raw_sql(ddl).execute(&pool).await.unwrap();
    let s = AppState::new(pool.clone()).unwrap();
    let a = Account {
        id: id(),
        name: "离线投递测试".into(),
        config: BossConfig {
            daily_delivery_limit: 2,
            max_jobs: 2,
            ..Default::default()
        },
        created_at: now(),
    };
    configuration::save_account(&pool, &a, true).await.unwrap();
    configuration::save_ai(
        &mut pool.acquire().await.unwrap(),
        None,
        &AiConfig {
            model: "offline-model".into(),
            api_key: Some(get_jobs::ai_keys::SecretInput(
                "offline-only-test-key".into(),
            )),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let resume = Resume {
        technical_skills: String::new(),
        skill_practices: String::new(),
        id: id(),
        account_id: a.id.clone(),
        title: "测试简历".into(),
        content: "具备Rust后端与MySQL开发经验。".repeat(5),
        content_hash: hash("r"),
        created_at: now(),
    };
    persistence::save_resume(&pool, &resume).await.unwrap();
    let t = Task {
        id: id(),
        account_id: a.id.clone(),
        kind: "deliver".into(),
        state: "running".into(),
        details: Json(json!({})),
        created_at: now(),
        updated_at: now(),
    };
    TaskRepository::insert(&mut pool.acquire().await.unwrap(), &t)
        .await
        .unwrap();
    let c = delivery::context(&s, &a.id).await.unwrap();
    let item = candidate(&s, &t, &c, "first", "张女士").await;
    let same_hr = candidate(&s, &t, &c, "other-role", "张女士").await;
    let second = candidate(&s, &t, &c, "second", "李女士").await;
    let third = candidate(&s, &t, &c, "third", "王女士").await;
    let preview = delivery::preview(&s, &a.id).await.unwrap();
    assert_eq!(preview["items"].as_array().unwrap().len(), 2);
    assert_eq!(preview["eligible_count"], 3);
    // Missing recipient data must be diagnosable; refreshing only the name must preserve its score.
    let missing = candidate(&s, &t, &c, "missing-recruiter", "").await;
    let preview = delivery::preview(&s, &a.id).await.unwrap();
    assert_eq!(preview["eligible_count"], 3);
    assert_eq!(preview["excluded_count"], 1);
    assert_eq!(preview["excluded"][0]["job_id"], missing.job.id);
    assert_eq!(preview["excluded"][0]["match_id"], missing.matching.id);
    assert!(
        preview["excluded"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("招聘者资料缺失")
    );
    let mut refreshed = delivery::input(&missing.job);
    refreshed.recruiter = "赵女士".into();
    assert_eq!(refreshed.content_hash(), missing.job.content_hash);
    persistence::save_job(&s.pool, &t, &refreshed)
        .await
        .unwrap();
    let preview = delivery::preview(&s, &a.id).await.unwrap();
    assert_eq!(preview["eligible_count"], 4);
    assert_eq!(preview["excluded_count"], 0);
    assert_eq!(
        s.matches
            .find(&a.id, &missing.job.id, &missing.matching.id)
            .await
            .unwrap()
            .unwrap()
            .id,
        missing.matching.id
    );
    let (x, y) = tokio::join!(
        delivery::reserve(&s, &t, &c, &item),
        delivery::reserve(&s, &t, &c, &item)
    );
    assert_ne!(
        x.is_ok(),
        y.is_ok(),
        "concurrent clicks reserve at most once"
    );
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap(),
        (1, 0, 0)
    );
    assert!(
        delivery::reserve(&s, &t, &c, &same_hr).await.is_err(),
        "same HR across jobs is held"
    );
    DeliveryRepository::finish_task(&pool, &t.id).await.unwrap();
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap(),
        (0, 0, 0),
        "cancel before contact releases quota"
    );
    let d = delivery::reserve(&s, &t, &c, &item).await.unwrap();
    delivery::begin(&s, &d, &c).await.unwrap();
    DeliveryRepository::finish_task(&pool, &t.id).await.unwrap();
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap(),
        (1, 0, 1),
        "possible side effect stays unknown"
    );
    assert!(delivery::reserve(&s, &t, &c, &item).await.is_err());
    assert!(
        delivery::resolve(
            &s,
            &d.id,
            delivery::ResolveInput {
                account_id: a.id.clone(),
                sent: false
            }
        )
        .await
        .is_err(),
        "cannot release while task active"
    );
    s.tasks.finish(&t.id, "cancelled").await.unwrap();
    delivery::resolve(
        &s,
        &d.id,
        delivery::ResolveInput {
            account_id: a.id.clone(),
            sent: false,
        },
    )
    .await
    .unwrap();
    // Explicit manual no-send allows a later attempt; receipt cannot create a second send.
    let d = delivery::reserve(&s, &t, &c, &item).await.unwrap();
    delivery::begin(&s, &d, &c).await.unwrap();
    DeliveryRepository::finish(
        &pool,
        &d.id,
        "sent",
        "mock confirmed",
        json!({"kind":"offline-test"}),
    )
    .await
    .unwrap();
    assert!(delivery::reserve(&s, &t, &c, &item).await.is_err());
    let d2 = delivery::reserve(&s, &t, &c, &second).await.unwrap();
    assert!(
        delivery::reserve(&s, &t, &c, &third).await.is_err(),
        "daily limit shared across attempts"
    );
    DeliveryRepository::finish(
        &pool,
        &d2.id,
        "existing",
        "mock already contacted",
        json!({}),
    )
    .await
    .unwrap();
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap(),
        (1, 1, 0)
    );
    assert!(
        delivery::reserve(&s, &t, &c, &second).await.is_err(),
        "existing conversation stays held without quota"
    );
    let crossing = delivery::reserve(&s, &t, &c, &third).await.unwrap();
    delivery::begin(&s, &crossing, &c).await.unwrap();
    let yesterday = delivery::day() - chrono::Duration::days(1);
    sqlx::query("UPDATE delivery_attempts SET quota_day=? WHERE id=?")
        .bind(yesterday)
        .bind(&crossing.id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        delivery::before_dispatch(&s, &crossing, &c, yesterday)
            .await
            .unwrap(),
        delivery::day()
    );
    assert_eq!(
        DeliveryRepository::error(&pool, &crossing.id, "模拟跨日后响应丢失")
            .await
            .unwrap(),
        "unknown"
    );
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap(),
        (2, 1, 1)
    );
    delivery::resolve(
        &s,
        &crossing.id,
        delivery::ResolveInput {
            account_id: a.id.clone(),
            sent: false,
        },
    )
    .await
    .unwrap();
    // A changed resume/prompt/config or a new blacklist is rechecked before sending.
    persistence::save_blacklist(
        &pool,
        &Blacklist {
            id: id(),
            account_id: a.id.clone(),
            kind: "job_id".into(),
            value: third.job.platform_job_id.clone(),
            reason: "test".into(),
        },
    )
    .await
    .unwrap();
    assert!(delivery::revalidate(&s, &t, &c, &third).await.is_err());
    let old = now() - chrono::Duration::days(400);
    sqlx::query("UPDATE delivery_attempts SET sent_at=? WHERE id=?")
        .bind(old)
        .bind(&d.id)
        .execute(&pool)
        .await
        .unwrap();
    let mut replacement = item.clone();
    replacement.job.recruiter = "新的招聘者".into();
    assert!(
        delivery::reserve(&s, &t, &c, &replacement).await.is_ok(),
        "fresh scoring + expired contact + different HR permits new opening"
    );
    assert!(
        delivery::reserve(&s, &t, &c, &same_hr).await.is_err(),
        "existing recipient guard never becomes an automatic follow-up"
    );
    DeliveryRepository::finish_task(&pool, &t.id).await.unwrap();
    // Both clearing mechanisms preserve ledger and quota even after jobs/resumes are gone.
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM delivery_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    get_jobs::service::collection_data::clear(
        &s,
        &a.id,
        get_jobs::service::collection_data::ClearCollectionInput {
            confirmation: "清空".into(),
        },
    )
    .await
    .unwrap();
    sqlx::raw_sql(maintenance::reset_resume_and_jobs())
        .execute(&pool)
        .await
        .unwrap();
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM delivery_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, after);
    assert_eq!(
        DeliveryRepository::counts(&pool, &a.id, delivery::day())
            .await
            .unwrap()
            .0,
        1
    );
    assert_eq!(
        DeliveryRepository::history(&pool, &a.id).await.unwrap()[0].job_snapshot["company"],
        "测试公司"
    );
}
