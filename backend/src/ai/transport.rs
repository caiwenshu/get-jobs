//! AI HTTP边界；独立ai_io日志输出脱敏请求与最终响应，剔除思考字段。
use crate::{error::DependencyError, model::AiConfig};
use anyhow::Result;
use serde_json::{Value, json};

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

fn log_json(event: &'static str, body: &Value, key: &str) {
    if !tracing::enabled!(target:"get_jobs::ai_io",tracing::Level::INFO) {
        return;
    }
    let body = redact(body, key).to_string();
    tracing::info!(target:"get_jobs::ai_io",event,body=%body,"AI交互JSON（密钥及思考字段已脱敏）");
}
pub(crate) fn redact(value: &Value, key: &str) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .filter_map(|(name, value)| {
                    if ["reasoning_content", "reasoning"].contains(&name.as_str()) {
                        return None;
                    }
                    if name == "thinking"
                        && value != &json!({"type":"disabled"})
                        && value != &json!({"type":"enabled"})
                    {
                        return None;
                    }
                    let value = if [
                        "authorization",
                        "api_key",
                        "access_token",
                        "cookie",
                        "set-cookie",
                    ]
                    .contains(&name.to_ascii_lowercase().as_str())
                    {
                        json!("[REDACTED]")
                    } else {
                        redact(value, key)
                    };
                    Some((
                        if key.is_empty() {
                            name.clone()
                        } else {
                            name.replace(key, "[REDACTED]")
                        },
                        value,
                    ))
                })
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(|v| redact(v, key)).collect()),
        Value::String(text) if !key.is_empty() => json!(text.replace(key, "[REDACTED]")),
        _ => value.clone(),
    }
}

pub(super) fn payload(config: &AiConfig, messages: Value, input: &Value) -> Value {
    let mut body = json!({"model":config.model,"messages":messages,"response_format":{"type":"json_object"},"stream":false});
    let extraction = input["purpose"] == "extract_resume_profile";
    let test = input["test"] == true;
    // 结构化提取与评分均使用最终JSON，不依赖服务商的思考输出。
    if reqwest::Url::parse(&config.base_url)
        .ok()
        .is_some_and(|u| u.host_str() == Some("api.deepseek.com"))
    {
        body["thinking"] = json!({"type":"disabled"});
        if extraction || test {
            body["max_tokens"] = json!(if test { 128 } else { 8192 });
        }
    }
    body
}

fn body_kind(bytes: &[u8]) -> &'static str {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return "non_utf8";
    };
    let text = text
        .trim_start()
        .trim_start_matches('\u{feff}')
        .trim_start();
    if text.is_empty() {
        "empty"
    } else if text.starts_with('<') {
        "html"
    } else if text.starts_with("data:") || text.starts_with("event:") || text.starts_with(':') {
        "sse"
    } else if text.starts_with('{') || text.starts_with('[') {
        "json_like"
    } else {
        "text"
    }
}

fn decode(bytes: &[u8], content_type: &str, status: u16) -> Result<Value> {
    let text = std::str::from_utf8(bytes)
        .unwrap_or("")
        .trim_start()
        .trim_start_matches('\u{feff}');
    let body:Value=serde_json::from_str(text).map_err(|error|{
        let description=match body_kind(bytes){"empty"=>"空响应","html"=>"HTML页面（可能来自服务商或代理）","sse"=>"SSE流式响应，与本次非流式请求不符","non_utf8"=>"非UTF-8响应",_=>"不完整或无效JSON"};
        DependencyError::new("AI_HTTP_NON_JSON",format!("AI接口外层返回{description}，HTTP {status}，类型{content_type}，{}字节，解析位置{}:{}；请检查AI地址、网关或网络",bytes.len(),error.line(),error.column()))
    })?;
    if body.get("error").is_some_and(|v| !v.is_null()) {
        return Err(DependencyError::new(
            "AI_PROVIDER_ERROR",
            "AI接口在成功HTTP响应中返回错误对象，请检查模型、权限及服务商状态",
        )
        .into());
    }
    Ok(body)
}

pub(super) async fn send(config: &AiConfig, key: &str, body: Value) -> Result<Value> {
    send_captured(config, key, body, &mut Capture::default()).await
}
#[derive(Default)]
pub(super) struct Capture {
    pub response: Option<Value>,
}
pub(super) async fn send_captured(
    config: &AiConfig,
    key: &str,
    body: Value,
    capture: &mut Capture,
) -> Result<Value> {
    let endpoint = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
    let started = std::time::Instant::now();
    tracing::info!(event="ai_request",%endpoint,model=%config.model,timeout_seconds=config.timeout_seconds,stream=false,thinking_disabled=body["thinking"]["type"]=="disabled","发送AI请求");
    log_json("ai_request_json", &body, key);
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(config.timeout_seconds))
        .build()?;
    let mut response=client.post(&endpoint).header(reqwest::header::ACCEPT,"application/json").header(reqwest::header::ACCEPT_ENCODING,"identity").bearer_auth(key).json(&body).send().await.map_err(|error|{
        let (code,message)=if error.is_timeout(){("AI_REQUEST_TIMEOUT",format!("连接AI服务或等待响应头超时（{}秒）",config.timeout_seconds))}else{("AI_REQUEST_FAILED","AI连接失败，请检查基础地址、代理和网络".into())};
        tracing::warn!(event="ai_http_failed",endpoint=%endpoint,code,elapsed_ms=started.elapsed().as_millis(),"AI请求未取得响应头");
        DependencyError::new(code,message)
    })?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.split(';').next())
        .map(str::trim)
        .filter(|h| {
            [
                "application/json",
                "application/problem+json",
                "text/event-stream",
                "text/html",
                "text/plain",
                "application/octet-stream",
            ]
            .contains(h)
        })
        .unwrap_or("other_or_missing")
        .to_string();
    let content_encoding = response
        .headers()
        .get(reqwest::header::CONTENT_ENCODING)
        .and_then(|h| h.to_str().ok())
        .map(str::trim)
        .filter(|h| ["identity", "gzip", "br", "deflate", "zstd"].contains(h))
        .unwrap_or(
            if response
                .headers()
                .contains_key(reqwest::header::CONTENT_ENCODING)
            {
                "other"
            } else {
                "identity"
            },
        );
    tracing::info!(event="ai_http_response",endpoint=%endpoint,http_status=status.as_u16(),content_type,content_encoding,elapsed_ms=started.elapsed().as_millis(),"AI接口已返回响应头");
    if !status.is_success() {
        let mut diagnostic = Vec::new();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while let Ok(Some(chunk)) = response.chunk().await {
                if diagnostic.len().saturating_add(chunk.len()) > 64 * 1024 {
                    break;
                }
                diagnostic.extend_from_slice(&chunk);
            }
        })
        .await;
        if let Ok(body) = serde_json::from_slice::<Value>(&diagnostic) {
            log_json("ai_error_response_json", &body, key);
            capture.response = Some(redact(&body, key));
        } else {
            tracing::warn!(
                event = "ai_error_response",
                http_status = status.as_u16(),
                body_bytes = diagnostic.len(),
                response_kind = body_kind(&diagnostic),
                "AI错误响应未取得完整JSON正文"
            );
        }
        let hint = match status.as_u16() {
            401 => "请检查密钥",
            403 => "请检查接口权限或访问限制",
            429 => "服务商限流或配额不足",
            300..=399 => "接口发生重定向，请检查基础地址",
            400 => "请检查模型名称和接口参数",
            500..=599 => "服务商或网关暂时异常",
            _ => "请检查AI服务配置",
        };
        return Err(DependencyError::new(
            "AI_HTTP_ERROR",
            format!("AI服务返回HTTP {}；{hint}", status.as_u16()),
        )
        .into());
    }
    if content_encoding != "identity" {
        return Err(DependencyError::new("AI_RESPONSE_ENCODING",format!("AI接口返回{content_encoding}编码，但本次请求已要求非压缩identity；请检查服务商或代理的响应编码")).into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk)=response.chunk().await.map_err(|error|{
        let code=if error.is_timeout(){"AI_RESPONSE_TIMEOUT"}else{"AI_RESPONSE_READ_FAILED"};
        tracing::warn!(event="ai_http_failed",endpoint=%endpoint,http_status=status.as_u16(),content_type,body_bytes=bytes.len(),elapsed_ms=started.elapsed().as_millis(),code,"AI响应正文读取失败");
        DependencyError::new(code,format!("AI响应正文{}（上限{}秒，HTTP {}，类型{}，已读取{}字节）；请检查服务商或代理连接",if error.is_timeout(){"读取超时"}else{"读取中断"},config.timeout_seconds,status.as_u16(),content_type,bytes.len()))
    })? {
        if bytes.len().saturating_add(chunk.len())>MAX_RESPONSE_BYTES {
            return Err(DependencyError::new("AI_RESPONSE_TOO_LARGE","AI响应超过2MiB上限，已停止解析；请检查服务或减少每批职位数").into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if let Ok(body) = serde_json::from_str::<Value>(
        std::str::from_utf8(&bytes)
            .unwrap_or("")
            .trim_start()
            .trim_start_matches('\u{feff}'),
    ) {
        log_json("ai_response_json", &body, key);
        capture.response = Some(redact(&body, key));
    }
    let result = decode(&bytes, &content_type, status.as_u16());
    tracing::info!(event="ai_http_body",endpoint=%endpoint,http_status=status.as_u16(),content_type,body_bytes=bytes.len(),response_kind=body_kind(&bytes),elapsed_ms=started.elapsed().as_millis(),success=result.is_ok(),"AI响应正文解析完成");
    result
}

#[cfg(test)]
#[path = "../../tests/unit/ai_transport.rs"]
mod tests;
