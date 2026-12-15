use crate::db::{DbConnection, DbPool};
use crate::model::{Task, now};
use serde_json::Value;

#[derive(Clone)]
pub struct TaskRepository {
    pool: DbPool,
}
impl TaskRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn list(&self, account: &str) -> Result<Vec<Task>, sqlx::Error> {
        sqlx::query_as("SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE account_id=? ORDER BY created_at DESC LIMIT 50").bind(account).fetch_all(&self.pool).await
    }
    pub async fn active_count(&self, account: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE active_key=?")
            .bind(account)
            .fetch_one(&self.pool)
            .await
    }
    pub async fn find(&self, id: &str) -> Result<Option<Task>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE id=?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
    }
    /// 暂停仍占用账户执行名额，避免另一轮任务抢占同一浏览器。
    pub async fn verification(
        &self,
        id: &str,
        waiting: bool,
        detail: Value,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE tasks SET state=?,details=JSON_SET(details,'$.verification',json(?)),updated_at=? WHERE id=? AND active_key IS NOT NULL AND state IN ('running','waiting_verification')")
            .bind(if waiting { "waiting_verification" } else { "running" })
            .bind(sqlx::types::Json(detail)).bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn owner(conn: &mut DbConnection, id: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT account_id FROM tasks WHERE id=?")
            .bind(id)
            .fetch_optional(conn)
            .await
    }
    pub async fn insert(conn: &mut DbConnection, t: &Task) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO tasks(id,account_id,kind,state,active_key,details,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?)").bind(&t.id).bind(&t.account_id).bind(&t.kind).bind(&t.state).bind(&t.account_id).bind(&t.details).bind(t.created_at).bind(t.updated_at).execute(conn).await?;
        Ok(())
    }
    pub async fn finish(&self, id: &str, status: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE tasks SET state=?,active_key=NULL,updated_at=? WHERE id=?")
            .bind(status)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn progress(&self, id: &str, details: Value) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE tasks SET details=JSON_SET(details,'$.progress',json(?)),updated_at=? WHERE id=?").bind(sqlx::types::Json(details)).bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }
}
