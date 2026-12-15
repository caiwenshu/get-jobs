use crate::db::{DbConnection, DbPool};
use crate::model::ResumeProfileRecord;

#[derive(Clone)]
pub struct ResumeProfileRepository {
    pool: DbPool,
}
impl ResumeProfileRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn cached(
        &self,
        account: &str,
        resume: &str,
        resume_hash: &str,
        extractor_hash: &str,
    ) -> Result<Option<ResumeProfileRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM resume_profiles WHERE account_id=? AND resume_id=? AND resume_hash=? AND extractor_hash=? LIMIT 1").bind(account).bind(resume).bind(resume_hash).bind(extractor_hash).fetch_optional(&self.pool).await
    }
    pub async fn latest_for_resume(
        &self,
        account: &str,
        resume: &str,
        resume_hash: &str,
    ) -> Result<Option<ResumeProfileRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM resume_profiles WHERE account_id=? AND resume_id=? AND resume_hash=? ORDER BY created_at DESC,id DESC LIMIT 1")
            .bind(account).bind(resume).bind(resume_hash).fetch_optional(&self.pool).await
    }
    pub async fn insert(
        conn: &mut DbConnection,
        r: &ResumeProfileRecord,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO resume_profiles(id,account_id,resume_id,resume_hash,extractor_hash,data,source_chars,profile_chars,input_tokens,output_tokens,created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)").bind(&r.id).bind(&r.account_id).bind(&r.resume_id).bind(&r.resume_hash).bind(&r.extractor_hash).bind(&r.data).bind(r.source_chars).bind(r.profile_chars).bind(crate::db::optional_signed(r.input_tokens)?).bind(crate::db::optional_signed(r.output_tokens)?).bind(r.created_at).execute(conn).await?;
        Ok(())
    }
    pub async fn same_body(
        &self,
        account: &str,
        content: &str,
        extractor: &str,
    ) -> Result<Option<ResumeProfileRecord>, sqlx::Error> {
        sqlx::query_as("SELECT p.* FROM resume_profiles p JOIN resumes r ON r.id=p.resume_id AND r.account_id=p.account_id AND r.content_hash=p.resume_hash WHERE p.account_id=? AND CAST(r.content AS BLOB)=CAST(? AS BLOB) AND p.extractor_hash=? ORDER BY p.created_at DESC LIMIT 1")
            .bind(account).bind(content).bind(extractor).fetch_optional(&self.pool).await
    }
}
