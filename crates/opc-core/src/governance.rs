use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use opc_db::{NewAuditLog, NewDecisionPackage, Repositories};
use opc_integrations::{chunk_text, Notifier};
use opc_llm::{cosine_similarity, local_embed};
use opc_types::{
    AgentStatus, CompanyEvent, CompanyEventType, PermissionLevel, RiskLevel, ToolExecutionResult,
    ToolExecutionStatus,
};
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

/// Rulebook Permission Matrix:
/// Maps RiskLevel (R0..R4) to the minimum required PermissionLevel (L0..L6).
pub fn required_permission_for_risk(risk: RiskLevel) -> PermissionLevel {
    match risk {
        RiskLevel::R0 => PermissionLevel::L1,
        RiskLevel::R1 => PermissionLevel::L2,
        RiskLevel::R2 => PermissionLevel::L3,
        RiskLevel::R3 => PermissionLevel::L4,
        RiskLevel::R4 => PermissionLevel::L5,
    }
}

pub fn has_sufficient_permission(granted: PermissionLevel, risk: RiskLevel) -> bool {
    granted != PermissionLevel::L0 && granted >= required_permission_for_risk(risk)
}

#[async_trait]
pub trait ToolDriver: Send + Sync {
    fn tool_id(&self) -> &'static str;
    async fn execute(
        &self,
        params: serde_json::Value,
        repos: &Repositories,
    ) -> Result<serde_json::Value, String>;
}

pub struct KnowledgeSearchDriver;

#[async_trait]
impl ToolDriver for KnowledgeSearchDriver {
    fn tool_id(&self) -> &'static str {
        "knowledge_search"
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        repos: &Repositories,
    ) -> Result<serde_json::Value, String> {
        let query = params["query"].as_str().unwrap_or_default();
        let top_k = params["topK"].as_u64().unwrap_or(5) as usize;
        let q_vec = local_embed(query);
        let chunks = repos
            .knowledge
            .list_all_chunks()
            .await
            .map_err(|e| e.to_string())?;

        let mut scored: Vec<_> = chunks
            .into_iter()
            .map(|c| {
                let score = cosine_similarity(&q_vec, &c.embedding);
                serde_json::json!({
                    "title": c.title,
                    "content": c.content,
                    "source": c.source,
                    "score": score
                })
            })
            .collect();
        scored.sort_by(|a, b| {
            b["score"]
                .as_f64()
                .unwrap_or(0.0)
                .partial_cmp(&a["score"].as_f64().unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(top_k);
        Ok(serde_json::Value::Array(scored))
    }
}

pub struct KnowledgeIngestDriver;

#[async_trait]
impl ToolDriver for KnowledgeIngestDriver {
    fn tool_id(&self) -> &'static str {
        "knowledge_ingest"
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        repos: &Repositories,
    ) -> Result<serde_json::Value, String> {
        let title = params["title"].as_str().unwrap_or("Untitled").to_string();
        let content = params["content"].as_str().unwrap_or_default();
        let source = params["source"].as_str().map(ToString::to_string);
        let doc_id = Uuid::new_v4().to_string();
        let chunks = chunk_text(content, 800, 120)
            .into_iter()
            .map(|c| opc_db::NewKnowledgeChunk {
                id: Uuid::new_v4().to_string(),
                document_id: doc_id.clone(),
                title: title.clone(),
                embedding: local_embed(&c),
                content: c,
                source: source.clone(),
            })
            .collect::<Vec<_>>();
        let inserted = repos
            .knowledge
            .insert_chunks(chunks)
            .await
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({ "documentId": doc_id, "chunks": inserted }))
    }
}

pub struct ToolGateway {
    repos: Repositories,
    events: broadcast::Sender<CompanyEvent>,
    drivers: RwLock<HashMap<String, Arc<dyn ToolDriver>>>,
    notifier: Notifier,
}

impl ToolGateway {
    pub fn new(
        repos: Repositories,
        events: broadcast::Sender<CompanyEvent>,
        notifier: Notifier,
    ) -> Self {
        Self {
            repos,
            events,
            drivers: RwLock::new(HashMap::new()),
            notifier,
        }
    }

    pub async fn register_default_drivers(&self) {
        let mut map = self.drivers.write().await;
        let ks: Arc<dyn ToolDriver> = Arc::new(KnowledgeSearchDriver);
        let ki: Arc<dyn ToolDriver> = Arc::new(KnowledgeIngestDriver);
        map.insert(ks.tool_id().to_string(), ks);
        map.insert(ki.tool_id().to_string(), ki);
    }

    pub async fn register_driver(&self, driver: Arc<dyn ToolDriver>) {
        self.drivers
            .write()
            .await
            .insert(driver.tool_id().to_string(), driver);
    }

    /// Execute a tool through the governance gate:
    /// 1. Verify agent exists, is active, and is within budget cap.
    /// 2. Verify tool exists and agent has sufficient PermissionLevel for tool RiskLevel.
    /// 3. If tool requires approval (or risk >= R3), create DecisionPackage & pause.
    /// 4. Otherwise execute driver & record immutable AuditLogEntry.
    pub async fn execute_tool(
        &self,
        agent_id: &str,
        task_id: Option<&str>,
        tool_id: &str,
        params: serde_json::Value,
        bypass_approval: bool,
    ) -> ToolExecutionResult {
        let agent = match self.repos.agents.find_by_id(agent_id).await {
            Ok(Some(a)) => a,
            _ => {
                return self
                    .record_and_return(
                        Some(agent_id),
                        task_id,
                        Some(tool_id),
                        "BLOCKED_NO_PERMISSION",
                        Some(params),
                        "Agent not found",
                        Some(RiskLevel::R2),
                        ToolExecutionResult {
                            status: ToolExecutionStatus::BlockedNoPermission,
                            data: None,
                            decision_package_id: None,
                            message: Some(format!("Agent '{agent_id}' not found")),
                        },
                    )
                    .await;
            }
        };

        if agent.status == AgentStatus::Suspended || agent.active == Some(false) {
            return self
                .record_and_return(
                    Some(agent_id),
                    task_id,
                    Some(tool_id),
                    "BLOCKED_SUSPENDED",
                    Some(params),
                    "Agent is suspended or inactive",
                    Some(RiskLevel::R2),
                    ToolExecutionResult {
                        status: ToolExecutionStatus::BlockedNoPermission,
                        data: None,
                        decision_package_id: None,
                        message: Some("Agent is suspended or inactive".into()),
                    },
                )
                .await;
        }

        if let Some(cap) = agent.budget_cap_usd {
            if agent.monthly_cost_usd >= cap {
                return self
                    .record_and_return(
                        Some(agent_id),
                        task_id,
                        Some(tool_id),
                        "BLOCKED_BUDGET_CAP",
                        Some(params),
                        "Agent monthly budget cap exceeded",
                        Some(RiskLevel::R2),
                        ToolExecutionResult {
                            status: ToolExecutionStatus::BlockedNoPermission,
                            data: None,
                            decision_package_id: None,
                            message: Some("Agent monthly budget cap exceeded".into()),
                        },
                    )
                    .await;
            }
        }

        let tool = match self.repos.tools.find_by_id(tool_id).await {
            Ok(Some(t)) => t,
            _ => {
                return self
                    .record_and_return(
                        Some(agent_id),
                        task_id,
                        Some(tool_id),
                        "FAILED",
                        Some(params),
                        "Tool not registered",
                        Some(RiskLevel::R1),
                        ToolExecutionResult {
                            status: ToolExecutionStatus::Failed,
                            data: None,
                            decision_package_id: None,
                            message: Some(format!("Tool '{tool_id}' not registered")),
                        },
                    )
                    .await;
            }
        };

        let granted = self
            .repos
            .agents
            .get_permission(agent_id, tool_id)
            .await
            .ok()
            .flatten()
            .unwrap_or(PermissionLevel::L0);

        if !has_sufficient_permission(granted, tool.risk_level) {
            let msg = format!(
                "Agent '{agent_id}' has {:?}, requires {:?} for tool '{tool_id}' ({:?})",
                granted,
                required_permission_for_risk(tool.risk_level),
                tool.risk_level
            );
            return self
                .record_and_return(
                    Some(agent_id),
                    task_id,
                    Some(tool_id),
                    "BLOCKED_NO_PERMISSION",
                    Some(params),
                    &msg.clone(),
                    Some(tool.risk_level),
                    ToolExecutionResult {
                        status: ToolExecutionStatus::BlockedNoPermission,
                        data: None,
                        decision_package_id: None,
                        message: Some(msg),
                    },
                )
                .await;
        }

        if !bypass_approval && (tool.requires_approval || tool.risk_level >= RiskLevel::R3) {
            let pkg_id = format!("dec_{}", Uuid::new_v4());
            let params_json = serde_json::to_string(&params).ok();
            let created = self
                .repos
                .decisions
                .create(NewDecisionPackage {
                    id: pkg_id.clone(),
                    task_id: task_id.map(ToString::to_string),
                    agent_id: Some(agent_id.to_string()),
                    decision_title: format!("Approve {} ({})", tool.name, tool.risk_level.as_str()),
                    reason: format!(
                        "Agent '{}' requested high-risk tool '{}'",
                        agent.name, tool.name
                    ),
                    evidence: params_json.clone(),
                    risk_level: tool.risk_level,
                    ai_recommendation: Some("Review parameters before approving".into()),
                    confidence_score: Some(85.0),
                    options: vec!["Approve".into(), "Reject".into()],
                    tool_id: Some(tool_id.to_string()),
                    params_json,
                })
                .await;

            if let Ok(pkg) = created {
                let _ = self.events.send(CompanyEvent {
                    event_type: CompanyEventType::DecisionRequired,
                    payload: serde_json::to_value(&pkg).unwrap_or_default(),
                });
            }

            return self
                .record_and_return(
                    Some(agent_id),
                    task_id,
                    Some(tool_id),
                    "AWAITING_APPROVAL",
                    Some(params),
                    &format!("Decision package {pkg_id} created"),
                    Some(tool.risk_level),
                    ToolExecutionResult {
                        status: ToolExecutionStatus::AwaitingApproval,
                        data: None,
                        decision_package_id: Some(pkg_id),
                        message: Some("Awaiting Founder approval".into()),
                    },
                )
                .await;
        }

        // Execute driver (or fallback stub for tools without native driver yet)
        let driver_opt = self.drivers.read().await.get(tool_id).cloned();
        let exec_res = match driver_opt {
            Some(driver) => driver.execute(params.clone(), &self.repos).await,
            None => {
                if tool_id == "send_notification" {
                    let msg = params["message"].as_str().unwrap_or("Notification from AI-OPC");
                    let _ = self.notifier.send_telegram(None, None, msg).await;
                    Ok(serde_json::json!({ "dispatched": true, "message": msg }))
                } else {
                    Ok(serde_json::json!({
                        "toolId": tool_id,
                        "executed": true,
                        "params": params
                    }))
                }
            }
        };

        match exec_res {
            Ok(data) => {
                self.record_and_return(
                    Some(agent_id),
                    task_id,
                    Some(tool_id),
                    "SUCCESS",
                    Some(params),
                    "Tool executed successfully",
                    Some(tool.risk_level),
                    ToolExecutionResult {
                        status: ToolExecutionStatus::Success,
                        data: Some(data),
                        decision_package_id: None,
                        message: None,
                    },
                )
                .await
            }
            Err(err) => {
                self.record_and_return(
                    Some(agent_id),
                    task_id,
                    Some(tool_id),
                    "FAILED",
                    Some(params),
                    &err.clone(),
                    Some(tool.risk_level),
                    ToolExecutionResult {
                        status: ToolExecutionStatus::Failed,
                        data: None,
                        decision_package_id: None,
                        message: Some(err),
                    },
                )
                .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_and_return(
        &self,
        agent_id: Option<&str>,
        task_id: Option<&str>,
        tool_id: Option<&str>,
        action: &str,
        input_payload: Option<serde_json::Value>,
        summary: &str,
        risk_level: Option<RiskLevel>,
        result: ToolExecutionResult,
    ) -> ToolExecutionResult {
        if let Ok(entry) = self
            .repos
            .audits
            .append(NewAuditLog {
                agent_id: agent_id.map(ToString::to_string),
                task_id: task_id.map(ToString::to_string),
                tool_id: tool_id.map(ToString::to_string),
                action: action.to_string(),
                input_payload,
                result_summary: Some(summary.to_string()),
                risk_level,
            })
            .await
        {
            let _ = self.events.send(CompanyEvent {
                event_type: CompanyEventType::AuditLog,
                payload: serde_json::to_value(&entry).unwrap_or_default(),
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_matrix_enforces_rulebook() {
        assert!(!has_sufficient_permission(PermissionLevel::L0, RiskLevel::R0));
        assert!(has_sufficient_permission(PermissionLevel::L1, RiskLevel::R0));
        assert!(!has_sufficient_permission(PermissionLevel::L1, RiskLevel::R1));
        assert!(has_sufficient_permission(PermissionLevel::L2, RiskLevel::R1));
        assert!(has_sufficient_permission(PermissionLevel::L5, RiskLevel::R4));
    }
}
