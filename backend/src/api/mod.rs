//! HTTP层只提取参数、调用Service并包装响应。
mod web;
use crate::{AppState, common::request_log};
use axum::{Router, extract::DefaultBodyLimit, middleware};
use std::path::PathBuf;
use tower_http::services::{ServeDir, ServeFile};

pub fn router(state: AppState) -> Router {
    let frontend_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../frontend/dist");
    router_with_frontend(state,frontend_dir)
}

/// A packaged desktop supplies its read-only resource directory explicitly.
pub fn router_with_frontend(state: AppState, frontend_dir: PathBuf) -> Router {
    web::router()
        .fallback_service(
            ServeDir::new(&frontend_dir)
                .not_found_service(ServeFile::new(frontend_dir.join("index.html"))),
        )
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            web::local_guard,
        ))
        .layer(middleware::from_fn(request_log::log_request))
        .with_state(state)
}

#[cfg(test)]
#[path = "../../tests/unit/api.rs"]
mod tests;
