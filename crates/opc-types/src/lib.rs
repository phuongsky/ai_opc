//! Shared domain types for AI-OPC (single source of truth).
//! Mirrors `packages/shared/src/types.ts` with `camelCase` JSON serialization
//! and `ts-rs` TypeScript codegen support.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---- Governance Enums (Rulebook) -----------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum PermissionLevel {
    L0 = 0,
    L1 = 1,
    L2 = 2,
    L3 = 3,
    L4 = 4,
    L5 = 5,
    L6 = 6,
}

impl PermissionLevel {
    pub fn rank(self) -> u8 {
        self as u8
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "L1" => Self::L1,
            "L2" => Self::L2,
            "L3" => Self::L3,
            "L4" => Self::L4,
            "L5" => Self::L5,
            "L6" => Self::L6,
            _ => Self::L0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::L0 => "L0",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::L4 => "L4",
            Self::L5 => "L5",
            Self::L6 => "L6",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum RiskLevel {
    R0 = 0,
    R1 = 1,
    R2 = 2,
    R3 = 3,
    R4 = 4,
}

impl RiskLevel {
    pub fn rank(self) -> u8 {
        self as u8
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "R0" => Self::R0,
            "R1" => Self::R1,
            "R2" => Self::R2,
            "R3" => Self::R3,
            "R4" => Self::R4,
            _ => Self::R1,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::R0 => "R0",
            Self::R1 => "R1",
            Self::R2 => "R2",
            Self::R3 => "R3",
            Self::R4 => "R4",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum AgentStatus {
    Ready,
    Running,
    Waiting,
    Blocked,
    Escalated,
    AwaitingApproval,
    Suspended,
}

impl AgentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::Running => "RUNNING",
            Self::Waiting => "WAITING",
            Self::Blocked => "BLOCKED",
            Self::Escalated => "ESCALATED",
            Self::AwaitingApproval => "AWAITING_APPROVAL",
            Self::Suspended => "SUSPENDED",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "RUNNING" => Self::Running,
            "WAITING" => Self::Waiting,
            "BLOCKED" => Self::Blocked,
            "ESCALATED" => Self::Escalated,
            "AWAITING_APPROVAL" => Self::AwaitingApproval,
            "SUSPENDED" => Self::Suspended,
            _ => Self::Ready,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum TaskStatus {
    New,
    Triaged,
    Planned,
    Assigned,
    Running,
    Verifying,
    Blocked,
    Escalated,
    AwaitingApproval,
    AwaitingInternalReview,
    Completed,
    Trash,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "NEW",
            Self::Triaged => "TRIAGED",
            Self::Planned => "PLANNED",
            Self::Assigned => "ASSIGNED",
            Self::Running => "RUNNING",
            Self::Verifying => "VERIFYING",
            Self::Blocked => "BLOCKED",
            Self::Escalated => "ESCALATED",
            Self::AwaitingApproval => "AWAITING_APPROVAL",
            Self::AwaitingInternalReview => "AWAITING_INTERNAL_REVIEW",
            Self::Completed => "COMPLETED",
            Self::Trash => "TRASH",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "TRIAGED" => Self::Triaged,
            "PLANNED" => Self::Planned,
            "ASSIGNED" => Self::Assigned,
            "RUNNING" => Self::Running,
            "VERIFYING" => Self::Verifying,
            "BLOCKED" => Self::Blocked,
            "ESCALATED" => Self::Escalated,
            "AWAITING_APPROVAL" => Self::AwaitingApproval,
            "AWAITING_INTERNAL_REVIEW" => Self::AwaitingInternalReview,
            "COMPLETED" => Self::Completed,
            "TRASH" => Self::Trash,
            _ => Self::New,
        }
    }

    /// Valid state machine transitions for Task lifecycle.
    pub fn can_transition_to(self, next: Self) -> bool {
        if self == next || next == Self::Trash {
            return true;
        }
        match self {
            Self::New => matches!(
                next,
                Self::Triaged | Self::Planned | Self::Assigned | Self::Running | Self::Blocked | Self::Escalated
            ),
            Self::Triaged => matches!(next, Self::Planned | Self::Assigned | Self::Running | Self::Blocked),
            Self::Planned => matches!(next, Self::Assigned | Self::Running | Self::Blocked),
            Self::Assigned => matches!(next, Self::Running | Self::Blocked | Self::AwaitingApproval),
            Self::Running => matches!(
                next,
                Self::Verifying
                    | Self::Blocked
                    | Self::Escalated
                    | Self::AwaitingApproval
                    | Self::AwaitingInternalReview
                    | Self::Completed
            ),
            Self::Verifying => matches!(next, Self::Completed | Self::Running | Self::Blocked | Self::AwaitingInternalReview),
            Self::Blocked => matches!(next, Self::Assigned | Self::Running | Self::Escalated),
            Self::Escalated => matches!(next, Self::Assigned | Self::Running | Self::Completed),
            Self::AwaitingApproval => matches!(next, Self::Assigned | Self::Running | Self::Completed | Self::Blocked),
            Self::AwaitingInternalReview => matches!(next, Self::Completed | Self::Running | Self::Assigned),
            Self::Completed => matches!(next, Self::Assigned | Self::Running),
            Self::Trash => matches!(next, Self::New | Self::Assigned),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum DecisionStatus {
    Pending,
    Approved,
    Rejected,
}

impl DecisionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "APPROVED" => Self::Approved,
            "REJECTED" => Self::Rejected,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[ts(export)]
pub enum FounderCommandType {
    #[serde(rename = "/hire")]
    Hire,
    #[serde(rename = "/goal")]
    Goal,
    #[serde(rename = "/plan")]
    Plan,
    #[serde(rename = "/analyze")]
    Analyze,
    #[serde(rename = "/do")]
    Do,
    #[serde(rename = "/status")]
    Status,
    #[serde(rename = "/stop")]
    Stop,
    #[serde(rename = "/report")]
    Report,
    #[serde(rename = "/settings")]
    Settings,
    #[serde(rename = "/knowledge")]
    Knowledge,
    #[serde(rename = "/audit")]
    Audit,
    #[serde(rename = "/security")]
    Security,
}

// ---- Entities ------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Department {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager_agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    pub mission: String,
    pub status: AgentStatus,
    pub autonomy_level: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_cap_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspended_reason: Option<String>,
    pub monthly_cost_usd: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_view: Option<bool>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolDefinition {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub risk_level: RiskLevel,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentToolPermission {
    pub agent_id: String,
    pub tool_id: String,
    pub permission_level: PermissionLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Task {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    pub title: String,
    pub objective: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    pub status: TaskStatus,
    pub risk_level: RiskLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_needed_by_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    pub created_by: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DecisionPackage {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub decision_title: String,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    pub risk_level: RiskLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_recommendation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence_score: Option<f64>,
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params_json: Option<String>,
    pub status: DecisionStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AuditLogEntry {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<String>,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown> | null")]
    pub input_payload: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<RiskLevel>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemLogEntry {
    pub id: String,
    pub timestamp: String,
    pub level: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

// ---- WebSocket Event Envelope --------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum CompanyEventType {
    TaskUpdated,
    DecisionRequired,
    AuditLog,
    AgentStatus,
    SystemLog,
    RbacPermissionsUpdated,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompanyEvent {
    #[serde(rename = "type")]
    pub event_type: CompanyEventType,
    #[ts(type = "unknown")]
    pub payload: serde_json::Value,
}

// ---- Tool Gateway Execution Result ---------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ToolExecutionStatus {
    Success,
    Failed,
    AwaitingApproval,
    BlockedNoPermission,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolExecutionResult {
    pub status: ToolExecutionStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_package_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

// ---- Company Knowledge Base ----------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct KnowledgeDocument {
    pub document_id: String,
    pub title: String,
    pub source: Option<String>,
    pub chunk_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct KnowledgeSearchResult {
    pub title: String,
    pub content: String,
    pub source: Option<String>,
    pub score: f64,
}

// ---- Company Settings & Lookups ------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompanySettings {
    pub id: String,
    pub monthly_budget_cap_usd: Option<f64>,
    pub llm_provider: Option<String>,
    pub orchestrator_model: Option<String>,
    pub temperature: Option<f64>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemLookup {
    pub id: String,
    pub category: String,
    pub raw_code: i32,
    pub standard_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub updated_at: String,
}

// ---- Notifications & External DB -----------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationPreferences {
    pub send_to_telegram: bool,
    pub send_to_email: bool,
    pub send_to_zalo: bool,
    #[serde(default)]
    pub send_to_zalo_bot: bool,
    pub notify_budget_cap_exceeded: bool,
    pub notify_decision_required: bool,
    pub notify_blocked_tasks: bool,
    pub notify_weekly_report: bool,
    pub notify_emergency_stop: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_telegram_chat_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_email_recipient: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ExternalDbEngine {
    Sqlserver,
    Postgresql,
    Mysql,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExternalDbConfig {
    pub engine: ExternalDbEngine,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_masked: Option<String>,
    pub encrypt: bool,
    pub trust_server_certificate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_configured: Option<bool>,
}

// ---- RBAC ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RbacRoleId {
    Founder,
    Manager,
    Operator,
    Viewer,
}

impl RbacRoleId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Founder => "founder",
            Self::Manager => "manager",
            Self::Operator => "operator",
            Self::Viewer => "viewer",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "founder" => Self::Founder,
            "manager" => Self::Manager,
            "operator" => Self::Operator,
            _ => Self::Viewer,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub role: RbacRoleId,
    pub totp_enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_state_machine_enforces_valid_transitions() {
        assert!(TaskStatus::New.can_transition_to(TaskStatus::Assigned));
        assert!(TaskStatus::Running.can_transition_to(TaskStatus::Completed));
        assert!(TaskStatus::Running.can_transition_to(TaskStatus::Trash));
        assert!(!TaskStatus::New.can_transition_to(TaskStatus::Completed));
        assert!(!TaskStatus::Completed.can_transition_to(TaskStatus::New));
    }

    #[test]
    fn permission_and_risk_ordering() {
        assert!(PermissionLevel::L6 > PermissionLevel::L2);
        assert!(RiskLevel::R4 > RiskLevel::R1);
    }
}
