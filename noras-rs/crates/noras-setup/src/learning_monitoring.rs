//! Show in Zabbix when Hermes' learning is paused for lack of Internet (idempotent, 2026-11-26).
//! Host "hermes-agent": trapper `noras.learning.internet` pushed by Core (0 paused, 1 back) and
//! trigger "Hermes learning paused: no Internet" (Warning).
use crate::internet::{upsert_item, upsert_trigger, valuemap};
use crate::zbx::{text, Api};
use anyhow::{Context, Result};
use serde_json::json;

const HOST: &str = "hermes-agent";
const KEY: &str = "noras.learning.internet";
const NAME: &str = "Hermes learning paused: no Internet";

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": HOST}}))?;
    let hostid = text(host.get(0).context("host hermes-agent not found")?, "hostid");
    let vmid = valuemap(&api, &hostid, "Learning Internet", json!([{"value": "0", "newvalue": "Paused (no Internet)"}, {"value": "1", "newvalue": "OK"}]))?;
    upsert_item(&api, &hostid, KEY, json!({"name": "Learning: Internet for Hermes (Core)", "type": 2, "value_type": 3, "trapper_hosts": "core",
        "valuemapid": vmid, "history": "90d", "trends": "365d", "tags": [{"tag": "component", "value": "learning"}]}))?;
    upsert_trigger(&api, &hostid, NAME, json!({"description": NAME, "priority": 2, "expression": format!("last(/{HOST}/{KEY})=0"),
        "comments": "Core found no working HTTPS to the Internet during a learning session (often the campus network login expired and its portal intercepts HTTPS). Hermes waits and resumes by itself; if the night loses 15 minutes or more, Core asks on Discord whether to make it up.",
        "tags": [{"tag": "component", "value": "learning"}]}))?;
    println!("{HOST}: item {KEY} and trigger '{NAME}' ready");
    Ok(())
}
