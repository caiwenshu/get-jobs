//! Shared Web/desktop SQLite initialization and transactional upgrades.
use super::{DbPool, begin};
use anyhow::{Context, Result, ensure};

pub async fn initialize(pool: &DbPool) -> Result<()> {
    let mut tx = begin(pool).await?;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *tx)
        .await?;
    ensure!(
        (0..=3).contains(&version),
        "本地数据库版本不受当前应用支持，请使用匹配版本或恢复备份"
    );
    if version == 0 {
        let tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_one(&mut *tx)
        .await?;
        ensure!(
            tables == 0,
            "未标记版本的本地数据库已有表；请先备份，不会覆盖已有数据"
        );
        sqlx::raw_sql(include_str!("../../sql/get_jobs_sqlite.sql"))
            .execute(&mut *tx)
            .await
            .context("初始化本地业务库失败")?;
    }
    // A version marker alone is insufficient if a copied file is incomplete.
    let names: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type='table'")
            .fetch_all(&mut *tx)
            .await?;
    for table in [
        "accounts",
        "boss_configs",
        "boss_keywords",
        "ai_configs",
        "scoring_rules",
        "resumes",
        "resume_profiles",
        "blacklists",
        "jobs",
        "job_snapshots",
        "tasks",
        "events",
        "ai_prompt_versions",
        "ai_score_calls",
        "score_audits",
        "matches",
        "delivery_attempts",
    ] {
        ensure!(
            names.iter().any(|name| name == table),
            "本地数据库缺少业务表 {table}，请恢复完整备份；不能导入 MySQL 升级 SQL"
        );
    }
    if matches!(version, 1 | 2) {
        if version == 2 {
            ensure!(
                names.iter().any(|name| name == "ai_credentials"),
                "本地数据库缺少旧版AI密钥表，请恢复完整备份"
            );
        }
        let cols: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('ai_configs')")
                .fetch_all(&mut *tx)
                .await?;
        ensure!(
            !cols.iter().any(|name| name == "api_key"),
            "旧库版本与AI配置字段不一致，请先核对备份"
        );
        sqlx::query("ALTER TABLE ai_configs ADD COLUMN api_key TEXT DEFAULT NULL")
            .execute(&mut *tx)
            .await
            .context("升级本地AI配置失败；已有数据未修改")?;
        if version == 2 {
            sqlx::query("UPDATE ai_configs SET api_key=(SELECT k.api_key FROM ai_credentials k WHERE k.key_name=ai_configs.api_key_env COLLATE BINARY) WHERE api_key IS NULL").execute(&mut *tx).await?;
        }
        // Keep the legacy table intact, including unreferenced keys. It is no longer read at runtime.
        sqlx::query("PRAGMA user_version=3")
            .execute(&mut *tx)
            .await?;
    }
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('ai_configs')")
            .fetch_all(&mut *tx)
            .await?;
    ensure!(
        columns.iter().any(|name| name == "api_key"),
        "本地AI配置缺少密钥字段，请恢复完整备份"
    );
    tx.commit().await?;
    Ok(())
}
