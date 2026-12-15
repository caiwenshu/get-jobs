//! 集中读取运行配置；不连接数据库或检查业务表。
use anyhow::{Context, Result, ensure};
use std::{net::SocketAddr, path::PathBuf, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserEngine {
    Cdp,
    WebDriver,
}
impl Default for BrowserEngine {
    fn default() -> Self {
        if cfg!(unix) {
            Self::Cdp
        } else {
            Self::WebDriver
        }
    }
}
impl BrowserEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cdp => "cdp",
            Self::WebDriver => "webdriver",
        }
    }
}

// 运行参数不实现Debug或Serialize，避免输出用户本机路径。
pub struct Settings {
    pub database_url: String,
    pub database_max_connections: u32,
    pub database_acquire_timeout: Duration,
    pub http_bind: SocketAddr,
    pub data_dir: PathBuf,
    pub webdriver_url: String,
    pub webdriver_binary: Option<PathBuf>,
    pub browser_engine: BrowserEngine,
    pub chrome_binary: Option<PathBuf>,
}

impl Settings {
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    fn from_lookup(mut lookup: impl FnMut(&str) -> Option<String>) -> Result<Self> {
        let database_max_connections = bounded(
            lookup("DATABASE_MAX_CONNECTIONS"),
            "DATABASE_MAX_CONNECTIONS",
            8,
            100,
        )?;
        let timeout = bounded(
            lookup("DATABASE_ACQUIRE_TIMEOUT_SECONDS"),
            "DATABASE_ACQUIRE_TIMEOUT_SECONDS",
            5,
            120,
        )?;
        let http_bind: SocketAddr = lookup("BIND_ADDR")
            .unwrap_or_else(|| "127.0.0.1:8080".into())
            .parse()
            .context("BIND_ADDR 必须为IP地址和端口")?;
        ensure!(
            http_bind.ip().is_loopback(),
            "当前私有服务仅支持绑定回环地址"
        );
        let webdriver_url =
            lookup("WEBDRIVER_URL").unwrap_or_else(|| "http://127.0.0.1:9515".into());
        let url = reqwest::Url::parse(&webdriver_url).context("WEBDRIVER_URL 无效")?;
        ensure!(
            url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.port_or_known_default().is_some_and(|port| port > 0),
            "ChromeDriver 仅允许本机 HTTP 地址"
        );
        let data_dir = PathBuf::from(lookup("DATA_DIR").unwrap_or_else(|| "./data".into()));
        let data_dir = if data_dir.is_absolute() {
            data_dir
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(data_dir)
        };
        let database_url = match lookup("DATABASE_URL").filter(|v| !v.trim().is_empty()) {
            Some(value) => {
                ensure!(
                    value.starts_with("sqlite:"),
                    "当前版本仅支持SQLite；旧MySQL历史请先用developer_transfer导入，再删除或修改DATABASE_URL配置"
                );
                value
            }
            None => reqwest::Url::from_file_path(data_dir.join("jobs.sqlite3"))
                .map_err(|_| anyhow::anyhow!("无法确定本地数据库路径"))?
                .to_string()
                .replacen("file:", "sqlite:", 1),
        };
        use std::str::FromStr;
        sqlx::sqlite::SqliteConnectOptions::from_str(&database_url)
            .map_err(|_| anyhow::anyhow!("DATABASE_URL必须是有效的SQLite文件地址"))?;
        let webdriver_binary = lookup("CHROMEDRIVER_BINARY")
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    path
                } else {
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
                }
            });
        let browser_engine = match lookup("BROWSER_ENGINE").as_deref() {
            None => BrowserEngine::default(),
            Some("cdp") => BrowserEngine::Cdp,
            Some("webdriver") => BrowserEngine::WebDriver,
            _ => anyhow::bail!("BROWSER_ENGINE 仅支持 cdp 或 webdriver"),
        };
        let chrome_binary = lookup("CHROME_BINARY")
            .filter(|v| !v.trim().is_empty())
            .map(|value| {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    path
                } else {
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
                }
            });
        Ok(Self {
            database_url,
            database_max_connections,
            database_acquire_timeout: Duration::from_secs(u64::from(timeout)),
            http_bind,
            data_dir,
            webdriver_url,
            webdriver_binary,
            browser_engine,
            chrome_binary,
        })
    }
}

fn bounded(value: Option<String>, name: &str, default: u32, max: u32) -> Result<u32> {
    let number = match value {
        Some(value) => value
            .parse()
            .with_context(|| format!("{name} 必须为整数"))?,
        None => default,
    };
    ensure!((1..=max).contains(&number), "{name} 应为1～{max}");
    Ok(number)
}

#[cfg(test)]
#[path = "../../tests/unit/config.rs"]
mod tests;
