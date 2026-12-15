use super::*;
use serde_json::json;
use sqlx::types::Json;
fn record() -> MatchRecord {
    MatchRecord {
        id: "m".into(),
        account_id: "a".into(),
        job_id: "j".into(),
        resume_id: "r".into(),
        resume_hash: "r".into(),
        job_hash: "j".into(),
        rules_hash: Rules::default().cache_hash(),
        ai_hash: "ai".into(),
        score: 90.,
        recommendation: "eligible".into(),
        result: Json(
            json!({"assessment":{"core_skill_coverage":90,"hard_constraints":[],"education_checks":[{"name":"degree","requirement":"required","status":"pass"},{"name":"major","requirement":"none","status":"not_applicable"}]}}),
        ),
        evaluated_at: now(),
        expires_at: now() + chrono::Duration::days(365),
    }
}
#[test]
fn hard_gates_cannot_be_overridden_by_high_score() {
    let r = Rules::default();
    let mut m = record();
    assert!(qualified(&m, &r));
    m.result["assessment"]["education_checks"][1] =
        json!({"name":"major","requirement":"required","status":"fail"});
    assert!(!qualified(&m, &r));
    m.result["assessment"]["education_checks"][1]["status"] = json!("unknown");
    assert!(!qualified(&m, &r));
}
#[test]
fn malformed_or_low_scores_never_qualify() {
    let mut m = record();
    let r = Rules::default();
    m.score = f64::NAN;
    assert!(!qualified(&m, &r));
    m.score = 100.;
    m.result["assessment"]["hard_constraints"] = json!([{"status":"unknown"}]);
    assert!(!qualified(&m, &r));
    m.result["assessment"]["hard_constraints"] = json!([]);
    m.result["assessment"]["core_skill_coverage"] = json!(20);
    assert!(!qualified(&m, &r));
}
#[test]
fn current_identity_and_shortened_validity_are_required() {
    let mut m = record();
    let mut r = Rules::default();
    let time = now();
    m.evaluated_at = time - chrono::Duration::days(100);
    m.expires_at = time + chrono::Duration::days(200);
    let resume = Resume {
        technical_skills: String::new(),
        skill_practices: String::new(),
        id: "r".into(),
        account_id: "a".into(),
        title: "resume".into(),
        content: String::new(),
        content_hash: "r".into(),
        created_at: time,
    };
    let mut job = Job {
        id: "j".into(),
        account_id: "a".into(),
        platform_job_id: "platform".into(),
        recruiter_id: String::new(),
        title: String::new(),
        company: String::new(),
        recruiter: String::new(),
        salary: String::new(),
        location: String::new(),
        url: String::new(),
        description: String::new(),
        content_hash: "j".into(),
        status: "active".into(),
        first_seen_at: time,
        last_seen_at: time,
    };
    assert!(current(&m, &job, &resume, &r, "ai", time));
    r.validity_months = 1;
    assert!(!current(&m, &job, &resume, &r, "ai", time));
    r.validity_months = 12;
    job.content_hash = "new-jd".into();
    assert!(!current(&m, &job, &resume, &r, "ai", time));
    job.content_hash = "j".into();
    assert!(!current(&m, &job, &resume, &r, "new-prompt", time));
    m.evaluated_at = time + chrono::Duration::days(1);
    assert!(!current(&m, &job, &resume, &r, "ai", time));
}
