//! Guacamole device connections, kept in sync with Zabbix (user decision 2026-11-27).
//!
//! Every Zabbix host in "NORAS/Network devices" gets one SSH connection in Guacamole (schema
//! guacamole of database noras), named like the Zabbix host, readable by group "noras-admins".
//! No device user name or password is stored: the terminal asks at each login. Each session is
//! recorded (typescript + screen, without key presses). Zabbix map -> "NORAS -> Open CLI" ->
//! Core GET /cli/<host> -> redirect to that connection in Guacamole.
use crate::db::Pool;
use crate::integrations::zabbix_api::{ZabbixApiClient, ZabbixApiError};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const ADMIN_GROUP: &str = "noras-admins";
pub const REC: &str = "/var/lib/guacamole/recordings";

fn public_url() -> String {
    crate::config::env("GUACAMOLE_PUBLIC_URL", "http://127.0.0.1:8095/guacamole")
}

pub fn connection_params(ip: &str, host: &str) -> Vec<(&'static str, String)> {
    let stamp = format!("${{GUAC_DATE}}-${{GUAC_TIME}}-${{GUAC_USERNAME}}-{host}");
    vec![
        ("hostname", ip.into()), ("port", "22".into()), ("server-alive-interval", "30".into()), ("scrollback", "5000".into()),
        // Look and keys like PuTTY's defaults (user request 2026-11-27).
        ("font-name", "Liberation Mono".into()), ("font-size", "11".into()), ("color-scheme", "gray-black".into()),
        ("terminal-type", "xterm".into()), ("backspace", "127".into()),
        ("typescript-path", REC.into()), ("typescript-name", stamp.clone()),
        ("recording-path", REC.into()), ("recording-name", stamp), ("recording-include-keys", "false".into()),
    ]
}

pub fn client_url(connection_id: i32) -> String {
    let ident = base64::engine::general_purpose::STANDARD.encode(format!("{connection_id}\0c\0postgresql"));
    format!("{}/#/client/{}", public_url(), ident.trim_end_matches('='))
}

/// devices: [(host, ip)]. Creates missing connections and keeps their address current. Never
/// deletes (a removed device keeps its history). Returns the number created.
pub async fn sync_connections(pool: &Pool, devices: &[(String, String)]) -> sqlx::Result<usize> {
    let mut created = 0;
    let mut tx = pool.begin().await?;
    let group: Option<i32> = sqlx::query_scalar("SELECT entity_id FROM guacamole.guacamole_entity WHERE name = $1 AND type = 'USER_GROUP'")
        .bind(ADMIN_GROUP).fetch_optional(&mut *tx).await?;
    for (host, ip) in devices {
        if host.is_empty() || ip.is_empty() {
            continue;
        }
        let mut cid: Option<i32> = sqlx::query_scalar("SELECT connection_id FROM guacamole.guacamole_connection WHERE connection_name = $1 AND parent_id IS NULL")
            .bind(host).fetch_optional(&mut *tx).await?;
        if cid.is_none() {
            let new: i32 = sqlx::query_scalar("INSERT INTO guacamole.guacamole_connection (connection_name, protocol) VALUES ($1, 'ssh') RETURNING connection_id")
                .bind(host).fetch_one(&mut *tx).await?;
            created += 1;
            if let Some(g) = group {
                sqlx::query("INSERT INTO guacamole.guacamole_connection_permission (entity_id, connection_id, permission) VALUES ($1, $2, 'READ')")
                    .bind(g).bind(new).execute(&mut *tx).await?;
            }
            cid = Some(new);
        }
        let cid = cid.unwrap();
        let have: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
            "SELECT parameter_name, parameter_value FROM guacamole.guacamole_connection_parameter WHERE connection_id = $1")
            .bind(cid).fetch_all(&mut *tx).await?.into_iter().collect();
        for (k, v) in connection_params(ip, host) {
            match have.get(k) {
                None => {
                    sqlx::query("INSERT INTO guacamole.guacamole_connection_parameter VALUES ($1, $2, $3)").bind(cid).bind(k).bind(&v).execute(&mut *tx).await?;
                }
                // the device moved: follow Zabbix
                Some(old) if k == "hostname" && *old != v => {
                    sqlx::query("UPDATE guacamole.guacamole_connection_parameter SET parameter_value = $3 WHERE connection_id = $1 AND parameter_name = $2")
                        .bind(cid).bind(k).bind(&v).execute(&mut *tx).await?;
                }
                _ => {}
            }
        }
    }
    tx.commit().await?;
    if created > 0 {
        tracing::info!("Guacamole: {created} device connection(s) created");
    }
    Ok(created)
}

pub async fn connection_id(pool: &Pool, host: &str) -> sqlx::Result<Option<i32>> {
    sqlx::query_scalar("SELECT connection_id FROM guacamole.guacamole_connection WHERE connection_name = $1 AND parent_id IS NULL")
        .bind(host).fetch_optional(pool).await
}

/// [(host, ip)] for hosts in NORAS/Network devices (their main interface address).
pub async fn zabbix_devices(zabbix: &ZabbixApiClient) -> Result<Vec<(String, String)>, ZabbixApiError> {
    let groups = zabbix.call("hostgroup.get", json!({"output": ["groupid"], "filter": {"name": ["NORAS/Network devices"]}})).await?;
    let ids: Vec<Value> = groups.as_array().into_iter().flatten().filter_map(|g| g.get("groupid").cloned()).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let hosts = zabbix.call("host.get", json!({"output": ["host"], "groupids": ids, "selectInterfaces": ["ip", "dns", "useip", "main"]})).await?;
    let mut out = Vec::new();
    for h in hosts.as_array().into_iter().flatten() {
        let main = h.get("interfaces").and_then(Value::as_array).into_iter().flatten().find(|i| i.get("main").and_then(Value::as_str) == Some("1"));
        if let Some(m) = main {
            let addr = if m.get("useip").and_then(Value::as_str) == Some("1") { m.get("ip") } else { m.get("dns") };
            out.push((noras_common::pyjson::as_text(h.get("host")), noras_common::pyjson::as_text(addr)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn client_link() {
        // Python: base64("1\0c\0postgresql") without padding
        assert!(client_url(1).ends_with("/#/client/MQBjAHBvc3RncmVzcWw"));
        let p = connection_params("192.168.100.2", "sw");
        assert_eq!(p[0], ("hostname", "192.168.100.2".to_string()));
        assert!(p.iter().any(|(k, v)| *k == "recording-name" && v == "${GUAC_DATE}-${GUAC_TIME}-${GUAC_USERNAME}-sw"));
    }
}
