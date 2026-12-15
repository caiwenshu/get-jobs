pub use super::applicability::Adjustment;
use crate::model::Rules;
use anyhow::{Result, ensure};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

pub const DIMENSIONS: [&str; 5] = [
    "skills",
    "responsibilities",
    "experience",
    "industry",
    "education",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dimension {
    pub name: String,
    pub applicable: bool,
    pub rating: u8,
    pub reason: String,
    pub jd_evidence: String,
    pub resume_evidence: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Period {
    pub start: String,
    pub end: String,
    pub resume_evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub name: String,
    pub status: String,
    pub jd_evidence: String,
    pub resume_evidence: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub job_id: String,
    pub dimensions: Vec<Dimension>,
    pub required_years: Option<f64>,
    pub relevant_periods: Vec<Period>,
    // Old model-supplied percentages are accepted for decoding only, then overwritten.
    #[serde(default)]
    pub core_skill_coverage: u8,
    #[serde(default)]
    pub core_skills: Vec<super::core_skills::Skill>,
    pub hard_constraints: Vec<Constraint>,
    pub education_checks: Vec<super::education::EducationCheck>,
    pub gaps: Vec<String>,
    pub greeting: String,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Scored {
    pub score: f64,
    pub recommendation: String,
    pub dimension_scores: Vec<DimensionScore>,
    pub related_months: u32,
    pub assessment: Assessment,
    pub core_coverage: super::core_skills::Coverage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub core_skill_sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_adjustments: Vec<super::resume_supplement::SkillAdjustment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<Adjustment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_adjustments: Vec<super::consistency::EvidenceAdjustment>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct DimensionScore {
    pub name: String,
    pub earned: f64,
    pub weight: u32,
    pub applicable: bool,
}
fn canonical(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}
pub(super) fn has_quote(text: &str, quote: &str) -> bool {
    !quote.trim().is_empty() && canonical(text).contains(&canonical(quote))
}

fn month(s: &str) -> Result<i32> {
    let d = NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d")?;
    Ok(d.year() * 12 + d.month0() as i32)
}
pub fn related_months(periods: &[Period], resume: &str, as_of: NaiveDate) -> Result<u32> {
    let current = as_of.year() * 12 + as_of.month0() as i32;
    let mut intervals = Vec::new();
    for p in periods {
        ensure!(has_quote(resume, &p.resume_evidence), "年限证据不在简历中");
        let digits: String = p
            .resume_evidence
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        ensure!(
            digits.contains(&p.start.replace('-', "")),
            "起始月份没有简历依据"
        );
        let start = month(&p.start)?;
        let end = if p.end == "present" {
            ensure!(
                p.resume_evidence.contains("至今")
                    || p.resume_evidence.to_lowercase().contains("present"),
                "当前任职必须注明至今/present"
            );
            current
        } else {
            ensure!(
                digits.contains(&p.end.replace('-', "")),
                "结束月份没有简历依据"
            );
            month(&p.end)?
        };
        ensure!(
            start <= end && end <= current && start >= 1900 * 12,
            "工作时间范围无效"
        );
        intervals.push((start, end + 1));
    }
    intervals.sort_unstable();
    let mut total = 0;
    let mut last_end = i32::MIN;
    for (start, end) in intervals {
        total += (end - start.max(last_end)).max(0);
        last_end = last_end.max(end);
    }
    Ok(total as u32)
}

pub fn score(
    mut a: Assessment,
    rules: &Rules,
    resume: &str,
    jd: &str,
    as_of: NaiveDate,
) -> Result<Scored> {
    rules.validate()?;
    let mut evidence_adjustments = super::consistency::core(&mut a.core_skills, jd)?;
    let core_coverage =
        super::core_skills::calculate(&a.core_skills, rules.minimum_core_coverage, resume, jd)?;
    a.core_skill_coverage = core_coverage.percentage;
    let education_cap = super::education::apply(&mut a, resume, jd)?;
    ensure!(
        a.dimensions.len() == 5 && a.core_skill_coverage <= 100,
        "评分维度或技能覆盖率不合法"
    );
    ensure!(
        !a.greeting.trim().is_empty() && a.greeting.chars().count() <= 200,
        "问候草稿必须为 1～200 字"
    );
    let related = related_months(&a.relevant_periods, resume, as_of)?;
    let mut points = 0.0;
    let mut denominator = 0;
    let mut dims = Vec::new();
    let mut adjustments = Vec::new();
    for (i, name) in DIMENSIONS.iter().enumerate() {
        let found: Vec<_> = a
            .dimensions
            .iter()
            .enumerate()
            .filter(|(_, d)| d.name == *name)
            .map(|(i, _)| i)
            .collect();
        ensure!(found.len() == 1, "维度缺失或重复: {name}");
        let d = &mut a.dimensions[found[0]];
        ensure!(
            d.rating <= 4 && !d.reason.trim().is_empty(),
            "匹配等级应为 0～4，并提供理由"
        );
        ensure!(i > 1 || d.applicable, "技能和职责必须评估");
        if !d.applicable {
            ensure!(d.rating == 0, "不适用维度不能打分");
        }
        if let Some(adjustment) = super::experience::normalize(d, a.required_years, resume, jd)? {
            adjustments.push(adjustment);
        }
        if let Some(adjustment) = super::experience::resolve_evidence(
            d,
            a.required_years,
            &a.relevant_periods,
            related,
            jd,
        )? {
            if adjustment.code == "EXPERIENCE_NO_VERIFIABLE_PERIOD" {
                a.gaps.push(
                    "JD要求的相关经验年限缺少可核验起止年月，本次按0个月计分，待本人核对补充。"
                        .into(),
                );
            }
            adjustments.push(adjustment);
        }
        if let Some(adjustment) = super::education::normalize(d, &a.education_checks, resume, jd)? {
            adjustments.push(adjustment);
        }
        if let Some(adjustment) = super::consistency::industry(d, resume, jd)? {
            adjustments.push(adjustment);
        }
        if let Some(adjustment) = super::consistency::dimension(d, jd)? {
            evidence_adjustments.push(adjustment);
        }
        if d.applicable {
            ensure!(has_quote(jd, &d.jd_evidence), "JD 引文缺失或不存在: {name}");
            if d.rating > 0 {
                ensure!(
                    d.resume_evidence
                        .as_ref()
                        .is_some_and(|q| has_quote(resume, q)),
                    "简历引文缺失或不存在: {name}"
                );
            }
        }
        let ratio = if *name == "experience" && d.applicable {
            let years = a
                .required_years
                .ok_or_else(|| anyhow::anyhow!("年限要求缺失"))?;
            ensure!(
                years.is_finite() && years > 0.0 && years <= 60.0,
                "年限要求无效"
            );
            (f64::from(related) / (years * 12.0)).min(1.0)
        } else if *name == "education" {
            (f64::from(d.rating) / 4.0).min(education_cap)
        } else {
            f64::from(d.rating) / 4.0
        };
        let earned = if d.applicable {
            f64::from(rules.weights[i]) * ratio
        } else {
            0.0
        };
        if d.applicable {
            denominator += rules.weights[i];
            points += earned;
        }
        dims.push(DimensionScore {
            name: name.to_string(),
            earned,
            weight: rules.weights[i],
            applicable: d.applicable,
        });
    }
    let mut blocked = false;
    let mut unknown = false;
    for c in &a.hard_constraints {
        ensure!(
            !c.name.trim().is_empty() && has_quote(jd, &c.jd_evidence),
            "硬性条件缺少职位依据"
        );
        ensure!(
            ["pass", "fail", "unknown"].contains(&c.status.as_str()),
            "硬性条件状态无效"
        );
        if c.status == "pass" {
            ensure!(
                c.resume_evidence
                    .as_ref()
                    .is_some_and(|q| has_quote(resume, q)),
                "硬性条件通过缺少简历依据"
            );
        }
        blocked |= c.status == "fail";
        unknown |= c.status == "unknown";
    }
    let score = (points / f64::from(denominator) * 1000.0).round() / 10.0;
    let recommendation = if blocked {
        "blocked"
    } else if unknown {
        "review"
    } else if score >= rules.threshold && a.core_skill_coverage >= rules.minimum_core_coverage {
        "eligible_preview"
    } else {
        "below_threshold"
    };
    Ok(Scored {
        score,
        recommendation: recommendation.into(),
        dimension_scores: dims,
        related_months: related,
        assessment: a,
        core_coverage,
        core_skill_sources: vec![],
        skill_adjustments: vec![],
        adjustments,
        evidence_adjustments,
    })
}

pub fn score_resume(
    mut a: Assessment,
    rules: &Rules,
    resume: &crate::model::Resume,
    jd: &str,
    as_of: NaiveDate,
) -> Result<Scored> {
    let adjustments = super::resume_supplement::apply(&mut a, resume)?;
    let sources = super::resume_supplement::sources(&a, resume);
    let mut scored = score(
        a,
        rules,
        &super::resume_supplement::source(resume),
        jd,
        as_of,
    )?;
    scored.core_skill_sources = sources;
    scored.skill_adjustments = adjustments;
    Ok(scored)
}

#[cfg(test)]
#[path = "../../tests/unit/scoring.rs"]
mod tests;
