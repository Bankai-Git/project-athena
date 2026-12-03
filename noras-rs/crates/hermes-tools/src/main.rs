//! hermes-tools: fixed, read-only data tools for alert analysis (SERVER UBUNTU 1).
//!
//! Core calls these tools for the external-AI analysis path (user decision 2026-11-25):
//! scripts collect the context first, Hermes (local gpt-oss) reviews it once, and the
//! external AI may ask for a little more through the same tools. The external AI can
//! only name a tool from TOOLS and pass validated arguments; it never sends SQL or
//! shell. Every query runs against the read-only hot-standby caches (noras_cache,
//! netbox_cache) or Loki, and every answer passes through redact() before it leaves.
//!
//!   POST /tools/<name>   body: JSON arguments   header: Authorization: Bearer $HERMES_TOOLS_TOKEN
//!   POST /admin/...      plus X-Admin-Token (Core only)
//!   POST /exam/cli       Bearer <exam token>, only while Core has the practical exam open
//!   GET  /health
//!
//! Rust port (2026-11-29, user decision) of server-ubuntu-1/hermes-tools/server.py.

// musl's built-in malloc is slow under many threads (tokio); mimalloc is not.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod admin;
mod tools;

use axum::body::Bytes;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use noras_common::{compare_digest, head, pyjson, redact::redact_tools, redact::redact_value};
use serde_json::{json, Value};
use std::net::SocketAddr;
use tools::ToolError;

const MAX_CHARS: usize = 50000; // tools the external AI reads as text
/// Tools only Core calls and parses as JSON (2026-12-02: a cut learning_record broke both exams).
const CORE_TOOLS: [&str; 5] = ["learning_record", "skill_catalog", "notebook", "device_specs", "external_skills"];
const CORE_MAX_CHARS: usize = 4_000_000;

/// The result text to send: Core's tools whole (or an error when absurdly large, never cut JSON);
/// the external AI's tools cut at MAX_CHARS.
fn limit_result(name: &str, text: String) -> Result<String, String> {
    let n = text.chars().count();
    if CORE_TOOLS.contains(&name) {
        return if n > CORE_MAX_CHARS { Err(format!("{name} result too large ({n} characters)")) } else { Ok(text) };
    }
    Ok(if n > MAX_CHARS { format!("{} …[truncated]", head(&text, MAX_CHARS)) } else { text })
}

fn send(code: u16, body: Value) -> Response {
    let mut r = (StatusCode::from_u16(code).unwrap(), pyjson::dumps(&body)).into_response();
    r.headers_mut().insert("Content-Type", "application/json".parse().unwrap());
    r
}

/// Python read min(Content-Length, limit) bytes, then parsed them; an empty body is {}.
fn body_json(body: &Bytes, limit: usize) -> Result<Value, String> {
    let cut = &body[..body.len().min(limit)];
    if cut.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(cut).map_err(|e| e.to_string())
}

fn header(h: &HeaderMap, name: &str) -> String {
    h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

fn err_response(e: ToolError, fail: impl Fn(String) -> String) -> Response {
    match e {
        ToolError::Bad(m) => send(400, json!({"error": m})),
        ToolError::Fail(k) => send(502, json!({"error": fail(k)})),
    }
}

async fn handle(method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let path = uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| uri.path().to_string());
    if method == Method::GET {
        return if path == "/health" { send(200, json!({"status": "ok"})) } else { send(404, json!({})) };
    }
    if method != Method::POST {
        return send(501, json!({"error": "unsupported method"}));
    }
    let auth = header(&headers, "Authorization");
    if path == "/exam/cli" {
        // Hermes, with the exam token, during the practical hour only
        let (token, until) = {
            let p = admin::PRACTICAL.lock().unwrap();
            (p.token.clone(), p.until)
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let open = matches!(&token, Some(t) if now <= until && compare_digest(&auth, &format!("Bearer {t}")));
        if !open {
            return send(403, json!({"error": "the device tool is closed (only open during the practical exam)"}));
        }
        let args = match body_json(&body, 8192) {
            Ok(a) => a,
            Err(m) => return send(400, json!({"error": m})),
        };
        return match admin::practical_cli(&args).await {
            Ok(v) => send(200, v),
            Err(e) => err_response(e, |k| format!("device command failed: {k}")),
        };
    }
    let token = std::env::var("HERMES_TOOLS_TOKEN").unwrap_or_default();
    if token.is_empty() || !compare_digest(&auth, &format!("Bearer {token}")) {
        return send(401, json!({"error": "unauthorized"}));
    }
    let admin_token = std::env::var("HERMES_TOOLS_ADMIN_TOKEN").unwrap_or_default();
    let admin_ok = !admin_token.is_empty() && compare_digest(&header(&headers, "X-Admin-Token"), &admin_token);
    if path.starts_with("/admin/") && path != "/admin/delete_skill" {
        if !admin_ok {
            return send(403, json!({"error": "admin token required"}));
        }
        let args = match body_json(&body, 262144) {
            Ok(a) => a,
            Err(m) => return send(400, json!({"error": m})),
        };
        return match admin::admin_action(&path, &args).await {
            Ok(v) => send(200, v),
            Err(e) => err_response(e, |k| k),
        };
    }
    if path == "/admin/delete_skill" {
        if !admin_ok {
            return send(403, json!({"error": "admin token required"}));
        }
        let args = match body_json(&body, 4096) {
            Ok(a) => a,
            Err(m) => return send(400, json!({"error": m})),
        };
        let name = pyjson::as_text(args.get("name"));
        let by = head(&pyjson::as_text(args.get("by")), 128);
        return match admin::delete_skill(&name, &by) {
            Ok(v) => send(200, v),
            Err(e) => err_response(e, |k| format!("delete failed: {k}")),
        };
    }
    let name = path.strip_prefix("/tools/").unwrap_or(&path).to_string();
    if !tools::TOOL_NAMES.contains(&name.as_str()) {
        return send(404, json!({"error": "unknown tool"}));
    }
    let args = match body_json(&body, 4096) {
        Ok(a) if a.is_object() => a,
        Ok(_) => return send(400, json!({"error": "arguments must be an object"})),
        Err(m) => return send(400, json!({"error": m})),
    };
    let result = match tools::call(&name, &args).await {
        Ok(v) => v,
        Err(e) => return err_response(e, |k| format!("{name} failed: {k}")),
    };
    // Redact every string value (not the JSON text), so the answer stays valid JSON.
    match limit_result(&name, pyjson::dumps(&redact_value(&result, redact_tools))) {
        Ok(text) => send(200, json!({"tool": name, "result": text})),
        Err(m) => send(500, json!({"error": m})),
    }
}

#[tokio::main]
async fn main() {
    if std::env::var("NORAS_ASKPASS").as_deref() == Ok("1") {
        std::process::exit(admin::askpass());
    }
    if std::env::args().nth(1).as_deref() == Some("--health") {
        // container healthcheck: GET /health on the local server
        let ok = reqwest::Client::new()
            .get("http://127.0.0.1:8650/health")
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if std::env::var("HERMES_TOOLS_TOKEN").unwrap_or_default().is_empty() {
        eprintln!("HERMES_TOOLS_TOKEN is not set");
        std::process::exit(1);
    }
    let app = Router::new().fallback(
        |axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<SocketAddr>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes| async move {
            let line = format!("{} \"{} {}\"", addr.ip(), method, uri.path()); // no request bodies in logs
            let r = handle(method, uri, headers, body).await;
            println!("{line} {}", r.status().as_u16());
            r
        },
    );
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8650").await.expect("bind 8650");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.expect("server");
}

#[cfg(test)]
mod limit_tests {
    use super::*;
    // 2026-12-02 make-up: learning_record of 9 notes with page evidence was 50,013 characters; it was
    // cut at 50,000 inside a string, so Core failed both exams with "EOF while parsing a string".
    #[test]
    fn core_tools_are_never_cut_inside_their_json() {
        let big = pyjson::dumps(&json!({"saves": [{"evidence": "x".repeat(60_000)}]}));
        let out = limit_result("learning_record", big.clone()).unwrap();
        assert!(serde_json::from_str::<Value>(&out).is_ok(), "still valid JSON");
        assert!(limit_result("learning_record", "y".repeat(CORE_MAX_CHARS + 1)).is_err(), "too large: an error, not broken JSON");
        for t in ["notebook", "skill_catalog", "device_specs"] {
            assert!(limit_result(t, big.clone()).is_ok(), "{t}");
        }
    }
    #[test]
    fn tools_for_the_external_ai_stay_short() {
        let out = limit_result("search_logs", "z".repeat(60_000)).unwrap();
        assert!(out.chars().count() < 50_100 && out.ends_with("[truncated]"));
    }
}
