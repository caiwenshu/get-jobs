//! Per-test disposable SQLite; never reads the developer environment or business database.
use get_jobs::{
    config::{BrowserEngine, Settings},
    db::{self, DbPool},
    model::id,
};
pub struct TestDatabase {
    pub pool: DbPool,
    directory: std::path::PathBuf,
}
impl TestDatabase {
    pub async fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("get-jobs-test-database-{}", id()));
        let url = format!("sqlite://{}", directory.join("jobs.sqlite3").display());
        let settings = Settings {
            database_url: url.clone(),
            database_max_connections: 8,
            database_acquire_timeout: std::time::Duration::from_secs(10),
            http_bind: "127.0.0.1:0".parse().unwrap(),
            data_dir: directory.clone(),
            webdriver_url: "http://127.0.0.1:1".into(),
            webdriver_binary: None,
            browser_engine: BrowserEngine::Cdp,
            chrome_binary: None,
        };
        let pool = db::connect(&settings).await.unwrap();
        Self { pool, directory }
    }
}
impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
