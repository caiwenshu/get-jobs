//! 投递日志先于外部动作持久化；所有额度/去重决策均在账户锁内完成。
use crate::db::{DbConnection, DbPool};
use crate::{delivery_types::DeliveryAttempt, model::now};
use chrono::NaiveDate;
use serde_json::Value;
use sqlx::types::Json;

pub struct DeliveryRepository;
impl DeliveryRepository {
    pub async fn require_schema(pool: &DbPool) -> anyhow::Result<()> {
        sqlx::query("SELECT id,job_guard,contact_guard,quota_consumed,receipt_json FROM delivery_attempts LIMIT 0")
            .execute(pool).await.map_err(|_| anyhow::anyhow!("SQLite投递账本结构不完整，请更新程序并恢复完整数据库备份"))?;
        Ok(())
    }
    pub async fn history(
        pool: &DbPool,
        account: &str,
    ) -> Result<Vec<DeliveryAttempt>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM delivery_attempts WHERE account_id=? ORDER BY created_at DESC,id DESC LIMIT 200").bind(account).fetch_all(pool).await
    }
    pub async fn guards(
        conn: &mut DbConnection,
        account: &str,
        job: &str,
        contact: &str,
    ) -> Result<Vec<DeliveryAttempt>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM delivery_attempts WHERE account_id=? AND (job_guard=? OR contact_guard=?)").bind(account).bind(job).bind(contact).fetch_all(conn).await
    }
    pub async fn used(
        conn: &mut DbConnection,
        account: &str,
        day: NaiveDate,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM delivery_attempts WHERE account_id=? AND quota_day=? AND quota_consumed=TRUE").bind(account).bind(day).fetch_one(conn).await
    }
    pub async fn counts(
        pool: &DbPool,
        account: &str,
        day: NaiveDate,
    ) -> Result<(i64, i64, i64), sqlx::Error> {
        sqlx::query_as("SELECT COUNT(CASE WHEN quota_consumed=TRUE THEN 1 END),COUNT(CASE WHEN state='sent' THEN 1 END),COUNT(CASE WHEN state='unknown' THEN 1 END) FROM delivery_attempts WHERE account_id=? AND quota_day=?").bind(account).bind(day).fetch_one(pool).await
    }
    pub async fn total_sent(pool: &DbPool, account: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM delivery_attempts WHERE account_id=? AND state='sent'",
        )
        .bind(account)
        .fetch_one(pool)
        .await
    }
    pub async fn insert(conn: &mut DbConnection, d: &DeliveryAttempt) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO delivery_attempts(id,account_id,task_id,job_id,platform_job_id,match_id,resume_id,recruiter_key,job_guard,contact_guard,state,quota_day,quota_consumed,greeting,job_snapshot,policy_snapshot,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&d.id).bind(&d.account_id).bind(&d.task_id).bind(&d.job_id).bind(&d.platform_job_id).bind(&d.match_id).bind(&d.resume_id).bind(&d.recruiter_key).bind(&d.job_guard).bind(&d.contact_guard).bind(&d.state).bind(d.quota_day).bind(d.quota_consumed).bind(&d.greeting).bind(&d.job_snapshot).bind(&d.policy_snapshot).bind(d.created_at).bind(d.updated_at).execute(conn).await?;
        Ok(())
    }
    pub async fn release_job(conn: &mut DbConnection, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE delivery_attempts SET job_guard=NULL,updated_at=? WHERE id=? AND state='sent'",
        )
        .bind(now())
        .bind(id)
        .execute(conn)
        .await?;
        Ok(())
    }
    pub async fn begin(
        conn: &mut DbConnection,
        id: &str,
        day: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("UPDATE delivery_attempts SET state='attempting',quota_day=?,started_at=?,updated_at=? WHERE id=? AND state='reserved'").bind(day).bind(now()).bind(now()).bind(id).execute(conn).await?.rows_affected()==1)
    }
    pub async fn finish(
        pool: &DbPool,
        id: &str,
        state: &str,
        reason: &str,
        receipt: Value,
    ) -> Result<(), sqlx::Error> {
        // Only failed (certainly no action) releases guards. Unknown retains both quota and guards.
        sqlx::query("UPDATE delivery_attempts SET state=?,reason=?,receipt_json=?,quota_consumed=?,job_guard=IIF(?='failed',NULL,job_guard),contact_guard=IIF(?='failed',NULL,contact_guard),sent_at=IIF(?='sent',?,sent_at),updated_at=? WHERE id=? AND state IN ('reserved','attempting')")
            .bind(state).bind(reason).bind(Json(receipt)).bind(!["failed","existing"].contains(&state)).bind(state).bind(state).bind(state).bind(now()).bind(now()).bind(id).execute(pool).await?;
        Ok(())
    }
    pub async fn finish_task(pool: &DbPool, task: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE delivery_attempts SET state=IIF(state='attempting','unknown','failed'),reason='任务停止或异常结束，请核验可能已发送的记录',job_guard=IIF(state='reserved',NULL,job_guard),contact_guard=IIF(state='reserved',NULL,contact_guard),quota_consumed=IIF(state='reserved',FALSE,quota_consumed),updated_at=? WHERE task_id=? AND state IN ('reserved','attempting')").bind(now()).bind(task).execute(pool).await?;
        Ok(())
    }
    pub async fn error(pool: &DbPool, id: &str, reason: &str) -> Result<String, sqlx::Error> {
        sqlx::query("UPDATE delivery_attempts SET state=IIF(state='attempting','unknown','failed'),reason=?,job_guard=IIF(state='reserved',NULL,job_guard),contact_guard=IIF(state='reserved',NULL,contact_guard),quota_consumed=IIF(state='reserved',FALSE,quota_consumed),updated_at=? WHERE id=? AND state IN ('reserved','attempting')").bind(reason).bind(now()).bind(id).execute(pool).await?;
        sqlx::query_scalar("SELECT state FROM delivery_attempts WHERE id=?")
            .bind(id)
            .fetch_one(pool)
            .await
    }
    pub async fn move_day(
        conn: &mut DbConnection,
        id: &str,
        day: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("UPDATE delivery_attempts SET quota_day=?,updated_at=? WHERE id=? AND state='attempting'").bind(day).bind(now()).bind(id).execute(conn).await?.rows_affected()==1)
    }
    pub async fn resolve(
        conn: &mut DbConnection,
        account: &str,
        id: &str,
        sent: bool,
    ) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("UPDATE delivery_attempts SET state=?,quota_consumed=?,job_guard=IIF(?,job_guard,NULL),contact_guard=IIF(?,contact_guard,NULL),sent_at=IIF(?,?,NULL),reason='管理端人工核验',receipt_json=JSON_OBJECT('source','manual','checked_at',?),updated_at=? WHERE account_id=? AND id=? AND state='unknown'")
            .bind(if sent{"sent"}else{"failed"}).bind(sent).bind(sent).bind(sent).bind(sent).bind(now()).bind(now()).bind(now()).bind(account).bind(id).execute(conn).await?.rows_affected()==1)
    }
}
