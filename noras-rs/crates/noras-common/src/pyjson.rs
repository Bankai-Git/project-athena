//! JSON text laid out like Python's json.dumps(..., ensure_ascii=False): ", " and ": ".
use serde_json::Value;

pub fn dumps(v: &Value) -> String {
    let mut out = String::new();
    write(v, &mut out);
    out
}

/// json.dumps(v, ensure_ascii=False, sort_keys=sort, indent=indent, separators=sep).
/// With an indent, Python uses "," and ": " unless separators are given.
pub fn dumps_opts(v: &Value, sort_keys: bool, indent: Option<usize>, sep: Option<(&str, &str)>) -> String {
    let (item, key) = sep.unwrap_or(if indent.is_some() { (",", ": ") } else { (", ", ": ") });
    let mut out = String::new();
    write_opts(v, &mut out, sort_keys, indent, item, key, 0);
    out
}

fn write_opts(v: &Value, out: &mut String, sort: bool, indent: Option<usize>, item: &str, key: &str, level: usize) {
    let newline = |out: &mut String, level: usize| {
        if let Some(n) = indent {
            out.push('\n');
            out.push_str(&" ".repeat(n * level));
        }
    };
    match v {
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Object(o) if o.is_empty() => out.push_str("{}"),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(item);
                }
                newline(out, level + 1);
                write_opts(x, out, sort, indent, item, key, level + 1);
            }
            newline(out, level);
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            if sort {
                keys.sort();
            }
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(item);
                }
                newline(out, level + 1);
                out.push_str(&Value::String((*k).clone()).to_string());
                out.push_str(key);
                write_opts(&o[*k], out, sort, indent, item, key, level + 1);
            }
            newline(out, level);
            out.push('}');
        }
        other => out.push_str(&scalar(other)),
    }
}

/// Python's float repr (1e-05, 1.0) for numbers; strings as JSON.
fn scalar(v: &Value) -> String {
    if let Value::Number(n) = v {
        if n.is_f64() {
            let f = n.as_f64().unwrap_or(0.0);
            if f.is_finite() && f == f.trunc() && f.abs() < 1e16 {
                return format!("{f:.1}");
            }
            let s = format!("{f:?}");
            if let Some((m, e)) = s.split_once('e') {
                let (sign, digits) = if let Some(d) = e.strip_prefix('-') { ("-", d) } else { ("+", e) };
                return format!("{m}e{sign}{digits:0>2}");
            }
            return s;
        }
    }
    v.to_string()
}

fn write(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                write(x, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// Python's str(value) for a JSON value used as text: strings as they are, null as "None".
pub fn as_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "True".into() } else { "False".into() },
        Some(x) => x.to_string(),
    }
}

/// Python's str(value) where a missing value is None.
pub fn py_str(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        x => as_text(x),
    }
}

/// `str(d.get(key) or "")`: empty for missing/null/false/""/[]/{}/0.
pub fn text_or_empty(v: &Value, key: &str) -> String {
    match v.get(key) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(x) => as_text(Some(x)),
    }
}

/// Python's int(value) for a JSON argument (number or numeric string).
pub fn int_arg(v: Option<&Value>, default: i64) -> Result<i64, String> {
    match v {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)).ok_or_else(|| "invalid number".into()),
        Some(Value::String(s)) => s.trim().parse::<i64>().map_err(|_| format!("invalid literal for int() with base 10: '{s}'")),
        Some(Value::Bool(b)) => Ok(*b as i64),
        Some(_) => Err("int() argument must be a string or a number".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn layout() {
        assert_eq!(dumps(&json!({"a": [1, "ก"], "b": null})), "{\"a\": [1, \"ก\"], \"b\": null}");
        assert_eq!(int_arg(Some(&json!("12")), 0), Ok(12));
        assert!(int_arg(Some(&json!("x")), 0).is_err());
        assert_eq!(text_or_empty(&json!({"a": null}), "a"), "");
        let v = json!({"b": [1, {}], "a": "ก", "c": []});
        assert_eq!(dumps_opts(&v, true, Some(1), None), "{\n \"a\": \"ก\",\n \"b\": [\n  1,\n  {}\n ],\n \"c\": []\n}");
        assert_eq!(dumps_opts(&v, true, None, Some((",", ":"))), "{\"a\":\"ก\",\"b\":[1,{}],\"c\":[]}");
        assert_eq!(dumps_opts(&json!([1.0, 0.00001, 2.5]), false, None, None), "[1.0, 1e-05, 2.5]");
    }
}
