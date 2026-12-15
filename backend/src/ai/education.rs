//! 学历与专业分别校验；明确必需条件独立于加权总分。
use super::engine::{Assessment, Constraint};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EducationCheck {
    pub name: String,
    pub requirement: String,
    pub status: String,
    pub reason: String,
    pub candidate: Option<String>,
    pub jd_evidence: String,
    pub resume_evidence: Option<String>,
}

fn has_quote(source: &str, quote: &str) -> bool {
    let canonical = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    !quote.trim().is_empty() && canonical(source).contains(&canonical(quote))
}

/// Refuse automatic N/A repair when any academic/credential wording might be a requirement.
/// Technical authentication and software licensing are not academic credentials.
fn has_qualification_hint(jd: &str) -> bool {
    let original: String = jd.chars().flat_map(char::to_lowercase).collect();
    let text: String = original
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace('⼤', "大")
        .replace('⼠', "士")
        .replace('⾼', "高")
        .replace('⽣', "生");
    let mut credential_text = text.clone();
    for technical in [
        "会话认证",
        "身份认证",
        "接口认证",
        "用户认证",
        "token认证",
        "oauth认证",
        "oidc认证",
        "jwt认证",
        "api认证",
        "单点认证",
        "双因素认证",
        "多因素认证",
        "认证授权",
        "认证流程",
        "认证机制",
        "认证系统",
        "认证服务",
    ] {
        credential_text = credential_text.replace(technical, "");
    }
    if credential_text.contains("认证") {
        return true;
    }
    [
        "学历",
        "学位",
        "本科",
        "学士",
        "硕士",
        "博士",
        "研究生",
        "大专",
        "专科",
        "中专",
        "职高",
        "高中",
        "大学",
        "学院",
        "毕业",
        "专业",
        "教育背景",
        "受教育",
        "证书",
        "资格证",
        "持证",
        "执业",
        "职称",
        "英语四级",
        "英语六级",
        "雅思",
        "托福",
        "资质",
        "认证资格",
        "职业认证",
        "行业认证",
        "专业认证",
        "degree",
        "degrees",
        "bachelor",
        "master's",
        "master’s",
        "masters",
        "masterdegree",
        "phd",
        "ph.d",
        "diploma",
        "university",
        "college",
        "certif",
        "pmp",
        "cpa",
        "cfa",
        "cet-4",
        "cet4",
        "cet-6",
        "cet6",
        "cissp",
        "ccie",
        "ccna",
        "ielts",
        "toefl",
    ]
    .iter()
    .any(|word| {
        if !word.is_ascii() {
            return text.contains(word);
        }
        // Match CPA as a credential token, not the middle of "MCP Agent" after compacting.
        original.match_indices(word).any(|(start, _)| {
            let end = start + word.len();
            !original[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
                && (*word == "certif"
                    || !original[end..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric()))
        })
    })
}

/// apply() has already validated both checks and enforced all explicit degree/major gates.
pub(super) fn normalize(
    d: &mut super::engine::Dimension,
    checks: &[EducationCheck],
    resume: &str,
    jd: &str,
) -> Result<Option<super::applicability::Adjustment>> {
    if d.name != "education"
        || !d.applicable
        || !d.jd_evidence.trim().is_empty()
        || checks.len() != 2
        || checks.iter().any(|c| c.requirement != "none")
        || has_qualification_hint(jd)
    {
        return Ok(None);
    }
    Ok(Some(super::applicability::not_applicable(
        d,
        resume,
        jd,
        "EDUCATION_NOT_REQUIRED",
        "JD未提出学历、专业或证书要求，学历资格不单独计分；简历中的学历不构成岗位额外要求",
    )?))
}

/// Return the maximum supported education ratio; the original model rating can only lower it.
pub(super) fn apply(assessment: &mut Assessment, resume: &str, jd: &str) -> Result<f64> {
    ensure!(
        assessment.education_checks.len() == 2,
        "须分别检查学历和专业"
    );
    let mut applicable = 0;
    let mut passed = 0;
    for (name, label) in [("degree", "学历要求"), ("major", "专业要求")] {
        let checks: Vec<_> = assessment
            .education_checks
            .iter()
            .filter(|c| c.name == name)
            .collect();
        ensure!(checks.len() == 1, "学历或专业检查缺失/重复: {name}");
        let check = checks[0];
        ensure!(
            !check.reason.trim().is_empty() && check.reason.chars().count() <= 600,
            "学历或专业检查须提供简要理由"
        );
        ensure!(
            ["none", "required", "preferred"].contains(&check.requirement.as_str()),
            "学历或专业要求类型无效"
        );
        if check.requirement == "none" {
            ensure!(
                check.status == "not_applicable"
                    && check.jd_evidence.is_empty()
                    && check.resume_evidence.is_none()
                    && check.candidate.is_none(),
                "JD未要求的学历/专业不能凭空设门槛"
            );
            continue;
        }
        ensure!(
            ["pass", "fail", "unknown"].contains(&check.status.as_str()),
            "学历或专业匹配状态无效"
        );
        ensure!(
            has_quote(jd, &check.jd_evidence),
            "学历或专业缺少JD原文依据"
        );
        if check.status != "unknown" || check.resume_evidence.is_some() {
            ensure!(
                check
                    .resume_evidence
                    .as_ref()
                    .is_some_and(|q| has_quote(resume, q)),
                "学历或专业判断缺少简历原文依据"
            );
        }
        if check.status != "unknown" || check.candidate.is_some() {
            let candidate = check.candidate.as_deref().unwrap_or_default();
            ensure!(
                candidate.chars().count() <= 120
                    && check
                        .resume_evidence
                        .as_ref()
                        .is_some_and(|q| has_quote(q, candidate)),
                "学历或专业候选值必须来自所引用教育原文"
            );
            if name == "major" {
                ensure!(
                    !["本科", "学士", "研究生", "硕士", "博士", "大专", "专科"]
                        .contains(&candidate.trim())
                        && !candidate.contains("大学")
                        && !candidate.contains("学院"),
                    "不能把学历或学校名当成所学专业"
                );
            }
        }
        applicable += 1;
        passed += u32::from(check.status == "pass");
        if check.requirement == "required" {
            assessment.hard_constraints.push(Constraint {
                name: check.candidate.as_ref().map_or_else(
                    || label.into(),
                    |candidate| format!("{label}（简历：{candidate}）"),
                ),
                status: check.status.clone(),
                jd_evidence: check.jd_evidence.clone(),
                resume_evidence: check.resume_evidence.clone(),
            });
        }
        if check.status != "pass" {
            assessment.gaps.push(format!(
                "{label}{}：{}",
                if check.status == "unknown" {
                    "待核对"
                } else {
                    "不匹配"
                },
                check.reason
            ));
        }
    }
    if applicable > 0 {
        ensure!(
            assessment
                .dimensions
                .iter()
                .any(|d| d.name == "education" && d.applicable),
            "JD有学历或专业要求，学历资格维度不能标为不适用"
        );
        Ok(f64::from(passed) / f64::from(applicable))
    } else {
        Ok(1.0)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/education.rs"]
mod tests;
