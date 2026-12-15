use crate::model::{Job, MatchRecord};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, types::Json};

#[derive(Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub job: Job,
    pub matching: MatchRecord,
}

#[derive(Clone, Serialize, FromRow)]
pub struct DeliveryAttempt {
    pub id: String,
    pub account_id: String,
    pub task_id: String,
    pub job_id: String,
    pub platform_job_id: String,
    pub match_id: String,
    pub resume_id: String,
    pub recruiter_key: String,
    #[serde(skip_serializing)]
    pub job_guard: Option<String>,
    #[serde(skip_serializing)]
    pub contact_guard: Option<String>,
    pub state: String,
    pub quota_day: NaiveDate,
    pub quota_consumed: bool,
    pub greeting: String,
    pub job_snapshot: Json<Value>,
    pub policy_snapshot: Json<Value>,
    pub receipt_json: Option<Json<Value>>,
    pub reason: Option<String>,
    pub created_at: NaiveDateTime,
    pub started_at: Option<NaiveDateTime>,
    pub sent_at: Option<NaiveDateTime>,
    pub updated_at: NaiveDateTime,
}
