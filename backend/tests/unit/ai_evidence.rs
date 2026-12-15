use super::*;
use crate::{
    model::*,
    service::{ai, resume_profile::Fact, scoring},
};

fn job(text: &str) -> Job {
    serde_json::from_value(json!({"id":"job","account_id":"account","platform":"boss","platform_job_id":"boss-job","title":"工程师","company":"示例公司","recruiter":"","recruiter_id":"","salary":"20-30K","location":"上海","description":text,"url":"https://www.zhipin.com/job_detail/boss-job.html","content_hash":"hash","status":"active","first_seen_at":now(),"last_seen_at":now()})).unwrap()
}
fn profile() -> Profile {
    Profile {
        facts: vec![Fact {
            kind: "skill".into(),
            keywords: vec!["Rust".into()],
            evidence: "负责Rust接口开发。".into(),
        }],
    }
}
fn answer() -> Value {
    json!({"job_id":"job","dimensions":scoring::DIMENSIONS.iter().map(|name|json!({"name":name,"applicable":matches!(*name,"skills"|"responsibilities"),"rating":if matches!(*name,"skills"|"responsibilities"){4}else{0},"reason":"明确原文依据","jd_evidence_id":if matches!(*name,"skills"|"responsibilities"){json!(0)}else{Value::Null},"resume_evidence_id":if matches!(*name,"skills"|"responsibilities"){json!(0)}else{Value::Null}})).collect::<Vec<_>>(),"required_years":null,"relevant_periods":[],"hard_constraints":[],"education_checks":[{"name":"degree","requirement":"none","status":"not_applicable","candidate":null,"reason":"JD未要求","jd_evidence_id":null,"resume_evidence_id":null},{"name":"major","requirement":"none","status":"not_applicable","candidate":null,"reason":"JD未要求","jd_evidence_id":null,"resume_evidence_id":null}],"core_skills":[{"name":"Rust","status":"matched","reason":"简历明确说明Rust开发","jd_evidence_id":0,"resume_evidence_id":0}],"gaps":[],"greeting":"您好，希望了解Rust岗位。"})
}

#[test]
fn known_null_annotation_does_not_change_assessment_or_mutate_the_reply() {
    let job = job("负责Rust开发及维护；有接口开发经验。");
    let profile = profile();
    let allowed = std::slice::from_ref(&job.id);
    let clean = json!({"results":[answer()]});
    let baseline = ai::grounded_result_for(&clean, &job, allowed, &profile).unwrap();
    let mut with_note = clean.clone();
    with_note["results"][0]["education_checks_note"] = Value::Null;
    let original = with_note.clone();
    let actual = ai::grounded_result_for(&with_note, &job, allowed, &profile).unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(baseline).unwrap()
    );
    assert_eq!(with_note, original, "原始响应必须保留空说明以供审计");
}

#[test]
fn empty_annotation_exception_cannot_hide_unknown_fields_missing_data_or_bad_evidence() {
    let job = job("负责Rust开发及维护；有接口开发经验。");
    let profile = profile();
    for variant in 0..7 {
        let mut result = answer();
        result["education_checks_note"] = Value::Null;
        match variant {
            0 => result["education_checks_note"] = json!("非空说明不可直接忽略"),
            1 => result["unexpected_score"] = Value::Null,
            2 => result["dimensions"][0]["education_checks_note"] = Value::Null,
            3 => {
                result.as_object_mut().unwrap().remove("education_checks");
            }
            4 => result["core_skills"][0]["resume_evidence_id"] = json!(999),
            5 => result["dimensions"][0]["rating"] = json!("high"),
            _ => result["education_checks_note"] = json!({"pass":true}),
        }
        assert!(
            ai::grounded_result_for(
                &json!({"results":[result]}),
                &job,
                std::slice::from_ref(&job.id),
                &profile
            )
            .is_err(),
            "case {variant}"
        );
    }
}

#[test]
fn indexed_quotes_are_bound_to_current_job_and_still_checked_by_scorer() {
    let job = job("负责Rust开发及维护；有接口开发经验。");
    let payload = items(std::slice::from_ref(&job)).unwrap();
    assert!(payload[0].get("description").is_none());
    assert_eq!(
        payload[0]["description_segments"][0]["text"],
        "负责Rust开发及维护；"
    );
    let result = resolve(answer(), &profile(), &job).unwrap();
    assert_eq!(
        result["dimensions"][0]["jd_evidence"],
        "负责Rust开发及维护；"
    );
    assert!(result["dimensions"][0].get("jd_evidence_id").is_none());
    assert_eq!(
        result["core_skills"][0]["jd_evidence"],
        "负责Rust开发及维护；"
    );
    assert_eq!(
        result["core_skills"][0]["resume_evidence"],
        "负责Rust接口开发。"
    );
    let value = json!({"results":[answer()]});
    let a =
        ai::grounded_result_for(&value, &job, std::slice::from_ref(&job.id), &profile()).unwrap();
    scoring::score(
        a,
        &Rules::default(),
        "负责Rust接口开发。",
        &job.description,
        now().date(),
    )
    .unwrap();
    // Same numeric id is always scoped to the supplied job, never another job's text.
    let second = job_with_text("独立职位要求MySQL；");
    let resolved = resolve(answer(), &profile(), &second).unwrap();
    assert_eq!(
        resolved["dimensions"][0]["jd_evidence"],
        "独立职位要求MySQL；"
    );
}
fn job_with_text(text: &str) -> Job {
    job(text)
}

#[test]
fn invalid_or_ambiguous_references_and_rewritten_literal_quotes_remain_rejected() {
    let job = job("负责Rust开发。");
    for index in [json!(99), json!(-1), json!("0"), json!(0.5)] {
        let mut result = answer();
        result["dimensions"][0]["jd_evidence_id"] = index;
        assert!(resolve(result, &profile(), &job).is_err());
    }
    let mut result = answer();
    result["dimensions"][0]["jd_evidence"] = json!("改写的JD");
    assert!(resolve(result, &profile(), &job).is_err());
    for index in [json!(99), json!(-1), json!("0"), json!(0.5)] {
        let mut result = answer();
        result["core_skills"][0]["resume_evidence_id"] = index;
        assert!(resolve(result, &profile(), &job).is_err());
    }
    let mut result = answer();
    result["core_skills"][0]["jd_evidence"] = json!("同时给编号与文本");
    assert!(resolve(result, &profile(), &job).is_err());
    let mut result = resolve(answer(), &profile(), &job).unwrap();
    result["dimensions"][0]["jd_evidence"] = json!("改写的JD");
    let a: scoring::Assessment = serde_json::from_value(result).unwrap();
    assert!(
        scoring::score(
            a,
            &Rules::default(),
            "负责Rust接口开发。",
            &job.description,
            now().date()
        )
        .is_err()
    );
}

#[test]
fn editable_rules_cannot_remove_the_fixed_output_contract() {
    let system = system("仅调整职责判断，优先真实的个人工作经历。");
    assert!(system.contains("优先真实的个人工作经历"));
    for field in [
        "dimensions",
        "required_years",
        "hard_constraints",
        "relevant_periods",
        "jd_evidence_id",
        "resume_evidence_id",
        "0到4",
        "education_checks",
        "core_skills",
        "core-skills-v1",
        "机械等相关领域",
    ] {
        assert!(system.contains(field));
    }
}

#[test]
fn percentages_without_skill_details_cannot_be_scored() {
    let job = job("负责Rust开发。");
    let mut result = answer();
    result.as_object_mut().unwrap().remove("core_skills");
    result["core_skill_coverage"] = json!(100);
    assert!(resolve(result, &profile(), &job).is_err());
}

#[test]
fn education_checks_bind_education_evidence_and_reject_project_substitutes() {
    let job = job("本科及以上学历，机械等相关领域专业背景。");
    let quote = "中南林业科技大学 本科 信息与计算科学 2005-2009";
    let mut facts = Profile {
        facts: vec![Fact {
            kind: "education".into(),
            keywords: vec![],
            evidence: quote.into(),
        }],
    };
    let mut result = answer();
    result["education_checks"][1] = json!({"name":"major","requirement":"required","status":"fail","candidate":"信息与计算科学","reason":"没有机械专业背景","jd_evidence_id":0,"resume_evidence_id":0});
    result["dimensions"][1]["rating"] = json!(0);
    let resolved = resolve(result.clone(), &facts, &job).unwrap();
    assert_eq!(resolved["education_checks"][1]["resume_evidence"], quote);
    facts.facts[0].kind = "project".into();
    assert!(resolve(result.clone(), &facts, &job).is_err());
    facts.facts[0].kind = "education".into();
    result["education_checks"][1]["resume_evidence_id"] = json!(99);
    assert!(resolve(result, &facts, &job).is_err());
}

#[test]
fn academic_records_are_not_work_period_or_industry_evidence() {
    let job = job("要求机械行业经验。Rust。");
    let facts = Profile {
        facts: vec![Fact {
            kind: "education".into(),
            keywords: vec![],
            evidence: "林业大学 本科 信息与计算科学 2005-09至2009-06".into(),
        }],
    };
    let mut periods = answer();
    periods["dimensions"][1]["rating"] = json!(0);
    periods["relevant_periods"] =
        json!([{"start":"2005-09","end":"2009-06","resume_evidence_id":0}]);
    assert!(resolve(periods, &facts, &job).is_err());
    let mut industry = answer();
    industry["dimensions"][1]["rating"] = json!(0);
    industry["dimensions"][3] = json!({"name":"industry","applicable":true,"rating":4,"reason":"学校名不应证明行业经验","jd_evidence_id":0,"resume_evidence_id":0});
    assert!(resolve(industry, &facts, &job).is_err());
}
