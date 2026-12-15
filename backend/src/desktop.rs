//! Desktop data, backups and diagnostics. API responses never expose stored AI keys.
use crate::{AppState, error::ApiResult};
use anyhow::Context;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use serde_json::{Value, json};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/desktop", get(info))
        .route("/api/desktop/backup", post(backup))
        .route("/api/desktop/diagnostics/export", post(export_diagnostics))
}

async fn info(State(s): State<AppState>) -> Json<Value> {
    Json(
        json!({"storage":"sqlite", "data_dir":s.data_dir, "database":s.data_dir.join("jobs.sqlite3"), "schema_version":3,"diagnostics_available":s.diagnostics.is_some()&&s.diagnostic_exporter.is_some()}),
    )
}

async fn export_diagnostics(State(s): State<AppState>) -> ApiResult<Value> {
    let recorder = s
        .diagnostics
        .clone()
        .context("当前进程未启用桌面诊断，请更新客户端后重试")?;
    let exporter = s
        .diagnostic_exporter
        .clone()
        .context("诊断保存入口未初始化，请重新打开客户端")?;
    let mut bundle = tokio::task::spawn_blocking(move || recorder.snapshot()).await??;
    bundle.schema_version = sqlx::query_scalar::<_, i64>("PRAGMA user_version")
        .fetch_one(&s.pool)
        .await
        .ok();
    let count = bundle.events.len();
    let truncated = bundle.truncated;
    let path = exporter(bundle).await?;
    Ok(Json(
        json!({"saved":path.is_some(),"cancelled":path.is_none(),"path":path,"event_count":count,"truncated":truncated,"note":"只含运行环境、错误码和步骤元数据；不含原始日志、数据库、简历、职位正文、聊天或AI交互正文。文件不会自动上传。"}),
    ))
}

/// VACUUM INTO includes committed WAL data; copying the live main file alone would not.
async fn backup(State(s): State<AppState>) -> ApiResult<Value> {
    let dir = s.data_dir.join("backups");
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!(
        "get-jobs-{}-{}.sqlite3",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        crate::model::id()
    ));
    sqlx::query("VACUUM INTO ?")
        .bind(path.to_str().context("备份路径编码无效")?)
        .execute(&s.pool)
        .await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).await?;
    }
    Ok(Json(
        json!({"path":path, "note":"包含全部业务记录及AI密钥，请仅用于本人备份和恢复；不包含浏览器登录资料。"}),
    ))
}
