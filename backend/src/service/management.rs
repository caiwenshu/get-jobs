//! 管理业务：参数校验、配置、浏览器登录及页面查询组装。
use super::{ai, browser, configuration, filtering, persistence, salary, tasks};
use crate::{AppState, model::*};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

pub async fn accounts(s: &AppState) -> Result<Vec<Account>> {
    configuration::accounts(&s.pool).await
}
#[derive(Deserialize)]
pub struct AccountInput {
    name: String,
    config: BossConfig,
}
pub async fn save_account(s: &AppState, input: AccountInput) -> Result<Account> {
    input.config.validate()?;
    ensure!(
        !input.name.trim().is_empty() && input.name.chars().count() <= 100,
        "账户名称为必填，最多100字"
    );
    let a = Account {
        id: id(),
        name: input.name.trim().into(),
        config: input.config,
        created_at: now(),
    };
    configuration::save_account(&s.pool, &a, true).await?;
    configuration::account(&s.pool, &a.id).await
}
pub async fn update_account(s: &AppState, id: String, input: AccountInput) -> Result<Account> {
    let mut account = configuration::account(&s.pool, &id).await?;
    input.config.validate()?;
    ensure!(
        !input.name.trim().is_empty() && input.name.chars().count() <= 100,
        "账户名称不合法"
    );
    account.name = input.name.trim().into();
    account.config = input.config;
    configuration::save_account(&s.pool, &account, false).await?;
    configuration::account(&s.pool, &id).await
}
pub async fn login(s: &AppState, id: String) -> Result<Value> {
    configuration::account(&s.pool, &id).await?;
    let active = s.tasks.active_count(&id).await?;
    ensure!(active == 0, "请先停止该账户任务，再操作登录");
    let slot = s.browser_slot(&id).await;
    let mut g = slot
        .try_lock()
        .map_err(|_| anyhow::anyhow!("账户浏览器正忙"))?;
    let login_status = browser::prepare_account_browser(s, &id, &mut g).await?;
    Ok(
        json!({"status":"browser_opened","login_status":login_status,"browser_engine":s.browser_engine.label(),"message":"账户窗口已打开，登录状态会自动更新"}),
    )
}
#[tracing::instrument(name="account_browser",skip_all,fields(account_id=%id))]
pub async fn login_status(s: &AppState, id: String) -> Result<Value> {
    configuration::account(&s.pool, &id).await?;
    let slot = s.browser_slot(&id).await;
    let Ok(mut g) = slot.try_lock() else {
        return Ok(json!({"status":"busy"}));
    };
    let status = if let Some(d) = g.as_ref() {
        match d.status().await {
            Ok(state) => state,
            Err(error) if browser::browser_closed(&error) => {
                *g = None;
                "browser_closed".into()
            }
            Err(error) => return Err(error),
        }
    } else {
        "browser_closed".into()
    };
    Ok(json!({"status":status}))
}
#[tracing::instrument(name="account_browser",skip_all,fields(account_id=%id))]
pub async fn close_browser(s: &AppState, id: String) -> Result<Value> {
    configuration::account(&s.pool, &id).await?;
    let slot = s.browser_slot(&id).await;
    let mut g = slot
        .try_lock()
        .map_err(|_| anyhow::anyhow!("账户浏览器正忙，请先停止当前任务"))?;
    ensure!(
        s.tasks.active_count(&id).await? == 0,
        "请先停止该账户任务，再关闭账户浏览器"
    );
    if let Some(driver) = g.as_ref() {
        tracing::info!(
            event = "browser_close_requested",
            close_reason = "management",
            "管理端请求关闭当前账户浏览器，登录目录保留"
        );
        driver.close_window().await?;
    }
    *g = None;
    Ok(json!({"status":"browser_closed","message":"账户窗口已关闭，登录数据已保留"}))
}
#[derive(Deserialize)]
pub struct AccountQuery {
    account_id: String,
}
pub async fn resumes(s: &AppState, q: AccountQuery) -> Result<Vec<Resume>> {
    Ok(s.resumes.list(&q.account_id).await?)
}
pub async fn resume_profile(s: &AppState, id: &str, q: AccountQuery) -> Result<Value> {
    let account = configuration::account(&s.pool, &q.account_id).await?;
    let resume = s.resumes.find(&q.account_id, id).await?;
    let config = match account.config.ai_override {
        Some(config) => config,
        None => configuration::global_ai(&s.pool).await?,
    };
    match crate::ai::resume_profile::preview(s, &resume, &config).await {
        Err(error)
            if error
                .downcast_ref::<sqlx::Error>()
                .is_some_and(crate::db::missing_table) =>
        {
            Ok(
                json!({"resume_id":resume.id,"state":"unavailable","reason":"SQLite简历资料结构不完整，请更新程序并恢复完整数据库备份","profile":null}),
            )
        }
        result => result,
    }
}
#[derive(Deserialize)]
pub struct ResumeInput {
    account_id: String,
    title: String,
    content: String,
    #[serde(default)]
    technical_skills: String,
    #[serde(default)]
    skill_practices: String,
}
pub async fn save_resume(s: &AppState, input: ResumeInput) -> Result<Resume> {
    configuration::account(&s.pool, &input.account_id).await?;
    ensure!(
        !input.title.trim().is_empty() && input.title.chars().count() <= 200,
        "请填写简历名称"
    );
    ensure!(
        (50..=60000).contains(&input.content.trim().chars().count()),
        "简历正文应为50～60000字；首版请粘贴已检查的简历文字"
    );
    let content = input.content.trim().to_string();
    let (technical_skills, skill_practices) =
        crate::ai::resume_supplement::normalize(&input.technical_skills, &input.skill_practices)?;
    let content_hash =
        crate::ai::resume_supplement::version_hash(&content, &technical_skills, &skill_practices);
    if let Some(existing) = s.resumes.latest(&input.account_id).await?
        && existing.content_hash == content_hash
    {
        return Ok(existing);
    }
    let r = Resume {
        id: id(),
        account_id: input.account_id,
        title: input.title,
        content,
        technical_skills,
        skill_practices,
        content_hash,
        created_at: now(),
    };
    persistence::save_resume(&s.pool, &r).await?;
    Ok(r)
}
pub async fn settings(s: &AppState) -> Result<Value> {
    let a: AiConfig = configuration::global_ai(&s.pool).await?;
    let r: Rules = configuration::global_rules(&s.pool).await?;
    Ok(json!({"ai":a,"rules":r,"key_configured":a.key(&s.ai_keys).await.is_ok()}))
}
pub async fn save_ai(s: &AppState, a: AiConfig) -> Result<Value> {
    a.validate()?;
    let mut tx = crate::db::begin(&s.pool).await?;
    configuration::save_ai(&mut tx, None, &a).await?;
    tx.commit().await?;
    let saved = configuration::global_ai(&s.pool).await?;
    Ok(json!({"saved":true,"ai":saved,"key_configured":saved.key(&s.ai_keys).await.is_ok()}))
}
pub async fn save_rules(s: &AppState, r: Rules) -> Result<Value> {
    r.validate()?;
    configuration::save_rules(&mut *s.pool.acquire().await?, None, &r).await?;
    Ok(json!({"saved":true}))
}
pub async fn test_ai(s: &AppState) -> Result<Value> {
    let a: AiConfig = configuration::global_ai(&s.pool).await?;
    let key = a.key(&s.ai_keys).await?;
    let response = ai::request(
        &a,
        &key,
        "只返回 JSON 对象 {\"ok\":true}",
        json!({"test":true}),
    )
    .await?;
    let result: Value = serde_json::from_str(&response)
        .context("AI接口外层JSON已解析，但模型未按测试协议返回JSON对象")?;
    ensure!(result["ok"] == true, "模型未按 JSON 协议返回结果");
    Ok(json!({"ok":true}))
}
pub async fn blacklists(s: &AppState, q: AccountQuery) -> Result<Vec<Blacklist>> {
    Ok(s.blacklists.list(&q.account_id).await?)
}
#[derive(Deserialize)]
pub struct BlacklistInput {
    account_id: String,
    kind: String,
    value: String,
    #[serde(default)]
    reason: String,
}
pub async fn save_blacklist(s: &AppState, b: BlacklistInput) -> Result<Value> {
    configuration::account(&s.pool, &b.account_id).await?;
    ensure!(
        ["company", "job", "recruiter", "job_id"].contains(&b.kind.as_str()),
        "黑名单类型无效"
    );
    ensure!(
        !b.value.trim().is_empty()
            && b.value.chars().count() <= 255
            && b.reason.chars().count() <= 500,
        "黑名单内容或原因不合法"
    );
    persistence::save_blacklist(
        &s.pool,
        &Blacklist {
            id: id(),
            account_id: b.account_id,
            kind: b.kind,
            value: b.value,
            reason: b.reason,
        },
    )
    .await?;
    Ok(json!({"saved":true}))
}
pub async fn remove_blacklist(s: &AppState, id: String) -> Result<Value> {
    s.blacklists.remove(&id).await?;
    Ok(json!({"removed":true}))
}
pub async fn jobs(s: &AppState, q: AccountQuery) -> Result<Value> {
    let views = job_views(
        s,
        &q.account_id,
        s.jobs.list(&q.account_id).await?,
        s.matches.list(&q.account_id).await?,
    )
    .await?;
    Ok(json!({"items":views,"limit":1000,"delivery_enabled":true}))
}
async fn job_views(
    s: &AppState,
    account_id: &str,
    jobs: Vec<Job>,
    records: Vec<MatchRecord>,
) -> Result<Vec<Value>> {
    let account = configuration::account(&s.pool, account_id).await?;
    let r = match account.config.rules_override.clone() {
        Some(r) => r,
        None => configuration::global_rules(&s.pool).await?,
    };
    let a = match account.config.ai_override.clone() {
        Some(a) => a,
        None => configuration::global_ai(&s.pool).await?,
    };
    let resume = s.resumes.latest(account_id).await?;
    let ai_hash = crate::ai::prompts::active(&s.pool, account_id)
        .await?
        .cache_hash(&a);
    let blacklist = s.blacklists.list(account_id).await?;
    let mut views = Vec::new();
    for j in jobs {
        let is_current = |m: &MatchRecord| {
            resume.as_ref().is_some_and(|resume| {
                super::matching_policy::current(m, &j, resume, &r, &ai_hash, now())
            })
        };
        let m = records
            .iter()
            .find(|m| m.job_id == j.id && is_current(m))
            .or_else(|| records.iter().find(|m| m.job_id == j.id));
        let current = m.is_some_and(is_current);
        let input = JobInput {
            title: j.title.clone(),
            company: j.company.clone(),
            recruiter: j.recruiter.clone(),
            platform_job_id: j.platform_job_id.clone(),
            ..Default::default()
        };
        let excluded = filtering::blocked(&input, &blacklist);
        let salary = salary::check(&j.salary, &account.config);
        let eligible = current
            && j.status == "active"
            && excluded.is_none()
            && salary.reason.is_none()
            && m.is_some_and(|m| super::matching_policy::qualified(m, &r));
        views.push(json!({"job":j,"matching":m,"current":current,"eligible_preview":eligible,"blacklist_reason":excluded,"salary_filter":salary}));
    }
    Ok(views)
}
#[derive(Deserialize)]
pub struct JobQuery {
    pub account_id: String,
    pub match_id: Option<String>,
}
pub async fn job(s: &AppState, id: &str, q: JobQuery) -> Result<Value> {
    let mut job = s
        .jobs
        .find(&q.account_id, id)
        .await?
        .context("职位不存在或不属于当前账户")?;
    let records = if let Some(match_id) = &q.match_id {
        vec![
            s.matches
                .find(&q.account_id, id, match_id)
                .await?
                .context("该评分记录不存在或不属于当前职位")?,
        ]
    } else {
        s.matches.for_job(&q.account_id, id).await?
    };
    let historical = q.match_id.is_some()
        && records
            .first()
            .is_some_and(|m| m.job_hash != job.content_hash);
    if historical {
        let snapshot = s
            .jobs
            .snapshot_for(id, &records[0].job_hash)
            .await?
            .context("该评分的职位原文快照缺失，不能用当前JD代替历史JD")?
            .0;
        job.title = snapshot.title;
        job.company = snapshot.company;
        job.recruiter = snapshot.recruiter;
        job.salary = snapshot.salary;
        job.location = snapshot.location;
        job.description = snapshot.description;
        job.url = snapshot.url;
        job.content_hash = records[0].job_hash.clone();
    }
    let mut view = job_views(s, &q.account_id, vec![job], records)
        .await?
        .pop()
        .context("职位不存在")?;
    view["event_match"] = json!(q.match_id.is_some());
    view["historical_job"] = json!(historical);
    if historical {
        view["current"] = json!(false);
        view["eligible_preview"] = json!(false);
    }
    Ok(view)
}
pub async fn list_tasks(s: &AppState, q: AccountQuery) -> Result<Vec<Task>> {
    Ok(s.tasks.list(&q.account_id).await?)
}
#[derive(Deserialize)]
pub struct StartInput {
    account_id: String,
    kind: String,
}
pub async fn start_task(s: &AppState, input: StartInput) -> Result<Task> {
    tasks::start(s.clone(), &input.account_id, &input.kind).await
}
pub async fn stop_task(s: &AppState, id: String) -> Result<Value> {
    tasks::stop(s, &id).await
}
pub async fn events(s: &AppState, id: String) -> Result<Value> {
    Ok(serde_json::to_value(s.events.list(&id).await?)?)
}
pub async fn stats(s: &AppState, q: AccountQuery) -> Result<Value> {
    let offset = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
    let date = chrono::Utc::now().with_timezone(&offset).date_naive();
    let start = date.and_hms_opt(0, 0, 0).unwrap() - chrono::Duration::hours(8);
    let end = start + chrono::Duration::days(1);
    let (rows, new_jobs, total_jobs) = tokio::try_join!(
        s.events.counts(&q.account_id, start, end),
        s.jobs.new_count(&q.account_id, start, end),
        s.jobs.total_count(&q.account_id)
    )?;
    let (delivery, total_sent) =
        match crate::db::DeliveryRepository::counts(&s.pool, &q.account_id, date).await {
            Ok((used, sent, unknown)) => (
                json!({"used":used,"sent":sent,"unknown":unknown}),
                Some(crate::db::DeliveryRepository::total_sent(&s.pool, &q.account_id).await?),
            ),
            Err(ref e) if crate::db::missing_table(e) => (Value::Null, None),
            Err(e) => return Err(e.into()),
        };
    Ok(
        json!({"date":date,"timezone":"Asia/Shanghai","new_jobs":new_jobs,"events":rows.into_iter().map(|r|(r.kind,r.count)).collect::<HashMap<_,_>>(),"delivery":delivery,"totals":{"jobs":total_jobs,"delivery_sent":total_sent},"feedback":null,"delivery_enabled":!delivery.is_null()}),
    )
}
