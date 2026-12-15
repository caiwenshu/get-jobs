use super::*;
use crate::ai::{
    core_skills::{Skill, Status},
    engine::{self, DIMENSIONS, Dimension},
};
fn resume() -> Resume {
    Resume {
        id: "r".into(),
        account_id: "a".into(),
        title: "简历".into(),
        content: "Rust；搭建Android自动化分发和iOS重签流程。".into(),
        technical_skills: "Java\nPython\nKubernetes\niOS".into(),
        skill_practices: "使用Jenkins和Shell构建分发移动应用。".into(),
        content_hash: "h".into(),
        created_at: crate::model::now(),
    }
}
fn assessment(names: &[&str]) -> Assessment {
    Assessment {
        job_id: "j".into(),
        dimensions: DIMENSIONS
            .iter()
            .map(|name| Dimension {
                name: (*name).into(),
                applicable: matches!(*name, "skills" | "responsibilities"),
                rating: if matches!(*name, "skills" | "responsibilities") {
                    4
                } else {
                    0
                },
                reason: "有开发依据".into(),
                jd_evidence: "Rust".into(),
                resume_evidence: Some("Rust".into()),
            })
            .collect(),
        required_years: None,
        relevant_periods: vec![],
        core_skill_coverage: 0,
        core_skills: names
            .iter()
            .map(|name| Skill {
                name: (*name).into(),
                status: Status::Missing,
                reason: "旧模型未找到证据".into(),
                jd_evidence: (*name).into(),
                resume_evidence: None,
            })
            .collect(),
        education_checks: ["degree", "major"]
            .iter()
            .map(|name| crate::ai::education::EducationCheck {
                name: (*name).into(),
                requirement: "none".into(),
                status: "not_applicable".into(),
                candidate: None,
                reason: "未要求".into(),
                jd_evidence: "".into(),
                resume_evidence: None,
            })
            .collect(),
        hard_constraints: vec![],
        gaps: vec![],
        greeting: "您好，希望了解岗位。".into(),
    }
}
#[test]
fn normalized_aliases_and_order_do_not_create_new_versions() {
    let (a, p) = normalize(
        " java，Python、k8s\nJAVA; Kubernetes; iOS ",
        " 构建分发 \n\n重签操作 ",
    )
    .unwrap();
    let (b, _) = normalize("iOS, python, Java, k8s", "").unwrap();
    assert_eq!(a, b);
    assert_eq!(p, "构建分发\n重签操作");
    assert_eq!(version_hash("正文", &a, ""), version_hash("正文", &b, ""));
    assert_ne!(version_hash("正文", &a, ""), hash("正文"));
    assert_eq!(version_hash("正文", "", ""), hash("正文"));
}
#[test]
fn technology_matches_are_exact_and_do_not_imply_frameworks_or_practices() {
    let r = resume();
    let a = assessment(&[
        "Java",
        "Python",
        "k8s",
        "JavaScript",
        "Spring Boot",
        "移动端UI自动化",
    ]);
    let scored = engine::score_resume(
        a,
        &crate::model::Rules::default(),
        &r,
        "Rust Java Python k8s JavaScript Spring Boot 移动端UI自动化",
        crate::model::now().date(),
    )
    .unwrap();
    assert_eq!(scored.core_coverage.matched, 3);
    assert_eq!(scored.core_coverage.missing, 3);
    assert_eq!(scored.core_coverage.percentage, 50);
    assert_eq!(
        scored.core_skill_sources[..3],
        [
            "declared_technology",
            "declared_technology",
            "declared_technology"
        ]
    );
    assert_eq!(scored.skill_adjustments.len(), 3);
}
#[test]
fn supplements_join_evidence_once_without_reextracting_or_rewriting_body() {
    let r = resume();
    let base = Profile {
        facts: vec![Fact {
            kind: "skill".into(),
            keywords: vec!["Rust".into()],
            evidence: "Rust".into(),
        }],
    };
    let compiled = matching_profile(&base, &r).unwrap();
    assert_eq!(base.facts.len(), 1);
    assert_eq!(compiled.facts.len(), 6);
    assert!(
        compiled.wire()["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "本人确认熟悉技术：Python。")
    );
    assert!(!r.content.contains("Python"));
    assert!(source(&r).contains("本人确认熟悉技术：Python。"));
    let mut a = assessment(&["移动端自动化"]);
    a.core_skills[0].resume_evidence = Some(facts(&r).last().unwrap().evidence.clone());
    assert_eq!(sources(&a, &r), ["declared_practice"]);
}
#[test]
fn declared_technology_cannot_mask_fabricated_quotes() {
    let r = resume();
    let mut a = assessment(&["Java"]);
    a.core_skills[0].resume_evidence = Some("虚构的Java交付项目".into());
    assert!(apply(&mut a, &r).is_err());
}
#[test]
fn bounds_are_enforced_before_a_supplement_is_stored_or_used() {
    assert!(normalize(&"x".repeat(4097), "").is_err());
    assert!(normalize("Java", &"x".repeat(261)).is_err());
    assert!(
        normalize(
            &((0..65)
                .map(|i| format!("工具{i}"))
                .collect::<Vec<_>>()
                .join(",")),
            ""
        )
        .is_err()
    );
}
