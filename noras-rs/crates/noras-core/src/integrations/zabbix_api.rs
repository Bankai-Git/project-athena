//! Zabbix API client used by Core (posting analyses back, reading hosts/events, maps...).
//!
//! The analysis is added as a message on the Zabbix problem (event.acknowledge, action "add
//! message"). That update makes Zabbix Alerting run the action's update operations, so Zabbix
//! itself notifies the administrator (and Core).
use crate::http;
use noras_common::{head, redact::redact_core};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const ZABBIX_MESSAGE_LIMIT: usize = 2048;
pub const ACTION_ADD_MESSAGE: i64 = 4;
pub const HEADER: &str = "[Hermes AI วิเคราะห์]\n";

#[derive(Debug, Clone)]
pub struct ZabbixApiError(pub String);
impl std::fmt::Display for ZabbixApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ZabbixApiError {}

/// Zabbix forwards this text to Discord (outside the host): never let a secret through.
pub fn format_problem_message(analysis: &str) -> String {
    let message = format!("{HEADER}{}", redact_core(analysis.trim()));
    if noras_common::clen(&message) > ZABBIX_MESSAGE_LIMIT {
        return format!("{}…", head(&message, ZABBIX_MESSAGE_LIMIT - 1));
    }
    message
}

#[derive(Clone)]
pub struct ZabbixApiClient {
    url: String,
    token: String,
    timeout: f64,
}

impl ZabbixApiClient {
    pub fn new(url: &str, token: &str) -> Self {
        Self { url: url.to_string(), token: token.to_string(), timeout: 15.0 }
    }

    /// Core's own client from the environment (ZABBIX_API_URL / ZABBIX_API_TOKEN).
    pub fn from_env() -> Self {
        Self::new(&crate::config::zabbix_api_url(), &crate::config::env("ZABBIX_API_TOKEN", ""))
    }

    /// Any API method, with Core's token (its user's permissions apply).
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, ZabbixApiError> {
        self.call_with(method, params, Some(&self.token)).await
    }

    /// A call with another (or no) token, e.g. user.login / user.checkAuthentication.
    pub async fn call_with(&self, method: &str, params: Value, token: Option<&str>) -> Result<Value, ZabbixApiError> {
        let body = json!({"jsonrpc": "2.0", "method": method, "params": params, "id": 1});
        let mut req = http::client().post(&self.url).timeout(http::secs(self.timeout))
            .header("Content-Type", "application/json-rpc").body(body.to_string());
        if let Some(t) = token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let data: Value = match req.send().await {
            Ok(r) => r.json().await.map_err(|e| ZabbixApiError(format!("Zabbix API request failed: {}", http::kind(&e))))?,
            Err(e) => return Err(ZabbixApiError(format!("Zabbix API request failed: {}", http::kind(&e)))),
        };
        if let Some(err) = data.get("error") {
            let msg = format!("Zabbix API {method}: {} {}", noras_common::pyjson::py_str(err.get("message")),
                              noras_common::pyjson::py_str(err.get("data")));
            return Err(ZabbixApiError(head(&msg, 500)));
        }
        Ok(data.get("result").cloned().unwrap_or(Value::Null))
    }

    pub async fn add_problem_message(&self, zabbix_event_id: &str, analysis: &str) -> Result<(), ZabbixApiError> {
        self.call("event.acknowledge", json!({"eventids": [zabbix_event_id], "action": ACTION_ADD_MESSAGE,
                                              "message": format_problem_message(analysis)})).await?;
        Ok(())
    }

    /// Resolved problems since `since_epoch` that a human administrator commented on.
    /// [{eventid, name, host, host_name, host_groups, notes}] — messages from N.O.R.A.S.
    /// service users are not confirmations.
    pub async fn confirmed_resolutions(&self, since_epoch: i64, system_users: &HashSet<String>) -> Result<Vec<Value>, ZabbixApiError> {
        let events = self.call("event.get", json!({
            "source": 0, "object": 0, "value": 1, "time_from": since_epoch,
            "output": ["eventid", "name", "r_eventid", "clock"],
            "selectAcknowledges": ["userid", "username", "message", "clock"],
            "selectHosts": ["host", "name"], "sortfield": ["eventid"], "sortorder": "ASC", "limit": 200})).await?;
        let events = events.as_array().cloned().unwrap_or_default();
        let mut hostids: Vec<String> = events.iter()
            .flat_map(|e| e.get("hosts").and_then(Value::as_array).cloned().unwrap_or_default())
            .filter_map(|h| h.get("hostid").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)).collect();
        hostids.sort();
        hostids.dedup();
        let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
        if !hostids.is_empty() {
            let hosts = self.call("host.get", json!({"hostids": hostids, "output": ["hostid"], "selectHostGroups": ["name"]})).await?;
            for h in hosts.as_array().into_iter().flatten() {
                let names = h.get("hostgroups").and_then(Value::as_array).into_iter().flatten().filter_map(|g| g.get("name").cloned()).collect();
                groups.insert(noras_common::pyjson::as_text(h.get("hostid")), names);
            }
        }
        // Match service users by id: the User role cannot see an administrator's name, so a
        // hidden name must count as a human, and a known service id never does.
        let users = self.call("user.get", json!({"output": ["userid", "username"]})).await?;
        let system_ids: HashSet<String> = users.as_array().into_iter().flatten()
            .filter(|u| u.get("username").and_then(Value::as_str).map(|n| system_users.contains(n)).unwrap_or(false))
            .map(|u| noras_common::pyjson::as_text(u.get("userid"))).collect();
        let mut out = Vec::new();
        for e in events {
            let r = e.get("r_eventid").map(|v| noras_common::pyjson::as_text(Some(v))).unwrap_or_else(|| "0".into());
            if r.is_empty() || r == "0" {
                continue; // still open
            }
            let notes: Vec<Value> = e.get("acknowledges").and_then(Value::as_array).into_iter().flatten()
                .filter(|a| {
                    let msg = a.get("message").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    !msg.is_empty()
                        && !a.get("userid").map(|u| system_ids.contains(&noras_common::pyjson::as_text(Some(u)))).unwrap_or(false)
                        && !a.get("username").and_then(Value::as_str).map(|n| system_users.contains(n)).unwrap_or(false)
                })
                .map(|a| Value::String(a.get("message").and_then(Value::as_str).unwrap_or("").trim().to_string()))
                .collect();
            let host = e.get("hosts").and_then(Value::as_array).and_then(|h| h.first()).cloned().unwrap_or(json!({}));
            if !notes.is_empty() {
                let hid = noras_common::pyjson::as_text(host.get("hostid"));
                out.push(json!({"eventid": noras_common::pyjson::as_text(e.get("eventid")), "name": e.get("name").cloned().unwrap_or(json!("")),
                                "host": host.get("host").cloned().unwrap_or(json!("")), "host_name": host.get("name").cloned().unwrap_or(json!("")),
                                "host_groups": groups.get(&hid).cloned().unwrap_or_default(), "notes": notes}));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn message_is_redacted_and_cut() {
        assert_eq!(format_problem_message(" password=abc "), format!("{HEADER}password=[REDACTED]"));
        let long = "ก".repeat(3000);
        let m = format_problem_message(&long);
        assert_eq!(noras_common::clen(&m), ZABBIX_MESSAGE_LIMIT);
        assert!(m.ends_with('…'));
    }
}
