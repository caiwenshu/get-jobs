//! 业务校验、事务编排与采集评分执行；不依赖HTTP接入层。
// Compatibility exports; new AI code belongs under crate::ai.
pub use crate::ai::{client as ai, engine as scoring, resume_profile};
pub mod boss_delivery;
mod boss_salary;
pub mod browser;
mod browser_log;
mod browser_recovery;
mod browser_security;
mod cdp_transport;
pub mod chrome_cdp;
pub mod collection_data;
pub mod configuration;
pub mod delivery;
pub mod filtering;
pub mod management;
pub mod matching_policy;
pub mod persistence;
pub mod relations;
pub mod salary;
pub mod tasks;
pub(crate) mod verification;
pub mod webdriver;
