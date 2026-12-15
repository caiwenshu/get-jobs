//! 数据访问层：Web与桌面统一SQLite；Repository 共享连接池，事务由 Service 管理。
mod accounts;
mod ai_audit;
mod blacklists;
mod collection_data;
mod configuration;
mod delivery;
mod events;
mod jobs;
mod matching;
mod resume_profiles;
mod resumes;
mod tasks;

pub use accounts::AccountRepository;
pub use ai_audit::AiAuditRepository;
pub use blacklists::BlacklistRepository;
pub use collection_data::CollectionDataRepository;
pub use configuration::ConfigRepository;
pub use delivery::DeliveryRepository;
pub use events::EventRepository;
pub use jobs::JobRepository;
pub use matching::{MatchCache, MatchRepository};
pub use resume_profiles::ResumeProfileRepository;
pub use resumes::ResumeRepository;
pub use tasks::TaskRepository;
mod backend;
pub mod sqlite;
pub use backend::{
    Database, DbConnection, DbPool, DbPoolOptions, begin, connect, missing_table, optional_signed,
    signed,
};
