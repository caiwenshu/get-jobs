use super::*;

fn skill(name: &str, status: Status) -> Skill {
    let positive = status.units() > 0;
    Skill {
        name: name.into(),
        status,
        reason: "原文证明了对应部分，尚未证明完整熟练程度".into(),
        jd_evidence: "Rust MySQL Redis".into(),
        resume_evidence: positive.then(|| "Rust MySQL".into()),
    }
}
fn calculate_fixture(skills: &[Skill], minimum: u8) -> Result<Coverage> {
    calculate(skills, minimum, "Rust MySQL", "Rust MySQL Redis")
}

#[test]
fn coverage_is_reproducible_from_full_half_and_zero_units() {
    let skills = [
        skill("Rust", Status::Matched),
        skill("MySQL", Status::Partial),
        skill("Redis", Status::Missing),
    ];
    let report = calculate_fixture(&skills, 70).unwrap();
    assert_eq!((report.matched, report.partial, report.missing), (1, 1, 1));
    assert_eq!(report.total, 3);
    assert_eq!(report.earned, 1.5);
    assert_eq!(report.percentage, 50);
    assert!(!report.passed);
    assert_eq!(report.protocol, PROTOCOL);
}

#[test]
fn rounding_and_inclusive_threshold_have_explicit_boundaries() {
    let mut skills: Vec<_> = (0..10)
        .map(|i| {
            skill(
                &format!("技能{i}"),
                if i < 6 {
                    Status::Matched
                } else if i == 6 {
                    Status::Partial
                } else {
                    Status::Missing
                },
            )
        })
        .collect();
    assert_eq!(calculate_fixture(&skills, 70).unwrap().percentage, 65);
    skills[6].status = Status::Matched;
    let report = calculate_fixture(&skills, 70).unwrap();
    assert_eq!(report.percentage, 70);
    assert!(report.passed);
    let thirds = [
        skill("a", Status::Matched),
        skill("b", Status::Matched),
        skill("c", Status::Missing),
    ];
    assert_eq!(calculate_fixture(&thirds, 70).unwrap().percentage, 67);
}

#[test]
fn empty_duplicate_or_unsupported_evidence_cannot_raise_coverage() {
    assert!(calculate_fixture(&[], 0).is_err());
    let mut good = skill("Rust", Status::Matched);
    let duplicate = skill(" R u s t ", Status::Matched);
    assert!(calculate_fixture(&[good.clone(), duplicate], 70).is_err());
    good.resume_evidence = None;
    assert!(calculate_fixture(&[good.clone()], 70).is_err());
    good.resume_evidence = Some("Java".into());
    assert!(calculate_fixture(&[good.clone()], 70).is_err());
    good = skill("Rust", Status::Matched);
    good.jd_evidence = "Kafka".into();
    assert!(calculate_fixture(&[good], 70).is_err());
    let mut missing = skill("Redis", Status::Missing);
    missing.resume_evidence = Some("Rust".into());
    let report = calculate_fixture(&[missing.clone()], 70).unwrap();
    assert_eq!(report.percentage, 0);
    missing.resume_evidence = Some("伪造的简历经历".into());
    assert!(calculate_fixture(&[missing], 70).is_err());
}

#[test]
#[ignore = "requires AI_CORE_REPLAY_PATH; local saved audit only, no network/DB/AI"]
fn actual_missing_with_comparison_evidence_replays_without_raising_coverage() {
    let replay = crate::ai::audit_replay::Replay::read_env("AI_CORE_REPLAY_PATH");
    assert_eq!(replay.jobs.len(), 1);
    let result = replay.score(&replay.jobs[0]);
    assert!(result.core_coverage.missing > 0);
    assert_eq!(result.assessment.core_skills[0].status.units(), 0);
    assert!(result.assessment.core_skills[0].resume_evidence.is_some());
    assert_ne!(result.recommendation, "eligible_preview");
}
