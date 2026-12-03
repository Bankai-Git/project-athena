//! Client for hermes-tools (SERVER UBUNTU 1): fixed, read-only, redacted data tools.
use crate::http;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct HermesToolsError(pub String);
impl std::fmt::Display for HermesToolsError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for HermesToolsError {}

#[derive(Clone)]
pub struct HermesToolsClient {
    base: String,
    token: String,
    timeout: f64,
}

impl HermesToolsClient {
    pub fn new(base_url: &str, token: &str, timeout: f64) -> Self {
        Self { base: base_url.trim_end_matches('/').to_string(), token: token.to_string(), timeout }
    }

    pub fn from_env(timeout: f64) -> Self {
        Self::new(&crate::config::hermes_tools_url(), &crate::config::env("HERMES_TOOLS_TOKEN", ""), timeout)
    }

    /// The tool's redacted result text.
    pub async fn call(&self, name: &str, args: &Value) -> Result<String, HermesToolsError> {
        let r = http::client().post(format!("{}/tools/{name}", self.base)).timeout(http::secs(self.timeout))
            .header("Content-Type", "application/json").header("Authorization", format!("Bearer {}", self.token))
            .body(args.to_string()).send().await
            .map_err(|e| HermesToolsError(format!("hermes-tools {name}: {}", http::kind(&e))))?;
        let status = r.status().as_u16();
        let body: Option<Value> = r.json().await.ok();
        if status >= 400 {
            let detail = body.as_ref().map(|b| noras_common::pyjson::as_text(b.get("error"))).unwrap_or_default();
            return Err(HermesToolsError(format!("hermes-tools {name}: HTTP {status} {detail}").trim().to_string()));
        }
        match body.as_ref().and_then(|b| b.get("result")) {
            Some(r) => Ok(noras_common::pyjson::as_text(Some(r))),
            None => Err(HermesToolsError(format!("hermes-tools {name}: KeyError"))),
        }
    }

    /// POST an admin action (X-Admin-Token) and return the JSON answer.
    pub async fn admin(&self, path: &str, admin_token: &str, args: &Value, timeout: f64) -> Result<Value, HermesToolsError> {
        let r = http::client().post(format!("{}{path}", self.base)).timeout(http::secs(timeout))
            .header("Content-Type", "application/json").header("Authorization", format!("Bearer {}", self.token))
            .header("X-Admin-Token", admin_token).body(args.to_string()).send().await
            .map_err(|e| HermesToolsError(format!("hermes-tools {path}: {}", http::kind(&e))))?;
        let status = r.status().as_u16();
        let body: Value = r.json().await.unwrap_or(Value::Null);
        if status >= 400 {
            return Err(HermesToolsError(format!("hermes-tools {path}: HTTP {status} {}", noras_common::pyjson::as_text(body.get("error"))).trim().to_string()));
        }
        Ok(body)
    }
}
