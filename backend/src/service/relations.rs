//! 业务层在同一写事务内校验存在性及账户归属，不依赖数据库外键。
use crate::db::{DbConnection};
use crate::{
    db::{AccountRepository, JobRepository, ResumeRepository, TaskRepository},
    model::Task,
};
use anyhow::{Context, Result, ensure};


pub async fn account(conn: &mut DbConnection, account_id: &str) -> Result<()> {
    ensure!(
        AccountRepository::exists_in(conn, account_id).await?,
        "关联账户不存在"
    );
    Ok(())
}
fn owned(owner: Option<String>, account_id: &str, name: &str) -> Result<()> {
    let owner = owner.with_context(|| format!("关联{name}不存在"))?;
    ensure!(owner == account_id, "关联{name}不属于当前账户");
    Ok(())
}
pub async fn task(conn: &mut DbConnection, task: &Task) -> Result<()> {
    account(conn, &task.account_id).await?;
    owned(
        TaskRepository::owner(conn, &task.id).await?,
        &task.account_id,
        "任务",
    )
}
pub async fn job(conn: &mut DbConnection, account_id: &str, job_id: &str) -> Result<()> {
    owned(
        JobRepository::owner(conn, job_id).await?,
        account_id,
        "职位",
    )
}
pub async fn resume(conn: &mut DbConnection, account_id: &str, resume_id: &str) -> Result<()> {
    owned(
        ResumeRepository::owner(conn, resume_id).await?,
        account_id,
        "简历",
    )
}
