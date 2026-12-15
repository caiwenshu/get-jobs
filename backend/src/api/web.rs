use crate::{
    AppState,
    error::{ApiError, ApiResult},
    model::*,
    service::management::{
        self, AccountInput, AccountQuery, BlacklistInput, ResumeInput, StartInput,
    },
};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::Method,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use serde_json::{Value, json};

pub fn router() -> Router<AppState> {
    let router = Router::new()
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/accounts", get(accounts).post(save_account))
        .route("/api/accounts/{id}", put(update_account))
        .route("/api/accounts/{id}/login", post(login))
        .route("/api/accounts/{id}/login-status", get(login_status))
        .route("/api/accounts/{id}/browser/close", post(close_browser))
        .route(
            "/api/accounts/{id}/collection-data",
            get(collection_data_preview).delete(clear_collection_data),
        )
        .route("/api/resumes", get(resumes).post(save_resume))
        .route("/api/resumes/{id}/profile", get(resume_profile))
        .route("/api/settings", get(settings))
        .route("/api/settings/ai", put(save_ai))
        .route("/api/settings/rules", put(save_rules))
        .route("/api/ai/test", post(test_ai))
        .route("/api/score-audits", get(score_audits))
        .route("/api/score-audits/{key}", get(score_audit_detail))
        .route("/api/score-audits/{key}/review", put(review_score))
        .route("/api/ai/prompts", get(ai_prompts).post(save_ai_prompt))
        .route("/api/ai/prompts/{id}/activate", post(activate_ai_prompt))
        .route("/api/blacklists", get(blacklists).post(save_blacklist))
        .route("/api/blacklists/{id}", delete(remove_blacklist))
        .route("/api/jobs", get(jobs))
        .route("/api/jobs/{id}", get(job))
        .route("/api/tasks", get(list_tasks).post(start_task))
        .route("/api/tasks/{id}/stop", post(stop_task))
        .route("/api/tasks/{id}/continue", post(continue_task))
        .route("/api/tasks/{id}/browser/focus", post(focus_task_browser))
        .route("/api/tasks/{id}/events", get(events))
        .route("/api/stats", get(stats))
        .route("/api/delivery", get(delivery_preview).post(start_delivery))
        .route("/api/delivery/{id}/resolve", post(resolve_delivery));
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    let router = router.merge(crate::desktop::router());
    router
}
pub async fn local_guard(State(s): State<AppState>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let hostname = host.split(':').next().unwrap_or("");
    if !matches!(hostname, "localhost" | "127.0.0.1") {
        return ApiError::forbidden("仅允许本机管理端访问").into_response();
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD)
        && request
            .headers()
            .get("x-app-token")
            .and_then(|v| v.to_str().ok())
            != Some(&s.csrf)
    {
        return ApiError::forbidden("页面校验已失效，请刷新页面").into_response();
    }
    next.run(request).await
}
async fn bootstrap(State(s): State<AppState>) -> Json<Value> {
    Json(
        json!({"token":s.csrf,"stage":3,"delivery_enabled":true,"browser_engine":s.browser_engine.label(),"desktop":cfg!(all(feature="desktop",target_os="macos"))}),
    )
}
async fn score_audits(
    State(s): State<AppState>,
    Query(q): Query<crate::ai::audit::AuditQuery>,
) -> ApiResult<Value> {
    Ok(Json(crate::ai::audit::list(&s, q).await?))
}
async fn score_audit_detail(
    State(s): State<AppState>,
    Path(key): Path<String>,
    Query(q): Query<crate::ai::audit::AuditQuery>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::ai::audit::detail(&s, &q.account_id, &key).await?,
    ))
}
async fn review_score(
    State(s): State<AppState>,
    Path(key): Path<String>,
    Json(input): Json<crate::ai::audit::ReviewInput>,
) -> ApiResult<Value> {
    Ok(Json(crate::ai::audit::review(&s, &key, input).await?))
}
async fn ai_prompts(
    State(s): State<AppState>,
    Query(q): Query<crate::ai::audit::AuditQuery>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::ai::audit::prompt_list(&s, &q.account_id).await?,
    ))
}
async fn save_ai_prompt(
    State(s): State<AppState>,
    Json(input): Json<crate::ai::prompts::SavePrompt>,
) -> ApiResult<Value> {
    crate::ai::audit::require_schema(&s.pool).await?;
    Ok(Json(
        json!({"version":crate::ai::prompts::save(&s.pool,input).await?,"saved":true}),
    ))
}
async fn activate_ai_prompt(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(q): Json<crate::ai::audit::AuditQuery>,
) -> ApiResult<Value> {
    crate::ai::prompts::activate(&s.pool, &q.account_id, &id).await?;
    Ok(Json(json!({"activated":true})))
}
async fn accounts(State(s): State<AppState>) -> ApiResult<Vec<Account>> {
    Ok(Json(management::accounts(&s).await?))
}
async fn collection_data_preview(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::service::collection_data::preview(&s, &id).await?,
    ))
}
async fn clear_collection_data(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<crate::service::collection_data::ClearCollectionInput>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::service::collection_data::clear(&s, &id, input).await?,
    ))
}
async fn save_account(
    State(s): State<AppState>,
    Json(input): Json<AccountInput>,
) -> ApiResult<Account> {
    Ok(Json(management::save_account(&s, input).await?))
}
async fn update_account(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<AccountInput>,
) -> ApiResult<Account> {
    Ok(Json(management::update_account(&s, id, input).await?))
}
async fn login(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::login(&s, id).await?))
}
async fn login_status(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::login_status(&s, id).await?))
}
async fn close_browser(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::close_browser(&s, id).await?))
}
async fn resumes(
    State(s): State<AppState>,
    Query(q): Query<AccountQuery>,
) -> ApiResult<Vec<Resume>> {
    Ok(Json(management::resumes(&s, q).await?))
}
async fn save_resume(
    State(s): State<AppState>,
    Json(input): Json<ResumeInput>,
) -> ApiResult<Resume> {
    Ok(Json(management::save_resume(&s, input).await?))
}
async fn resume_profile(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<AccountQuery>,
) -> ApiResult<Value> {
    Ok(Json(management::resume_profile(&s, &id, q).await?))
}
async fn settings(State(s): State<AppState>) -> ApiResult<Value> {
    Ok(Json(management::settings(&s).await?))
}
async fn save_ai(State(s): State<AppState>, Json(input): Json<AiConfig>) -> ApiResult<Value> {
    Ok(Json(management::save_ai(&s, input).await?))
}
async fn save_rules(State(s): State<AppState>, Json(input): Json<Rules>) -> ApiResult<Value> {
    Ok(Json(management::save_rules(&s, input).await?))
}
async fn test_ai(State(s): State<AppState>) -> ApiResult<Value> {
    Ok(Json(management::test_ai(&s).await?))
}
async fn blacklists(
    State(s): State<AppState>,
    Query(q): Query<AccountQuery>,
) -> ApiResult<Vec<Blacklist>> {
    Ok(Json(management::blacklists(&s, q).await?))
}
async fn save_blacklist(
    State(s): State<AppState>,
    Json(input): Json<BlacklistInput>,
) -> ApiResult<Value> {
    Ok(Json(management::save_blacklist(&s, input).await?))
}
async fn remove_blacklist(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::remove_blacklist(&s, id).await?))
}
async fn jobs(State(s): State<AppState>, Query(q): Query<AccountQuery>) -> ApiResult<Value> {
    Ok(Json(management::jobs(&s, q).await?))
}
async fn job(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<management::JobQuery>,
) -> ApiResult<Value> {
    Ok(Json(management::job(&s, &id, q).await?))
}
async fn list_tasks(
    State(s): State<AppState>,
    Query(q): Query<AccountQuery>,
) -> ApiResult<Vec<Task>> {
    Ok(Json(management::list_tasks(&s, q).await?))
}
async fn start_task(State(s): State<AppState>, Json(input): Json<StartInput>) -> ApiResult<Task> {
    Ok(Json(management::start_task(&s, input).await?))
}
async fn stop_task(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::stop_task(&s, id).await?))
}
async fn continue_task(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(
        crate::service::verification::request(
            &s,
            &id,
            crate::service::verification::Action::Continue,
        )
        .await?,
    ))
}
async fn focus_task_browser(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(
        crate::service::verification::request(&s, &id, crate::service::verification::Action::Focus)
            .await?,
    ))
}
async fn events(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(management::events(&s, id).await?))
}
async fn stats(State(s): State<AppState>, Query(q): Query<AccountQuery>) -> ApiResult<Value> {
    Ok(Json(management::stats(&s, q).await?))
}
#[derive(serde::Deserialize)]
struct DeliveryAccount {
    account_id: String,
}
async fn delivery_preview(
    State(s): State<AppState>,
    Query(q): Query<DeliveryAccount>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::service::delivery::preview(&s, &q.account_id).await?,
    ))
}
async fn start_delivery(
    State(s): State<AppState>,
    Json(q): Json<DeliveryAccount>,
) -> ApiResult<Task> {
    Ok(Json(
        crate::service::tasks::start(s, &q.account_id, "deliver").await?,
    ))
}
async fn resolve_delivery(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<crate::service::delivery::ResolveInput>,
) -> ApiResult<Value> {
    Ok(Json(
        crate::service::delivery::resolve(&s, &id, input).await?,
    ))
}
