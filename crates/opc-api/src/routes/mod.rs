pub mod admin_ops;
pub mod auth;
pub mod core_ops;
pub mod governance_ops;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::state::AppState;

/// Strangler-pattern fallback: if `NODE_FALLBACK_URL` is configured, forward
/// any unmatched request to the legacy Node backend; otherwise return 404.
pub async fn strangler_fallback(State(state): State<AppState>, req: Request) -> Response {
    let Some(base) = state.config.node_fallback_url.as_deref() else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Route not found" })),
        )
            .into_response();
    };

    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let target_url = format!("{}{}", base.trim_end_matches('/'), path_and_query);
    let method = reqwest::Method::from_bytes(req.method().as_str().as_bytes())
        .unwrap_or(reqwest::Method::GET);

    let mut builder = state.http_client.request(method, &target_url);
    for (k, v) in req.headers() {
        if k != axum::http::header::HOST {
            if let Ok(val) = v.to_str() {
                builder = builder.header(k.as_str(), val);
            }
        }
    }

    let body_bytes = match axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Body read error: {e}") })),
            )
                .into_response();
        }
    };

    if !body_bytes.is_empty() {
        builder = builder.body(body_bytes);
    }

    match builder.send().await {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16())
                .unwrap_or(StatusCode::BAD_GATEWAY);
            let bytes = resp.bytes().await.unwrap_or_default();
            Response::builder()
                .status(status)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": format!("Proxy error: {e}") })),
        )
            .into_response(),
    }
}
