use crate::db::{DbPool, DbConnection};
use crate::model::MatchRecord;
use chrono::NaiveDateTime;

pub struct MatchCache<'a> {
    pub job_id: &'a str,
    pub account_id: &'a str,
    pub resume_id: &'a str,
    pub resume_hash: &'a str,
    pub job_hash: &'a str,
    pub rules_hash: &'a str,
    pub ai_hash: &'a str,
    pub now: NaiveDateTime,
    pub cutoff: NaiveDateTime,
}
#[derive(Clone)]
pub struct MatchRepository {
    pool: DbPool,
}
impl MatchRepository {
    pub async fn delivery_records(
        &self,
        account: &str,
        resume: &str,
        rules_hash: &str,
        ai_hash: &str,
    ) -> Result<Vec<MatchRecord>, sqlx::Error> {
        sqlx::query_as("SELECT m.* FROM matches m JOIN jobs j ON j.id=m.job_id AND j.account_id=m.account_id AND j.content_hash=m.job_hash WHERE m.account_id=? AND m.resume_id=? AND m.rules_hash=? AND m.ai_hash=? AND j.status='active' AND m.expires_at>strftime('%Y-%m-%d %H:%M:%f','now') ORDER BY m.evaluated_at DESC,m.id DESC")
            .bind(account).bind(resume).bind(rules_hash).bind(ai_hash).fetch_all(&self.pool).await
    }
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn list(&self, account: &str) -> Result<Vec<MatchRecord>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM matches WHERE account_id=? ORDER BY evaluated_at DESC LIMIT 5000",
        )
        .bind(account)
        .fetch_all(&self.pool)
        .await
    }
    pub async fn find(
        &self,
        account: &str,
        job: &str,
        id: &str,
    ) -> Result<Option<MatchRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM matches WHERE account_id=? AND job_id=? AND id=?")
            .bind(account)
            .bind(job)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }
    pub async fn latest(
        &self,
        account: &str,
        job: &str,
    ) -> Result<Option<MatchRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM matches WHERE account_id=? AND job_id=? ORDER BY evaluated_at DESC,id DESC LIMIT 1")
            .bind(account).bind(job).fetch_optional(&self.pool).await
    }
    pub async fn for_job(&self, account: &str, job: &str) -> Result<Vec<MatchRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM matches WHERE account_id=? AND job_id=? ORDER BY evaluated_at DESC,id DESC LIMIT 1000").bind(account).bind(job).fetch_all(&self.pool).await
    }
    pub async fn cached(&self, c: MatchCache<'_>) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT id FROM matches WHERE job_id=? AND account_id=? AND resume_id=? AND resume_hash=? AND job_hash=? AND rules_hash=? AND ai_hash=? AND expires_at>? AND evaluated_at>? ORDER BY evaluated_at DESC,id DESC LIMIT 1").bind(c.job_id).bind(c.account_id).bind(c.resume_id).bind(c.resume_hash).bind(c.job_hash).bind(c.rules_hash).bind(c.ai_hash).bind(c.now).bind(c.cutoff).fetch_optional(&self.pool).await
    }
    pub async fn insert(conn: &mut DbConnection, m: &MatchRecord) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO matches(id,account_id,job_id,resume_id,resume_hash,job_hash,rules_hash,ai_hash,score,recommendation,result,evaluated_at,expires_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)").bind(&m.id).bind(&m.account_id).bind(&m.job_id).bind(&m.resume_id).bind(&m.resume_hash).bind(&m.job_hash).bind(&m.rules_hash).bind(&m.ai_hash).bind(m.score).bind(&m.recommendation).bind(&m.result).bind(m.evaluated_at).bind(m.expires_at).execute(conn).await?;
        Ok(())
    }
}
