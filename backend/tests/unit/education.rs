use super::*;
use crate::{
    ai::engine::{self, DIMENSIONS, Dimension},
    model::Rules,
};

const RESUME: &str = "负责Rust接口开发。\n中南林业科技大学 本科 信息与计算科学 2005-2009";
const JD: &str = "Rust；本科及以上学历，机械等相关领域专业背景。";
const EDUCATION: &str = "中南林业科技大学 本科 信息与计算科学 2005-2009";

fn check(name: &str, status: &str, candidate: Option<&str>) -> EducationCheck {
    EducationCheck {
        name: name.into(),
        requirement: "required".into(),
        status: status.into(),
        reason: if name == "major" {
            "信息与计算科学没有证明所要求的机械专业背景".into()
        } else {
            "本科符合最低学历".into()
        },
        candidate: candidate.map(str::to_string),
        jd_evidence: "本科及以上学历，机械等相关领域专业背景。".into(),
        resume_evidence: candidate.map(|_| EDUCATION.into()),
    }
}
fn fixture() -> Assessment {
    Assessment {
        job_id: "job".into(),
        dimensions: DIMENSIONS
            .iter()
            .map(|name| Dimension {
                name: (*name).into(),
                applicable: matches!(*name, "skills" | "responsibilities" | "education"),
                rating: if matches!(*name, "skills" | "responsibilities" | "education") {
                    4
                } else {
                    0
                },
                reason: "用于验证高分不能绕过专业门槛".into(),
                jd_evidence: if *name == "education" {
                    "本科及以上学历，机械等相关领域专业背景。".into()
                } else {
                    "Rust".into()
                },
                resume_evidence: Some(if *name == "education" {
                    EDUCATION.into()
                } else {
                    "Rust".into()
                }),
            })
            .collect(),
        required_years: None,
        relevant_periods: vec![],
        core_skill_coverage: 100,
        core_skills: vec![crate::ai::core_skills::Skill {
            name: "Rust".into(),
            status: crate::ai::core_skills::Status::Matched,
            reason: "有Rust原文依据".into(),
            jd_evidence: "Rust".into(),
            resume_evidence: Some("Rust".into()),
        }],
        hard_constraints: vec![],
        education_checks: vec![
            check("degree", "pass", Some("本科")),
            check("major", "fail", Some("信息与计算科学")),
        ],
        gaps: vec![],
        greeting: "您好，希望了解岗位。".into(),
    }
}
#[test]
fn mechanical_major_mismatch_blocks_even_when_degree_and_weighted_score_are_high() {
    let scored = engine::score(
        fixture(),
        &Rules::default(),
        RESUME,
        JD,
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert!(scored.score > 80.0);
    assert_eq!(scored.recommendation, "blocked");
    assert_eq!(
        scored
            .dimension_scores
            .iter()
            .find(|d| d.name == "education")
            .unwrap()
            .earned,
        2.5
    );
    assert!(
        scored
            .assessment
            .hard_constraints
            .iter()
            .any(|c| c.name.contains("信息与计算科学") && c.status == "fail")
    );
    assert!(
        scored
            .assessment
            .gaps
            .iter()
            .any(|gap| gap.contains("专业要求不匹配"))
    );
}
#[test]
fn unknown_major_is_review_and_preference_mismatch_is_not_a_hard_gate() {
    let mut unknown = fixture();
    unknown.education_checks[1] = check("major", "unknown", None);
    assert_eq!(
        engine::score(
            unknown,
            &Rules::default(),
            RESUME,
            JD,
            chrono::Utc::now().date_naive()
        )
        .unwrap()
        .recommendation,
        "review"
    );
    let mut preferred = fixture();
    preferred.education_checks[1].requirement = "preferred".into();
    let scored = engine::score(
        preferred,
        &Rules::default(),
        RESUME,
        JD,
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert_eq!(scored.recommendation, "eligible_preview");
    assert_eq!(scored.assessment.hard_constraints.len(), 1);
}
#[test]
fn major_cannot_be_invented_or_replaced_by_degree_or_university_name() {
    for candidate in ["机械工程", "本科", "中南林业科技大学", ""] {
        let mut a = fixture();
        a.education_checks[1].status = "pass".into();
        a.education_checks[1].candidate = Some(candidate.into());
        assert!(
            engine::score(
                a,
                &Rules::default(),
                RESUME,
                JD,
                chrono::Utc::now().date_naive()
            )
            .is_err()
        );
    }
}
#[test]
fn both_checks_are_required_and_unknown_requirements_cannot_be_scored_as_not_applicable() {
    let mut missing = fixture();
    missing.education_checks.pop();
    assert!(
        engine::score(
            missing,
            &Rules::default(),
            RESUME,
            JD,
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
    let mut hidden = fixture();
    hidden
        .dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap()
        .applicable = false;
    assert!(
        engine::score(
            hidden,
            &Rules::default(),
            RESUME,
            JD,
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}

fn no_education_request() -> Assessment {
    let mut a = fixture();
    for c in &mut a.education_checks {
        c.requirement = "none".into();
        c.status = "not_applicable".into();
        c.reason = "JD未提出要求".into();
        c.candidate = None;
        c.jd_evidence.clear();
        c.resume_evidence = None;
    }
    let d = a
        .dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap();
    d.applicable = true;
    d.rating = 2;
    d.reason = "JD未提出学历或专业要求，本维度不构成门槛".into();
    d.jd_evidence.clear();
    d.resume_evidence = None;
    a
}
#[test]
fn absent_education_with_empty_evidence_is_repaired_without_awarding_neutral_points() {
    let a = no_education_request();
    let s = engine::score(
        a,
        &Rules::default(),
        RESUME,
        "Rust；熟悉HTTP、会话认证、身份认证与软件许可证，使用MCP Agent和JWT认证。",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    let d = s
        .assessment
        .dimensions
        .iter()
        .find(|d| d.name == "education")
        .unwrap();
    assert!(!d.applicable);
    assert_eq!(d.rating, 0);
    assert!(d.jd_evidence.is_empty());
    assert!(d.resume_evidence.is_none());
    assert_eq!(s.adjustments.len(), 1);
    assert_eq!(s.adjustments[0].code, "EDUCATION_NOT_REQUIRED");
    assert_eq!(s.adjustments[0].previous_rating, 2);
    assert_eq!(s.score, 100.0);
    assert!(s.assessment.hard_constraints.is_empty());
    assert!(
        !s.dimension_scores
            .iter()
            .find(|d| d.name == "education")
            .unwrap()
            .applicable
    );
}
#[test]
fn academic_and_certificate_hints_cannot_be_hidden_by_two_none_checks() {
    for requirement in [
        "本科及以上",
        "计算机专业优先",
        "须有PMP证书",
        "AWS认证优先",
        "通过CET-4",
        "Bachelor degree required",
        "Must be AWS certified",
        "CPA qualification required",
        "⼤专及以上",
    ] {
        let a = no_education_request();
        let jd = format!("Rust；{requirement}");
        assert!(
            engine::score(
                a,
                &Rules::default(),
                RESUME,
                &jd,
                chrono::Utc::now().date_naive()
            )
            .is_err(),
            "must preserve missing-evidence failure for {requirement}"
        );
    }
}
#[test]
fn certificate_only_dimension_with_grounded_evidence_remains_applicable() {
    let mut a = no_education_request();
    let d = a
        .dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap();
    d.jd_evidence = "PMP证书优先".into();
    d.resume_evidence = Some("具备PMP证书".into());
    let s = engine::score(
        a,
        &Rules::default(),
        &format!("{RESUME}\n具备PMP证书"),
        "Rust；PMP证书优先",
        chrono::Utc::now().date_naive(),
    )
    .unwrap();
    assert!(
        s.assessment
            .dimensions
            .iter()
            .find(|d| d.name == "education")
            .unwrap()
            .applicable
    );
    assert!(s.adjustments.is_empty());
    assert_eq!(
        s.dimension_scores
            .iter()
            .find(|d| d.name == "education")
            .unwrap()
            .earned,
        2.5
    );
}
#[test]
fn real_degree_major_requirements_still_need_dimension_evidence() {
    let mut a = fixture();
    a.dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap()
        .jd_evidence
        .clear();
    assert!(
        engine::score(
            a,
            &Rules::default(),
            RESUME,
            JD,
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}
#[test]
fn education_repair_does_not_hide_invalid_rating_or_supplied_resume_evidence() {
    let mut a = no_education_request();
    a.dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap()
        .rating = 5;
    assert!(
        engine::score(
            a,
            &Rules::default(),
            RESUME,
            "Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
    let mut a = no_education_request();
    a.dimensions
        .iter_mut()
        .find(|d| d.name == "education")
        .unwrap()
        .resume_evidence = Some("编造的学历".into());
    assert!(
        engine::score(
            a,
            &Rules::default(),
            RESUME,
            "Rust",
            chrono::Utc::now().date_naive()
        )
        .is_err()
    );
}
#[test]
#[ignore = "requires AI_EDUCATION_REPLAY_PATH; local saved audit batch only, no network/DB/AI"]
fn stored_education_failure_replays_without_network_or_writes() {
    let fixture = crate::ai::audit_replay::Replay::read_env("AI_EDUCATION_REPLAY_PATH");
    let mut repaired = 0;
    for job in &fixture.jobs {
        let scored = fixture.score(job);
        assert!(scored.score.is_finite());
        repaired += scored
            .adjustments
            .iter()
            .filter(|a| a.code == "EDUCATION_NOT_REQUIRED")
            .count();
        println!(
            "offline_replayed job_id={} score={} recommendation={} adjustments={}",
            job.id,
            scored.score,
            scored.recommendation,
            scored.adjustments.len()
        );
    }
    assert!(repaired > 0);
}
