use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use opc_api::build_router;
use opc_api::config::AppConfig;
use opc_api::state::AppState;
use opc_db::{bootstrap_founder, connect, seed_defaults};
use opc_types::{PermissionLevel, ToolExecutionStatus};
use tower::ServiceExt;

async fn setup_app() -> (axum::Router, AppState) {
    let mut cfg = AppConfig::from_env().unwrap();
    cfg.db_provider = "sqlite".into();
    cfg.database_url = "sqlite::memory:".into();
    cfg.jwt_secret = "test-contract-secret".into();
    cfg.founder_email = "founder@test.local".into();
    cfg.founder_password = "Password123!".into();

    let repos = connect(&cfg.db_provider, &cfg.database_url).await.unwrap();
    seed_defaults(&repos).await.unwrap();
    bootstrap_founder(&repos, &cfg.founder_email, &cfg.founder_password)
        .await
        .unwrap();

    let state = AppState::new(cfg, repos).await;
    let router = build_router(state.clone());
    (router, state)
}

async fn json_body(resp: axum::response::Response) -> serde_json::Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

#[tokio::test]
async fn full_api_contract_and_governance_flow() {
    let (app, state) = setup_app().await;

    // 1. Health check (public)
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["engine"], "rust");

    // 2. Unauthenticated access to /api/tasks is rejected
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/tasks")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 3. Login -> JWT
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "email": "founder@test.local",
                        "password": "Password123!"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let login_json = json_body(resp).await;
    let token = login_json["token"].as_str().unwrap().to_string();
    let auth_header = format!("Bearer {token}");

    // 4. /api/auth/me
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("authorization", &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let me = json_body(resp).await;
    assert_eq!(me["email"], "founder@test.local");

    // 5. Execute /goal command
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/commands")
                .header("authorization", &auth_header)
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({ "command": "/goal Launch Rust backend" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cmd_json = json_body(resp).await;
    assert_eq!(cmd_json["ok"], true);

    // 6. List tasks
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/tasks")
                .header("authorization", &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let tasks_json = json_body(resp).await;
    assert!(!tasks_json.as_array().unwrap().is_empty());

    // 7. Knowledge ingest + search
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/knowledge")
                .header("authorization", &auth_header)
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "title": "Hotel Policy",
                        "content": "Check-in starts at 14:00 and check-out is before 12:00."
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/knowledge/search?q=check-in")
                .header("authorization", &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let search_json = json_body(resp).await;
    assert_eq!(search_json[0]["title"], "Hotel Policy");

    // 8. Governance ToolGateway: high-risk tool requires approval -> creates DecisionPackage + AuditLog
    state
        .repos
        .agents
        .set_permission("agent_coo", "write_external_db", PermissionLevel::L5)
        .await
        .unwrap();
    let gw_res = state
        .gateway
        .execute_tool(
            "agent_coo",
            None,
            "write_external_db",
            serde_json::json!({ "table": "bookings" }),
            false,
        )
        .await;
    assert_eq!(gw_res.status, ToolExecutionStatus::AwaitingApproval);
    assert!(gw_res.decision_package_id.is_some());

    // 9. Governance ToolGateway: unpermitted tool is blocked
    let blocked = state
        .gateway
        .execute_tool("agent_coo", None, "nonexistent_tool", serde_json::json!({}), false)
        .await;
    assert_eq!(blocked.status, ToolExecutionStatus::Failed);

    // 10. Audit logs recorded both events (GET only)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/audit-logs")
                .header("authorization", &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let audits = json_body(resp).await;
    assert!(audits.as_array().unwrap().len() >= 2);
}
