//! 兼容既有error字符串，增加错误代码与请求标识；数据库细节仅记服务端日志。
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// A dependency failure with a safe, actionable message independent of raw HTTP details.
#[derive(Debug)]
pub struct DependencyError {
    pub code: &'static str,
    pub message: String,
    source: Option<reqwest::Error>,
}
impl DependencyError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            source: None,
        }
    }
    pub fn caused_by(mut self, source: reqwest::Error) -> Self {
        self.source = Some(source);
        self
    }
}
impl std::fmt::Display for DependencyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for DependencyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_ref().map(|source| source as _)
    }
}

pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}
impl ApiError {
    pub fn forbidden(message: &str) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "PERMISSION_DENIED",
            message: message.into(),
        }
    }
    pub fn not_implemented(message: &str) -> Self {
        Self {
            status: StatusCode::NOT_IMPLEMENTED,
            code: "NOT_IMPLEMENTED",
            message: message.into(),
        }
    }
}
impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(error: E) -> Self {
        let error = error.into();
        // Check the typed dependency failure before downcasting to its reqwest source.
        // Otherwise useful WebDriver diagnostics would be replaced by a generic 502.
        if let Some(dependency) = error.downcast_ref::<DependencyError>() {
            tracing::error!(category="http_dependency", code=dependency.code, message=%dependency.message, "依赖服务请求失败");
            return Self {
                status: StatusCode::BAD_GATEWAY,
                code: dependency.code,
                message: dependency.message.clone(),
            };
        }
        if let Some(db) = error.downcast_ref::<sqlx::Error>() {
            let (status, code, message) = match db {
                sqlx::Error::Database(d) if d.is_unique_violation() => (
                    StatusCode::CONFLICT,
                    "ALREADY_EXISTS",
                    "记录已存在或该账户已有运行任务",
                ),
                sqlx::Error::RowNotFound => {
                    (StatusCode::NOT_FOUND, "RESOURCE_NOT_FOUND", "记录不存在")
                }
                _ => {
                    tracing::error!(category="database", error=%error, "数据库操作失败");
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        "DATABASE_UNAVAILABLE",
                        "数据库操作失败，请检查服务端日志",
                    )
                }
            };
            return Self {
                status,
                code,
                message: message.into(),
            };
        }
        if error.downcast_ref::<reqwest::Error>().is_some() {
            tracing::error!(category = "http_dependency", "外部服务请求失败");
            return Self {
                status: StatusCode::BAD_GATEWAY,
                code: "UPSTREAM_UNAVAILABLE",
                message: "浏览器或AI服务请求失败，请检查对应配置和连接".into(),
            };
        }
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "INVALID_ARGUMENT",
            message: error.to_string(),
        }
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let request_id = super::request_log::request_id();
        tracing::warn!(
            status = self.status.as_u16(),
            code = self.code,
            "API请求未完成"
        );
        (
            self.status,
            Json(json!({"error":self.message,"code":self.code,"request_id":request_id})),
        )
            .into_response()
    }
}
pub type ApiResult<T> = Result<Json<T>, ApiError>;

#[cfg(test)]
#[path = "../../tests/unit/error.rs"]
mod tests;
