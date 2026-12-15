use super::*;
use crate::{
    ai::engine::{self, Assessment, Constraint, DIMENSIONS, Dimension, Scored},
    model::Rules,
};

fn fixture() -> Assessment {
    Assessment {
        job_id: "job".into(),
        dimensions: DIMENSIONS
            .iter()
            .map(|name| {
                let required = matches!(*name, "skills" | "responsibilities");
                Dimension {
                    name: (*name).into(),
                    applicable: required,
                    rating: if required { 4 } else { 0 },
                    reason: "有原文依据".into(),
                    jd_evidence: if required { "Rust" } else { "" }.into(),
                    resume_evidence: required.then(|| "Rust".into()),
                }
            })
            .collect(),
        required_years: None,
        relevant_periods: vec![],
        core_skill_coverage: 0,
        core_skills: vec![Skill {
            name: "Rust".into(),
            status: Status::Matched,
            reason: "有开发证据".into(),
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
                jd_evidence: "".into(),
                resume_evidence: None,
            })
            .collect(),
        gaps: vec![],
        greeting: "您好，希望了解岗位。".into(),
    }
}
fn score(a: Assessment, jd: &str) -> anyhow::Result<Scored> {
    engine::score(a, &Rules::default(), "Rust", jd, crate::model::now().date())
}

#[test]
fn absent_candidate_evidence_scores_zero_without_removing_dimension_weight() {
    let mut a = fixture();
    a.dimensions[0].rating = 1;
    a.dimensions[0].resume_evidence = None;
    let scored = score(a, "Rust").unwrap();
    assert_eq!(scored.score, 38.5);
    assert!(scored.dimension_scores[0].applicable);
    assert_eq!(
        (
            scored.dimension_scores[0].earned,
            scored.dimension_scores[0].weight
        ),
        (0., 40)
    );
    assert_eq!(scored.assessment.dimensions[0].rating, 0);
    assert_eq!(
        scored.evidence_adjustments[0].code,
        "DIMENSION_NO_RESUME_EVIDENCE"
    );
    assert_eq!(scored.evidence_adjustments[0].previous_rating, Some(1));
    assert_ne!(scored.recommendation, "eligible_preview");
}

#[test]
fn unsupported_positive_core_skill_is_zero_with_unchanged_denominator_and_visible_reason() {
    let mut a = fixture();
    a.core_skills.push(Skill {
        name: "Git".into(),
        status: Status::Partial,
        reason: "研发流程不等于使用过Git".into(),
        jd_evidence: "Git".into(),
        resume_evidence: None,
    });
    let scored = score(a, "Rust Git").unwrap();
    assert_eq!(
        (
            scored.core_coverage.matched,
            scored.core_coverage.missing,
            scored.core_coverage.total
        ),
        (1, 1, 2)
    );
    assert_eq!(scored.core_coverage.percentage, 50);
    assert!(matches!(
        scored.assessment.core_skills[1].status,
        Status::Missing
    ));
    assert!(
        scored.assessment.core_skills[1]
            .reason
            .contains("保留本项分母")
    );
    assert_eq!(
        scored.evidence_adjustments[0].previous_status.as_deref(),
        Some("partial")
    );
}

#[test]
fn normalization_never_hides_fabricated_quotes_invalid_shapes_or_unproved_hard_passes() {
    let mut cases = Vec::new();
    let mut a = fixture();
    a.dimensions[0].resume_evidence = Some("虚构经历".into());
    cases.push(a);
    let mut a = fixture();
    a.dimensions[0].rating = 5;
    a.dimensions[0].resume_evidence = None;
    cases.push(a);
    let mut a = fixture();
    a.dimensions[0].jd_evidence.clear();
    a.dimensions[0].resume_evidence = None;
    cases.push(a);
    let mut a = fixture();
    a.core_skills[0].resume_evidence = Some("虚构经历".into());
    cases.push(a);
    let mut a = fixture();
    a.core_skills[0].resume_evidence = None;
    a.core_skills[0].jd_evidence = "另一个职位".into();
    cases.push(a);
    let mut a = fixture();
    a.core_skills[0].resume_evidence = None;
    a.core_skills[0].reason.clear();
    cases.push(a);
    let mut a = fixture();
    a.hard_constraints.push(Constraint {
        name: "必需条件".into(),
        status: "pass".into(),
        jd_evidence: "Rust".into(),
        resume_evidence: None,
    });
    cases.push(a);
    for (index, a) in cases.into_iter().enumerate() {
        assert!(score(a, "Rust").is_err(), "case {index}");
    }
    let mut a = fixture();
    a.core_skills[0].resume_evidence = None;
    a.core_skills[0].reason = "据".repeat(600);
    let scored = score(a, "Rust").unwrap();
    assert!(scored.assessment.core_skills[0].reason.chars().count() <= 600);
    let mut a = fixture();
    a.core_skills[0].resume_evidence = None;
    a.core_skills[0].reason = "据".repeat(601);
    assert!(score(a, "Rust").is_err());
}

fn industry_dimension() -> Dimension {
    Dimension {
        name: "industry".into(),
        applicable: true,
        rating: 0,
        reason: "JD未明确要求特定行业背景，industry不适用。".into(),
        jd_evidence: "".into(),
        resume_evidence: None,
    }
}
#[test]
fn explicit_industry_na_conflict_is_repaired_but_possible_requirements_are_not_erased() {
    let mut a = fixture();
    a.dimensions[3] = industry_dimension();
    let scored = score(a, "Rust；AI相关方向工作经验为优选。").unwrap();
    assert!(!scored.assessment.dimensions[3].applicable);
    assert_eq!(scored.adjustments[0].code, "INDUSTRY_NOT_REQUIRED");
    for jd in [
        "Rust 金融行业经验",
        "Rust 有银行业务背景",
        "Rust domain experience",
        "Rust sector background",
    ] {
        let mut a = fixture();
        a.dimensions[3] = industry_dimension();
        assert!(
            score(a, jd).is_err(),
            "must retain unresolved requirement: {jd}"
        );
    }
    let mut a = fixture();
    a.dimensions[3] = industry_dimension();
    a.dimensions[3].reason = "简历未见行业经验".into();
    assert!(score(a, "Rust").is_err());
    for reason in [
        "缺少行业经历，是否不适用待确认",
        "行业维度不能标为不适用",
        "不是industry不适用",
    ] {
        let mut a = fixture();
        a.dimensions[3] = industry_dimension();
        a.dimensions[3].reason = reason.into();
        assert!(score(a, "Rust").is_err());
    }
    let mut a = fixture();
    a.dimensions[3] = industry_dimension();
    a.dimensions[3].rating = 1;
    assert!(score(a, "Rust").is_err());
    let mut a = fixture();
    a.dimensions[3] = industry_dimension();
    a.dimensions[3].jd_evidence = "虚构原文".into();
    assert!(score(a, "Rust").is_err());
}

#[test]
fn valid_successful_scores_have_no_new_adjustment_fields() {
    let scored = score(fixture(), "Rust").unwrap();
    assert!(scored.evidence_adjustments.is_empty());
    assert!(
        serde_json::to_value(scored)
            .unwrap()
            .get("evidence_adjustments")
            .is_none()
    );
}

#[test]
#[ignore = "requires AI_CONSISTENCY_REPLAY_PATH; saved task snapshot only, no network/DB/AI"]
fn actual_forty_two_job_task_preserves_thirty_nine_successes_and_repairs_three_failures() {
    let batches: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("AI_CONSISTENCY_REPLAY_PATH").unwrap()).unwrap(),
    )
    .unwrap();
    let (mut unchanged, mut repaired) = (0, 0);
    for batch in batches {
        let config = serde_json::from_value(batch["config"].clone()).unwrap();
        let prompt: crate::ai::types::PromptSnapshot =
            serde_json::from_value(batch["prompt"].clone()).unwrap();
        let replay = crate::ai::audit_replay::Replay::from_value(batch.clone());
        for job in &replay.jobs {
            let scored = replay.score(job);
            let expected = &batch["expected"][&job.id];
            if expected["outcome"] == "success" {
                let saved: Scored = serde_json::from_value(expected["result"].clone()).unwrap();
                assert!(
                    serde_json::to_value(&scored).unwrap() == serde_json::to_value(saved).unwrap(),
                    "saved result changed: {}",
                    job.id
                );
                assert_ne!(
                    prompt.cache_hash(&config),
                    expected["cache_ai_hash"].as_str().unwrap()
                );
                unchanged += 1;
            } else {
                assert_ne!(scored.recommendation, "eligible_preview");
                match job.title.as_str() {
                    "食品研发专员" => {
                        assert_eq!(scored.score, 0.);
                        assert!(scored.assessment.dimensions[0].applicable);
                        assert_eq!(scored.evidence_adjustments[0].previous_rating, Some(1));
                    }
                    "C#软件研发经理" => {
                        assert!(
                            scored
                                .evidence_adjustments
                                .iter()
                                .any(|a| a.code == "CORE_SKILL_NO_RESUME_EVIDENCE")
                        );
                        assert!(matches!(
                            scored.assessment.core_skills[6].status,
                            Status::Missing
                        ));
                        assert_eq!(
                            scored.core_coverage.total,
                            scored.assessment.core_skills.len() as u32
                        );
                    }
                    "Agent应用开发" => {
                        assert!(
                            scored
                                .adjustments
                                .iter()
                                .any(|a| a.code == "INDUSTRY_NOT_REQUIRED")
                        );
                        assert!(!scored.assessment.dimensions[3].applicable);
                    }
                    _ => panic!("unexpected failed job"),
                }
                println!(
                    "repaired_failed_job title={} score={} coverage={} recommendation={}",
                    job.title, scored.score, scored.core_coverage.percentage, scored.recommendation
                );
                repaired += 1;
            }
        }
    }
    assert_eq!((unchanged, repaired), (39, 3));
    println!("actual_task_replay unchanged_successes={unchanged} repaired_failures={repaired}");
}
