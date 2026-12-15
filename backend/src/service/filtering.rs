use crate::model::{Blacklist, JobInput};
pub fn blocked(job: &JobInput, items: &[Blacklist]) -> Option<String> {
    for b in items {
        let target = match b.kind.as_str() {
            "company" => &job.company,
            "job" => &job.title,
            "recruiter" => &job.recruiter,
            "job_id" => &job.platform_job_id,
            _ => continue,
        };
        let matched = if b.kind == "job_id" {
            target == &b.value
        } else {
            target.to_lowercase().contains(&b.value.to_lowercase())
        };
        if matched {
            return Some(format!("{}: {}", b.kind, b.value));
        }
    }
    None
}
#[cfg(test)]
#[path = "../../tests/unit/filtering.rs"]
mod tests;
