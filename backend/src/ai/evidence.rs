//! Convert model-selected evidence references into literal source quotes before scoring.
use super::{resume_profile::Profile, text::source_segments};
use crate::model::Job;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

pub(super) const INSTRUCTIONS: &str = include_str!("../../prompts/matching-evidence-v2.txt");
pub(super) const OUTPUT_SCHEMA: &str = include_str!("../../prompts/matching-schema-v3.txt");
pub(super) const EDUCATION_RULES: &str = include_str!("../../prompts/matching-education-v1.txt");
pub(super) const EXPERIENCE_RULES: &str = include_str!("../../prompts/matching-experience-v1.txt");
pub(super) const APPLICABILITY_RULES: &str =
    include_str!("../../prompts/matching-applicability-v1.txt");
pub(super) fn system(rules: &str) -> String {
    format!(
        "{rules}\n\n{OUTPUT_SCHEMA}\n\n{INSTRUCTIONS}\n\n{EDUCATION_RULES}\n\n{EXPERIENCE_RULES}\n\n{APPLICABILITY_RULES}\n\n{}\n\n{}\n\n{}",
        super::core_skills::INSTRUCTIONS,
        super::resume_supplement::INSTRUCTIONS,
        super::resume_profile::WIRE_INSTRUCTIONS,
    )
}

pub(super) fn items(jobs: &[Job]) -> Result<Vec<Value>> {
    jobs.iter().map(|job| Ok(json!({"job_id":job.id,"title":job.title,"company":job.company,"salary":job.salary,"location":job.location,"description_segments":source_segments(&job.description)?}))).collect()
}

fn bind(
    object: &mut Value,
    reference: &str,
    quote: &str,
    evidence: &[String],
    nullable: bool,
) -> Result<()> {
    let object = object.as_object_mut().context("证据引用所在条目不是对象")?;
    // Accept already literal v1 replies only through the same strict scorer validation.
    let Some(index) = object.remove(reference) else {
        return Ok(());
    };
    ensure!(
        !object.contains_key(quote),
        "不能同时返回证据编号与引文文本: {reference}"
    );
    let text = if index.is_null() {
        if nullable { Value::Null } else { json!("") }
    } else {
        let index = index
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .with_context(|| format!("证据编号必须为非负整数或null: {reference}"))?;
        json!(
            evidence
                .get(index)
                .with_context(|| format!("证据编号不存在: {reference}={index}"))?
        )
    };
    object.insert(quote.into(), text);
    Ok(())
}

pub(super) fn resolve(mut result: Value, profile: &Profile, job: &Job) -> Result<Value> {
    let jd: Vec<String> = source_segments(&job.description)?
        .into_iter()
        .map(|s| s.text)
        .collect();
    let resume: Vec<String> = profile.wire()["evidence"]
        .as_array()
        .context("简历证据池缺失")?
        .iter()
        .map(|s| s.as_str().unwrap_or_default().to_string())
        .collect();
    let education = result
        .get_mut("education_checks")
        .and_then(Value::as_array_mut)
        .context("评分须分别返回学历和专业检查education_checks，请核对模型响应")?;
    for item in education {
        bind(item, "jd_evidence_id", "jd_evidence", &jd, false)?;
        bind(item, "resume_evidence_id", "resume_evidence", &resume, true)?;
        if item["requirement"] != "none" && item["resume_evidence"].is_string() {
            let quote = item["resume_evidence"].as_str().unwrap_or_default();
            ensure!(
                profile
                    .facts
                    .iter()
                    .any(|fact| fact.kind == "education" && fact.evidence == quote),
                "学历或专业须引用教育事实，不能用项目、工作或学校名称推断"
            );
        }
    }
    for key in [
        "dimensions",
        "hard_constraints",
        "relevant_periods",
        "core_skills",
    ] {
        for (index, item) in result
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .with_context(|| format!("评分缺少数组: {key}"))?
            .iter_mut()
            .enumerate()
        {
            if key != "relevant_periods" {
                bind(item, "jd_evidence_id", "jd_evidence", &jd, false)
                    .with_context(|| format!("{key}第{}项JD证据引用错误", index + 1))?;
            }
            bind(
                item,
                "resume_evidence_id",
                "resume_evidence",
                &resume,
                key != "relevant_periods",
            )
            .with_context(|| format!("{key}第{}项简历证据引用错误", index + 1))?;
            let academic_quote = item["resume_evidence"].as_str().is_some_and(|quote| {
                profile
                    .facts
                    .iter()
                    .any(|fact| fact.kind == "education" && fact.evidence == quote)
            });
            let work_claim = key == "relevant_periods"
                || (key == "dimensions"
                    && matches!(item["name"].as_str(), Some("responsibilities" | "industry"))
                    && item["rating"].as_u64().is_some_and(|rating| rating > 0));
            ensure!(
                !academic_quote || !work_claim,
                "教育记录不能作为任职期间、项目职责或行业经验的证据"
            );
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../../tests/unit/ai_evidence.rs"]
mod tests;
