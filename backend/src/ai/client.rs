use crate::{
    ai::{engine::Assessment, resume_profile::Profile},
    error::DependencyError,
    model::{AiConfig, Job},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::Instrument;

pub const SYSTEM_PROMPT: &str = include_str!("../../prompts/matching-rules-v1.txt");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: Option<u64>,
}
#[derive(Default, Serialize)]
pub struct UsageTotals {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: Option<u64>,
    pub requests_with_usage: u32,
}
impl UsageTotals {
    pub fn include(&mut self, usage: Option<&Usage>) {
        if let Some(u) = usage {
            self.input_tokens = self.input_tokens.saturating_add(u.input_tokens);
            self.output_tokens = self.output_tokens.saturating_add(u.output_tokens);
            if let Some(cached) = u.cached_input_tokens {
                self.cached_input_tokens =
                    Some(self.cached_input_tokens.unwrap_or(0).saturating_add(cached));
            }
            self.requests_with_usage += 1;
        }
    }
}
pub struct Reply {
    pub request_id: String,
    pub text: String,
    pub usage: Option<Usage>,
    pub finish_reason: Option<String>,
}
impl Reply {
    pub fn validate_output(&self) -> Result<()> {
        let failure = match self.finish_reason.as_deref() {
            Some("length") => Some((
                "AI_OUTPUT_TRUNCATED",
                "AI生成达到输出上限，JSON可能被截断；请减少每批职位数或简化输入后重试",
            )),
            Some("content_filter") => Some((
                "AI_OUTPUT_FILTERED",
                "AI服务拦截了本次输出，未得到可用的JSON结果",
            )),
            Some("tool_calls") => Some((
                "AI_UNEXPECTED_TOOL_CALLS",
                "AI返回了工具调用，当前需要JSON文本结果",
            )),
            _ if self.text.trim().is_empty() => Some((
                "AI_EMPTY_CONTENT",
                "AI接口返回成功，但模型内容为空；未取得可校验的JSON结果",
            )),
            _ => None,
        };
        if let Some((code, message)) = failure {
            return Err(DependencyError::new(code, message).into());
        }
        Ok(())
    }
}
pub struct AssessmentReply {
    pub request_id: String,
    pub value: Value,
    pub usage: Option<Usage>,
}

pub(crate) fn usage(body: &Value) -> Option<Usage> {
    let u = body.get("usage")?;
    Some(Usage {
        input_tokens: u
            .get("prompt_tokens")
            .or_else(|| u.get("input_tokens"))?
            .as_u64()?,
        output_tokens: u
            .get("completion_tokens")
            .or_else(|| u.get("output_tokens"))?
            .as_u64()?,
        cached_input_tokens: u
            .pointer("/prompt_tokens_details/cached_tokens")
            .or_else(|| u.pointer("/input_tokens_details/cached_tokens"))
            .and_then(Value::as_u64),
    })
}

pub async fn request(config: &AiConfig, key: &str, system: &str, input: Value) -> Result<String> {
    let reply = request_measured(config, key, system, None, input).await?;
    reply.validate_output()?;
    Ok(reply.text)
}
pub async fn request_measured(
    config: &AiConfig,
    key: &str,
    system: &str,
    profile: Option<&Profile>,
    input: Value,
) -> Result<Reply> {
    let request_id = crate::model::id();
    let operation = if input["test"] == true {
        "connection_test"
    } else if input["purpose"] == "extract_resume_profile" {
        "resume_profile"
    } else {
        "job_matching"
    };
    let jobs = input["jobs"].as_array().map_or(0, Vec::len);
    let span = tracing::info_span!("ai_call",ai_request_id=%request_id,operation,model=%config.model,jobs,timeout_seconds=config.timeout_seconds);
    request_inner(config, key, system, profile, input, &request_id)
        .instrument(span)
        .await
        .map_err(|error| {
            let message = format!("AI调用{request_id}失败：{error}");
            if let Some(dependency) = error.downcast_ref::<DependencyError>() {
                DependencyError::new(dependency.code, message).into()
            } else {
                anyhow::anyhow!(message)
            }
        })
}
async fn request_inner(
    config: &AiConfig,
    key: &str,
    system: &str,
    profile: Option<&Profile>,
    input: Value,
    request_id: &str,
) -> Result<Reply> {
    let body = build_request(config, system, profile, &input);
    config.validate()?;
    crate::ai_keys::validate_key(key)?;
    let body = super::transport::send(config, key, body).await?;
    decode_reply(body, request_id)
}
pub(crate) fn build_request(
    config: &AiConfig,
    system: &str,
    profile: Option<&Profile>,
    input: &Value,
) -> Value {
    let content = if let Some(profile) = profile {
        // Serialize the stable profile before changing job data for optional provider prefix caching.
        format!(
            "{{\"resume_profile\":{},\"batch\":{input}}}",
            profile.wire()
        )
    } else {
        input.to_string()
    };
    let messages = json!([{"role":"system","content":system},{"role":"user","content":content}]);
    super::transport::payload(config, messages, input)
}
pub(crate) fn decode_reply(body: Value, request_id: &str) -> Result<Reply> {
    let message = body
        .pointer("/choices/0/message")
        .filter(|v| v.is_object())
        .ok_or_else(|| {
            DependencyError::new(
                "AI_RESPONSE_SCHEMA",
                "AI接口JSON缺少choices[0].message；请确认是Chat Completions兼容接口",
            )
        })?;
    let text = match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) => String::new(),
        _ => {
            return Err(DependencyError::new(
                "AI_RESPONSE_SCHEMA",
                "AI接口未返回文本content字段；请检查接口协议",
            )
            .into());
        }
    };
    let finish_reason = body
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        .map(|v| {
            if ["stop", "length", "content_filter", "tool_calls"].contains(&v) {
                v
            } else {
                "other"
            }
            .to_string()
        });
    tracing::info!(
        event = "ai_model_output",
        content_chars = text.chars().count(),
        finish_reason,
        has_usage = usage(&body).is_some(),
        "AI最终结果字段已读取，最终响应JSON见ai_io日志"
    );
    Ok(Reply {
        request_id: request_id.into(),
        text,
        usage: usage(&body),
        finish_reason,
    })
}
pub async fn assess(
    config: &AiConfig,
    key: &str,
    profile: &Profile,
    jobs: &[Job],
) -> Result<AssessmentReply> {
    let items = super::evidence::items(jobs)?;
    let response = request_measured(
        config,
        key,
        &super::evidence::system(SYSTEM_PROMPT),
        Some(profile),
        json!({"as_of":chrono::Utc::now().date_naive(),"jobs":items}),
    )
    .await?;
    response.validate_output()?;
    let value: Value = serde_json::from_str(&response.text)
        .context("AI 必须返回 JSON 对象，不能包含 Markdown 代码块")?;
    ensure!(
        value.get("results").and_then(Value::as_array).is_some(),
        "AI 缺少 results 数组"
    );
    Ok(AssessmentReply {
        request_id: response.request_id,
        value,
        usage: response.usage,
    })
}
pub fn result_for(value: &Value, job_id: &str, allowed: &[String]) -> Result<Assessment> {
    Ok(serde_json::from_value(result_entry(
        value, job_id, allowed,
    )?)?)
}
pub fn grounded_result_for(
    value: &Value,
    job: &Job,
    allowed: &[String],
    profile: &Profile,
) -> Result<Assessment> {
    let result = super::evidence::resolve(result_entry(value, &job.id, allowed)?, profile, job)?;
    serde_json::from_value(result).context("AI评分字段不符合约定")
}
fn result_entry(value: &Value, job_id: &str, allowed: &[String]) -> Result<Value> {
    let results = value["results"].as_array().context("结果不是数组")?;
    ensure!(results.len() <= allowed.len(), "AI 返回额外职位");
    ensure!(
        results.iter().all(|r| r["job_id"]
            .as_str()
            .is_some_and(|id| allowed.iter().any(|a| a == id))),
        "AI 返回未知职位标识"
    );
    let found: Vec<_> = results
        .iter()
        .filter(|r| r["job_id"].as_str() == Some(job_id))
        .collect();
    ensure!(found.len() == 1, "职位结果缺失或重复");
    let mut result = found[0].clone();
    // Some providers add this empty advisory member outside the agreed schema.
    // Ignore only the known null annotation, never unknown substantive fields,
    // nested members, or required scoring data. The captured reply stays intact.
    if result.get("education_checks_note") == Some(&Value::Null) {
        result
            .as_object_mut()
            .unwrap()
            .remove("education_checks_note");
        tracing::info!(
            event = "ai_empty_annotation_ignored",
            job_id,
            field = "education_checks_note",
            "忽略已知的空说明字段，不参与评分；原始AI响应保留在审计中"
        );
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../../tests/unit/ai.rs"]
mod tests;
