use super::*;
use crate::model::id;
#[test]
fn blacklist_is_case_insensitive_but_job_id_is_exact() {
    let j = JobInput {
        title: "Senior RUST".into(),
        platform_job_id: "abc".into(),
        ..Default::default()
    };
    let mut b = Blacklist {
        id: id(),
        account_id: id(),
        kind: "job".into(),
        value: "rust".into(),
        reason: String::new(),
    };
    assert!(blocked(&j, &[b.clone()]).is_some());
    b.kind = "job_id".into();
    b.value = "ab".into();
    assert!(blocked(&j, &[b]).is_none());
}
