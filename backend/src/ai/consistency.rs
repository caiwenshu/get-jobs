//! Repair contradictory flags conservatively; never invent evidence or positive points.
use super::{
    applicability::{self, Adjustment},
    core_skills::{Skill, Status},
    engine::{Dimension, has_quote},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct EvidenceAdjustment {
    pub target: String,
    pub name: String,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_rating: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_status: Option<String>,
    pub reason: String,
}

pub(super) fn core(skills: &mut [Skill], jd: &str) -> Result<Vec<EvidenceAdjustment>> {
    let mut adjustments = Vec::new();
    for (index, skill) in skills.iter_mut().enumerate() {
        let previous_status = match skill.status {
            Status::Matched => "matched",
            Status::Partial => "partial",
            Status::Missing => continue,
        };
        // A supplied quote, even an empty/invalid one, must still pass strict validation.
        if skill.resume_evidence.is_some() {
            continue;
        }
        ensure!(
            (1..=100).contains(&skill.name.trim().chars().count())
                && (1..=600).contains(&skill.reason.trim().chars().count()),
            "核心技能第{}项名称或判断理由缺失/过长",
            index + 1
        );
        ensure!(
            has_quote(jd, &skill.jd_evidence),
            "核心技能第{}项缺少JD原文依据",
            index + 1
        );
        let explanation =
            "模型未提供简历证据，系统按未找到证据计0，保留本项分母；不代表本人一定不会。";
        let original: String = skill
            .reason
            .chars()
            .take(600 - explanation.chars().count() - 1)
            .collect();
        skill.reason = format!("{original}；{explanation}");
        skill.status = Status::Missing;
        adjustments.push(EvidenceAdjustment {
            target: "core_skill".into(),
            name: skill.name.clone(),
            code: "CORE_SKILL_NO_RESUME_EVIDENCE".into(),
            previous_rating: None,
            previous_status: Some(previous_status.into()),
            reason: format!("核心技能第{}项：{explanation}", index + 1),
        });
    }
    Ok(adjustments)
}

pub(super) fn dimension(d: &mut Dimension, jd: &str) -> Result<Option<EvidenceAdjustment>> {
    if !matches!(d.name.as_str(), "skills" | "responsibilities" | "industry")
        || !d.applicable
        || d.rating == 0
        || d.resume_evidence.is_some()
    {
        return Ok(None);
    }
    // Keep the original applicability/weight. Missing candidate evidence is not a missing JD requirement.
    ensure!(
        has_quote(jd, &d.jd_evidence),
        "JD 引文缺失或不存在: {}",
        d.name
    );
    let previous_rating = d.rating;
    d.rating = 0;
    let explanation = "模型给出正等级但未提供简历证据，系统保留本项适用状态和权重，按0分计算。";
    d.reason = format!("{}；{explanation}", d.reason);
    Ok(Some(EvidenceAdjustment {
        target: "dimension".into(),
        name: d.name.clone(),
        code: "DIMENSION_NO_RESUME_EVIDENCE".into(),
        previous_rating: Some(previous_rating),
        previous_status: None,
        reason: explanation.into(),
    }))
}

pub(super) fn industry(d: &mut Dimension, resume: &str, jd: &str) -> Result<Option<Adjustment>> {
    let reason: String = d
        .reason
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let text: String = jd
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    // Correct only an explicit N/A statement with a contradictory flag, not arbitrary missing evidence.
    // Possible industry/background requirements veto repair; they remain available for manual audit.
    if d.name != "industry"
        || !d.applicable
        || d.rating != 0
        || !d.jd_evidence.is_empty()
        || d.resume_evidence.is_some()
        || !["industry不适用", "行业不适用", "行业维度不适用"]
            .iter()
            .any(|statement| reason.contains(statement))
        || ["不能", "不可", "不应", "并非", "不是", "待确认", "待核对"]
            .iter()
            .any(|negation| reason.contains(negation))
        || [
            "行业",
            "业务背景",
            "业务经验",
            "从业",
            "领域背景",
            "industry",
            "domain",
            "sector",
        ]
        .iter()
        .any(|hint| text.contains(hint))
    {
        return Ok(None);
    }
    Ok(Some(applicability::not_applicable(
        d,
        resume,
        jd,
        "INDUSTRY_NOT_REQUIRED",
        "模型已明确说明行业不适用，JD未见行业/业务背景要求线索；修正冲突的适用标记，不凭公司业务新增行业门槛",
    )?))
}

#[cfg(test)]
#[path = "../../tests/unit/consistency.rs"]
mod tests;
