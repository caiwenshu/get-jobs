use super::*;

/// Only an isolated blank page is opened; never log into or visit Boss.
#[tokio::test]
#[ignore = "requires an explicit packaged Chrome binary and desktop session"]
async fn packaged_chrome_blank_page_smoke() {
    let binary = std::env::var_os("GET_JOBS_TEST_CHROME_BINARY")
        .map(PathBuf::from)
        .expect("set GET_JOBS_TEST_CHROME_BINARY");
    let root = std::env::temp_dir().join(format!("get-jobs-packaged-smoke-{}", crate::model::id()));
    let profile = root.join("account smoke");
    std::fs::create_dir_all(&profile).unwrap();
    let profile = std::fs::canonicalize(profile).unwrap();
    let process = ChromeProcess::new(Some(binary));
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let outcome: anyhow::Result<()> = async {
        let chrome = process.connect(&client, &profile).await?;
        let record = read_record(&profile).expect("account browser record");
        anyhow::ensure!(owned(&profile, &record).await, "cannot verify browser ownership");
        let result = chrome.session.command("Runtime.evaluate", serde_json::json!({"expression":"document.title = 'Get Jobs local smoke'; document.title", "returnByValue":true})).await?;
        anyhow::ensure!(result["result"]["value"] == "Get Jobs local smoke", "blank page script did not execute");
        Ok(())
    }.await;
    process.shutdown().await;
    let _ = std::fs::remove_dir_all(root);
    outcome.unwrap();
}
#[path = "../support/native_chrome.rs"]
mod fake;

#[test]
fn account_arguments_require_exact_boundaries() {
    let text = "chrome --user-data-dir=/tmp/account one --remote-debugging-port=1234";
    assert!(argument_matches(text, "--user-data-dir=/tmp/account one"));
    assert!(!argument_matches(text, "--remote-debugging-port=123"));
    assert!(!argument_matches(
        "chrome --other=--user-data-dir=/tmp/a",
        "--user-data-dir=/tmp/a"
    ));
    let launched = "chrome --user-data-dir=/tmp/account one --remote-debugging-address=127.0.0.1 --remote-debugging-port=1234 --no-first-run";
    assert!(launch_matches(
        launched,
        Path::new("/tmp/account one"),
        1234
    ));
    assert!(!launch_matches(launched, Path::new("/tmp/account"), 1234));
    assert!(!launch_matches(
        launched,
        Path::new("/tmp/account one"),
        123
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn native_launch_recovery_scope_and_shutdown() {
    let root = std::env::temp_dir().join(format!("get-jobs-native-test-{}", crate::model::id()));
    std::fs::create_dir_all(&root).unwrap();
    let script = fake::script(&root, "service::chrome_cdp::tests::fake::child");
    let process = Arc::new(ChromeProcess::new(Some(script.clone())));
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let profile = root.join("account one");
    assert!(
        !profile.exists(),
        "server construction must not launch Chrome"
    );
    let (first, second) = tokio::join!(
        process.connect(&client, &profile),
        process.connect(&client, &profile)
    );
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(
        std::fs::read_to_string(profile.join("launches.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    first
        .session
        .command(
            "Page.navigate",
            serde_json::json!({"url":"https://www.zhipin.com/"}),
        )
        .await
        .unwrap();
    second
        .session
        .command("Browser.getWindowForTarget", serde_json::json!({}))
        .await
        .unwrap();
    second
        .session
        .command("Target.getTargetInfo", serde_json::json!({}))
        .await
        .unwrap();
    second
        .session
        .command(
            "Runtime.evaluate",
            serde_json::json!({"expression":"return location.href"}),
        )
        .await
        .unwrap();
    let persisted = read_record(&profile).unwrap();
    let other = root.join("other-account");
    std::fs::create_dir_all(&other).unwrap();
    assert!(
        !owned(&other, &persisted).await,
        "another account cannot attest the same process/port"
    );
    save_record(&other, &persisted).unwrap();
    let another = process.connect(&client, &other).await.unwrap();
    assert_ne!(
        another.address, first.address,
        "copied stale metadata cannot attach another account"
    );
    let recovery = ChromeProcess::new(Some(script));
    let restored = recovery.connect(&client, &profile).await.unwrap();
    assert_eq!(restored.address, first.address);
    assert_eq!(
        std::fs::read_to_string(profile.join("launches.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let commands = std::fs::read_to_string(profile.join("commands.log")).unwrap();
    assert!(
        !commands.contains("Runtime.enable")
            && !commands.contains("Console.enable")
            && !commands.contains("Browser.getBrowserCommandLine")
    );
    let failure = restored
        .session
        .command("Test.fail", serde_json::json!({}))
        .await
        .unwrap_err();
    assert!(!failure.to_string().contains("private-response-token"));
    first.close().await.unwrap();
    assert!(!record_path(&profile).exists());
    process.shutdown().await;
    recovery.shutdown().await;
    assert!(process.connect(&client, &profile).await.is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
#[ignore = "requires CHROME_CDP_SMOKE_BINARY; opens only about:blank in a temporary account directory"]
async fn installed_chrome_blank_page_smoke() {
    let binary = PathBuf::from(std::env::var("CHROME_CDP_SMOKE_BINARY").unwrap());
    let root = std::env::temp_dir().join(format!("get-jobs-chrome-smoke-{}", crate::model::id()));
    std::fs::create_dir_all(&root).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let process = ChromeProcess::new(Some(binary));
    let chrome = process
        .connect(&client, &root.join("account"))
        .await
        .unwrap();
    let page=chrome.session.command("Runtime.evaluate",serde_json::json!({"expression":"({path:location.pathname,webdriver:navigator.webdriver})","returnByValue":true})).await.unwrap();
    assert_eq!(page["result"]["value"]["path"], "blank");
    assert_eq!(page["result"]["value"]["webdriver"], false);
    tracing::info!(browser_version=%chrome.session.product, "隔离空白页CDP连接成功");
    let restored = process
        .connect(&client, &root.join("account"))
        .await
        .unwrap();
    assert_eq!(restored.address, chrome.address);
    chrome.close().await.unwrap();
    process.shutdown().await;
    std::fs::remove_dir_all(root).unwrap();
}
