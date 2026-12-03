//! Core's HTTP routes (same paths and answers as the FastAPI app).
use crate::access::guacamole;
use crate::analysis::service::{is_urgent, latest_analyses, request_analysis, should_analyze};
use crate::api::validate::{self, Errors};
use crate::api::{json_response, ApiError};
use crate::events::{self, EventInput, IngestError, StoredEvent};
use crate::integrations::{oxidized, zabbix, zabbix_api::ZabbixApiClient, zabbix_sender};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::Router;
use noras_common::{head, pyjson};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

pub const VERSION: &str = "0.0.1";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/events", post(ingest_event))
        .route("/integrations/zabbix/events", post(ingest_zabbix_alert))
        .route("/integrations/hermes/analyses", get(list_alert_analyses))
        .route("/log-intelligence/selected", post(ingest_selected_log))
        .route("/incidents", post(create_incident))
        .route("/incidents/:incident_id", get(get_incident))
        .route("/incidents/:incident_id/transitions", post(transition_incident))
        .route("/incidents/:incident_id/events", post(correlate_event))
        .route("/incidents/:incident_id/evidence", post(add_evidence))
        .route("/incidents/:incident_id/evidence/:evidence_id", patch(update_evidence_availability))
        .route("/integrations/topology/link-events", post(topology_link_events))
        .route("/integrations/syslog/alerts", post(syslog_alerts))
        .route("/integrations/syslog/config-changes", post(syslog_config_changes))
        .route("/cli/:host", get(open_cli))
}

/// The JSON body, or FastAPI's 422 for invalid JSON.
pub fn parse_body(body: &Bytes) -> Result<Value, ApiError> {
    serde_json::from_slice(body).map_err(|e| {
        let mut errs = Errors::default();
        errs.add(&[], &format!("JSON decode error: {e}"), "json_invalid");
        ApiError::Validation(errs)
    })
}

fn pool(state: &AppState, detail: &str) -> Result<crate::db::Pool, ApiError> {
    state.pool.clone().ok_or_else(|| ApiError::http(503, detail))
}

fn uuid_path(s: &str, field: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(s).map_err(|_| {
        let mut e = Errors::default();
        e.0.push(json!({"location": ["path", field], "message": "Input should be a valid UUID", "type": "uuid_parsing"}));
        ApiError::Validation(e)
    })
}

async fn health(State(state): State<AppState>) -> Response {
    let database = match &state.pool {
        None => "unconfigured",
        Some(p) => match sqlx::query("SELECT 1").execute(p).await {
            Ok(_) => "ok",
            Err(_) => "unavailable",
        },
    };
    let ok = database == "ok";
    json_response(if ok { 200 } else { 503 }, json!({"status": if ok { "ok" } else { "unavailable" },
        "service": "noras-core", "version": VERSION, "database": database}))
}

fn ingest_result(record: &StoredEvent, created: bool) -> Response {
    json_response(if created { 201 } else { 200 }, json!({"accepted": true, "duplicate": !created, "event": record.record_json()}))
}

/// EventInput (extra="forbid", stripped strings, aware occurred_at).
fn event_input(body: &Value) -> Result<EventInput, ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["source", "source_event_id", "event_type", "occurred_at", "payload"], true, &mut e) else {
        return Err(ApiError::Validation(e));
    };
    let source = validate::string(o, "source", true, validate::rule(1, 128), &mut e);
    let sid = validate::string(o, "source_event_id", true, validate::rule(1, 256), &mut e);
    let et = validate::string(o, "event_type", true, validate::rule(1, 128), &mut e);
    let at = validate::aware_time(o, "occurred_at", &mut e);
    let payload = validate::object_field(o, "payload", true, &mut e);
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    Ok(EventInput { source: source.unwrap(), source_event_id: sid.unwrap(), event_type: et.unwrap(), occurred_at: at.unwrap(), payload: payload.unwrap() })
}

fn ingest_error(e: IngestError, conflict: &str) -> ApiError {
    match e {
        IngestError::Conflict => ApiError::http(409, conflict),
        IngestError::Db(e) => {
            tracing::error!("event ingest failed: {e}");
            ApiError::http(503, "Database is unavailable.")
        }
    }
}

async fn ingest_event(State(state): State<AppState>, body: Bytes) -> Result<Response, ApiError> {
    let input = event_input(&parse_body(&body)?)?;
    let pool = pool(&state, "Database is not configured.")?;
    let (record, created) = events::ingest(&pool, &input).await
        .map_err(|e| ingest_error(e, "source and source_event_id already identify a different event."))?;
    Ok(ingest_result(&record, created))
}

fn auth(headers: &HeaderMap) -> Option<String> {
    headers.get("authorization").and_then(|v| v.to_str().ok()).map(String::from)
}

/// Store a Zabbix problem, recovery, or update as a deduplicated Event (and queue an analysis).
async fn ingest_zabbix_alert(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let alert = zabbix::parse(&body).map_err(ApiError::Validation)?;
    if state.zabbix_webhook_token.is_empty() {
        return Err(ApiError::http(503, "Zabbix webhook is not configured."));
    }
    if !zabbix::is_authorized(auth(&headers).as_deref(), &state.zabbix_webhook_token) {
        return Err(ApiError::unauthorized("Invalid webhook credentials."));
    }
    let pool = pool(&state, "Database is not configured.")?;
    let event = zabbix::to_event_input(&alert, state.zabbix_timezone);
    let (record, created) = events::ingest(&pool, &event).await
        .map_err(|e| ingest_error(e, "source and source_event_id already identify a different event."))?;
    if created && should_analyze(&record.event_type, &record.payload, &state.analysis_settings) {
        // Queue a Hermes analysis; intake succeeds even if this step fails.
        if let Err(e) = request_analysis(&pool, record.event_id, &alert.event_id, &state.analysis_settings, is_urgent(&record.payload)).await {
            tracing::warn!("Could not queue Hermes analysis for Zabbix event {}: {e}", alert.event_id);
        }
    }
    Ok(ingest_result(&record, created))
}

fn iso_opt(t: &Option<chrono::DateTime<chrono::Utc>>) -> Value {
    t.as_ref().map(|t| json!(noras_common::time::isoformat(t))).unwrap_or(Value::Null)
}

async fn list_alert_analyses(State(state): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    let pool = pool(&state, "Database is not configured.")?;
    let limit: i64 = match q.get("limit") {
        None => 20,
        Some(v) => v.parse().map_err(|_| {
            let mut e = Errors::default();
            e.0.push(json!({"location": ["query", "limit"], "message": "Input should be a valid integer, unable to parse string as an integer", "type": "int_parsing"}));
            ApiError::Validation(e)
        })?,
    };
    let rows = latest_analyses(&pool, limit.clamp(1, 100)).await?;
    let out: Vec<Value> = rows.iter().map(|r| json!({
        "analysis_id": r.analysis_id.to_string(), "event_id": r.event_id.to_string(), "zabbix_event_id": r.zabbix_event_id,
        "status": r.status, "model": r.model, "result": r.result, "error": r.error,
        "requested_at": noras_common::time::isoformat(&r.requested_at), "completed_at": iso_opt(&r.completed_at),
        "zabbix_delivered_at": iso_opt(&r.zabbix_delivered_at), "zabbix_delivery_error": r.zabbix_delivery_error})).collect();
    Ok(json_response(200, Value::Array(out)))
}

/// Ingest a preselected normalized log; raw log streams stay in Loki.
async fn ingest_selected_log(State(state): State<AppState>, body: Bytes) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let mut e = Errors::default();
    let fields = ["source", "source_event_id", "occurred_at", "event_type", "severity", "message", "evidence_reference", "timestamp_quality", "attributes"];
    let Some(o) = validate::object(&body, &fields, true, &mut e) else { return Err(ApiError::Validation(e)) };
    let source = validate::string(o, "source", true, validate::rule(1, 128), &mut e);
    let sid = validate::string(o, "source_event_id", true, validate::rule(1, 256), &mut e);
    let at = validate::aware_time(o, "occurred_at", &mut e);
    let et = validate::string(o, "event_type", true, validate::rule(1, 128), &mut e);
    let sev = validate::string(o, "severity", true, validate::rule(1, 16), &mut e);
    let msg = validate::string(o, "message", true, validate::rule(0, 20000), &mut e);
    let evr = validate::string(o, "evidence_reference", true, validate::rule(1, 2048), &mut e);
    let tq = validate::string(o, "timestamp_quality", true, validate::rule(1, 32), &mut e);
    let attrs = validate::object_field(o, "attributes", false, &mut e);
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    let pool = pool(&state, "Database is not configured.")?;
    let input = EventInput { source: source.unwrap(), source_event_id: sid.unwrap(), event_type: et.unwrap(), occurred_at: at.unwrap(),
        payload: json!({"severity": sev, "message": msg, "evidence_reference": evr, "timestamp_quality": tq,
                        "attributes": attrs.unwrap_or(json!({})), "_noras_selected_log": true}) };
    let (record, created) = events::ingest(&pool, &input).await.map_err(|e| ingest_error(e, "Event identity conflicts with stored data."))?;
    let signal = if created {
        state.pattern_detector.lock().unwrap().observe(&record.source, &record.event_type, record.event_id, record.occurred_at.timestamp())
    } else {
        None
    };
    Ok(json_response(200, json!({"accepted": true, "duplicate": !created, "event_id": record.event_id.to_string(),
        "pattern": signal.map(|s| json!({"status": "observation", "source": s.source, "event_type": s.event_type,
            "window_start": s.window_start, "observed_count": s.observed_count, "baseline_mean": s.baseline_mean,
            "threshold": s.threshold, "evidence_event_ids": s.evidence_event_ids.iter().map(|u| u.to_string()).collect::<Vec<_>>()}))})))
}

async fn create_incident(State(state): State<AppState>, body: Bytes) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let pool = pool(&state, "Database is not configured.")?;
    let inc = crate::incidents::create(&pool, &body).await?;
    Ok(json_response(201, inc.view()))
}

async fn get_incident(State(state): State<AppState>, Path(id): Path<String>) -> Result<Response, ApiError> {
    let id = uuid_path(&id, "incident_id")?;
    let pool = pool(&state, "Database is not configured.")?;
    match crate::incidents::get(&pool, id).await? {
        Some(i) => Ok(json_response(200, i.view())),
        None => Err(ApiError::http(404, "Incident not found.")),
    }
}

async fn transition_incident(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Result<Response, ApiError> {
    let id = uuid_path(&id, "incident_id")?;
    let body = parse_body(&body)?;
    let pool = pool(&state, "Database is not configured.")?;
    Ok(json_response(200, crate::incidents::transition(&pool, id, &body).await?.view()))
}

async fn correlate_event(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Result<Response, ApiError> {
    let id = uuid_path(&id, "incident_id")?;
    let body = parse_body(&body)?;
    let pool = pool(&state, "Database is not configured.")?;
    crate::incidents::correlate(&pool, id, &body).await?;
    Ok(json_response(201, json!({"status": "correlated"})))
}

async fn add_evidence(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Result<Response, ApiError> {
    let id = uuid_path(&id, "incident_id")?;
    let body = parse_body(&body)?;
    let pool = pool(&state, "Database is not configured.")?;
    let evidence_id = crate::incidents::add_evidence(&pool, id, &body).await?;
    Ok(json_response(201, json!({"evidence_id": evidence_id.to_string(), "status": "recorded"})))
}

async fn update_evidence_availability(State(state): State<AppState>, Path((id, eid)): Path<(String, String)>, body: Bytes) -> Result<Response, ApiError> {
    let id = uuid_path(&id, "incident_id")?;
    let eid = uuid_path(&eid, "evidence_id")?;
    let body = parse_body(&body)?;
    let pool = pool(&state, "Database is not configured.")?;
    let availability = crate::incidents::update_evidence_availability(&pool, id, eid, &body).await?;
    Ok(json_response(200, json!({"status": availability})))
}

static LINK_UP: Lazy<Regex> = Lazy::new(|| Regex::new(r"%(LINK-3-UPDOWN|LINEPROTO-5-UPDOWN): .*changed state to up").unwrap());

fn check_token(headers: &HeaderMap, not_configured: &str) -> Result<(), ApiError> {
    let token = crate::config::env_trim("TOPOLOGY_EVENT_TOKEN");
    if token.is_empty() {
        return Err(ApiError::http(503, not_configured));
    }
    if !noras_common::compare_digest(&auth(headers).unwrap_or_default(), &format!("Bearer {token}")) {
        return Err(ApiError::unauthorized("Invalid credentials."));
    }
    Ok(())
}

fn records(body: Value) -> Vec<Value> {
    match body {
        Value::Array(a) => a,
        other => vec![other],
    }
}

/// FastAPI's `records: list[dict] | dict`: a dict, or a list of dicts, else 422.
fn dict_records(body: Value) -> Result<Vec<Value>, ApiError> {
    let ok = match &body {
        Value::Object(_) => true,
        Value::Array(a) => a.iter().all(Value::is_object),
        _ => false,
    };
    if ok {
        return Ok(records(body));
    }
    let mut e = Errors::default();
    if let Value::Array(a) = &body {
        for (i, _) in a.iter().enumerate().filter(|(_, x)| !x.is_object()) {
            e.0.push(json!({"location": ["body", "list[dict[any,any]]", i], "message": "Input should be a valid dictionary", "type": "dict_type"}));
        }
    } else {
        e.0.push(json!({"location": ["body", "list[dict[any,any]]"], "message": "Input should be a valid list", "type": "list_type"}));
    }
    e.0.push(json!({"location": ["body", "dict[any,any]"], "message": "Input should be a valid dictionary", "type": "dict_type"}));
    Err(ApiError::Validation(e))
}

/// str(r.get("message") or r.get("log") or "") for a dict record, "" otherwise.
fn message_of(r: &Value) -> String {
    if !r.is_object() {
        return String::new();
    }
    let m = pyjson::text_or_empty(r, "message");
    if m.is_empty() { pyjson::text_or_empty(r, "log") } else { m }
}

/// A switch port came up: wake the topology job so the new neighbour appears within seconds.
async fn topology_link_events(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    check_token(&headers, "Topology events are not configured.")?;
    let body: Value = serde_json::from_slice(&body).map_err(|_| ApiError::http(400, "JSON expected."))?;
    let ups: Vec<String> = records(body).iter().map(message_of).filter(|m| LINK_UP.is_match(m)).map(|m| head(&m, 300)).collect();
    if !ups.is_empty() {
        state.topology_wake.notify_one();
        tracing::info!("Topology: {} link-up message(s), e.g. {}", ups.len(), ups[0]);
    }
    Ok(json_response(202, json!({"link_up": ups.len(), "woken": !ups.is_empty()})))
}

// --------------------------------------------------------------------------- switch syslog alerts
static SYSLOG_MSG: Lazy<Regex> = Lazy::new(|| Regex::new(r"%(?P<fac>[A-Z0-9_]+)-(?P<sev>[0-7])-(?P<mn>[A-Z0-9_]+):\s*(?P<text>.*)").unwrap());
const SYSLOG_DEDUP_SECONDS: f64 = 60.0;
static SYSLOG_SEEN: Lazy<Mutex<HashMap<String, f64>>> = Lazy::new(|| Mutex::new(HashMap::new()));
static SWITCH_CACHE: Lazy<Mutex<(f64, Vec<Value>)>> = Lazy::new(|| Mutex::new((0.0, vec![])));

fn now_f() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Zabbix hosts in NORAS/Network devices (cached 5 min): [{host, name}].
pub async fn network_switches() -> Result<Vec<Value>, crate::integrations::zabbix_api::ZabbixApiError> {
    {
        let c = SWITCH_CACHE.lock().unwrap();
        if now_f() - c.0 < 300.0 && !c.1.is_empty() {
            return Ok(c.1.clone());
        }
    }
    let z = ZabbixApiClient::from_env();
    let groups = z.call("hostgroup.get", json!({"output": ["groupid"], "filter": {"name": ["NORAS/Network devices"]}})).await?;
    let ids: Vec<Value> = groups.as_array().into_iter().flatten().filter_map(|g| g.get("groupid").cloned()).collect();
    let hosts = if ids.is_empty() { vec![] } else {
        z.call("host.get", json!({"output": ["host", "name"], "groupids": ids})).await?.as_array().cloned().unwrap_or_default()
    };
    *SWITCH_CACHE.lock().unwrap() = (now_f(), hosts.clone());
    Ok(hosts)
}

/// "SEVn %FAC-n-MNEMONIC: text" for error-level lines (0-3); None for others and link-up.
pub fn syslog_alert_value(message: &str) -> Option<String> {
    let m = SYSLOG_MSG.captures(message)?;
    let sev: u32 = m["sev"].parse().ok()?;
    if sev > 3 {
        return None;
    }
    if &m["mn"] == "UPDOWN" && m["text"].contains("changed state to up") {
        return None;
    }
    Some(head(&format!("SEV{} %{}-{}-{}: {}", &m["sev"], &m["fac"], &m["sev"], &m["mn"], m["text"].trim()), 500))
}

/// The Zabbix host a syslog line belongs to: its name in the line, else the only switch.
pub fn pick_switch(message: &str, hosts: &[Value]) -> Option<String> {
    let low = message.to_lowercase();
    for h in hosts {
        let name = pyjson::as_text(h.get("name"));
        for n in [pyjson::as_text(h.get("host")), name.split(' ').next().unwrap_or("").to_string()] {
            if !n.is_empty() && low.contains(&n.to_lowercase()) {
                return Some(pyjson::as_text(h.get("host")));
            }
        }
    }
    if hosts.len() == 1 { Some(pyjson::as_text(hosts[0].get("host"))) } else { None }
}

static DIGITS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\d+").unwrap());

/// Error-level switch syslog from fluent-bit-mgmt -> Zabbix problem at once.
async fn syslog_alerts(headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let body = dict_records(body)?;
    check_token(&headers, "Syslog alerts are not configured.")?;
    let (mut sent, mut skipped) = (0, 0);
    let now = now_f();
    for record in body {
        let message = message_of(&record);
        let Some(value) = syslog_alert_value(&message) else {
            skipped += 1;
            continue;
        };
        let key = DIGITS.replace_all(&value, "#").into_owned(); // the same alert with other counters is a duplicate
        if now - SYSLOG_SEEN.lock().unwrap().get(&key).copied().unwrap_or(0.0) < SYSLOG_DEDUP_SECONDS {
            skipped += 1;
            continue;
        }
        let host = match network_switches().await {
            Ok(hosts) => pick_switch(&message, &hosts),
            Err(e) => {
                tracing::warn!("Syslog alert not sent to Zabbix: {e}");
                skipped += 1;
                continue;
            }
        };
        let Some(host) = host else {
            tracing::warn!("Syslog alert without a matching switch: {}", head(&value, 120));
            skipped += 1;
            continue;
        };
        match zabbix_sender::send_env(&host, "noras.syslog.alert", &value).await {
            Ok(_) => {
                SYSLOG_SEEN.lock().unwrap().insert(key, now);
                sent += 1;
            }
            Err(e) => {
                tracing::warn!("Syslog alert not sent to Zabbix: {e}");
                skipped += 1;
            }
        }
    }
    Ok(json_response(202, json!({"sent": sent, "skipped": skipped})))
}

/// Someone left configuration mode: back the device up in Oxidized (after a short quiet time)
/// and tell Zabbix who changed it.
async fn syslog_config_changes(headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let body = dict_records(body)?;
    check_token(&headers, "Config-change events are not configured.")?;
    let (mut queued, mut skipped) = (0, 0);
    for record in body {
        let message = message_of(&record);
        let Some(change) = oxidized::parse_config_change(&message) else {
            skipped += 1;
            continue;
        };
        let host = match network_switches().await {
            Ok(hosts) => pick_switch(&message, &hosts),
            Err(e) => {
                tracing::warn!("Config change: Zabbix host list unavailable: {e}");
                None
            }
        };
        let Some(host) = host else {
            tracing::warn!("Config change without a matching device: {}", head(&message, 160));
            skipped += 1;
            continue;
        };
        oxidized::scheduler().changed(&host, change.clone()); // Oxidized node name = Zabbix host name
        if let Err(e) = zabbix_sender::send_env(&host, "noras.config.change", &oxidized::describe(&change)).await {
            tracing::warn!("Config change not sent to Zabbix: {e}");
        }
        queued += 1;
    }
    Ok(json_response(202, json!({"queued": queued, "skipped": skipped})))
}

/// Zabbix host menu "NORAS -> Open CLI" lands here; Guacamole asks for its own login.
async fn open_cli(State(state): State<AppState>, Path(host): Path<String>) -> Result<Response, ApiError> {
    let pool = pool(&state, "Database unavailable.")?;
    let cid = guacamole::connection_id(&pool, &host).await.map_err(|_| ApiError::http(503, "Guacamole data unavailable."))?;
    let Some(cid) = cid else {
        return Err(ApiError::http(404, &format!("No CLI connection for {host} yet (synced every 5 minutes).")));
    };
    let mut r = axum::http::StatusCode::FOUND.into_response();
    r.headers_mut().insert("Location", guacamole::client_url(cid).parse().unwrap());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn syslog_values() {
        assert_eq!(syslog_alert_value("x %LINK-3-UPDOWN: Interface Gi1/0/1, changed state to down"),
                   Some("SEV3 %LINK-3-UPDOWN: Interface Gi1/0/1, changed state to down".into()));
        assert_eq!(syslog_alert_value("%LINK-3-UPDOWN: Interface Gi1/0/1, changed state to up"), None);
        assert_eq!(syslog_alert_value("%SYS-5-CONFIG_I: Configured"), None);
        let hosts = vec![json!({"host": "sw-2960s-01", "name": "SW-2960S-01 Cisco"})];
        assert_eq!(pick_switch("SW-2960S-01: %LINK", &hosts), Some("sw-2960s-01".into()));
        assert_eq!(pick_switch("anything", &hosts), Some("sw-2960s-01".into()));
        let two = vec![json!({"host": "a"}), json!({"host": "b"})];
        assert_eq!(pick_switch("zzz", &two), None);
    }
}
