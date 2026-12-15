//! 一批职位的实际请求、原始返回与审计快照；不计算最终分值。
use super::{client, resume_profile::Prepared, types::*};
use crate::db::DbPool;
use crate::{db::AiAuditRepository, model::*, service::relations};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sqlx::types::Json;
use std::collections::HashMap;
use tracing::Instrument;

pub struct BatchInput<'a> {
    pub task: &'a Task,
    pub config: &'a AiConfig,
    pub key: &'a str,
    pub rules: &'a Rules,
    pub resume: &'a Resume,
    pub profile: &'a Prepared,
    pub prompt: &'a PromptSnapshot,
    pub jobs: &'a [Job],
    pub batch_no: usize,
}
pub struct AuditedReply {
    pub call_id: String,
    pub entries: HashMap<String, ScoreAudit>,
    pub result: Result<client::AssessmentReply>,
    pub usage: Option<client::Usage>,
}
pub async fn request_batch(pool: &DbPool, input: BatchInput<'_>) -> Result<AuditedReply> {
    let BatchInput {
        task,
        config,
        key,
        rules,
        resume,
        profile,
        prompt,
        jobs,
        batch_no,
    } = input;
    config.validate()?;
    crate::ai_keys::validate_key(key)?;
    let system = super::evidence::system(&prompt.content);
    let body = client::build_request(
        config,
        &system,
        Some(&profile.profile),
        &json!({"as_of":now().date(),"jobs":super::evidence::items(jobs)?}),
    );
    let moment = now();
    let mut call = Call {
        id: id(),
        account_id: task.account_id.clone(),
        task_id: task.id.clone(),
        batch_no: batch_no as u32,
        resume_id: resume.id.clone(),
        profile_id: profile.id.clone(),
        prompt_id: prompt.id.clone(),
        prompt_hash: prompt.content_hash.clone(),
        prompt_name: prompt.title.clone(),
        prompt_content: prompt.content.clone(),
        model: config.model.clone(),
        endpoint: format!("{}/chat/completions", config.base_url.trim_end_matches('/')),
        timeout_seconds: config.timeout_seconds as u32,
        state: "running".into(),
        request_json: Json(super::transport::redact(&body, key)),
        response_json: None,
        rules_json: Json(serde_json::to_value(rules)?),
        error_code: None,
        error_message: None,
        input_tokens: None,
        output_tokens: None,
        cached_input_tokens: None,
        elapsed_ms: None,
        created_at: moment,
        updated_at: moment,
    };
    let mut tx = crate::db::begin(pool).await?;
    relations::task(&mut tx, task).await?;
    AiAuditRepository::insert_call(&mut tx, &call).await?;
    let mut entries = HashMap::new();
    for job in jobs {
        ensure!(job.account_id == task.account_id, "评分职位与账户不一致");
        relations::job(&mut tx, &task.account_id, &job.id).await?;
        let a = ScoreAudit {
            id: id(),
            account_id: task.account_id.clone(),
            source_key: format!("call:{}:{}", call.id, job.id),
            call_id: Some(call.id.clone()),
            task_id: Some(task.id.clone()),
            job_id: job.id.clone(),
            resume_id: Some(resume.id.clone()),
            match_id: None,
            legacy_event_id: None,
            outcome: "running".into(),
            score: None,
            error_code: None,
            error_message: None,
            job_snapshot: Json(serde_json::to_value(job)?),
            result_json: None,
            review_state: "pending".into(),
            reviewed_at: None,
            created_at: moment,
            updated_at: moment,
        };
        AiAuditRepository::insert_audit(&mut tx, &a).await?;
        entries.insert(job.id.clone(), a);
    }
    tx.commit().await?;
    let started = std::time::Instant::now();
    let span = tracing::info_span!("ai_call",ai_request_id=%call.id,operation="job_matching",model=%config.model,jobs=jobs.len(),timeout_seconds=config.timeout_seconds);
    let mut capture = super::transport::Capture::default();
    let result: Result<client::AssessmentReply> = async {
        let raw = super::transport::send_captured(config, key, body, &mut capture).await?;
        let reply = client::decode_reply(raw, &call.id)?;
        reply.validate_output()?;
        let value: Value = serde_json::from_str(&reply.text).context("AI评分结果必须是JSON对象")?;
        ensure!(value["results"].is_array(), "AI评分结果缺少results数组");
        Ok(client::AssessmentReply {
            request_id: reply.request_id,
            value,
            usage: reply.usage,
        })
    }
    .instrument(span)
    .await;
    call.response_json = capture.response.map(Json);
    call.elapsed_ms = Some(started.elapsed().as_millis() as u64);
    call.updated_at = now();
    match &result {
        Ok(reply) => {
            call.state = "succeeded".into();
            if let Some(usage) = &reply.usage {
                call.input_tokens = Some(usage.input_tokens);
                call.output_tokens = Some(usage.output_tokens);
                call.cached_input_tokens = usage.cached_input_tokens;
            }
        }
        Err(error) => {
            call.state = "failed".into();
            call.error_code = Some(
                error
                    .downcast_ref::<crate::error::DependencyError>()
                    .map_or("AI_RESULT_INVALID", |e| e.code)
                    .into(),
            );
            call.error_message = Some(format!("AI调用{}：{error:#}", call.id));
        }
    }
    // Preserve reported usage even when content/format validation failed.
    if let Some(body) = &call.response_json
        && let Some(usage) = client::usage(&body.0)
    {
        call.input_tokens = Some(usage.input_tokens);
        call.output_tokens = Some(usage.output_tokens);
        call.cached_input_tokens = usage.cached_input_tokens;
    }
    AiAuditRepository::finish_call(pool, &call).await?;
    Ok(AuditedReply {
        call_id: call.id,
        entries,
        result,
        usage: call
            .input_tokens
            .zip(call.output_tokens)
            .map(|(input_tokens, output_tokens)| client::Usage {
                input_tokens,
                output_tokens,
                cached_input_tokens: call.cached_input_tokens,
            }),
    })
}
