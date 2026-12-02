use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use opc_core::{default_rbac_matrix, hash_password};
use opc_db::CompanySettingsPatch;
use opc_integrations::validate_external_db_config;
use opc_llm::resolve_provider;
use opc_types::{ExternalDbConfig, NotificationPreferences, SystemLookup};
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::AuthedUser;
use crate::state::AppState;

// ---- /api/settings -------------------------------------------------------

pub fn settings_router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_settings).put(update_settings))
        .route("/llm", get(get_llm_settings).put(update_llm_settings))
        .route("/llm/reset", post(reset_llm_settings))
        .route("/test-llm", post(test_llm))
        .route("/reset-company-cost", post(reset_company_cost))
        .route("/lookups", get(list_lookups).post(create_lookup))
        .route("/lookups/{id}", put(update_lookup).delete(delete_lookup))
        .route("/lookups/reset-defaults", post(reset_lookups))
        .route("/logs", get(get_logs).delete(clear_logs))
        .route("/rbac", get(get_rbac).put(update_rbac))
        .route("/rbac/reset-defaults", post(reset_rbac))
        .route("/datasource", get(get_datasource).put(update_datasource))
        .route("/datasource/test", post(test_datasource))
        .route("/auth-channels", get(get_auth_channels).put(update_auth_channels))
        .route("/cockpit-nav", get(get_cockpit_nav).put(update_cockpit_nav))
        .route("/accounts", get(list_accounts).post(create_account))
        .route("/accounts/{id}", put(update_account).delete(delete_account))
        .route("/accounts/{id}/password", put(update_account_password))
}

async fn get_settings(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let settings = state.repos.settings.get().await?;
    Ok(Json(serde_json::json!({
        "monthlyBudgetCapUsd": settings.monthly_budget_cap_usd
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateSettingsReq {
    monthly_budget_cap_usd: Option<f64>,
}

async fn update_settings(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<UpdateSettingsReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let updated = state
        .repos
        .settings
        .update(CompanySettingsPatch {
            monthly_budget_cap_usd: Some(body.monthly_budget_cap_usd),
            ..Default::default()
        })
        .await?;
    Ok(Json(serde_json::json!({ "settings": updated })))
}

async fn get_llm_settings(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let cfg = state.llm_cfg.read().await.clone();
    Ok(Json(serde_json::json!({
        "llmProvider": cfg.forced_provider,
        "orchestratorModel": cfg.orchestrator_model,
        "customLlmUrl": cfg.custom_llm_url,
        "temperature": cfg.temperature,
        "hasGeminiKey": cfg.gemini_api_key.as_deref().is_some_and(|s| !s.is_empty()),
        "hasOpenaiKey": cfg.openai_api_key.as_deref().is_some_and(|s| !s.is_empty()),
        "hasAnthropicKey": cfg.anthropic_api_key.as_deref().is_some_and(|s| !s.is_empty()),
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateLlmReq {
    llm_provider: Option<String>,
    gemini_api_key: Option<String>,
    openai_api_key: Option<String>,
    anthropic_api_key: Option<String>,
    custom_llm_url: Option<String>,
    custom_llm_api_key: Option<String>,
    orchestrator_model: Option<String>,
    temperature: Option<f64>,
}

async fn update_llm_settings(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<UpdateLlmReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let patch = CompanySettingsPatch {
        llm_provider: body.llm_provider.clone().map(Some),
        gemini_api_key: body.gemini_api_key.clone().map(Some),
        openai_api_key: body.openai_api_key.clone().map(Some),
        anthropic_api_key: body.anthropic_api_key.clone().map(Some),
        custom_llm_url: body.custom_llm_url.clone().map(Some),
        custom_llm_api_key: body.custom_llm_api_key.clone().map(Some),
        orchestrator_model: body.orchestrator_model.clone().map(Some),
        temperature: body.temperature.map(Some),
        ..Default::default()
    };
    let updated = state.repos.settings.update(patch).await?;

    let mut cfg = state.llm_cfg.write().await;
    if let Some(p) = body.llm_provider {
        cfg.forced_provider = Some(p);
    }
    if let Some(k) = body.gemini_api_key {
        cfg.gemini_api_key = Some(k);
    }
    if let Some(k) = body.openai_api_key {
        cfg.openai_api_key = Some(k);
    }
    if let Some(k) = body.anthropic_api_key {
        cfg.anthropic_api_key = Some(k);
    }
    if let Some(u) = body.custom_llm_url {
        cfg.custom_llm_url = Some(u);
    }
    if let Some(k) = body.custom_llm_api_key {
        cfg.custom_llm_api_key = Some(k);
    }
    if let Some(m) = body.orchestrator_model {
        cfg.orchestrator_model = Some(m);
    }
    if let Some(t) = body.temperature {
        cfg.temperature = t;
    }

    Ok(Json(serde_json::json!({ "settings": updated })))
}

async fn reset_llm_settings(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let mut cfg = state.llm_cfg.write().await;
    *cfg = state.config.llm.clone();
    Ok(Json(serde_json::json!({ "reset": true })))
}

async fn test_llm(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let cfg = state.llm_cfg.read().await.clone();
    let provider = resolve_provider(&cfg).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let resp = provider
        .complete("You are a health check.", "Reply with OK.", None, 0.0)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "provider": provider.name(),
        "model": resp.model,
        "reply": resp.text
    })))
}

async fn reset_company_cost(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let affected = state.repos.agents.reset_all_costs().await?;
    Ok(Json(serde_json::json!({ "resetAgents": affected })))
}

async fn list_lookups(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let items = state.repos.lookups.list(None).await?;
    Ok(Json(serde_json::json!({ "items": items, "toolDescription": "" })))
}

async fn create_lookup(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(mut body): Json<SystemLookup>,
) -> ApiResult<Json<serde_json::Value>> {
    if body.id.is_empty() {
        body.id = Uuid::new_v4().to_string();
    }
    let saved = state.repos.lookups.upsert(body).await?;
    Ok(Json(serde_json::json!({ "lookup": saved })))
}

async fn update_lookup(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
    Json(mut body): Json<SystemLookup>,
) -> ApiResult<Json<serde_json::Value>> {
    body.id = id;
    let saved = state.repos.lookups.upsert(body).await?;
    Ok(Json(serde_json::json!({ "lookup": saved })))
}

async fn delete_lookup(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    state.repos.lookups.delete(&id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

async fn reset_lookups(_user: AuthedUser) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "reset": true }))
}

async fn get_logs(State(state): State<AppState>, _user: AuthedUser) -> Json<serde_json::Value> {
    let logs = state.system_logs.read().await;
    let vec: Vec<_> = logs.iter().cloned().collect();
    Json(serde_json::json!({ "logs": vec }))
}

async fn clear_logs(State(state): State<AppState>, _user: AuthedUser) -> Json<serde_json::Value> {
    state.system_logs.write().await.clear();
    Json(serde_json::json!({ "cleared": true }))
}

async fn get_rbac(State(state): State<AppState>, _user: AuthedUser) -> Json<serde_json::Value> {
    let matrix = state.rbac_matrix.read().await.clone();
    Json(matrix)
}

async fn update_rbac(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    *state.rbac_matrix.write().await = body.clone();
    Json(body)
}

async fn reset_rbac(State(state): State<AppState>, _user: AuthedUser) -> Json<serde_json::Value> {
    let m = default_rbac_matrix();
    *state.rbac_matrix.write().await = m.clone();
    Json(m)
}

async fn get_datasource(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> Json<serde_json::Value> {
    let ds = state.external_db.read().await.clone();
    match ds {
        Some(cfg) => Json(serde_json::to_value(cfg).unwrap_or_default()),
        None => Json(serde_json::json!({
            "engine": "sqlserver",
            "host": "",
            "port": 1433,
            "database": "",
            "user": "",
            "encrypt": false,
            "trustServerCertificate": true,
            "isConfigured": false
        })),
    }
}

async fn update_datasource(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<ExternalDbConfig>,
) -> Json<serde_json::Value> {
    *state.external_db.write().await = Some(body.clone());
    Json(serde_json::json!({ "datasource": body }))
}

async fn test_datasource(
    _user: AuthedUser,
    Json(body): Json<ExternalDbConfig>,
) -> Json<serde_json::Value> {
    let res = validate_external_db_config(&body);
    Json(serde_json::to_value(res).unwrap_or_default())
}

async fn get_auth_channels(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> Json<serde_json::Value> {
    Json(state.auth_channels.read().await.clone())
}

async fn update_auth_channels(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    *state.auth_channels.write().await = body.clone();
    Json(body)
}

async fn get_cockpit_nav(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> Json<serde_json::Value> {
    Json(state.cockpit_nav.read().await.clone())
}

async fn update_cockpit_nav(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    *state.cockpit_nav.write().await = body.clone();
    Json(body)
}

async fn list_accounts(
    State(state): State<AppState>,
    _user: AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let users = state.repos.founders.list_all().await?;
    let safe: Vec<_> = users
        .into_iter()
        .map(|u| {
            serde_json::json!({
                "id": u.id,
                "email": u.email,
                "role": u.role,
                "totpEnabled": u.totp_enabled,
                "isPrimaryFounder": u.id == "founder_1",
                "createdAt": u.created_at
            })
        })
        .collect();
    Ok(Json(serde_json::to_value(safe).unwrap_or_default()))
}

#[derive(Deserialize)]
struct CreateAccountReq {
    email: String,
    password: String,
    role: Option<String>,
}

async fn create_account(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<CreateAccountReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let hash = hash_password(&body.password).map_err(|e| ApiError::Internal(e.to_string()))?;
    let id = format!("user_{}", &Uuid::new_v4().to_string()[..8]);
    let role = body.role.unwrap_or_else(|| "operator".into());
    let created = state
        .repos
        .founders
        .create(&id, &body.email, &hash, &role)
        .await?;
    Ok(Json(serde_json::json!({
        "account": {
            "id": created.id,
            "email": created.email,
            "role": created.role,
            "totpEnabled": created.totp_enabled
        }
    })))
}

#[derive(Deserialize)]
struct UpdateAccountReq {
    role: String,
}

async fn update_account(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
    Json(body): Json<UpdateAccountReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let updated = state.repos.founders.update_role(&id, &body.role).await?;
    Ok(Json(serde_json::json!({
        "account": { "id": updated.id, "email": updated.email, "role": updated.role }
    })))
}

#[derive(Deserialize)]
struct UpdatePasswordReq {
    password: String,
}

async fn update_account_password(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
    Json(body): Json<UpdatePasswordReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let hash = hash_password(&body.password).map_err(|e| ApiError::Internal(e.to_string()))?;
    state.repos.founders.update_password(&id, &hash).await?;
    Ok(Json(serde_json::json!({ "updated": true })))
}

async fn delete_account(
    State(state): State<AppState>,
    _user: AuthedUser,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    state.repos.founders.delete(&id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ---- /api/notifications --------------------------------------------------

pub fn notifications_router() -> Router<AppState> {
    Router::new()
        .route("/status", get(notif_status))
        .route("/preferences", get(get_prefs).put(put_prefs))
        .route("/reset", post(reset_prefs))
        .route("/farewell", post(send_farewell))
        .route("/test", post(test_notif))
}

async fn notif_status(State(state): State<AppState>, _user: AuthedUser) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "telegramConfigured": state.config.integrations.telegram_bot_token.is_some(),
        "zaloBotConfigured": state.config.integrations.zalo_bot_token.is_some(),
        "zaloSidecarConfigured": state.config.integrations.zalo_sidecar_url.is_some()
    }))
}

async fn get_prefs(State(state): State<AppState>, _user: AuthedUser) -> Json<NotificationPreferences> {
    Json(state.notification_prefs.read().await.clone())
}

async fn put_prefs(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<NotificationPreferences>,
) -> Json<NotificationPreferences> {
    *state.notification_prefs.write().await = body.clone();
    Json(body)
}

async fn reset_prefs(State(state): State<AppState>, _user: AuthedUser) -> Json<NotificationPreferences> {
    let def = NotificationPreferences::default();
    *state.notification_prefs.write().await = def.clone();
    Json(def)
}

async fn send_farewell(_user: AuthedUser) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "sent": true }))
}

#[derive(Deserialize)]
struct TestNotifReq {
    message: Option<String>,
}

async fn test_notif(
    State(state): State<AppState>,
    _user: AuthedUser,
    Json(body): Json<TestNotifReq>,
) -> Json<serde_json::Value> {
    let prefs = state.notification_prefs.read().await.clone();
    let msg = body.message.unwrap_or_else(|| "AI-OPC test notification".into());
    let results = state.notifier.dispatch(&prefs, &msg).await;
    Json(serde_json::json!({ "results": results }))
}
