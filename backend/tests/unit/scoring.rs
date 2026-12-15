use super::*;
fn fixture() -> Assessment {
    Assessment {
        job_id: "job".into(),
        dimensions: DIMENSIONS
            .iter()
            .map(|n| Dimension {
                name: n.to_string(),
                applicable: *n != "experience",
                rating: if *n == "experience" { 0 } else { 4 },
                reason: "明确依据".into(),
                jd_evidence: "Rust".into(),
                resume_evidence: Some("Rust".into()),
            })
            .collect(),
        required_years: None,
        relevant_periods: vec![],
        core_skill_coverage: 100,
        core_skills: vec![super::super::core_skills::Skill {
            name: "Rust".into(),
            status: super::super::core_skills::Status::Matched,
            reason: "有Rust原文依据".into(),
            jd_evidence: "Rust".into(),
            resume_evidence: Some("Rust".into()),
        }],
        hard_constraints: vec![],
        education_checks: ["degree", "major"]
            .into_iter()
            .map(|name| crate::ai::education::EducationCheck {
                name: name.into(),
                requirement: "none".into(),
                status: "not_applicable".into(),
                reason: "JD未要求".into(),
                candidate: None,
                jd_evidence: String::new(),
                resume_evidence: None,
            })
            .collect(),
        gaps: vec![],
        greeting: "您好，我有 Rust 项目经验。".into(),
    }
}
#[test]
fn na_reweights_and_only_previews() {
    let s = score(
        fixture(),
        &Rules::default(),
        "Rust",
        "Rust",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(s.score, 100.0);
    assert_eq!(s.recommendation, "eligible_preview");
}
#[test]
fn hard_failure_overrides_high_score() {
    let mut a = fixture();
    a.hard_constraints.push(Constraint {
        name: "资格".into(),
        status: "fail".into(),
        jd_evidence: "Rust".into(),
        resume_evidence: None,
    });
    assert_eq!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "Rust",
            chrono::Utc::now().date_naive()
        )
        .unwrap()
        .recommendation,
        "blocked"
    );
}
#[test]
fn fabricated_evidence_is_rejected() {
    let mut a = fixture();
    a.dimensions[0].resume_evidence = Some("不存在的经历".into());
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}
#[test]
fn overlapping_months_count_once() {
    let text = "2020-01 至 2022-12 Rust；2021-01 至 2023-12 Rust";
    let p = vec![
        Period {
            start: "2020-01".into(),
            end: "2022-12".into(),
            resume_evidence: "2020-01 至 2022-12 Rust".into(),
        },
        Period {
            start: "2021-01".into(),
            end: "2023-12".into(),
            resume_evidence: "2021-01 至 2023-12 Rust".into(),
        },
    ];
    assert_eq!(
        related_months(&p, text, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()).unwrap(),
        48
    );
}
#[test]
fn unknown_requires_review_and_core_gate_applies() {
    let mut a = fixture();
    a.hard_constraints.push(Constraint {
        name: "证书".into(),
        status: "unknown".into(),
        jd_evidence: "Rust".into(),
        resume_evidence: None,
    });
    assert_eq!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "Rust",
            chrono::Utc::now().date_naive()
        )
        .unwrap()
        .recommendation,
        "review"
    );
    let mut a = fixture();
    // Even if the model claims 100%, a partially supported item computes to 50%.
    a.core_skill_coverage = 100;
    a.core_skills[0].status = super::super::core_skills::Status::Partial;
    let scored = score(
        a,
        &Rules::default(),
        "Rust",
        "Rust",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(scored.recommendation, "below_threshold");
    assert_eq!(scored.assessment.core_skill_coverage, 50);
    assert_eq!(scored.core_coverage.percentage, 50);
    assert_eq!(scored.score, 100.);
}
#[test]
fn qualitative_experience_with_null_years_is_normalized_after_evidence_validation() {
    let mut a = fixture();
    let experience = &mut a.dimensions[2];
    experience.applicable = true;
    experience.rating = 3;
    experience.reason = "JD未明确最低年限，但有开发经验".into();
    let s = score(
        a,
        &Rules::default(),
        "Rust",
        "熟悉Rust，具备独立交付经验。每年调薪。",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(s.score, 100.0);
    let d = &s.assessment.dimensions[2];
    assert!(!d.applicable);
    assert_eq!(d.rating, 0);
    assert!(d.resume_evidence.is_none());
    assert!(d.jd_evidence.is_empty());
    assert_eq!(s.dimension_scores[2].earned, 0.0);
    assert!(!s.dimension_scores[2].applicable);
    assert_eq!(s.adjustments.len(), 1);
    assert_eq!(s.adjustments[0].previous_rating, 3);
    assert_eq!(s.adjustments[0].code, "EXPERIENCE_NOT_QUANTIFIED");
    assert!(serde_json::to_value(&s).unwrap()["adjustments"].is_array());
}
#[test]
fn missing_years_with_quantified_jd_remains_a_failure() {
    for jd in [
        "至少3年Rust经验",
        "三年以上Rust开发经验",
        "3-5年Rust经验",
        "6个月以上Rust经验",
    ] {
        let mut a = fixture();
        a.dimensions[2].applicable = true;
        a.dimensions[2].rating = 3;
        let error = score(
            a,
            &Rules::default(),
            "Rust",
            jd,
            chrono::Utc::now().date_naive(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("量化时长表达"));
    }
}
#[test]
fn normalization_does_not_hide_invalid_ratings_or_fabricated_quotes() {
    let mut a = fixture();
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 5;
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "Rust项目经验",
            chrono::Utc::now().date_naive()
        )
        .unwrap_err()
        .to_string()
        .contains("匹配等级")
    );
    let mut a = fixture();
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 3;
    a.dimensions[2].resume_evidence = Some("不存在的经历".into());
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "Rust项目经验",
            chrono::Utc::now().date_naive()
        )
        .unwrap_err()
        .to_string()
        .contains("简历引文")
    );
}
#[test]
fn missing_unused_year_quote_is_normalized_but_real_years_remain_required() {
    let mut a = fixture();
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 3;
    a.dimensions[2].jd_evidence.clear();
    a.dimensions[2].resume_evidence = None;
    let s = score(
        a.clone(),
        &Rules::default(),
        "Rust",
        "Rust项目经验",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert!(!s.assessment.dimensions[2].applicable);
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "至少3年Rust经验",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}
#[test]
fn explicit_years_keep_month_based_scoring() {
    let mut a = fixture();
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 4;
    a.required_years = Some(3.);
    a.relevant_periods = vec![Period {
        start: "2020-01".into(),
        end: "2021-12".into(),
        resume_evidence: "2020-01至2021-12 Rust".into(),
    }];
    let s = score(
        a,
        &Rules::default(),
        "2020-01至2021-12 Rust",
        "至少3年Rust开发经验",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(s.related_months, 24);
    assert_eq!(s.score, 93.3);
    assert!(s.adjustments.is_empty());
    assert!(
        serde_json::to_value(s)
            .unwrap()
            .get("adjustments")
            .is_none()
    );
}

#[test]
fn year_rating_without_dates_is_zero_points_with_weight_and_gap_preserved() {
    let mut a = fixture();
    a.required_years = Some(1.);
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 1;
    a.dimensions[2].jd_evidence = "1年以上Rust经验".into();
    a.dimensions[2].resume_evidence = None;
    let scored = score(
        a,
        &Rules::default(),
        "Rust项目但未注明日期",
        "1年以上Rust经验",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(scored.related_months, 0);
    assert_eq!(scored.assessment.dimensions[2].rating, 0);
    assert!(scored.assessment.dimensions[2].applicable);
    assert_eq!(scored.dimension_scores[2].weight, 20);
    assert!(scored.dimension_scores[2].applicable);
    assert_eq!(scored.dimension_scores[2].earned, 0.);
    assert_eq!(scored.score, 80.);
    assert!(
        scored
            .assessment
            .gaps
            .iter()
            .any(|g| g.contains("待本人核对"))
    );
    assert_eq!(
        scored.adjustments[0].code,
        "EXPERIENCE_NO_VERIFIABLE_PERIOD"
    );
    assert_eq!(scored.adjustments[0].previous_rating, 1);
}

#[test]
fn verified_periods_supply_missing_year_summary_quote_without_changing_month_math() {
    let mut a = fixture();
    a.required_years = Some(3.);
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 3;
    a.dimensions[2].resume_evidence = None;
    a.relevant_periods = vec![Period {
        start: "2020-01".into(),
        end: "2021-12".into(),
        resume_evidence: "2020-01至2021-12 Rust".into(),
    }];
    let scored = score(
        a,
        &Rules::default(),
        "2020-01至2021-12 Rust",
        "3年以上Rust经验",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(scored.related_months, 24);
    assert_eq!(scored.score, 93.3);
    assert_eq!(
        scored.assessment.dimensions[2].resume_evidence.as_deref(),
        Some("2020-01至2021-12 Rust")
    );
    assert_eq!(
        scored.adjustments[0].code,
        "EXPERIENCE_EVIDENCE_FROM_PERIOD"
    );
}

#[test]
fn year_evidence_repair_does_not_hide_fabricated_quotes_dates_or_missing_jd() {
    let mut a = fixture();
    a.required_years = Some(1.);
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 1;
    a.dimensions[2].resume_evidence = Some("不存在的经历".into());
    assert!(
        score(
            a.clone(),
            &Rules::default(),
            "Rust",
            "1年Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
    a.dimensions[2].resume_evidence = None;
    a.dimensions[2].jd_evidence = "不存在的JD".into();
    assert!(
        score(
            a.clone(),
            &Rules::default(),
            "Rust",
            "1年Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
    a.dimensions[2].jd_evidence = "Rust".into();
    a.relevant_periods = vec![Period {
        start: "2020-01".into(),
        end: "2021-12".into(),
        resume_evidence: "伪造2020-01至2021-12 Rust".into(),
    }];
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "1年Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}

#[test]
fn zero_year_rating_is_untouched_and_unproved_skill_points_keep_their_weight() {
    let mut a = fixture();
    a.required_years = Some(1.);
    a.dimensions[2].applicable = true;
    a.dimensions[2].rating = 0;
    a.dimensions[2].resume_evidence = None;
    let scored = score(
        a.clone(),
        &Rules::default(),
        "Rust",
        "1年Rust",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert!(scored.adjustments.is_empty());
    assert!(scored.evidence_adjustments.is_empty());
    a.dimensions[0].resume_evidence = None;
    let corrected = score(
        a.clone(),
        &Rules::default(),
        "Rust",
        "1年Rust",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(corrected.dimension_scores[0].earned, 0.);
    assert_eq!(corrected.dimension_scores[0].weight, 40);
    assert!(corrected.dimension_scores[0].applicable);
    assert_eq!(corrected.dimension_scores[2].weight, 20);
    assert!(corrected.dimension_scores[2].applicable);
    assert!(corrected.adjustments.is_empty());
    assert_eq!(
        corrected.evidence_adjustments[0].code,
        "DIMENSION_NO_RESUME_EVIDENCE"
    );
    assert!(corrected.score < scored.score);
    a.dimensions[0].resume_evidence = Some("不存在的经历".into());
    assert!(
        score(
            a,
            &Rules::default(),
            "Rust",
            "1年Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}
