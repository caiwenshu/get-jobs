//! Manually refresh the public Boss city dictionary; no database or browser session is used.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::Duration};

const SOURCE: &str = "https://www.zhipin.com/wapi/zpCommon/data/city.json";

#[derive(Deserialize)]
struct Response {
    code: i32,
    #[serde(rename = "zpData")]
    data: CityData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CityData {
    hot_city_list: Vec<Node>,
    city_list: Vec<Node>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    code: u64,
    name: String,
    pinyin: Option<String>,
    sub_level_model_list: Option<Vec<Node>>,
}

#[derive(Serialize)]
struct City {
    code: String,
    name: String,
    province: String,
    pinyin: String,
}

#[derive(Serialize)]
struct Dictionary {
    platform: &'static str,
    source: &'static str,
    fetched_at: String,
    province_count: usize,
    nationwide: City,
    cities: Vec<City>,
}

fn normalize(response: Response) -> Result<Dictionary> {
    ensure!(response.code == 0, "Boss城市字典返回非成功状态");
    let nationwide = response
        .data
        .hot_city_list
        .into_iter()
        .find(|c| c.name == "全国" && c.code == 100010000)
        .context("城市字典缺少可验证的全国选项")?;
    let province_count = response.data.city_list.len();
    ensure!(province_count > 0, "省级地区列表为空");
    let mut codes = HashSet::new();
    codes.insert(nationwide.code);
    let mut cities = Vec::new();
    for province in response.data.city_list {
        ensure!(!province.name.trim().is_empty(), "缺少省级地区名称");
        let children = province.sub_level_model_list.unwrap_or_default();
        ensure!(!children.is_empty(), "地区 {} 缺少城市列表", province.name);
        // Only direct city-level children belong in the `city` URL parameter.
        // District grandchildren may use six-digit administrative codes and are deliberately excluded.
        for city in children {
            ensure!(
                (100_000_000..=999_999_999).contains(&city.code) && !city.name.trim().is_empty(),
                "城市名称或编号异常"
            );
            ensure!(codes.insert(city.code), "城市编号重复：{}", city.code);
            cities.push(City {
                code: city.code.to_string(),
                name: city.name,
                province: province.name.clone(),
                pinyin: city.pinyin.unwrap_or_default(),
            });
        }
    }
    Ok(Dictionary {
        platform: "boss",
        source: SOURCE,
        fetched_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        province_count,
        nationwide: City {
            code: nationwide.code.to_string(),
            name: nationwide.name,
            province: String::new(),
            pinyin: "quanguo".into(),
        },
        cities,
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .get(SOURCE)
        .send()
        .await
        .context("读取Boss公共城市字典失败，保留原有文件")?
        .error_for_status()?
        .json::<Response>()
        .await
        .context("城市字典结构变化，保留原有文件")?;
    let dictionary = normalize(response)?;
    let output =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../frontend/src/data/boss-cities.json");
    std::fs::create_dir_all(output.parent().context("字典输出路径无效")?)?;
    let temporary = output.with_extension("json.tmp");
    std::fs::write(
        &temporary,
        serde_json::to_string_pretty(&dictionary)? + "\n",
    )?;
    std::fs::rename(&temporary, &output)?;
    println!(
        "已更新 {}：{} 个省级地区、{} 个城市及全国选项；重新构建前端后生效",
        output.display(),
        dictionary.province_count,
        dictionary.cities.len()
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/cities.rs"]
mod tests;
