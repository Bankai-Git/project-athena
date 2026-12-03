//! Zabbix API for the setup tools: Admin login (password from ZABBIX_API_PASSWORD or typed,
//! never echoed), plain calls and the small idempotent helpers every script uses.
use anyhow::{anyhow, Result};
use serde_json::{json, Map, Value};
use std::time::Duration;

pub struct Api {
    pub url: String,
    pub token: Option<String>,
}

pub fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

/// A secret typed by the user (no echo), unless the environment variable has it.
/// Typed once per run (2026-11-30: commands that log in twice ask only once); kept in memory only.
pub fn secret(var: &str, prompt: &str) -> Result<String> {
    static TYPED: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
    if let Ok(v) = std::env::var(var) {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    if let Some((_, v)) = TYPED.lock().unwrap().iter().find(|(k, _)| k == var) {
        return Ok(v.clone());
    }
    let v = rpassword::prompt_password(prompt)?;
    TYPED.lock().unwrap().push((var.to_string(), v.clone()));
    Ok(v)
}

impl Api {
    pub fn new() -> Self {
        Self { url: env("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php"), token: None }
    }

    /// Log in as ZABBIX_API_USER (default Admin).
    pub fn login() -> Result<Self> {
        let mut api = Self::new();
        let password = secret("ZABBIX_API_PASSWORD", "Zabbix Admin password: ")?;
        let token = api.call("user.login", json!({"username": env("ZABBIX_API_USER", "Admin"), "password": password}))?;
        api.token = Some(token.as_str().unwrap_or_default().to_string());
        Ok(api)
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
        let mut req = agent.post(&self.url).set("Content-Type", "application/json-rpc");
        if let Some(t) = &self.token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        let body: Value = req.send_string(&json!({"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).to_string())
            .map_err(|e| anyhow!("{method}: {e}"))?.into_json()?;
        if let Some(err) = body.get("error") {
            return Err(anyhow!("{method}: {err}"));
        }
        Ok(body.get("result").cloned().unwrap_or(Value::Null))
    }

    /// The `key` of the first result of `method` with output [key] (None when nothing matches).
    pub fn one(&self, method: &str, params: Value, key: &str) -> Result<Option<String>> {
        let mut p = params.as_object().cloned().unwrap_or_default();
        p.insert("output".into(), json!([key]));
        let res = self.call(method, Value::Object(p))?;
        Ok(res.as_array().and_then(|a| a.first()).map(|r| noras_common::pyjson::as_text(r.get(key))))
    }

    /// The group id, created when missing (hostgroup / templategroup).
    pub fn group(&self, kind: &str, name: &str) -> Result<String> {
        if let Some(id) = self.one(&format!("{kind}.get"), json!({"filter": {"name": [name]}}), "groupid")? {
            return Ok(id);
        }
        Ok(noras_common::pyjson::as_text(self.call(&format!("{kind}.create"), json!({"name": name}))?["groupids"].get(0)))
    }
}

impl Default for Api {
    fn default() -> Self {
        Self::new()
    }
}

/// dict(a, **b)
pub fn merge(a: &Value, b: &Value) -> Value {
    let mut m: Map<String, Value> = a.as_object().cloned().unwrap_or_default();
    for (k, v) in b.as_object().cloned().unwrap_or_default() {
        m.insert(k, v);
    }
    Value::Object(m)
}

/// {k: v for k, v in obj.items() if k not in drop}
pub fn without(obj: &Value, drop: &[&str]) -> Value {
    Value::Object(obj.as_object().cloned().unwrap_or_default().into_iter().filter(|(k, _)| !drop.contains(&k.as_str())).collect())
}

pub fn text(v: &Value, k: &str) -> String {
    noras_common::pyjson::as_text(v.get(k))
}

/// result["<key>"][0] as text (the id a create call returns).
pub fn id0(v: &Value, key: &str) -> String {
    noras_common::pyjson::as_text(v.get(key).and_then(|a| a.get(0)))
}
