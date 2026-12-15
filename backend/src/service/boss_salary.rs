//! Map the salary bands loaded by the current Boss page; never guess platform codes.
use super::salary::parse_monthly;
use crate::model::BossConfig;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize)]
pub struct OptionRow {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Band {
    pub code: String,
    pub name: String,
    pub min_yuan: Option<u32>,
    pub max_yuan: Option<u32>,
}

pub fn enabled(config: &BossConfig) -> bool {
    config.salary_min_yuan.is_some() || config.salary_max_yuan.is_some()
}

pub fn select(rows: Vec<OptionRow>, config: &BossConfig) -> Result<Vec<Band>> {
    ensure!(
        !rows.is_empty() && rows.len() <= 32,
        "Boss薪资档位为空或过多，无法设置搜索条件"
    );
    let mut seen = HashSet::new();
    let mut bands = Vec::new();
    for row in rows {
        ensure!(
            !row.code.is_empty()
                && row.code.len() <= 10
                && row.code.bytes().all(|c| c.is_ascii_digit())
                && seen.insert(row.code.clone())
                && row.name.chars().count() <= 80,
            "Boss薪资档位编码或名称异常，未继续采集"
        );
        if row.code == "0" || matches!(row.name.trim(), "不限" | "面议") {
            continue;
        }
        let name = row.name.split_whitespace().collect::<String>();
        let (min_yuan, max_yuan) = if let Some(value) = name.strip_suffix("以下") {
            let range = parse_monthly(value).filter(|r| r.min_yuan == r.max_yuan);
            (None, range.map(|r| r.max_yuan))
        } else if let Some(value) = name.strip_suffix("以上") {
            let range = parse_monthly(value).filter(|r| r.min_yuan == r.max_yuan);
            (range.map(|r| r.min_yuan), None)
        } else {
            let range = parse_monthly(&name);
            (
                range.as_ref().map(|r| r.min_yuan),
                range.map(|r| r.max_yuan),
            )
        };
        ensure!(
            min_yuan.is_some() || max_yuan.is_some(),
            "无法识别Boss薪资档位，请检查页面的薪资选项；未退回不限薪资搜索"
        );
        bands.push(Band {
            code: row.code,
            name: row.name,
            min_yuan,
            max_yuan,
        });
    }
    bands.sort_by_key(|b| b.min_yuan.unwrap_or(0));
    ensure!(
        !bands.is_empty()
            && bands.first().is_some_and(|b| b.min_yuan.is_none())
            && bands.last().is_some_and(|b| b.max_yuan.is_none())
            && bands.windows(2).all(|w| w[0]
                .max_yuan
                .is_some_and(|max| w[1].min_yuan.is_some_and(|min| min <= max))),
        "Boss薪资字典缺少完整范围或中间断档，不能可靠设置搜索条件"
    );
    // A choice identical to one native band must not add neighbouring bands at shared boundaries.
    if let Some(index) = bands.iter().position(|band| {
        band.min_yuan == config.salary_min_yuan && band.max_yuan == config.salary_max_yuan
    }) {
        return Ok(vec![bands.remove(index)]);
    }
    bands.retain(|b| {
        config
            .salary_min_yuan
            .is_none_or(|min| b.max_yuan.is_none_or(|max| max >= min))
            && config
                .salary_max_yuan
                .is_none_or(|max| b.min_yuan.is_none_or(|min| min <= max))
    });
    ensure!(!bands.is_empty(), "期望月薪没有对应的Boss搜索档位");
    // Spend the unchanged round budget on the strongest overlap before boundary-only bands.
    bands.sort_by_key(|b| {
        std::cmp::Reverse(
            b.max_yuan
                .unwrap_or(u32::MAX)
                .min(config.salary_max_yuan.unwrap_or(u32::MAX))
                .saturating_sub(
                    b.min_yuan
                        .unwrap_or(0)
                        .max(config.salary_min_yuan.unwrap_or(0)),
                ),
        )
    });
    Ok(bands)
}

#[cfg(test)]
#[path = "../../tests/unit/boss_salary.rs"]
mod tests;
