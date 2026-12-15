//! Disposable SQLite only. No Boss browser or AI calls.
#[path = "support/database.rs"]
mod test_database;
use get_jobs::{
    AppState,
    model::*,
    service::{configuration, management},
};
use serde_json::{Value, json};
use sqlx::{QueryBuilder, Sqlite};

async fn stats(state: &AppState, account: &str) -> Value {
    management::stats(
        state,
        serde_json::from_value(json!({"account_id":account})).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn totals_cover_all_rows_isolate_accounts_and_preserve_confirmed_delivery_history() {
    let database = test_database::TestDatabase::new().await;
    let pool = database.pool.clone();
    let state = AppState::new(pool.clone()).unwrap();
    let account = Account {
        id: id(),
        name: "统计账户".into(),
        config: BossConfig::default(),
        created_at: now(),
    };
    let other = Account {
        id: id(),
        name: "其他账户".into(),
        config: BossConfig::default(),
        created_at: now(),
    };
    for a in [&account, &other] {
        configuration::save_account(&pool, a, true).await.unwrap();
    }
    assert_eq!(
        stats(&state, &account.id).await["totals"],
        json!({"jobs":0,"delivery_sent":0})
    );
    let old = chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let mut query = QueryBuilder::<Sqlite>::new(
        "INSERT INTO jobs(id,account_id,platform_job_id,recruiter_id,title,company,recruiter,salary,location,url,description,content_hash,status,first_seen_at,last_seen_at) ",
    );
    query.push_values(0..1003, |mut row, i| {
        row.push_bind(id())
            .push_bind(&account.id)
            .push_bind(format!("platform-{i}"))
            .push_bind("")
            .push_bind("测试职位")
            .push_bind("测试公司")
            .push_bind("测试招聘者")
            .push_bind("20-30K")
            .push_bind("成都")
            .push_bind("https://www.zhipin.com/job_detail/test.html")
            .push_bind("测试职位说明")
            .push_bind("0".repeat(64))
            .push_bind(if i == 0 { "closed" } else { "active" })
            .push_bind(if i == 1002 { now() } else { old })
            .push_bind(now());
    });
    query.build().execute(&pool).await.unwrap();
    assert_eq!(state.jobs.list(&account.id).await.unwrap().len(), 1000);
    assert_eq!(stats(&state, &account.id).await["totals"]["jobs"], 1003);
    let today = chrono::Utc::now()
        .with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).unwrap())
        .date_naive();
    for (owner, status, day, manual) in [
        (&account.id, "sent", old.date(), false),
        (&account.id, "sent", old.date(), false),
        (&account.id, "sent", today, true),
        (&account.id, "existing", today, false),
        (&account.id, "failed", today, false),
        (&account.id, "unknown", today, false),
        (&account.id, "reserved", today, false),
        (&account.id, "attempting", today, false),
        (&other.id, "sent", today, false),
    ] {
        sqlx::query("INSERT INTO delivery_attempts(id,account_id,task_id,job_id,platform_job_id,match_id,resume_id,recruiter_key,state,quota_day,quota_consumed,greeting,job_snapshot,policy_snapshot,receipt_json,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,JSON_OBJECT(),JSON_OBJECT(),?,?,?)")
            .bind(id()).bind(owner).bind(id()).bind(id()).bind("same-platform-job").bind(id()).bind(id()).bind("0".repeat(64)).bind(status).bind(day).bind(!["failed","existing"].contains(&status)).bind("测试问候")
            .bind(sqlx::types::Json(if manual{json!({"source":"manual"})}else{json!({"kind":"new_own_message"})})).bind(now()).bind(now()).execute(&pool).await.unwrap();
    }
    let all = stats(&state, &account.id).await;
    assert_eq!(all["totals"], json!({"jobs":1003,"delivery_sent":3}));
    assert_eq!(all["new_jobs"], 1);
    assert_eq!(all["delivery"]["sent"], 1);
    assert_eq!(
        stats(&state, &other.id).await["totals"],
        json!({"jobs":0,"delivery_sent":1})
    );
    sqlx::query("DELETE FROM jobs WHERE account_id=?")
        .bind(&account.id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        stats(&state, &account.id).await["totals"],
        json!({"jobs":0,"delivery_sent":3})
    );
    sqlx::query("DROP TABLE delivery_attempts")
        .execute(&pool)
        .await
        .unwrap();
    let missing = stats(&state, &account.id).await;
    assert_eq!(missing["totals"], json!({"jobs":0,"delivery_sent":null}));
    assert_eq!(missing["delivery_enabled"], false);
    pool.close().await;
}
