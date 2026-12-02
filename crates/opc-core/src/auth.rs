use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use opc_types::{AuthUser, RbacRoleId};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use totp_rs::{Algorithm, Secret, TOTP};

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Invalid credentials")]
    InvalidCredentials,
    #[error("JWT error: {0}")]
    Jwt(#[from] jsonwebtoken::errors::Error),
    #[error("TOTP error: {0}")]
    Totp(String),
    #[error("Password hash error: {0}")]
    Hash(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub role: String,
    pub totp_pending: bool,
    pub exp: usize,
}

pub fn sign_jwt(
    user: &AuthUser,
    secret: &str,
    totp_pending: bool,
    ttl_hours: i64,
) -> Result<String, AuthError> {
    let exp = (Utc::now() + Duration::hours(ttl_hours)).timestamp() as usize;
    let claims = Claims {
        sub: user.id.clone(),
        email: user.email.clone(),
        role: user.role.as_str().to_string(),
        totp_pending,
        exp,
    };
    Ok(encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )?)
}

pub fn verify_jwt(token: &str, secret: &str) -> Result<Claims, AuthError> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )?;
    Ok(data.claims)
}

pub fn hash_password(password: &str) -> Result<String, AuthError> {
    bcrypt::hash(password, bcrypt::DEFAULT_COST).map_err(|e| AuthError::Hash(e.to_string()))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    bcrypt::verify(password, hash).unwrap_or(false)
}

pub fn generate_totp_secret(email: &str) -> Result<(String, String), AuthError> {
    let secret = Secret::generate_secret();
    let secret_b32 = secret.to_encoded().to_string();
    let totp = TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        secret
            .to_bytes()
            .map_err(|e| AuthError::Totp(e.to_string()))?,
        Some("AI-OPC".to_string()),
        email.to_string(),
    )
    .map_err(|e| AuthError::Totp(e.to_string()))?;

    Ok((secret_b32, totp.get_url()))
}

pub fn verify_totp_code(secret_b32: &str, code: &str) -> Result<bool, AuthError> {
    let secret = Secret::Encoded(secret_b32.to_string())
        .to_bytes()
        .map_err(|e| AuthError::Totp(e.to_string()))?;
    let totp = TOTP::new(Algorithm::SHA1, 6, 1, 30, secret, None, String::new())
        .map_err(|e| AuthError::Totp(e.to_string()))?;
    Ok(totp.check_current(code.trim()).unwrap_or(false))
}

pub fn default_rbac_matrix() -> serde_json::Value {
    serde_json::json!({
        "roles": [
            { "id": "founder", "name": "Founder", "nameVi": "Nhà sáng lập", "badge": "FOUNDER", "isImmutableAdmin": true },
            { "id": "manager", "name": "Manager", "nameVi": "Quản lý", "badge": "MANAGER" },
            { "id": "operator", "name": "Operator", "nameVi": "Vận hành", "badge": "OPERATOR" },
            { "id": "viewer", "name": "Viewer", "nameVi": "Xem", "badge": "VIEWER" }
        ],
        "permissions": {
            "founder": { "cockpit_kanban": true, "agent_management": true, "decision_approval": true, "knowledge_lookups": true, "company_settings": true, "audit_console_logs": true, "security_2fa": true },
            "manager": { "cockpit_kanban": true, "agent_management": true, "decision_approval": true, "knowledge_lookups": true, "company_settings": false, "audit_console_logs": true, "security_2fa": false },
            "operator": { "cockpit_kanban": true, "agent_management": false, "decision_approval": false, "knowledge_lookups": true, "company_settings": false, "audit_console_logs": false, "security_2fa": false },
            "viewer": { "cockpit_kanban": true, "agent_management": false, "decision_approval": false, "knowledge_lookups": false, "company_settings": false, "audit_console_logs": false, "security_2fa": false }
        }
    })
}

pub fn role_from_claims(claims: &Claims) -> RbacRoleId {
    RbacRoleId::from_str_lossy(&claims.role)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_roundtrip_works() {
        let user = AuthUser {
            id: "founder_1".into(),
            email: "founder@aiopc.local".into(),
            role: RbacRoleId::Founder,
            totp_enabled: false,
        };
        let tok = sign_jwt(&user, "test-secret", false, 24).unwrap();
        let claims = verify_jwt(&tok, "test-secret").unwrap();
        assert_eq!(claims.sub, "founder_1");
        assert_eq!(claims.role, "founder");
    }
}
