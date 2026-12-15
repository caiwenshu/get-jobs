use super::*;

#[test]
fn quantified_durations_cannot_be_hidden_by_null_years() {
    for jd in [
        "至少3年开发经验",
        "3-5年工作经验",
        "三年以上经验",
        "一年半相关经验",
        "半年工作经验",
        "至少6个月实习经验",
        "2.5年相关经验",
        "3+年经验",
        "２年以上",
        "⼀年以上",
        "3 years of experience",
        "three-year experience",
        "at least three years experience",
        "five or more years of experience",
        "half a year of experience",
        "6 months of experience",
        "公司成立于2020年",
    ] {
        assert!(
            has_quantified_duration(jd),
            "must not normalize ambiguous quantitative text: {jd}"
        );
    }
}
#[test]
fn qualitative_practice_is_not_a_minimum_year_number() {
    for jd in [
        "具备独立交付Web应用的经验，熟悉React和SQL。",
        "资深工程师，经验丰富，每年调薪。",
        "具备多年开发经验和良好沟通能力。",
        "不要求特定行业经验，欢迎有完整项目经验。",
        "Rust development experience is preferred.",
    ] {
        assert!(!has_quantified_duration(jd), "qualitative practice: {jd}");
    }
}
#[test]
fn existing_not_applicable_and_explicit_years_are_untouched() {
    let mut d = Dimension {
        name: "experience".into(),
        applicable: false,
        rating: 0,
        reason: "JD未规定年限".into(),
        jd_evidence: String::new(),
        resume_evidence: None,
    };
    assert!(
        normalize(&mut d, None, "Rust", "项目经验")
            .unwrap()
            .is_none()
    );
    d.applicable = true;
    d.rating = 4;
    assert!(
        normalize(&mut d, Some(3.), "Rust", "3年开发经验")
            .unwrap()
            .is_none()
    );
    assert!(d.applicable);
    assert_eq!(d.rating, 4);
}
#[test]
fn fixed_year_contract_is_appended_even_to_custom_prompts() {
    let text = crate::ai::evidence::system("自定义规则：经验丰富也给年限满分");
    assert!(text.contains(crate::ai::evidence::EXPERIENCE_RULES));
    assert!(text.contains(crate::ai::evidence::APPLICABILITY_RULES));
    assert!(text.contains(crate::ai::core_skills::INSTRUCTIONS));
    assert!(text.contains(crate::ai::resume_supplement::INSTRUCTIONS));
    assert!(text.ends_with(crate::ai::resume_profile::WIRE_INSTRUCTIONS));
    assert!(text.contains("required_years=null"));
    assert!(text.contains("experience.applicable=false"));
}

#[test]
#[ignore = "requires AI_EXPERIENCE_REPLAY_PATH; reads a local audit fixture only, no network/DB/AI"]
fn stored_failed_assessments_replay_without_network_or_writes() {
    let fixture = crate::ai::audit_replay::Replay::read_env("AI_EXPERIENCE_REPLAY_PATH");
    assert!(!fixture.jobs.is_empty());
    for job in &fixture.jobs {
        let a = fixture.assessment(job);
        assert!(a.required_years.is_none());
        assert!(
            a.dimensions
                .iter()
                .any(|d| d.name == "experience" && d.applicable)
        );
        let scored = fixture.score(job);
        assert!(scored.score.is_finite());
        assert!(
            scored
                .adjustments
                .iter()
                .any(|a| a.code == "EXPERIENCE_NOT_QUANTIFIED")
        );
        assert!(
            !scored
                .assessment
                .dimensions
                .iter()
                .find(|d| d.name == "experience")
                .unwrap()
                .applicable
        );
        println!(
            "offline_replayed job_id={} score={} recommendation={} adjustments={}",
            job.id,
            scored.score,
            scored.recommendation,
            scored.adjustments.len()
        );
    }
}

#[test]
#[ignore = "requires AI_EXPERIENCE_EVIDENCE_REPLAY_PATH; private saved task only, no network/DB/AI"]
fn actual_task_replay_repairs_one_failure_and_preserves_twenty_three_successes() {
    let data: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("AI_EXPERIENCE_EVIDENCE_REPLAY_PATH").unwrap()).unwrap(),
    )
    .unwrap();
    let (mut unchanged, mut repaired) = (0, 0);
    for batch in data {
        let config: crate::model::AiConfig =
            serde_json::from_value(batch["config"].clone()).unwrap();
        let prompt: crate::ai::types::PromptSnapshot =
            serde_json::from_value(batch["prompt"].clone()).unwrap();
        let cache_hash = prompt.cache_hash(&config);
        let replay = crate::ai::audit_replay::Replay::from_value(batch.clone());
        for job in &replay.jobs {
            let scored = replay.score(job);
            let expected = &batch["expected"][&job.id];
            if expected["outcome"] == "success" {
                assert_ne!(
                    cache_hash,
                    expected["cache_ai_hash"].as_str().unwrap(),
                    "pre-release score still matches the current cache identity: {}",
                    job.id
                );
                assert_eq!(
                    scored.score,
                    expected["score"].as_f64().unwrap(),
                    "saved score changed: {}",
                    job.id
                );
                // MySQL normalizes JSON 20.0 to 20. Decode the typed score before comparing.
                let saved: crate::ai::engine::Scored =
                    serde_json::from_value(expected["result"].clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&scored).unwrap(),
                    serde_json::to_value(saved).unwrap(),
                    "saved assessment changed: {}",
                    job.id
                );
                unchanged += 1;
            } else {
                assert_eq!(scored.related_months, 0);
                assert_eq!(scored.dimension_scores[2].earned, 0.);
                assert!(scored.assessment.dimensions[2].applicable);
                assert_eq!(scored.assessment.required_years, Some(1.));
                assert!(
                    scored
                        .adjustments
                        .iter()
                        .any(|a| a.code == "EXPERIENCE_NO_VERIFIABLE_PERIOD")
                );
                println!(
                    "repaired_failed_job score={} recommendation={} verified_months=0",
                    scored.score, scored.recommendation
                );
                repaired += 1;
            }
        }
    }
    assert_eq!((unchanged, repaired), (23, 1));
    println!("actual_task_replay unchanged_successes={unchanged} repaired_failures={repaired}");
}
