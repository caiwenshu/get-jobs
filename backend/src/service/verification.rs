//! 人工接手期间不刷新或重放请求；只有用户主动继续才读取页面验证。
use super::{browser::Driver, persistence};
use crate::{AppState, error::DependencyError, model::Task};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{future::Future, time::Duration};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

pub(crate) enum Action {
    Continue,
    Focus,
}
pub(crate) struct Request {
    action: Action,
    response: oneshot::Sender<Result<(), String>>,
}
pub(crate) type RequestSender = mpsc::Sender<Request>;

pub(crate) async fn request(state: &AppState, task_id: &str, action: Action) -> Result<Value> {
    let task = state.tasks.find(task_id).await?.context("任务不存在")?;
    ensure!(
        task.kind == "collect" && task.state == "waiting_verification",
        "该任务当前未等待人工验证"
    );
    let sender = state
        .verifications
        .lock()
        .await
        .get(task_id)
        .cloned()
        .context("任务已结束或服务已重启，请停止旧任务后重新开启")?;
    let (response, result) = oneshot::channel();
    sender
        .try_send(Request { action, response })
        .map_err(|_| anyhow::anyhow!("正在检查账户窗口，请稍后重试"))?;
    let checked = tokio::time::timeout(Duration::from_secs(12), result)
        .await
        .context("窗口检查超时，请查看任务状态后重试")?
        .context("任务已停止或等待已超时")?;
    checked.map_err(anyhow::Error::msg)?;
    Ok(json!({"status":"ok"}))
}

pub(crate) async fn wait<F, Fut>(
    state: &AppState,
    task: &Task,
    driver: &Driver,
    cancel: &CancellationToken,
    mut detail: Value,
    mut verify: F,
) -> Result<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let (sender, mut receiver) = mpsc::channel::<Request>(1);
    state
        .verifications
        .lock()
        .await
        .insert(task.id.clone(), sender);
    detail["deadline_at"] = json!(crate::model::now() + chrono::Duration::minutes(5));
    state
        .tasks
        .verification(&task.id, true, detail.clone())
        .await?;
    persistence::event(
        &state.pool,
        task,
        None,
        "verification_required",
        detail.clone(),
    )
    .await?;
    tracing::warn!(
        event = "browser_verification",
        result = "waiting",
        "采集已暂停，等待本人在账户窗口处理并主动继续；最多等待5分钟，且受本轮总时长限制"
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    // 只置前现有窗口，不导航，也不创建会话。
    let _ = tokio::time::timeout(Duration::from_secs(3), driver.focus()).await;
    loop {
        let request = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("用户停止任务"),
            _ = tokio::time::sleep_until(deadline) => return Err(DependencyError::new("BOSS_VERIFICATION_TIMEOUT", "等待人工处理已达5分钟，本轮已停止；登录目录和已入库职位保留").into()),
            request = receiver.recv() => request.context("人工验证控制通道已关闭")?,
        };
        let continuing = matches!(request.action, Action::Continue);
        let check = async {
            if continuing {
                verify().await
            } else {
                driver.focus().await
            }
        };
        let checked = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("用户停止任务"),
            _ = tokio::time::sleep_until(deadline) => return Err(DependencyError::new("BOSS_VERIFICATION_TIMEOUT", "人工处理等待已超时，本轮已停止").into()),
            result = tokio::time::timeout(Duration::from_secs(8), check) => result.unwrap_or_else(|_| Err(anyhow::anyhow!("页面检查超时，请确认账户窗口后再试"))),
        };
        match checked {
            Ok(()) if continuing => {
                ensure!(!cancel.is_cancelled(), "用户停止任务");
                state
                    .tasks
                    .verification(&task.id, false, Value::Null)
                    .await?;
                persistence::event(
                    &state.pool,
                    task,
                    None,
                    "verification_resumed",
                    json!({"message":"已确认目标页面可用，继续当前任务，保留本轮计数和去重记录"}),
                )
                .await?;
                state.verifications.lock().await.remove(&task.id);
                let _ = request.response.send(Ok(()));
                tracing::info!(
                    event = "browser_verification",
                    result = "resumed",
                    "人工处理后页面检查通过，继续采集"
                );
                return Ok(());
            }
            Ok(()) => {
                let _ = request.response.send(Ok(()));
            }
            Err(error) => {
                let message = error.to_string();
                detail["last_error"] = json!(message);
                state
                    .tasks
                    .verification(&task.id, true, detail.clone())
                    .await?;
                persistence::event(
                    &state.pool,
                    task,
                    None,
                    "verification_pending",
                    json!({"error":message}),
                )
                .await?;
                let _ = request.response.send(Err(message));
            }
        }
    }
}
