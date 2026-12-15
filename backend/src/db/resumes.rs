use crate::db::{DbConnection, DbPool};
use crate::model::Resume;

#[derive(Clone)]
pub struct ResumeRepository {
    pool: DbPool,
}
impl ResumeRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn latest(&self, account: &str) -> Result<Option<Resume>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM resumes WHERE account_id=? ORDER BY created_at DESC,id DESC LIMIT 1",
        )
        .bind(account)
        .fetch_optional(&self.pool)
        .await
    }
    pub async fn list(&self, account: &str) -> Result<Vec<Resume>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM resumes WHERE account_id=? ORDER BY created_at DESC LIMIT 30")
            .bind(account)
            .fetch_all(&self.pool)
            .await
    }
    pub async fn find(&self, account: &str, id: &str) -> Result<Resume, sqlx::Error> {
        sqlx::query_as("SELECT * FROM resumes WHERE id=? AND account_id=?")
            .bind(id)
            .bind(account)
            .fetch_one(&self.pool)
            .await
    }
    pub async fn owner(conn: &mut DbConnection, id: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT account_id FROM resumes WHERE id=?")
            .bind(id)
            .fetch_optional(conn)
            .await
    }
    pub async fn insert(conn: &mut DbConnection, r: &Resume) -> Result<(), sqlx::Error> {
        if r.technical_skills.is_empty() && r.skill_practices.is_empty() {
            sqlx::query("INSERT INTO resumes(id,account_id,title,content,content_hash,created_at) VALUES (?,?,?,?,?,?)").bind(&r.id).bind(&r.account_id).bind(&r.title).bind(&r.content).bind(&r.content_hash).bind(r.created_at).execute(conn).await?;
        } else {
            sqlx::query("INSERT INTO resumes(id,account_id,title,content,technical_skills,skill_practices,content_hash,created_at) VALUES (?,?,?,?,?,?,?,?)").bind(&r.id).bind(&r.account_id).bind(&r.title).bind(&r.content).bind(&r.technical_skills).bind(&r.skill_practices).bind(&r.content_hash).bind(r.created_at).execute(conn).await?;
        }
        Ok(())
    }
}
