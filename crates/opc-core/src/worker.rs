use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use opc_db::Repositories;
use opc_llm::{
    calculate_cost_usd, complete_with_retry, extract_json_value, resolve_provider, LlmConfig,
};
use opc_types::{
    AgentStatus, CompanyEvent, CompanyEventType, Task, TaskStatus, ToolExecutionStatus,
};
use tokio::sync::{broadcast, RwLock, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::governance::ToolGateway;

#[derive(Clone)]
pub struct WorkerContext {
    pub repos: Repositories,
    pub events: broadcast::Sender<CompanyEvent>,
    pub gateway: Arc<ToolGateway>,
    pub llm_cfg: Arc<RwLock<LlmConfig>>,
    pub poll_ms: u64,
    pub max_concurrency: usize,
}

pub fn spawn_agent_worker(ctx: WorkerContext, cancel: CancellationToken) {
    tokio::spawn(async move {
        let sem = Arc::new(Semaphore::new(ctx.max_concurrency.max(1)));
        let poll_dur = Duration::from_millis(ctx.poll_ms.max(500));
        tracing::info!(
            poll_ms = ctx.poll_ms,
            max_concurrency = ctx.max_concurrency,
            "AgentWorker loop started"
        );

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    tracing::info!("AgentWorker shutting down gracefully");
                    break;
                }
                _ = tokio::time::sleep(poll_dur) => {
                    let Ok(permit) = sem.clone().try_acquire_owned() else {
                        continue;
                    };
                    match ctx.repos.tasks.claim_next_runnable().await {
                        Ok(Some(task)) => {
                            let worker_ctx = ctx.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                process_task(worker_ctx, task).await;
                            });
                        }
                        Ok(None) => {
                            drop(permit);
                        }
                        Err(err) => {
                            drop(permit);
                            tracing::warn!("AgentWorker claim_next_runnable error: {err}");
                        }
                    }
                }
            }
        }
    });
}

async fn process_task(ctx: WorkerContext, task: Task) {
    let _ = ctx.events.send(CompanyEvent {
        event_type: CompanyEventType::TaskUpdated,
        payload: serde_json::to_value(&task).unwrap_or_default(),
    });

    let Some(agent_id) = task.assigned_to.clone() else {
        let _ = transition_task(&ctx, &task, TaskStatus::Blocked, Some("No agent assigned")).await;
        return;
    };

    if let Ok(Some(agent)) = ctx.repos.agents.find_by_id(&agent_id).await {
        if agent.status == AgentStatus::Suspended || agent.active == Some(false) {
            let _ = transition_task(
                &ctx,
                &task,
                TaskStatus::Blocked,
                Some("Assigned agent is suspended"),
            )
            .await;
            return;
        }
    }

    let llm_cfg = ctx.llm_cfg.read().await.clone();
    let provider_res = resolve_provider(&llm_cfg);

    match provider_res {
        Ok(provider) => {
            let system_prompt = "You are an AI-OPC autonomous department agent. Analyze the task objective. If you need to invoke a tool, respond with JSON: {\"toolCall\":{\"toolId\":\"knowledge_search\",\"params\":{\"query\":\"...\"}},\"summary\":\"...\"}. Otherwise respond with a concise executive deliverable in Markdown.";
            let user_prompt = format!("Task: {}\nObjective: {}", task.title, task.objective);

            match complete_with_retry(provider.as_ref(), system_prompt, &user_prompt, None, &llm_cfg).await {
                Ok(resp) => {
                    let cost = calculate_cost_usd(
                        resp.input_tokens,
                        resp.output_tokens,
                        llm_cfg.input_cost_per_mtok,
                        llm_cfg.output_cost_per_mtok,
                    );
                    if cost > 0.0 {
                        let _ = ctx.repos.agents.add_cost(&agent_id, cost).await;
                    }

                    if let Ok(json) = extract_json_value(&resp.text) {
                        if let Some(tool_id) = json["toolCall"]["toolId"].as_str() {
                            let params = json["toolCall"]["params"].clone();
                            let tool_res = ctx
                                .gateway
                                .execute_tool(&agent_id, Some(&task.id), tool_id, params, false)
                                .await;

                            match tool_res.status {
                                ToolExecutionStatus::AwaitingApproval => {
                                    let _ = transition_task(
                                        &ctx,
                                        &task,
                                        TaskStatus::AwaitingApproval,
                                        Some("Awaiting Founder approval for tool execution"),
                                    )
                                    .await;
                                    return;
                                }
                                ToolExecutionStatus::BlockedNoPermission => {
                                    let _ = transition_task(
                                        &ctx,
                                        &task,
                                        TaskStatus::Blocked,
                                        tool_res.message.as_deref(),
                                    )
                                    .await;
                                    return;
                                }
                                ToolExecutionStatus::Success | ToolExecutionStatus::Failed => {
                                    let summary = serde_json::to_string_pretty(&tool_res)
                                        .unwrap_or_else(|_| resp.text.clone());
                                    let _ = transition_task(
                                        &ctx,
                                        &task,
                                        TaskStatus::Completed,
                                        Some(&summary),
                                    )
                                    .await;
                                    return;
                                }
                            }
                        }
                    }

                    let _ = transition_task(&ctx, &task, TaskStatus::Completed, Some(&resp.text)).await;
                }
                Err(err) => {
                    let msg = format!("LLM execution error: {err}");
                    let _ = transition_task(&ctx, &task, TaskStatus::Blocked, Some(&msg)).await;
                }
            }
        }
        Err(_) => {
            // No LLM configured: mark task as AWAITING_INTERNAL_REVIEW with helpful note
            let note = "No LLM provider configured in .env or CompanySettings; task queued for manual/external review.";
            let _ = transition_task(&ctx, &task, TaskStatus::AwaitingInternalReview, Some(note)).await;
        }
    }
}

async fn transition_task(
    ctx: &WorkerContext,
    task: &Task,
    next: TaskStatus,
    result: Option<&str>,
) -> Result<(), ()> {
    if !task.status.can_transition_to(next) {
        tracing::warn!(
            task_id = %task.id,
            from = ?task.status,
            to = ?next,
            "Invalid task state transition blocked"
        );
        return Err(());
    }
    let completed_at = if next == TaskStatus::Completed {
        Some(Utc::now().to_rfc3339())
    } else {
        None
    };
    if let Ok(updated) = ctx
        .repos
        .tasks
        .update_status(&task.id, next, result, completed_at.as_deref())
        .await
    {
        let _ = ctx.events.send(CompanyEvent {
            event_type: CompanyEventType::TaskUpdated,
            payload: serde_json::to_value(&updated).unwrap_or_default(),
        });
    }
    Ok(())
}
