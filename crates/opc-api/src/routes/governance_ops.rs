use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use opc_db::NewKnowledgeChunk;
use opc_integrations::chunk_text;
use opc_llm::{cosine_similarity, local_embed};
use opc_types::{KnowledgeSearchResult, RiskLevel, ToolDefinition};
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::AuthedUser;
use crate::state::AppState;

// ---- /api/tools ----------------------------------------------------------

pub fn tools_router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_tools).post(upsert_tool))
        .route("/{id}", get(get_tool).patch(patch_tool).delete(delete_tool))
}

async fn list_tools(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let tools = state.repos.tools.list().await?;
    Ok(Json(serde_json::to_value(tools).unwrap_or_default()))
}

async fn get_tool(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let tool = state
        .repos
        .tools
        .find_by_id(&id)
        .await?
        .ok_or_else(|| ApiError::NotFound(format!("Tool {id}")))?;
    Ok(Json(serde_json::to_value(tool).unwrap_or_default()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolReq {
    id: String,
    name: String,
    description: Option<String>,
    risk_level: RiskLevel,
    requires_approval: Option<bool>,
}

async fn upsert_tool(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<ToolReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let tool = ToolDefinition {
        id: body.id,
        name: body.name,
        description: body.description,
        risk_level: body.risk_level,
        requires_approval: body.requires_approval.unwrap_or(false),
    };
    let saved = state.repos.tools.upsert(tool).await?;
    Ok(Json(serde_json::json!({ "tool": saved })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PatchToolReq {
    name: Option<String>,
    description: Option<String>,
    risk_level: Option<RiskLevel>,
    requires_approval: Option<bool>,
}

async fn patch_tool(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
    Json(body): Json<PatchToolReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut tool = state
        .repos
        .tools
        .find_by_id(&id)
        .await?
        .ok_or_else(|| ApiError::NotFound(format!("Tool {id}")))?;
    if let Some(n) = body.name {
        tool.name = n;
    }
    if let Some(d) = body.description {
        tool.description = Some(d);
    }
    if let Some(r) = body.risk_level {
        tool.risk_level = r;
    }
    if let Some(req) = body.requires_approval {
        tool.requires_approval = req;
    }
    let saved = state.repos.tools.upsert(tool).await?;
    Ok(Json(serde_json::json!({ "tool": saved })))
}

async fn delete_tool(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    state.repos.tools.delete(&id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ---- /api/audit-logs (Immutable: GET only) -------------------------------

pub fn audit_logs_router() -> Router<AppState> {
    Router::new().route("/", get(list_audit_logs))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditQuery {
    agent_id: Option<String>,
    task_id: Option<String>,
    limit: Option<i64>,
}

async fn list_audit_logs(
    State(state): State<AppState>,
    _user: AuthedUser,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let logs = state
        .repos
        .audits
        .list(
            q.agent_id.as_deref(),
            q.task_id.as_deref(),
            q.limit.unwrap_or(100),
        )
        .await?;
    Ok(Json(serde_json::to_value(logs).unwrap_or_default()))
}

// ---- /api/knowledge ------------------------------------------------------

pub fn knowledge_router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_knowledge).post(ingest_knowledge))
        .route("/parse-file", post(parse_file))
        .route("/search", get(search_knowledge))
        .route("/{documentId}", delete(delete_knowledge))
}

async fn list_knowledge(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let documents = state.repos.knowledge.list_documents().await?;
    Ok(Json(serde_json::to_value(documents).unwrap_or_default()))
}

#[derive(Deserialize)]
struct ParseFileReq {
    content: Option<String>,
    title: Option<String>,
}

async fn parse_file(
    _user: AuthedUser,
    Json(body): Json<ParseFileReq>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "title": body.title.unwrap_or_else(|| "Untitled".into()),
        "text": body.content.unwrap_or_default()
    }))
}

#[derive(Deserialize)]
struct IngestReq {
    title: String,
    content: String,
    source: Option<String>,
}

async fn ingest_knowledge(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<IngestReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let doc_id = format!("doc_{}", &Uuid::new_v4().to_string()[..8]);
    let chunks = chunk_text(&body.content, 800, 120)
        .into_iter()
        .map(|c| NewKnowledgeChunk {
            id: Uuid::new_v4().to_string(),
            document_id: doc_id.clone(),
            title: body.title.clone(),
            embedding: local_embed(&c),
            content: c,
            source: body.source.clone(),
        })
        .collect::<Vec<_>>();
    let count = state.repos.knowledge.insert_chunks(chunks).await?;
    Ok(Json(serde_json::json!({
        "documentId": doc_id,
        "chunkCount": count
    })))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
}

async fn search_knowledge(
    State(state): State<AppState>,
    _user: AuthedUser,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let text = q.q.or(q.query).unwrap_or_default();
    let top_k = q.limit.unwrap_or(5);
    let q_vec = local_embed(&text);
    let chunks = state.repos.knowledge.list_all_chunks().await?;
    let mut results: Vec<KnowledgeSearchResult> = chunks
        .into_iter()
        .map(|c| KnowledgeSearchResult {
            title: c.title,
            content: c.content,
            source: c.source,
            score: cosine_similarity(&q_vec, &c.embedding),
        })
        .collect();
    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(top_k);
    Ok(Json(serde_json::to_value(results).unwrap_or_default()))
}

async fn delete_knowledge(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(doc_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let deleted = state.repos.knowledge.delete_document(&doc_id).await?;
    Ok(Json(serde_json::json!({ "deleted": deleted })))
}

// ---- /api/onboarding -----------------------------------------------------

pub fn onboarding_router() -> Router<AppState> {
    Router::new()
        .route("/status", get(onboarding_status))
        .route("/generate-plan", post(generate_plan))
        .route("/apply-plan", post(apply_plan))
}

async fn onboarding_status(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let agents = state.repos.agents.list(false).await?;
    let depts = state.repos.departments.list().await?;
    Ok(Json(serde_json::json!({
        "needsOnboarding": agents.len() <= 1,
        "completed": !agents.is_empty() && !depts.is_empty(),
        "agentCount": agents.len(),
        "departmentCount": depts.len()
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnboardingPlanReq {
    company_name: Option<String>,
    industry: Option<String>,
}

async fn generate_plan(
    _user: AuthedUser,
    Json(body): Json<OnboardingPlanReq>,
) -> Json<serde_json::Value> {
    let name = body.company_name.unwrap_or_else(|| "My Company".into());
    let industry = body.industry.unwrap_or_else(|| "Operations".into());
    Json(serde_json::json!({
        "companyName": name,
        "industry": industry,
        "departments": [
            { "id": "dept_exec", "name": "Executive & Strategy" },
            { "id": "dept_ops", "name": "Operations" }
        ]
    }))
}

async fn apply_plan(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(_body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    opc_db::seed_defaults(&state.repos).await?;
    Ok(Json(serde_json::json!({ "applied": true })))
}
