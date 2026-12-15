//! 页面与发送前共用的候选规则，不访问模型或浏览器。
use crate::model::*;
use chrono::NaiveDateTime;

pub fn current(
    m: &MatchRecord,
    job: &Job,
    resume: &Resume,
    rules: &Rules,
    ai_hash: &str,
    time: NaiveDateTime,
) -> bool {
    m.account_id == job.account_id
        && m.account_id == resume.account_id
        && m.job_id == job.id
        && m.resume_id == resume.id
        && m.resume_hash == resume.content_hash
        && m.job_hash == job.content_hash
        && m.rules_hash == rules.cache_hash()
        && m.ai_hash == ai_hash
        && m.expires_at > time
        && m.evaluated_at <= time
        && m.evaluated_at
            .checked_add_months(chrono::Months::new(rules.validity_months))
            .is_some_and(|t| t > time)
}
pub fn qualified(m: &MatchRecord, rules: &Rules) -> bool {
    if !m.score.is_finite() || m.score < rules.threshold || m.score > 100.0 {
        return false;
    }
    let a = &m.result["assessment"];
    a["core_skill_coverage"]
        .as_u64()
        .is_some_and(|n| n >= u64::from(rules.minimum_core_coverage) && n <= 100)
        && a["hard_constraints"]
            .as_array()
            .is_some_and(|items| items.iter().all(|i| i["status"] == "pass"))
        && a["education_checks"].as_array().is_some_and(|items| {
            items.len() == 2
                && ["degree", "major"].iter().all(|name| {
                    let found: Vec<_> = items.iter().filter(|i| i["name"] == *name).collect();
                    found.len() == 1
                        && match found[0]["requirement"].as_str() {
                            Some("required") => found[0]["status"] == "pass",
                            Some("preferred") => ["pass", "fail", "unknown"]
                                .iter()
                                .any(|s| found[0]["status"] == *s),
                            Some("none") => found[0]["status"] == "not_applicable",
                            _ => false,
                        }
                })
        })
}

#[cfg(test)]
#[path = "../../tests/unit/matching_policy.rs"]
mod tests;
