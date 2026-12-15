//! A single SQLite storage implementation for Web and desktop.
use sqlx::{
    ConnectOptions,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous},
};
pub use sqlx::{
    Sqlite as Database, SqliteConnection as DbConnection, SqlitePool as DbPool,
    sqlite::SqlitePoolOptions as DbPoolOptions,
};
use std::str::FromStr;

pub async fn begin(pool: &DbPool) -> Result<sqlx::Transaction<'static, Database>, sqlx::Error> {
    pool.begin_with("BEGIN IMMEDIATE").await
}
pub fn missing_table(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("1") && db.message().starts_with("no such table:"))
}
pub fn signed(value: u64) -> Result<i64, sqlx::Error> {
    i64::try_from(value)
        .map_err(|_| sqlx::Error::Protocol("integer exceeds local storage range".into()))
}
pub fn optional_signed(value: Option<u64>) -> Result<Option<i64>, sqlx::Error> {
    value.map(signed).transpose()
}

pub async fn connect(settings: &crate::config::Settings) -> anyhow::Result<DbPool> {
    anyhow::ensure!(
        settings.database_url.starts_with("sqlite:"),
        "当前版本仅支持SQLite；请先保留旧库并导入历史，再将DATABASE_URL改为sqlite地址"
    );
    let mut config = SqliteConnectOptions::from_str(&settings.database_url)?
        .create_if_missing(true)
        .foreign_keys(false)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full)
        .busy_timeout(std::time::Duration::from_secs(10))
        .disable_statement_logging();
    let file = config.get_filename().to_path_buf();
    if file.to_str() != Some(":memory:") {
        let file = if file.is_absolute() {
            file
        } else {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)
        };
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !file.exists() {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options.open(&file)?;
        }
        config = config.filename(file);
    }
    let pool = DbPoolOptions::new()
        .max_connections(settings.database_max_connections)
        .acquire_timeout(settings.database_acquire_timeout)
        .connect_with(config)
        .await?;
    if let Err(error) = super::sqlite::initialize(&pool).await {
        pool.close().await;
        return Err(error);
    }
    Ok(pool)
}
