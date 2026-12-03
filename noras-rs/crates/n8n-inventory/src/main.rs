//! n8n-inventory: the real N.O.R.A.S. structure, read-only, for the n8n canvas page.
//!
//! Reads the Docker Engine through the mounted socket and answers GET /inventory with a
//! *filtered* summary of every N.O.R.A.S. container (project/service, image, state, health,
//! restarts, networks, ports). Never env, mounts, labels or commands; only GET requests to
//! Docker. Also checks HTTPS reachability of the external services (no credentials) and TCP to
//! the host Zabbix agent (cached CHECK_CACHE_SECONDS). Only n8n can reach it (no host port).
//! Rust port (2026-11-30) of n8n/inventory/server.py.
// musl's built-in malloc is slow under many threads (tokio); mimalloc is not.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn docker_get(path: &str) -> Result<Value, String> {
    let sock = env("DOCKER_SOCK", "/var/run/docker.sock");
    let mut s = UnixStream::connect(&sock).map_err(|e| format!("ConnectionError: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n").map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("bad docker answer")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if status != "200" {
        return Err(format!("RuntimeError: docker {path}: HTTP {status}"));
    }
    serde_json::from_slice(&raw[split + 4..]).map_err(|e| e.to_string())
}

fn t(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(x) => x.to_string(),
    }
}

fn ports(inspect: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut map: Vec<(String, Value)> = inspect.pointer("/NetworkSettings/Ports").and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    map.sort_by(|a, b| a.0.cmp(&b.0));
    for (cport, binds) in map {
        match binds.as_array().filter(|a| !a.is_empty()) {
            Some(bs) => {
                for b in bs {
                    let ip = match t(b, "HostIp") { s if s.is_empty() => "0.0.0.0".to_string(), s => s };
                    out.push(format!("{ip}:{}→{cport}", t(b, "HostPort")));
                }
            }
            None => out.push(format!("{cport} (ภายใน)")),
        }
    }
    out
}

fn containers() -> Result<Vec<Value>, String> {
    let prefix = env("PROJECT_PREFIX", "noras");
    let mut result = Vec::new();
    for c in docker_get("/containers/json?all=1")?.as_array().into_iter().flatten() {
        let labels = c.get("Labels").cloned().unwrap_or(json!({}));
        let project = t(&labels, "com.docker.compose.project");
        if !project.starts_with(&prefix) {
            continue;
        }
        let inspect = docker_get(&format!("/containers/{}/json", t(c, "Id")))?;
        let state = inspect.get("State").cloned().unwrap_or(json!({}));
        let mut networks: Vec<String> = inspect.pointer("/NetworkSettings/Networks").and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        networks.sort();
        result.push(json!({
            "name": t(&inspect, "Name").trim_start_matches('/'), "project": project, "service": t(&labels, "com.docker.compose.service"),
            "image": t(c, "Image"), "state": t(&state, "Status"), "status": t(c, "Status"),
            "health": state.pointer("/Health/Status").cloned().unwrap_or(Value::Null),
            "restarts": inspect.get("RestartCount").cloned().unwrap_or(json!(0)),
            "oom_killed": state.get("OOMKilled").and_then(Value::as_bool).unwrap_or(false),
            "exit_code": state.get("ExitCode").cloned().unwrap_or(Value::Null),
            "started_at": state.get("StartedAt").cloned().unwrap_or(Value::Null), "networks": networks, "ports": ports(&inspect)}));
    }
    result.sort_by(|a, b| (t(a, "project"), t(a, "service")).cmp(&(t(b, "project"), t(b, "service"))));
    Ok(result)
}

fn https_check(key: &str, url: &str) -> Value {
    let t0 = Instant::now();
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(6)).redirects(0).build();
    let code = match agent.get(url).set("User-Agent", "noras-inventory").call() {
        Ok(r) => r.status(),
        Err(ureq::Error::Status(c, _)) => c,
        Err(ureq::Error::Transport(e)) => {
            let kind = format!("{:?}", e.kind());
            return json!({"key": key, "ok": false, "ms": null, "detail": format!("ติดต่อไม่ได้: {kind}")});
        }
    };
    let ok = code < 500;
    json!({"key": key, "ok": ok, "ms": t0.elapsed().as_millis() as i64, "detail": format!("HTTP {code}{}", if ok { " (เข้าถึงได้)" } else { "" })})
}

fn tcp_check(key: &str, target: &str) -> Value {
    let port = target.rsplit(':').next().unwrap_or("");
    let t0 = Instant::now();
    let addr = target.to_socket_addrs().ok().and_then(|mut a| a.next());
    match addr.map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(4))) {
        Some(Ok(_)) => json!({"key": key, "ok": true, "ms": t0.elapsed().as_millis() as i64, "detail": format!("TCP {port} เปิดอยู่")}),
        Some(Err(e)) => json!({"key": key, "ok": false, "ms": null, "detail": format!("TCP {port} ติดต่อไม่ได้: {:?}", e.kind())}),
        None => json!({"key": key, "ok": false, "ms": null, "detail": format!("TCP {port} ติดต่อไม่ได้: gaierror")}),
    }
}

static CACHE: Mutex<Option<(Instant, Vec<Value>)>> = Mutex::new(None);

fn outside_checks() -> Vec<Value> {
    let mut cache = CACHE.lock().unwrap();
    let max_age: f64 = env("CHECK_CACHE_SECONDS", "60").parse().unwrap_or(60.0);
    if let Some((at, data)) = cache.as_ref() {
        if at.elapsed().as_secs_f64() < max_age && !data.is_empty() {
            return data.clone();
        }
    }
    let checks: Vec<(String, String)> = env("EXTERNAL_CHECKS", "typhoon|https://api.opentyphoon.ai/v1/models,discord|https://discord.com/api/v10/gateway")
        .split(',').filter_map(|c| c.split_once('|').map(|(k, u)| (k.to_string(), u.to_string()))).collect();
    let host_agent = env("HOST_AGENT", "host.docker.internal:10050");
    let mut handles: Vec<std::thread::JoinHandle<Value>> = checks.into_iter().map(|(k, u)| std::thread::spawn(move || https_check(&k, &u))).collect();
    handles.push(std::thread::spawn(move || tcp_check("host-agent", &host_agent)));
    // TCP_CHECKS "key|host:port,..." (2026-11-30: the switch SW-2960S-01 by SSH, nothing sent).
    for (k, target) in env("TCP_CHECKS", "").split(',').filter_map(|c| c.split_once('|').map(|(k, t)| (k.to_string(), t.to_string()))) {
        handles.push(std::thread::spawn(move || tcp_check(&k, &target)));
    }
    let data: Vec<Value> = handles.into_iter().map(|h| h.join().unwrap_or(Value::Null)).collect();
    *cache = Some((Instant::now(), data.clone()));
    data
}

fn send(s: &mut TcpStream, code: u16, body: &Value) {
    let text = body.to_string();
    let reason = match code { 200 => "OK", 404 => "Not Found", _ => "Bad Gateway" };
    let _ = write!(s, "HTTP/1.0 {code} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{text}", text.len());
}

fn handle(mut s: TcpStream) {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut line = String::new();
    if BufReader::new(&s).read_line(&mut line).is_err() {
        return;
    }
    let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
    match path.as_str() {
        "/health" => send(&mut s, 200, &json!({"status": "ok"})),
        "/inventory" => match containers() {
            Ok(c) => send(&mut s, 200, &json!({"generated_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(), "containers": c, "outside": outside_checks()})),
            Err(e) => send(&mut s, 502, &json!({"error": e.chars().take(300).collect::<String>()})),
        },
        _ => send(&mut s, 404, &json!({"error": "not found"})),
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--health") {
        let ok = TcpStream::connect("127.0.0.1:8080").map(|mut s| {
            let _ = s.write_all(b"GET /health HTTP/1.0\r\n\r\n");
            let mut r = String::new();
            let _ = s.read_to_string(&mut r);
            r.contains(" 200 ")
        }).unwrap_or(false);
        std::process::exit(if ok { 0 } else { 1 });
    }
    let listener = TcpListener::bind("0.0.0.0:8080").expect("bind 8080");
    for s in listener.incoming().flatten() {
        std::thread::spawn(move || handle(s));
    }
}
