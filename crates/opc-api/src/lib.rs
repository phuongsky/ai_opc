pub mod config;
pub mod error;
pub mod middleware;
pub mod routes;
pub mod state;
pub mod ws;

use axum::extract::State;
use axum::http::{header, HeaderValue, Method};
use axum::routing::get;
use axum::{Json, Router};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn build_router(state: AppState) -> Router {
    let cors_origin = state.config.cors_origin.clone();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            let Ok(s) = origin.to_str() else {
                return false;
            };
            s == cors_origin
                || s.starts_with("http://localhost")
                || s.starts_with("http://127.0.0.1")
                || s.starts_with("tauri://")
                || s.starts_with("http://tauri.localhost")
        }))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::HeaderName::from_static("x-totp-code"),
        ]);

    let exports_dir = state.config.exports_dir.clone();

    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws::ws_handler))
        .nest_service("/api/reports/download", ServeDir::new(&exports_dir))
        .nest_service("/exports", ServeDir::new(&exports_dir))
        .nest("/api/auth", routes::auth::router())
        .nest("/api/zalo", routes::auth::router())
        .nest("/api/commands", routes::core_ops::commands_router())
        .nest("/api/decisions", routes::core_ops::decisions_router())
        .nest("/api/agents", routes::core_ops::agents_router())
        .nest("/api/departments", routes::core_ops::departments_router())
        .nest("/api/tasks", routes::core_ops::tasks_router())
        .nest("/api/tools", routes::governance_ops::tools_router())
        .nest("/api/audit-logs", routes::governance_ops::audit_logs_router())
        .nest("/api/knowledge", routes::governance_ops::knowledge_router())
        .nest("/api/onboarding", routes::governance_ops::onboarding_router())
        .nest("/api/settings", routes::admin_ops::settings_router())
        .nest("/api/notifications", routes::admin_ops::notifications_router())
        .fallback(routes::strangler_fallback)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "dbProvider": state.config.db_provider,
        "engine": "rust"
    }))
}
