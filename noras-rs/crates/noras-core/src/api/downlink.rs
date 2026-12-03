//! NORAS downlink eno49 (2026-11-30), from the NORAS host, Bearer DEVICE_EVENT_TOKEN:
//! POST /api/v1/downlink/lldp   text/plain: `lldpcli -f keyvalue show neighbors ports eno49 details`
//!                              (empty body = nothing seen); on every change and every 60 s
use crate::downlink;
use crate::state::AppState;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/downlink/lldp", post(lldp))
}

fn authorized(headers: &HeaderMap) -> bool {
    let token = crate::config::env_trim("DEVICE_EVENT_TOKEN");
    let given = headers.get("authorization").and_then(|h| h.to_str().ok()).unwrap_or("");
    !token.is_empty() && noras_common::compare_digest(given, &format!("Bearer {token}"))
}

fn netbox() -> Option<crate::topology::NetBoxClient> {
    let (url, token) = (crate::config::env_trim("NETBOX_URL"), crate::config::env_trim("NETBOX_TOKEN"));
    (!url.is_empty() && !token.is_empty()).then(|| crate::topology::NetBoxClient::new(&url, &token))
}

async fn lldp(headers: HeaderMap, body: Bytes) -> Response {
    if !authorized(&headers) {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    if body.len() > 64 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too large").into_response();
    }
    let text = String::from_utf8_lossy(&body).to_string();
    let nb = netbox();
    (StatusCode::ACCEPTED, Json(downlink::on_lldp(&text, nb.as_ref()).await)).into_response()
}
