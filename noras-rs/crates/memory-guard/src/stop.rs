//! Result type: Block is the policy answer, Fail an unexpected error (fail closed).
use super::*;

#[derive(Debug)]
pub enum Stop {
    Block { message: String, detail: Map<String, Value> },
    Fail(String),
}

pub type R<T> = Result<T, Stop>;

impl From<anyhow::Error> for Stop {
    fn from(e: anyhow::Error) -> Self {
        Stop::Fail(error_kind(&e))
    }
}
impl From<rusqlite::Error> for Stop {
    fn from(_: rusqlite::Error) -> Self {
        Stop::Fail("OperationalError".into())
    }
}
impl From<std::io::Error> for Stop {
    fn from(_: std::io::Error) -> Self {
        Stop::Fail("OSError".into())
    }
}

pub(crate) fn error_kind(e: &anyhow::Error) -> String {
    let s = e.to_string();
    if s.starts_with("psql") {
        "RuntimeError".into()
    } else {
        s.split(':').next().unwrap_or("Error").to_string()
    }
}

pub fn block<T>(message: impl Into<String>) -> R<T> {
    Err(Stop::Block { message: message.into(), detail: Map::new() })
}

pub fn block_with<T>(message: impl Into<String>, detail: &[(&str, &str)]) -> R<T> {
    let mut m = Map::new();
    for (k, v) in detail {
        m.insert((*k).to_string(), Value::String((*v).to_string()));
    }
    Err(Stop::Block { message: message.into(), detail: m })
}

/// What main() prints for a Stop (and logs it as "blocked").
pub fn answer(stop: Stop) -> String {
    let (message, detail) = match stop {
        Stop::Block { message, detail } => (message, detail),
        Stop::Fail(kind) => (format!("guard error ({kind}); not saved"), Map::new()),
    };
    let mut rec = Map::new();
    rec.insert("reason".into(), Value::String(message.clone()));
    rec.extend(detail);
    log("blocked", rec);
    json!({"action": "block", "message": format!("N.O.R.A.S. learning policy: {message}")}).to_string()
}
