use super::*;

fn settings(values: &[(&str, &str)]) -> Result<Settings> {
    Settings::from_lookup(|key| {
        values
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_string())
    })
}
#[test]
fn runtime_defaults_and_relative_data_directory() {
    let c = settings(&[("DATABASE_URL", "sqlite://./data/jobs.sqlite3")]).unwrap();
    assert_eq!(c.http_bind.to_string(), "127.0.0.1:8080");
    assert_eq!(c.database_max_connections, 8);
    assert!(c.webdriver_binary.is_none());
    assert_eq!(c.browser_engine, BrowserEngine::default());
    assert!(c.chrome_binary.is_none());
    let explicit = settings(&[
        ("DATABASE_URL", "sqlite://./data/jobs.sqlite3"),
        ("CHROMEDRIVER_BINARY", "tools/custom-driver"),
        ("BROWSER_ENGINE", "webdriver"),
        ("CHROME_BINARY", "tools/custom-chrome"),
    ])
    .unwrap();
    assert_eq!(
        explicit.webdriver_binary.unwrap(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/custom-driver")
    );
    assert_eq!(explicit.browser_engine, BrowserEngine::WebDriver);
    assert_eq!(
        explicit.chrome_binary.unwrap(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/custom-chrome")
    );
    assert_eq!(c.database_acquire_timeout, Duration::from_secs(5));
    assert_eq!(
        c.data_dir,
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("./data")
    );
}
#[test]
fn invalid_runtime_configuration_is_rejected_before_connection() {
    assert!(settings(&[("DATABASE_URL", "mysql://test:test@localhost/test")]).is_err());
    for (key, value) in [
        ("DATABASE_MAX_CONNECTIONS", "0"),
        ("DATABASE_MAX_CONNECTIONS", "bad"),
        ("DATABASE_ACQUIRE_TIMEOUT_SECONDS", "121"),
        ("BIND_ADDR", "0.0.0.0:8080"),
        ("WEBDRIVER_URL", "https://remote.test:9515"),
        ("WEBDRIVER_URL", "http://127.0.0.1:0"),
        ("WEBDRIVER_URL", "http://127.0.0.1:9515?token=bad"),
        ("BROWSER_ENGINE", "unknown"),
    ] {
        assert!(
            settings(&[
                ("DATABASE_URL", "sqlite://./data/jobs.sqlite3"),
                (key, value)
            ])
            .is_err(),
            "{key}"
        );
    }
}

#[test]
fn sqlite_is_the_default_and_follows_the_data_directory() {
    let c = settings(&[]).unwrap();
    assert!(c.database_url.starts_with("sqlite:"));
    let c = settings(&[("DATA_DIR", "data space#percent%")]).unwrap();
    let options =
        <sqlx::sqlite::SqliteConnectOptions as std::str::FromStr>::from_str(&c.database_url)
            .unwrap();
    assert_eq!(options.get_filename(), &c.data_dir.join("jobs.sqlite3"));
}
