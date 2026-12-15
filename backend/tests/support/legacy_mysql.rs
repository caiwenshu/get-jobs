//! Synthetic upstream fixture, derived from the current schema to avoid shipping legacy DDL.
//! This is not a MySQL installation or upgrade entry point.
use get_jobs::developer_transfer;
use sqlx::{MySqlPool, Row, sqlite::SqlitePoolOptions};

pub async fn initialize_empty_fixture(pool: &MySqlPool) {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 0, "never initialize a populated business database");
    let schema = include_str!("../../sql/get_jobs_sqlite.sql");
    let template = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::raw_sql(schema).execute(&template).await.unwrap();
    for table in developer_transfer::TABLES {
        let rows =
            sqlx::query("SELECT name,type,\"notnull\",dflt_value,pk FROM pragma_table_info(?)")
                .bind(table)
                .fetch_all(&template)
                .await
                .unwrap();
        let mut fields = Vec::new();
        let mut primary_key = Vec::new();
        for row in rows {
            let name: String = row.get("name");
            let kind = row.get::<String, _>("type").to_ascii_uppercase();
            let pk: i64 = row.get("pk");
            let auto_id = *table == "events" && name == "id";
            let mysql_kind = match kind.as_str() {
                "INTEGER" | "BOOLEAN" => "BIGINT",
                "REAL" => "DOUBLE",
                "TEXT" if pk > 0 => "CHAR(36)",
                "TEXT" if name.ends_with("_at") => "DATETIME(6)",
                "TEXT" if name == "quota_day" => "DATE",
                "TEXT" if schema.contains(&format!("json_valid(`{name}`)")) => "JSON",
                "TEXT" => "LONGTEXT",
                _ => panic!("unsupported fixture type: {kind}"),
            };
            let required = if pk > 0 || row.get::<i64, _>("notnull") != 0 {
                " NOT NULL"
            } else {
                ""
            };
            let default: Option<String> = row.get("dflt_value");
            let default = default
                .map(|value| format!(" DEFAULT ({value})"))
                .unwrap_or_default();
            let auto = if auto_id { " AUTO_INCREMENT" } else { "" };
            fields.push(format!("`{name}` {mysql_kind}{required}{default}{auto}"));
            if pk > 0 {
                primary_key.push((pk, name));
            }
        }
        primary_key.sort_by_key(|(position, _)| *position);
        let primary_key = primary_key
            .iter()
            .map(|(_, name)| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(",");
        fields.push(format!("PRIMARY KEY ({primary_key})"));
        sqlx::query(&format!(
            "CREATE TABLE `{table}` ({}) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin",
            fields.join(",")
        ))
        .execute(pool)
        .await
        .unwrap();
    }
    template.close().await;
    sqlx::query(
        "CREATE TABLE ai_credentials (key_name VARCHAR(100) PRIMARY KEY, api_key TEXT NOT NULL,
         created_at DATETIME(6) NOT NULL, updated_at DATETIME(6) NOT NULL)
         ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin",
    )
    .execute(pool)
    .await
    .unwrap();
}
