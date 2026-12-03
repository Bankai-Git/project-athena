//! Remove secrets from text before it leaves the host.
//! `redact_tools` is hermes-tools' layer, `redact_core` is Core's own layer (both kept, so one
//! missed pattern in either place is not enough to leak).
use once_cell::sync::Lazy;
use regex::{Captures, Regex};

pub const MARK: &str = "[REDACTED]";

const KEYWORD: &str = concat!(
    r#"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|authpass\w*|privpass\w*|"#,
    r#"community|psk|key-string|pre-shared-key)\b(\s*[:=]\s*|\s+(?:[0-9]\s+)?)("[^"]*"|'[^']*'|\S+)"#
);
const SNMP: &str = r"(?i)\b(snmp-server\s+(?:community|user|host)\s+)(\S+(?:\s+\S+){0,8})";
const ENABLE: &str = r"(?i)\b(enable\s+(?:secret|password)\s+(?:\d\s+)?)(\S+)";
const USERNAME: &str = r"(?i)\b(username\s+\S+\s+(?:privilege\s+\d+\s+)?(?:secret|password)\s+(?:\d\s+)?)(\S+)";
const BEARER: &str = r"(?i)\bbearer\s+[A-Za-z0-9._~+/-]{8,}=*";
const PRIVATE_KEY: &str = r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----";
const JWT: &str = r"\b(?:eyJ[A-Za-z0-9_-]{10,}\.){2}[A-Za-z0-9_-]{10,}\b";

fn compile(list: &[&str]) -> Vec<Regex> {
    list.iter().map(|p| Regex::new(p).expect("valid regex")).collect()
}

static TOOLS: Lazy<Vec<Regex>> = Lazy::new(|| compile(&[KEYWORD, SNMP, ENABLE, USERNAME, BEARER, PRIVATE_KEY, JWT]));
static CORE: Lazy<Vec<Regex>> = Lazy::new(|| compile(&[KEYWORD, SNMP, BEARER, PRIVATE_KEY, JWT]));

/// Same rule as the Python code: 3 groups keep group 1 + 2, 2 groups keep group 1, else all.
fn apply(patterns: &[Regex], text: &str) -> String {
    let mut text = text.to_string();
    for p in patterns {
        let groups = p.captures_len() - 1;
        text = p
            .replace_all(&text, |c: &Captures| match groups {
                g if g >= 3 => format!("{}{}{MARK}", &c[1], &c[2]),
                2 => format!("{}{MARK}", &c[1]),
                _ => MARK.to_string(),
            })
            .into_owned();
    }
    text
}

/// hermes-tools' patterns (also enable/username lines).
pub fn redact_tools(text: &str) -> String {
    apply(&TOOLS, text)
}

/// Core's patterns (app/analysis/redact.py).
pub fn redact_core(text: &str) -> String {
    apply(&CORE, text)
}

/// Redact every string inside a JSON value (keys untouched), so it stays valid JSON.
pub fn redact_value(v: &serde_json::Value, f: fn(&str) -> String) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::String(s) => Value::String(f(s)),
        Value::Array(a) => Value::Array(a.iter().map(|x| redact_value(x, f)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), redact_value(x, f))).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_like_python() {
        assert_eq!(redact_tools("password=abc next"), "password=[REDACTED] next");
        assert_eq!(redact_tools("enable secret 5 $1$abc"), "enable secret 5 [REDACTED]");
        assert_eq!(redact_tools("username admin privilege 15 secret 5 $1$x"), "username admin privilege 15 secret 5 [REDACTED]");
        assert_eq!(redact_tools("snmp-server community public RO"), "snmp-server community [REDACTED]");
        assert_eq!(redact_tools("Authorization: Bearer abcdefgh12345"), "Authorization: [REDACTED]");
        assert_eq!(redact_tools("key: \"a b c\" end"), "key: \"a b c\" end");
        assert_eq!(redact_tools("token: \"a b c\" end"), "token: [REDACTED] end");
        assert_eq!(redact_core("enable secret 5 $1$abc"), "enable secret 5 [REDACTED]");
        assert_eq!(redact_core("-----BEGIN RSA PRIVATE KEY-----\nx\n-----END RSA PRIVATE KEY-----"), "[REDACTED]");
    }
}
