//! AI credentials live on the same row as the connection configuration.
use crate::{db::DbPool, model::AiConfig};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(transparent)]
pub struct SecretInput(pub String);
impl std::fmt::Debug for SecretInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}
pub fn validate_key(key: &str) -> Result<()> {
    ensure!(
        (1..=8192).contains(&key.len())
            && !key.trim().is_empty()
            && !key.chars().any(char::is_control),
        "请输入有效 API Key"
    );
    Ok(())
}
#[derive(Clone)]
pub struct Store {
    pool: DbPool,
}
impl Store {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn read(&self, config: &AiConfig) -> Result<String> {
        let config_id = if let Some(id) = &config.id {
            id.clone()
        } else {
            // Old task snapshots carry no row ID. Never guess between account scopes.
            let ids: Vec<String> = sqlx::query_scalar(
                "SELECT id FROM ai_configs WHERE base_url=? AND model=? AND api_key_env=? LIMIT 2",
            )
            .bind(&config.base_url)
            .bind(&config.model)
            .bind(&config.api_key_env)
            .fetch_all(&self.pool)
            .await?;
            ensure!(ids.len() == 1, "AI配置已变化，请保存配置并重新开启任务");
            ids[0].clone()
        };
        let key: Option<String> = sqlx::query_scalar("SELECT api_key FROM ai_configs WHERE id=?")
            .bind(config_id)
            .fetch_optional(&self.pool)
            .await?
            .flatten();
        let key = key.context("请在 AI 配置中填写 API Key 并保存")?;
        validate_key(&key)?;
        Ok(key.trim().into())
    }
}
