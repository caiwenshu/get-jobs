//! Explicit local fixture only; no network, database connections, credentials or writes.
use crate::{
    ai::{
        client,
        engine::{self, Assessment, Scored},
        resume_profile::{Fact, Profile},
    },
    model::{Job, Resume, Rules},
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;

pub struct Replay {
    pub resume: Resume,
    pub rules: Rules,
    pub jobs: Vec<Job>,
    profile: Profile,
    reply: Value,
    allowed: Vec<String>,
    as_of: NaiveDate,
}
impl Replay {
    pub fn read_env(variable: &str) -> Self {
        Self::from_value(
            serde_json::from_slice(
                &std::fs::read(
                    std::env::var(variable).expect("explicit local minimal audit fixture"),
                )
                .unwrap(),
            )
            .unwrap(),
        )
    }
    pub fn from_value(value: Value) -> Self {
        #[derive(Deserialize)]
        struct Fixture {
            resume: Resume,
            request: Value,
            reply: Value,
            rules: Rules,
            jobs: Vec<Job>,
        }
        let fixture: Fixture = serde_json::from_value(value).unwrap();
        let wire = &fixture.request["resume_profile"];
        let profile = Profile {
            facts: wire["facts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| Fact {
                    kind: v[0].as_str().unwrap().into(),
                    keywords: serde_json::from_value(v[1].clone()).unwrap(),
                    evidence: wire["evidence"][v[2].as_u64().unwrap() as usize]
                        .as_str()
                        .unwrap()
                        .into(),
                })
                .collect(),
        };
        let allowed = fixture.request["batch"]["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["job_id"].as_str().unwrap().into())
            .collect();
        let as_of = fixture.request["batch"]["as_of"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        Self {
            resume: fixture.resume,
            rules: fixture.rules,
            jobs: fixture.jobs,
            profile,
            reply: fixture.reply,
            allowed,
            as_of,
        }
    }
    pub fn assessment(&self, job: &Job) -> Assessment {
        client::grounded_result_for(&self.reply, job, &self.allowed, &self.profile).unwrap()
    }
    pub fn score(&self, job: &Job) -> Scored {
        engine::score_resume(
            self.assessment(job),
            &self.rules,
            &self.resume,
            &job.description,
            self.as_of,
        )
        .unwrap()
    }
}
