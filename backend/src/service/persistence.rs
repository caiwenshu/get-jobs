//! 跨表事务编排；SQL集中在对应Repository中。
use crate::db::{DbPool};
use super::relations;
use crate::{db::*, model::*};
use anyhow::Result;
use serde_json::{Value, json};


pub async fn event(
    pool: &DbPool,
    task: &Task,
    job_id: Option<&str>,
    kind: &str,
    detail: Value,
) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    relations::task(&mut tx, task).await?;
    if let Some(job_id) = job_id {
        relations::job(&mut tx, &task.account_id, job_id).await?;
    }
    EventRepository::insert(&mut tx, task, job_id, kind, detail).await?;
    tx.commit().await?;
    Ok(())
}
pub async fn save_job(pool: &DbPool, task: &Task, input: &JobInput) -> Result<(String, bool)> {
    input.validate()?;
    let hash = input.content_hash();
    let mut tx = crate::db::begin(pool).await?;
    relations::task(&mut tx, task).await?;
    let existing =
        JobRepository::find_id(&mut tx, &task.account_id, &input.platform_job_id).await?;
    let fresh = existing.is_none();
    let job_id = existing.unwrap_or_else(id);
    let moment = now();
    JobRepository::upsert(&mut tx, &job_id, &task.account_id, input, &hash, moment).await?;
    JobRepository::snapshot(&mut tx, &job_id, input, &hash, moment).await?;
    EventRepository::insert(&mut tx, task, Some(&job_id), "viewed", json!({"new":fresh})).await?;
    tx.commit().await?;
    Ok((job_id, fresh))
}
pub async fn save_resume(pool: &DbPool, resume: &Resume) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    relations::account(&mut tx, &resume.account_id).await?;
    ResumeRepository::insert(&mut tx, resume).await?;
    tx.commit().await?;
    Ok(())
}
pub async fn save_profile(pool: &DbPool, profile: &ResumeProfileRecord) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    relations::resume(&mut tx, &profile.account_id, &profile.resume_id).await?;
    ResumeProfileRepository::insert(&mut tx, profile).await?;
    tx.commit().await?;
    Ok(())
}
pub async fn save_blacklist(pool: &DbPool, blacklist: &Blacklist) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    relations::account(&mut tx, &blacklist.account_id).await?;
    BlacklistRepository::save(&mut tx, blacklist).await?;
    tx.commit().await?;
    Ok(())
}
pub async fn save_match(pool: &DbPool, task: &Task, m: &MatchRecord) -> Result<()> {
    save_match_inner(pool, task, m, None).await
}
pub async fn save_match_audited(
    pool: &DbPool,
    task: &Task,
    m: &MatchRecord,
    a: &crate::ai::types::ScoreAudit,
) -> Result<()> {
    anyhow::ensure!(
        a.account_id == m.account_id
            && a.job_id == m.job_id
            && a.match_id.as_deref() == Some(&m.id),
        "审计与评分归属不一致"
    );
    save_match_inner(pool, task, m, Some(a)).await
}
async fn save_match_inner(
    pool: &DbPool,
    task: &Task,
    m: &MatchRecord,
    audit: Option<&crate::ai::types::ScoreAudit>,
) -> Result<()> {
    anyhow::ensure!(m.account_id == task.account_id, "评分记录与任务账户不一致");
    let mut tx = crate::db::begin(pool).await?;
    relations::task(&mut tx, task).await?;
    relations::job(&mut tx, &m.account_id, &m.job_id).await?;
    relations::resume(&mut tx, &m.account_id, &m.resume_id).await?;
    MatchRepository::insert(&mut tx, m).await?;
    if let Some(a) = audit {
        AiAuditRepository::outcome(&mut tx, a).await?;
    }
    EventRepository::insert(
        &mut tx,
        task,
        Some(&m.job_id),
        "scored",
        json!({"score":m.score,"match_id":m.id,"audit_key":audit.map(|a|a.source_key.as_str())}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
pub async fn save_audit_failure(
    pool: &DbPool,
    task: &Task,
    a: &crate::ai::types::ScoreAudit,
    detail: Value,
) -> Result<()> {
    anyhow::ensure!(a.account_id == task.account_id, "审计与任务归属不一致");
    let mut tx = crate::db::begin(pool).await?;
    relations::task(&mut tx, task).await?;
    relations::job(&mut tx, &a.account_id, &a.job_id).await?;
    AiAuditRepository::outcome(&mut tx, a).await?;
    EventRepository::insert(&mut tx, task, Some(&a.job_id), "score_failed", detail).await?;
    tx.commit().await?;
    Ok(())
}
