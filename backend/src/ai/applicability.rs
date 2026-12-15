//! 可选维度的安全校正：先核对已提供的引文，再清理确定不适用的计分项。
use super::engine::Dimension;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Adjustment {
    pub dimension: String,
    pub code: String,
    pub previous_applicable: bool,
    pub previous_rating: u8,
    pub reason: String,
}
pub(super) fn not_applicable(
    d: &mut Dimension,
    resume: &str,
    jd: &str,
    code: &str,
    reason: &str,
) -> Result<Adjustment> {
    // Missing evidence is harmless only after the caller proves this dimension is unused.
    // Supplied, fabricated quotes are still rejected; indexed bounds are checked upstream.
    ensure!(
        d.jd_evidence.trim().is_empty() || super::engine::has_quote(jd, &d.jd_evidence),
        "JD 引文缺失或不存在: {}",
        d.name
    );
    ensure!(
        d.resume_evidence
            .as_ref()
            .is_none_or(|q| q.trim().is_empty() || super::engine::has_quote(resume, q)),
        "简历引文缺失或不存在: {}",
        d.name
    );
    let adjustment = Adjustment {
        dimension: d.name.clone(),
        code: code.into(),
        previous_applicable: d.applicable,
        previous_rating: d.rating,
        reason: reason.into(),
    };
    d.applicable = false;
    d.rating = 0;
    d.reason = reason.into();
    d.jd_evidence.clear();
    d.resume_evidence = None;
    Ok(adjustment)
}
