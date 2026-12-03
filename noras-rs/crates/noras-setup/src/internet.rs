//! Zabbix checks the Internet from the host OS (idempotent, user decision 2026-11-26).
//! The native agent 2 on "Zabbix server" opens verified HTTPS (`web.certificate.get`) to outside
//! sites; `noras.internet.up` = 1 when ANY works; trigger after 90 s without any. Core compares
//! it with its own probe: an outage only when both say down.
use crate::zbx::{id0, merge, text, Api};
use anyhow::{Context, Result};
use serde_json::{json, Value};

const HOST: &str = "Zabbix server";
const SITES: [&str; 3] = ["www.cisco.com", "api.opentyphoon.ai", "www.google.com"];
const KEY: &str = "noras.internet.up";
const NAME: &str = "NORAS host: no Internet (HTTPS to outside fails)";
const TO_BIT: &str = "try { return JSON.parse(value).result.value === \"valid\" ? 1 : 0; } catch (e) { return 0; }";

pub fn valuemap(api: &Api, hostid: &str, name: &str, mappings: Value) -> Result<String> {
    match api.one("valuemap.get", json!({"hostids": [hostid], "filter": {"name": name}}), "valuemapid")? {
        Some(v) => {
            api.call("valuemap.update", json!({"valuemapid": v, "mappings": mappings}))?;
            Ok(v)
        }
        None => Ok(id0(&api.call("valuemap.create", json!({"hostid": hostid, "name": name, "mappings": mappings}))?, "valuemapids")),
    }
}

pub fn upsert_item(api: &Api, hostid: &str, key: &str, item: Value) -> Result<()> {
    match api.one("item.get", json!({"hostids": [hostid], "filter": {"key_": key}}), "itemid")? {
        Some(i) => api.call("item.update", merge(&item, &json!({"itemid": i})))?,
        None => api.call("item.create", merge(&item, &json!({"hostid": hostid, "key_": key})))?,
    };
    Ok(())
}

pub fn upsert_trigger(api: &Api, hostid: &str, name: &str, trg: Value) -> Result<String> {
    match api.one("trigger.get", json!({"hostids": [hostid], "filter": {"description": name}}), "triggerid")? {
        Some(t) => {
            api.call("trigger.update", merge(&trg, &json!({"triggerid": t})))?;
            Ok(t)
        }
        None => Ok(id0(&api.call("trigger.create", merge(&trg, &json!({"description": name})))?, "triggerids")),
    }
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let tags = json!([{"tag": "component", "value": "internet"}]);
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": HOST}, "selectInterfaces": ["interfaceid", "type"]}))?;
    let host = host.get(0).cloned().context("host 'Zabbix server' not found")?;
    let hostid = text(&host, "hostid");
    let agent_if = host["interfaces"].as_array().into_iter().flatten().find(|i| text(i, "type") == "1").map(|i| text(i, "interfaceid")).context("no agent interface")?;
    let vmid = valuemap(&api, &hostid, "NORAS Internet", json!([{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Up"}]))?;
    let mut keys = Vec::new();
    for site in SITES {
        let key = format!("web.certificate.get[{site},443]");
        // "Check for not supported" turns a failed connection into "{}" so the JS step gives 0.
        upsert_item(&api, &hostid, &key, json!({"name": format!("Internet: HTTPS to {site}"), "type": 0, "value_type": 3, "interfaceid": agent_if,
            "delay": "30s", "timeout": "10s", "valuemapid": vmid, "history": "30d", "trends": "365d", "tags": tags,
            "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "{}"},
                              {"type": 21, "params": TO_BIT, "error_handler": 0, "error_handler_params": ""}]}))?;
        keys.push(key);
    }
    let formula = format!("max({})", keys.iter().map(|k| format!("last(//{k})")).collect::<Vec<_>>().join(","));
    upsert_item(&api, &hostid, KEY, json!({"name": "Internet: reachable from the NORAS host (any site)", "type": 15, "value_type": 3,
        "params": formula, "delay": "30s", "valuemapid": vmid, "history": "90d", "trends": "365d", "tags": tags}))?;
    let inet = upsert_trigger(&api, &hostid, NAME, json!({"priority": 3, "expression": format!("max(/{HOST}/{KEY},90s)=0"),
        "recovery_mode": 1, "recovery_expression": format!("last(/{HOST}/{KEY})=1"),
        "comments": format!("The host OS cannot open verified HTTPS to any outside site ({}). Usually the campus network login expired (its portal intercepts HTTPS) or the uplink eno52 is down. NORAS's own network keeps working; Discord and Typhoon are unreachable until it is back.", SITES.join(", ")),
        "tags": tags}))?;
    // The learning trigger fires only when Core and this check agree: make it depend on this one.
    let lt = api.call("trigger.get", json!({"output": ["triggerid"], "filter": {"description": "Hermes learning paused: no Internet"}, "host": "hermes-agent"}))?;
    let linked = match lt.get(0) {
        Some(t) => {
            api.call("trigger.update", json!({"triggerid": t["triggerid"], "dependencies": [{"triggerid": inet}]}))?;
            " (learning trigger depends on it)"
        }
        None => "",
    };
    println!("{HOST}: {} HTTPS checks, item {KEY} and trigger '{NAME}' ready{linked}", SITES.len());
    Ok(())
}
