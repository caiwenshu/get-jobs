//! 只执行落库职位的筛选、缓存与AI评分；不操作招聘平台。
use super::{client as ai, engine as scoring, resume_profile};
use crate::{
    AppState,
    db::MatchCache,
    model::*,
    service::{filtering, persistence, salary},
};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use sqlx::types::Json;
use tokio_util::sync::CancellationToken;

pub async fn run_task(state: &AppState, task: &Task, cancel: &CancellationToken) -> Result<()> {
    let snapshot = &task.details.0["snapshot"];
    let config: AiConfig = serde_json::from_value(snapshot["ai"].clone())?;
    let key = config.key(&state.ai_keys).await?;
    let rules: Rules = serde_json::from_value(snapshot["rules"].clone())?;
    let salary_config: BossConfig = serde_json::from_value(
        snapshot
            .get("salary_filter")
            .cloned()
            .unwrap_or_else(|| json!({})),
    )?;
    let resume = state
        .resumes
        .find(
            &task.account_id,
            snapshot["resume_id"].as_str().context("任务缺少简历版本")?,
        )
        .await?;
    let rule_hash = rules.cache_hash();
    let prompt: super::types::PromptSnapshot = snapshot
        .get("prompt")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_else(super::types::PromptSnapshot::builtin);
    let ai_hash = prompt.cache_hash(&config);
    let cutoff = now()
        .checked_sub_months(chrono::Months::new(rules.validity_months))
        .context("有效期无效")?;
    let blacklist = state.blacklists.list(&task.account_id).await?;
    let mut pending = Vec::new();
    let mut reused = 0;
    let mut excluded = 0;
    let mut salary_filtered = 0;
    let mut cursor = String::new();
    'pages: loop {
        ensure!(!cancel.is_cancelled(), "任务已停止");
        let jobs = state.jobs.page(&task.account_id, &cursor).await?;
        if jobs.is_empty() {
            break;
        }
        for job in jobs {
            cursor = job.id.clone();
            let input = JobInput {
                platform_job_id: job.platform_job_id.clone(),
                title: job.title.clone(),
                company: job.company.clone(),
                recruiter: job.recruiter.clone(),
                ..Default::default()
            };
            if let Some(reason) = filtering::blocked(&input, &blacklist) {
                excluded += 1;
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job.id),
                    "blacklisted",
                    json!({"reason":reason}),
                )
                .await?;
                continue;
            }
            let salary = salary::check(&job.salary, &salary_config);
            if let Some(reason) = salary.reason {
                salary_filtered += 1;
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job.id),
                    "salary_filtered",
                    json!({"reason":reason,"salary":job.salary,"status":salary.status}),
                )
                .await?;
                continue;
            }
            let cached = state
                .matches
                .cached(MatchCache {
                    job_id: &job.id,
                    account_id: &task.account_id,
                    resume_id: &resume.id,
                    resume_hash: &resume.content_hash,
                    job_hash: &job.content_hash,
                    rules_hash: &rule_hash,
                    ai_hash: &ai_hash,
                    now: now(),
                    cutoff,
                })
                .await?;
            if let Some(match_id) = cached {
                reused += 1;
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job.id),
                    "score_reused",
                    json!({"match_id":match_id}),
                )
                .await?;
            } else {
                persistence::event(
                    &state.pool,
                    task,
                    Some(&job.id),
                    "score_queued",
                    json!({"message":"已通过筛选，等待简历资料准备后匹配"}),
                )
                .await?;
                pending.push(job);
            }
            if pending.len() >= 1000 {
                break 'pages;
            }
        }
    }
    let total = pending.len();
    state.tasks.progress(&task.id,json!({"phase":"preparing_resume","total":total,"queued":total,"reused":reused,"excluded":excluded,"salary_filtered":salary_filtered,"scored":0,"failed":0})).await?;
    let profile = if total > 0 {
        Some(
            resume_profile::prepare(state, task, &config, &resume, cancel)
                .await
                .map_err(|error| {
                    let message = format!("简历资料准备失败，尚未开始岗位匹配：{error}");
                    if let Some(dependency) = error.downcast_ref::<crate::error::DependencyError>()
                    {
                        anyhow::Error::new(crate::error::DependencyError::new(
                            dependency.code,
                            message,
                        ))
                    } else {
                        anyhow::anyhow!(message)
                    }
                })?,
        )
    } else {
        None
    };
    let mut usage = ai::UsageTotals::default();
    let mut ai_requests = 0u32;
    if let Some(p) = &profile {
        for measured in &p.usages {
            usage.include(Some(measured));
        }
        ai_requests += p.requests;
    }
    let mut succeeded = 0;
    let mut failed = 0;
    let mut failure_examples = Vec::new();
    let matching_profile = profile
        .as_ref()
        .map(|p| super::resume_supplement::matching_profile(&p.profile, &resume))
        .transpose()?;
    let mut batches = super::batching::plan(pending.len(), config.batch_size);
    let mut batch_no = 0;
    let mut retried = 0;
    if total > 0 && config.batch_size > super::batching::MAX_DETAILED_BATCH {
        persistence::event(&state.pool,task,None,"score_batch_size_adjusted",json!({"message":"核心技能明细模式每批最多3个职位，避免响应截断；明确截断时会继续拆小重试","configured":config.batch_size,"effective":super::batching::MAX_DETAILED_BATCH})).await?;
    }
    while let Some(range) = batches.pop_front() {
        batch_no += 1;
        let batch = &pending[range.clone()];
        let previous_succeeded = succeeded;
        let previous_failed = failed;
        tracing::info!(event="score_batch_started",batch_no,jobs=batch.len(),job_ids=?batch.iter().map(|j|j.id.as_str()).collect::<Vec<_>>(),"开始职位评分批次");
        ensure!(!cancel.is_cancelled(), "任务已停止");
        let current = state
            .resumes
            .latest(&task.account_id)
            .await?
            .context("请先为账户保存简历文字")?;
        ensure!(
            current.id == resume.id,
            "简历已更新，请重新开启评分以使用新版本"
        );
        let prepared = profile.as_ref().context("简历资料尚未准备")?;
        let wire_profile = matching_profile.as_ref().context("匹配资料尚未准备")?;
        let request_profile = resume_profile::Prepared {
            id: prepared.id.clone(),
            profile: wire_profile.clone(),
            usages: vec![],
            requests: 0,
            reused: prepared.reused,
        };
        ai_requests += 1;
        let mut audited = tokio::select! {
            _=cancel.cancelled()=>anyhow::bail!("任务已停止"),
            response=super::matching::request_batch(&state.pool,super::matching::BatchInput{task,config:&config,key:&key,rules:&rules,resume:&resume,profile:&request_profile,prompt:&prompt,jobs:batch,batch_no})=>response?
        };
        let response = audited.result;
        let will_retry = response
            .as_ref()
            .err()
            .and_then(|e| e.downcast_ref::<crate::error::DependencyError>())
            .is_some_and(|e| e.code == "AI_OUTPUT_TRUNCATED")
            && super::batching::split(&mut batches, range);
        if will_retry {
            retried += batch.len();
            persistence::event(&state.pool,task,None,"score_batch_split",json!({"message":"AI输出达到上限，本批原始响应已保留，将拆成更小批次重试；不重复处理其他已成功职位","batch_no":batch_no,"jobs":batch.len(),"ai_request_id":audited.call_id})).await?;
        }
        if response.is_err() {
            usage.include(audited.usage.as_ref());
        }
        if let Ok(reply) = &response {
            usage.include(reply.usage.as_ref());
            persistence::event(
                &state.pool,
                task,
                None,
                "score_batch_usage",
                json!({"batch_no":batch_no,"jobs":batch.len(),"usage":reply.usage,"ai_request_id":reply.request_id}),
            )
            .await?;
        }
        let allowed: Vec<String> = batch.iter().map(|j| j.id.clone()).collect();
        let ai_request_id = Some(audited.call_id.as_str());
        for job in batch {
            let mut audit = audited
                .entries
                .remove(&job.id)
                .context("评分审计条目缺失")?;
            let evaluated = now();
            let result: Result<scoring::Scored> = (|| {
                let value = response
                    .as_ref()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let assessment =
                    ai::grounded_result_for(&value.value, job, &allowed, wire_profile)?;
                scoring::score_resume(
                    assessment,
                    &rules,
                    &resume,
                    &job.description,
                    evaluated.date(),
                )
            })();
            match result {
                Ok(scored) => {
                    let expires = evaluated
                        .checked_add_months(chrono::Months::new(rules.validity_months))
                        .context("有效期超出日期范围")?;
                    let mut result = serde_json::to_value(&scored)?;
                    result["resume_profile_id"] = json!(prepared.id);
                    result["evidence_protocol"] = json!("indexed-v2");
                    result["qualification_protocol"] = json!("education-v1");
                    result["ai_request_id"] = json!(ai_request_id);
                    result["audit_key"] = json!(audit.source_key);
                    result["prompt"] = json!({"id":prompt.id,"title":prompt.title,"content_hash":prompt.content_hash});
                    let record = MatchRecord {
                        id: id(),
                        account_id: task.account_id.clone(),
                        job_id: job.id.clone(),
                        resume_id: resume.id.clone(),
                        resume_hash: resume.content_hash.clone(),
                        job_hash: job.content_hash.clone(),
                        rules_hash: rule_hash.clone(),
                        ai_hash: ai_hash.clone(),
                        score: scored.score,
                        recommendation: scored.recommendation.clone(),
                        result: Json(result),
                        evaluated_at: evaluated,
                        expires_at: expires,
                    };
                    audit.outcome = "success".into();
                    audit.match_id = Some(record.id.clone());
                    audit.score = Some(record.score);
                    audit.result_json = Some(record.result.clone());
                    audit.updated_at = now();
                    persistence::save_match_audited(&state.pool, task, &record, &audit).await?;
                    for adjustment in &scored.adjustments {
                        tracing::info!(event="score_dimension_adjusted",batch_no,ai_request_id,job_id=%job.id,match_id=%record.id,dimension=%adjustment.dimension,code=%adjustment.code,previous_applicable=adjustment.previous_applicable,previous_rating=adjustment.previous_rating,reason=%adjustment.reason,"已按核验证据校正评分字段；原始AI返回保留在审计中");
                    }
                    for adjustment in &scored.evidence_adjustments {
                        tracing::info!(event="score_evidence_adjusted",batch_no,ai_request_id,job_id=%job.id,match_id=%record.id,target=%adjustment.target,name=%adjustment.name,code=%adjustment.code,previous_rating=?adjustment.previous_rating,previous_status=?adjustment.previous_status,reason=%adjustment.reason,"无简历证据的正向评分已保守校正为0；原始AI返回保留在审计中");
                    }
                    tracing::info!(event="score_job_completed",batch_no,ai_request_id,job_id=%job.id,match_id=%record.id,score=record.score,core_coverage=scored.core_coverage.percentage,core_matched=scored.core_coverage.matched,core_partial=scored.core_coverage.partial,core_missing=scored.core_coverage.missing,core_minimum=scored.core_coverage.minimum,core_passed=scored.core_coverage.passed,"职位评分及核心技能计算明细已保存");
                    succeeded += 1;
                }
                Err(e) => {
                    if !will_retry {
                        failed += 1;
                        if failure_examples.len() < 3 {
                            let title: String = job.title.chars().take(80).collect();
                            let reason: String = format!("{e:#}").chars().take(240).collect();
                            failure_examples.push(format!("{title}：{reason}"));
                        }
                    }
                    let code = response
                        .as_ref()
                        .err()
                        .and_then(|e| e.downcast_ref::<crate::error::DependencyError>())
                        .map_or("ASSESSMENT_INVALID", |e| e.code);
                    let stage = if response.is_err() {
                        "ai_response"
                    } else {
                        "assessment_validation"
                    };
                    tracing::warn!(event="score_job_failed",batch_no,job_id=%job.id,code,stage,ai_request_id,error=%format!("{e:#}"),"职位评分未通过");
                    audit.outcome = "failed".into();
                    audit.error_code = Some(code.into());
                    audit.error_message = Some(format!("{e:#}"));
                    audit.updated_at = now();
                    persistence::save_audit_failure(&state.pool,task,&audit,json!({"error":format!("{e:#}"),"code":code,"stage":stage,"batch_no":batch_no,"ai_request_id":ai_request_id,"audit_id":audit.id,"audit_key":audit.source_key,"will_retry":will_retry})).await?;
                }
            }
        }
        tracing::info!(
            event = "score_batch_finished",
            batch_no,
            ai_request_id,
            succeeded = succeeded - previous_succeeded,
            failed = failed - previous_failed,
            "职位评分批次已结束"
        );
        state.tasks.progress(&task.id,json!({"total":total,"scored":succeeded,"reused":reused,"excluded":excluded,"salary_filtered":salary_filtered,"failed":failed,"retried_jobs":retried,"effective_batch_size":config.batch_size.min(super::batching::MAX_DETAILED_BATCH),"profile_reused":profile.as_ref().map(|p|p.reused),"resume_source_chars":resume.content.chars().count(),"resume_profile_chars":profile.as_ref().map(|p|p.profile.wire().to_string().chars().count()),"ai_requests":ai_requests,"ai_usage":if usage.requests_with_usage>0{Some(&usage)}else{None}})).await?;
    }
    state.tasks.progress(&task.id,json!({"total":total,"scored":succeeded,"reused":reused,"excluded":excluded,"salary_filtered":salary_filtered,"failed":failed,"retried_jobs":retried,"effective_batch_size":config.batch_size.min(super::batching::MAX_DETAILED_BATCH),"profile_reused":profile.as_ref().map(|p|p.reused),"resume_source_chars":resume.content.chars().count(),"resume_profile_chars":profile.as_ref().map(|p|p.profile.wire().to_string().chars().count()),"ai_requests":ai_requests,"ai_usage":if usage.requests_with_usage>0{Some(&usage)}else{None}})).await?;
    ensure!(
        failed == 0,
        "本轮{total}个职位评分，成功{succeeded}个、失败{failed}个；{}。已保留成功结果；再次开启将只处理未命中有效缓存的职位",
        failure_examples.join("；")
    );
    Ok(())
}
