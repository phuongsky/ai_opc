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
            { "id": "founder", "name": "Founder", "nameVi": "Nhà sáng lập", "description": "Full system control", "descriptionVi": "Toàn quyền hệ thống", "badge": "FOUNDER", "isImmutableAdmin": true },
            { "id": "manager", "name": "Manager", "nameVi": "Quản lý", "description": "Manage operations and approvals", "descriptionVi": "Quản lý vận hành và duyệt quyết định", "badge": "MANAGER" },
            { "id": "operator", "name": "Operator", "nameVi": "Vận hành", "description": "Run tasks and knowledge", "descriptionVi": "Thực thi tác vụ và tri thức", "badge": "OPERATOR" },
            { "id": "viewer", "name": "Viewer", "nameVi": "Xem", "description": "Read-only cockpit view", "descriptionVi": "Chỉ xem bảng điều khiển", "badge": "VIEWER" }
        ],
        "modules": [
            { "id": "cockpit_kanban", "name": "Cockpit & Kanban", "nameVi": "Bảng điều khiển & Kanban", "description": "View and manage tasks", "descriptionVi": "Xem và quản lý tác vụ", "category": "operations" },
            { "id": "agent_management", "name": "Agent Management", "nameVi": "Quản lý Agent", "description": "Hire, configure, and control agents", "descriptionVi": "Tuyển dụng và điều khiển Agent", "category": "operations" },
            { "id": "decision_approval", "name": "Decision Approval", "nameVi": "Duyệt quyết định", "description": "Approve or reject high-risk actions", "descriptionVi": "Phê duyệt quyết định rủi ro cao", "category": "governance" },
            { "id": "knowledge_lookups", "name": "Knowledge & Lookups", "nameVi": "Tri thức & Quy ước", "description": "Manage knowledge base and lookups", "descriptionVi": "Quản lý tri thức và bảng quy ước", "category": "operations" },
            { "id": "company_settings", "name": "Company Settings", "nameVi": "Cài đặt công ty", "description": "Configure LLM, budget, datasource", "descriptionVi": "Cấu hình LLM, ngân sách, nguồn dữ liệu", "category": "infrastructure" },
            { "id": "audit_console_logs", "name": "Audit & Console Logs", "nameVi": "Nhật ký kiểm toán", "description": "View immutable audit logs", "descriptionVi": "Xem nhật ký kiểm toán bất biến", "category": "governance" },
            { "id": "security_2fa", "name": "Security & 2FA", "nameVi": "Bảo mật & 2FA", "description": "Configure TOTP and accounts", "descriptionVi": "Cấu hình 2FA và tài khoản", "category": "infrastructure" }
        ],
        "commands": [
            { "id": "do", "command": "/do", "prefix": "/do", "name": "Execute Task", "nameVi": "Thực thi ngay", "description": "Assign a direct task", "descriptionVi": "Giao tác vụ trực tiếp", "category": "dispatch" },
            { "id": "goal", "command": "/goal", "prefix": "/goal", "name": "Set Goal", "nameVi": "Đặt mục tiêu", "description": "Decompose goal into subtasks", "descriptionVi": "Phân rã mục tiêu thành tác vụ con", "category": "dispatch" },
            { "id": "plan", "command": "/plan", "prefix": "/plan", "name": "Plan", "nameVi": "Lập kế hoạch", "description": "Create execution plan", "descriptionVi": "Lập kế hoạch thực thi", "category": "dispatch" },
            { "id": "analyze", "command": "/analyze", "prefix": "/analyze", "name": "Analyze", "nameVi": "Phân tích", "description": "Run analysis task", "descriptionVi": "Chạy tác vụ phân tích", "category": "dispatch" },
            { "id": "hire", "command": "/hire", "prefix": "/hire", "name": "Hire Agent", "nameVi": "Tuyển Agent", "description": "Create a new AI agent", "descriptionVi": "Tuyển thêm Agent AI mới", "category": "governance" },
            { "id": "status", "command": "/status", "prefix": "/status", "name": "Status", "nameVi": "Trạng thái", "description": "Check company status", "descriptionVi": "Xem trạng thái hệ thống", "category": "navigation" },
            { "id": "report", "command": "/report", "prefix": "/report", "name": "Report", "nameVi": "Báo cáo", "description": "Generate executive report", "descriptionVi": "Xuất báo cáo tổng hợp", "category": "dispatch" },
            { "id": "stop", "command": "/stop", "prefix": "/stop", "name": "Emergency Stop", "nameVi": "Dừng khẩn cấp", "description": "Suspend all active agents", "descriptionVi": "Tạm dừng toàn bộ Agent", "danger": true, "category": "governance" }
        ],
        "permissions": {
            "founder": { "cockpit_kanban": true, "agent_management": true, "decision_approval": true, "knowledge_lookups": true, "company_settings": true, "audit_console_logs": true, "security_2fa": true },
            "manager": { "cockpit_kanban": true, "agent_management": true, "decision_approval": true, "knowledge_lookups": true, "company_settings": false, "audit_console_logs": true, "security_2fa": false },
            "operator": { "cockpit_kanban": true, "agent_management": false, "decision_approval": false, "knowledge_lookups": true, "company_settings": false, "audit_console_logs": false, "security_2fa": false },
            "viewer": { "cockpit_kanban": true, "agent_management": false, "decision_approval": false, "knowledge_lookups": false, "company_settings": false, "audit_console_logs": false, "security_2fa": false }
        },
        "agentPermissions": {
            "founder": {},
            "manager": {},
            "operator": {},
            "viewer": {}
        },
        "commandPermissions": {
            "founder": { "do": true, "goal": true, "plan": true, "analyze": true, "hire": true, "status": true, "report": true, "stop": true, "settings": true, "knowledge": true, "audit": true, "security": true },
            "manager": { "do": true, "goal": true, "plan": true, "analyze": true, "hire": false, "status": true, "report": true, "stop": false, "settings": false, "knowledge": true, "audit": true, "security": false },
            "operator": { "do": true, "goal": false, "plan": false, "analyze": true, "hire": false, "status": true, "report": true, "stop": false, "settings": false, "knowledge": true, "audit": false, "security": false },
            "viewer": { "do": false, "goal": false, "plan": false, "analyze": false, "hire": false, "status": true, "report": false, "stop": false, "settings": false, "knowledge": false, "audit": false, "security": false }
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
