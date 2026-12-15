use super::*;

#[tokio::test]
async fn database_error_is_classified_without_exposing_its_details() {
    let raw = sqlx::Error::Io(std::io::Error::other("internal database connection detail"));
    let error = anyhow::Error::new(raw).context("query failed");
    let response = ApiError::from(error).into_response();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["code"], "DATABASE_UNAVAILABLE");
    assert!(json["error"].as_str().unwrap().contains("数据库操作失败"));
    assert!(!String::from_utf8_lossy(&bytes).contains("internal database connection detail"));
    assert!(json["request_id"].as_str().is_some());
}
