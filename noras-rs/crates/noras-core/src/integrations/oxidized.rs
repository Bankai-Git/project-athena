//! Back up a device in Oxidized right after its config changes (user decision 2026-11-27).
//!
//! Cisco IOS logs `%SYS-5-CONFIG_I: Configured from vty0 by admin (192.168.100.1)` when someone
//! leaves configuration mode. fluent-bit-mgmt forwards that line to Core; Core waits
//! CONFIG_BACKUP_QUIET_SECONDS for the edits to settle (several `conf t` sessions in a row give one
//! backup), then asks Oxidized to back the device up now (`PUT /node/next/<node>`). The change is
//! also pushed to Zabbix (trapper `noras.config.change`).
use crate::http;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

static CONFIG_I: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"%SYS-5-CONFIG_I:\s*Configured from (?P<src>\S+) by (?P<user>[^\s(]+)(?:\s+on\s+(?P<line>\S+))?(?:\s*\((?P<addr>[^)]+)\))?").unwrap()
});

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigChange {
    pub by: String,
    pub via: String,
    pub from: String,
}

/// {by, via, from} for a CONFIG_I line; None for anything else.
pub fn parse_config_change(message: &str) -> Option<ConfigChange> {
    let m = CONFIG_I.captures(message)?;
    let via = m.name("line").or_else(|| m.name("src")).map(|x| x.as_str().to_string()).unwrap_or_default();
    Some(ConfigChange { by: m["user"].to_string(), via, from: m.name("addr").map(|a| a.as_str().trim().to_string()).unwrap_or_default() })
}

pub fn describe(change: &ConfigChange) -> String {
    let text = format!("config changed by {} via {}", change.by, change.via);
    if change.from.is_empty() { text } else { format!("{text} ({})", change.from) }
}

#[derive(Clone)]
pub struct OxidizedClient {
    base: String,
    timeout: f64,
}

impl OxidizedClient {
    pub fn new(base_url: &str) -> Self {
        Self { base: base_url.trim_end_matches('/').to_string(), timeout: 10.0 }
    }

    pub fn from_env() -> Self {
        Self::new(&crate::config::env("OXIDIZED_URL", "http://oxidized:8888"))
    }

    pub async fn backup_now(&self, node: &str, user: &str, msg: &str) -> anyhow::Result<()> {
        let body = json!({"user": user, "email": "noras-core@localhost", "msg": msg});
        // oxidized-web answers the PUT with 303 See Other: do not follow, it is success
        static NO_REDIRECT: once_cell::sync::Lazy<reqwest::Client> = once_cell::sync::Lazy::new(|| {
            reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().expect("http client")
        });
        let r = NO_REDIRECT.put(format!("{}/node/next/{node}", self.base)).timeout(http::secs(self.timeout))
            .header("Content-Type", "application/json").body(body.to_string()).send().await
            .map_err(|e| anyhow::anyhow!("Oxidized request failed: {}", http::kind(&e)))?;
        let code = r.status().as_u16();
        if code >= 400 {
            anyhow::bail!("Oxidized HTTP {code}");
        }
        Ok(())
    }

    pub async fn get_text(&self, path: &str, timeout: f64) -> anyhow::Result<String> {
        let r = http::client().get(format!("{}{path}", self.base)).timeout(http::secs(timeout)).send().await?;
        if !r.status().is_success() {
            anyhow::bail!("Oxidized HTTP {}", r.status().as_u16());
        }
        Ok(String::from_utf8_lossy(&r.bytes().await?).into_owned())
    }

    pub async fn get_json(&self, path: &str, timeout: f64) -> anyhow::Result<Value> {
        Ok(serde_json::from_str(&self.get_text(path, timeout).await?)?)
    }
}

pub fn quiet_seconds() -> f64 {
    crate::config::env_f64("CONFIG_BACKUP_QUIET_SECONDS", 20.0)
}

/// One backup per device after its edits have been quiet for `quiet` seconds.
#[derive(Clone)]
pub struct ConfigBackupScheduler {
    client: OxidizedClient,
    quiet: f64,
    pending: Arc<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>,
}

impl ConfigBackupScheduler {
    pub fn new(client: OxidizedClient, quiet: f64) -> Self {
        Self { client, quiet, pending: Arc::new(Mutex::new(HashMap::new())) }
    }

    pub fn changed(&self, node: &str, change: ConfigChange) {
        let mut pending = self.pending.lock().unwrap();
        if let Some(old) = pending.remove(node) {
            old.abort();
        }
        let (me, node_s) = (self.clone(), node.to_string());
        let task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs_f64(me.quiet)).await;
            me.pending.lock().unwrap().remove(&node_s);
            match me.client.backup_now(&node_s, &change.by, &describe(&change)).await {
                Ok(()) => tracing::info!("Oxidized: backup of {node_s} requested ({})", describe(&change)),
                Err(e) => tracing::warn!("Oxidized backup of {node_s} could not be requested; the hourly run will catch it: {e}"),
            }
        });
        pending.insert(node.to_string(), task);
    }
}

static SCHEDULER: Lazy<ConfigBackupScheduler> = Lazy::new(|| ConfigBackupScheduler::new(OxidizedClient::from_env(), quiet_seconds()));

pub fn scheduler() -> ConfigBackupScheduler {
    SCHEDULER.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_config_i() {
        let c = parse_config_change("%SYS-5-CONFIG_I: Configured from vty0 by admin (192.168.100.1)").unwrap();
        assert_eq!(c, ConfigChange { by: "admin".into(), via: "vty0".into(), from: "192.168.100.1".into() });
        assert_eq!(describe(&c), "config changed by admin via vty0 (192.168.100.1)");
        let c = parse_config_change("%SYS-5-CONFIG_I: Configured from console by admin on vty0 (10.0.0.1)").unwrap();
        assert_eq!(c.via, "vty0");
        let c = parse_config_change("%SYS-5-CONFIG_I: Configured from console by console").unwrap();
        assert_eq!(describe(&c), "config changed by console via console");
        assert!(parse_config_change("%LINK-3-UPDOWN: x").is_none());
    }
}
