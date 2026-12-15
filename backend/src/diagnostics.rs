//! A separate, bounded diagnostics stream. Never copy the ordinary logs or AI audit bodies.
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_subscriber::{Layer, layer::Context as LayerContext, registry::LookupSpan};

const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_FILES: usize = 14;
const MAX_EVENTS: usize = 5000;
const MAX_RECORD: usize = 8192;
type Fields = BTreeMap<String, Value>;
pub type Exporter =
    Arc<dyn Fn(Bundle) -> BoxFuture<'static, Result<Option<PathBuf>>> + Send + Sync>;

#[derive(Clone, Serialize)]
pub struct RuntimeInfo {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub os_version: Option<String>,
    pub browser_version: Option<String>,
    pub build_epoch: Option<u64>,
}
impl RuntimeInfo {
    pub fn current() -> Self {
        Self {
            app_version: env!("CARGO_PKG_VERSION").into(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            os_version: None,
            browser_version: None,
            build_epoch: None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub time: DateTime<Utc>,
    pub level: String,
    pub source: String,
    pub line: u32,
    pub event: String,
    pub fields: Fields,
}
#[derive(Serialize)]
pub struct Bundle {
    pub format_version: u32,
    pub export_id: String,
    pub created_at: DateTime<Utc>,
    pub runtime: RuntimeInfo,
    pub database: &'static str,
    pub schema_version: Option<i64>,
    pub browser_engine: &'static str,
    pub hours_requested: u32,
    pub truncated: bool,
    pub skipped_records: u64,
    pub recording_errors: u64,
    pub excludes: &'static [&'static str],
    pub events: Vec<Entry>,
}
impl Bundle {
    pub fn filename(&self) -> String {
        format!(
            "get-jobs-diagnostics-{}-{}.json",
            self.created_at.format("%Y%m%d-%H%M%S"),
            self.export_id
        )
    }
}
struct Sink {
    file: Option<File>,
    bytes: u64,
}
struct Inner {
    directory: PathBuf,
    runtime: RuntimeInfo,
    sink: Mutex<Sink>,
    errors: AtomicU64,
}
#[derive(Clone)]
pub struct Recorder(Arc<Inner>);
impl Recorder {
    pub fn new(directory: PathBuf, mut runtime: RuntimeInfo) -> Result<Self> {
        std::fs::create_dir_all(&directory)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        }
        runtime.os_version = runtime.os_version.filter(|v| version(v));
        runtime.browser_version = runtime.browser_version.filter(|v| version(v));
        ensure!(
            runtime.app_version.len() <= 40
                && runtime
                    .app_version
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".+-".contains(c)),
            "版本标识无效"
        );
        ensure!(
            runtime.os == std::env::consts::OS && runtime.arch == std::env::consts::ARCH,
            "诊断运行环境标识无效"
        );
        Ok(Self(Arc::new(Inner {
            directory,
            runtime,
            sink: Mutex::new(Sink {
                file: None,
                bytes: 0,
            }),
            errors: AtomicU64::new(0),
        })))
    }
    fn files(&self) -> Result<Vec<PathBuf>> {
        let mut paths = Vec::new();
        for entry in std::fs::read_dir(&self.0.directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if diagnostic_filename(&name) && entry.file_type()?.is_file() {
                paths.push(entry.path());
            }
        }
        paths.sort();
        Ok(paths)
    }
    fn append(&self, entry: &Entry) {
        let result = (|| -> Result<()> {
            let mut bytes = serde_json::to_vec(entry)?;
            bytes.push(b'\n');
            ensure!(bytes.len() <= MAX_RECORD, "诊断条目超长");
            let mut sink = self
                .0
                .sink
                .lock()
                .map_err(|_| anyhow::anyhow!("诊断写入锁不可用"))?;
            if sink.file.is_none() || sink.bytes + bytes.len() as u64 > MAX_FILE {
                sink.file.take();
                let path = self.0.directory.join(format!(
                    "diagnostic-{:020}-{}.jsonl",
                    Utc::now().timestamp_millis(),
                    crate::model::id()
                ));
                sink.file = Some(create_private(&path)?);
                sink.bytes = 0;
                let files = self.files()?;
                for old in files.iter().take(files.len().saturating_sub(MAX_FILES)) {
                    std::fs::remove_file(old)?;
                }
            }
            sink.file
                .as_mut()
                .context("诊断文件未打开")?
                .write_all(&bytes)?;
            sink.bytes += bytes.len() as u64;
            Ok(())
        })();
        if result.is_err() {
            self.0.errors.fetch_add(1, Ordering::Relaxed);
        }
    }
    /// Reapply the field allowlist when reading persisted records.
    pub fn snapshot(&self) -> Result<Bundle> {
        let _guard = self
            .0
            .sink
            .lock()
            .map_err(|_| anyhow::anyhow!("诊断读取锁不可用"))?;
        let now = Utc::now();
        let cutoff = now - chrono::Duration::hours(72);
        let mut events = VecDeque::new();
        let mut skipped = 0;
        let mut truncated = false;
        for path in self.files()? {
            let file = File::open(path)?;
            if file.metadata()?.len() > MAX_FILE {
                skipped += 1;
                continue;
            }
            let mut reader = BufReader::new(file.take(MAX_FILE));
            loop {
                let mut line = Vec::new();
                let n = reader
                    .by_ref()
                    .take((MAX_RECORD + 1) as u64)
                    .read_until(b'\n', &mut line)?;
                if n == 0 {
                    break;
                }
                if n > MAX_RECORD {
                    skipped += 1;
                    break;
                }
                let Ok(mut entry) = serde_json::from_slice::<Entry>(&line) else {
                    skipped += 1;
                    continue;
                };
                if entry.time < cutoff || entry.time > now + chrono::Duration::minutes(1) {
                    continue;
                }
                if !safe_source(&entry.source)
                    || !matches!(entry.level.as_str(), "ERROR" | "WARN" | "INFO")
                {
                    skipped += 1;
                    continue;
                }
                entry.fields = entry
                    .fields
                    .into_iter()
                    .filter_map(|(k, v)| safe_value(&k, v).map(|v| (k, v)))
                    .collect();
                if !event_name(&entry.event) {
                    entry.event = "other_event".into();
                }
                events.push_back(entry);
                if events.len() > MAX_EVENTS {
                    events.pop_front();
                    truncated = true;
                }
            }
        }
        Ok(Bundle {
            format_version: 1,
            export_id: crate::model::id(),
            created_at: now,
            runtime: self.0.runtime.clone(),
            database: "sqlite",
            schema_version: None,
            browser_engine: "cdp",
            hours_requested: 72,
            truncated,
            skipped_records: skipped,
            recording_errors: self.0.errors.load(Ordering::Relaxed),
            excludes: &[
                "raw_logs",
                "database",
                "resume",
                "job_description",
                "chat",
                "greeting",
                "ai_request_response",
                "cookies",
                "credentials",
                "absolute_paths",
                "url_queries",
            ],
            events: events.into(),
        })
    }
}
pub fn write_export(path: &Path, bundle: &Bundle) -> Result<()> {
    let mut file = create_private(path).context("无法保存诊断文件；请选一个未使用的文件名")?;
    serde_json::to_writer_pretty(&mut file, bundle)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}
fn create_private(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}
fn diagnostic_filename(name: &str) -> bool {
    let Some(value) = name
        .strip_prefix("diagnostic-")
        .and_then(|s| s.strip_suffix(".jsonl"))
    else {
        return false;
    };
    let Some((stamp, id)) = value.split_once('-') else {
        return false;
    };
    stamp.len() == 20
        && stamp.chars().all(|c| c.is_ascii_digit())
        && uuid::Uuid::parse_str(id).is_ok()
}
fn safe_source(value: &str) -> bool {
    matches!(
        value,
        "get_jobs"
            | "get_jobs_desktop"
            | "get_jobs::common::request_log"
            | "get_jobs::common::error"
            | "get_jobs::service::browser"
            | "get_jobs::service::management"
            | "get_jobs::service::browser_security"
            | "get_jobs::service::chrome_cdp"
            | "get_jobs::service::tasks"
            | "get_jobs::service::browser_recovery"
            | "get_jobs::service::collection_data"
            | "get_jobs::service::boss_delivery"
            | "get_jobs::service::webdriver"
            | "get_jobs::service::verification"
            | "get_jobs::service::browser_log"
            | "get_jobs::ai::client"
            | "get_jobs::ai::runner"
            | "get_jobs::ai::matching"
            | "get_jobs::ai::resume_profile"
            | "get_jobs::ai::transport"
    )
}
fn event_name(value: &str) -> bool {
    matches!(
        value,
        "ai_error_response"
            | "ai_http_failed"
            | "ai_http_response"
            | "ai_model_output"
            | "boss_delivery_step"
            | "boss_delivery_step_begin"
            | "boss_delivery_step_failed"
            | "boss_salary_search_plan"
            | "browser_check"
            | "browser_close_requested"
            | "browser_company_unavailable"
            | "browser_detail_fields"
            | "browser_detail_incomplete"
            | "browser_location_unavailable"
            | "browser_monitor"
            | "browser_navigation"
            | "browser_page"
            | "browser_recruiter_unavailable"
            | "browser_salary_unavailable"
            | "browser_step"
            | "browser_verification"
            | "delivery_content_changed"
            | "delivery_recipient_mismatch"
            | "desktop_resource_check"
            | "desktop_start_failed"
            | "desktop_start_stage"
            | "log"
            | "other_event"
            | "profile_keywords_filtered"
            | "salary_check"
            | "score_batch_finished"
            | "score_batch_started"
            | "score_dimension_adjusted"
            | "score_evidence_adjusted"
            | "score_job_completed"
            | "score_job_failed"
            | "server_shutdown"
            | "ai_empty_annotation_ignored"
    )
}
/// A per-layer filter; must not disable the separate developer text log layer.
pub fn recording_enabled(metadata: &Metadata<'_>) -> bool {
    safe_source(metadata.target())
        && (metadata.is_span()
            || matches!(
                *metadata.level(),
                tracing::Level::ERROR | tracing::Level::WARN | tracing::Level::INFO
            ))
}
fn version(value: &str) -> bool {
    !value.is_empty() && value.len() < 40 && value.chars().all(|c| c.is_ascii_digit() || c == '.')
}
fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
fn numeric(name: &str) -> bool {
    matches!(
        name,
        "duration_ms"
            | "elapsed_ms"
            | "status"
            | "http_status"
            | "batch_no"
            | "jobs"
            | "succeeded"
            | "failed"
            | "step_id"
            | "parent_step_id"
            | "timeout_seconds"
            | "content_chars"
            | "body_bytes"
            | "input_tokens"
            | "output_tokens"
            | "cached_input_tokens"
            | "custom_match_count"
            | "custom_confirmed_count"
            | "custom_pending_count"
            | "custom_failed_count"
            | "outgoing_count"
            | "dialog_count"
            | "build_epoch"
    )
}
fn flag(name: &str) -> bool {
    matches!(
        name,
        "success"
            | "has_usage"
            | "thinking_disabled"
            | "popup"
            | "custom_dispatched"
            | "browser_present"
            | "frontend_present"
            | "platform_default"
    )
}
fn code(value: &str) -> bool {
    matches!(
        value,
        "AI_HTTP_ERROR"
            | "AI_HTTP_NON_JSON"
            | "AI_PROVIDER_ERROR"
            | "AI_REQUEST_FAILED"
            | "AI_REQUEST_TIMEOUT"
            | "AI_RESPONSE_ENCODING"
            | "AI_RESPONSE_READ_FAILED"
            | "AI_RESPONSE_TIMEOUT"
            | "AI_RESPONSE_TOO_LARGE"
            | "AI_RESULT_INVALID"
            | "AI_OUTPUT_TRUNCATED"
            | "ASSESSMENT_INVALID"
            | "ALREADY_EXISTS"
            | "DATABASE_UNAVAILABLE"
            | "INVALID_ARGUMENT"
            | "NOT_IMPLEMENTED"
            | "PERMISSION_DENIED"
            | "RESOURCE_NOT_FOUND"
            | "UPSTREAM_UNAVAILABLE"
            | "BOSS_INVALID_JOB_DATA"
            | "BOSS_SECURITY_VERIFICATION_REQUIRED"
            | "BROWSER_CLOSED"
            | "CDP_COMMAND_FAILED"
            | "CDP_CONNECT_TIMEOUT"
            | "CDP_INVALID_RESPONSE"
            | "CDP_TIMEOUT"
            | "CHROME_PROFILE_IN_USE"
            | "CHROME_RECOVERY_FAILED"
            | "CHROME_START_FAILED"
            | "WEBDRIVER_BROWSER_CLOSED"
            | "WEBDRIVER_CHROME_EXITED"
            | "WEBDRIVER_CHROME_MISSING"
            | "WEBDRIVER_COMMAND_FAILED"
            | "WEBDRIVER_INVALID_RESPONSE"
            | "WEBDRIVER_NAVIGATION_FAILED"
            | "WEBDRIVER_NAVIGATION_MONITOR_FAILED"
            | "WEBDRIVER_PAGE_BLANK"
            | "WEBDRIVER_PROFILE_IN_USE"
            | "WEBDRIVER_RECOVERY_FAILED"
            | "WEBDRIVER_SCRIPT_FAILED"
            | "WEBDRIVER_SESSION_FAILED"
            | "WEBDRIVER_TIMEOUT"
            | "WEBDRIVER_UNAVAILABLE"
            | "WEBDRIVER_VERSION_MISMATCH"
            | "TASK_CANCELLED"
            | "TASK_FAILED"
            | "DESKTOP_START_FAILED"
            | "OTHER"
    )
}
fn safe_value(name: &str, value: Value) -> Option<Value> {
    if numeric(name) {
        return value.as_u64().map(Value::from);
    }
    if flag(name) {
        return value.as_bool().map(Value::from);
    }
    let text = value.as_str()?;
    if matches!(
        name,
        "request_id"
            | "task_id"
            | "account_id"
            | "browser_id"
            | "ai_request_id"
            | "attempt_id"
            | "job_id"
            | "match_id"
    ) {
        return uuid::Uuid::parse_str(text)
            .ok()
            .map(|v| Value::String(v.to_string()));
    }
    if name == "event" {
        return Some(Value::String(
            if event_name(text) {
                text
            } else {
                "other_event"
            }
            .into(),
        ));
    }
    if matches!(name, "step" | "stage" | "expected_state") && identifier(text) {
        return Some(value);
    }
    if matches!(name, "code" | "error_code") {
        return Some(Value::String(
            if code(text) { text } else { "OTHER" }.into(),
        ));
    }
    if name == "browser_version" {
        let v = text.strip_prefix("Chrome/").unwrap_or(text);
        return version(v).then(|| Value::String(v.into()));
    }
    if name == "path" {
        return Some(Value::String(route(text)));
    }
    let allowed = match name {
        "operation" => matches!(text, "connection_test" | "resume_profile" | "job_matching"),
        "method" => matches!(
            text,
            "GET" | "HEAD" | "POST" | "PUT" | "DELETE" | "PATCH" | "OPTIONS"
        ),
        "kind" => matches!(text, "collect" | "score" | "deliver"),
        "browser_engine" => matches!(text, "cdp" | "webdriver"),
        "page_kind" => matches!(
            text,
            "blank"
                | "verification"
                | "unknown"
                | "other"
                | "home"
                | "job_list"
                | "login"
                | "job_detail"
        ),
        "ready_state" => matches!(text, "unknown" | "loading" | "interactive" | "complete"),
        "login_state" => matches!(
            text,
            "unknown"
                | "logged_in"
                | "login_required"
                | "verification"
                | "browser_closed"
                | "unchecked"
        ),
        "state" | "delivery_state" | "result" => matches!(
            text,
            "running"
                | "waiting_verification"
                | "completed"
                | "failed"
                | "cancelled"
                | "interrupted"
                | "reserved"
                | "attempting"
                | "sent"
                | "unknown"
                | "existing"
                | "waiting"
                | "ready"
                | "success"
                | "succeeded"
                | "stopping"
                | "ok"
                | "error"
                | "timeout"
        ),
        "finish_reason" => matches!(
            text,
            "stop" | "length" | "tool_calls" | "content_filter" | "unknown"
        ),
        "response_kind" => matches!(
            text,
            "empty" | "html" | "sse" | "json_like" | "text" | "non_utf8"
        ),
        _ => false,
    };
    allowed.then_some(value)
}
fn route(path: &str) -> String {
    let clean = path.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<_> = clean.split('/').collect();
    const ROUTES: &[&str] = &[
        "/api/bootstrap",
        "/api/accounts",
        "/api/accounts/{id}",
        "/api/accounts/{id}/login",
        "/api/accounts/{id}/login-status",
        "/api/accounts/{id}/browser/close",
        "/api/accounts/{id}/collection-data",
        "/api/resumes",
        "/api/resumes/{id}/profile",
        "/api/settings",
        "/api/settings/ai",
        "/api/settings/rules",
        "/api/ai/test",
        "/api/ai/keys",
        "/api/score-audits",
        "/api/score-audits/{id}",
        "/api/score-audits/{id}/review",
        "/api/ai/prompts",
        "/api/ai/prompts/{id}/activate",
        "/api/blacklists",
        "/api/blacklists/{id}",
        "/api/jobs",
        "/api/jobs/{id}",
        "/api/tasks",
        "/api/tasks/{id}/stop",
        "/api/tasks/{id}/continue",
        "/api/tasks/{id}/browser/focus",
        "/api/tasks/{id}/events",
        "/api/stats",
        "/api/delivery",
        "/api/delivery/{id}/resolve",
        "/api/desktop",
        "/api/desktop/ai-key",
        "/api/desktop/backup",
        "/api/desktop/diagnostics/export",
    ];
    for template in ROUTES {
        let parts: Vec<_> = template.split('/').collect();
        if parts.len() == segments.len()
            && parts
                .iter()
                .zip(&segments)
                .all(|(p, s)| *p == "{id}" && !s.is_empty() || p == s)
        {
            return (*template).into();
        }
    }
    "/other".into()
}
struct Visitor(Fields);
impl Visitor {
    fn keep(&mut self, field: &Field, value: Value) {
        if let Some(value) = safe_value(field.name(), value) {
            self.0.insert(field.name().into(), value);
        }
    }
}
impl Visit for Visitor {
    fn record_u64(&mut self, f: &Field, v: u64) {
        self.keep(f, Value::from(v));
    }
    fn record_i64(&mut self, f: &Field, v: i64) {
        if v >= 0 {
            self.keep(f, Value::from(v));
        }
    }
    fn record_bool(&mut self, f: &Field, v: bool) {
        self.keep(f, Value::from(v));
    }
    fn record_str(&mut self, f: &Field, v: &str) {
        if v.len() < 2048 {
            self.keep(f, Value::String(v.into()));
        }
    }
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        if !(numeric(f.name())
            || flag(f.name())
            || matches!(
                f.name(),
                "request_id"
                    | "task_id"
                    | "account_id"
                    | "browser_id"
                    | "ai_request_id"
                    | "attempt_id"
                    | "job_id"
                    | "match_id"
                    | "event"
                    | "step"
                    | "stage"
                    | "expected_state"
                    | "code"
                    | "error_code"
                    | "browser_version"
                    | "path"
                    | "method"
                    | "kind"
                    | "browser_engine"
                    | "page_kind"
                    | "ready_state"
                    | "login_state"
                    | "state"
                    | "delivery_state"
                    | "result"
                    | "finish_reason"
                    | "response_kind"
                    | "operation"
            ))
        {
            return;
        }
        let raw = format!("{v:?}");
        if raw.len() > 2048 {
            return;
        }
        let raw = raw
            .strip_prefix("Some(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(&raw);
        let raw = raw
            .strip_prefix("String(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(raw);
        if numeric(f.name()) {
            if let Ok(n) = raw.parse::<u64>() {
                self.keep(f, Value::from(n));
            }
        } else if flag(f.name()) {
            if let Ok(b) = raw.parse::<bool>() {
                self.keep(f, Value::from(b));
            }
        } else {
            self.keep(f, Value::String(raw.trim_matches('"').into()));
        }
    }
}
#[derive(Clone)]
struct SpanFields(Fields);
impl<S> Layer<S> for Recorder
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: LayerContext<'_, S>) {
        if !recording_enabled(attrs.metadata()) {
            return;
        }
        if let Some(span) = ctx.span(id) {
            let mut v = Visitor(Fields::new());
            attrs.record(&mut v);
            span.extensions_mut().insert(SpanFields(v.0));
        }
    }
    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: LayerContext<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let mut ext = span.extensions_mut();
            if let Some(fields) = ext.get_mut::<SpanFields>() {
                let mut v = Visitor(Fields::new());
                values.record(&mut v);
                fields.0.extend(v.0);
            }
        }
    }
    fn on_event(&self, event: &Event<'_>, ctx: LayerContext<'_, S>) {
        let metadata = event.metadata();
        if !recording_enabled(metadata) {
            return;
        }
        let mut fields = Fields::new();
        if let Some(scope) = ctx.event_scope(event) {
            for span in scope.from_root() {
                if let Some(values) = span.extensions().get::<SpanFields>() {
                    fields.extend(values.0.clone());
                }
            }
        }
        let mut v = Visitor(Fields::new());
        event.record(&mut v);
        fields.extend(v.0);
        if let Some(epoch) = self.0.runtime.build_epoch {
            fields.insert("build_epoch".into(), Value::from(epoch));
        }
        let name = fields
            .remove("event")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "log".into());
        self.append(&Entry {
            time: Utc::now(),
            level: metadata.level().to_string(),
            source: metadata.target().into(),
            line: metadata.line().unwrap_or(0),
            event: name,
            fields,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::{filter::filter_fn, layer::SubscriberExt};

    struct Temporary(PathBuf);
    impl Temporary {
        fn new() -> Self {
            Self(
                std::env::temp_dir()
                    .join(format!("get-jobs-diagnostics-test-{}", crate::model::id())),
            )
        }
        fn recorder(&self) -> Recorder {
            Recorder::new(self.0.clone(), RuntimeInfo::current()).unwrap()
        }
    }
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[derive(Clone)]
    struct AllEvents(Arc<AtomicU64>);
    impl<S: Subscriber> Layer<S> for AllEvents {
        fn on_event(&self, _: &Event<'_>, _: LayerContext<'_, S>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[test]
    fn export_keeps_correlations_but_excludes_business_text_and_does_not_filter_other_layers() {
        let temp = Temporary::new();
        let recorder = temp.recorder();
        let all = AllEvents(Arc::new(AtomicU64::new(0)));
        let subscriber = tracing_subscriber::registry()
            .with(all.clone())
            .with(recorder.clone().with_filter(filter_fn(recording_enabled)));
        let request = crate::model::id();
        let task = crate::model::id();
        let attempt = crate::model::id();
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!(target: "get_jobs::common::request_log", "http_request",
                request_id=%request, method="POST", path="/api/accounts/private-user-id/login?token=DO_NOT_SHARE_TOKEN");
            let _guard = span.enter();
            let job = tracing::info_span!(target: "get_jobs::service::tasks", "job_task", task_id=%task, kind="deliver");
            let _job_guard = job.enter();
            tracing::warn!(target: "get_jobs::service::boss_delivery", event="boss_delivery_step",
                attempt_id=%attempt, step="receipt", state=?serde_json::json!("waiting"),
                custom_pending_count=Some(1_u64), custom_dispatched=Some(true),
                duration_ms=21, error_code="TASK_FAILED", actual_url="https://secret.invalid/?cookie=DO_NOT_SHARE_COOKIE",
                error="DO_NOT_SHARE_ERROR", body="DO_NOT_SHARE_RESUME", reason="DO_NOT_SHARE_CHAT",
                data_dir="/Users/DO_NOT_SHARE_PATH", "DO_NOT_SHARE_GREETING");
            tracing::info!(target: "get_jobs::ai_io", event="ai_request", body="DO_NOT_SHARE_CV_JD_KEY");
            tracing::debug!(target: "get_jobs::service::tasks", body="DO_NOT_SHARE_DEBUG");
            tracing::warn!(target: "external_dependency", body="DO_NOT_SHARE_EXTERNAL");
        });
        assert_eq!(
            all.0.load(Ordering::Relaxed),
            4,
            "diagnostics must not globally suppress developer logs"
        );
        let bundle = recorder.snapshot().unwrap();
        assert_eq!(bundle.events.len(), 1);
        let event = &bundle.events[0];
        assert_eq!(event.event, "boss_delivery_step");
        assert_eq!(event.fields["request_id"], request);
        assert_eq!(event.fields["task_id"], task);
        assert_eq!(event.fields["attempt_id"], attempt);
        assert_eq!(event.fields["path"], "/api/accounts/{id}/login");
        assert_eq!(event.fields["custom_pending_count"], 1);
        assert_eq!(event.fields["custom_dispatched"], true);
        assert_eq!(event.fields["state"], "waiting");
        let json = serde_json::to_string(&bundle).unwrap();
        assert!(!json.contains("DO_NOT_SHARE"));
        assert!(!json.contains("private-user-id"));
        assert_eq!(
            temp.recorder().snapshot().unwrap().events.len(),
            1,
            "records survive restart"
        );
        let path = temp.0.join(bundle.filename());
        write_export(&path, &bundle).unwrap();
        assert!(
            write_export(&path, &bundle).is_err(),
            "never overwrite an existing user file"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
    fn entry() -> Entry {
        Entry {
            time: Utc::now(),
            level: "WARN".into(),
            source: "get_jobs::service::tasks".into(),
            line: 1,
            event: "log".into(),
            fields: Fields::new(),
        }
    }
    #[test]
    fn export_revalidates_persisted_files_and_ignores_unrelated_files_and_symlinks() {
        let temp = Temporary::new();
        let recorder = temp.recorder();
        let mut unsafe_entry = entry();
        unsafe_entry.event = "DO_NOT_SHARE_EVENT".into();
        unsafe_entry
            .fields
            .insert("body".into(), Value::String("DO_NOT_SHARE_BODY".into()));
        unsafe_entry
            .fields
            .insert("request_id".into(), Value::String("DO_NOT_SHARE_ID".into()));
        unsafe_entry.fields.insert(
            "error_code".into(),
            Value::String("DO_NOT_SHARE_CODE".into()),
        );
        unsafe_entry
            .fields
            .insert("duration_ms".into(), Value::from(34));
        recorder.append(&unsafe_entry);
        let files = recorder.files().unwrap();
        let mut f = OpenOptions::new().append(true).open(&files[0]).unwrap();
        writeln!(f, "not JSON DO_NOT_SHARE_CORRUPT").unwrap();
        let mut stale = entry();
        stale.time -= chrono::Duration::hours(73);
        writeln!(f, "{}", serde_json::to_string(&stale).unwrap()).unwrap();
        let mut bad_source = entry();
        bad_source.source = "get_jobs_DO_NOT_SHARE_SOURCE".into();
        writeln!(f, "{}", serde_json::to_string(&bad_source).unwrap()).unwrap();
        writeln!(f, "{}", "x".repeat(MAX_RECORD + 1)).unwrap();
        let foreign = temp.0.join("private.log");
        std::fs::write(&foreign, "DO_NOT_SHARE_RAW_LOG").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            &foreign,
            temp.0.join(format!(
                "diagnostic-{:020}-{}.jsonl",
                Utc::now().timestamp_millis(),
                crate::model::id()
            )),
        )
        .unwrap();
        let bundle = recorder.snapshot().unwrap();
        assert_eq!(bundle.events.len(), 1);
        assert_eq!(bundle.skipped_records, 3);
        assert_eq!(bundle.events[0].fields["duration_ms"], 34);
        assert_eq!(bundle.events[0].fields["error_code"], "OTHER");
        assert!(
            !serde_json::to_string(&bundle)
                .unwrap()
                .contains("DO_NOT_SHARE")
        );
    }
    #[test]
    fn recording_and_export_are_bounded_and_preserve_latest_events() {
        let temp = Temporary::new();
        let recorder = temp.recorder();
        // Existing rotated records must be bounded too; unrelated files are never removed.
        for n in 0..MAX_FILES + 2 {
            std::fs::write(
                temp.0
                    .join(format!("diagnostic-{n:020}-{}.jsonl", crate::model::id())),
                "",
            )
            .unwrap();
        }
        std::fs::write(temp.0.join("keep-me.txt"), "not a log").unwrap();
        let mut item = entry();
        for n in 0..MAX_EVENTS + 2 {
            item.fields.insert("duration_ms".into(), Value::from(n));
            recorder.append(&item);
        }
        // Force rotation without generating megabytes of synthetic business content.
        recorder.0.sink.lock().unwrap().bytes = MAX_FILE;
        recorder.append(&item);
        assert!(recorder.files().unwrap().len() <= MAX_FILES);
        assert!(
            recorder
                .files()
                .unwrap()
                .iter()
                .all(|p| p.metadata().unwrap().len() <= MAX_FILE)
        );
        assert!(temp.0.join("keep-me.txt").exists());
        let bundle = recorder.snapshot().unwrap();
        assert!(bundle.truncated);
        assert_eq!(bundle.events.len(), MAX_EVENTS);
        assert_eq!(
            bundle.events.last().unwrap().fields["duration_ms"],
            MAX_EVENTS + 1
        );
        assert_eq!(bundle.recording_errors, 0);
    }
}
