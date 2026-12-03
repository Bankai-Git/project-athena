//! Minimal Zabbix sender (trapper protocol): Core pushes values to trapper items at once.
//! Trapper items accept values only from container "core" (item setting "allowed hosts").
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug)]
pub struct ZabbixSenderError(pub String);
impl std::fmt::Display for ZabbixSenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ZabbixSenderError {}

/// Zabbix answers are small; never trust a peer's length field for the allocation.
const MAX_ANSWER: usize = 16 * 1024 * 1024;

fn packet(payload: &Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut out = b"ZBXD\x01".to_vec();
    out.extend_from_slice(&(body.len() as u64).to_le_bytes());
    out.extend(body);
    out
}

/// One request/answer in Zabbix's framed protocol (trapper "sender data" and agent "passive checks").
pub(crate) async fn exchange(server: &str, port: u16, payload: Value, timeout: f64) -> Result<Value, ZabbixSenderError> {
    let io = |e: std::io::Error| ZabbixSenderError(format!("{e}"));
    let t = Duration::from_secs_f64(timeout);
    let run = async {
        let mut sock = tokio::net::TcpStream::connect((server, port)).await.map_err(io)?;
        sock.write_all(&packet(&payload)).await.map_err(io)?;
        let mut head = [0u8; 13];
        let mut got = 0;
        while got < 13 {
            let n = sock.read(&mut head[got..]).await.map_err(io)?;
            if n == 0 {
                break;
            }
            got += n;
        }
        if got < 13 || &head[..4] != b"ZBXD" {
            return Err(ZabbixSenderError("unexpected answer from Zabbix".into()));
        }
        let size = u64::from_le_bytes(head[5..13].try_into().unwrap()) as usize;
        if size > MAX_ANSWER {
            return Err(ZabbixSenderError(format!("answer too large ({size} bytes)")));
        }
        let mut data = Vec::with_capacity(size);
        let mut buf = vec![0u8; 4096];
        while data.len() < size {
            let n = sock.read(&mut buf[..(size - data.len()).min(4096)]).await.map_err(io)?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
        }
        Ok(data)
    };
    let data = tokio::time::timeout(t, run).await.map_err(|_| ZabbixSenderError("timed out".into()))??;
    Ok(serde_json::from_slice(if data.is_empty() { b"{}" } else { &data }).unwrap_or(json!({})))
}

pub async fn send(server: &str, port: u16, host: &str, key: &str, value: &str) -> Result<Value, ZabbixSenderError> {
    let answer = exchange(server, port, json!({"request": "sender data", "data": [{"host": host, "key": key, "value": value}]}), 5.0).await?;
    let info = noras_common::pyjson::as_text(answer.get("info"));
    if answer.get("response").and_then(Value::as_str) != Some("success") || !info.contains("processed: 1") {
        let shown = if info.is_empty() { answer.to_string() } else { info };
        return Err(ZabbixSenderError(format!("Zabbix did not process the value: {shown}")));
    }
    Ok(answer)
}

/// Core's default server (ZABBIX_SERVER_HOST / ZABBIX_SERVER_PORT).
pub async fn send_env(host: &str, key: &str, value: &str) -> Result<Value, ZabbixSenderError> {
    let (server, port) = crate::config::zabbix_server();
    send(&server, port, host, key, value).await
}

/// Several values in one request ([(host, key, value)]). Returns Zabbix's info line
/// ("processed: n; failed: m; ..."); values for items that do not exist yet just fail.
pub async fn send_many(server: &str, port: u16, values: &[(String, String, String)]) -> Result<String, ZabbixSenderError> {
    let data: Vec<Value> = values.iter().map(|(h, k, v)| json!({"host": h, "key": k, "value": v})).collect();
    let answer = exchange(server, port, json!({"request": "sender data", "data": data}), 10.0).await?;
    if answer.get("response").and_then(Value::as_str) != Some("success") {
        return Err(ZabbixSenderError(format!("Zabbix refused the values: {answer}")));
    }
    Ok(noras_common::pyjson::as_text(answer.get("info")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn packet_layout() {
        let p = super::packet(&serde_json::json!({"a": 1}));
        assert_eq!(&p[..5], b"ZBXD\x01");
        assert_eq!(u64::from_le_bytes(p[5..13].try_into().unwrap()), 7);
        assert_eq!(&p[13..], b"{\"a\":1}");
    }
}
