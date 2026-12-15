use super::*;
#[test]
fn extra_or_duplicate_job_is_rejected() {
    let allowed = vec!["a".to_string()];
    assert!(result_for(&json!({"results":[{"job_id":"b"}]}), "a", &allowed).is_err());
    assert!(
        result_for(
            &json!({"results":[{"job_id":"a"},{"job_id":"a"}]}),
            "a",
            &allowed
        )
        .is_err()
    );
}

#[test]
fn usage_is_only_available_when_reported_by_the_provider() {
    assert!(usage(&json!({})).is_none());
    assert!(usage(&json!({"usage":{"prompt_tokens":123}})).is_none());
    let reported=usage(&json!({"usage":{"prompt_tokens":123,"completion_tokens":45,"prompt_tokens_details":{"cached_tokens":100}}})).unwrap();
    assert_eq!(reported.input_tokens, 123);
    assert_eq!(reported.output_tokens, 45);
    assert_eq!(reported.cached_input_tokens, Some(100));
    let mut totals = UsageTotals::default();
    totals.include(None);
    totals.include(Some(&reported));
    assert_eq!(totals.requests_with_usage, 1);
    assert_eq!(totals.input_tokens, 123);
}

#[test]
fn blank_and_truncated_model_content_are_not_valid_answers() {
    for (text, finish, expected) in [
        ("{}", Some("length"), "AI_OUTPUT_TRUNCATED"),
        ("   ", Some("stop"), "AI_EMPTY_CONTENT"),
        ("", Some("content_filter"), "AI_OUTPUT_FILTERED"),
    ] {
        let reply = Reply {
            request_id: "test".into(),
            text: text.into(),
            usage: None,
            finish_reason: finish.map(str::to_string),
        };
        let error = reply.validate_output().unwrap_err();
        assert_eq!(
            error.downcast_ref::<DependencyError>().unwrap().code,
            expected
        );
    }
    assert!(
        Reply {
            request_id: "test".into(),
            text: "{}".into(),
            usage: None,
            finish_reason: None
        }
        .validate_output()
        .is_ok()
    );
}

#[test]
#[ignore = "requires explicit local AI_EMPTY_ANNOTATION_REPLAY_PATH; offline raw audit replay only"]
fn saved_empty_annotation_batch_replays_without_changing_successful_scores() {
    let data: Value = serde_json::from_slice(
        &std::fs::read(
            std::env::var("AI_EMPTY_ANNOTATION_REPLAY_PATH").expect("explicit minimal fixture"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut preserved = 0;
    let mut repaired = 0;
    for batch in data.as_array().unwrap() {
        let replay = crate::ai::audit_replay::Replay::from_value(batch.clone());
        for job in &replay.jobs {
            let scored = replay.score(job);
            if let Some(expected) = batch["expected"].get(&job.id) {
                let expected: crate::ai::engine::Scored =
                    serde_json::from_value(expected.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&scored).unwrap(),
                    serde_json::to_value(expected).unwrap(),
                    "existing result changed for {}",
                    job.id
                );
                preserved += 1;
            } else {
                assert_ne!(scored.recommendation, "eligible_preview");
                assert!(
                    batch["reply"]["results"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|r| r["job_id"] == job.id)
                        .unwrap()
                        .get("education_checks_note")
                        == Some(&Value::Null)
                );
                println!(
                    "repaired_score={} recommendation={}",
                    scored.score, scored.recommendation
                );
                repaired += 1;
            }
        }
    }
    assert_eq!((preserved, repaired), (21, 1));
    println!("offline_replay_ok preserved={preserved} repaired={repaired}");
}

#[tokio::test]
#[ignore = "requires AI_MATCH_ACCOUNT_ID, AI_MATCH_TASK_ID and AI_MATCH_JOB_IDS; one real batch of <=3 saved jobs, read-only database, no platform actions"]
async fn saved_failed_jobs_match_without_writing_results() {
    use crate::model::{Resume, Task};
    let account = std::env::var("AI_MATCH_ACCOUNT_ID").expect("provide account id");
    let task_id = std::env::var("AI_MATCH_TASK_ID").expect("provide task id");
    let ids = std::env::var("AI_MATCH_JOB_IDS").expect("provide comma separated job ids");
    let ids: Vec<_> = ids.split(',').filter(|s| !s.is_empty()).collect();
    assert!(!ids.is_empty() && ids.len() <= 3);
    dotenvy::from_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env")).ok();
    let pool = crate::db::DbPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let task:Task=sqlx::query_as("SELECT id,account_id,kind,state,details,created_at,updated_at FROM tasks WHERE id=? AND account_id=?").bind(task_id).bind(&account).fetch_one(&pool).await.unwrap();
    let config: AiConfig = serde_json::from_value(task.details["snapshot"]["ai"].clone()).unwrap();
    assert_eq!(
        reqwest::Url::parse(&config.base_url).unwrap().host_str(),
        Some("api.deepseek.com")
    );
    let rules: crate::model::Rules =
        serde_json::from_value(task.details["snapshot"]["rules"].clone()).unwrap();
    let resume: Resume = sqlx::query_as("SELECT * FROM resumes WHERE id=? AND account_id=?")
        .bind(task.details["snapshot"]["resume_id"].as_str().unwrap())
        .bind(&account)
        .fetch_one(&pool)
        .await
        .unwrap();
    let data:sqlx::types::Json<Value>=sqlx::query_scalar("SELECT data FROM resume_profiles WHERE account_id=? AND resume_id=? ORDER BY created_at DESC LIMIT 1").bind(&account).bind(&resume.id).fetch_one(&pool).await.unwrap();
    let profile: Profile = serde_json::from_value(data.0).unwrap();
    profile.validate(&resume.content).unwrap();
    let mut jobs = Vec::new();
    for id in ids {
        jobs.push(
            sqlx::query_as::<_, Job>("SELECT * FROM jobs WHERE account_id=? AND id=?")
                .bind(&account)
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap(),
        );
    }
    pool.close().await;
    let started = std::time::Instant::now();
    let reply = assess(&config, &crate::ai_keys::Store::new(crate::db::connect(&crate::config::Settings::from_env().unwrap()).await.unwrap()).read(&config).await.unwrap(), &profile, &jobs)
        .await
        .unwrap_or_else(|e| panic!("matching request failed: {e}"));
    let allowed: Vec<_> = jobs.iter().map(|j| j.id.clone()).collect();
    for job in &jobs {
        let a = grounded_result_for(&reply.value, job, &allowed, &profile)
            .unwrap_or_else(|e| panic!("job {} invalid response: {e:#}", job.id));
        super::super::engine::score(
            a,
            &rules,
            &resume.content,
            &job.description,
            chrono::Utc::now().date_naive(),
        )
        .unwrap_or_else(|e| panic!("job {} did not validate: {e:#}", job.id));
    }
    println!(
        "real_matching_ok jobs={} requests=1 input_tokens={:?} output_tokens={:?} elapsed_ms={}",
        jobs.len(),
        reply.usage.as_ref().map(|u| u.input_tokens),
        reply.usage.as_ref().map(|u| u.output_tokens),
        started.elapsed().as_millis()
    );
}
