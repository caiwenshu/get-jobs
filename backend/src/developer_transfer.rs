//! Explicit developer-only copies. No source writes, no personal seed in desktop releases.
use anyhow::{Context, Result, bail, ensure};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{ConnectOptions, Connection, MySqlConnection, Row, Sqlite, SqlitePool, types::Json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

pub const TABLES: &[&str] = &[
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
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TableDigest {
    pub table: String,
    pub rows: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub created_at: String,
    pub file_sha256: String,
    pub event_next_id: i64,
    pub tables: Vec<TableDigest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials_sha256: Option<String>,
}
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Integer,
    Real,
}
struct Column {
    name: String,
    kind: Kind,
    pk: i64,
}

fn quote(name: &str) -> Result<String> {
    ensure!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "非法数据库标识"
    );
    Ok(format!("`{name}`"))
}
pub fn manifest_path(path: &Path) -> PathBuf {
    path.with_extension("manifest.json")
}
fn private_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .context("私人文件已存在或无法创建，不会覆盖")
}
fn private_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
fn file_hash(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
async fn local_pool(path: &Path, read_only: bool) -> Result<SqlitePool> {
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .read_only(read_only)
        .foreign_keys(false)
        .busy_timeout(std::time::Duration::from_secs(10))
        .disable_statement_logging();
    Ok(sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?)
}
async fn columns(pool: &SqlitePool, table: &str) -> Result<Vec<Column>> {
    let mut result = Vec::new();
    for row in sqlx::query(&format!("PRAGMA table_xinfo({})", quote(table)?))
        .fetch_all(pool)
        .await?
    {
        if row.try_get::<i64, _>("hidden")? != 0 {
            continue;
        }
        let name: String = row.try_get("name")?;
        if table == "ai_configs" && name == "api_key" {
            continue;
        }
        quote(&name)?;
        let kind = match row
            .try_get::<String, _>("type")?
            .to_ascii_uppercase()
            .as_str()
        {
            "TEXT" => Kind::Text,
            "INTEGER" | "BOOLEAN" => Kind::Integer,
            "REAL" => Kind::Real,
            _ => bail!("不支持的本地字段类型：{table}.{name}"),
        };
        result.push(Column {
            name,
            kind,
            pk: row.try_get("pk")?,
        });
    }
    ensure!(!result.is_empty(), "缺少业务表：{table}");
    Ok(result)
}
fn order(cols: &[Column], mysql: bool) -> Result<String> {
    let mut pk: Vec<_> = cols.iter().filter(|c| c.pk > 0).collect();
    pk.sort_by_key(|c| c.pk);
    ensure!(!pk.is_empty(), "迁移表必须有主键");
    Ok(pk
        .into_iter()
        .map(|c| {
            let name = quote(&c.name).expect("validated column");
            match (c.kind, mysql) {
                (Kind::Text, true) => format!("BINARY {name}"),
                (Kind::Text, false) => format!("CAST({name} AS BLOB)"),
                _ => name,
            }
        })
        .collect::<Vec<_>>()
        .join(","))
}
fn normalize(value: &Value, col: &Column) -> Result<Value> {
    if value.is_null() {
        return Ok(Value::Null);
    }
    let invalid = || anyhow::anyhow!("字段类型不匹配：{}，未记录字段内容", col.name);
    Ok(match col.kind {
        Kind::Text => Value::String(value.as_str().ok_or_else(invalid)?.into()),
        Kind::Integer => Value::from(if let Some(b) = value.as_bool() {
            i64::from(b)
        } else {
            value.as_i64().ok_or_else(invalid)?
        }),
        Kind::Real => Value::from(
            value
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(invalid)?,
        ),
    })
}
fn digest_row(hash: &mut Sha256, values: &[Value]) -> Result<()> {
    let bytes = serde_json::to_vec(values)?;
    hash.update((bytes.len() as u64).to_be_bytes());
    hash.update(bytes);
    Ok(())
}
async fn sqlite_digest(pool: &SqlitePool, table: &str, cols: &[Column]) -> Result<TableDigest> {
    let select = cols
        .iter()
        .map(|c| quote(&c.name))
        .collect::<Result<Vec<_>>>()?
        .join(",");
    let sql = format!(
        "SELECT {select} FROM {} ORDER BY {}",
        quote(table)?,
        order(cols, false)?
    );
    let mut stream = sqlx::query(&sql).fetch(pool);
    let mut hash = Sha256::new();
    let mut count = 0;
    while let Some(row) = stream.try_next().await? {
        let mut values = Vec::new();
        for col in cols {
            values.push(
                match col.kind {
                    Kind::Text => row
                        .try_get::<Option<String>, _>(col.name.as_str())?
                        .map(Value::from),
                    Kind::Integer => row
                        .try_get::<Option<i64>, _>(col.name.as_str())?
                        .map(Value::from),
                    Kind::Real => row
                        .try_get::<Option<f64>, _>(col.name.as_str())?
                        .map(Value::from),
                }
                .unwrap_or(Value::Null),
            );
        }
        digest_row(&mut hash, &values)?;
        count += 1;
    }
    Ok(TableDigest {
        table: table.into(),
        rows: count,
        sha256: format!("{:x}", hash.finalize()),
    })
}
async fn source_query(conn: &mut MySqlConnection, table: &str, cols: &[Column]) -> Result<String> {
    let engine:Option<String>=sqlx::query_scalar("SELECT CAST(ENGINE AS CHAR CHARACTER SET utf8mb4) FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=?").bind(table).fetch_optional(&mut *conn).await?.flatten();
    ensure!(
        engine.as_deref() == Some("InnoDB"),
        "源表缺失或不支持一致快照：{table}"
    );
    // MySQL may report DATA_TYPE as a binary metadata BLOB; cast metadata explicitly.
    let metadata:Vec<(String,String,String)>=sqlx::query_as("SELECT CAST(COLUMN_NAME AS CHAR CHARACTER SET utf8mb4),CAST(DATA_TYPE AS CHAR CHARACTER SET utf8mb4),CAST(EXTRA AS CHAR CHARACTER SET utf8mb4) FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=? ORDER BY ORDINAL_POSITION").bind(table).fetch_all(&mut *conn).await?;
    let real: Vec<_> = metadata
        .iter()
        .filter(|r| {
            let extra = r.2.to_ascii_uppercase();
            !(extra.contains("STORED GENERATED")
                || extra.contains("VIRTUAL GENERATED")
                || table == "ai_configs" && r.0 == "api_key")
        })
        .collect();
    ensure!(
        real.len() == cols.len(),
        "源库与本地表字段不一致：{table}，不会静默丢弃字段"
    );
    let mut fields = Vec::new();
    for col in cols {
        let row = real
            .iter()
            .find(|r| r.0 == col.name)
            .with_context(|| format!("源库缺少字段 {table}.{}", col.name))?;
        let quoted = quote(&col.name)?;
        let expression = match row.1.as_str() {
            "datetime" | "timestamp" => format!("DATE_FORMAT({quoted},'%Y-%m-%d %H:%i:%s.%f')"),
            "date" => format!("DATE_FORMAT({quoted},'%Y-%m-%d')"),
            "json" => format!("CAST({quoted} AS CHAR CHARACTER SET utf8mb4)"),
            _ => quoted,
        };
        fields.push(format!("'{}',{expression}", col.name));
    }
    Ok(format!(
        "SELECT JSON_OBJECT({}) FROM {} ORDER BY {}",
        fields.join(","),
        quote(table)?,
        order(cols, true)?
    ))
}
async fn assert_idle(conn: &mut MySqlConnection) -> Result<()> {
    let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE active_key IS NOT NULL OR state IN ('running','waiting_verification')").fetch_one(&mut *conn).await?;
    ensure!(
        active == 0,
        "MySQL中有未结束任务；请先从Web端停止，再迁移，不会自动修改原任务"
    );
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM delivery_attempts WHERE state IN ('reserved','attempting')",
    )
    .fetch_one(conn)
    .await?;
    ensure!(
        pending == 0,
        "MySQL仍有执行中的投递占位，请先停止原任务并核对；unknown待核验记录会原样保留"
    );
    Ok(())
}
async fn next_event(conn: &mut MySqlConnection) -> Result<i64> {
    let n:Option<u64>=sqlx::query_scalar("SELECT AUTO_INCREMENT FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='events'").fetch_one(&mut *conn).await?;
    let n = match n {
        Some(value) => value,
        None => {
            let maximum: Option<i64> = sqlx::query_scalar("SELECT MAX(id) FROM events")
                .fetch_one(conn)
                .await?;
            ensure!(maximum.is_none(), "源事件表序列不可确定，请核对完整备份");
            1 // MySQL has not allocated an auto-increment value for a never-used table.
        }
    };
    i64::try_from(n).context("事件序列超出SQLite整数范围")
}

/// Export all associated business history; the desktop default feature cannot call this module.
struct UnpublishedCopy {
    database: PathBuf,
    report: Option<PathBuf>,
    published: bool,
}
impl Drop for UnpublishedCopy {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_file(&self.database);
            if let Some(path) = &self.report {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}
async fn source_credentials(conn: &mut MySqlConnection) -> Result<Vec<(String, Option<String>)>> {
    // Binary collations can make MySQL report text IDs as binary; decode explicit UTF-8.
    let direct: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema=DATABASE() AND table_name='ai_configs' AND column_name='api_key'").fetch_one(&mut *conn).await?;
    let legacy: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE() AND table_name='ai_credentials'").fetch_one(&mut *conn).await?;
    let query = match (direct > 0, legacy > 0) {
        (true, true) => {
            "SELECT CAST(c.id AS CHAR CHARACTER SET utf8mb4),CAST(COALESCE(c.api_key,k.api_key) AS CHAR CHARACTER SET utf8mb4) FROM ai_configs c LEFT JOIN ai_credentials k ON BINARY k.key_name=BINARY c.api_key_env ORDER BY c.id"
        }
        (true, false) => {
            "SELECT CAST(id AS CHAR CHARACTER SET utf8mb4),CAST(api_key AS CHAR CHARACTER SET utf8mb4) FROM ai_configs ORDER BY id"
        }
        (false, true) => {
            "SELECT CAST(c.id AS CHAR CHARACTER SET utf8mb4),CAST(k.api_key AS CHAR CHARACTER SET utf8mb4) FROM ai_configs c LEFT JOIN ai_credentials k ON BINARY k.key_name=BINARY c.api_key_env ORDER BY c.id"
        }
        (false, false) => {
            "SELECT CAST(id AS CHAR CHARACTER SET utf8mb4),NULL FROM ai_configs ORDER BY id"
        }
    };
    Ok(sqlx::query_as(query).fetch_all(conn).await?)
}
async fn credential_digest(pool: &SqlitePool) -> Result<String> {
    let column: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('ai_configs') WHERE name='api_key')",
    )
    .fetch_one(pool)
    .await?;
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(if column {
        "SELECT id,api_key FROM ai_configs ORDER BY id"
    } else {
        "SELECT id,NULL FROM ai_configs ORDER BY id"
    })
    .fetch_all(pool)
    .await?;
    let mut hash = Sha256::new();
    for (id, key) in rows {
        digest_row(
            &mut hash,
            &[
                Value::String(id),
                key.map(Value::String).unwrap_or(Value::Null),
            ],
        )?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub async fn export(database_url: &str, output: &Path) -> Result<Manifest> {
    export_options(database_url, output, false).await
}
/// Explicit full private migration, including saved database AI credentials.
pub async fn export_full(database_url: &str, output: &Path) -> Result<Manifest> {
    export_options(database_url, output, true).await
}
async fn export_options(database_url: &str, output: &Path, credentials: bool) -> Result<Manifest> {
    ensure!(output.is_absolute(), "输出路径必须为绝对路径");
    let report = manifest_path(output);
    ensure!(!report.exists(), "校验清单已存在，不会覆盖");
    private_dir(output.parent().context("输出目录无效")?)?;
    private_file(output)?.sync_all()?;
    let mut unpublished = UnpublishedCopy {
        database: output.into(),
        report: None,
        published: false,
    };
    let manifest = export_inner(database_url, output, credentials).await?;
    let mut file = private_file(&report)?;
    unpublished.report = Some(report);
    file.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    file.sync_all()?;
    unpublished.published = true;
    Ok(manifest)
}
async fn export_inner(url: &str, output: &Path, credentials: bool) -> Result<Manifest> {
    let mut source = sqlx::mysql::MySqlConnectOptions::from_str(url)?
        .disable_statement_logging()
        .connect()
        .await
        .context("连接开发者源库失败")?;
    sqlx::query("SET SESSION time_zone='+00:00'")
        .execute(&mut source)
        .await?;
    // Read the live auto-increment high-water mark, including empty event tables.
    sqlx::query("SET SESSION information_schema_stats_expiry=0")
        .execute(&mut source)
        .await?;
    sqlx::query("SET SESSION TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut source)
        .await?;
    let pool = local_pool(output, false).await?;
    let result = async {
        crate::db::sqlite::initialize(&pool).await?;
        let mut schema = Vec::new();
        let mut queries = Vec::new();
        for table in TABLES {
            let cols = columns(&pool, table).await?;
            queries.push(source_query(&mut source, table, &cols).await?);
            schema.push(cols);
        }
        let mut tx = source
            .begin_with("START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY")
            .await?;
        assert_idle(&mut tx).await?;
        let event_next_id = next_event(&mut tx).await?;
        let mut local = pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut tables = Vec::new();
        for ((table, cols), query) in TABLES.iter().zip(&schema).zip(&queries) {
            let mut hash = Sha256::new();
            let mut count = 0;
            let mut rows = sqlx::query_scalar::<_, Json<Value>>(query).fetch(&mut *tx);
            while let Some(Json(value)) = rows.try_next().await? {
                let values = cols
                    .iter()
                    .map(|col| {
                        normalize(
                            value
                                .get(&col.name)
                                .with_context(|| format!("源行缺少字段 {table}.{}", col.name))?,
                            col,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                let mut insert = sqlx::QueryBuilder::<Sqlite>::new(format!(
                    "INSERT INTO {} ({}) VALUES (",
                    quote(table)?,
                    cols.iter()
                        .map(|c| quote(&c.name))
                        .collect::<Result<Vec<_>>>()?
                        .join(",")
                ));
                {
                    let mut separated = insert.separated(",");
                    for v in &values {
                        match v {
                            Value::Null => {
                                separated.push_bind(Option::<String>::None);
                            }
                            Value::String(s) => {
                                separated.push_bind(s);
                            }
                            Value::Number(n) if n.is_i64() => {
                                separated.push_bind(n.as_i64().expect("checked integer"));
                            }
                            Value::Number(n) => {
                                separated.push_bind(n.as_f64().context("不支持的数值")?);
                            }
                            _ => bail!("不支持的迁移字段类型"),
                        }
                    }
                }
                insert.push(")").build().execute(&mut *local).await?;
                digest_row(&mut hash, &values)?;
                count += 1;
            }
            tables.push(TableDigest {
                table: (*table).into(),
                rows: count,
                sha256: format!("{:x}", hash.finalize()),
            });
        }
        sqlx::query("DELETE FROM sqlite_sequence WHERE name='events'")
            .execute(&mut *local)
            .await?;
        sqlx::query("INSERT INTO sqlite_sequence(name,seq) VALUES('events',?)")
            .bind(event_next_id - 1)
            .execute(&mut *local)
            .await?;
        let keys = if credentials {
            source_credentials(&mut tx).await?
        } else {
            Vec::new()
        };
        for (id, key) in &keys {
            if let Some(key) = key {
                crate::ai_keys::validate_key(key)?;
            }
            sqlx::query("UPDATE ai_configs SET api_key=? WHERE id=?")
                .bind(key)
                .bind(id)
                .execute(&mut *local)
                .await?;
        }
        local.commit().await?;
        tx.commit().await?;
        for ((table, cols), expected) in TABLES.iter().zip(&schema).zip(&tables) {
            ensure!(
                sqlite_digest(&pool, table, cols).await? == *expected,
                "迁移内容校验不一致：{table}"
            );
        }
        ensure!(
            sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
                .fetch_one(&pool)
                .await?
                == "ok",
            "本地库完整性校验失败"
        );
        // A second consistent snapshot detects writes made while the first copy was running.
        let mut fresh = source
            .begin_with("START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY")
            .await?;
        assert_idle(&mut fresh).await?;
        for (((table, cols), query), expected) in
            TABLES.iter().zip(&schema).zip(&queries).zip(&tables)
        {
            let mut hash = Sha256::new();
            let mut count = 0;
            let mut rows = sqlx::query_scalar::<_, Json<Value>>(query).fetch(&mut *fresh);
            while let Some(Json(value)) = rows.try_next().await? {
                let values = cols
                    .iter()
                    .map(|c| normalize(&value[&c.name], c))
                    .collect::<Result<Vec<_>>>()?;
                digest_row(&mut hash, &values)?;
                count += 1;
            }
            ensure!(
                count == expected.rows && format!("{:x}", hash.finalize()) == expected.sha256,
                "复制过程中源表发生变化：{table}，请停止写入后重试"
            );
        }
        let observed_next = next_event(&mut fresh).await?;
        ensure!(
            observed_next == event_next_id,
            "复制过程中事件序列发生变化（{event_next_id}→{observed_next}），请停止写入后重试"
        );
        if credentials {
            ensure!(
                source_credentials(&mut fresh).await? == keys,
                "复制过程中AI密钥发生变化，请停止写入后重试"
            );
        }
        fresh.commit().await?;
        Ok(Manifest {
            format: "get-jobs-developer-private".into(),
            version: if credentials { 2 } else { 1 },
            created_at: chrono::Utc::now().to_rfc3339(),
            file_sha256: String::new(),
            event_next_id,
            tables,
            credentials_sha256: if credentials {
                Some(credential_digest(&pool).await?)
            } else {
                None
            },
        })
    }
    .await;
    pool.close().await;
    let mut manifest = result?;
    manifest.file_sha256 = file_hash(output)?;
    Ok(manifest)
}

pub async fn verify(path: &Path) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(&std::fs::read(manifest_path(path))?)?;
    ensure!(
        manifest.format == "get-jobs-developer-private" && matches!(manifest.version, 1 | 2),
        "不支持的私人快照清单"
    );
    ensure!(
        file_hash(path)? == manifest.file_sha256,
        "私人快照文件校验失败，不会导入"
    );
    let pool = local_pool(path, true).await?;
    let result = async {
        let schema_version = sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(&pool)
            .await?;
        ensure!(matches!(schema_version, 1..=3), "快照业务版本不匹配");
        if manifest.version == 2 {
            ensure!(schema_version == 3, "完整私人迁移需要SQLite版本3");
            ensure!(manifest.credentials_sha256.as_deref() == Some(credential_digest(&pool).await?.as_str()), "私人迁移的AI密钥校验不一致");
        } else if schema_version == 3 {
            let keys: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM ai_configs WHERE api_key IS NOT NULL")
                    .fetch_one(&pool)
                    .await?;
            ensure!(
                keys == 0,
                "私人历史快照不应携带AI密钥；请使用业务备份保留密钥"
            );
        }
        let legacy_keys: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='ai_credentials')").fetch_one(&pool).await?;
        if legacy_keys {
            let keys: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_credentials")
                .fetch_one(&pool)
                .await?;
            ensure!(
                keys == 0,
                "私人历史快照不应携带AI密钥；请使用业务备份保留密钥"
            );
        }
        ensure!(
            manifest.tables.len() == TABLES.len(),
            "私人快照表数量不完整"
        );
        for (table, expected) in TABLES.iter().zip(&manifest.tables) {
            ensure!(*table == expected.table, "私人快照表顺序或标识不匹配");
            ensure!(
                sqlite_digest(&pool, table, &columns(&pool, table).await?).await? == *expected,
                "快照内容校验失败：{table}"
            );
        }
        let seq: i64 = sqlx::query_scalar("SELECT seq FROM sqlite_sequence WHERE name='events'")
            .fetch_one(&pool)
            .await?;
        ensure!(seq + 1 == manifest.event_next_id, "私人快照事件序列不匹配");
        ensure!(
            sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
                .fetch_one(&pool)
                .await?
                == "ok",
            "快照完整性校验失败"
        );
        Ok(manifest)
    }
    .await;
    pool.close().await;
    result
}

#[derive(Debug, Serialize)]
pub struct Activation {
    pub installed: bool,
    pub already_imported: bool,
    pub data_dir: PathBuf,
    pub previous_backup: Option<PathBuf>,
}

/// An explicit private operation, never called during normal app startup or packaging.
pub async fn activate(snapshot: &Path, data_dir: &Path) -> Result<Activation> {
    ensure!(data_dir.is_absolute(), "桌面数据目录必须为绝对路径");
    let manifest = verify(snapshot).await?;
    private_dir(data_dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data_dir.join("desktop.lock"))?;
    lock.try_lock()
        .context("桌面应用仍在运行，请先完全退出后再启用私人数据")?;
    let destination = data_dir.join("jobs.sqlite3");
    let mut previous_backup = None;
    let backup_dir = data_dir
        .join("backups")
        .join(format!("before-developer-import-{}", crate::model::id()));
    if destination.exists() {
        let pool = local_pool(&destination, true).await?;
        let result = async {
            let names: Vec<String> = sqlx::query_scalar(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            )
            .fetch_all(&pool)
            .await?;
            ensure!(
                names.is_empty()
                    || ((names.len() == TABLES.len() || names.len() == TABLES.len() + 1)
                        && TABLES.iter().all(|t| names.iter().any(|n| n == t))
                        && names.iter().all(
                            |name| TABLES.contains(&name.as_str()) || name == "ai_credentials"
                        )),
                "目标库包含未知表，不会覆盖"
            );
            let mut has_rows = false;
            for table in &names {
                let n: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {}", quote(table)?))
                    .fetch_one(&pool)
                    .await?;
                has_rows |= n != 0;
            }
            if has_rows {
                let mut same = true;
                for (table, expected) in TABLES.iter().zip(&manifest.tables) {
                    same &= sqlite_digest(&pool, table, &columns(&pool, table).await?).await?
                        == *expected;
                }
                if let Some(expected) = &manifest.credentials_sha256 {
                    same &= &credential_digest(&pool).await? == expected;
                }
                let seq: Option<i64> =
                    sqlx::query_scalar("SELECT seq FROM sqlite_sequence WHERE name='events'")
                        .fetch_optional(&pool)
                        .await?;
                ensure!(
                    same && seq == Some(manifest.event_next_id - 1),
                    "目标SQLite已有不同业务数据或密钥，不会覆盖或混合；可选择新数据目录核对"
                );
                return Ok(true);
            }
            private_dir(&backup_dir)?;
            let path = backup_dir.join("empty-desktop.sqlite3");
            private_file(&path)?.sync_all()?;
            sqlx::query("VACUUM INTO ?")
                .bind(path.to_str().context("备份路径编码无效")?)
                .execute(&pool)
                .await?;
            previous_backup = Some(path);
            Ok(false)
        }
        .await;
        pool.close().await;
        if result? {
            return Ok(Activation {
                installed: false,
                already_imported: true,
                data_dir: data_dir.into(),
                previous_backup: None,
            });
        }
    }
    private_dir(&backup_dir)?;
    let prepared = data_dir.join(format!(".developer-import-{}.sqlite3", crate::model::id()));
    let copy_result = (|| -> Result<()> {
        let mut output = private_file(&prepared)?;
        std::io::copy(&mut File::open(snapshot)?, &mut output)?;
        output.sync_all()?;
        ensure!(
            file_hash(&prepared)? == manifest.file_sha256,
            "复制时私人快照发生变化，不会启用"
        );
        Ok(())
    })();
    if let Err(error) = copy_result {
        let _ = std::fs::remove_file(&prepared);
        return Err(error);
    }
    // Keep the old main file and its exact WAL/SHM together. Never overlay a new main
    // file on old WAL contents, even when the old desktop only has empty tables.
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let installation = (|| -> Result<()> {
        for name in [
            "jobs.sqlite3",
            "jobs.sqlite3-wal",
            "jobs.sqlite3-shm",
            "jobs.sqlite3-journal",
        ] {
            let original = data_dir.join(name);
            if original.exists() {
                let retired = backup_dir.join(name);
                std::fs::rename(&original, &retired)?;
                moved.push((original, retired));
            }
        }
        std::fs::rename(&prepared, &destination)?;
        Ok(())
    })();
    if let Err(error) = installation {
        for (original, retired) in moved.iter().rev() {
            std::fs::rename(retired, original)
                .context("启用失败且旧文件恢复未完成，请使用已保留备份")?;
        }
        let _ = std::fs::remove_file(&prepared);
        return Err(error);
    }
    let mut provenance = private_file(&backup_dir.join("developer-source.manifest.json"))?;
    provenance.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    provenance.sync_all()?;
    Ok(Activation {
        installed: true,
        already_imported: false,
        data_dir: data_dir.into(),
        previous_backup,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fixture() -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "get-jobs-developer-transfer-test-{}",
            crate::model::id()
        ));
        private_dir(&root).unwrap();
        let snapshot = root.join("private.sqlite3");
        private_file(&snapshot).unwrap();
        let pool = local_pool(&snapshot, false).await.unwrap();
        crate::db::sqlite::initialize(&pool).await.unwrap();
        sqlx::query("INSERT INTO accounts VALUES('account-fixture','虚构开发者','2026-12-09 00:00:00.123456')").execute(&pool).await.unwrap();
        for (id, state, quota) in [
            ("sent-fixture", "sent", true),
            ("unknown-fixture", "unknown", true),
            ("failed-fixture", "failed", false),
        ] {
            sqlx::query("INSERT INTO delivery_attempts(id,account_id,task_id,job_id,platform_job_id,match_id,resume_id,recruiter_key,job_guard,contact_guard,state,quota_day,quota_consumed,greeting,job_snapshot,policy_snapshot,receipt_json,created_at,updated_at) VALUES(?,'account-fixture','cleaned-task','cleaned-job',?,'cleaned-match','cleaned-resume',?,?,?,?,? ,?,'虚构测试问候','{\"title\":\"虚构岗位\"}','{}',NULL,'2026-12-09 00:00:00.123456','2026-12-09 00:00:00.123456')")
                .bind(id).bind(id).bind(format!("recruiter-{id}")).bind(quota.then(||format!("job-{id}"))).bind(quota.then(||format!("contact-{id}"))).bind(state).bind("2026-12-09").bind(quota).execute(&pool).await.unwrap();
        }
        sqlx::query("INSERT INTO sqlite_sequence(name,seq) VALUES('events',9007199254740995)")
            .execute(&pool)
            .await
            .unwrap();
        crate::service::configuration::save_ai(
            &mut pool.acquire().await.unwrap(),
            None,
            &crate::model::AiConfig {
                model: "test-model".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let mut tables = Vec::new();
        for table in TABLES {
            tables.push(
                sqlite_digest(&pool, table, &columns(&pool, table).await.unwrap())
                    .await
                    .unwrap(),
            );
        }
        pool.close().await;
        let manifest = Manifest {
            format: "get-jobs-developer-private".into(),
            version: 1,
            created_at: "fixture".into(),
            file_sha256: file_hash(&snapshot).unwrap(),
            event_next_id: 9007199254740996,
            tables,
            credentials_sha256: None,
        };
        private_file(&manifest_path(&snapshot))
            .unwrap()
            .write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        (root, snapshot)
    }

    #[tokio::test]
    async fn schema_one_snapshot_upgrades_and_reactivation_keeps_database_keys() {
        let (root, snapshot) = fixture().await;
        let pool = local_pool(&snapshot, false).await.unwrap();
        sqlx::query("ALTER TABLE ai_configs DROP COLUMN api_key")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("PRAGMA user_version=1")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let mut manifest: Manifest =
            serde_json::from_slice(&std::fs::read(manifest_path(&snapshot)).unwrap()).unwrap();
        manifest.file_sha256 = file_hash(&snapshot).unwrap();
        std::fs::write(
            manifest_path(&snapshot),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        verify(&snapshot).await.unwrap();
        let destination = root.join("legacy-desktop");
        activate(&snapshot, &destination).await.unwrap();
        let pool = local_pool(&destination.join("jobs.sqlite3"), false)
            .await
            .unwrap();
        crate::db::sqlite::initialize(&pool).await.unwrap();
        let config = crate::model::AiConfig {
            model: "test-model".into(),
            api_key: Some(crate::ai_keys::SecretInput("synthetic-retained".into())),
            ..Default::default()
        };
        crate::service::configuration::save_ai(&mut pool.acquire().await.unwrap(), None, &config)
            .await
            .unwrap();
        pool.close().await;
        assert!(
            activate(&snapshot, &destination)
                .await
                .unwrap()
                .already_imported
        );
        let pool = local_pool(&destination.join("jobs.sqlite3"), true)
            .await
            .unwrap();
        assert_eq!(
            crate::ai_keys::Store::new(pool.clone())
                .read(
                    &crate::service::configuration::global_ai(&pool)
                        .await
                        .unwrap()
                )
                .await
                .unwrap(),
            "synthetic-retained"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM delivery_attempts WHERE state IN ('sent','unknown')"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            2
        );
        pool.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn private_install_preserves_ledger_and_never_overwrites_other_data() {
        let (root, snapshot) = fixture().await;
        verify(&snapshot).await.unwrap();
        let data = root.join("desktop");
        private_dir(&data).unwrap();
        let target = data.join("jobs.sqlite3");
        private_file(&target).unwrap();
        let pool = local_pool(&target, false).await.unwrap();
        crate::db::sqlite::initialize(&pool).await.unwrap();
        pool.close().await;
        std::fs::write(data.join("jobs.sqlite3-shm"), b"retired test sidecar").unwrap();
        let result = activate(&snapshot, &data).await.unwrap();
        assert!(result.installed);
        assert!(result.previous_backup.unwrap().is_file());
        assert!(!data.join("jobs.sqlite3-shm").exists());
        let pool = local_pool(&target, true).await.unwrap();
        let rows:Vec<(String,bool,Option<String>,Option<String>)>=sqlx::query_as("SELECT state,quota_consumed,job_guard,contact_guard FROM delivery_attempts ORDER BY state").fetch_all(&pool).await.unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], ("failed".into(), false, None, None));
        assert_eq!(rows[1].0, "sent");
        assert!(rows[1].1 && rows[1].2.is_some());
        assert_eq!(rows[2].0, "unknown");
        assert!(rows[2].1 && rows[2].3.is_some());
        pool.close().await;
        assert!(activate(&snapshot, &data).await.unwrap().already_imported);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .open(data.join("desktop.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(activate(&snapshot, &data).await.is_err());
        drop(lock);
        let pool = local_pool(&target, false).await.unwrap();
        sqlx::query("INSERT INTO accounts VALUES('another-owner','其他真实数据必须保留','2026-12-09 00:00:00')").execute(&pool).await.unwrap();
        pool.close().await;
        assert!(activate(&snapshot, &data).await.is_err());
        let pool = local_pool(&target, true).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM accounts")
                .fetch_one(&pool)
                .await
                .unwrap(),
            2
        );
        pool.close().await;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&snapshot).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn tampered_private_copy_is_rejected_before_desktop_changes() {
        let (root, snapshot) = fixture().await;
        OpenOptions::new()
            .append(true)
            .open(&snapshot)
            .unwrap()
            .write_all(b"tampered")
            .unwrap();
        let data = root.join("never-created");
        assert!(activate(&snapshot, &data).await.is_err());
        assert!(!data.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
