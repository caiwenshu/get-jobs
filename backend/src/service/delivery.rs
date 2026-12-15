//! 第三阶段首次联系：本地筛选→额度预占→浏览器核对→发送→回执，投递时不调用AI。
use super::{
    boss_delivery, browser, configuration, filtering, matching_policy, persistence, salary,
};
use crate::{
    AppState,
    db::{AccountRepository, DeliveryRepository},
    delivery_types::*,
    model::*,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::types::Json;
use std::collections::HashSet;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Serialize, Deserialize)]
pub struct ContextSnapshot {
    pub config: BossConfig,
    pub resume: Resume,
    pub rules: Rules,
    pub ai_hash: String,
}
pub fn day() -> chrono::NaiveDate {
    (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive()
}
pub async fn context(s: &AppState, account: &str) -> Result<ContextSnapshot> {
    let a = configuration::account(&s.pool, account).await?;
    a.config.validate()?;
    let rules = match &a.config.rules_override {
        Some(r) => r.clone(),
        None => configuration::global_rules(&s.pool).await?,
    };
    rules.validate()?;
    let ai = match &a.config.ai_override {
        Some(a) => a.clone(),
        None => configuration::global_ai(&s.pool).await?,
    };
    ai.validate()?;
    let prompt = crate::ai::prompts::active(&s.pool, account).await?;
    Ok(ContextSnapshot {
        config: a.config,
        resume: s
            .resumes
            .latest(account)
            .await?
            .context("请先保存当前账户简历，再评分")?,
        rules,
        ai_hash: prompt.cache_hash(&ai),
    })
}
pub fn input(j: &Job) -> JobInput {
    JobInput {
        platform_job_id: j.platform_job_id.clone(),
        recruiter_id: j.recruiter_id.clone(),
        title: j.title.clone(),
        company: j.company.clone(),
        recruiter: j.recruiter.clone(),
        salary: j.salary.clone(),
        location: j.location.clone(),
        url: j.url.clone(),
        description: j.description.clone(),
    }
}
pub fn greeting(m: &MatchRecord) -> Result<String> {
    let text = m.result["assessment"]["greeting"]
        .as_str()
        .context("评分结果没有首次问候，请重新评分")?
        .trim();
    ensure!(
        (1..=200).contains(&text.chars().count()) && !text.contains('\0'),
        "首次问候为空或超过200字，请重新评分"
    );
    Ok(text.into())
}
pub fn keys(account: &str, j: &Job) -> Result<(String, String)> {
    let recipient = if !j.recruiter_id.trim().is_empty() {
        fingerprint(&("boss-id", account, j.recruiter_id.trim()))
    } else {
        ensure!(
            !j.company.trim().is_empty() && !j.recruiter.trim().is_empty(),
            "公司或招聘者资料缺失，无法可靠去重；请重新采集"
        );
        fingerprint(&(
            "boss-name",
            account,
            j.company.trim().to_lowercase(),
            j.recruiter.trim().to_lowercase(),
        ))
    };
    Ok((
        fingerprint(&("boss-job", account, &j.platform_job_id)),
        recipient,
    ))
}
pub fn duplicate_reason(
    records: &[DeliveryAttempt],
    contact: &str,
    m: &MatchRecord,
    r: &Rules,
) -> Option<String> {
    for old in records {
        if old.contact_guard.as_deref() == Some(contact) {
            return Some("已联系过该招聘者或有待核验记录，请到Boss本人继续沟通".into());
        }
        let expired = old.state == "sent"
            && old.sent_at.is_some_and(|t| {
                t.checked_add_months(chrono::Months::new(r.redelivery_months))
                    .is_some_and(|expiry| expiry <= now())
                    && m.evaluated_at > t
            });
        if !expired {
            return Some(
                "该职位已投递、正在处理或结果待核验；重新联系需满配置期限并重新评分".into(),
            );
        }
    }
    None
}
fn qualified(
    c: &ContextSnapshot,
    j: &Job,
    m: &MatchRecord,
    blacklists: &[Blacklist],
) -> Result<()> {
    ensure!(j.status == "active", "职位已关闭");
    ensure!(
        matching_policy::current(m, j, &c.resume, &c.rules, &c.ai_hash, now()),
        "评分已过期或简历、职位、权重、模型、提示词已变化，请重新评分"
    );
    ensure!(
        matching_policy::qualified(m, &c.rules),
        "未达到当前总分、核心技能覆盖率或硬性条件，请查看评分依据"
    );
    input(j).validate()?;
    let blocked = filtering::blocked(&input(j), blacklists);
    ensure!(
        blocked.is_none(),
        "职位已加入黑名单：{}",
        blocked.unwrap_or_default()
    );
    let check = salary::check(&j.salary, &c.config);
    ensure!(
        check.reason.is_none(),
        "{}",
        check.reason.unwrap_or_default()
    );
    greeting(m)?;
    keys(&j.account_id, j)?;
    Ok(())
}
async fn selection(
    s: &AppState,
    account: &str,
    c: &ContextSnapshot,
) -> Result<(Vec<Candidate>, Vec<Value>)> {
    let records = s
        .matches
        .delivery_records(account, &c.resume.id, &c.rules.cache_hash(), &c.ai_hash)
        .await?;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let mut excluded = Vec::new();
    let blacklists = s.blacklists.list(account).await?;
    for m in records {
        if !seen.insert(m.job_id.clone()) {
            continue;
        }
        let Some(j) = s.jobs.find(account, &m.job_id).await? else {
            continue;
        };
        if let Err(error) = qualified(c, &j, &m, &blacklists) {
            excluded.push(json!({"job_id":j.id,"match_id":m.id,"title":j.title,"company":j.company,"reason":error.to_string()}));
            continue;
        }
        let (job, contact) = keys(account, &j)?;
        let old =
            DeliveryRepository::guards(&mut *s.pool.acquire().await?, account, &job, &contact)
                .await?;
        if let Some(reason) = duplicate_reason(&old, &contact, &m, &c.rules) {
            excluded.push(json!({"job_id":j.id,"match_id":m.id,"title":j.title,"company":j.company,"reason":reason}));
        } else {
            items.push(Candidate {
                job: j,
                matching: m,
            });
        }
    }
    items.sort_by(|a, b| {
        b.matching
            .score
            .total_cmp(&a.matching.score)
            .then_with(|| a.job.id.cmp(&b.job.id))
    });
    Ok((items, excluded))
}
pub async fn candidates(
    s: &AppState,
    account: &str,
    c: &ContextSnapshot,
) -> Result<Vec<Candidate>> {
    Ok(selection(s, account, c).await?.0)
}
pub async fn preview(s: &AppState, account: &str) -> Result<Value> {
    configuration::account(&s.pool, account).await?;
    if let Err(e) = DeliveryRepository::require_schema(&s.pool).await {
        return Ok(json!({"ready":false,"reason":e.to_string(),"items":[],"history":[]}));
    }
    let history = DeliveryRepository::history(&s.pool, account).await?;
    let c = match context(s, account).await {
        Ok(c) => c,
        Err(e) => {
            return Ok(json!({"ready":false,"reason":e.to_string(),"items":[],"history":history}));
        }
    };
    let (used, sent, unknown) = DeliveryRepository::counts(&s.pool, account, day()).await?;
    let remaining = (i64::from(c.config.daily_delivery_limit) - used).max(0) as usize;
    let (all, excluded) = selection(s, account, &c).await?;
    // One recruiter receives at most one opening; same-HR other vacancies remain in jobs.
    let mut contacts = HashSet::new();
    let items: Vec<_> = all
        .into_iter()
        .filter(|x| keys(account, &x.job).is_ok_and(|(_, key)| contacts.insert(key)))
        .collect();
    Ok(
        json!({"ready":true,"items":items.iter().take(c.config.max_jobs.min(remaining)).collect::<Vec<_>>(),"eligible_count":items.len(),"excluded_count":excluded.len(),"excluded":excluded.iter().take(100).collect::<Vec<_>>(),"quota":{"day":day(),"timezone":"Asia/Shanghai","used":used,"sent":sent,"unknown":unknown,"limit":c.config.daily_delivery_limit,"remaining":remaining},"history":history,"round_limit":c.config.max_jobs}),
    )
}
pub async fn snapshot(s: &AppState, account: &str) -> Result<Value> {
    DeliveryRepository::require_schema(&s.pool).await?;
    let c = context(s, account).await?;
    let a = configuration::account(&s.pool, account).await?;
    let ai = match a.config.ai_override {
        Some(a) => a,
        None => configuration::global_ai(&s.pool).await?,
    };
    ai.key(&s.ai_keys).await?;
    let (used, _, unknown) = DeliveryRepository::counts(&s.pool, account, day()).await?;
    ensure!(
        unknown == 0,
        "今日存在发送结果待核验的记录，请先在投递页核验"
    );
    let remaining = (i64::from(c.config.daily_delivery_limit) - used).max(0) as usize;
    ensure!(remaining > 0, "今日投递限额已用完");
    let mut contacts = HashSet::new();
    let items: Vec<_> = candidates(s, account, &c)
        .await?
        .into_iter()
        .filter(|x| keys(account, &x.job).is_ok_and(|(_, key)| contacts.insert(key)))
        .take(c.config.max_jobs.min(remaining))
        .collect();
    ensure!(
        !items.is_empty(),
        "没有符合当前评分、薪资、黑名单和去重条件的职位；请先采集并评分，或核验历史记录"
    );
    let slot = s.browser_slot(account).await;
    let mut g = slot.try_lock().context("账户浏览器正忙")?;
    ensure!(
        browser::prepare_account_browser(s, account, &mut g).await? == "logged_in",
        "账户窗口未登录或需要验证，请处理后重新点击投递"
    );
    Ok(json!({"context":c,"candidates":items}))
}
pub async fn revalidate(
    s: &AppState,
    task: &Task,
    c: &ContextSnapshot,
    candidate: &Candidate,
) -> Result<()> {
    let fresh = context(s, &task.account_id).await?;
    ensure!(
        fingerprint(&fresh) == fingerprint(c),
        "简历、Boss配置、AI或评分规则已变化，本轮停止；请按新配置重新确认候选"
    );
    let j = s
        .jobs
        .find(&task.account_id, &candidate.job.id)
        .await?
        .context("职位已删除")?;
    let m = s
        .matches
        .find(&task.account_id, &j.id, &candidate.matching.id)
        .await?
        .context("评分已删除")?;
    ensure!(
        fingerprint(&j) == fingerprint(&candidate.job)
            && fingerprint(&m) == fingerprint(&candidate.matching),
        "职位或评分记录已变化，本轮停止"
    );
    qualified(c, &j, &m, &s.blacklists.list(&task.account_id).await?)
}
pub async fn reserve(
    s: &AppState,
    t: &Task,
    c: &ContextSnapshot,
    item: &Candidate,
) -> Result<DeliveryAttempt> {
    let (job_key, contact) = keys(&t.account_id, &item.job)?;
    let mut tx = crate::db::begin(&s.pool).await?;
    AccountRepository::lock(&mut tx, &t.account_id)
        .await?
        .context("账户不存在")?;
    ensure!(
        t.kind == "deliver"
            && item.job.account_id == t.account_id
            && item.matching.account_id == t.account_id,
        "投递记录账户或任务类型不一致"
    );
    super::relations::task(&mut tx, t).await?;
    super::relations::job(&mut tx, &t.account_id, &item.job.id).await?;
    super::relations::resume(&mut tx, &t.account_id, &c.resume.id).await?;
    let old = DeliveryRepository::guards(&mut tx, &t.account_id, &job_key, &contact).await?;
    if let Some(reason) = duplicate_reason(&old, &contact, &item.matching, &c.rules) {
        anyhow::bail!(reason);
    }
    ensure!(
        DeliveryRepository::used(&mut tx, &t.account_id, day()).await?
            < i64::from(c.config.daily_delivery_limit),
        "今日投递限额已用完"
    );
    for old in old {
        DeliveryRepository::release_job(&mut tx, &old.id).await?;
    }
    let d = DeliveryAttempt {
        id: id(),
        account_id: t.account_id.clone(),
        task_id: t.id.clone(),
        job_id: item.job.id.clone(),
        platform_job_id: item.job.platform_job_id.clone(),
        match_id: item.matching.id.clone(),
        resume_id: c.resume.id.clone(),
        recruiter_key: contact.clone(),
        job_guard: Some(job_key),
        contact_guard: Some(contact),
        state: "reserved".into(),
        quota_day: day(),
        quota_consumed: true,
        greeting: greeting(&item.matching)?,
        job_snapshot: Json(serde_json::to_value(&item.job)?),
        policy_snapshot: Json(
            json!({"match_id":item.matching.id,"score":item.matching.score,"resume_id":c.resume.id,"resume_hash":c.resume.content_hash,"rules":c.rules,"ai_hash":c.ai_hash,"job_hash":item.job.content_hash}),
        ),
        receipt_json: None,
        reason: None,
        created_at: now(),
        started_at: None,
        sent_at: None,
        updated_at: now(),
    };
    DeliveryRepository::insert(&mut tx, &d).await?;
    tx.commit().await?;
    Ok(d)
}
pub async fn begin(
    s: &AppState,
    d: &DeliveryAttempt,
    c: &ContextSnapshot,
) -> Result<chrono::NaiveDate> {
    let today = day();
    let mut tx = crate::db::begin(&s.pool).await?;
    AccountRepository::lock(&mut tx, &d.account_id)
        .await?
        .context("账户不存在")?;
    let used = DeliveryRepository::used(&mut tx, &d.account_id, today).await?;
    let own = i64::from(d.quota_day == today);
    ensure!(
        used - own < i64::from(c.config.daily_delivery_limit),
        "发送前复核：今日投递限额已用完"
    );
    ensure!(
        DeliveryRepository::begin(&mut tx, &d.id, today).await?,
        "投递预占已失效，不会发送"
    );
    tx.commit().await?;
    Ok(today)
}
pub async fn before_dispatch(
    s: &AppState,
    d: &DeliveryAttempt,
    c: &ContextSnapshot,
    previous_day: chrono::NaiveDate,
) -> Result<chrono::NaiveDate> {
    let today = day();
    if today == previous_day {
        return Ok(today);
    }
    let mut tx = crate::db::begin(&s.pool).await?;
    AccountRepository::lock(&mut tx, &d.account_id)
        .await?
        .context("账户不存在")?;
    ensure!(
        DeliveryRepository::used(&mut tx, &d.account_id, today).await?
            < i64::from(c.config.daily_delivery_limit),
        "跨日后投递限额已用完，请核验已经打开的首次联系"
    );
    ensure!(
        DeliveryRepository::move_day(&mut tx, &d.id, today).await?,
        "本次投递状态变化，停止发送"
    );
    tx.commit().await?;
    Ok(today)
}
pub async fn run(s: &AppState, t: &Task, cancel: &CancellationToken) -> Result<()> {
    let c: ContextSnapshot = serde_json::from_value(t.details["snapshot"]["context"].clone())?;
    let items: Vec<Candidate> =
        serde_json::from_value(t.details["snapshot"]["candidates"].clone())?;
    let slot = s.browser_slot(&t.account_id).await;
    let g = slot.lock().await;
    let driver = g.as_ref().context("账户浏览器未打开")?;
    driver.diagnostics().begin_task(&t.id);
    let mut sent = 0;
    let mut skipped = 0;
    let mut unknown = 0;
    let deadline =
        tokio::time::Instant::now() + std::time::Duration::from_secs(c.config.max_run_minutes * 60);
    for (index, item) in items.iter().enumerate() {
        ensure!(!cancel.is_cancelled(), "用户停止投递");
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        if index > 0 {
            browser::pause(&c.config, cancel).await?;
        }
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        revalidate(s, t, &c, item).await?;
        let d = match reserve(s, t, &c, item).await {
            Ok(d) => d,
            Err(e) => {
                skipped += 1;
                persistence::event(
                    &s.pool,
                    t,
                    Some(&item.job.id),
                    "delivery_skipped",
                    json!({"reason":e.to_string(),"match_id":item.matching.id}),
                )
                .await?;
                s.tasks.progress(&t.id,json!({"total":items.len(),"sent":sent,"skipped":skipped,"unknown":unknown,"processed":index+1})).await?;
                continue;
            }
        };
        persistence::event(
            &s.pool,
            t,
            Some(&item.job.id),
            "delivery_started",
            json!({"attempt_id":d.id,"match_id":d.match_id}),
        )
        .await?;
        let outcome = boss_delivery::send(s, t, driver, &c, item, &d, cancel).await;
        match outcome {
            Ok(receipt) => {
                DeliveryRepository::finish(
                    &s.pool,
                    &d.id,
                    receipt.state,
                    &receipt.reason,
                    receipt.receipt,
                )
                .await?;
                if receipt.state == "sent" {
                    sent += 1;
                } else if receipt.state == "unknown" {
                    unknown += 1;
                } else {
                    skipped += 1;
                }
                persistence::event(&s.pool,t,Some(&item.job.id),"delivery_result",json!({"attempt_id":d.id,"match_id":d.match_id,"state":receipt.state,"reason":receipt.reason})).await?;
                s.tasks.progress(&t.id,json!({"total":items.len(),"sent":sent,"skipped":skipped,"unknown":unknown,"processed":index+1})).await?;
                ensure!(
                    receipt.state != "unknown",
                    "{}：{}；发送结果待核验，本轮停止，请查看投递记录",
                    item.job.title,
                    receipt.reason
                );
            }
            Err(e) => {
                // Journal determines whether the failed command could have sent anything.
                let state = DeliveryRepository::error(&s.pool, &d.id, &e.to_string()).await?;
                if state == "unknown" {
                    unknown += 1;
                } else {
                    skipped += 1;
                }
                s.tasks.progress(&t.id,json!({"total":items.len(),"sent":sent,"skipped":skipped,"unknown":unknown,"processed":index+1})).await?;
                persistence::event(
                    &s.pool,
                    t,
                    Some(&item.job.id),
                    "delivery_error",
                    json!({"attempt_id":d.id,"match_id":d.match_id,"error":e.to_string(),"state":state}),
                )
                .await?;
                return Err(e);
            }
        }
        s.tasks
            .progress(
                &t.id,
                json!({"total":items.len(),"sent":sent,"skipped":skipped,"processed":index+1}),
            )
            .await?;
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveInput {
    pub account_id: String,
    pub sent: bool,
}
pub async fn resolve(s: &AppState, id: &str, input: ResolveInput) -> Result<Value> {
    let mut tx = crate::db::begin(&s.pool).await?;
    AccountRepository::lock(&mut tx, &input.account_id)
        .await?
        .context("账户不存在")?;
    ensure!(
        s.tasks.active_count(&input.account_id).await? == 0,
        "请先停止当前账户任务，再人工核验"
    );
    ensure!(
        DeliveryRepository::resolve(&mut tx, &input.account_id, id, input.sent).await?,
        "没有找到该账户的待核验记录"
    );
    tx.commit().await?;
    Ok(json!({"saved":true}))
}
