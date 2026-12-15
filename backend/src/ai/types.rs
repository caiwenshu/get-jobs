use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, types::Json};

#[derive(Clone, Serialize, Deserialize, FromRow)]
pub struct PromptVersion {
    pub id: String,
    pub account_id: String,
    pub title: String,
    pub content: String,
    pub content_hash: String,
    pub active_key: Option<String>,
    pub created_at: NaiveDateTime,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct PromptSnapshot {
    pub id: Option<String>,
    pub title: String,
    pub content: String,
    pub content_hash: String,
    pub source: String,
}
#[derive(Serialize, FromRow)]
pub struct Call {
    pub id: String,
    pub account_id: String,
    pub task_id: String,
    pub batch_no: u32,
    pub resume_id: String,
    pub profile_id: String,
    pub prompt_id: Option<String>,
    pub prompt_hash: String,
    pub prompt_name: String,
    pub prompt_content: String,
    pub model: String,
    pub endpoint: String,
    pub timeout_seconds: u32,
    pub state: String,
    pub request_json: Json<Value>,
    pub response_json: Option<Json<Value>>,
    pub rules_json: Json<Value>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub elapsed_ms: Option<u64>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}
#[derive(Clone, Serialize, FromRow)]
pub struct ScoreAudit {
    pub id: String,
    pub account_id: String,
    pub source_key: String,
    pub call_id: Option<String>,
    pub task_id: Option<String>,
    pub job_id: String,
    pub resume_id: Option<String>,
    pub match_id: Option<String>,
    pub legacy_event_id: Option<i64>,
    pub outcome: String,
    pub score: Option<f64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub job_snapshot: Json<Value>,
    pub result_json: Option<Json<Value>>,
    pub review_state: String,
    pub reviewed_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}
