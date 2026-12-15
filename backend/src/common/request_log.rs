//! 仅记录方法、路径、状态和耗时，不记录查询参数、正文、简历或令牌。
use axum::{extract::Request, http::HeaderValue, middleware::Next, response::Response};
use std::time::Instant;
use tracing::Instrument;

tokio::task_local! { static REQUEST_ID: String; }

pub fn request_id() -> String {
    REQUEST_ID
        .try_with(Clone::clone)
        .unwrap_or_else(|_| crate::model::id())
}

pub async fn log_request(request: Request, next: Next) -> Response {
    let id = crate::model::id();
    let read_only = matches!(
        *request.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    );
    let span = tracing::info_span!("http_request", request_id=%id, method=%request.method(), path=request.uri().path());
    REQUEST_ID
        .scope(id.clone(), async move {
            let started = Instant::now();
            let mut response = next.run(request).await;
            response.headers_mut().insert(
                "x-request-id",
                HeaderValue::from_str(&id).expect("UUID is a valid header value"),
            );
            let status = response.status().as_u16();
            let duration_ms = started.elapsed().as_millis() as u64;
            if status >= 400 {
                tracing::warn!(status, duration_ms, "request completed");
            } else if read_only {
                tracing::debug!(status, duration_ms, "request completed");
            } else {
                tracing::info!(status, duration_ms, "request completed");
            }
            response
        })
        .instrument(span)
        .await
}
