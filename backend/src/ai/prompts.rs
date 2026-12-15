//! 可变提示词按账户版本化；协议与计分约束由代码固定。
use super::{
    client::SYSTEM_PROMPT,
    types::{PromptSnapshot, PromptVersion},
};
use crate::db::DbPool;
use crate::{
    db::AiAuditRepository,
    model::{AiConfig, hash, id, now},
    service::relations,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

impl PromptSnapshot {
    pub fn builtin() -> Self {
        Self {
            id: None,
            title: "内置评分规则 v1".into(),
            content: SYSTEM_PROMPT.into(),
            content_hash: hash(SYSTEM_PROMPT),
            source: "builtin".into(),
        }
    }
    pub fn cache_hash(&self, config: &AiConfig) -> String {
        crate::model::fingerprint(&(
            &config.base_url,
            &config.model,
            &config.prompt_version,
            super::evidence::system(&self.content),
            super::resume_profile::extractor_hash(config),
            super::core_skills::PROTOCOL,
        ))
    }
}
pub fn default_snapshot() -> Result<PromptSnapshot> {
    let Some(path) = std::env::var_os("AI_MATCH_PROMPT_PATH").filter(|s| !s.is_empty()) else {
        return Ok(PromptSnapshot::builtin());
    };
    let path = std::path::PathBuf::from(path);
    let path = if path.is_absolute() {
        path
    } else {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
    };
    ensure!(
        std::fs::metadata(&path)
            .context("读取AI_MATCH_PROMPT_PATH失败")?
            .len()
            <= 80000,
        "提示词文件不能超过80KB"
    );
    let content = std::fs::read_to_string(path).context("提示词文件须为UTF-8文本")?;
    validate(&content)?;
    Ok(PromptSnapshot {
        id: None,
        title: "部署提示词文件".into(),
        content_hash: hash(&content),
        content,
        source: "file".into(),
    })
}
pub async fn active(pool: &DbPool, account: &str) -> Result<PromptSnapshot> {
    let version = AiAuditRepository::active_prompt(pool, account).await;
    match version {
        Ok(Some(p)) => Ok(PromptSnapshot {
            id: Some(p.id),
            title: p.title,
            content: p.content,
            content_hash: p.content_hash,
            source: "version".into(),
        }),
        Ok(None) => default_snapshot(),
        Err(ref e) if crate::db::missing_table(e) => default_snapshot(),
        Err(e) => Err(e.into()),
    }
}
pub fn validate(content: &str) -> Result<()> {
    ensure!(
        (50..=20000).contains(&content.chars().count()) && content.trim().chars().count() >= 50,
        "评分提示词须为50～20000字"
    );
    Ok(())
}
#[derive(Deserialize)]
pub struct SavePrompt {
    pub account_id: String,
    pub title: String,
    pub content: String,
}
pub async fn save(pool: &DbPool, input: SavePrompt) -> Result<PromptVersion> {
    validate(&input.content)?;
    ensure!(
        (1..=120).contains(&input.title.trim().chars().count()),
        "版本名称须为1～120字"
    );
    let mut tx = crate::db::begin(pool).await?;
    crate::db::AccountRepository::lock(&mut tx, &input.account_id)
        .await?
        .context("账户不存在")?;
    let content = input.content;
    let version = PromptVersion {
        id: id(),
        account_id: input.account_id.clone(),
        title: input.title.trim().into(),
        content_hash: hash(&content),
        content,
        active_key: Some(input.account_id),
        created_at: now(),
    };
    AiAuditRepository::insert_prompt(&mut tx, &version).await?;
    tx.commit().await?;
    Ok(version)
}
pub async fn activate(pool: &DbPool, account: &str, id: &str) -> Result<()> {
    let mut tx = crate::db::begin(pool).await?;
    crate::db::AccountRepository::lock(&mut tx, account)
        .await?
        .context("账户不存在")?;
    relations::account(&mut tx, account).await?;
    ensure!(
        AiAuditRepository::prompt_exists(&mut tx, account, id).await?,
        "提示词版本不存在或不属于当前账户"
    );
    AiAuditRepository::activate_prompt(&mut tx, account, id).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/prompts.rs"]
mod tests;
