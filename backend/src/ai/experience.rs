//! 年限字段一致性：不从“经验丰富”推测最低年数，也不绕过可能存在的数字门槛。
use super::applicability::{self, Adjustment};
use super::engine::{Dimension, Period, has_quote};
use anyhow::{Result, ensure};

fn count(c: char) -> bool {
    c.is_numeric() || "零〇一二三四五六七八九十百两廿卅半⼀⼆⼗".contains(c)
}
/// Deliberately conservative: a quantified time expression prevents automatic N/A repair.
/// This detects possible requirements, not their values; it never invents a minimum.
fn has_quantified_duration(jd: &str) -> bool {
    let text: String = jd
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let chars: Vec<_> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if !['年', '月'].contains(c) {
            continue;
        }
        let prefix = &chars[..i];
        let end = prefix
            .iter()
            .rev()
            .find(|c| !"余多＋+个-－—–~～至到".contains(**c));
        if end.is_some_and(|c| count(*c)) {
            return true;
        }
    }
    for unit in ["year", "yr", "month"] {
        for (i, _) in text.match_indices(unit) {
            let mut prefix = text[..i].trim_end_matches(['-', '+', '～', '~', '－', '—', '–']);
            for modifier in ["ormore", "orabove", "andabove", "plus"] {
                if let Some(value) = prefix.strip_suffix(modifier) {
                    prefix = value;
                    break;
                }
            }
            if prefix.chars().next_back().is_some_and(count)
                || [
                    "half", "halfa", "one", "two", "three", "four", "five", "six", "seven",
                    "eight", "nine", "ten", "eleven", "twelve", "twenty", "thirty", "forty",
                    "fifty", "sixty",
                ]
                .iter()
                .any(|n| prefix.ends_with(n))
            {
                return true;
            }
        }
    }
    false
}

/// Range/reason are checked first; any supplied quotes remain validated by the shared repair.
pub(super) fn normalize(
    d: &mut Dimension,
    years: Option<f64>,
    resume: &str,
    jd: &str,
) -> Result<Option<Adjustment>> {
    if d.name != "experience" || !d.applicable || years.is_some() {
        return Ok(None);
    }
    ensure!(
        !has_quantified_duration(jd),
        "年限要求缺失：JD含量化时长表达，不能自动忽略年限；请核对AI的required_years与JD证据"
    );
    Ok(Some(applicability::not_applicable(
        d,
        resume,
        jd,
        "EXPERIENCE_NOT_QUANTIFIED",
        "JD未明确最低工作年数，相关年限不单独计分；项目实践仍由技能与职责维度评估",
    )?))
}

/// related_months() has already checked every period's quote, dates and overlap.
/// The model's rating is descriptive: it cannot award years without verified dates.
pub(super) fn resolve_evidence(
    d: &mut Dimension,
    years: Option<f64>,
    periods: &[Period],
    related: u32,
    jd: &str,
) -> Result<Option<Adjustment>> {
    if d.name != "experience"
        || !d.applicable
        || d.rating == 0
        || !years.is_some_and(|n| n.is_finite() && n > 0.0 && n <= 60.0)
        || d.resume_evidence
            .as_ref()
            .is_some_and(|q| !q.trim().is_empty())
    {
        return Ok(None);
    }
    ensure!(
        has_quote(jd, &d.jd_evidence),
        "JD 引文缺失或不存在: experience"
    );
    let previous_rating = d.rating;
    let (code, explanation) = if let Some(period) = periods.first() {
        ensure!(related > 0, "已核验任职期间与相关月份不一致");
        d.resume_evidence = Some(period.resume_evidence.clone());
        (
            "EXPERIENCE_EVIDENCE_FROM_PERIOD",
            "维度引用复用第一条已核验期间原文；实际年限由Rust合并全部已核验期间计算，不按AI等级加分",
        )
    } else {
        ensure!(related == 0, "缺少任职期间但相关月份不为零");
        d.rating = 0;
        d.resume_evidence = None;
        (
            "EXPERIENCE_NO_VERIFIABLE_PERIOD",
            "没有可核验的相关任职起止年月，已证实相关月份为0，本项计0分，相关年限待核对；不代表本人没有相关经历",
        )
    };
    let reason = format!("{}；{explanation}", d.reason);
    d.reason = reason.clone();
    Ok(Some(Adjustment {
        dimension: d.name.clone(),
        code: code.into(),
        previous_applicable: true,
        previous_rating,
        reason,
    }))
}

#[cfg(test)]
#[path = "../../tests/unit/experience.rs"]
mod tests;
