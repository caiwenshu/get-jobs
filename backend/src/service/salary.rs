//! Conservative CNY monthly-salary parsing and inclusive range overlap; no AI estimation.
use crate::model::BossConfig;
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
pub struct MonthlyRange {
    pub min_yuan: u32,
    pub max_yuan: u32,
}

#[derive(Debug, Serialize)]
pub struct SalaryCheck {
    pub status: &'static str,
    pub monthly: Option<MonthlyRange>,
    pub reason: Option<String>,
}

/// Only bounded, displayable salary fields enter diagnostics; never dump encoded glyphs.
pub(super) fn diagnostic_text(raw: &str) -> Option<&str> {
    let text = raw.trim();
    (!text.is_empty() && text.chars().count()<=100 && text.chars().all(|c| !c.is_control() && !matches!(c,'\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}'))).then_some(text)
}

fn unit(text: &str) -> Option<(&str, u64)> {
    for (suffix, scale) in [("k", 1000), ("千", 1000), ("万", 10000), ("元", 1)] {
        if let Some(number) = text.strip_suffix(suffix) {
            return Some((number, scale));
        }
    }
    None
}

fn amount(text: &str, inherited_unit: Option<u64>) -> Option<u32> {
    let (number, scale) = unit(text).or_else(|| inherited_unit.map(|u| (text, u)))?;
    let mut parts = number.split('.');
    let whole = parts.next()?;
    let fraction = parts.next();
    if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) || parts.next().is_some() {
        return None;
    }
    let mut value = whole.parse::<u64>().ok()?.checked_mul(scale)?;
    if let Some(fraction) = fraction {
        if fraction.is_empty()
            || fraction.len() > 4
            || !fraction.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let denominator = 10_u64.pow(fraction.len() as u32);
        let numerator = fraction.parse::<u64>().ok()?.checked_mul(scale)?;
        if numerator % denominator != 0 {
            return None;
        }
        value = value.checked_add(numerator / denominator)?;
    }
    u32::try_from(value).ok().filter(|v| *v > 0)
}

pub fn parse_monthly(raw: &str) -> Option<MonthlyRange> {
    let normalized = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .replace(['－', '–', '—', '~', '～', '至'], "-");
    let core = if let Some(index) = normalized.find(['·', '•', '*', '×']) {
        let bonus = &normalized[index + normalized[index..].chars().next()?.len_utf8()..];
        let months = bonus.strip_suffix('薪')?;
        if months.is_empty() || !months.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return None;
        }
        &normalized[..index]
    } else {
        &normalized
    };
    let core = core
        .strip_prefix("月薪")
        .unwrap_or(core)
        .trim_start_matches([':', '：']);
    let core = core.strip_suffix("/月").unwrap_or(core);
    // Do not infer a month from annual/day/hour pay, negotiable pay, foreign currency or open bounds.
    let mut parts = core.split('-');
    let first = parts.next()?;
    let second = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let inherited = unit(second.unwrap_or(first)).map(|(_, u)| u);
    let min_yuan = amount(first, inherited)?;
    let max_yuan = amount(second.unwrap_or(first), unit(first).map(|(_, u)| u))?;
    (min_yuan <= max_yuan).then_some(MonthlyRange { min_yuan, max_yuan })
}

pub fn check(raw: &str, config: &BossConfig) -> SalaryCheck {
    let monthly = parse_monthly(raw);
    let enabled = config.salary_min_yuan.is_some() || config.salary_max_yuan.is_some();
    if !enabled {
        return SalaryCheck {
            status: "not_filtered",
            monthly,
            reason: None,
        };
    }
    let Some(range) = &monthly else {
        return SalaryCheck { status: "unknown", monthly, reason: Some("无法确认人民币月薪（面议、日薪、年薪或格式不明确），需人工核对；当前不参与评分和候选".into()) };
    };
    let matches = config
        .salary_min_yuan
        .is_none_or(|min| range.max_yuan >= min)
        && config
            .salary_max_yuan
            .is_none_or(|max| range.min_yuan <= max);
    let reason = (!matches).then(|| {
        format!(
            "岗位月薪{}～{}元与期望范围{}～{}元无交集",
            range.min_yuan,
            range.max_yuan,
            config
                .salary_min_yuan
                .map_or_else(|| "不限".into(), |n| n.to_string()),
            config
                .salary_max_yuan
                .map_or_else(|| "不限".into(), |n| n.to_string())
        )
    });
    SalaryCheck {
        status: if matches { "matched" } else { "excluded" },
        monthly,
        reason,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/salary.rs"]
mod tests;
