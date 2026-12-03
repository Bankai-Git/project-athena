//! The data tools (read-only): Zabbix/NetBox caches through psql, Loki, Oxidized backups,
//! the learning record and the skill catalogue.
//!
//! Every query runs against the read-only hot-standby caches (noras_cache, netbox_cache) or
//! Loki, and every answer passes through redact() before it leaves (see main.rs).

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use noras_common::{head, pyjson::int_arg, pyjson::text_or_empty, time::parse_iso};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Why a tool failed: Bad is the caller's fault (HTTP 400, message shown), Fail is ours
/// (HTTP 502, only the kind is shown).
#[derive(Debug)]
pub enum ToolError {
    Bad(String),
    Fail(String),
}

impl ToolError {
    pub fn kind(&self) -> String {
        match self {
            ToolError::Bad(_) => "ValueError".into(),
            ToolError::Fail(k) => k.clone(),
        }
    }
}

pub type TR<T> = Result<T, ToolError>;

fn bad<T>(m: impl Into<String>) -> TR<T> {
    Err(ToolError::Bad(m.into()))
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

// Zabbix technical host names may contain inner spaces (e.g. the default host
// "Zabbix server"; rejecting it on 2026-11-26 pushed event 1309 to the slow
// local-only path). Values are bound with psql :'name' quoting, so a space is safe.
static HOST_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\A[A-Za-z0-9._:-](?:[A-Za-z0-9 ._:-]{0,126}[A-Za-z0-9._:-])?\z").unwrap());
static SKILL_NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A[a-z0-9_-]{1,64}\z").unwrap());

pub fn valid_skill_name(name: &str) -> bool {
    SKILL_NAME.is_match(name)
}

pub fn need_host(args: &Value) -> TR<String> {
    let host = match args.get("host") {
        None => String::new(),
        Some(v) => noras_common::pyjson::as_text(Some(v)),
    };
    if !HOST_RE.is_match(&host) {
        return bad("host must be a Zabbix technical host name");
    }
    Ok(host)
}

/// Run one read-only query; params are bound with psql :'name' quoting.
pub async fn sql(service: &str, query: &str, params: &[(&str, String)]) -> TR<Value> {
    let mut cmd = Command::new("psql");
    cmd.args(["-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", &format!("service={service}")]);
    for (k, v) in params {
        cmd.args(["-v", &format!("{k}={v}")]);
    }
    cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|_| ToolError::Fail("FileNotFoundError".into()))?;
    let body = format!("SET default_transaction_read_only = on;\nSELECT coalesce(json_agg(t), '[]') FROM ({query}) t;\n");
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(body.as_bytes()).await.map_err(|_| ToolError::Fail("BrokenPipeError".into()))?;
    }
    let out = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .map_err(|_| ToolError::Fail("TimeoutExpired".into()))?
        .map_err(|_| ToolError::Fail("OSError".into()))?;
    if !out.status.success() {
        eprintln!("query failed: {}", head(String::from_utf8_lossy(&out.stderr).trim(), 200));
        return Err(ToolError::Fail("RuntimeError".into()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim();
    serde_json::from_str(if text.is_empty() { "[]" } else { text }).map_err(|_| ToolError::Fail("JSONDecodeError".into()))
}

pub async fn get_host(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    sql("noras_cache", "SELECT technical_name, visible_name, monitored, in_maintenance, os_short, hardware, location, \
         host_groups FROM noras_zabbix.hosts WHERE technical_name = :'host'", &[("host", host)]).await
}

pub async fn get_interfaces(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    sql("noras_cache", "SELECT i.interface_type, i.address, i.port, i.availability, i.error \
         FROM noras_zabbix.interfaces i WHERE i.technical_name = :'host'", &[("host", host)]).await
}

pub async fn get_host_items(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    sql("noras_cache", "SELECT l.name, l.key_, l.value, l.units, l.collected_at, i.state, i.error \
         FROM noras_zabbix.item_latest l JOIN noras_zabbix.items i USING (itemid) \
         WHERE l.technical_name = :'host' ORDER BY l.collected_at DESC NULLS LAST LIMIT 40", &[("host", host)]).await
}

pub async fn get_open_problems(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    sql("noras_cache", "SELECT eventid, started_at, name, severity_name, acknowledged \
         FROM noras_zabbix.problems_open WHERE technical_name = :'host' ORDER BY started_at DESC LIMIT 20",
        &[("host", host)]).await
}

pub async fn get_recent_events(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let hours = int_arg(args.get("hours"), 24).map_err(ToolError::Bad)?.clamp(1, 72);
    sql("noras_cache", "SELECT occurred_at, status, name, severity FROM noras_zabbix.trigger_events \
         WHERE technical_name = :'host' AND occurred_at > now() - make_interval(hours => :hours) \
         ORDER BY occurred_at DESC LIMIT 30", &[("host", host), ("hours", hours.to_string())]).await
}

pub async fn get_netbox_device(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let rows = sql("netbox_cache", "SELECT d.name, d.status, d.serial, d.description, s.name AS site, \
         r.name AS role, t.model AS device_type, ip.address AS primary_ip4 \
         FROM dcim_device d LEFT JOIN dcim_site s ON s.id = d.site_id \
         LEFT JOIN dcim_devicerole r ON r.id = d.role_id \
         LEFT JOIN dcim_devicetype t ON t.id = d.device_type_id \
         LEFT JOIN ipam_ipaddress ip ON ip.id = d.primary_ip4_id \
         WHERE lower(d.name) = lower(:'host') LIMIT 5", &[("host", host)]).await?;
    if rows.as_array().map(|a| a.is_empty()).unwrap_or(true) {
        return Ok(json!({"note": "NetBox has no device with this name"}));
    }
    Ok(rows)
}

/// 2026-12-01 (user decision): device type specs for the learning certification (Core only).
/// Ports by type and PoE ports per model, from the NetBox cache (Core's NetBox token may not read
/// interface templates).
pub async fn device_specs(_args: &Value) -> TR<Value> {
    sql("netbox_cache", "SELECT t.model, coalesce(t.comments, '') AS comments, \
         coalesce((SELECT json_object_agg(k.type, k.n) FROM (SELECT it.type, count(*) AS n FROM dcim_interfacetemplate it \
                   WHERE it.device_type_id = t.id GROUP BY it.type) k), '{}'::json) AS ports, \
         (SELECT count(*) FROM dcim_interfacetemplate it WHERE it.device_type_id = t.id AND coalesce(it.poe_mode, '') <> '') AS poe_ports \
         FROM dcim_devicetype t ORDER BY t.model LIMIT 100", &[]).await
}

fn http() -> reqwest::Client {
    static C: Lazy<reqwest::Client> =
        Lazy::new(|| reqwest::Client::builder().timeout(Duration::from_secs(15)).build().expect("http client"));
    C.clone()
}

fn http_kind(e: &reqwest::Error) -> String {
    if e.is_status() { "HTTPError" } else if e.is_timeout() { "TimeoutError" } else if e.is_decode() { "JSONDecodeError" } else { "URLError" }.into()
}

pub async fn search_logs(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let minutes = int_arg(args.get("minutes"), 30).map_err(ToolError::Bad)?.clamp(5, 120);
    let around = text_or_empty(args, "around");
    let end: DateTime<FixedOffset> = if around.is_empty() {
        Utc::now().fixed_offset()
    } else {
        parse_iso(&around).ok_or_else(|| ToolError::Bad("around must be an ISO-8601 time".into()))?
    };
    let start = end - chrono::Duration::minutes(minutes);
    let stop = end + chrono::Duration::minutes(5);
    let ns = |t: DateTime<FixedOffset>| (t.timestamp() as i128 * 1_000_000_000 + t.timestamp_subsec_nanos() as i128).to_string();
    let query = format!("{{job=~\".+\"}} |= `{host}`");
    let loki = env("LOKI_URL", "http://loki:3100");
    let data: Value = http()
        .get(format!("{loki}/loki/api/v1/query_range"))
        .query(&[("query", query.as_str()), ("limit", "50"), ("direction", "backward"), ("start", &ns(start)), ("end", &ns(stop))])
        .send().await.and_then(|r| r.error_for_status()).map_err(|e| ToolError::Fail(http_kind(&e)))?
        .json().await.map_err(|e| ToolError::Fail(http_kind(&e)))?;
    let mut lines = Vec::new();
    for s in data.pointer("/data/result").and_then(Value::as_array).into_iter().flatten() {
        for v in s.get("values").and_then(Value::as_array).into_iter().flatten() {
            lines.push(v.get(1).cloned().unwrap_or(Value::Null));
        }
    }
    if lines.is_empty() {
        return Ok(json!({"note": "no log lines"}));
    }
    lines.truncate(50);
    Ok(json!({"window_minutes": minutes, "lines": lines}))
}

// --- device configuration, read from Oxidized's backups (user decision 2026-11-27) --------------
// Hermes never logs in to a device: it reads the config Oxidized backed up (within ~30 s of every
// change, hourly otherwise). Every string passes through redact() before it leaves.

fn quote(s: &str) -> String {
    // urllib.parse.quote(s): everything but unreserved characters and "/" is percent-encoded
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn oxidized(path: &str) -> TR<String> {
    let base = env("OXIDIZED_URL", "http://oxidized:8888");
    let r = http().get(format!("{base}{path}")).send().await.and_then(|r| r.error_for_status()).map_err(|e| ToolError::Fail(http_kind(&e)))?;
    let bytes = r.bytes().await.map_err(|e| ToolError::Fail(http_kind(&e)))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_json(text: &str) -> TR<Value> {
    serde_json::from_str(text).map_err(|_| ToolError::Fail("JSONDecodeError".into()))
}

/// Backups of this device, newest first; [] when Oxidized does not back it up.
async fn versions(host: &str) -> TR<Vec<Value>> {
    let nodes = parse_json(&oxidized("/nodes.json").await?)?;
    let known = nodes.as_array().into_iter().flatten().any(|n| n.get("name").and_then(Value::as_str) == Some(host));
    if !known {
        return Ok(vec![]); // Oxidized answers 500, not 404, for an unknown node
    }
    let v = parse_json(&oxidized(&format!("/node/version.json?node_full={}", quote(host))).await?)?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

pub fn change(v: &Value) -> TR<Value> {
    let time = v.get("time").and_then(Value::as_str).ok_or_else(|| ToolError::Fail("KeyError".into()))?;
    let t = DateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S %z").map_err(|_| ToolError::Bad(format!("time data '{time}' does not match format")))?;
    let bkk = t.with_timezone(&FixedOffset::east_opt(7 * 3600).unwrap());
    let msg = text_or_empty(v, "message");
    let what = match msg.split_once("with message") {
        Some((_, rest)) => rest.trim_matches(|c| c == ' ' || c == '\'').to_string(),
        None => msg.clone(),
    };
    let by = v.get("author").and_then(|a| a.get("name")).cloned().unwrap_or(Value::Null);
    Ok(json!({"at": bkk.format("%Y-%m-%d %H:%M:%S +07").to_string(), "by": by, "what": what}))
}

async fn version_text(host: &str, versions: &[Value], i: usize) -> TR<String> {
    let v = &versions[i];
    let q = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("node", host)
        .append_pair("group", "")
        .append_pair("oid", &text_or_empty(v, "oid"))
        .append_pair("date", &text_or_empty(v, "time"))
        .append_pair("num", &(versions.len() - i).to_string())
        .append_pair("format", "text")
        .finish();
    oxidized(&format!("/node/version/view?{q}")).await
}

/// The device's current configuration (latest Oxidized backup), secrets redacted.
pub async fn get_device_config(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let versions = versions(&host).await?;
    if versions.is_empty() {
        return Ok(json!({"note": "Oxidized has no backup of this device"}));
    }
    Ok(json!({"source": "Oxidized backup", "backed_up": change(&versions[0])?,
              "config": oxidized(&format!("/node/fetch/{}", quote(&host))).await?}))
}

/// Who changed the config and when (newest first), and the diff of the newest change.
pub async fn get_config_changes(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let count = int_arg(args.get("count"), 5).map_err(ToolError::Bad)?.clamp(1, 10) as usize;
    let versions = versions(&host).await?;
    if versions.is_empty() {
        return Ok(json!({"note": "Oxidized has no backup of this device"}));
    }
    let changes: Vec<Value> = versions.iter().take(count).map(change).collect::<TR<_>>()?;
    let mut out = Map::new();
    out.insert("changes".into(), Value::Array(changes));
    if versions.len() > 1 {
        let new = version_text(&host, &versions, 0).await?;
        let old = version_text(&host, &versions, 1).await?;
        let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        let diff: Vec<String> = noras_common::diff::unified_diff(&a, &b, "before", "after", 1)
            .into_iter()
            .filter(|l| !l.starts_with("---") && !l.starts_with("+++"))
            .take(200)
            .collect();
        let text = diff.join("\n");
        out.insert("latest_diff".into(), json!(if text.is_empty() { "no difference".to_string() } else { text }));
    }
    Ok(Value::Object(out))
}

async fn last_config_change(host: &str) -> TR<Value> {
    let versions = versions(host).await?;
    if versions.is_empty() {
        return Ok(json!({"note": "no config backup"}));
    }
    change(&versions[0])
}

/// The standard bundle Core gathers before any AI runs.
pub async fn collect_context(args: &Value) -> TR<Value> {
    let host = need_host(args)?;
    let h = json!({"host": host});
    let around = args.get("around").cloned().unwrap_or(Value::Null);
    let mut out = Map::new();
    let results: Vec<(&str, TR<Value>)> = vec![
        ("host", get_host(&h).await),
        ("interfaces", get_interfaces(&h).await),
        ("items", get_host_items(&h).await),
        ("open_problems", get_open_problems(&h).await),
        ("recent_events", get_recent_events(&json!({"host": host, "hours": 24})).await),
        ("netbox", get_netbox_device(&h).await),
        ("logs", search_logs(&json!({"host": host, "minutes": 30, "around": around})).await),
        ("last_config_change", last_config_change(&host).await),
    ];
    for (name, r) in results {
        // one source down must not lose the others
        out.insert(name.into(), r.unwrap_or_else(|e| json!({"error": format!("{name} unavailable: {}", e.kind())})));
    }
    Ok(Value::Object(out))
}

// --- learning record and skill catalogue --------------------------------------------------------

pub fn learning_dir() -> PathBuf {
    PathBuf::from(env("NORAS_LEARNING_DIR", "/learning"))
}
pub fn network_skills() -> PathBuf {
    PathBuf::from(env("NORAS_NETWORK_SKILLS", "/skills-network"))
}

/// 2026-12-01: Hermes also learns N.O.R.A.S. itself (category noras-system).
pub fn noras_system_skills() -> PathBuf {
    PathBuf::from(env("NORAS_SYSTEM_SKILLS", "/skills-noras-system"))
}

/// Directory of a learned skill (network or noras-system), if it exists.
pub fn learned_skill_dir(name: &str) -> Option<PathBuf> {
    [network_skills(), noras_system_skills()].into_iter().map(|d| d.join(name)).find(|d| d.join("SKILL.md").is_file())
}

fn learned_skill_names() -> Vec<String> {
    let mut names: Vec<String> = [network_skills(), noras_system_skills()].iter()
        .flat_map(|d| fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect::<Vec<_>>()).unwrap_or_default())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn read_jsonl(path: &PathBuf) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(path) else { return vec![] };
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect()
}

fn at_of(rec: &Value) -> TR<DateTime<FixedOffset>> {
    let at = rec.get("at").and_then(Value::as_str).ok_or_else(|| ToolError::Fail("KeyError".into()))?;
    parse_iso(at).ok_or_else(|| ToolError::Bad(format!("Invalid isoformat string: '{at}'")))
}

/// What Hermes saved since `since` (ISO time): guard 'saved' records with sources and the page
/// text it read, plus the current text of each network skill touched. Core only (the exam and
/// the learning report); the external AI cannot call this tool.
pub async fn learning_record(args: &Value) -> TR<Value> {
    let since_text = noras_common::pyjson::as_text(args.get("since"));
    let since_text = if args.get("since").map(Value::is_null).unwrap_or(true) { "None".to_string() } else { since_text };
    let since = parse_iso(&since_text).ok_or_else(|| ToolError::Bad(format!("Invalid isoformat string: '{since_text}'")))?;
    let dir = learning_dir();
    let mut saves = Vec::new();
    let mut blocked = 0;
    for kind in ["saved", "blocked"] {
        for rec in read_jsonl(&dir.join(format!("{kind}.jsonl"))) {
            if at_of(&rec)? < since {
                continue;
            }
            if kind == "saved" {
                saves.push(rec);
            } else {
                blocked += 1;
            }
        }
    }
    // 2026-11-27: the learning phase writes notes (guard note.jsonl); they are numbered note-1..n
    // (by time since the session start) and judged like skills in the written exam.
    let mut notes = Vec::new();
    let mut notebook = Map::new();
    for rec in read_jsonl(&dir.join("note.jsonl")) {
        if at_of(&rec)? < since {
            continue;
        }
        let nid = format!("note-{}", notes.len() + 1);
        let text: Vec<String> = rec.get("operations").and_then(Value::as_array).into_iter().flatten()
            .map(|o| text_or_empty(o, "content")).collect();
        let mut rec = rec.as_object().cloned().unwrap_or_default();
        rec.insert("skills".into(), json!([nid]));
        rec.insert("session_kind".into(), json!("learning"));
        rec.insert("tool".into(), json!("note"));
        notes.push(Value::Object(rec));
        notebook.insert(nid, json!(head(&text.join("\n"), 6000)));
    }
    let mut names: Vec<String> = saves.iter()
        .flat_map(|r| r.get("skills").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter_map(|v| v.as_str().map(String::from)).collect();
    names.sort();
    names.dedup();
    let mut skills = Map::new();
    for name in names {
        let path = learned_skill_dir(&name).unwrap_or_else(|| network_skills().join(&name)).join("SKILL.md");
        if valid_skill_name(&name) && path.is_file() {
            if let Ok(text) = fs::read_to_string(&path) {
                skills.insert(name, json!(head(&text, 12000)));
            }
        }
    }
    if !notes.is_empty() {
        // notes mode: the exam's material is the notebook, not skills
        saves.extend(notes);
        return Ok(json!({"saves": saves, "blocked": blocked, "skills": notebook, "notes": true}));
    }
    Ok(json!({"saves": saves, "blocked": blocked, "skills": skills}))
}

/// 2026-12-01 (user decision): every note of the last 90 days (the guard prunes older ones), for
/// Core to keep as the reference of the skills written from them. No page evidence.
pub async fn notebook(_args: &Value) -> TR<Value> {
    let notes: Vec<Value> = read_jsonl(&learning_dir().join("note.jsonl")).into_iter().map(|r| {
        let text: Vec<String> = r.get("operations").and_then(Value::as_array).into_iter().flatten().map(|o| text_or_empty(o, "content")).collect();
        json!({"at": r.get("at"), "session_id": r.get("session_id"), "content": head(&text.join("\n"), 6000),
               "sources": r.get("sources").cloned().unwrap_or(json!([])), "skills": r.get("skills").cloned().unwrap_or(json!([]))})
    }).collect();
    Ok(json!({"notes": notes}))
}

/// Every learned network skill (text, file times) and the guard's create/patch history (without
/// page evidence). Core only: it fills schema learning and the Zabbix skill board.
pub async fn skill_catalog(_args: &Value) -> TR<Value> {
    let mut skills = Map::new();
    for name in learned_skill_names() {
        let Some(dir) = learned_skill_dir(&name) else { continue };
        let path = dir.join("SKILL.md");
        if !(valid_skill_name(&name) && path.is_file()) {
            continue;
        }
        let (Ok(text), Ok(meta)) = (fs::read_to_string(&path), fs::metadata(&path)) else { continue };
        let modified = py_fromtimestamp(meta.modified().ok());
        let category = if dir.starts_with(noras_system_skills()) { "noras-system" } else { "network" };
        skills.insert(name, json!({"content": head(&text, 20000), "modified": noras_common::time::isoformat(&modified), "category": category}));
    }
    let saved = read_jsonl(&learning_dir().join("saved.jsonl"));
    for (name, info) in skills.iter_mut() {
        // the newest file anywhere in the skill (scripts/, references/…), not only SKILL.md
        let dir = learned_skill_dir(name);
        let newest = dir.as_deref().and_then(newest_file_time);
        let modified = newest.map(|t| py_fromtimestamp(Some(t)).fixed_offset());
        let linked = dir.as_deref().map(has_symlink).unwrap_or(false);
        let guarded = !linked && modified.map(|m| guard_wrote(&saved, name, m)).unwrap_or(true);
        info.as_object_mut().unwrap().insert("guarded".into(), json!(guarded));
    }
    let mut events = Vec::new();
    for rec in saved {
        if rec.get("tool").and_then(Value::as_str) != Some("skill_manage") {
            continue;
        }
        for op in rec.get("operations").and_then(Value::as_array).into_iter().flatten() {
            events.push(json!({"at": rec.get("at"), "action": op.get("action"), "name": op.get("name"),
                               "session_kind": rec.get("session_kind"),
                               "sources": rec.get("sources").cloned().unwrap_or(json!([]))}));
        }
    }
    // 2026-11-30: skills Hermes wanted to write outside the learning flow (guard proposal.jsonl);
    // Core queues them as learning topics.
    let proposals: Vec<Value> = read_jsonl(&learning_dir().join("proposal.jsonl")).into_iter()
        .map(|r| json!({"at": r.get("at"), "skill": r.get("skill"), "action": r.get("action"),
                        "content": r.get("content"), "why_not_saved": r.get("why_not_saved")}))
        .collect();
    Ok(json!({"skills": skills, "events": events, "proposals": proposals}))
}

/// 2026-12-02 (review): the guard's write filter is a denylist (curl -o, wget -O… get past it).
/// Whatever the route, a SKILL.md whose last change has no guard-approved skill_manage call
/// shortly before it was not written through the guard. The guard logs before the tool runs,
/// so the file time follows the log by seconds; 10 minutes of slack, 1 minute the other way.
pub fn guard_wrote(saved: &[Value], name: &str, modified: DateTime<FixedOffset>) -> bool {
    saved.iter().filter(|r| r.get("tool").and_then(Value::as_str) == Some("skill_manage")).any(|r| {
        let named = r.get("operations").and_then(Value::as_array).into_iter().flatten()
            .any(|o| o.get("name").and_then(Value::as_str) == Some(name));
        let lag = at_of(r).ok().map(|at| (modified - at).num_seconds());
        named && matches!(lag, Some(l) if (-60..=600).contains(&l))
    })
}

/// Newest change of any file in a directory tree (symlinks are not followed). The later of the
/// modification time and the inode change time: a writer can set the mtime (`touch -r`), but the
/// kernel sets the change time on every write, rename or touch (2026-12-02 live probe).
/// Source: https://doc.rust-lang.org/std/os/unix/fs/trait.MetadataExt.html#tymethod.ctime
pub fn newest_file_time(dir: &std::path::Path) -> Option<std::time::SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let mut newest = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        let t = if meta.is_dir() {
            newest_file_time(&entry.path())
        } else {
            let changed = u64::try_from(meta.ctime()).ok()
                .map(|s| std::time::UNIX_EPOCH + std::time::Duration::new(s, meta.ctime_nsec().clamp(0, 999_999_999) as u32));
            meta.modified().ok().max(changed)
        };
        newest = newest.max(t);
    }
    newest
}

/// True when the skill holds a symlink anywhere: skill_manage writes plain files only, and a link
/// could make Hermes load text from outside the skill.
pub fn has_symlink(dir: &std::path::Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|e| match fs::symlink_metadata(e.path()) {
        Ok(m) if m.file_type().is_symlink() => true,
        Ok(m) if m.is_dir() => has_symlink(&e.path()),
        _ => false,
    })
}

/// datetime.fromtimestamp(os.stat().st_mtime, utc): the time goes through a float and the
/// microseconds are rounded half-even, as Python does.
fn py_fromtimestamp(t: Option<std::time::SystemTime>) -> DateTime<Utc> {
    let secs = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let whole = secs.floor();
    let mut us = ((secs - whole) * 1e6).round_ties_even() as i64;
    let mut whole = whole as i64;
    if us >= 1_000_000 {
        whole += 1;
        us -= 1_000_000;
    }
    DateTime::<Utc>::from_timestamp(whole, (us * 1000) as u32).unwrap_or_else(Utc::now)
}

/// Skills the Admin installed from outside (user decision 2026-12-03): folders in Hermes' skills
/// root that the skills CLI lock (~/.agents/.skill-lock.json, written by `npx skills add`) names,
/// never the learned categories or N.O.R.A.S.' own. `present`: folder name -> SKILL.md text.
pub fn external_from(lock: &Value, present: &std::collections::BTreeMap<String, String>) -> Vec<Value> {
    const OWN: [&str; 3] = ["network", "noras-system", "noras"];
    let Some(skills) = lock.get("skills").and_then(Value::as_object) else { return vec![] };
    present.iter().filter(|(name, _)| !OWN.contains(&name.as_str())).filter_map(|(name, text)| {
        let l = skills.get(name)?;
        let (_, desc) = frontmatter_of(text);
        Some(json!({"name": name, "description": desc, "source": l.get("source"), "source_url": l.get("sourceUrl"),
                    "commit": l.get("commit"), "installed_at": l.get("installedAt"), "updated_at": l.get("updatedAt"),
                    "content": head(text, 20000)}))
    }).collect()
}

fn frontmatter_of(text: &str) -> (String, String) {
    let mut name = String::new();
    let mut desc = String::new();
    for line in text.lines().skip_while(|l| l.trim() != "---").skip(1).take_while(|l| l.trim() != "---") {
        if let Some(v) = line.strip_prefix("name:") { name = v.trim().to_string(); }
        if let Some(v) = line.strip_prefix("description:") { desc = v.trim().trim_matches('"').to_string(); }
    }
    (name, desc)
}

pub async fn external_skills(_args: &Value) -> TR<Value> {
    let root = PathBuf::from(env("HERMES_SKILLS_ROOT", "/skills-all"));
    let lock: Value = fs::read_to_string(env("SKILLS_LOCK", "/skills-lock.json")).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let mut present = std::collections::BTreeMap::new();
    for e in fs::read_dir(&root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // a real folder with a SKILL.md, links are not followed
        let is_dir = fs::symlink_metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false);
        if let (true, Ok(text)) = (is_dir, fs::read_to_string(e.path().join("SKILL.md"))) {
            present.insert(name, text);
        }
    }
    Ok(json!({"skills": external_from(&lock, &present)}))
}

pub const TOOL_NAMES: [&str; 15] = [
    "learning_record", "collect_context", "get_host", "get_interfaces", "get_host_items", "get_open_problems",
    "get_recent_events", "get_netbox_device", "search_logs", "get_device_config", "get_config_changes", "skill_catalog", "notebook", "device_specs",
    "external_skills",
];

pub async fn call(name: &str, args: &Value) -> TR<Value> {
    match name {
        "learning_record" => learning_record(args).await,
        "collect_context" => collect_context(args).await,
        "get_host" => get_host(args).await,
        "get_interfaces" => get_interfaces(args).await,
        "get_host_items" => get_host_items(args).await,
        "get_open_problems" => get_open_problems(args).await,
        "get_recent_events" => get_recent_events(args).await,
        "get_netbox_device" => get_netbox_device(args).await,
        "search_logs" => search_logs(args).await,
        "get_device_config" => get_device_config(args).await,
        "get_config_changes" => get_config_changes(args).await,
        "skill_catalog" => skill_catalog(args).await,
        "external_skills" => external_skills(args).await,
        "notebook" => notebook(args).await,
        "device_specs" => device_specs(args).await,
        _ => Err(ToolError::Bad("unknown tool".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_added_inside_a_skill_counts_as_a_change() {
        let dir = std::env::temp_dir().join(format!("ht-skill-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_764_590_400); // 2025-12-01
        let f = std::fs::File::create(dir.join("SKILL.md")).unwrap();
        f.set_modified(old).unwrap();
        std::fs::write(dir.join("scripts/run.sh"), "x").unwrap(); // now
        let newest = newest_file_time(&dir).unwrap();
        assert!(newest > old + std::time::Duration::from_secs(86_400), "the script, not SKILL.md");
        std::fs::remove_dir_all(&dir).ok();
    }

    // 2026-12-02 live probe: a script back-dated with `touch -r SKILL.md` passed as unchanged
    #[test]
    fn a_back_dated_file_still_counts_as_a_change() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("scripts")).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_764_590_400); // 2025-12-01
        let f = std::fs::File::create(dir.path().join("scripts/run.sh")).unwrap();
        f.set_modified(old).unwrap(); // mtime is set by the writer; the inode change time is not
        let newest = newest_file_time(dir.path()).unwrap();
        assert!(newest > old + std::time::Duration::from_secs(86_400), "the change time, not the forged mtime");
    }

    // 2026-12-02 live probe: a symlink to a file outside the skill passed as unchanged
    #[test]
    fn a_symlink_inside_a_skill_is_never_guarded() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("SKILL.md"), "x").unwrap();
        assert!(!has_symlink(dir.path()));
        std::fs::create_dir_all(dir.path().join("references")).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("references/a.md")).unwrap();
        assert!(has_symlink(dir.path()), "skill_manage writes plain files only");
    }

    #[test]
    fn skill_files_written_around_the_guard() {
        let saved = vec![json!({"at": "2026-12-01T12:00:00+00:00", "tool": "skill_manage", "operations": [{"action": "create", "name": "a"}]}),
                         json!({"at": "2026-12-01T12:00:00+00:00", "tool": "memory", "operations": [{"action": "add", "name": "b"}]})];
        let t = |s: &str| parse_iso(s).unwrap();
        assert!(guard_wrote(&saved, "a", t("2026-12-01T12:00:02+00:00")), "written right after the approved call");
        assert!(!guard_wrote(&saved, "a", t("2026-12-01T13:00:00+00:00")), "changed an hour later without the guard");
        assert!(!guard_wrote(&saved, "b", t("2026-12-01T12:00:02+00:00")), "memory is not skill_manage");
        assert!(!guard_wrote(&saved, "c", t("2026-12-01T12:00:02+00:00")), "never approved");
    }
    #[test]
    fn host_names() {
        assert!(need_host(&json!({"host": "Zabbix server"})).is_ok());
        assert!(need_host(&json!({"host": "sw-2960s-01"})).is_ok());
        assert!(need_host(&json!({"host": "x'; drop"})).is_err());
        assert!(need_host(&json!({"host": " lead"})).is_err());
        assert!(need_host(&json!({})).is_err());
    }
    #[test]
    fn oxidized_change() {
        let v = json!({"time": "2026-11-27 00:32:45 +0000", "author": {"name": "oxidized"},
                       "message": "update sw-2960s-01 with message 'config changed by admin'"});
        assert_eq!(change(&v).unwrap(), json!({"at": "2026-11-27 07:32:45 +07", "by": "oxidized", "what": "config changed by admin"}));
        assert_eq!(quote("Zabbix server"), "Zabbix%20server");
    }

    #[test]
    fn external_skills_are_the_ones_the_skills_cli_installed() {
        let lock = json!({"skills": {"find-skills": {"source": "vercel-labs/skills", "installedAt": "2026-11-29T14:04:41Z"},
                                     "network": {"source": "x/y"}}});
        let mut present = std::collections::BTreeMap::new();
        present.insert("find-skills".to_string(), "---\nname: find-skills\ndescription: Helps users discover skills\n---\nBody".to_string());
        present.insert("apple".to_string(), "---\nname: apple\n---".to_string()); // a Hermes built-in, not in the lock
        present.insert("network".to_string(), "x".to_string()); // learned skills are never external
        let ext = external_from(&lock, &present);
        assert_eq!(ext.len(), 1);
        assert_eq!(ext[0]["name"], "find-skills");
        assert_eq!(ext[0]["source"], "vercel-labs/skills");
        assert_eq!(ext[0]["description"], "Helps users discover skills");
    }
}
