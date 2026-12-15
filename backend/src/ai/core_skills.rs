//! 模型逐项判断，Rust从证据明细独立计算覆盖率；不接受模型估计的百分比。
use super::engine::has_quote;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PROTOCOL: &str = "core-skills-v1";
pub const INSTRUCTIONS: &str = include_str!("../../prompts/matching-core-skills-v1.txt");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Matched,
    Partial,
    Missing,
}
impl Status {
    fn units(&self) -> u32 {
        match self {
            Self::Matched => 2,
            Self::Partial => 1,
            Self::Missing => 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub name: String,
    pub status: Status,
    pub reason: String,
    pub jd_evidence: String,
    pub resume_evidence: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Coverage {
    pub protocol: String,
    pub matched: u32,
    pub partial: u32,
    pub missing: u32,
    pub earned: f64,
    pub total: u32,
    pub percentage: u8,
    pub minimum: u8,
    pub passed: bool,
}

pub fn calculate(skills: &[Skill], minimum: u8, resume: &str, jd: &str) -> Result<Coverage> {
    ensure!(
        (1..=30).contains(&skills.len()),
        "核心技能明细须为1～30项；不能仅返回估计的覆盖率，也不能在未识别技能时默认通过"
    );
    ensure!(minimum <= 100, "核心技能覆盖率门槛不合法");
    let mut names = HashSet::new();
    let (mut matched, mut partial, mut missing) = (0, 0, 0);
    for (index, skill) in skills.iter().enumerate() {
        let no = index + 1;
        ensure!(
            (1..=100).contains(&skill.name.trim().chars().count())
                && (1..=600).contains(&skill.reason.trim().chars().count()),
            "核心技能第{no}项名称或判断理由缺失/过长"
        );
        let key: String = skill
            .name
            .chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect();
        ensure!(names.insert(key), "核心技能第{no}项重复，不能重复计入分母");
        ensure!(
            has_quote(jd, &skill.jd_evidence),
            "核心技能第{no}项缺少JD原文依据"
        );
        if skill.status.units() > 0 {
            ensure!(
                skill
                    .resume_evidence
                    .as_ref()
                    .is_some_and(|q| has_quote(resume, q)),
                "核心技能第{no}项满足/部分满足须有简历原文依据"
            );
        } else if let Some(quote) = &skill.resume_evidence {
            ensure!(
                has_quote(resume, quote),
                "核心技能第{no}项反向对照引用不在简历资料中"
            );
        }
        match skill.status {
            Status::Matched => matched += 1,
            Status::Partial => partial += 1,
            Status::Missing => missing += 1,
        }
    }
    let total = matched + partial + missing;
    let units = matched * 2 + partial;
    let percentage = ((units * 100 + total) / (2 * total)) as u8;
    Ok(Coverage {
        protocol: PROTOCOL.into(),
        matched,
        partial,
        missing,
        earned: f64::from(units) / 2.,
        total,
        percentage,
        minimum,
        passed: percentage >= minimum,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/core_skills.rs"]
mod tests;
