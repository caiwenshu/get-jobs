//! Structured browser diagnostics. Never retain URL queries, fragments or page contents.
use crate::{error::DependencyError, model::id};
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

static NEXT_STEP: AtomicU64 = AtomicU64::new(1);

pub(super) fn safe_url(raw: &str) -> String {
    if raw == "about:blank" {
        return raw.into();
    }
    let Ok(url) = reqwest::Url::parse(raw) else {
        return "unknown".into();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return "unknown".into();
    }
    format!(
        "{}{}",
        url.origin().ascii_serialization(),
        url.path().chars().take(512).collect::<String>()
    )
}

fn page_kind(raw: &str) -> &'static str {
    if raw == "about:blank" {
        return "blank";
    }
    if super::browser_security::security_path(raw).is_some() {
        return "verification";
    }
    let Ok(url) = reqwest::Url::parse(raw) else {
        return "unknown";
    };
    if url.host_str() != Some("www.zhipin.com") {
        return "other";
    }
    match url.path().trim_end_matches('/') {
        "" => "home",
        "/web/geek/job" | "/web/geek/jobs" => "job_list",
        path if path.starts_with("/web/user") => "login",
        path if path.starts_with("/job_detail/") => "job_detail",
        _ => "other",
    }
}

#[derive(Clone, Serialize)]
pub(super) struct PageSnapshot {
    pub actual_url: String,
    pub page_kind: &'static str,
    pub ready_state: String,
    pub login_state: String,
}
impl Default for PageSnapshot {
    fn default() -> Self {
        Self {
            actual_url: "unknown".into(),
            page_kind: "unknown",
            ready_state: "unknown".into(),
            login_state: "unknown".into(),
        }
    }
}
#[derive(Clone, Serialize)]
struct StepInfo {
    step_id: u64,
    parent_step_id: Option<u64>,
    step: &'static str,
    operation: String,
    expected_state: &'static str,
    expected_url: String,
}
#[derive(Default)]
struct State {
    task_id: Option<String>,
    page: PageSnapshot,
    active: Option<StepInfo>,
    failure: Option<Value>,
}
pub(super) struct BrowserLog {
    browser_id: String,
    state: Mutex<State>,
}
impl Default for BrowserLog {
    fn default() -> Self {
        Self {
            browser_id: id(),
            state: Mutex::new(State::default()),
        }
    }
}
impl BrowserLog {
    pub fn begin_task(&self, task_id: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.task_id = Some(task_id.into());
            state.failure = None;
        }
    }
    pub fn failure_for(&self, task_id: &str) -> Option<Value> {
        let state = self.state.lock().ok()?;
        (state.task_id.as_deref() == Some(task_id))
            .then(|| state.failure.clone())
            .flatten()
    }
    pub fn step(
        self: &Arc<Self>,
        name: &'static str,
        operation: impl Into<String>,
        expected: &'static str,
        url: Option<&str>,
    ) -> Step {
        self.make_step(name, operation.into(), expected, url, false)
    }
    pub fn poll(
        self: &Arc<Self>,
        name: &'static str,
        operation: impl Into<String>,
        expected: &'static str,
    ) -> Step {
        self.make_step(name, operation.into(), expected, None, true)
    }
    fn make_step(
        self: &Arc<Self>,
        name: &'static str,
        operation: String,
        expected: &'static str,
        url: Option<&str>,
        quiet: bool,
    ) -> Step {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let previous = state.active.clone();
        let info = StepInfo {
            step_id: NEXT_STEP.fetch_add(1, Ordering::Relaxed),
            parent_step_id: previous.as_ref().map(|s| s.step_id),
            step: name,
            operation,
            expected_state: expected,
            expected_url: url.map(safe_url).unwrap_or_else(|| "unspecified".into()),
        };
        state.active = Some(info.clone());
        drop(state);
        let step = Step {
            log: self.clone(),
            info,
            previous,
            started: Instant::now(),
            quiet,
            finished: false,
        };
        step.emit("started", None);
        step
    }
    pub fn snapshot(&self) -> PageSnapshot {
        self.state
            .lock()
            .map(|s| s.page.clone())
            .unwrap_or_default()
    }
    pub fn page(&self, url: Option<&str>, ready: Option<&str>, login: Option<&str>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let old = state.page.clone();
        if let Some(url) = url {
            state.page.actual_url = safe_url(url);
            state.page.page_kind = page_kind(url);
        }
        if let Some(ready) = ready {
            state.page.ready_state = ready.into();
        }
        if let Some(login) = login {
            state.page.login_state = login.into();
        }
        let page = state.page.clone();
        let step = state.active.as_ref().map(|s| s.step).unwrap_or("idle");
        let changed = old.actual_url != page.actual_url
            || old.ready_state != page.ready_state
            || old.login_state != page.login_state;
        drop(state);
        if changed {
            tracing::info!(event="browser_page",browser_id=%self.browser_id,step,actual_url=%page.actual_url,page_kind=page.page_kind,ready_state=%page.ready_state,login_state=%page.login_state,"账户窗口状态变化");
        } else {
            tracing::debug!(event="browser_page",browser_id=%self.browser_id,step,actual_url=%page.actual_url,ready_state=%page.ready_state,login_state=%page.login_state,"账户窗口状态未变化");
        }
    }
    pub fn navigation(&self, raw: &str, source: &str, committed: bool) {
        let address = safe_url(raw);
        if address == "unknown" {
            return;
        }
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let page = state.page.clone();
        let active = state.active.clone();
        drop(state);
        tracing::info!(event="browser_navigation",browser_id=%self.browser_id,
            step=active.as_ref().map(|s|s.step).unwrap_or("idle"),step_id=active.as_ref().map(|s|s.step_id),
            expected_state=active.as_ref().map(|s|s.expected_state).unwrap_or("unknown"),
            expected_url=active.as_ref().map(|s|s.expected_url.as_str()).unwrap_or("unspecified"),
            from_url=%page.actual_url,to_url=%address,page_kind=page_kind(raw),source,committed,"账户窗口页面跳转");
        if committed {
            self.page(
                Some(raw),
                Some("navigating"),
                Some(if page_kind(raw) == "verification" {
                    "verification"
                } else {
                    "unknown"
                }),
            );
        }
    }
}

pub(super) struct Step {
    log: Arc<BrowserLog>,
    info: StepInfo,
    previous: Option<StepInfo>,
    started: Instant,
    quiet: bool,
    finished: bool,
}
impl Step {
    pub async fn run<T>(mut self, operation: impl Future<Output = Result<T>>) -> Result<T> {
        match operation.await {
            Ok(value) => {
                self.success();
                Ok(value)
            }
            Err(error) => {
                let context = format!(
                    "浏览器步骤[{}] {}失败：{}",
                    self.info.step,
                    self.info.operation,
                    error_message(&error)
                );
                self.fail(&error);
                Err(error.context(context))
            }
        }
    }
    pub fn success(&mut self) {
        self.emit("success", None);
        self.finished = true;
    }
    pub fn fail(&mut self, error: &anyhow::Error) {
        self.emit("failed", Some(error));
        self.finished = true;
    }
    fn emit(&self, result: &str, error: Option<&anyhow::Error>) {
        let page = self.log.snapshot();
        let code = error.map(error_code).unwrap_or(if result == "interrupted" {
            "STEP_INTERRUPTED"
        } else {
            "NONE"
        });
        let message = error.map(error_message).unwrap_or_default();
        let elapsed = self.started.elapsed().as_millis() as u64;
        if matches!(result, "failed" | "interrupted") {
            tracing::warn!(event="browser_step",browser_id=%self.log.browser_id,step_id=self.info.step_id,parent_step_id=self.info.parent_step_id,step=self.info.step,operation=%self.info.operation,result,expected_state=self.info.expected_state,expected_url=%self.info.expected_url,actual_url=%page.actual_url,page_kind=page.page_kind,ready_state=%page.ready_state,login_state=%page.login_state,duration_ms=elapsed,error_code=code,error=%message,"浏览器步骤未完成");
            if let Ok(mut state) = self.log.state.lock() {
                let mut failure = json!({"step_id":self.info.step_id,"parent_step_id":self.info.parent_step_id,"step":self.info.step,"operation":self.info.operation,"result":result,"expected_state":self.info.expected_state,"expected_url":self.info.expected_url,"actual_url":page.actual_url,"page_kind":page.page_kind,"ready_state":page.ready_state,"login_state":page.login_state,"duration_ms":elapsed,"error_code":code,"error":message});
                if state.failure.as_ref().is_some_and(|previous| {
                    previous["parent_step_id"].as_u64() == Some(self.info.step_id)
                }) {
                    failure["cause"] = state.failure.take().unwrap_or(Value::Null);
                }
                state.failure = Some(failure);
            }
        } else if self.quiet {
            tracing::debug!(event="browser_step",browser_id=%self.log.browser_id,step_id=self.info.step_id,parent_step_id=self.info.parent_step_id,step=self.info.step,operation=%self.info.operation,result,expected_state=self.info.expected_state,expected_url=%self.info.expected_url,actual_url=%page.actual_url,ready_state=%page.ready_state,login_state=%page.login_state,duration_ms=elapsed,"浏览器步骤");
        } else {
            tracing::info!(event="browser_step",browser_id=%self.log.browser_id,step_id=self.info.step_id,parent_step_id=self.info.parent_step_id,step=self.info.step,operation=%self.info.operation,result,expected_state=self.info.expected_state,expected_url=%self.info.expected_url,actual_url=%page.actual_url,page_kind=page.page_kind,ready_state=%page.ready_state,login_state=%page.login_state,duration_ms=elapsed,"浏览器步骤");
        }
    }
}
impl Drop for Step {
    fn drop(&mut self) {
        if !self.finished {
            self.emit("interrupted", None);
        }
        if let Ok(mut state) = self.log.state.lock()
            && state
                .active
                .as_ref()
                .is_some_and(|s| s.step_id == self.info.step_id)
        {
            state.active = self.previous.clone();
        }
    }
}
pub(super) fn error_code(error: &anyhow::Error) -> &'static str {
    if let Some(error) = error.downcast_ref::<DependencyError>() {
        error.code
    } else if error.downcast_ref::<sqlx::Error>().is_some() {
        "DATABASE_ERROR"
    } else if error.downcast_ref::<serde_json::Error>().is_some() {
        "INVALID_PAGE_DATA"
    } else if error
        .downcast_ref::<tokio::time::error::Elapsed>()
        .is_some()
    {
        "TASK_TIMEOUT"
    } else {
        "TASK_FAILED"
    }
}
fn error_message(error: &anyhow::Error) -> String {
    if error.downcast_ref::<serde_json::Error>().is_some() {
        return "浏览器返回的数据结构与预期不符".into();
    }
    if error.downcast_ref::<sqlx::Error>().is_some() {
        return "数据库操作未完成，请检查数据库连接和表结构".into();
    }
    error
        .downcast_ref::<DependencyError>()
        .map(|e| e.message.clone())
        .unwrap_or_else(|| error.to_string())
}

#[cfg(test)]
#[path = "../../tests/unit/browser_log.rs"]
mod tests;
