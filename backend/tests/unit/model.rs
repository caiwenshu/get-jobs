use super::*;
#[test]
fn identity_is_platform_scoped() {
    assert_eq!(
        job_id_from_url("https://www.zhipin.com/job_detail/abc~1.html?ka=x"),
        Some("abc~1".into())
    );
    assert!(job_id_from_url("https://evil.test/job_detail/abc.html").is_none());
    assert!(job_id_from_url("https://www.zhipin.com.evil.test/job_detail/abc.html").is_none());
}
#[test]
fn defaults_validate_and_zero_delay_fails() {
    BossConfig::default().validate().unwrap();
    Rules::default().validate().unwrap();
    let c = BossConfig {
        delay_min_seconds: 0,
        ..Default::default()
    };
    assert!(c.validate().is_err());
    assert!(
        Rules {
            weights: [100; 5],
            ..Default::default()
        }
        .validate()
        .is_err()
    );
}
