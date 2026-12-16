use super::{browser, configuration, persistence, relations};
use crate::{AppState, db::TaskRepository, model::*};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sqlx::types::Json;
use tracing::Instrument;

pub async fn start(state: AppState, account_id: &str, kind: &str) -> Result<Task> {
    ensure!(
        ["collect", "score", "deliver"].contains(&kind),
        "任务类型应为 collect / score / deliver"
    );
    ensure!(
        !state.shutdown.is_cancelled(),
        "服务正在关闭，暂不接受新任务"
    );
    let account = configuration::account(&state.pool, account_id).await?;
    account.config.validate()?;
    let mut browser_log = None;
    let snapshot = if kind == "collect" {
        let slot = state.browser_slot(account_id).await;
        let mut g = slot.try_lock().context("浏览器正在操作中")?;
        match browser::prepare_account_browser(&state, account_id, &mut g)
            .await?
            .as_str()
        {
            "logged_in" => {}
            "verification" => anyhow::bail!(
                "账户浏览器已打开，Boss要求安全验证，请在该窗口完成验证后重新开启职位采集"
            ),
            _ => anyhow::bail!(
                "账户浏览器已打开，未检测到有效登录，请在该窗口扫码登录后重新开启职位采集"
            ),
        }
        browser_log = g.as_ref().map(|driver| driver.diagnostics());
        json!({"boss_config":account.config})
    } else if kind == "deliver" {
        let snapshot = super::delivery::snapshot(&state, account_id).await?;
        let slot = state.browser_slot(account_id).await;
        browser_log = slot.lock().await.as_ref().map(|d| d.diagnostics());
        snapshot
    } else {
        let (config, missing_key_message) = match &account.config.ai_override {
            Some(config) => (
                config.clone(),
                "当前账户启用了独立 AI，但未保存 API Key。请在 Boss 账户 → 修改当前账户中填写密钥，或关闭「单独配置 AI」后保存。",
            ),
            None => (
                configuration::global_ai(&state.pool).await?,
                "当前账户使用全局 AI，但全局未保存 API Key。请在 AI 与评分规则 → 修改 AI 配置中填写密钥并保存。",
            ),
        };
        ensure!(config.has_api_key, "{missing_key_message}");
        config.key(&state.ai_keys).await?;
        let rules: Rules = if let Some(r) = &account.config.rules_override {
            r.clone()
        } else {
            configuration::global_rules(&state.pool).await?
        };
        rules.validate()?;
        let resume = state
            .resumes
            .latest(account_id)
            .await?
            .context("请先为账户保存简历文字")?;
        let count = state.jobs.active_count(account_id).await?;
        ensure!(count > 0, "请先采集有效职位");
        crate::ai::audit::require_schema(&state.pool).await?;
        let prompt = crate::ai::prompts::active(&state.pool, account_id).await?;
        json!({"resume_id":resume.id,"rules":rules,"ai":config,"prompt":prompt,"salary_filter":{"salary_min_yuan":account.config.salary_min_yuan,"salary_max_yuan":account.config.salary_max_yuan}})
    };
    let moment = now();
    let task = Task {
        id: id(),
        account_id: account_id.into(),
        kind: kind.into(),
        state: "running".into(),
        details: Json(json!({"snapshot":snapshot})),
        created_at: moment,
        updated_at: moment,
    };
    let mut transaction = crate::db::begin(&state.pool).await?;
    relations::account(&mut transaction, account_id).await?;
    let result = TaskRepository::insert(&mut transaction, &task).await;
    if let Err(e) = result {
        if e.as_database_error()
            .is_some_and(|d| d.is_unique_violation())
        {
            anyhow::bail!("该账户已有运行中的任务，请先停止当前任务");
        }
        return Err(e.into());
    }
    transaction.commit().await?;
    tracing::info!(task_id=%task.id, account_id=%task.account_id, kind=%task.kind, "任务已启动");
    let cancel = state.shutdown.child_token();
    state
        .cancels
        .lock()
        .await
        .insert(task.id.clone(), cancel.clone());
    let cloned = task.clone();
    let executions = state.executions.clone();
    let span = tracing::info_span!("job_task", task_id=%task.id, account_id=%task.account_id, kind=%task.kind);
    executions.spawn(async move {
        let result = if cloned.kind == "collect" {
            tokio::select! {
                _=cancel.cancelled()=>Err(anyhow::anyhow!("用户停止任务")),
                result=tokio::time::timeout(std::time::Duration::from_secs(account.config.max_run_minutes*60),browser::collect(&state,&cloned,&cancel))=>result.context("达到本轮采集时间上限").and_then(|r|r)
            }
        } else if cloned.kind == "deliver" {
            // Sending cannot be cancelled by dropping its future: persist a receipt/unknown first.
            super::delivery::run(&state,&cloned,&cancel).await
        } else {
            tokio::select! {_=cancel.cancelled()=>Err(anyhow::anyhow!("用户停止任务")),result=crate::ai::runner::run_task(&state,&cloned,&cancel)=>result}
        };
        let status = if cancel.is_cancelled() {
            "cancelled"
        } else if result.is_ok() {
            "completed"
        } else {
            "failed"
        };
        if cloned.kind=="score"
            && let Err(error)=crate::ai::audit::finish_task(&state.pool,&cloned.account_id,&cloned.id,if status=="cancelled"{"cancelled"}else{"failed"}).await {tracing::error!(%error,"未完成评分审计状态保存失败");}
        let journal_ready=if cloned.kind=="deliver" {
            match crate::db::DeliveryRepository::finish_task(&state.pool,&cloned.id).await {
                Ok(())=>true,
                Err(error)=>{tracing::error!(%error,"投递日志收尾失败，保留活动任务；请在管理端停止任务重试收尾");false}
            }
        }else{true};
        if let Err(e) = result {
            let code = if cancel.is_cancelled() {"TASK_CANCELLED"}else{super::browser_log::error_code(&e)};
            let browser = browser_log.as_ref().and_then(|log|log.failure_for(&cloned.id));
            tracing::warn!(error_code=code,error=%e, browser_failure=?browser, "任务执行未完成");
            let _ = persistence::event(
                &state.pool,
                &cloned,
                None,
                "task_error",
                json!({"error":e.to_string(),"code":code,"browser":browser}),
            )
            .await;
        }
        if journal_ready && let Err(e) = state.tasks.finish(&cloned.id, status).await {
            tracing::error!(error=%e,"任务状态保存失败");
        }
        tracing::info!(state=status,journal_ready, "任务执行器已结束");
        state.cancels.lock().await.remove(&cloned.id);
        state.verifications.lock().await.remove(&cloned.id);
    }.instrument(span));
    Ok(task)
}

pub async fn stop(state: &AppState, task_id: &str) -> Result<Value> {
    let token = state.cancels.lock().await.get(task_id).cloned();
    if let Some(token) = token {
        token.cancel();
        return Ok(json!({"status":"stopping"}));
    }
    // 仅响应用户明确的停止操作；启动时不扫描或修正历史任务。
    let task = state.tasks.find(task_id).await?.context("任务不存在")?;
    ensure!(
        ["running", "waiting_verification"].contains(&task.state.as_str()),
        "该任务已结束"
    );
    if task.kind == "score" {
        crate::ai::audit::finish_task(&state.pool, &task.account_id, task_id, "cancelled").await?;
    }
    if task.kind == "deliver" {
        crate::db::DeliveryRepository::finish_task(&state.pool, task_id).await?;
    }
    state.tasks.finish(task_id, "cancelled").await?;
    state.verifications.lock().await.remove(task_id);
    Ok(json!({"status":"cancelled"}))
}
