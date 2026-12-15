//! 审计、实际交互和不可变提示词版本的SQL；不包含模型调用。
use crate::ai::types::*;
use crate::db::{DbConnection, DbPool};
use serde::Serialize;
use serde_json::Value;
use sqlx::types::Json;

pub struct AiAuditRepository;
#[derive(Serialize, sqlx::FromRow)]
pub struct AuditListRow {
    pub source_key: String,
    pub job_id: String,
    pub job_title: String,
    pub company: String,
    pub outcome: String,
    pub score: Option<f64>,
    pub review_state: String,
    pub model: Option<String>,
    pub prompt_name: Option<String>,
    pub call_id: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub legacy: i32,
}
impl AiAuditRepository {
    pub async fn require_schema(pool: &DbPool) -> Result<(), sqlx::Error> {
        for sql in [
            "SELECT id FROM ai_score_calls LIMIT 0",
            "SELECT id FROM score_audits LIMIT 0",
            "SELECT id FROM ai_prompt_versions LIMIT 0",
        ] {
            sqlx::query(sql).execute(pool).await?;
        }
        Ok(())
    }
    pub async fn active_prompt(
        pool: &DbPool,
        account: &str,
    ) -> Result<Option<PromptVersion>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ai_prompt_versions WHERE account_id=? AND active_key=?")
            .bind(account)
            .bind(account)
            .fetch_optional(pool)
            .await
    }
    pub async fn prompts(pool: &DbPool, account: &str) -> Result<Vec<PromptVersion>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ai_prompt_versions WHERE account_id=? ORDER BY created_at DESC,id DESC LIMIT 50").bind(account).fetch_all(pool).await
    }
    pub async fn insert_prompt(
        conn: &mut DbConnection,
        p: &PromptVersion,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ai_prompt_versions SET active_key=NULL WHERE account_id=?")
            .bind(&p.account_id)
            .execute(&mut *conn)
            .await?;
        sqlx::query("INSERT INTO ai_prompt_versions(id,account_id,title,content,content_hash,active_key,created_at) VALUES (?,?,?,?,?,?,?)").bind(&p.id).bind(&p.account_id).bind(&p.title).bind(&p.content).bind(&p.content_hash).bind(&p.active_key).bind(p.created_at).execute(conn).await?;
        Ok(())
    }
    pub async fn activate_prompt(
        conn: &mut DbConnection,
        account: &str,
        id: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ai_prompt_versions SET active_key=NULL WHERE account_id=?")
            .bind(account)
            .execute(&mut *conn)
            .await?;
        sqlx::query("UPDATE ai_prompt_versions SET active_key=? WHERE account_id=? AND id=?")
            .bind(account)
            .bind(account)
            .bind(id)
            .execute(conn)
            .await?;
        Ok(())
    }
    pub async fn prompt_exists(
        conn: &mut DbConnection,
        account: &str,
        id: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM ai_prompt_versions WHERE account_id=? AND id=?)",
        )
        .bind(account)
        .bind(id)
        .fetch_one(conn)
        .await
    }
    pub async fn insert_call(conn: &mut DbConnection, c: &Call) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO ai_score_calls(id,account_id,task_id,batch_no,resume_id,profile_id,prompt_id,prompt_hash,prompt_name,prompt_content,model,endpoint,timeout_seconds,state,request_json,rules_json,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&c.id).bind(&c.account_id).bind(&c.task_id).bind(c.batch_no).bind(&c.resume_id).bind(&c.profile_id).bind(&c.prompt_id).bind(&c.prompt_hash).bind(&c.prompt_name).bind(&c.prompt_content).bind(&c.model).bind(&c.endpoint).bind(c.timeout_seconds).bind(&c.state).bind(&c.request_json).bind(&c.rules_json).bind(c.created_at).bind(c.updated_at).execute(conn).await?;
        Ok(())
    }
    pub async fn finish_call(pool: &DbPool, c: &Call) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ai_score_calls SET state=?,response_json=?,error_code=?,error_message=?,input_tokens=?,output_tokens=?,cached_input_tokens=?,elapsed_ms=?,updated_at=? WHERE id=? AND account_id=? AND task_id=?")
        .bind(&c.state).bind(&c.response_json).bind(&c.error_code).bind(&c.error_message).bind(crate::db::optional_signed(c.input_tokens)?).bind(crate::db::optional_signed(c.output_tokens)?).bind(crate::db::optional_signed(c.cached_input_tokens)?).bind(crate::db::optional_signed(c.elapsed_ms)?).bind(c.updated_at).bind(&c.id).bind(&c.account_id).bind(&c.task_id).execute(pool).await?;
        Ok(())
    }
    pub async fn call(pool: &DbPool, account: &str, id: &str) -> Result<Option<Call>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ai_score_calls WHERE account_id=? AND id=?")
            .bind(account)
            .bind(id)
            .fetch_optional(pool)
            .await
    }
    pub async fn get(
        pool: &DbPool,
        account: &str,
        key: &str,
    ) -> Result<Option<ScoreAudit>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM score_audits WHERE account_id=? AND source_key=?")
            .bind(account)
            .bind(key)
            .fetch_optional(pool)
            .await
    }
    pub async fn insert_audit(conn: &mut DbConnection, a: &ScoreAudit) -> Result<(), sqlx::Error> {
        // Legacy columns stay only for compatibility with existing installations, never for grading.
        sqlx::query("INSERT INTO score_audits(id,account_id,source_key,call_id,task_id,job_id,resume_id,match_id,legacy_event_id,outcome,score,error_code,error_message,job_snapshot,result_json,review_state,expected_score,review_note,reviewed_at,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,NULL,'',?,?,?)")
        .bind(&a.id).bind(&a.account_id).bind(&a.source_key).bind(&a.call_id).bind(&a.task_id).bind(&a.job_id).bind(&a.resume_id).bind(&a.match_id).bind(a.legacy_event_id).bind(&a.outcome).bind(a.score).bind(&a.error_code).bind(&a.error_message).bind(&a.job_snapshot).bind(&a.result_json).bind(&a.review_state).bind(a.reviewed_at).bind(a.created_at).bind(a.updated_at).execute(conn).await?;
        Ok(())
    }
    pub async fn outcome(conn: &mut DbConnection, a: &ScoreAudit) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE score_audits SET outcome=?,match_id=?,score=?,error_code=?,error_message=?,result_json=?,updated_at=? WHERE account_id=? AND id=?")
        .bind(&a.outcome).bind(&a.match_id).bind(a.score).bind(&a.error_code).bind(&a.error_message).bind(&a.result_json).bind(a.updated_at).bind(&a.account_id).bind(&a.id).execute(conn).await?;
        Ok(())
    }
    pub async fn review(conn: &mut DbConnection, a: &ScoreAudit) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE score_audits SET review_state=?,reviewed_at=?,updated_at=? WHERE account_id=? AND source_key=?")
        .bind(&a.review_state).bind(a.reviewed_at).bind(a.updated_at).bind(&a.account_id).bind(&a.source_key).execute(conn).await?;
        Ok(())
    }
    pub async fn pending_task(
        conn: &mut DbConnection,
        account: &str,
        task: &str,
        state: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ai_score_calls SET state=?,error_code='TASK_INTERRUPTED',error_message='任务停止或中断，未得到完整评分结果',updated_at=strftime('%Y-%m-%d %H:%M:%f','now') WHERE account_id=? AND task_id=? AND state='running'").bind(state).bind(account).bind(task).execute(&mut *conn).await?;
        sqlx::query("UPDATE score_audits SET outcome=?,error_code='TASK_INTERRUPTED',error_message='任务停止或中断，未得到完整评分结果',updated_at=strftime('%Y-%m-%d %H:%M:%f','now') WHERE account_id=? AND task_id=? AND outcome='running'").bind(if state=="cancelled"{"cancelled"}else{"failed"}).bind(account).bind(task).execute(conn).await?;
        Ok(())
    }
    pub async fn by_match(
        pool: &DbPool,
        account: &str,
        id: &str,
    ) -> Result<Option<ScoreAudit>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM score_audits WHERE account_id=? AND match_id=? LIMIT 1")
            .bind(account)
            .bind(id)
            .fetch_optional(pool)
            .await
    }
    pub async fn by_event(
        pool: &DbPool,
        account: &str,
        event: i64,
    ) -> Result<Option<ScoreAudit>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM score_audits WHERE account_id=? AND legacy_event_id=? LIMIT 1",
        )
        .bind(account)
        .bind(event)
        .fetch_optional(pool)
        .await
    }
    pub async fn legacy_match(
        pool: &DbPool,
        account: &str,
        id: &str,
    ) -> Result<Option<crate::model::MatchRecord>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM matches WHERE account_id=? AND id=?")
            .bind(account)
            .bind(id)
            .fetch_optional(pool)
            .await
    }
    pub async fn exists(
        conn: &mut DbConnection,
        account: &str,
        key: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM score_audits WHERE account_id=? AND source_key=?)",
        )
        .bind(account)
        .bind(key)
        .fetch_one(conn)
        .await
    }
    pub async fn legacy_source_exists(
        conn: &mut DbConnection,
        a: &ScoreAudit,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM matches WHERE account_id=? AND id=? AND job_id=?) OR EXISTS(SELECT 1 FROM events WHERE account_id=? AND id=? AND kind='score_failed' AND job_id=?)")
        .bind(&a.account_id).bind(&a.match_id).bind(&a.job_id).bind(&a.account_id).bind(a.legacy_event_id).bind(&a.job_id).fetch_one(conn).await
    }
    pub async fn legacy_failure(
        pool: &DbPool,
        account: &str,
        event: i64,
    ) -> Result<Option<(String, String, Json<Value>, chrono::NaiveDateTime)>, sqlx::Error> {
        sqlx::query_as("SELECT job_id,task_id,detail,created_at FROM events WHERE account_id=? AND id=? AND kind='score_failed' AND job_id IS NOT NULL").bind(account).bind(event).fetch_optional(pool).await
    }
}

const SOURCES: &str = "SELECT a.account_id,a.source_key,a.job_id,COALESCE(JSON_EXTRACT(a.job_snapshot,'$.title'),'历史职位') AS job_title,COALESCE(JSON_EXTRACT(a.job_snapshot,'$.company'),'') AS company,a.outcome,a.score,CASE WHEN a.review_state IN ('checked','accepted','needs_adjustment') THEN 'checked' ELSE 'pending' END AS review_state,c.model,c.prompt_name,a.call_id,a.created_at,0 AS legacy\nFROM score_audits a LEFT JOIN ai_score_calls c ON c.id=a.call_id AND c.account_id=a.account_id\nUNION ALL SELECT m.account_id,('match:' || m.id),m.job_id,COALESCE(JSON_EXTRACT(s.payload,'$.title'),j.title,'历史职位'),COALESCE(JSON_EXTRACT(s.payload,'$.company'),j.company,''),'success',m.score,'pending',NULL,NULL,NULL,m.evaluated_at,1\nFROM matches m LEFT JOIN jobs j ON j.id=m.job_id AND j.account_id=m.account_id LEFT JOIN job_snapshots s ON s.job_id=m.job_id AND s.content_hash=m.job_hash\nWHERE NOT EXISTS(SELECT 1 FROM score_audits a WHERE a.account_id=m.account_id AND a.match_id=m.id)\nUNION ALL SELECT e.account_id,('event:' || e.id),e.job_id,COALESCE(j.title,'历史职位'),COALESCE(j.company,''),'failed',NULL,'pending',NULL,NULL,NULL,e.created_at,1\nFROM events e LEFT JOIN jobs j ON j.id=e.job_id AND j.account_id=e.account_id\nWHERE e.kind='score_failed' AND e.job_id IS NOT NULL AND JSON_EXTRACT(e.detail,'$.audit_id') IS NULL AND NOT EXISTS(SELECT 1 FROM score_audits a WHERE a.account_id=e.account_id AND a.legacy_event_id=e.id)";

fn filtered<'a>(
    account: &'a str,
    query: &'a str,
    outcome: &'a str,
    review: &'a str,
    count: bool,
) -> sqlx::QueryBuilder<'a, crate::db::Database> {
    let mut sql = sqlx::QueryBuilder::new(if count {
        "SELECT COUNT(*) FROM ("
    } else {
        "SELECT source_key,job_id,job_title,company,outcome,score,review_state,model,prompt_name,call_id,created_at,legacy FROM ("
    });
    sql.push(SOURCES)
        .push(") audit WHERE account_id=")
        .push_bind(account);
    if !query.is_empty() {
        sql.push(" AND (job_title LIKE ")
            .push_bind(format!("%{query}%"))
            .push(" OR company LIKE ")
            .push_bind(format!("%{query}%"))
            .push(")");
    }
    if !outcome.is_empty() {
        sql.push(" AND outcome=").push_bind(outcome);
    }
    if !review.is_empty() {
        sql.push(" AND review_state=").push_bind(review);
    }
    sql
}
impl AiAuditRepository {
    pub async fn list(
        pool: &DbPool,
        account: &str,
        query: &str,
        outcome: &str,
        review: &str,
        page: u32,
    ) -> Result<(Vec<AuditListRow>, i64), sqlx::Error> {
        let total = filtered(account, query, outcome, review, true)
            .build_query_scalar::<i64>()
            .fetch_one(pool)
            .await?;
        let mut sql = filtered(account, query, outcome, review, false);
        sql.push(" ORDER BY created_at DESC,source_key DESC LIMIT 20 OFFSET ")
            .push_bind(i64::from(page - 1) * 20);
        let rows = sql.build_query_as::<AuditListRow>().fetch_all(pool).await?;
        Ok((rows, total))
    }
}
