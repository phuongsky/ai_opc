use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use axum_extra::extract::CookieJar;
use opc_core::{verify_jwt, Claims};

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthedUser(pub Claims);

impl FromRequestParts<AppState> for AuthedUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = extract_bearer(&parts.headers)
            .or_else(|| {
                let jar = CookieJar::from_headers(&parts.headers);
                jar.get("ai_opc_token").map(|c| c.value().to_string())
            })
            .ok_or_else(|| ApiError::Unauthorized("Missing authentication token".into()))?;

        let claims = verify_jwt(&token, &state.config.jwt_secret)
            .map_err(|_| ApiError::Unauthorized("Invalid or expired token".into()))?;

        if claims.totp_pending {
            return Err(ApiError::Unauthorized(
                "2FA verification required before accessing this endpoint".into(),
            ));
        }

        Ok(AuthedUser(claims))
    }
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let val = headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
    val.strip_prefix("Bearer ")
        .or_else(|| val.strip_prefix("bearer "))
        .map(|s| s.trim().to_string())
}

pub fn extract_totp_header(headers: &HeaderMap) -> Option<String> {
    headers
        .get("X-TOTP-Code")
        .or_else(|| headers.get("x-totp-code"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
