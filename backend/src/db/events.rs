use crate::db::{DbConnection, DbPool};
use crate::model::{Task, now};
use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, types::Json};

#[derive(FromRow, Serialize)]
pub struct EventRow {
    pub id: i64,
    pub job_id: Option<String>,
    pub kind: String,
    pub detail: Json<Value>,
    pub created_at: NaiveDateTime,
    pub job_title: Option<String>,
    pub job_company: Option<String>,
    pub job_url: Option<String>,
    pub platform_job_id: Option<String>,
}
#[derive(FromRow)]
pub struct EventCount {
    pub kind: String,
    pub count: i64,
}
#[derive(Clone)]
pub struct EventRepository {
    pool: DbPool,
}
impl EventRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn insert(
        conn: &mut DbConnection,
        task: &Task,
        job_id: Option<&str>,
        kind: &str,
        detail: Value,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO events(task_id,account_id,job_id,kind,detail,created_at) VALUES (?,?,?,?,?,?)").bind(&task.id).bind(&task.account_id).bind(job_id).bind(kind).bind(Json(detail)).bind(now()).execute(conn).await?;
        Ok(())
    }
    pub async fn list(&self, task: &str) -> Result<Vec<EventRow>, sqlx::Error> {
        sqlx::query_as("SELECT e.id,e.job_id,e.kind,e.detail,e.created_at,\n            COALESCE(JSON_EXTRACT(s.payload,'$.title'),j.title) AS job_title,\n            COALESCE(JSON_EXTRACT(s.payload,'$.company'),j.company) AS job_company,\n            COALESCE(JSON_EXTRACT(s.payload,'$.url'),j.url) AS job_url,j.platform_job_id\n            FROM events e JOIN tasks t ON t.id=e.task_id AND t.account_id=e.account_id\n            LEFT JOIN jobs j ON j.id=e.job_id AND j.account_id=e.account_id\n            LEFT JOIN matches m ON m.id=JSON_EXTRACT(e.detail,'$.match_id') AND m.job_id=j.id AND m.account_id=e.account_id\n            LEFT JOIN job_snapshots s ON s.job_id=j.id AND s.content_hash=m.job_hash\n            WHERE e.task_id=? ORDER BY e.id DESC LIMIT 200").bind(task).fetch_all(&self.pool).await
    }
    pub async fn counts(
        &self,
        account: &str,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<Vec<EventCount>, sqlx::Error> {
        sqlx::query_as("SELECT kind,COUNT(DISTINCT job_id) AS count FROM events WHERE account_id=? AND created_at>=? AND created_at<? GROUP BY kind").bind(account).bind(start).bind(end).fetch_all(&self.pool).await
    }
}
