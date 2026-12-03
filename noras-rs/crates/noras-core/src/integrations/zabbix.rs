//! Map Zabbix webhook alerts into Core Events. Every field is untrusted evidence.
use crate::api::validate::{self, Errors, StrRule};
use crate::events::EventInput;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

pub const ZABBIX_SOURCE: &str = "zabbix";

#[derive(Debug, Clone, Default)]
pub struct ZabbixWebhookInput {
    pub event_id: String,
    pub event_value: String,
    pub event_update: bool,
    pub event_date: String,
    pub event_time: String,
    pub recovery_date: Option<String>,
    pub recovery_time: Option<String>,
    pub update_date: Option<String>,
    pub update_time: Option<String>,
    pub event_name: String,
    pub severity: String,
    pub nseverity: i64,
    pub opdata: String,
    pub tags: Vec<(String, String)>,
    pub host: String,
    pub host_name: String,
    pub host_ip: String,
    pub trigger_id: String,
    pub update_action: String,
    pub update_message: String,
}

static EVENT_ID: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{1,20}$").unwrap());
static DATE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{4}\.\d{2}\.\d{2}$").unwrap());
static TIME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{2}:\d{2}:\d{2}$").unwrap());
static TRIGGER: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{0,20}$").unwrap());

const FIELDS: [&str; 21] = ["event_id", "event_value", "event_update", "event_date", "event_time", "recovery_date", "recovery_time",
    "update_date", "update_time", "event_name", "severity", "nseverity", "opdata", "tags", "host", "host_name", "host_ip",
    "trigger_id", "update_action", "update_message", "_"];

fn pat(p: &'static Regex) -> StrRule<'static> {
    StrRule { min: 0, max: usize::MAX, pattern: Some(p), strip: true }
}

/// Validate the body sent by `zabbix/media-types/noras-core-webhook.yaml`.
pub fn parse(body: &Value) -> Result<ZabbixWebhookInput, Errors> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &FIELDS[..20], true, &mut e) else { return Err(e) };
    // blank recovery/update dates and times count as missing
    let mut o: Map<String, Value> = o.clone();
    for k in ["recovery_date", "recovery_time", "update_date", "update_time"] {
        if matches!(o.get(k), Some(Value::String(s)) if s.trim().is_empty()) {
            o.remove(k);
        }
    }
    let s = |f: &str, req: bool, r: StrRule, e: &mut Errors| validate::string(&o, f, req, r, e);
    let mut tags = Vec::new();
    match o.get("tags") {
        None => {}
        Some(Value::Array(a)) if a.len() <= 100 => {
            for (i, t) in a.iter().enumerate() {
                let Some(t) = t.as_object() else {
                    e.add(&["tags", &i.to_string()], "Input should be a valid dictionary or object to extract fields from", "model_type");
                    continue;
                };
                let tag = validate::string(t, "tag", true, validate::rule(0, 256), &mut e);
                let value = validate::string(t, "value", false, validate::rule(0, 256), &mut e).unwrap_or_default();
                if let Some(tag) = tag {
                    tags.push((tag, value));
                }
            }
        }
        Some(Value::Array(_)) => e.add(&["tags"], "List should have at most 100 items after validation", "too_long"),
        Some(_) => e.add(&["tags"], "Input should be a valid list", "list_type"),
    }
    let input = ZabbixWebhookInput {
        event_id: s("event_id", true, pat(&EVENT_ID), &mut e).unwrap_or_default(),
        event_value: validate::literal(&o, "event_value", &["0", "1"], None, &mut e).unwrap_or_default(),
        event_update: validate::boolean(&o, "event_update", false, &mut e),
        event_date: s("event_date", true, pat(&DATE), &mut e).unwrap_or_default(),
        event_time: s("event_time", true, pat(&TIME), &mut e).unwrap_or_default(),
        recovery_date: s("recovery_date", false, pat(&DATE), &mut e),
        recovery_time: s("recovery_time", false, pat(&TIME), &mut e),
        update_date: s("update_date", false, pat(&DATE), &mut e),
        update_time: s("update_time", false, pat(&TIME), &mut e),
        event_name: s("event_name", true, validate::rule(1, 2048), &mut e).unwrap_or_default(),
        severity: s("severity", false, validate::rule(0, 64), &mut e).unwrap_or_default(),
        nseverity: validate::integer(&o, "nseverity", 0, 5, &mut e).unwrap_or(0),
        opdata: s("opdata", false, validate::rule(0, 2048), &mut e).unwrap_or_default(),
        tags,
        host: s("host", true, validate::rule(1, 256), &mut e).unwrap_or_default(),
        host_name: s("host_name", false, validate::rule(0, 256), &mut e).unwrap_or_default(),
        host_ip: s("host_ip", false, validate::rule(0, 64), &mut e).unwrap_or_default(),
        trigger_id: s("trigger_id", false, pat(&TRIGGER), &mut e).unwrap_or_default(),
        update_action: s("update_action", false, validate::rule(0, 256), &mut e).unwrap_or_default(),
        update_message: s("update_message", false, validate::rule(0, 2048), &mut e).unwrap_or_default(),
    };
    if e.is_empty() { Ok(input) } else { Err(e) }
}

/// Check `Authorization: Bearer <token>` in constant time.
pub fn is_authorized(authorization: Option<&str>, expected: &str) -> bool {
    let Some(auth) = authorization.filter(|a| !a.is_empty()) else { return false };
    if expected.is_empty() {
        return false;
    }
    let (scheme, supplied) = auth.split_once(' ').unwrap_or((auth, ""));
    if scheme.to_lowercase() != "bearer" || supplied.is_empty() {
        return false;
    }
    noras_common::compare_digest(supplied.trim(), expected)
}

fn timestamp(date: &str, time: &str, zone: chrono_tz::Tz) -> DateTime<chrono_tz::Tz> {
    let naive = NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y.%m.%d %H:%M:%S").unwrap_or_default();
    zone.from_local_datetime(&naive).earliest().unwrap_or_else(|| zone.from_utc_datetime(&naive))
}

fn iso(t: &DateTime<chrono_tz::Tz>) -> String {
    noras_common::time::isoformat(&t.fixed_offset())
}

/// One webhook delivery as a deduplicable Core Event. `{EVENT.DATE}`/`{EVENT.TIME}` carry no
/// offset, so `zone` must match the Zabbix server timezone (ZABBIX_TIMEZONE).
pub fn to_event_input(a: &ZabbixWebhookInput, zone: chrono_tz::Tz) -> EventInput {
    let started = timestamp(&a.event_date, &a.event_time, zone);
    let (kind, occurred, source_event_id) = if a.event_update {
        let t = match (&a.update_date, &a.update_time) {
            (Some(d), Some(t)) => timestamp(d, t, zone),
            _ => started,
        };
        ("problem_update", t, format!("{}:update:{}", a.event_id, iso(&t)))
    } else if a.event_value == "1" {
        ("problem", started, format!("{}:problem", a.event_id))
    } else {
        let t = match (&a.recovery_date, &a.recovery_time) {
            (Some(d), Some(t)) => timestamp(d, t, zone),
            _ => started,
        };
        ("recovery", t, format!("{}:recovery", a.event_id))
    };
    let mut payload = json!({
        "zabbix_event_id": a.event_id, "status": kind, "problem_started_at": iso(&started), "name": a.event_name,
        "severity": a.severity, "severity_level": a.nseverity, "operational_data": a.opdata,
        "tags": a.tags.iter().map(|(t, v)| json!({"tag": t, "value": v})).collect::<Vec<_>>(),
        "host": {"technical_name": a.host, "visible_name": a.host_name, "ip": a.host_ip},
        "trigger_id": a.trigger_id, "evidence_trust": "untrusted_external"});
    if a.event_update {
        payload["update"] = json!({"action": a.update_action, "message": a.update_message});
    }
    EventInput { source: ZABBIX_SOURCE.into(), source_event_id, event_type: format!("zabbix.{kind}"),
                 occurred_at: occurred.with_timezone(&Utc), payload }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body() -> Value {
        json!({"event_id": "1309", "event_value": "1", "event_date": "2026.11.29", "event_time": "20:00:05",
               "event_name": "High CPU", "severity": "Warning", "nseverity": "2", "host": "sw-2960s-01",
               "host_name": "SW-2960S-01", "tags": [{"tag": "class", "value": "network"}], "recovery_date": " "})
    }
    #[test]
    fn problem_event() {
        let a = parse(&body()).unwrap();
        let e = to_event_input(&a, chrono_tz::Asia::Bangkok);
        assert_eq!(e.source_event_id, "1309:problem");
        assert_eq!(e.event_type, "zabbix.problem");
        assert_eq!(e.occurred_at.to_rfc3339(), "2026-11-29T13:00:05+00:00");
        assert_eq!(e.payload["problem_started_at"], "2026-11-29T20:00:05+07:00");
        assert_eq!(e.payload["severity_level"], 2);
        assert_eq!(e.payload["tags"], json!([{"tag": "class", "value": "network"}]));
        assert!(e.payload.get("update").is_none());
    }
    #[test]
    fn update_and_recovery() {
        let mut b = body();
        b["event_update"] = json!("true");
        b["update_date"] = json!("2026.11.29");
        b["update_time"] = json!("20:10:00");
        let e = to_event_input(&parse(&b).unwrap(), chrono_tz::Asia::Bangkok);
        assert_eq!(e.source_event_id, "1309:update:2026-11-29T20:10:00+07:00");
        assert_eq!(e.payload["update"], json!({"action": "", "message": ""}));
        let mut b = body();
        b["event_value"] = json!("0");
        let e = to_event_input(&parse(&b).unwrap(), chrono_tz::Asia::Bangkok);
        assert_eq!((e.source_event_id.as_str(), e.event_type.as_str()), ("1309:recovery", "zabbix.recovery"));
    }
    #[test]
    fn refuses_bad_bodies() {
        let mut b = body();
        b["extra"] = json!(1);
        b["event_id"] = json!("x");
        let errs = parse(&b).unwrap_err();
        assert_eq!(errs.0.len(), 2);
        assert!(is_authorized(Some("Bearer abc"), "abc"));
        assert!(is_authorized(Some("bearer  abc "), "abc"));
        assert!(!is_authorized(Some("Basic abc"), "abc"));
        assert!(!is_authorized(None, "abc"));
    }
}
