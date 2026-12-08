use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use opc_core::{
    generate_totp_secret, sign_jwt, verify_jwt, verify_password, verify_totp_code,
};
use opc_types::{AuthUser, RbacRoleId};
use serde::Deserialize;

use crate::error::{ApiError, ApiResult};
use crate::middleware::AuthedUser;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/config", get(get_auth_config))
        .route("/login", post(login))
        .route("/verify-2fa", post(verify_2fa))
        .route("/setup-2fa", post(setup_2fa))
        .route("/enable-2fa", post(enable_2fa))
        .route("/me", get(me))
        .route("/zalo/status", get(zalo_status))
        .route("/status", get(zalo_status))
        .route("/zalo/check-session", get(zalo_check_session))
        .route("/check-session", get(zalo_check_session))
}

async fn get_auth_config(State(state): State<AppState>) -> Json<serde_json::Value> {
    let channels = state.auth_channels.read().await.clone();
    Json(serde_json::json!({
        "googleLoginEnabled": channels["google"].as_bool().unwrap_or(false),
        "googleClientId": "",
        "googleConfigured": false,
        "zaloLoginEnabled": channels["zaloQr"].as_bool().unwrap_or(false),
        "channels": channels
    }))
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<LoginRequest>,
) -> ApiResult<(CookieJar, Json<serde_json::Value>)> {
    let user = state
        .repos
        .founders
        .find_by_email(&body.email)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("Invalid email or password".into()))?;

    if !verify_password(&body.password, &user.password_hash) {
        return Err(ApiError::Unauthorized("Invalid email or password".into()));
    }

    let auth_user = AuthUser {
        id: user.id.clone(),
        email: user.email.clone(),
        role: RbacRoleId::from_str_lossy(&user.role),
        totp_enabled: user.totp_enabled,
    };

    if user.totp_enabled {
        let temp_token = sign_jwt(&auth_user, &state.config.jwt_secret, true, 1)
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        return Ok((
            jar,
            Json(serde_json::json!({
                "status": "2FA_REQUIRED",
                "pendingToken": temp_token,
                "requires2fa": true,
                "tempToken": temp_token,
                "user": auth_user
            })),
        ));
    }

    let token = sign_jwt(&auth_user, &state.config.jwt_secret, false, 24)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let cookie = Cookie::build(("ai_opc_token", token.clone()))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .build();

    Ok((
        jar.add(cookie),
        Json(serde_json::json!({
            "status": "OK",
            "totpEnabled": user.totp_enabled,
            "requires2fa": false,
            "token": token,
            "user": auth_user
        })),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Verify2faRequest {
    pending_token: Option<String>,
    temp_token: Option<String>,
    code: String,
}

async fn verify_2fa(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<Verify2faRequest>,
) -> ApiResult<(CookieJar, Json<serde_json::Value>)> {
    let raw_token = body
        .pending_token
        .or(body.temp_token)
        .ok_or_else(|| ApiError::BadRequest("Missing pendingToken".into()))?;
    let claims = verify_jwt(&raw_token, &state.config.jwt_secret)
        .map_err(|_| ApiError::Unauthorized("Invalid temporary token".into()))?;
    let user = state
        .repos
        .founders
        .find_by_id(&claims.sub)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("User not found".into()))?;

    let secret = user
        .totp_secret
        .as_deref()
        .ok_or_else(|| ApiError::BadRequest("2FA is not configured".into()))?;

    let valid = verify_totp_code(secret, &body.code)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    if !valid {
        return Err(ApiError::Unauthorized("Invalid 2FA code".into()));
    }

    let auth_user = AuthUser {
        id: user.id,
        email: user.email,
        role: RbacRoleId::from_str_lossy(&user.role),
        totp_enabled: user.totp_enabled,
    };
    let token = sign_jwt(&auth_user, &state.config.jwt_secret, false, 24)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let cookie = Cookie::build(("ai_opc_token", token.clone()))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .build();

    Ok((
        jar.add(cookie),
        Json(serde_json::json!({
            "token": token,
            "user": auth_user
        })),
    ))
}

async fn setup_2fa(
    State(state): State<AppState>,
    AuthedUser(claims): AuthedUser,
) -> ApiResult<Json<serde_json::Value>> {
    let (secret, otpauth_url) =
        generate_totp_secret(&claims.email).map_err(|e| ApiError::Internal(e.to_string()))?;
    state
        .repos
        .founders
        .update_totp(&claims.sub, Some(&secret), false)
        .await?;
    Ok(Json(serde_json::json!({
        "secret": secret,
        "otpauthUrl": otpauth_url
    })))
}

#[derive(Deserialize)]
struct Enable2faRequest {
    code: String,
}

async fn enable_2fa(
    State(state): State<AppState>,
    AuthedUser(claims): AuthedUser,
    Json(body): Json<Enable2faRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = state
        .repos
        .founders
        .find_by_id(&claims.sub)
        .await?
        .ok_or_else(|| ApiError::NotFound("User not found".into()))?;
    let secret = user
        .totp_secret
        .as_deref()
        .ok_or_else(|| ApiError::BadRequest("Run setup-2fa first".into()))?;
    let valid = verify_totp_code(secret, &body.code)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    if !valid {
        return Err(ApiError::BadRequest("Invalid TOTP code".into()));
    }
    state
        .repos
        .founders
        .update_totp(&claims.sub, Some(secret), true)
        .await?;
    Ok(Json(serde_json::json!({ "enabled": true })))
}

async fn me(
    State(state): State<AppState>,
    AuthedUser(claims): AuthedUser,
) -> ApiResult<Json<AuthUser>> {
    let user = state
        .repos
        .founders
        .find_by_id(&claims.sub)
        .await?
        .ok_or_else(|| ApiError::NotFound("User not found".into()))?;
    Ok(Json(AuthUser {
        id: user.id,
        email: user.email,
        role: RbacRoleId::from_str_lossy(&user.role),
        totp_enabled: user.totp_enabled,
    }))
}

async fn zalo_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "connected": state.config.integrations.zalo_sidecar_url.is_some(),
        "mode": "sidecar"
    }))
}

async fn zalo_check_session(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "authenticated": false,
        "sidecarConfigured": state.config.integrations.zalo_sidecar_url.is_some()
    }))
}
