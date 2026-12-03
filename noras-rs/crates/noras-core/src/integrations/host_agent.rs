//! The NORAS host's own Zabbix agent 2 (passive checks), 2026-12-01: the Discord button
//! "เปิด eno52 เพื่อ login" asks the same agent key as the Zabbix map script, so both take one
//! path: UserParameter `noras.uplink.login[<token>]` -> `sudo -n /usr/local/sbin/noras-uplink
//! login-mode <token>`; the host refuses a token that is not /etc/noras/uplink-token (review
//! 2026-12-01: any container could reach the agent). Core has it as NORAS_UPLINK_TOKEN.
use super::zabbix_sender::exchange;
use serde_json::{json, Value};

/// The agent key for a token (None = no usable token: hex only, so nothing reaches the shell).
pub fn uplink_login_key(token: &str) -> Option<String> {
    let t = token.trim();
    (t.len() >= 32 && t.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("noras.uplink.login[{t}]"))
}

fn target() -> (String, u16) {
    let t = crate::config::env("NORAS_HOST_AGENT", "host.docker.internal:10050");
    match t.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().unwrap_or(10050)),
        None => (t, 10050),
    }
}

/// The value of one passive check, or the agent's error text.
pub fn answer(v: &Value) -> Result<String, String> {
    let item = v.get("data").and_then(|d| d.get(0)).ok_or_else(|| "no data in the agent's answer".to_string())?;
    if let Some(e) = item.get("error").and_then(Value::as_str) {
        return Err(e.to_string());
    }
    Ok(item.get("value").map(|x| noras_common::pyjson::as_text(Some(x))).unwrap_or_default())
}

pub async fn get(key: &str, timeout_s: u32) -> Result<String, String> {
    let (host, port) = target();
    let req = json!({"request": "passive checks", "data": [{"key": key, "timeout": timeout_s}]});
    let v = exchange(&host, port, req, f64::from(timeout_s) + 2.0).await.map_err(|e| e.to_string())?;
    answer(&v)
}

pub async fn uplink_login_mode() -> Result<String, String> {
    let key = uplink_login_key(&crate::config::env("NORAS_UPLINK_TOKEN", ""))
        .ok_or_else(|| "NORAS_UPLINK_TOKEN is not set for Core".to_string())?;
    get(&key, 15).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers() {
        assert_eq!(answer(&json!({"version": "7.0.22", "data": [{"value": "OK: x"}]})), Ok("OK: x".into()));
        assert_eq!(answer(&json!({"data": [{"error": "Unknown metric system.run"}]})), Err("Unknown metric system.run".into()));
        assert!(answer(&json!({})).is_err());
        assert_eq!(uplink_login_key(&"ab".repeat(24)), Some(format!("noras.uplink.login[{}]", "ab".repeat(24))));
        assert_eq!(uplink_login_key("short"), None);
        assert_eq!(uplink_login_key(&format!("{};rm", "a".repeat(40))), None);
    }
}
