use crate::db::{DbConnection, DbPool};
use crate::model::{Job, JobInput, id, now};
use chrono::NaiveDateTime;
use sqlx::types::Json;
#[derive(Clone)]
pub struct JobRepository {
    pool: DbPool,
}
impl JobRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn list(&self, account: &str) -> Result<Vec<Job>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM jobs WHERE account_id=? ORDER BY last_seen_at DESC LIMIT 1000",
        )
        .bind(account)
        .fetch_all(&self.pool)
        .await
    }
    pub async fn find(&self, account: &str, id: &str) -> Result<Option<Job>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM jobs WHERE account_id=? AND id=?")
            .bind(account)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }
    pub async fn snapshot_for(
        &self,
        job: &str,
        hash: &str,
    ) -> Result<Option<Json<JobInput>>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT payload FROM job_snapshots WHERE job_id=? AND content_hash=? LIMIT 1",
        )
        .bind(job)
        .bind(hash)
        .fetch_optional(&self.pool)
        .await
    }
    pub async fn active_count(&self, account: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE account_id=? AND status='active'")
            .bind(account)
            .fetch_one(&self.pool)
            .await
    }
    pub async fn total_count(&self, account: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE account_id=?")
            .bind(account)
            .fetch_one(&self.pool)
            .await
    }
    pub async fn page(&self, account: &str, cursor: &str) -> Result<Vec<Job>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM jobs WHERE account_id=? AND status='active' AND id>? ORDER BY id LIMIT 200").bind(account).bind(cursor).fetch_all(&self.pool).await
    }
    pub async fn mark_closed(&self, account: &str, platform_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE jobs SET status='closed',last_seen_at=? WHERE account_id=? AND platform_job_id=?").bind(now()).bind(account).bind(platform_id).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn new_count(
        &self,
        account: &str,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM jobs WHERE account_id=? AND first_seen_at>=? AND first_seen_at<?",
        )
        .bind(account)
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
    }
    pub async fn owner(conn: &mut DbConnection, id: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT account_id FROM jobs WHERE id=?")
            .bind(id)
            .fetch_optional(conn)
            .await
    }
    pub async fn find_id(
        conn: &mut DbConnection,
        account: &str,
        platform_id: &str,
    ) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT id FROM jobs WHERE account_id=? AND platform_job_id=?")
            .bind(account)
            .bind(platform_id)
            .fetch_optional(conn)
            .await
    }
    pub async fn upsert(
        conn: &mut DbConnection,
        job_id: &str,
        account: &str,
        input: &JobInput,
        hash: &str,
        moment: NaiveDateTime,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO jobs(id,account_id,platform_job_id,recruiter_id,title,company,recruiter,salary,location,url,description,content_hash,status,first_seen_at,last_seen_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET recruiter_id=excluded.recruiter_id,title=excluded.title,company=excluded.company,recruiter=excluded.recruiter,salary=excluded.salary,location=excluded.location,url=excluded.url,description=excluded.description,content_hash=excluded.content_hash,status='active',last_seen_at=excluded.last_seen_at")
            .bind(job_id).bind(account).bind(&input.platform_job_id).bind(&input.recruiter_id).bind(&input.title).bind(&input.company).bind(&input.recruiter).bind(&input.salary).bind(&input.location).bind(&input.url).bind(&input.description).bind(hash).bind("active").bind(moment).bind(moment).execute(conn).await?;
        Ok(())
    }
    pub async fn snapshot(
        conn: &mut DbConnection,
        job_id: &str,
        input: &JobInput,
        hash: &str,
        moment: NaiveDateTime,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT OR IGNORE INTO job_snapshots(id,job_id,content_hash,payload,created_at) VALUES (?,?,?,?,?)").bind(id()).bind(job_id).bind(hash).bind(Json(input)).bind(moment).execute(conn).await?;
        Ok(())
    }
}
