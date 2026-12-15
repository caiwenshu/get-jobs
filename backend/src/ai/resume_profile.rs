//! Extract grounded resume facts once per version; reuse across matching batches and tasks.
use super::client as ai;
use super::text::{SourceSegment, source_segments};
use crate::service::persistence;
use crate::{AppState, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::types::Json;
use std::collections::{HashMap, HashSet};
use tokio_util::sync::CancellationToken;

pub const EXTRACTOR_PROMPT: &str = include_str!("../../prompts/resume-profile-v4.txt");
pub const WIRE_INSTRUCTIONS: &str = include_str!("../../prompts/resume-profile-wire-v1.txt");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub kind: String,
    pub keywords: Vec<String>,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub facts: Vec<Fact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftFact {
    kind: String,
    #[serde(default)]
    keywords: Vec<String>,
    evidence_id: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftProfile {
    facts: Vec<DraftFact>,
}

#[derive(Debug, Serialize)]
struct KeywordIssue {
    fact: usize,
    keyword: usize,
    evidence_id: usize,
    reason: &'static str,
}
#[derive(Debug)]
struct ResolvedProfile {
    profile: Profile,
    keyword_issues: Vec<KeywordIssue>,
    education_repairs: usize,
}

fn resolve_reply(
    response: &ai::Reply,
    segments: &[SourceSegment],
    source: &str,
) -> Result<ResolvedProfile> {
    response.validate_output()?;
    let draft: DraftProfile = serde_json::from_str(&response.text).map_err(|_| {
        anyhow::anyhow!("简历资料格式错误：须使用facts、kind、keywords、evidence_id字段")
    })?;
    let mut resolved = draft.resolve(segments)?;
    resolved.education_repairs = resolved.profile.repair_education(source)?;
    resolved.profile.validate(source)?;
    Ok(resolved)
}

impl DraftProfile {
    fn resolve(self, segments: &[SourceSegment]) -> Result<ResolvedProfile> {
        ensure!(
            !self.facts.is_empty() && self.facts.len() <= 64,
            "简历资料缺少职业事实或条目超过64条"
        );
        let mut facts = Vec::new();
        let mut keyword_issues = Vec::new();
        for (index, fact) in self.facts.into_iter().enumerate() {
            let segment = segments
                .get(fact.evidence_id)
                .filter(|s| s.id == fact.evidence_id)
                .with_context(|| {
                    format!(
                        "简历资料第{}条引用了不存在的原文片段编号{}",
                        index + 1,
                        fact.evidence_id
                    )
                })?;
            ensure!(
                fact.keywords.len() <= 12,
                "简历资料第{}条关键词超过12个",
                index + 1
            );
            let mut keywords = Vec::new();
            let mut seen = HashSet::new();
            for (keyword_index, keyword) in fact.keywords.into_iter().enumerate() {
                let term = canonical(&keyword);
                let reason = if term.is_empty() {
                    Some("empty")
                } else if keyword.chars().count() > 80 {
                    Some("too_long")
                } else if !keyword_in_quote(&segment.text, &keyword) {
                    Some("not_in_evidence")
                } else if !seen.insert(term) {
                    Some("duplicate")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    keyword_issues.push(KeywordIssue {
                        fact: index + 1,
                        keyword: keyword_index + 1,
                        evidence_id: segment.id,
                        reason,
                    });
                } else {
                    keywords.push(keyword);
                }
            }
            // Keywords are optional annotations. Never replace, invent or discard the source evidence.
            facts.push(Fact {
                kind: fact.kind,
                keywords,
                evidence: segment.text.clone(),
            });
        }
        Ok(ResolvedProfile {
            profile: Profile { facts },
            keyword_issues,
            education_repairs: 0,
        })
    }
}

fn canonical(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}
fn keyword_in_quote(quote: &str, keyword: &str) -> bool {
    let keyword = keyword.trim();
    if !canonical(quote).contains(&canonical(keyword)) {
        return false;
    }
    if !keyword
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '#' | '.' | '-'))
    {
        return true;
    }
    let quote = quote.to_lowercase();
    let term = keyword.to_lowercase();
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '#');
    quote.match_indices(&term).any(|(start, _)| {
        let end = start + term.len();
        let left = !term.chars().next().is_some_and(char::is_alphanumeric)
            || !quote[..start].chars().next_back().is_some_and(word);
        let right = !term.chars().next_back().is_some_and(char::is_alphanumeric)
            || !quote[end..].chars().next().is_some_and(word);
        left && right
    })
}
fn education_records(source: &str) -> Result<Vec<SourceSegment>> {
    Ok(source_segments(source)?
        .into_iter()
        .filter(|segment| {
            let text = canonical(&segment.text);
            segment.text.chars().count() <= 200
                && ["大学", "学院", "university", "college"]
                    .iter()
                    .any(|word| text.contains(word))
                && ["本科", "学士", "硕士", "博士", "大专", "专科"]
                    .iter()
                    .any(|word| text.contains(word))
                && ![
                    "负责",
                    "开发",
                    "设计",
                    "客户",
                    "服务于",
                    "招生",
                    "面向",
                    "管理系统",
                    "任职",
                    "就职",
                    "招聘",
                    "要求",
                    "及以上",
                ]
                .iter()
                .any(|word| text.contains(word))
        })
        .collect())
}
impl Profile {
    // Only self-contained, explicit academic records are repaired. Never relabel client projects.
    fn repair_education(&mut self, source: &str) -> Result<usize> {
        let mut repairs = 0;
        for segment in education_records(source)? {
            let quote = canonical(&segment.text);
            let mut found = false;
            self.facts.retain_mut(|fact| {
                if canonical(&fact.evidence) != quote {
                    return true;
                }
                if found {
                    repairs += 1;
                    return false;
                }
                found = true;
                if fact.kind != "education" {
                    fact.kind = "education".into();
                    repairs += 1;
                }
                true
            });
            if !found {
                self.facts.push(Fact {
                    kind: "education".into(),
                    keywords: vec![],
                    evidence: segment.text,
                });
                repairs += 1;
            }
        }
        Ok(repairs)
    }
    pub fn validate(&self, source: &str) -> Result<()> {
        ensure!(
            !self.facts.is_empty() && self.facts.len() <= 64,
            "简历资料缺少职业事实或条目过多"
        );
        ensure!(
            serde_json::to_string(self)?.chars().count() <= 12000,
            "简历资料过长，请精简简历或调整模型后重试"
        );
        let academic_records = education_records(source)?;
        let source = canonical(source);
        let mut seen = HashSet::new();
        for (index, fact) in self.facts.iter().enumerate() {
            ensure!(
                [
                    "skill",
                    "experience",
                    "project",
                    "industry",
                    "education",
                    "certification",
                    "achievement",
                    "preference"
                ]
                .contains(&fact.kind.as_str()),
                "简历资料类型不合法"
            );
            let quote = canonical(&fact.evidence);
            ensure!(!quote.is_empty(), "简历资料第{}条证据为空", index + 1);
            ensure!(
                fact.evidence.chars().count() <= 360,
                "简历资料第{}条证据超过360字（实际{}字）",
                index + 1,
                fact.evidence.chars().count()
            );
            ensure!(
                source.contains(&quote),
                "简历资料第{}条证据不在原文中",
                index + 1
            );
            ensure!(fact.keywords.len() <= 12, "简历资料关键词数量不合法");
            let mut terms = HashSet::new();
            for (keyword_index, keyword) in fact.keywords.iter().enumerate() {
                let term = canonical(keyword);
                ensure!(
                    !term.is_empty()
                        && keyword.chars().count() <= 80
                        && keyword_in_quote(&fact.evidence, keyword),
                    "简历资料第{}条第{}个关键词缺少对应原文证据",
                    index + 1,
                    keyword_index + 1
                );
                ensure!(terms.insert(term), "简历资料包含重复关键词");
            }
            let mut terms: Vec<_> = terms.into_iter().collect();
            terms.sort();
            ensure!(
                seen.insert(fingerprint(&(&fact.kind, terms, quote))),
                "简历资料包含重复事实"
            );
        }
        for segment in academic_records {
            let quote = canonical(&segment.text);
            ensure!(
                self.facts
                    .iter()
                    .any(|fact| fact.kind == "education" && canonical(&fact.evidence) == quote),
                "简历包含明确教育记录，须归为education并保留学校、学历及专业原文"
            );
            ensure!(
                !self
                    .facts
                    .iter()
                    .any(|fact| fact.kind != "education" && canonical(&fact.evidence) == quote),
                "教育记录不能作为项目、工作或行业经历"
            );
        }
        Ok(())
    }
    /// Share literal evidence across facts instead of repeating long quotations in every field.
    pub fn wire(&self) -> Value {
        let mut evidence = Vec::new();
        let mut indices = HashMap::new();
        let mut facts = Vec::new();
        for fact in &self.facts {
            let key = canonical(&fact.evidence);
            let index = *indices.entry(key).or_insert_with(|| {
                let n = evidence.len();
                evidence.push(&fact.evidence);
                n
            });
            facts.push(json!([fact.kind, fact.keywords, index]));
        }
        json!({"facts":facts,"evidence":evidence})
    }
}

pub fn extractor_hash(config: &AiConfig) -> String {
    fingerprint(&(
        &config.base_url,
        &config.model,
        "resume-profile-segments-v4",
        EXTRACTOR_PROMPT,
    ))
}

pub struct Prepared {
    pub id: String,
    pub profile: Profile,
    pub usages: Vec<ai::Usage>,
    pub requests: u32,
    pub reused: bool,
}

fn preview_record(record: ResumeProfileRecord, resume: &Resume, current: bool) -> Value {
    // Never display another source/version as this resume, even if the caller already scoped SQL.
    if record.account_id != resume.account_id
        || record.resume_id != resume.id
        || record.resume_hash != resume.content_hash
    {
        return json!({"resume_id":resume.id,"state":"invalid","reason":"简历资料的账户或源版本不一致，不能作为当前资料展示","profile":null});
    }
    let validated = serde_json::from_value::<Profile>(record.data.0)
        .map_err(anyhow::Error::from)
        .and_then(|profile| {
            profile.validate(&resume.content)?;
            Ok(profile)
        });
    match validated {
        Ok(profile) => {
            json!({"resume_id":resume.id,"state":if current {"ready"} else {"historical"},"reason":if current {None} else {Some("当前AI配置已变化，下方是此简历此前生成的资料；下次有待评分职位时将按当前配置准备")},"profile":{"id":record.id,"created_at":record.created_at,"source_chars":record.source_chars,"profile_chars":record.profile_chars,"input_tokens":record.input_tokens,"output_tokens":record.output_tokens,"facts":profile.facts}})
        }
        Err(error) => {
            json!({"resume_id":resume.id,"state":"invalid","reason":format!("已保存资料未通过原文或结构校验：{error}"),"profile":null})
        }
    }
}

/// Read-only view of the same cache priority used by scoring. No events, writes or AI calls.
pub async fn preview(state: &AppState, resume: &Resume, config: &AiConfig) -> Result<Value> {
    let extractor_hash = extractor_hash(config);
    if let Some(record) = state
        .resume_profiles
        .cached(
            &resume.account_id,
            &resume.id,
            &resume.content_hash,
            &extractor_hash,
        )
        .await?
    {
        return Ok(preview_record(record, resume, true));
    }
    if let Some(record) = state
        .resume_profiles
        .latest_for_resume(&resume.account_id, &resume.id, &resume.content_hash)
        .await?
    {
        return Ok(preview_record(record, resume, false));
    }
    Ok(
        json!({"resume_id":resume.id,"state":"empty","reason":"当前简历尚未生成AI精简资料。开启AI评分且有职位需要新评分时，会先整理并保存资料；导入、保存、查看或刷新都不会请求AI。","profile":null}),
    )
}

pub async fn prepare(
    state: &AppState,
    task: &Task,
    config: &AiConfig,
    resume: &Resume,
    cancel: &CancellationToken,
) -> Result<Prepared> {
    let extractor_hash = extractor_hash(config);
    if let Some(record) = state
        .resume_profiles
        .cached(
            &resume.account_id,
            &resume.id,
            &resume.content_hash,
            &extractor_hash,
        )
        .await
        .context("读取SQLite简历缓存失败，请检查数据库文件与完整备份")?
    {
        let profile: Profile =
            serde_json::from_value(record.data.0).context("缓存的简历资料格式不合法")?;
        profile
            .validate(&resume.content)
            .context("当前简历资料缓存校验失败")?;
        persistence::event(&state.pool,task,None,"resume_profile_reused",json!({"profile_id":record.id,"resume_id":resume.id,"source_chars":record.source_chars,"profile_chars":record.profile_chars})).await?;
        return Ok(Prepared {
            id: record.id,
            profile,
            usages: vec![],
            requests: 0,
            reused: true,
        });
    }
    // Editing only declared skills must not pay for extracting the same PDF body again.
    if let Some(previous) = state
        .resume_profiles
        .same_body(&resume.account_id, &resume.content, &extractor_hash)
        .await?
    {
        let profile: Profile = serde_json::from_value(previous.data.0.clone())?;
        if profile.validate(&resume.content).is_ok() {
            let copied = ResumeProfileRecord {
                id: id(),
                account_id: resume.account_id.clone(),
                resume_id: resume.id.clone(),
                resume_hash: resume.content_hash.clone(),
                extractor_hash: extractor_hash.clone(),
                data: previous.data,
                source_chars: previous.source_chars,
                profile_chars: previous.profile_chars,
                input_tokens: None,
                output_tokens: None,
                created_at: now(),
            };
            persistence::save_profile(&state.pool, &copied).await?;
            persistence::event(&state.pool, task, None, "resume_profile_reused", json!({"profile_id":copied.id,"resume_id":resume.id,"source_profile_id":previous.id,"message":"简历正文相同，已复用原文画像；本人技术补充在匹配时独立加入，不额外提取"})).await?;
            return Ok(Prepared {
                id: copied.id,
                profile,
                usages: vec![],
                requests: 0,
                reused: true,
            });
        }
    }
    ensure!(!cancel.is_cancelled(), "任务已停止");
    let latest = state
        .resumes
        .latest(&resume.account_id)
        .await?
        .context("简历版本不存在")?;
    ensure!(latest.id == resume.id, "简历已更新，请重新开启评分");
    let segments = source_segments(&resume.content)?;
    persistence::event(&state.pool,task,None,"resume_profile_started",json!({"message":"按编号原文片段提取简历资料，尚未开始岗位匹配","segments":segments.len(),"source_chars":resume.content.chars().count()})).await?;
    let mut usages = Vec::new();
    let mut usage = ai::UsageTotals::default();
    let mut requests = 0;
    let mut feedback: Option<String> = None;
    let mut accepted = None;
    let key = config.key(&state.ai_keys).await?;
    for attempt in 1..=2 {
        let response = tokio::select! {
            _=cancel.cancelled()=>anyhow::bail!("任务已停止"),
            result=ai::request_measured(config,&key,EXTRACTOR_PROMPT,None,json!({"purpose":"extract_resume_profile","resume_segments":segments,"validation_feedback":feedback}))=>result?
        };
        requests += 1;
        let profile = resolve_reply(&response, &segments, &resume.content);
        usage.include(response.usage.as_ref());
        if let Some(measured) = response.usage {
            usages.push(measured);
        }
        match profile {
            Ok(profile) => {
                accepted = Some(profile);
                break;
            }
            Err(error) => {
                let message = error.to_string();
                persistence::event(&state.pool,task,None,"profile_validation_failed",json!({"error":message,"attempt":attempt,"will_retry":attempt==1,"usage":usage})).await?;
                if attempt == 2 {
                    anyhow::bail!("简历资料提取校验失败（已尝试2次）：{error}");
                }
                persistence::event(&state.pool,task,None,"resume_profile_retry",json!({"message":"首次资料校验未通过，将按反馈纠正一次；不会用无依据的资料评分"})).await?;
                feedback = Some(message);
            }
        }
    }
    let ResolvedProfile {
        profile,
        keyword_issues,
        education_repairs,
    } = accepted.context("未取得通过原文校验的简历资料")?;
    ensure!(!cancel.is_cancelled(), "任务已停止");
    let current = state
        .resumes
        .latest(&resume.account_id)
        .await?
        .context("简历版本不存在")?;
    ensure!(current.id == resume.id, "简历已更新，请重新开启评分");
    let record = ResumeProfileRecord {
        id: id(),
        account_id: resume.account_id.clone(),
        resume_id: resume.id.clone(),
        resume_hash: resume.content_hash.clone(),
        extractor_hash,
        data: Json(serde_json::to_value(&profile)?),
        source_chars: resume.content.chars().count() as u32,
        profile_chars: profile.wire().to_string().chars().count() as u32,
        input_tokens: (usage.requests_with_usage > 0).then_some(usage.input_tokens),
        output_tokens: (usage.requests_with_usage > 0).then_some(usage.output_tokens),
        created_at: now(),
    };
    persistence::save_profile(&state.pool, &record).await?;
    if education_repairs > 0 {
        persistence::event(&state.pool,task,None,"profile_education_repaired",json!({"message":"已按明确学校、学历与专业原文校正教育归类；不按PDF章节位置推断项目或行业","repairs":education_repairs,"profile_id":record.id})).await?;
    }
    if !keyword_issues.is_empty() {
        tracing::info!(
            event = "profile_keywords_filtered",
            filtered_keywords = keyword_issues.len(),
            facts = profile.facts.len(),
            "已排除无原文依据、空白、过长或重复的关键词，完整原文证据保留"
        );
        persistence::event(&state.pool,task,None,"profile_keywords_filtered",json!({"message":format!("已排除{}个无原文依据、空白、过长或重复的关键词；保留全部{}条原文证据用于匹配，不按关键词数量评分",keyword_issues.len(),profile.facts.len()),"filtered_keywords":keyword_issues.len(),"issues":keyword_issues,"profile_id":record.id})).await?;
    }
    persistence::event(&state.pool,task,None,"resume_profile_created",json!({"message":"原文证据已校验，可以开始岗位匹配","profile_id":record.id,"resume_id":resume.id,"facts":profile.facts.len(),"source_chars":record.source_chars,"profile_chars":record.profile_chars,"usage":usage,"ai_requests":requests})).await?;
    Ok(Prepared {
        id: record.id,
        profile,
        usages,
        requests,
        reused: false,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/resume_profile.rs"]
mod tests;
