use super::*;
use axum::http::StatusCode;
use tower::ServiceExt;
#[tokio::test]
async fn delivery_and_csrf_are_enforced_without_database() {
    let pool = crate::db::DbPoolOptions::new()
        .connect_lazy("sqlite::memory:")
        .unwrap();
    let state = AppState::new(pool).unwrap();
    let token = state.csrf.clone();
    let app = router(state);
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/delivery")
        .header("host", "127.0.0.1:8080")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let request_id = response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["request_id"], request_id);
    assert!(json["error"].is_string());
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/delivery")
        .header("host", "127.0.0.1:8080")
        .header("x-app-token", token)
        .header("content-type", "application/json")
        .body(axum::body::Body::from("{}"))
        .unwrap();
    assert_eq!(
        app.oneshot(request).await.unwrap().status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn shutting_down_rejects_new_tasks_before_database_access() {
    let pool = crate::db::DbPoolOptions::new()
        .connect_lazy("sqlite::memory:")
        .unwrap();
    let state = AppState::new(pool).unwrap();
    state.shutdown.cancel();
    let error = crate::service::tasks::start(state, "unused-account", "score")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("服务正在关闭"));
}
