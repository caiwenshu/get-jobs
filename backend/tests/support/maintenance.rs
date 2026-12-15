//! Exercise the documented optional cleanup against disposable test data only.
pub fn reset_resume_and_jobs() -> &'static str {
    include_str!("../../../doc/reset-resume-and-jobs.md")
        .split_once("```sql\n")
        .expect("documented maintenance SQL")
        .1
        .split_once("\n```")
        .expect("complete maintenance SQL block")
        .0
}
