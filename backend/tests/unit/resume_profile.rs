use super::*;

fn preview_fixture() -> (Resume, ResumeProfileRecord) {
    let resume = Resume {
        id: "resume-preview".into(),
        account_id: "account-preview".into(),
        title: "示例简历".into(),
        content: "2020-01至今负责Rust和MySQL服务。".into(),
        content_hash: hash("preview-body"),
        technical_skills: String::new(),
        skill_practices: String::new(),
        created_at: now(),
    };
    let record = ResumeProfileRecord {
        id: "profile-preview".into(),
        account_id: resume.account_id.clone(),
        resume_id: resume.id.clone(),
        resume_hash: resume.content_hash.clone(),
        extractor_hash: extractor_hash(&AiConfig::default()),
        data: Json(
            json!({"facts":[{"kind":"skill","keywords":["Rust","MySQL"],"evidence":resume.content}]}),
        ),
        source_chars: 28,
        profile_chars: 90,
        input_tokens: None,
        output_tokens: Some(12),
        created_at: now(),
    };
    (resume, record)
}

#[test]
fn profile_preview_preserves_facts_and_labels_current_and_historical_separately() {
    let (resume, record) = preview_fixture();
    let current = preview_record(record.clone(), &resume, true);
    assert_eq!(current["state"], "ready");
    assert_eq!(current["profile"]["facts"], record.data.0["facts"]);
    assert!(current["profile"]["input_tokens"].is_null());
    assert_eq!(current["resume_id"], resume.id);
    let historical = preview_record(record, &resume, false);
    assert_eq!(historical["state"], "historical");
    assert_eq!(historical["profile"]["facts"], current["profile"]["facts"]);
    assert!(
        historical["reason"]
            .as_str()
            .unwrap()
            .contains("当前AI配置已变化")
    );
}

#[test]
fn profile_preview_rejects_other_accounts_versions_and_invalid_source_evidence() {
    let (resume, record) = preview_fixture();
    for field in ["account_id", "resume_id", "resume_hash", "evidence"] {
        let mut wrong = record.clone();
        match field {
            "account_id" => wrong.account_id = "another-account".into(),
            "resume_id" => wrong.resume_id = "another-resume".into(),
            "resume_hash" => wrong.resume_hash = "another-hash".into(),
            _ => wrong.data.0["facts"][0]["evidence"] = json!("不存在的Java经历"),
        }
        let view = preview_record(wrong, &resume, true);
        assert_eq!(view["state"], "invalid");
        assert!(view["profile"].is_null());
    }
}

#[test]
fn education_after_project_heading_is_reclassified_without_changing_the_original_quote() {
    let academic = "中南林业科技大学 本科 信息与计算科学 2005-2009";
    let source = format!("项目经历\n{academic}\n负责Rust服务开发。");
    let segments = source_segments(&source).unwrap();
    let reply = ai::Reply { request_id: "education-test".into(), text: json!({"facts":[{"kind":"project","keywords":["本科","信息与计算科学"],"evidence_id":1},{"kind":"skill","keywords":["Rust"],"evidence_id":2}]}).to_string(), usage: None, finish_reason: None };
    let resolved = resolve_reply(&reply, &segments, &source).unwrap();
    assert_eq!(resolved.education_repairs, 1);
    assert_eq!(resolved.profile.facts[0].kind, "education");
    assert_eq!(resolved.profile.facts[0].evidence, academic);
    assert_eq!(resolved.profile.facts[1].kind, "skill");
    // The old misclassified cache must not be accepted just because its quotation exists.
    assert!(
        Profile {
            facts: vec![fact("project", "信息与计算科学", academic)]
        }
        .validate(&source)
        .is_err()
    );
}
#[test]
fn omitted_explicit_education_is_preserved_but_client_university_projects_are_not_relabelled() {
    let academic = "中南林业科技大学 本科 信息与计算科学 2005-2009";
    let source = format!("负责Rust服务开发。\n{academic}");
    let mut profile = Profile {
        facts: vec![fact("skill", "Rust", "负责Rust服务开发。")],
    };
    assert!(profile.validate(&source).is_err());
    assert_eq!(profile.repair_education(&source).unwrap(), 1);
    profile.validate(&source).unwrap();
    assert!(
        profile
            .facts
            .iter()
            .any(|f| f.kind == "education" && f.evidence == academic)
    );
    let client = "负责中南林业科技大学本科招生系统开发。";
    let mut project = Profile {
        facts: vec![fact("project", "开发", client)],
    };
    assert_eq!(project.repair_education(client).unwrap(), 0);
    project.validate(client).unwrap();
    assert_eq!(project.facts[0].kind, "project");
}

fn fact(kind: &str, keyword: &str, evidence: &str) -> Fact {
    Fact {
        kind: kind.into(),
        keywords: vec![keyword.into()],
        evidence: evidence.into(),
    }
}
#[test]
fn rejects_invented_facts_keywords_duplicates_and_oversized_quotes() {
    let source = "2020-01至今负责Rust服务开发，熟悉MySQL；本科计算机专业。";
    let good = Profile {
        facts: vec![fact("experience", "Rust", "2020-01至今负责Rust服务开发")],
    };
    good.validate(source).unwrap();
    for profile in [
        Profile { facts: vec![] },
        Profile {
            facts: vec![fact("skill", "Java", "熟悉Java")],
        },
        Profile {
            facts: vec![fact("skill", "Java", "负责Rust服务开发")],
        },
        Profile {
            facts: vec![fact("gender", "Rust", "负责Rust服务开发")],
        },
        Profile {
            facts: vec![good.facts[0].clone(), good.facts[0].clone()],
        },
        Profile {
            facts: vec![fact("skill", "Rust", &"Rust".repeat(100))],
        },
    ] {
        assert!(profile.validate(source).is_err());
    }
}
#[test]
fn wire_reuses_original_evidence_and_preserves_work_dates() {
    let source = "2020-01至今负责Rust和MySQL服务。";
    let profile = Profile {
        facts: vec![
            fact("skill", "Rust", source),
            fact("experience", "MySQL", source),
        ],
    };
    profile.validate(source).unwrap();
    let value = profile.wire();
    assert_eq!(value["evidence"].as_array().unwrap().len(), 1);
    assert_eq!(value["evidence"][0], source);
    assert_eq!(value["facts"][0][2], 0);
    assert_eq!(value["facts"][1][2], 0);
    assert_eq!(value["facts"][1][0], "experience");
}
#[test]
fn extractor_identity_tracks_model_but_not_matching_batch_or_weight_changes() {
    let config = AiConfig {
        model: "test-model".into(),
        ..Default::default()
    };
    let mut changed = config.clone();
    changed.batch_size = 10;
    changed.timeout_seconds = 30;
    changed.api_key_env = "ROTATED_KEY".into();
    assert_eq!(extractor_hash(&config), extractor_hash(&changed));
    changed.model = "other-model".into();
    assert_ne!(extractor_hash(&config), extractor_hash(&changed));
}
#[test]
fn long_repeated_background_is_not_included_in_matching_wire() {
    let source = format!(
        "{}\n熟悉Rust和MySQL，负责接口及自动化测试。",
        "无关的个人自我介绍。".repeat(500)
    );
    let profile = Profile {
        facts: vec![
            fact("skill", "Rust", "熟悉Rust和MySQL，负责接口及自动化测试。"),
            fact(
                "project",
                "MySQL",
                "熟悉Rust和MySQL，负责接口及自动化测试。",
            ),
        ],
    };
    profile.validate(&source).unwrap();
    let wire = profile.wire().to_string();
    assert!(wire.chars().count() < source.chars().count() / 10);
    assert!(!wire.contains("个人自我介绍"));
}
#[test]
fn similar_ascii_skill_names_must_not_create_invented_keywords() {
    assert!(!keyword_in_quote("熟悉JavaScript和Google云", "Java"));
    assert!(!keyword_in_quote("熟悉JavaScript和Google云", "Go"));
    assert!(!keyword_in_quote("使用C++开发", "C"));
    assert!(keyword_in_quote("using Rust and MySQL", "Rust"));
    assert!(keyword_in_quote("使用C++17开发", "C++"));
}

#[test]
fn numbered_segments_bind_exact_original_text_without_ai_quotations() {
    let source = "姓名：示例\n2020-01至今\n负责Rust服务开发，熟悉MySQL。\n";
    let segments = source_segments(source).unwrap();
    assert_eq!(segments.len(), 3);
    let draft: DraftProfile = serde_json::from_value(
        json!({"facts":[{"kind":"skill","keywords":["Rust","MySQL"],"evidence_id":2}]}),
    )
    .unwrap();
    let profile = draft.resolve(&segments).unwrap().profile;
    profile.validate(source).unwrap();
    assert_eq!(profile.facts[0].evidence, "负责Rust服务开发，熟悉MySQL。");
    assert!(!profile.wire().to_string().contains("姓名"));
    let invented: DraftProfile = serde_json::from_value(
        json!({"facts":[{"kind":"skill","keywords":["Java"],"evidence_id":2}]}),
    )
    .unwrap();
    let resolved = invented.resolve(&segments).unwrap();
    resolved.profile.validate(source).unwrap();
    assert!(resolved.profile.facts[0].keywords.is_empty());
    assert_eq!(resolved.keyword_issues[0].reason, "not_in_evidence");
    assert_eq!(
        resolved.profile.facts[0].evidence,
        profile.facts[0].evidence
    );
    let invalid: DraftProfile = serde_json::from_value(
        json!({"facts":[{"kind":"skill","keywords":["Rust"],"evidence_id":99}]}),
    )
    .unwrap();
    assert!(
        invalid
            .resolve(&segments)
            .unwrap_err()
            .to_string()
            .contains("第1条引用了不存在")
    );
    assert!(serde_json::from_value::<DraftProfile>(json!({"facts":[{"kind":"skill","keywords":["Rust"],"evidence_id":2,"evidence":"改写证据"}]})).is_err());
}

#[test]
fn ungrounded_keyword_annotations_never_enter_matching_but_all_evidence_is_retained() {
    let source = "2020-01至今负责Rust服务开发。\n使用JavaScript完成界面。\n负责数据库优化与测试。";
    let segments = source_segments(source).unwrap();
    let reply = ai::Reply {
        request_id: "test".into(),
        text: json!({"facts":[
            {"kind":"experience","keywords":["Rust","微服务架构","rust",""],"evidence_id":0},
            {"kind":"skill","keywords":["Java","Go"],"evidence_id":1},
            {"kind":"project","evidence_id":2}
        ]})
        .to_string(),
        usage: None,
        finish_reason: Some("stop".into()),
    };
    let resolved = resolve_reply(&reply, &segments, source).unwrap();
    assert_eq!(resolved.profile.facts.len(), 3);
    assert_eq!(resolved.profile.facts[0].keywords, vec!["Rust"]);
    assert!(resolved.profile.facts[1].keywords.is_empty());
    assert!(resolved.profile.facts[2].keywords.is_empty());
    assert_eq!(resolved.keyword_issues.len(), 5);
    assert_eq!(resolved.keyword_issues[3].fact, 2);
    assert_eq!(resolved.keyword_issues[3].keyword, 1);
    assert_eq!(resolved.keyword_issues[3].evidence_id, 1);
    let diagnostics = serde_json::to_string(&resolved.keyword_issues).unwrap();
    for private in ["微服务架构", "Rust", "Java", "数据库"] {
        assert!(!diagnostics.contains(private));
    }
    let wire = resolved.profile.wire();
    assert_eq!(wire["evidence"].as_array().unwrap().len(), 3);
    assert_eq!(wire["evidence"][0], segments[0].text);
    assert_eq!(wire["evidence"][1], segments[1].text);
    assert_eq!(wire["evidence"][2], segments[2].text);
    assert!(!wire.to_string().contains("微服务架构"));
}

#[test]
fn keyword_cleanup_does_not_relax_evidence_type_duplicate_or_size_checks() {
    let source = "负责Rust服务开发。";
    let segments = source_segments(source).unwrap();
    for facts in [
        json!([{"kind":"skill","keywords":[],"evidence_id":9999}]),
        json!([{"kind":"gender","keywords":[],"evidence_id":0}]),
        json!([{"kind":"skill","keywords":vec!["Rust";13],"evidence_id":0}]),
        json!([{"kind":"skill","keywords":["Go"],"evidence_id":0},{"kind":"skill","keywords":["Java"],"evidence_id":0}]),
    ] {
        let reply = ai::Reply {
            request_id: "test".into(),
            text: json!({"facts":facts}).to_string(),
            usage: None,
            finish_reason: None,
        };
        assert!(resolve_reply(&reply, &segments, source).is_err());
    }
    // Stored profiles and arbitrary callers never get automatic cleanup of invented keywords.
    Profile {
        facts: vec![fact("skill", "Java", source)],
    }
    .validate(source)
    .unwrap_err();
}

#[test]
fn oversized_annotations_are_excluded_and_empty_keywords_still_have_literal_dates() {
    let source = "2020-01至今负责服务开发。";
    let segments = source_segments(source).unwrap();
    let draft: DraftProfile = serde_json::from_value(
        json!({"facts":[{"kind":"experience","keywords":["秘".repeat(81)],"evidence_id":0}]}),
    )
    .unwrap();
    let resolved = draft.resolve(&segments).unwrap();
    resolved.profile.validate(source).unwrap();
    assert_eq!(resolved.keyword_issues[0].reason, "too_long");
    assert_eq!(resolved.profile.wire()["facts"][0][1], json!([]));
    assert_eq!(resolved.profile.wire()["evidence"][0], source);
}

#[test]
fn long_unicode_lines_split_into_bounded_original_segments() {
    let source = format!("{}Rust中文技能\n学历：本科", "负责后端开发。".repeat(120));
    let segments = source_segments(&source).unwrap();
    for (id, segment) in segments.iter().enumerate() {
        assert_eq!(segment.id, id);
        assert!(segment.text.chars().count() <= 300);
        assert!(source.contains(&segment.text));
    }
    assert!(segments.iter().any(|s| s.text.contains("Rust中文技能")));
    assert!(source_segments("\n  \r\n").is_err());
}

#[test]
fn sentence_segments_do_not_attach_unrelated_footer_to_a_professional_quote() {
    let source = "具备Rust服务开发经验，负责数据库访问。以上内容为无关的自我介绍。";
    let segments = source_segments(source).unwrap();
    let selected = segments.iter().find(|s| s.text.contains("Rust")).unwrap();
    assert_eq!(selected.text, "具备Rust服务开发经验，负责数据库访问。");
    assert!(!selected.text.contains("自我介绍"));
}

#[test]
fn invalid_evidence_diagnostics_identify_reason_without_leaking_the_quote() {
    for (quote, expected) in [("", "证据为空"), ("不存在的敏感引文", "证据不在原文中")]
    {
        let profile = Profile {
            facts: vec![fact("skill", "Rust", quote)],
        };
        let message = profile.validate("负责Rust开发").unwrap_err().to_string();
        assert!(message.contains("第1条"));
        assert!(message.contains(expected));
        assert!(!message.contains("敏感引文"));
    }
    let long = "Rust".repeat(100);
    assert!(
        Profile {
            facts: vec![fact("skill", "Rust", &long)]
        }
        .validate(&long)
        .unwrap_err()
        .to_string()
        .contains("超过360字")
    );
}

#[tokio::test]
#[ignore = "requires AI_PROFILE_ACCOUNT_ID and AI_PROFILE_TASK_ID; sends the saved resume to its configured DeepSeek provider, at most two extraction calls, no jobs or database writes"]
async fn saved_resume_extraction_without_job_scoring_or_writes() {
    let account = std::env::var("AI_PROFILE_ACCOUNT_ID").expect("provide account id");
    let task_id = std::env::var("AI_PROFILE_TASK_ID").expect("provide task id");
    dotenvy::from_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env")).ok();
    let client = reqwest::Client::new();
    let tasks: Value = client
        .get("http://127.0.0.1:8080/api/tasks")
        .query(&[("account_id", &account)])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let task = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task_id)
        .expect("task not found");
    let config: AiConfig =
        serde_json::from_value(task["details"]["snapshot"]["ai"].clone()).unwrap();
    assert_eq!(
        reqwest::Url::parse(&config.base_url).unwrap().host_str(),
        Some("api.deepseek.com")
    );
    let resumes: Vec<Resume> = client
        .get("http://127.0.0.1:8080/api/resumes")
        .query(&[("account_id", &account)])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let resume = resumes.first().expect("resume not found");
    assert_eq!(resume.account_id, account);
    let segments = source_segments(&resume.content).unwrap();
    let mut feedback: Option<String> = None;
    let mut usage = ai::UsageTotals::default();
    let started = std::time::Instant::now();
    for attempt in 1..=2 {
        let reply = ai::request_measured(&config, &crate::ai_keys::Store::new(crate::db::connect(&crate::config::Settings::from_env().unwrap()).await.unwrap()).read(&config).await.unwrap(), EXTRACTOR_PROMPT, None,
            json!({"purpose":"extract_resume_profile","resume_segments":segments,"validation_feedback":feedback})).await.unwrap_or_else(|error| panic!("resume extraction HTTP failed: {error}"));
        usage.include(reply.usage.as_ref());
        match resolve_reply(&reply, &segments, &resume.content) {
            Ok(resolved) => {
                println!(
                    "resume_extraction_ok requests={attempt} facts={} retained_keywords={} excluded_keywords={} input_tokens={} output_tokens={} elapsed_ms={}",
                    resolved.profile.facts.len(),
                    resolved
                        .profile
                        .facts
                        .iter()
                        .map(|f| f.keywords.len())
                        .sum::<usize>(),
                    resolved.keyword_issues.len(),
                    usage.input_tokens,
                    usage.output_tokens,
                    started.elapsed().as_millis()
                );
                return;
            }
            Err(error) => {
                assert!(
                    attempt < 2,
                    "resume extraction still invalid after two responses: {error}"
                );
                feedback = Some(error.to_string());
            }
        }
    }
    unreachable!()
}
