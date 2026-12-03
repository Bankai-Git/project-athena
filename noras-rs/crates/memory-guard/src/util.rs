//! Small helpers.
use super::*;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

pub(crate) fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub(crate) fn clen(s: &str) -> usize {
    s.chars().count()
}

pub fn tokens(text: &str) -> HashSet<String> {
    let low = text.to_lowercase().replace('-', " ");
    TOKEN
        .find_iter(&low)
        .map(|m| m.as_str().to_string())
        .filter(|t| !STOP.contains(&t.as_str()) && !STOP_EXTRA.contains(&t.as_str()) && clen(t) > 1)
        .collect()
}

pub fn frontmatter(content: &str) -> (String, String) {
    static NAME: Lazy<Regex> = Lazy::new(|| re(r"(?m)^name:\s*(.+)$"));
    static DESC: Lazy<Regex> = Lazy::new(|| re(r"(?m)^description:\s*(.+)$"));
    let get = |r: &Regex| r.captures(content).map(|c| c[1].trim().to_string()).unwrap_or_default();
    (get(&NAME), get(&DESC))
}

/// Python's `str(value or "")` for one JSON field (strings as they are, others as JSON).
pub fn field(op: &Value, key: &str) -> String {
    match op.get(key) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(v) => v.to_string(),
    }
}

/// `str(op.get(a) or op.get(b) or "")`.
pub(crate) fn first_field(op: &Value, keys: &[&str]) -> String {
    keys.iter().map(|k| field(op, k)).find(|s| !s.is_empty()).unwrap_or_default()
}

pub(crate) fn action(op: &Value) -> String {
    field(op, "action")
}

/// Python's json.dumps(..., ensure_ascii=False) layout (", " and ": "), so texts and
/// focus words match what the Python guard produced.
pub fn py_json(v: &Value) -> String {
    let mut out = String::new();
    write_py_json(v, &mut out);
    out
}

pub(crate) fn write_py_json(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_py_json(x, out);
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
                write_py_json(x, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

pub fn log(kind: &str, detail: Map<String, Value>) {
    let dir = learn_dir();
    let _ = fs::create_dir_all(&dir);
    let mut rec = Map::new();
    rec.insert("at".into(), Value::String(now_iso()));
    rec.insert("kind".into(), Value::String(kind.into()));
    rec.extend(detail);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("{kind}.jsonl"))) {
        let _ = writeln!(f, "{}", Value::Object(rec));
    }
    if kind == "note" {
        prune_notes(&dir.join("note.jsonl"), Utc::now());
    }
}

/// 2026-12-01 (user decision): notes are kept 90 days as the reference of the skills written
/// from them, then dropped. Lines that cannot be read are kept.
pub const NOTE_KEEP_DAYS: i64 = 90;
pub fn keep_note_line(line: &str, now: DateTime<Utc>) -> bool {
    let at = serde_json::from_str::<Value>(line).ok()
        .and_then(|v| v.get("at").and_then(Value::as_str).and_then(|a| DateTime::parse_from_rfc3339(a).ok()));
    match at {
        Some(at) => now - at.with_timezone(&Utc) <= chrono::Duration::days(NOTE_KEEP_DAYS),
        None => true,
    }
}
pub(crate) fn prune_notes(path: &Path, now: DateTime<Utc>) {
    let Ok(text) = fs::read_to_string(path) else { return };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let kept: Vec<&str> = lines.iter().copied().filter(|l| keep_note_line(l, now)).collect();
    if kept.len() == lines.len() {
        return;
    }
    let tmp = path.with_extension("jsonl.tmp");
    if fs::write(&tmp, kept.join("\n") + "\n").is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

pub(crate) fn obj(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}
