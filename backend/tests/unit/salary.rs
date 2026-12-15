use super::*;

#[test]
fn parses_monthly_units_without_annualizing_extra_months() {
    for (text, min_yuan, max_yuan) in [
        ("15-25K·14薪", 15000, 25000),
        ("月薪：1.5～2.5万/月", 15000, 25000),
        ("15000-25000元/月", 15000, 25000),
        ("18.5k", 18500, 18500),
        ("15k-2万", 15000, 20000),
        ("35-55K", 35000, 55000),
        ("20-30K·14薪", 20000, 30000),
    ] {
        assert_eq!(
            parse_monthly(text),
            Some(MonthlyRange { min_yuan, max_yuan }),
            "{text}"
        );
    }
    for text in [
        "面议",
        "",
        "200-300元/天",
        "30-50元/小时",
        "20-30万/年",
        "30万年薪",
        "100-200美元/月",
        "20K以上",
        "20-10K",
        "0-20K",
        "99999999999999K",
        "1.00001K",
        "10-20-30K",
        "\u{e034}\u{e036}-\u{e036}\u{e036}K",
    ] {
        assert!(parse_monthly(text).is_none(), "{text}");
    }
}

#[test]
fn salary_diagnostics_do_not_dump_private_glyphs_or_unbounded_text() {
    assert_eq!(diagnostic_text("35-55K"), Some("35-55K"));
    assert_eq!(diagnostic_text("\u{e034}\u{e036}-\u{e036}\u{e036}K"), None);
    assert_eq!(diagnostic_text(&"1".repeat(101)), None);
    assert_eq!(diagnostic_text("20-30K\ncontrol"), None);
}

#[test]
fn overlap_accepts_partial_containment_and_touching_boundaries() {
    let config = BossConfig {
        salary_min_yuan: Some(25000),
        salary_max_yuan: Some(45000),
        ..Default::default()
    };
    for text in [
        "30-50K",
        "20-30K",
        "20-50K",
        "30-40K",
        "25-45K·16薪",
        "15-25K",
        "45-60K",
        "25K",
        "45K",
    ] {
        let result = check(text, &config);
        assert_eq!(result.status, "matched", "{text}");
        assert!(result.reason.is_none(), "{text}");
    }
    for text in ["10-24.999K", "45.001-50K", "24.999K", "45.001K", "60-80K"] {
        let result = check(text, &config);
        assert_eq!(result.status, "excluded", "{text}");
        assert!(result.reason.unwrap().contains("无交集"), "{text}");
    }
    let fixed = BossConfig {
        salary_min_yuan: Some(35000),
        salary_max_yuan: Some(35000),
        ..Default::default()
    };
    assert_eq!(check("30-50K", &fixed).status, "matched");
    assert_eq!(check("35K", &fixed).status, "matched");
    assert_eq!(check("34K", &fixed).status, "excluded");
    assert_eq!(check("36K", &fixed).status, "excluded");
}

#[test]
fn one_sided_bounds_use_the_overlapping_end_of_the_job_range() {
    let only_min = BossConfig {
        salary_min_yuan: Some(15000),
        ..Default::default()
    };
    assert_eq!(check("15-80K", &only_min).status, "matched");
    assert_eq!(check("10-80K", &only_min).status, "matched");
    assert_eq!(check("10-15K", &only_min).status, "matched");
    assert_eq!(check("10-14.999K", &only_min).status, "excluded");
    let only_max = BossConfig {
        salary_max_yuan: Some(25000),
        ..Default::default()
    };
    assert_eq!(check("8-25K", &only_max).status, "matched");
    assert_eq!(check("8-30K", &only_max).status, "matched");
    assert_eq!(check("25-30K", &only_max).status, "matched");
    assert_eq!(check("25.001-30K", &only_max).status, "excluded");
}

#[test]
fn unknown_monthly_pay_requires_confirmation_only_when_filtering_is_enabled() {
    let config = BossConfig {
        salary_min_yuan: Some(25000),
        salary_max_yuan: Some(45000),
        ..Default::default()
    };
    for text in [
        "面议",
        "200-300元/天",
        "20-30万/年",
        "",
        "\u{e034}\u{e036}K",
    ] {
        let result = check(text, &config);
        assert_eq!(result.status, "unknown", "{text}");
        assert!(result.reason.is_some(), "{text}");
        let unlimited = check(text, &BossConfig::default());
        assert_eq!(unlimited.status, "not_filtered", "{text}");
        assert!(unlimited.reason.is_none(), "{text}");
    }
}

#[test]
fn config_rejects_inverted_or_invalid_bounds_and_old_configs_default_to_unlimited() {
    for (min, max) in [
        (Some(25000), Some(15000)),
        (Some(0), None),
        (None, Some(1000001)),
    ] {
        assert!(
            BossConfig {
                salary_min_yuan: min,
                salary_max_yuan: max,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    let old: BossConfig = serde_json::from_str(r#"{"city_code":"101020100"}"#).unwrap();
    assert!(old.salary_min_yuan.is_none() && old.salary_max_yuan.is_none());
}
