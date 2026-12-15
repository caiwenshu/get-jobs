//! 实际交互落库与逐职位人工审计。旧数据缺失的原始交互不做推测补全。
use crate::db::{DbPool};
use super::{prompts, types::*};
use crate::{AppState, db::AiAuditRepository, model::*, service::configuration};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{types::Json};

pub async fn require_schema(pool: &DbPool) -> Result<()> {
    if let Err(error) = AiAuditRepository::require_schema(pool).await {
        if crate::db::missing_table(&error)
        {
            anyhow::bail!("SQLite评分审计结构不完整，请更新程序并恢复完整数据库备份");
        }
        return Err(error.into());
    }
    Ok(())
}
#[derive(Deserialize)]
pub struct AuditQuery {
    pub account_id: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub review_state: String,
    #[serde(default = "first_page")]
    pub page: u32,
}
fn first_page() -> u32 {
    1
}
pub async fn list(state: &AppState, q: AuditQuery) -> Result<Value> {
    configuration::account(&state.pool, &q.account_id).await?;
    require_schema(&state.pool).await?;
    ensure!(
        (1..=5000).contains(&q.page) && q.query.chars().count() <= 200,
        "分页或查询条件不合法"
    );
    ensure!(
        ["", "running", "success", "failed", "cancelled"].contains(&q.outcome.as_str()),
        "评分状态不合法"
    );
    ensure!(
        ["", "pending", "checked"].contains(&q.review_state.as_str()),
        "审计状态不合法"
    );
    let (items, total) = AiAuditRepository::list(
        &state.pool,
        &q.account_id,
        q.query.trim(),
        &q.outcome,
        &q.review_state,
        q.page,
    )
    .await?;
    Ok(json!({"items":items,"total":total,"page":q.page,"page_size":20}))
}
async fn resolve_audit(state: &AppState, account: &str, key: &str) -> Result<ScoreAudit> {
    if let Some(a) = AiAuditRepository::get(&state.pool, account, key).await? {
        return Ok(a);
    }
    let mut audit = ScoreAudit {
        id: id(),
        account_id: account.into(),
        source_key: key.into(),
        call_id: None,
        task_id: None,
        job_id: String::new(),
        resume_id: None,
        match_id: None,
        legacy_event_id: None,
        outcome: "failed".into(),
        score: None,
        error_code: None,
        error_message: None,
        job_snapshot: Json(json!({})),
        result_json: None,
        review_state: "pending".into(),
        reviewed_at: None,
        created_at: now(),
        updated_at: now(),
    };
    if let Some(match_id) = key.strip_prefix("match:") {
        if let Some(a) = AiAuditRepository::by_match(&state.pool, account, match_id).await? {
            return Ok(a);
        }
        let m = AiAuditRepository::legacy_match(&state.pool, account, match_id)
            .await?
            .context("评分不存在或不属于当前账户")?;
        audit.job_id = m.job_id.clone();
        audit.resume_id = Some(m.resume_id.clone());
        audit.match_id = Some(m.id);
        audit.outcome = "success".into();
        audit.score = Some(m.score);
        audit.result_json = Some(m.result);
        audit.created_at = m.evaluated_at;
        audit.updated_at = m.evaluated_at;
        if let Some(snapshot) = state.jobs.snapshot_for(&m.job_id, &m.job_hash).await? {
            audit.job_snapshot = Json(serde_json::to_value(snapshot.0)?);
        } else if let Some(job) = state
            .jobs
            .find(account, &m.job_id)
            .await?
            .filter(|j| j.content_hash == m.job_hash)
        {
            audit.job_snapshot = Json(serde_json::to_value(job)?);
        } else {
            audit.job_snapshot =
                Json(json!({"title":"历史职位","description":null,"snapshot_missing":true}));
        }
    } else if let Some(event_id) = key
        .strip_prefix("event:")
        .and_then(|s| s.parse::<i64>().ok())
    {
        if let Some(a) = AiAuditRepository::by_event(&state.pool, account, event_id).await? {
            return Ok(a);
        }
        let (job, task, detail, moment) =
            AiAuditRepository::legacy_failure(&state.pool, account, event_id)
                .await?
                .context("失败记录不存在或不属于当前账户")?;
        audit.job_id = job.clone();
        audit.task_id = Some(task);
        audit.legacy_event_id = Some(event_id);
        audit.created_at = moment;
        audit.updated_at = moment;
        audit.error_code = detail["code"].as_str().map(str::to_owned);
        audit.error_message = detail["error"].as_str().map(str::to_owned);
        let current = state.jobs.find(account, &job).await?;
        audit.job_snapshot = Json(
            json!({"title":current.as_ref().map(|j|j.title.as_str()).unwrap_or("历史职位"),"company":current.as_ref().map(|j|j.company.as_str()).unwrap_or(""),"description":null,"snapshot_missing":true,"name_is_current":true}),
        );
    } else {
        anyhow::bail!("审计记录不存在或不属于当前账户");
    }
    Ok(audit)
}
pub async fn detail(state: &AppState, account: &str, key: &str) -> Result<Value> {
    configuration::account(&state.pool, account).await?;
    require_schema(&state.pool).await?;
    let mut audit = resolve_audit(state, account, key).await?;
    audit.review_state =
        if ["checked", "accepted", "needs_adjustment"].contains(&audit.review_state.as_str()) {
            "checked"
        } else {
            "pending"
        }
        .into();
    if audit.review_state == "pending" {
        audit.reviewed_at = None;
    }
    let call = if let Some(id) = &audit.call_id {
        AiAuditRepository::call(&state.pool, account, id).await?
    } else {
        None
    };
    let resume = if let Some(id) = &audit.resume_id {
        Some(state.resumes.find(account, id).await?)
    } else {
        None
    };
    Ok(json!({"audit":audit,"call":call,"resume":resume,"historical_io_missing":call.is_none()}))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewInput {
    pub account_id: String,
    pub reviewed: bool,
}
pub async fn review(state: &AppState, key: &str, input: ReviewInput) -> Result<Value> {
    let mut a = resolve_audit(state, &input.account_id, key).await?;
    let mut tx = crate::db::begin(&state.pool).await?;
    crate::db::AccountRepository::lock(&mut tx, &input.account_id)
        .await?
        .context("账户不存在")?;
    let exists = AiAuditRepository::exists(&mut tx, &input.account_id, &a.source_key).await?;
    if !exists {
        ensure!(
            a.call_id.is_none() && AiAuditRepository::legacy_source_exists(&mut tx, &a).await?,
            "原评分记录已被清空，请刷新审计列表"
        );
        AiAuditRepository::insert_audit(&mut tx, &a).await?;
    }
    a.review_state = if input.reviewed { "checked" } else { "pending" }.into();
    a.reviewed_at = input.reviewed.then(now);
    a.updated_at = now();
    AiAuditRepository::review(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(
        json!({"saved":true,"source_key":a.source_key,"review_state":a.review_state,"reviewed_at":a.reviewed_at}),
    )
}
pub async fn prompt_list(state: &AppState, account: &str) -> Result<Value> {
    configuration::account(&state.pool, account).await?;
    require_schema(&state.pool).await?;
    Ok(
        json!({"active":prompts::active(&state.pool,account).await?,"default":prompts::default_snapshot()?,"versions":AiAuditRepository::prompts(&state.pool,account).await?,"evidence_protocol":super::evidence::INSTRUCTIONS,"profile_instructions":super::resume_profile::WIRE_INSTRUCTIONS}),
    )
}
pub async fn finish_task(pool: &DbPool, account: &str, task: &str, state: &str) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    AiAuditRepository::pending_task(&mut tx, account, task, state).await?;
    tx.commit().await?;
    Ok(())
}
