//! Device network API (user decisions 2026-11-30; everything is shown in Zabbix, no web page).
//!
//! POST /api/v1/devices/events         from the NORAS host (dnsmasq dhcp-script, 1-minute sweep,
//!                                     profile); Bearer DEVICE_EVENT_TOKEN
//! POST /api/v1/devices/zabbix-action  from the Zabbix scripts NORAS → Link / Unlink (run on the
//!                                     Zabbix server by a Zabbix administrator, who is named in
//!                                     the audit log); Bearer DEVICE_ACTION_TOKEN (secret global
//!                                     macro {$NORAS.DEVICE.TOKEN} in Zabbix)
use crate::devices as dev;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use serde_json::{json, Value};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/devices/events", post(events)).route("/api/v1/devices/zabbix-action", post(zabbix_action))
}

fn text(v: &Value, k: &str) -> String {
    noras_common::pyjson::text_or_empty(v, k)
}

fn authorized(headers: &HeaderMap, var: &str) -> bool {
    let token = crate::config::env_trim(var);
    let given = headers.get("authorization").and_then(|h| h.to_str().ok()).unwrap_or("");
    !token.is_empty() && noras_common::compare_digest(given, &format!("Bearer {token}"))
}

async fn events(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    if !authorized(&headers, "DEVICE_EVENT_TOKEN") {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    let Some(pool) = state.pool.clone() else { return (StatusCode::SERVICE_UNAVAILABLE, "no database").into_response() };
    let Ok(b) = serde_json::from_slice::<Value>(&body) else { return (StatusCode::BAD_REQUEST, "JSON expected").into_response() };
    let event = text(&b, "event");
    let mut new = Vec::new();
    let result: sqlx::Result<()> = async {
        match event.as_str() {
            "snapshot" => {
                let present: Vec<(String, String)> = b["devices"].as_array().into_iter().flatten()
                    .filter_map(|d| dev::norm_mac(&text(d, "mac")).map(|m| (m, dev::norm_ip(&text(d, "ip"))))).collect();
                new = dev::snapshot(&pool, &present).await?;
            }
            _ => {
                let Some(mac) = dev::norm_mac(&text(&b, "mac")) else { return Ok(()) };
                let ip = dev::norm_ip(&text(&b, "ip"));
                match event.as_str() {
                    "add" | "old" | "arp-add" | "seen" => {
                        if dev::seen(&pool, &mac, &ip, &text(&b, "hostname"), "dhcp").await? {
                            new.push(mac);
                        }
                    }
                    "del" | "arp-del" | "gone" => dev::gone(&pool, &mac, "dhcp").await?,
                    "profile" => dev::profiled(&pool, &mac, &text(&b, "os"), &text(&b, "vendor"), &text(&b, "open")).await?,
                    _ => {}
                }
            }
        }
        Ok(())
    }.await;
    if let Err(e) = result {
        tracing::error!("Device event {event}: {e}");
        return (StatusCode::SERVICE_UNAVAILABLE, "database error").into_response();
    }
    for mac in &new {
        tracing::info!("Device network: new device {mac}");
        tokio::spawn(dev::on_new(pool.clone(), mac.clone()));
    }
    if event == "snapshot" {
        // every minute: each online device has its Zabbix host, its place and its line on the map
        // (self-healing when Zabbix was down or someone moved things; ensure_host is idempotent)
        if let Ok(rows) = dev::all(&pool).await {
            for d in rows.into_iter().filter(|d| d.online && !new.contains(&d.mac)) {
                let p = pool.clone();
                tokio::spawn(async move {
                    if let Err(e) = dev::ensure_host(&p, &d.mac).await {
                        tracing::warn!("Device {}: not added to Zabbix: {e}", d.mac);
                    }
                });
            }
        }
    }
    tokio::spawn({ let p = pool.clone(); async move { dev::push_zabbix(&p).await } });
    (StatusCode::ACCEPTED, axum::Json(json!({"event": event, "new": new}))).into_response()
}

/// The answer is plain text: Zabbix shows it to the administrator who pressed Link / Unlink.
async fn zabbix_action(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    if !authorized(&headers, "DEVICE_ACTION_TOKEN") {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    let Some(pool) = state.pool.clone() else { return (StatusCode::SERVICE_UNAVAILABLE, "no database").into_response() };
    let Ok(b) = serde_json::from_slice::<Value>(&body) else { return (StatusCode::BAD_REQUEST, "JSON expected").into_response() };
    let (action, host) = (text(&b, "action"), text(&b, "host"));
    let user = noras_common::head(&text(&b, "user"), 64);
    let by = if user.is_empty() || user.starts_with("{USER") { "Zabbix admin".to_string() } else { user };
    let d = match dev::by_zabbix_host(&pool, &host).await {
        Ok(Some(d)) => d,
        Ok(None) => return (StatusCode::NOT_FOUND, format!("❌ {host} ไม่ใช่อุปกรณ์ในเครือข่ายอุปกรณ์ของ N.O.R.A.S.")).into_response(),
        Err(e) => return crate::api::ApiError::Db(e).into_response(),
    };
    let r = match action.as_str() {
        "link" => dev::link(&pool, &d, &by).await,
        "unlink" => dev::unlink(&pool, &d, &by).await,
        _ => Err("ไม่รู้จักการทำงานนี้".into()),
    };
    dev::push_zabbix(&pool).await;
    match r {
        Ok(msg) => {
            tracing::info!("Device {} {action}: {msg}", d.mac);
            (StatusCode::OK, msg).into_response()
        }
        Err(why) => {
            tracing::warn!("Device {} {action} failed: {why}", d.mac);
            (StatusCode::CONFLICT, format!("❌ {why}")).into_response()
        }
    }
}
