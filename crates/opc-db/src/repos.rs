use std::sync::Arc;

use async_trait::async_trait;
use opc_types::{
    Agent, AgentStatus, AgentToolPermission, AuditLogEntry, CompanySettings, DecisionPackage,
    DecisionStatus, Department, KnowledgeDocument, PermissionLevel, RiskLevel, SystemLookup, Task,
    TaskStatus, ToolDefinition,
};

use crate::error::DbResult;

#[derive(Debug, Clone)]
pub struct FounderRecord {
    pub id: String,
    pub email: String,
    pub password_hash: String,
    pub role: String,
    pub totp_secret: Option<String>,
    pub totp_enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NewAuditLog {
    pub agent_id: Option<String>,
    pub task_id: Option<String>,
    pub tool_id: Option<String>,
    pub action: String,
    pub input_payload: Option<serde_json::Value>,
    pub result_summary: Option<String>,
    pub risk_level: Option<RiskLevel>,
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub objective: String,
    pub assigned_to: Option<String>,
    pub status: TaskStatus,
    pub risk_level: RiskLevel,
    pub review_needed_by_role: String,
    pub created_by: String,
}

#[derive(Debug, Clone)]
pub struct NewDecisionPackage {
    pub id: String,
    pub task_id: Option<String>,
    pub agent_id: Option<String>,
    pub decision_title: String,
    pub reason: String,
    pub evidence: Option<String>,
    pub risk_level: RiskLevel,
    pub ai_recommendation: Option<String>,
    pub confidence_score: Option<f64>,
    pub options: Vec<String>,
    pub tool_id: Option<String>,
    pub params_json: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewKnowledgeChunk {
    pub id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
    pub embedding: Vec<f64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct KnowledgeChunkRecord {
    pub id: String,
    pub document_id: String,
    pub title: String,
    pub content: String,
    pub embedding: Vec<f64>,
    pub source: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct CompanySettingsPatch {
    pub monthly_budget_cap_usd: Option<Option<f64>>,
    pub llm_provider: Option<Option<String>>,
    pub gemini_api_key: Option<Option<String>>,
    pub openai_api_key: Option<Option<String>>,
    pub anthropic_api_key: Option<Option<String>>,
    pub custom_llm_url: Option<Option<String>>,
    pub custom_llm_api_key: Option<Option<String>>,
    pub orchestrator_model: Option<Option<String>>,
    pub embedding_api_key: Option<Option<String>>,
    pub temperature: Option<Option<f64>>,
}

#[derive(Debug, Clone)]
pub struct LlmSettingsRecord {
    pub llm_provider: Option<String>,
    pub gemini_api_key: Option<String>,
    pub openai_api_key: Option<String>,
    pub anthropic_api_key: Option<String>,
    pub custom_llm_url: Option<String>,
    pub custom_llm_api_key: Option<String>,
    pub orchestrator_model: Option<String>,
    pub embedding_api_key: Option<String>,
    pub temperature: Option<f64>,
}

#[async_trait]
pub trait DepartmentRepo: Send + Sync {
    async fn list(&self) -> DbResult<Vec<Department>>;
    async fn create(&self, dept: Department) -> DbResult<Department>;
    async fn update(&self, id: &str, name: Option<&str>, manager_agent_id: Option<Option<&str>>) -> DbResult<Department>;
}

#[async_trait]
pub trait AgentRepo: Send + Sync {
    async fn list(&self, include_inactive: bool) -> DbResult<Vec<Agent>>;
    async fn find_by_id(&self, id: &str) -> DbResult<Option<Agent>>;
    async fn create(&self, agent: Agent) -> DbResult<Agent>;
    async fn update_fields(
        &self,
        id: &str,
        name: Option<&str>,
        title: Option<&str>,
        mission: Option<&str>,
        status: Option<AgentStatus>,
        autonomy_level: Option<i32>,
        department_id: Option<Option<&str>>,
        reports_to: Option<Option<&str>>,
    ) -> DbResult<Agent>;
    async fn set_active(&self, id: &str, active: bool, status: AgentStatus, suspended_reason: Option<&str>) -> DbResult<Agent>;
    async fn update_budget_cap(&self, id: &str, budget_cap_usd: Option<f64>) -> DbResult<Agent>;
    async fn add_cost(&self, id: &str, delta_usd: f64) -> DbResult<Agent>;
    async fn reset_cost(&self, id: &str) -> DbResult<Agent>;
    async fn reset_all_costs(&self) -> DbResult<u64>;
    async fn list_permissions(&self, agent_id: &str) -> DbResult<Vec<AgentToolPermission>>;
    async fn get_permission(&self, agent_id: &str, tool_id: &str) -> DbResult<Option<PermissionLevel>>;
    async fn set_permission(&self, agent_id: &str, tool_id: &str, level: PermissionLevel) -> DbResult<AgentToolPermission>;
    async fn delete_permission(&self, agent_id: &str, tool_id: &str) -> DbResult<()>;
}

#[async_trait]
pub trait ToolRepo: Send + Sync {
    async fn list(&self) -> DbResult<Vec<ToolDefinition>>;
    async fn find_by_id(&self, id: &str) -> DbResult<Option<ToolDefinition>>;
    async fn upsert(&self, tool: ToolDefinition) -> DbResult<ToolDefinition>;
    async fn delete(&self, id: &str) -> DbResult<()>;
}

#[async_trait]
pub trait TaskRepo: Send + Sync {
    async fn list(&self, status: Option<TaskStatus>, exclude_trash: bool) -> DbResult<Vec<Task>>;
    async fn list_by_agent(&self, agent_id: &str) -> DbResult<Vec<Task>>;
    async fn count_trash(&self) -> DbResult<i64>;
    async fn find_by_id(&self, id: &str) -> DbResult<Option<Task>>;
    async fn create(&self, task: NewTask) -> DbResult<Task>;
    async fn claim_next_runnable(&self) -> DbResult<Option<Task>>;
    async fn update_status(
        &self,
        id: &str,
        status: TaskStatus,
        result: Option<&str>,
        completed_at: Option<&str>,
    ) -> DbResult<Task>;
    async fn update_internal_review(
        &self,
        id: &str,
        status: TaskStatus,
        notes: Option<&str>,
        review_needed_by_role: Option<&str>,
    ) -> DbResult<Task>;
    async fn update_deliverable(&self, id: &str, result: &str) -> DbResult<Task>;
    async fn trash_all_non_trash(&self) -> DbResult<u64>;
    async fn empty_trash(&self) -> DbResult<u64>;
    async fn delete(&self, id: &str) -> DbResult<()>;
}

#[async_trait]
pub trait DecisionRepo: Send + Sync {
    async fn list(&self, status: Option<DecisionStatus>) -> DbResult<Vec<DecisionPackage>>;
    async fn find_by_id(&self, id: &str) -> DbResult<Option<DecisionPackage>>;
    async fn create(&self, pkg: NewDecisionPackage) -> DbResult<DecisionPackage>;
    async fn update_status(&self, id: &str, status: DecisionStatus, decided_at: &str) -> DbResult<DecisionPackage>;
}

/// Immutable Audit Log repository: INSERT and SELECT only (no UPDATE or DELETE).
#[async_trait]
pub trait AuditRepo: Send + Sync {
    async fn append(&self, entry: NewAuditLog) -> DbResult<AuditLogEntry>;
    async fn list(&self, agent_id: Option<&str>, task_id: Option<&str>, limit: i64) -> DbResult<Vec<AuditLogEntry>>;
}

#[async_trait]
pub trait FounderRepo: Send + Sync {
    async fn find_by_email(&self, email: &str) -> DbResult<Option<FounderRecord>>;
    async fn find_by_id(&self, id: &str) -> DbResult<Option<FounderRecord>>;
    async fn list_all(&self) -> DbResult<Vec<FounderRecord>>;
    async fn create(&self, id: &str, email: &str, password_hash: &str, role: &str) -> DbResult<FounderRecord>;
    async fn update_role(&self, id: &str, role: &str) -> DbResult<FounderRecord>;
    async fn update_password(&self, id: &str, password_hash: &str) -> DbResult<()>;
    async fn update_totp(&self, id: &str, secret: Option<&str>, enabled: bool) -> DbResult<()>;
    async fn delete(&self, id: &str) -> DbResult<()>;
}

#[async_trait]
pub trait KnowledgeRepo: Send + Sync {
    async fn list_documents(&self) -> DbResult<Vec<KnowledgeDocument>>;
    async fn insert_chunks(&self, chunks: Vec<NewKnowledgeChunk>) -> DbResult<usize>;
    async fn list_all_chunks(&self) -> DbResult<Vec<KnowledgeChunkRecord>>;
    async fn delete_document(&self, document_id: &str) -> DbResult<u64>;
}

#[async_trait]
pub trait SettingsRepo: Send + Sync {
    async fn get(&self) -> DbResult<CompanySettings>;
    async fn get_llm_raw(&self) -> DbResult<LlmSettingsRecord>;
    async fn update(&self, patch: CompanySettingsPatch) -> DbResult<CompanySettings>;
}

#[async_trait]
pub trait LookupRepo: Send + Sync {
    async fn list(&self, category: Option<&str>) -> DbResult<Vec<SystemLookup>>;
    async fn upsert(&self, lookup: SystemLookup) -> DbResult<SystemLookup>;
    async fn delete(&self, id: &str) -> DbResult<()>;
}

#[derive(Clone)]
pub struct Repositories {
    pub departments: Arc<dyn DepartmentRepo>,
    pub agents: Arc<dyn AgentRepo>,
    pub tools: Arc<dyn ToolRepo>,
    pub tasks: Arc<dyn TaskRepo>,
    pub decisions: Arc<dyn DecisionRepo>,
    pub audits: Arc<dyn AuditRepo>,
    pub founders: Arc<dyn FounderRepo>,
    pub knowledge: Arc<dyn KnowledgeRepo>,
    pub settings: Arc<dyn SettingsRepo>,
    pub lookups: Arc<dyn LookupRepo>,
}
