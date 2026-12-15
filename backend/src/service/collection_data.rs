//! 清空当前账户采集数据：显式确认、拒绝活动任务、单事务清理。
use crate::{
    AppState,
    db::{AccountRepository, CollectionDataRepository},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct ClearCollectionInput {
    pub confirmation: String,
}

pub async fn preview(state: &AppState, account_id: &str) -> Result<Value> {
    let account = state
        .accounts
        .find(account_id)
        .await?
        .context("账户不存在")?;
    let mut conn = state.pool.acquire().await?;
    let counts = CollectionDataRepository::counts(&mut conn, account_id).await?;
    let active = CollectionDataRepository::active_count(&mut conn, account_id).await?;
    Ok(
        json!({"account_id":account_id,"account_name":account.name,"counts":counts,"can_clear":active == 0}),
    )
}

pub async fn clear(
    state: &AppState,
    account_id: &str,
    input: ClearCollectionInput,
) -> Result<Value> {
    ensure!(
        input.confirmation == "清空",
        "请输入“清空”确认删除当前账户的采集数据"
    );
    let mut tx = crate::db::begin(&state.pool).await?;
    // 创建任务与采集、评分写入均先持有同一账户的共享锁，排他锁防止清理期间插入。
    AccountRepository::lock(&mut tx, account_id)
        .await?
        .context("账户不存在")?;
    ensure!(
        CollectionDataRepository::active_count(&mut tx, account_id).await? == 0,
        "请先停止当前账户任务，等待任务结束后再清空（包括等待人工处理的任务）"
    );
    let deleted = CollectionDataRepository::clear(&mut tx, account_id).await?;
    tx.commit().await?;
    tracing::info!(
        account_id,
        jobs = deleted.jobs,
        matches = deleted.matches,
        tasks = deleted.tasks,
        "已按管理端确认清空账户采集数据"
    );
    Ok(json!({"account_id":account_id,"deleted":deleted}))
}
