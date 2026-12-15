//! 首次问候发送器。遇到无法证明的页面/回执即停止，不猜测、不重试发送。
use super::{
    browser::{self, Driver},
    delivery, persistence,
};
use crate::{
    AppState,
    delivery_types::{Candidate, DeliveryAttempt},
    model::*,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};
use tokio_util::sync::CancellationToken;
const SCRIPT: &str = include_str!("boss_delivery.js");
pub struct Outcome {
    pub state: &'static str,
    pub reason: String,
    pub receipt: Value,
}
fn skipped(state: &'static str, reason: &str) -> Outcome {
    Outcome {
        state,
        reason: reason.into(),
        receipt: json!({}),
    }
}
/// Ignore layout whitespace only. A changed requirement, number, order or identity still blocks contact.
fn content_changes(expected: &JobInput, live: &JobInput) -> Vec<&'static str> {
    let mut fields = Vec::new();
    for (name, before, after) in [
        ("title", &expected.title, &live.title),
        ("company", &expected.company, &live.company),
        ("salary", &expected.salary, &live.salary),
        ("location", &expected.location, &live.location),
    ] {
        if before != after {
            fields.push(name);
        }
    }
    if expected.description.split_whitespace().collect::<Vec<_>>()
        != live.description.split_whitespace().collect::<Vec<_>>()
    {
        fields.push("description");
    }
    fields
}
fn recipient_changes(expected: &JobInput, live: &JobInput) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if expected.company != live.company {
        fields.push("company");
    }
    if expected.recruiter != live.recruiter {
        fields.push("recruiter");
    }
    if !expected.recruiter_id.is_empty() && expected.recruiter_id != live.recruiter_id {
        fields.push("recruiter_id");
    }
    fields
}
fn recipient_mismatch_detail(expected: &JobInput, live: &JobInput, changes: &[&str]) -> Value {
    let fields: Vec<_> = changes
        .iter()
        .map(|field| match *field {
            "company" => "公司名称",
            "recruiter" => "招聘者姓名",
            _ => "稳定招聘者标识",
        })
        .collect();
    json!({
        "phase":"preflight", "changed_fields":changes,
        "expected":{"company":expected.company,"recruiter":expected.recruiter,"has_recruiter_id":!expected.recruiter_id.is_empty()},
        "actual":{"company":live.company,"recruiter":live.recruiter,"has_recruiter_id":!live.recruiter_id.is_empty()},
        "message":format!("发送前身份核对未通过（{}）。冻结公司「{}」、招聘者「{}」；页面公司「{}」、招聘者「{}」。尚未点击沟通；请核对本次页面资料。",fields.join("、"),expected.company,expected.recruiter,live.company,live.recruiter)
    })
}
async fn phase(
    d: &Driver,
    target: Option<&str>,
    phase: &str,
    item: &Candidate,
    attempt: &DeliveryAttempt,
    quota_day: chrono::NaiveDate,
) -> Result<Value> {
    tracing::info!(event="boss_delivery_step_begin",attempt_id=%attempt.id,job_id=%item.job.platform_job_id,step=phase,popup=target.is_some(),"开始Boss首次投递步骤");
    let result=d.delivery_eval(target,SCRIPT,json!([{ "phase":phase,"job_id":item.job.platform_job_id,"job_title":item.job.title,"attempt_id":attempt.id,"greeting":attempt.greeting,"owned_popup":target.is_some(),"quota_day":quota_day}])).await;
    let value = match result {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(event="boss_delivery_step_failed",attempt_id=%attempt.id,job_id=%item.job.platform_job_id,step=phase,%error,"Boss首次投递步骤异常，不重试发送动作");
            return Err(error);
        }
    };
    // Export these receipt counters separately: the free-form diagnostic/body stays local.
    tracing::info!(event="boss_delivery_step",attempt_id=%attempt.id,job_id=%item.job.platform_job_id,step=phase,state=?value["state"],page_path=?value["path"],reason=?value["reason"],diagnostic=?value["diagnostic"],popup=target.is_some(),
        custom_match_count=value["diagnostic"]["custom_match_count"].as_u64(),
        custom_confirmed_count=value["diagnostic"]["custom_confirmed_count"].as_u64(),
        custom_pending_count=value["diagnostic"]["custom_pending_count"].as_u64(),
        custom_failed_count=value["diagnostic"]["custom_failed_count"].as_u64(),
        outgoing_count=value["diagnostic"]["outgoing_count"].as_u64(),
        custom_dispatched=value["diagnostic"]["custom_dispatched"].as_bool(),
        "Boss首次投递步骤");
    Ok(value)
}
async fn targets(d: &Driver) -> Result<Vec<Value>> {
    Ok(d.cdp("Target.getTargets", json!({})).await?["targetInfos"]
        .as_array()
        .context("未获取账户标签页")?
        .clone())
}
pub async fn send(
    s: &AppState,
    t: &Task,
    d: &Driver,
    c: &delivery::ContextSnapshot,
    item: &Candidate,
    attempt: &DeliveryAttempt,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    ensure!(!cancel.is_cancelled(), "用户停止投递");
    d.navigate(&item.job.url).await?;
    d.focus().await?;
    ensure!(
        d.status().await? == "logged_in",
        "页面未登录或需要验证，停止投递"
    );
    let mut live = browser::read_detail(d, &item.job.url, false).await?;
    live["platform_job_id"] = json!(item.job.platform_job_id);
    live["url"] = json!(item.job.url);
    let reader = json!({"source":live["recruiter_source"],"selector":live["recruiter_selector"],"identity_match":live["recruiter_identity_match"]});
    let input: JobInput = serde_json::from_value(live)?;
    input.validate()?;
    let changes = content_changes(&delivery::input(&item.job), &input);
    if !changes.is_empty() {
        tracing::warn!(event="delivery_content_changed",attempt_id=%attempt.id,job_id=%item.job.platform_job_id,changed_fields=?changes,expected_jd_chars=item.job.description.chars().count(),actual_jd_chars=input.description.chars().count(),"发送前职位内容与评分快照不同，保存新内容并停止本职位；尚未点击沟通");
        persistence::save_job(&s.pool, t, &input).await?;
        let names: Vec<_> = changes
            .iter()
            .map(|field| match *field {
                "title" => "职位名称",
                "company" => "公司",
                "salary" => "薪资",
                "location" => "地点",
                _ => "JD正文",
            })
            .collect();
        return Ok(Outcome {
            state: "failed",
            reason: format!(
                "实时职位内容变化（{}），已更新入库；请重新评分后再投递",
                names.join("、")
            ),
            receipt: json!({"phase":"preflight","changed_fields":changes,"requires_rescore":true}),
        });
    }
    // A recruiter can change without changing JD. Do not reuse the old recipient guard.
    let expected = delivery::input(&item.job);
    let differences = recipient_changes(&expected, &input);
    if !differences.is_empty() {
        tracing::warn!(event="delivery_recipient_mismatch",attempt_id=%attempt.id,job_id=%item.job.platform_job_id,changed_fields=?differences,expected_name_chars=expected.recruiter.chars().count(),actual_name_chars=input.recruiter.chars().count(),expected_id_present=!expected.recruiter_id.is_empty(),actual_id_present=!input.recruiter_id.is_empty(),source=?reader["source"],selector=?reader["selector"],"发送前招聘者身份核对失败；尚未点击沟通，具体对照保留在任务事件中");
        let mut detail = recipient_mismatch_detail(&expected, &input, &differences);
        detail["attempt_id"] = json!(attempt.id);
        detail["match_id"] = json!(item.matching.id);
        detail["reader"] = reader;
        persistence::event(
            &s.pool,
            t,
            Some(&item.job.id),
            "delivery_recipient_mismatch",
            detail,
        )
        .await?;
        anyhow::bail!("实时招聘者资料不一致，尚未发起联系；请查看本次“发送前身份核对”记录");
    }
    let check = phase(d, None, "detail", item, attempt, attempt.quota_day).await?;
    if check["state"] == "existing" {
        return Ok(skipped(
            "existing",
            check["reason"].as_str().unwrap_or("Boss已有沟通"),
        ));
    }
    ensure!(
        check["state"] == "new",
        "{}",
        check["reason"].as_str().unwrap_or("当前沟通按钮无法确认")
    );
    // A locally rendered editor/default greeting does not prove that the chat
    // bridge has initialized. Wait BEFORE the first potentially contacting action.
    let ready_deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        ensure!(!cancel.is_cancelled(), "用户停止投递，尚未发起联系");
        let ready = phase(d, None, "ready", item, attempt, attempt.quota_day).await?;
        if ready["state"] == "existing" {
            return Ok(skipped("existing", "Boss显示已有沟通，请本人继续跟进"));
        }
        if ready["state"] == "new" {
            break;
        }
        ensure!(ready["state"] == "waiting", "{}", ready["reason"]);
        ensure!(
            tokio::time::Instant::now() < ready_deadline,
            "Boss聊天模块未就绪，尚未发起首次联系：{}",
            ready["reason"].as_str().unwrap_or("请检查账户窗口及连接")
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let parent = d.cdp("Target.getTargetInfo", json!({})).await?["targetInfo"]["targetId"]
        .as_str()
        .context("当前账户页面没有标识")?
        .to_owned();
    let before: HashSet<String> = targets(d)
        .await?
        .iter()
        .filter_map(|v| v["targetId"].as_str().map(str::to_owned))
        .collect();
    delivery::revalidate(s, t, c, item).await?;
    ensure!(!cancel.is_cancelled(), "用户停止投递，尚未发起联系");
    let quota_day = delivery::begin(s, attempt, c).await?; // durable journal BEFORE 立即沟通 (may itself contact HR)
    ensure!(!cancel.is_cancelled(), "用户停止投递，结果将保守标为待核验");
    let opened = phase(d, None, "open", item, attempt, quota_day).await?;
    ensure!(
        opened["state"] == "opened",
        "沟通按钮未能确认打开：{}",
        opened["reason"]
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child: Option<String> = None;
    loop {
        ensure!(
            !cancel.is_cancelled(),
            "投递已停止，请核验当前首次联系是否产生消息"
        );
        if child.is_none() {
            let found: Vec<_> = targets(d)
                .await?
                .into_iter()
                .filter(|v| {
                    v["type"] == "page"
                        && v["openerId"] == parent
                        && v["targetId"]
                            .as_str()
                            .is_some_and(|id| !before.contains(id))
                })
                .collect();
            ensure!(
                found.len() <= 1,
                "沟通同时产生多个弹窗，无法确认接收方，停止投递"
            );
            child = found
                .first()
                .and_then(|v| v["targetId"].as_str().map(str::to_owned));
        }
        let ready = phase(d, child.as_deref(), "prepare", item, attempt, quota_day).await?;
        if ready["state"] == "prepared" {
            persistence::event(&s.pool,t,Some(&item.job.id),"delivery_greeting_prepared",json!({"attempt_id":attempt.id,"match_id":attempt.match_id,"diagnostic":ready["diagnostic"],"greeting_chars":attempt.greeting.chars().count(),"message":if ready["diagnostic"]["platform_default"]==true {"本次新建联系已出现平台默认问候；自定义文案已填写，尚待发送并核验对应消息"}else{"自定义文案已填写，尚待发送并核验对应消息"}})).await?;
            break;
        }
        ensure!(
            ready["state"] != "blocked",
            "{}",
            ready["reason"].as_str().unwrap_or("沟通页校验失败")
        );
        ensure!(
            tokio::time::Instant::now() < deadline,
            "已发起首次联系，但自定义问候编辑区或聊天连接未就绪：{}；请本人核验，不自动重投",
            ready["reason"].as_str().unwrap_or("等待超时")
        );
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    delivery::revalidate(s, t, c, item).await?;
    ensure!(!cancel.is_cancelled(), "用户停止投递，请核验本次首次联系");
    let quota_day = delivery::before_dispatch(s, attempt, c, quota_day).await?;
    let sent = phase(d, child.as_deref(), "send", item, attempt, quota_day).await?;
    ensure!(
        sent["state"] == "dispatched",
        "发送前校验失败：{}",
        sent["reason"]
    );
    // Never drop a dispatched operation on stop: bounded receipt capture finishes its journal first.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let receipt = phase(d, child.as_deref(), "receipt", item, attempt, quota_day).await?;
        if receipt["state"] == "sent" {
            return Ok(Outcome {
                state: "sent",
                reason: "已确认本次自定义问候对应的新消息；后续请本人跟进".into(),
                receipt: receipt["receipt"].clone(),
            });
        }
        if receipt["state"] == "blocked" || tokio::time::Instant::now() >= deadline {
            return Ok(Outcome {
                state: "unknown",
                reason: receipt["reason"]
                    .as_str()
                    .unwrap_or("发送后未获得自定义问候对应的新消息，请到Boss核验")
                    .to_owned(),
                receipt: json!({"phase":"receipt","custom_verified":false,"diagnostic":receipt["diagnostic"]}),
            });
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
}

#[cfg(test)]
#[path = "../../tests/unit/boss_delivery.rs"]
mod tests;
