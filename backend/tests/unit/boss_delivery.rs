use super::*;

fn input() -> JobInput {
    JobInput {
        platform_job_id: "job".into(),
        title: "Rust工程师".into(),
        company: "示例公司".into(),
        salary: "20-30K".into(),
        location: "上海".into(),
        description: "岗位职责：\n负责 Rust 服务开发。\n\n任职要求：\n至少3年经验。".into(),
        ..Default::default()
    }
}

#[test]
fn delivery_ignores_only_layout_whitespace_and_keeps_the_original_job_hash() {
    let expected = input();
    let mut live = expected.clone();
    live.description = "岗位职责：\r\n负责 Rust  服务开发。\n任职要求：\n至少3年经验。".into();
    assert_ne!(expected.content_hash(), live.content_hash());
    assert!(content_changes(&expected, &live).is_empty());
    // Never collapse a meaningful word/number boundary into the same text.
    live.description = expected.description.replace("Rust 服务", "Rust服务");
    assert_eq!(content_changes(&expected, &live), ["description"]);
}

#[test]
fn real_requirements_and_all_scored_identity_fields_still_block_delivery() {
    let expected = input();
    for (field, value) in [
        ("title", "高级Rust工程师"),
        ("company", "其他公司"),
        ("salary", "30-40K"),
        ("location", "北京"),
        (
            "description",
            "岗位职责：负责Rust服务开发；任职要求至少5年。",
        ),
    ] {
        let mut live = expected.clone();
        match field {
            "title" => live.title = value.into(),
            "company" => live.company = value.into(),
            "salary" => live.salary = value.into(),
            "location" => live.location = value.into(),
            _ => live.description = value.into(),
        }
        assert_eq!(content_changes(&expected, &live), [field]);
    }
    let mut live = expected.clone();
    live.description.push_str("\n必须有银行行业经验。");
    assert_eq!(content_changes(&expected, &live), ["description"]);
    live = expected.clone();
    live.description = "至少3年经验。\n岗位职责：负责 Rust 服务开发。\n任职要求：".into();
    assert_eq!(content_changes(&expected, &live), ["description"]);
}

#[test]
fn recipient_identity_is_exact_and_status_words_are_never_removed_in_rust() {
    let mut expected = input();
    expected.recruiter = "谷女士".into();
    assert!(recipient_changes(&expected, &expected).is_empty());
    let mut live = expected.clone();
    for name in ["其他女士", "谷女士 刚刚活跃", ""] {
        live.recruiter = name.into();
        assert_eq!(recipient_changes(&expected, &live), ["recruiter"]);
    }
    live = expected.clone();
    live.company = "其他公司".into();
    assert_eq!(recipient_changes(&expected, &live), ["company"]);
    expected.recruiter_id = "private-before".into();
    live = expected.clone();
    live.recruiter_id.clear();
    assert_eq!(recipient_changes(&expected, &live), ["recruiter_id"]);
    live.recruiter_id = "private-after".into();
    assert_eq!(recipient_changes(&expected, &live), ["recruiter_id"]);
}

#[test]
fn mismatch_audit_explains_the_names_without_exposing_stable_ids() {
    let mut expected = input();
    expected.recruiter = "谷女士".into();
    expected.recruiter_id = "private-before".into();
    let mut live = expected.clone();
    live.recruiter = "谷女士 刚刚活跃".into();
    live.recruiter_id = "private-after".into();
    let differences = recipient_changes(&expected, &live);
    let audit = recipient_mismatch_detail(&expected, &live, &differences);
    assert_eq!(audit["phase"], "preflight");
    assert_eq!(
        audit["changed_fields"],
        json!(["recruiter", "recruiter_id"])
    );
    assert_eq!(audit["expected"]["recruiter"], "谷女士");
    assert_eq!(audit["actual"]["recruiter"], "谷女士 刚刚活跃");
    assert!(audit["message"].as_str().unwrap().contains("尚未点击沟通"));
    let serialized = audit.to_string();
    assert!(!serialized.contains("private-before") && !serialized.contains("private-after"));
}
