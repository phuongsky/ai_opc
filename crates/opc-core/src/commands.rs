use chrono::Utc;
use opc_db::{NewAuditLog, NewTask, Repositories};
use opc_integrations::write_report_file;
use opc_llm::{extract_json_value, resolve_provider, LlmConfig};
use opc_types::{
    Agent, AgentStatus, CompanyEvent, CompanyEventType, FounderCommandType, PermissionLevel,
    RiskLevel, TaskStatus,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedCommand {
    pub command: FounderCommandType,
    pub args: String,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandExecutionResult {
    pub ok: bool,
    pub command: FounderCommandType,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigate_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

pub fn parse_founder_command(input: &str) -> ParsedCommand {
    let trimmed = input.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim().to_string();

    let cmd = match head.to_lowercase().as_str() {
        "/hire" => FounderCommandType::Hire,
        "/goal" => FounderCommandType::Goal,
        "/plan" => FounderCommandType::Plan,
        "/analyze" => FounderCommandType::Analyze,
        "/do" => FounderCommandType::Do,
        "/status" => FounderCommandType::Status,
        "/stop" => FounderCommandType::Stop,
        "/report" => FounderCommandType::Report,
        "/settings" => FounderCommandType::Settings,
        "/knowledge" => FounderCommandType::Knowledge,
        "/audit" => FounderCommandType::Audit,
        "/security" => FounderCommandType::Security,
        _ => {
            return ParsedCommand {
                command: FounderCommandType::Do,
                args: trimmed.to_string(),
                raw: trimmed.to_string(),
            };
        }
    };

    ParsedCommand {
        command: cmd,
        args: rest,
        raw: trimmed.to_string(),
    }
}

pub async fn execute_founder_command(
    repos: &Repositories,
    events: &broadcast::Sender<CompanyEvent>,
    llm_cfg: &LlmConfig,
    exports_dir: &str,
    raw_input: &str,
    actor_email: &str,
) -> Result<CommandExecutionResult, String> {
    let parsed = parse_founder_command(raw_input);

    match parsed.command {
        FounderCommandType::Settings => Ok(CommandExecutionResult {
            ok: true,
            command: parsed.command,
            message: "Navigate to Settings".into(),
            navigate_to: Some("/settings".into()),
            data: None,
        }),
        FounderCommandType::Knowledge => Ok(CommandExecutionResult {
            ok: true,
            command: parsed.command,
            message: "Navigate to Knowledge Base".into(),
            navigate_to: Some("/knowledge".into()),
            data: None,
        }),
        FounderCommandType::Audit => Ok(CommandExecutionResult {
            ok: true,
            command: parsed.command,
            message: "Navigate to Audit Logs".into(),
            navigate_to: Some("/audit".into()),
            data: None,
        }),
        FounderCommandType::Security => Ok(CommandExecutionResult {
            ok: true,
            command: parsed.command,
            message: "Navigate to Security & 2FA".into(),
            navigate_to: Some("/security".into()),
            data: None,
        }),
        FounderCommandType::Status => {
            let agents = repos.agents.list(false).await.map_err(|e| e.to_string())?;
            let tasks = repos.tasks.list(None, true).await.map_err(|e| e.to_string())?;
            let running = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Running)
                .count();
            let completed = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count();
            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!(
                    "Active agents: {}, Total tasks: {} (running: {}, completed: {})",
                    agents.len(),
                    tasks.len(),
                    running,
                    completed
                ),
                navigate_to: None,
                data: Some(serde_json::json!({
                    "agents": agents.len(),
                    "tasks": tasks.len(),
                    "running": running,
                    "completed": completed
                })),
            })
        }
        FounderCommandType::Stop => {
            let agents = repos.agents.list(false).await.map_err(|e| e.to_string())?;
            let mut suspended_count = 0usize;
            for a in agents {
                if let Ok(updated) = repos
                    .agents
                    .set_active(&a.id, true, AgentStatus::Suspended, Some("Emergency /stop by Founder"))
                    .await
                {
                    suspended_count += 1;
                    let _ = events.send(CompanyEvent {
                        event_type: CompanyEventType::AgentStatus,
                        payload: serde_json::to_value(&updated).unwrap_or_default(),
                    });
                }
            }
            let _ = repos
                .audits
                .append(NewAuditLog {
                    agent_id: None,
                    task_id: None,
                    tool_id: None,
                    action: "EMERGENCY_STOP".into(),
                    input_payload: Some(serde_json::json!({ "actor": actor_email })),
                    result_summary: Some(format!("Suspended {suspended_count} agents")),
                    risk_level: Some(RiskLevel::R3),
                })
                .await;
            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!("Emergency stop executed: suspended {suspended_count} agents."),
                navigate_to: None,
                data: Some(serde_json::json!({ "suspended": suspended_count })),
            })
        }
        FounderCommandType::Hire => {
            if parsed.args.is_empty() {
                return Err("Usage: /hire <name> | <title> | <mission>".into());
            }
            let segs: Vec<&str> = parsed.args.split('|').map(str::trim).collect();
            let name = segs.first().copied().unwrap_or("New Agent");
            let title = segs.get(1).copied().unwrap_or("Specialist Agent");
            let mission = segs.get(2).copied().unwrap_or(parsed.args.as_str());
            let id = format!("agent_{}", &Uuid::new_v4().to_string()[..8]);
            let agent = Agent {
                id: id.clone(),
                name: name.to_string(),
                title: title.to_string(),
                department_id: Some("dept_ops".into()),
                reports_to: Some("agent_coo".into()),
                mission: mission.to_string(),
                status: AgentStatus::Ready,
                autonomy_level: 2,
                budget_cap_usd: Some(25.0),
                suspended_reason: None,
                monthly_cost_usd: 0.0,
                active: Some(true),
                can_control: Some(true),
                can_view: Some(true),
                created_at: Utc::now().to_rfc3339(),
            };
            let created = repos.agents.create(agent).await.map_err(|e| e.to_string())?;
            let _ = repos
                .agents
                .set_permission(&id, "knowledge_search", PermissionLevel::L2)
                .await;
            let _ = events.send(CompanyEvent {
                event_type: CompanyEventType::AgentStatus,
                payload: serde_json::to_value(&created).unwrap_or_default(),
            });
            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!("Hired agent '{}' ({})", created.name, created.id),
                navigate_to: None,
                data: Some(serde_json::to_value(&created).unwrap_or_default()),
            })
        }
        FounderCommandType::Report => {
            let tasks = repos.tasks.list(None, true).await.map_err(|e| e.to_string())?;
            let agents = repos.agents.list(false).await.map_err(|e| e.to_string())?;
            let mut md = format!("# AI-OPC Executive Report\nGenerated: {}\n\n## Agents ({})\n", Utc::now().to_rfc3339(), agents.len());
            for a in &agents {
                md.push_str(&format!("- **{}** ({}) — {:?}, cost: ${:.4}\n", a.name, a.title, a.status, a.monthly_cost_usd));
            }
            md.push_str(&format!("\n## Tasks ({})\n", tasks.len()));
            for t in tasks.iter().take(25) {
                md.push_str(&format!("- [{}] {} ({:?})\n", t.id, t.title, t.status));
            }
            let filename = format!("report-{}.md", Utc::now().format("%Y%m%d-%H%M%S"));
            let saved = write_report_file(exports_dir, &filename, &md).map_err(|e| e.to_string())?;
            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!("Report generated: /exports/{saved}"),
                navigate_to: None,
                data: Some(serde_json::json!({ "filename": saved, "url": format!("/exports/{saved}") })),
            })
        }
        FounderCommandType::Goal | FounderCommandType::Plan => {
            if parsed.args.is_empty() {
                return Err("Goal/Plan objective cannot be empty".into());
            }
            let agents = repos.agents.list(false).await.map_err(|e| e.to_string())?;
            let default_agent = agents
                .iter()
                .find(|a| a.id == "agent_coo")
                .or_else(|| agents.first())
                .map(|a| a.id.clone());

            let parent_id = format!("task_{}", &Uuid::new_v4().to_string()[..8]);
            let parent = repos
                .tasks
                .create(NewTask {
                    id: parent_id.clone(),
                    parent_task_id: None,
                    title: format!("Goal: {}", truncate(&parsed.args, 80)),
                    objective: parsed.args.clone(),
                    assigned_to: default_agent.clone(),
                    status: TaskStatus::Planned,
                    risk_level: RiskLevel::R1,
                    review_needed_by_role: "none".into(),
                    created_by: "FOUNDER".into(),
                })
                .await
                .map_err(|e| e.to_string())?;
            let _ = events.send(CompanyEvent {
                event_type: CompanyEventType::TaskUpdated,
                payload: serde_json::to_value(&parent).unwrap_or_default(),
            });

            // Try LLM decomposition; fallback to a single assigned task if no LLM configured.
            let mut subtasks = Vec::new();
            if let Ok(provider) = resolve_provider(llm_cfg) {
                let agent_list = agents
                    .iter()
                    .map(|a| format!("{} ({}): {}", a.id, a.title, a.mission))
                    .collect::<Vec<_>>()
                    .join("\n");
                let sys = "You are AI-COO Orchestrator. Decompose the Founder's goal into 1-4 concrete subtasks. Return JSON: {\"tasks\":[{\"title\":\"...\",\"objective\":\"...\",\"assignedTo\":\"agent_id\"}]}";
                let user = format!("Goal: {}\n\nAvailable agents:\n{}", parsed.args, agent_list);
                if let Ok(resp) = provider.complete(sys, &user, llm_cfg.orchestrator_model.as_deref(), 0.2).await {
                    if let Ok(json) = extract_json_value(&resp.text) {
                        if let Some(arr) = json["tasks"].as_array() {
                            for item in arr.iter().take(5) {
                                let title = item["title"].as_str().unwrap_or("Subtask").to_string();
                                let obj = item["objective"].as_str().unwrap_or(&parsed.args).to_string();
                                let assigned = item["assignedTo"]
                                    .as_str()
                                    .map(ToString::to_string)
                                    .or_else(|| default_agent.clone());
                                if let Ok(st) = repos
                                    .tasks
                                    .create(NewTask {
                                        id: format!("task_{}", &Uuid::new_v4().to_string()[..8]),
                                        parent_task_id: Some(parent_id.clone()),
                                        title,
                                        objective: obj,
                                        assigned_to: assigned,
                                        status: TaskStatus::Assigned,
                                        risk_level: RiskLevel::R1,
                                        review_needed_by_role: "none".into(),
                                        created_by: "AI-COO".into(),
                                    })
                                    .await
                                {
                                    let _ = events.send(CompanyEvent {
                                        event_type: CompanyEventType::TaskUpdated,
                                        payload: serde_json::to_value(&st).unwrap_or_default(),
                                    });
                                    subtasks.push(st);
                                }
                            }
                        }
                    }
                }
            }

            if subtasks.is_empty() {
                let st = repos
                    .tasks
                    .create(NewTask {
                        id: format!("task_{}", &Uuid::new_v4().to_string()[..8]),
                        parent_task_id: Some(parent_id.clone()),
                        title: truncate(&parsed.args, 100),
                        objective: parsed.args.clone(),
                        assigned_to: default_agent,
                        status: TaskStatus::Assigned,
                        risk_level: RiskLevel::R1,
                        review_needed_by_role: "none".into(),
                        created_by: "FOUNDER".into(),
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                let _ = events.send(CompanyEvent {
                    event_type: CompanyEventType::TaskUpdated,
                    payload: serde_json::to_value(&st).unwrap_or_default(),
                });
                subtasks.push(st);
            }

            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!("Created goal '{}' with {} subtask(s)", parent.id, subtasks.len()),
                navigate_to: None,
                data: Some(serde_json::json!({ "parentTask": parent, "subtasks": subtasks })),
            })
        }
        FounderCommandType::Do | FounderCommandType::Analyze => {
            if parsed.args.is_empty() {
                return Err("Task objective cannot be empty".into());
            }
            let agents = repos.agents.list(false).await.map_err(|e| e.to_string())?;
            let assigned = agents
                .iter()
                .find(|a| a.id == "agent_coo")
                .or_else(|| agents.first())
                .map(|a| a.id.clone());

            let task = repos
                .tasks
                .create(NewTask {
                    id: format!("task_{}", &Uuid::new_v4().to_string()[..8]),
                    parent_task_id: None,
                    title: truncate(&parsed.args, 100),
                    objective: parsed.args.clone(),
                    assigned_to: assigned,
                    status: TaskStatus::Assigned,
                    risk_level: RiskLevel::R1,
                    review_needed_by_role: "none".into(),
                    created_by: "FOUNDER".into(),
                })
                .await
                .map_err(|e| e.to_string())?;

            let _ = events.send(CompanyEvent {
                event_type: CompanyEventType::TaskUpdated,
                payload: serde_json::to_value(&task).unwrap_or_default(),
            });

            Ok(CommandExecutionResult {
                ok: true,
                command: parsed.command,
                message: format!("Dispatched task '{}' ({})", task.title, task.id),
                navigate_to: None,
                data: Some(serde_json::to_value(&task).unwrap_or_default()),
            })
        }
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_slash_and_plain_commands() {
        let c1 = parse_founder_command("/goal Increase direct bookings by 20%");
        assert_eq!(c1.command, FounderCommandType::Goal);
        assert_eq!(c1.args, "Increase direct bookings by 20%");

        let c2 = parse_founder_command("Check today's occupancy");
        assert_eq!(c2.command, FounderCommandType::Do);
        assert_eq!(c2.args, "Check today's occupancy");
    }
}
