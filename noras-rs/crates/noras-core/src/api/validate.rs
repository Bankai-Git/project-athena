//! Request validation with FastAPI's 422 envelope:
//! {"error": {"code": "validation_error", "message": "Request data is invalid.", "details": [...]}}
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::{json, Map, Value};

#[derive(Debug, Default)]
pub struct Errors(pub Vec<Value>);

impl Errors {
    pub fn add(&mut self, loc: &[&str], message: &str, kind: &str) {
        let mut l: Vec<Value> = vec![json!("body")];
        l.extend(loc.iter().map(|s| json!(s)));
        self.0.push(json!({"location": l, "message": message, "type": kind}));
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn body(&self) -> Value {
        json!({"error": {"code": "validation_error", "message": "Request data is invalid.", "details": self.0}})
    }
}

/// The body must be an object; unknown fields are refused when `forbid` (extra="forbid").
pub fn object<'a>(body: &'a Value, allowed: &[&str], forbid: bool, errs: &mut Errors) -> Option<&'a Map<String, Value>> {
    let Some(o) = body.as_object() else {
        errs.add(&[], "Input should be a valid dictionary or object to extract fields from", "model_attributes_type");
        return None;
    };
    if forbid {
        for k in o.keys() {
            if !allowed.contains(&k.as_str()) {
                errs.add(&[k], "Extra inputs are not permitted", "extra_forbidden");
            }
        }
    }
    Some(o)
}

pub struct StrRule<'a> {
    pub min: usize,
    pub max: usize,
    pub pattern: Option<&'a Regex>,
    pub strip: bool,
}

/// A string field (str_strip_whitespace, min/max length, pattern). None = missing (when optional).
pub fn string(o: &Map<String, Value>, field: &str, required: bool, rule: StrRule, errs: &mut Errors) -> Option<String> {
    match o.get(field) {
        None => {
            if required {
                errs.add(&[field], "Field required", "missing");
            }
            None
        }
        Some(Value::String(s)) => {
            let s = if rule.strip { s.trim().to_string() } else { s.clone() };
            let n = s.chars().count();
            if n < rule.min {
                errs.add(&[field], &format!("String should have at least {} character{}", rule.min, if rule.min == 1 { "" } else { "s" }), "string_too_short");
                return None;
            }
            if n > rule.max {
                errs.add(&[field], &format!("String should have at most {} characters", rule.max), "string_too_long");
                return None;
            }
            if let Some(p) = rule.pattern {
                if !p.is_match(&s) {
                    errs.add(&[field], &format!("String should match pattern '{}'", p.as_str()), "string_pattern_mismatch");
                    return None;
                }
            }
            Some(s)
        }
        Some(Value::Null) if !required => None,
        Some(_) => {
            errs.add(&[field], "Input should be a valid string", "string_type");
            None
        }
    }
}

pub fn rule(min: usize, max: usize) -> StrRule<'static> {
    StrRule { min, max, pattern: None, strip: true }
}

/// An aware datetime (ISO string or epoch number), converted to UTC.
pub fn aware_time(o: &Map<String, Value>, field: &str, errs: &mut Errors) -> Option<DateTime<Utc>> {
    match o.get(field) {
        None => {
            errs.add(&[field], "Field required", "missing");
            None
        }
        Some(Value::String(s)) => {
            let t = s.trim();
            let has_zone = t.ends_with('Z') || t.ends_with('z') || t.rfind(['+', '-']).map(|i| i > 10).unwrap_or(false);
            match noras_common::time::parse_iso(t) {
                Some(d) if has_zone => Some(d.with_timezone(&Utc)),
                Some(_) => {
                    errs.add(&[field], "Value error, occurred_at must include a timezone.", "value_error");
                    None
                }
                None => {
                    errs.add(&[field], "Input should be a valid datetime", "datetime_from_date_parsing");
                    None
                }
            }
        }
        Some(Value::Number(n)) => n.as_f64().and_then(|f| DateTime::<Utc>::from_timestamp(f.trunc() as i64, ((f.fract()) * 1e9) as u32)),
        Some(_) => {
            errs.add(&[field], "Input should be a valid datetime", "datetime_type");
            None
        }
    }
}

pub fn object_field(o: &Map<String, Value>, field: &str, required: bool, errs: &mut Errors) -> Option<Value> {
    match o.get(field) {
        None if required => {
            errs.add(&[field], "Field required", "missing");
            None
        }
        None => Some(json!({})),
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => {
            errs.add(&[field], "Input should be a valid dictionary", "dict_type");
            None
        }
    }
}

/// One of the allowed literal values.
pub fn literal(o: &Map<String, Value>, field: &str, allowed: &[&str], default: Option<&str>, errs: &mut Errors) -> Option<String> {
    match o.get(field) {
        None => match default {
            Some(d) => Some(d.to_string()),
            None => {
                errs.add(&[field], "Field required", "missing");
                None
            }
        },
        Some(Value::String(s)) if allowed.contains(&s.trim()) => Some(s.trim().to_string()),
        Some(_) => {
            let shown: Vec<String> = allowed.iter().map(|a| format!("'{a}'")).collect();
            errs.add(&[field], &format!("Input should be {}", shown.join(" or ")), "literal_error");
            None
        }
    }
}

pub fn boolean(o: &Map<String, Value>, field: &str, default: bool, errs: &mut Errors) -> bool {
    match o.get(field) {
        None => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => n.as_i64() == Some(1),
        Some(Value::String(s)) => match s.trim().to_lowercase().as_str() {
            "true" | "1" | "yes" | "on" | "t" | "y" => true,
            "false" | "0" | "no" | "off" | "f" | "n" => false,
            _ => {
                errs.add(&[field], "Input should be a valid boolean", "bool_parsing");
                default
            }
        },
        Some(_) => {
            errs.add(&[field], "Input should be a valid boolean", "bool_type");
            default
        }
    }
}

pub fn integer(o: &Map<String, Value>, field: &str, lo: i64, hi: i64, errs: &mut Errors) -> Option<i64> {
    let v = match o.get(field) {
        None => {
            errs.add(&[field], "Field required", "missing");
            return None;
        }
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    };
    match v {
        None => {
            errs.add(&[field], "Input should be a valid integer", "int_parsing");
            None
        }
        Some(n) if n < lo => {
            errs.add(&[field], &format!("Input should be greater than or equal to {lo}"), "greater_than_equal");
            None
        }
        Some(n) if n > hi => {
            errs.add(&[field], &format!("Input should be less than or equal to {hi}"), "less_than_equal");
            None
        }
        n => n,
    }
}
