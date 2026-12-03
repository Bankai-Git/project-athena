//! Script check of tool results before they go to the external AI (user decision 2026-11-25).
//!
//! The local GPT reviews only the first context. Tool results requested by the external AI are
//! checked here by code instead, under the rule that no sensitive data goes out:
//! * Only allow-listed fields per tool are kept (no serials, descriptions, primary IPs...).
//! * Every string is redacted (credentials, keys, tokens, SNMP) and identifiers are masked
//!   (IPv4, IPv6, MAC addresses).
//! * Log lines are limited in number and length; lines that look like configuration with
//!   credentials are dropped.
//! * Anything that cannot be parsed is not sent.
use noras_common::{head, pyjson, redact::redact_core as redact};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

static IPV4: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}(?:/\d{1,2})?\b").unwrap());
static MAC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b|\b(?:[0-9A-Fa-f]{4}\.){2}[0-9A-Fa-f]{4}\b").unwrap()
});
static IPV6_CANDIDATE: Lazy<fancy_regex::Regex> = Lazy::new(|| {
    fancy_regex::Regex::new(r"(?<![\w:])(?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4}(?:/\d{1,3})?(?![\w:])").unwrap()
});
pub static CONFIG_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(username|password|secret|snmp-server|crypto|key-string|pre-shared|community|tacacs|radius-server|aaa)\b").unwrap()
});

pub const MAX_STRING: usize = 200;
pub const MAX_LOG_LINES: usize = 20;
pub const MAX_CONFIG_LINES: usize = 150;
pub const MAX_DIFF_LINES: usize = 60;

/// tool -> fields that may leave the host (everything else is dropped)
pub fn allowed_fields(tool: &str) -> Option<&'static [&'static str]> {
    Some(match tool {
        "get_host_items" => &["name", "key_", "value", "units", "collected_at", "state", "error"],
        "get_interfaces" => &["interface_type", "port", "availability", "error"],
        "get_open_problems" => &["started_at", "name", "severity_name", "acknowledged"],
        "get_recent_events" => &["occurred_at", "status", "name", "severity"],
        "get_netbox_device" => &["status", "site", "role", "device_type", "note"],
        "search_logs" => &["window_minutes", "lines", "note"],
        "get_config_changes" => &["changes", "latest_diff", "note"],
        "get_device_config" => &["backed_up", "config", "note"],
        _ => return None,
    })
}

/// Redact credentials and mask network identifiers in free text.
pub fn mask(text: &str) -> String {
    let text = redact(text);
    let text = MAC.replace_all(&text, "[MAC]");
    let text = IPV4.replace_all(&text, "[IP]").into_owned();
    // times such as 08:40:37 have two colons and no "::"; real IPv6 has "::" or 5+ colons
    let mut out = String::new();
    let mut last = 0;
    for m in IPV6_CANDIDATE.find_iter(&text).flatten() {
        out.push_str(&text[last..m.start()]);
        let t = m.as_str();
        out.push_str(if t.contains("::") || t.matches(':').count() >= 5 { "[IP]" } else { t });
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

pub fn clean(value: &Value) -> Value {
    match value {
        Value::String(s) => {
            let m = mask(s);
            if noras_common::clen(&m) <= MAX_STRING { Value::String(m) } else { Value::String(format!("{}…", head(&m, MAX_STRING))) }
        }
        Value::Number(_) | Value::Bool(_) | Value::Null => value.clone(),
        other => Value::String(head(&mask(&pyjson::dumps(other)), MAX_STRING)),
    }
}

/// Config or diff lines safe to send: no '!' comments (Oxidized's header carries serial
/// numbers), no credential/SNMP/AAA lines, addresses masked.
pub fn config_lines(text: &str, diff: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for line in text.lines() {
        let first = line.chars().next();
        let body = if diff && matches!(first, Some('+' | '-' | ' ')) && !line.starts_with("@@") { &line[1..] } else { line };
        if body.trim().is_empty() || body.trim_start().starts_with('!') || CONFIG_LINE.is_match(body) {
            continue;
        }
        out.push(clean(&Value::String(line.to_string())));
    }
    out.truncate(if diff { MAX_DIFF_LINES } else { MAX_CONFIG_LINES });
    out
}

fn pick(obj: &Map<String, Value>, keys: &[&str]) -> Value {
    Value::Object(obj.iter().filter(|(k, _)| keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), clean(v))).collect())
}

/// A JSON string that is safe to send out, or a note that nothing is sent.
pub fn sanitize_tool_result(name: &str, text: &str) -> String {
    let Some(allowed) = allowed_fields(name) else {
        return pyjson::dumps(&json!({"error": "tool not allowed"}));
    };
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return pyjson::dumps(&json!({"note": "result withheld: could not be checked"}));
    };
    if let Value::Object(o) = &data {
        if o.len() == 1 && o.contains_key("error") {
            return pyjson::dumps(&json!({"error": clean(&o["error"])}));
        }
    }
    let rows: Vec<Value> = match &data {
        Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    };
    let special = ["lines", "changes", "latest_diff", "config", "backed_up"];
    let mut out = Vec::new();
    for row in rows.iter().take(40) {
        let Value::Object(row) = row else { continue };
        let mut kept: Map<String, Value> = row
            .iter()
            .filter(|(k, _)| allowed.contains(&k.as_str()) && !special.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), clean(v)))
            .collect();
        if name == "get_config_changes" {
            let changes: Vec<Value> = row.get("changes").and_then(Value::as_array).into_iter().flatten().take(5)
                .filter_map(|c| c.as_object().map(|c| pick(c, &["at", "by", "what"]))).collect();
            kept.insert("changes".into(), Value::Array(changes));
            if let Some(d) = row.get("latest_diff").filter(|d| truthy(d)) {
                kept.insert("latest_diff".into(), Value::Array(config_lines(&pyjson::as_text(Some(d)), true)));
            }
        }
        if name == "get_device_config" {
            if let Some(Value::Object(b)) = row.get("backed_up") {
                kept.insert("backed_up".into(), pick(b, &["at", "by", "what"]));
            }
            if let Some(c) = row.get("config").filter(|c| truthy(c)) {
                let lines: Vec<String> = config_lines(&pyjson::as_text(Some(c)), false).iter().map(|v| pyjson::as_text(Some(v))).collect();
                kept.insert("config".into(), Value::String(lines.join("\n")));
            }
        }
        if name == "search_logs" {
            if let Some(Value::Array(lines)) = row.get("lines") {
                let lines: Vec<Value> = lines.iter().map(|l| pyjson::as_text(Some(l)))
                    .filter(|l| !CONFIG_LINE.is_match(l)).take(MAX_LOG_LINES)
                    .map(|l| clean(&Value::String(l))).collect();
                kept.insert("lines".into(), Value::Array(lines));
            }
        }
        out.push(Value::Object(kept));
    }
    let result = if data.is_array() { Value::Array(out) } else { out.into_iter().next().unwrap_or(json!({})) };
    pyjson::dumps(&result)
}

/// Python truthiness of a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks() {
        assert_eq!(mask("from 192.168.100.2/24 mac 00:11:22:33:44:55 at 08:40:37"), "from [IP] mac [MAC] at 08:40:37");
        assert_eq!(mask("v6 fe80::1 and 2001:db8:0:0:0:0:0:1"), "v6 [IP] and [IP]");
        assert_eq!(mask("password secret1"), "password [REDACTED]");
    }
    #[test]
    fn tool_results() {
        let r = sanitize_tool_result("get_interfaces", r#"[{"interface_type": "SNMP", "address": "192.168.100.2", "port": "161", "availability": 1, "error": ""}]"#);
        assert_eq!(r, r#"[{"interface_type": "SNMP", "port": "161", "availability": 1, "error": ""}]"#);
        assert_eq!(sanitize_tool_result("get_host", "[]"), r#"{"error": "tool not allowed"}"#);
        assert_eq!(sanitize_tool_result("search_logs", "not json"), r#"{"note": "result withheld: could not be checked"}"#);
        let cfg = sanitize_tool_result("get_device_config", r#"{"backed_up": {"at": "x", "by": "y", "what": "z", "oid": 1}, "config": "! serial 123\nhostname SW\nusername admin secret 5 x\ninterface Vlan1\n ip address 10.0.0.1 255.255.255.0", "source": "Oxidized backup"}"#);
        assert_eq!(cfg, r#"{"backed_up": {"at": "x", "by": "y", "what": "z"}, "config": "hostname SW\ninterface Vlan1\n ip address [IP] [IP]"}"#);
    }
}
