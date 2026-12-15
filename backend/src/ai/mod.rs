//! AI评分边界：模型客户端、证据、确定性计分、版本化提示词、审计与任务执行。
mod applicability;
pub mod audit;
mod batching;
pub mod client;
pub mod consistency;
pub mod core_skills;
pub mod education;
pub mod engine;
mod evidence;
mod experience;
pub mod matching;
pub mod prompts;
pub mod resume_profile;
pub mod resume_supplement;
pub mod runner;
mod text;
pub(crate) mod transport;
pub mod types;

#[cfg(test)]
#[path = "../../tests/unit/audit_replay.rs"]
pub(crate) mod audit_replay;
