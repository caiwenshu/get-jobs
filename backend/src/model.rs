use anyhow::{Result, ensure};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, types::Json};

pub fn hash(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
pub fn fingerprint(value: &impl Serialize) -> String {
    hash(&serde_json::to_string(value).expect("serializable model"))
}
pub fn now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BossConfig {
    pub keywords: Vec<String>,
    pub city_code: String,
    pub salary_min_yuan: Option<u32>,
    pub salary_max_yuan: Option<u32>,
    pub max_jobs: usize,
    pub max_scrolls: usize,
    pub delay_min_seconds: u64,
    pub delay_max_seconds: u64,
    pub max_run_minutes: u64,
    pub daily_delivery_limit: u32,
    pub rules_override: Option<Rules>,
    pub ai_override: Option<AiConfig>,
}
impl Default for BossConfig {
    fn default() -> Self {
        Self {
            keywords: vec!["Rust".into()],
            city_code: "101020100".into(),
            salary_min_yuan: None,
            salary_max_yuan: None,
            max_jobs: 30,
            max_scrolls: 5,
            delay_min_seconds: 5,
            delay_max_seconds: 10,
            max_run_minutes: 30,
            daily_delivery_limit: 100,
            rules_override: None,
            ai_override: None,
        }
    }
}
impl BossConfig {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.keywords.is_empty()
                && self.keywords.len() <= 20
                && self
                    .keywords
                    .iter()
                    .all(|s| !s.trim().is_empty() && s.len() <= 100),
            "请配置 1～20 个非空关键词"
        );
        ensure!(
            !self.city_code.is_empty()
                && self.city_code.len() <= 20
                && self.city_code.chars().all(|c| c.is_ascii_digit()),
            "城市代码应为数字"
        );
        ensure!(
            (1..=500).contains(&self.max_jobs) && (1..=30).contains(&self.max_scrolls),
            "采集上限应为 1～500，滚动次数 1～30"
        );
        ensure!(
            [self.salary_min_yuan, self.salary_max_yuan]
                .into_iter()
                .flatten()
                .all(|n| (1..=1_000_000).contains(&n))
                && self
                    .salary_min_yuan
                    .zip(self.salary_max_yuan)
                    .is_none_or(|(min, max)| min <= max),
            "月薪边界应为1～1000000元的整数，最低月薪不能高于最高月薪；留空为不限"
        );
        ensure!(
            self.delay_min_seconds >= 5
                && self.delay_max_seconds >= self.delay_min_seconds
                && self.delay_max_seconds <= 120,
            "访问间隔应满足 5 ≤ 最小值 ≤ 最大值 ≤ 120 秒"
        );
        ensure!(
            (1..=120).contains(&self.max_run_minutes)
                && self.daily_delivery_limit > 0
                && self.daily_delivery_limit <= 1000,
            "运行时间或每日额度不合法"
        );
        if let Some(r) = &self.rules_override {
            r.validate()?;
        }
        if let Some(a) = &self.ai_override {
            a.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AiConfig {
    pub id: Option<String>,
    pub has_api_key: bool,
    #[serde(skip_serializing)]
    pub api_key: Option<crate::ai_keys::SecretInput>,
    pub base_url: String,
    pub model: String,
    pub api_key_env: String,
    pub batch_size: usize,
    pub timeout_seconds: u64,
    pub prompt_version: String,
}
impl Default for AiConfig {
    fn default() -> Self {
        Self {
            id: None,
            has_api_key: false,
            api_key: None,
            base_url: "https://api.openai.com/v1".into(),
            model: String::new(),
            api_key_env: "default_ai".into(),
            batch_size: 5,
            timeout_seconds: 90,
            prompt_version: "evidence-v1".into(),
        }
    }
}
impl AiConfig {
    pub fn validate(&self) -> Result<()> {
        if let Some(key) = self.api_key.as_ref().filter(|key| !key.0.is_empty()) {
            crate::ai_keys::validate_key(&key.0)?;
        }
        ensure!(
            self.base_url.len() <= 1000 && self.api_key_env.len() <= 100,
            "AI地址或密钥标识过长"
        );
        let url = reqwest::Url::parse(&self.base_url)?;
        ensure!(
            url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1"))),
            "AI 地址必须是 HTTPS，本机服务可使用 HTTP"
        );
        ensure!(
            url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "AI 地址不能包含凭据、查询参数或片段"
        );
        ensure!(
            !self.model.trim().is_empty() && self.model.len() <= 200,
            "请填写模型名称"
        );
        ensure!(
            !self.api_key_env.is_empty()
                && self
                    .api_key_env
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "密钥标识不合法"
        );
        ensure!(
            (1..=10).contains(&self.batch_size) && (10..=300).contains(&self.timeout_seconds),
            "批量大小应为 1～10，超时为 10～300 秒"
        );
        ensure!(
            self.prompt_version == "evidence-v1",
            "当前仅支持 evidence-v1 提示词协议"
        );
        Ok(())
    }
    pub async fn key(&self, store: &crate::ai_keys::Store) -> Result<String> {
        self.validate()?;
        store.read(self).await
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub weights: [u32; 5],
    pub threshold: f64,
    pub minimum_core_coverage: u8,
    pub validity_months: u32,
    pub redelivery_months: u32,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            weights: [40, 25, 20, 10, 5],
            threshold: 80.0,
            minimum_core_coverage: 70,
            validity_months: 12,
            redelivery_months: 12,
        }
    }
}
impl Rules {
    pub fn cache_hash(&self) -> String {
        fingerprint(&("weighted-v1", self.weights))
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.weights.iter().map(|&w| u64::from(w)).sum::<u64>() == 100
                && self.weights[0] > 0
                && self.weights[1] > 0,
            "权重合计必须为 100，技能和职责权重必须大于零"
        );
        ensure!(
            self.threshold.is_finite()
                && (0.0..=100.0).contains(&self.threshold)
                && self.minimum_core_coverage <= 100,
            "分数阈值必须在 0～100 之间"
        );
        ensure!(
            (1..=120).contains(&self.validity_months)
                && (1..=120).contains(&self.redelivery_months),
            "有效期与重投间隔应为 1～120 个月"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub config: BossConfig,
    pub created_at: NaiveDateTime,
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct Resume {
    pub id: String,
    pub account_id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    #[sqlx(default)]
    pub technical_skills: String,
    #[serde(default)]
    #[sqlx(default)]
    pub skill_practices: String,
    pub content_hash: String,
    pub created_at: NaiveDateTime,
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct ResumeProfileRecord {
    pub id: String,
    pub account_id: String,
    pub resume_id: String,
    pub resume_hash: String,
    pub extractor_hash: String,
    pub data: Json<serde_json::Value>,
    pub source_chars: u32,
    pub profile_chars: u32,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub created_at: NaiveDateTime,
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct Blacklist {
    pub id: String,
    pub account_id: String,
    pub kind: String,
    pub value: String,
    pub reason: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JobInput {
    pub platform_job_id: String,
    #[serde(default)]
    pub recruiter_id: String,
    pub title: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub recruiter: String,
    #[serde(default)]
    pub salary: String,
    #[serde(default)]
    pub location: String,
    pub url: String,
    pub description: String,
}
impl JobInput {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.platform_job_id.is_empty()
                && self.platform_job_id.len() <= 200
                && self
                    .platform_job_id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_~-".contains(c)),
            "缺少可用的职位标识"
        );
        let url = reqwest::Url::parse(&self.url)?;
        ensure!(
            url.scheme() == "https"
                && url.host_str() == Some("www.zhipin.com")
                && url.path().starts_with("/job_detail/")
                && url.username().is_empty()
                && url.password().is_none(),
            "职位链接必须来自 Boss 职位详情页"
        );
        ensure!(
            job_id_from_url(&self.url).as_deref() == Some(&self.platform_job_id),
            "职位标识与详情链接不一致"
        );
        ensure!(
            !self.title.trim().is_empty()
                && self.title.chars().count() <= 300
                && self.description.trim().chars().count() >= 30
                && self.description.len() <= 60000,
            "职位名称或 JD 不完整/过长"
        );
        ensure!(
            self.company.chars().count() <= 300
                && self.recruiter.chars().count() <= 200
                && self.recruiter_id.len() <= 200
                && self.salary.chars().count() <= 100
                && self.location.chars().count() <= 200
                && self.url.len() <= 1000,
            "职位字段过长"
        );
        Ok(())
    }
    pub fn content_hash(&self) -> String {
        fingerprint(&(
            &self.title,
            &self.company,
            &self.salary,
            &self.location,
            &self.description,
        ))
    }
}
pub fn job_id_from_url(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    if url.scheme() != "https" || url.host_str()? != "www.zhipin.com" {
        return None;
    }
    let id = url
        .path()
        .strip_prefix("/job_detail/")?
        .strip_suffix(".html")?;
    (!id.is_empty()).then(|| id.to_string())
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct Job {
    pub id: String,
    pub account_id: String,
    pub platform_job_id: String,
    pub recruiter_id: String,
    pub title: String,
    pub company: String,
    pub recruiter: String,
    pub salary: String,
    pub location: String,
    pub url: String,
    pub description: String,
    pub content_hash: String,
    pub status: String,
    pub first_seen_at: NaiveDateTime,
    pub last_seen_at: NaiveDateTime,
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct Task {
    pub id: String,
    pub account_id: String,
    pub kind: String,
    pub state: String,
    pub details: Json<serde_json::Value>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}
#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
pub struct MatchRecord {
    pub id: String,
    pub account_id: String,
    pub job_id: String,
    pub resume_id: String,
    pub resume_hash: String,
    pub job_hash: String,
    pub rules_hash: String,
    pub ai_hash: String,
    pub score: f64,
    pub recommendation: String,
    pub result: Json<serde_json::Value>,
    pub evaluated_at: NaiveDateTime,
    pub expires_at: NaiveDateTime,
}

#[cfg(test)]
#[path = "../tests/unit/model.rs"]
mod tests;
