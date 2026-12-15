use crate::db::{DbPool, DbConnection};
use super::relations;
use crate::{
    db::{AccountRepository, ConfigRepository},
    model::*,
};
use anyhow::{Context, Result};


pub async fn global_ai(pool: &DbPool) -> Result<AiConfig> {
    Ok(ConfigRepository::new(pool.clone())
        .ai("global")
        .await?
        .unwrap_or_default())
}
pub async fn global_rules(pool: &DbPool) -> Result<Rules> {
    Ok(ConfigRepository::new(pool.clone())
        .rules("global")
        .await?
        .unwrap_or_default())
}
pub async fn save_ai(
    conn: &mut DbConnection,
    account_id: Option<&str>,
    ai: &AiConfig,
) -> Result<()> {
    ai.validate()?;
    if let Some(account_id) = account_id {
        relations::account(conn, account_id).await?;
    }
    ConfigRepository::save_ai(conn, account_id, ai).await?;
    Ok(())
}
pub async fn save_rules(
    conn: &mut DbConnection,
    account_id: Option<&str>,
    rules: &Rules,
) -> Result<()> {
    rules.validate()?;
    if let Some(account_id) = account_id {
        relations::account(conn, account_id).await?;
    }
    ConfigRepository::save_rules(conn, account_id, rules).await?;
    Ok(())
}
pub async fn account(pool: &DbPool, id: &str) -> Result<Account> {
    let accounts = AccountRepository::new(pool.clone());
    let configs = ConfigRepository::new(pool.clone());
    let row = accounts.find(id).await?.context("账户不存在")?;
    let c = accounts.boss(id).await?;
    Ok(Account {
        id: row.id,
        name: row.name,
        created_at: row.created_at,
        config: BossConfig {
            keywords: accounts.keywords(id).await?,
            city_code: c.city_code,
            salary_min_yuan: c.salary_min_yuan,
            salary_max_yuan: c.salary_max_yuan,
            max_jobs: c.max_jobs as usize,
            max_scrolls: c.max_scrolls as usize,
            delay_min_seconds: c.delay_min_seconds,
            delay_max_seconds: c.delay_max_seconds,
            max_run_minutes: c.max_run_minutes,
            daily_delivery_limit: c.daily_delivery_limit,
            ai_override: configs.ai(id).await?,
            rules_override: configs.rules(id).await?,
        },
    })
}
pub async fn accounts(pool: &DbPool) -> Result<Vec<Account>> {
    let rows = AccountRepository::new(pool.clone()).list().await?;
    let mut accounts = Vec::with_capacity(rows.len());
    for row in rows {
        accounts.push(account(pool, &row.id).await?);
    }
    Ok(accounts)
}
pub async fn save_account(pool: &DbPool, a: &Account, create: bool) -> Result<()> {
    a.config.validate()?;
    let mut tx = crate::db::begin(pool).await?;
    if create {
        AccountRepository::insert(&mut tx, a).await?;
    } else {
        relations::account(&mut tx, &a.id).await?;
        AccountRepository::rename(&mut tx, a).await?;
    }
    AccountRepository::save_boss(&mut tx, &a.id, &a.config).await?;
    if let Some(ai) = &a.config.ai_override {
        save_ai(&mut tx, Some(&a.id), ai).await?;
    } else {
        ConfigRepository::remove_ai(&mut tx, &a.id).await?;
    }
    if let Some(rules) = &a.config.rules_override {
        save_rules(&mut tx, Some(&a.id), rules).await?;
    } else {
        ConfigRepository::remove_rules(&mut tx, &a.id).await?;
    }
    tx.commit().await?;
    Ok(())
}
