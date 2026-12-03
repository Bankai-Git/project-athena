//! Lower "Linux: Number of installed packages has been changed" to Information (2026-11-27).
//! unattended-upgrades changes packages routinely; as Warning it started a Hermes analysis each
//! time. The template trigger is changed (every linked host follows) and open problems are set to
//! Information. Run it again after a template re-import or upgrade.
use crate::zbx::{text, Api};
use anyhow::Result;
use serde_json::{json, Value};

const NAME: &str = "Linux: Number of installed packages has been changed";
const INFORMATION: i64 = 1;

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let templated = api.call("trigger.get", json!({"output": ["triggerid", "priority"], "templated": true, "selectHosts": ["host"], "filter": {"description": NAME}}))?;
    for t in templated.as_array().into_iter().flatten() {
        if text(t, "priority") != INFORMATION.to_string() {
            api.call("trigger.update", json!({"triggerid": t["triggerid"], "priority": INFORMATION}))?;
        }
        let hosts: Vec<String> = t["hosts"].as_array().into_iter().flatten().map(|h| text(h, "host")).collect();
        println!("template trigger {} ({}) -> Information", text(t, "triggerid"), hosts.join(", "));
    }
    let inherited = api.call("trigger.get", json!({"output": ["triggerid"], "templated": false, "selectHosts": ["host"], "filter": {"description": NAME}}))?;
    let inherited = inherited.as_array().cloned().unwrap_or_default();
    let names: Vec<String> = inherited.iter().flat_map(|t| t["hosts"].as_array().cloned().unwrap_or_default()).map(|h| text(&h, "host")).collect();
    println!("hosts that follow it: {}", if names.is_empty() { "none".into() } else { names.join(", ") });
    let ids: Vec<Value> = inherited.iter().map(|t| t["triggerid"].clone()).collect();
    let open = if ids.is_empty() { json!([]) } else { api.call("problem.get", json!({"output": ["eventid", "severity"], "objectids": ids}))? };
    let events: Vec<Value> = open.as_array().into_iter().flatten().filter(|p| text(p, "severity") != INFORMATION.to_string()).map(|p| p["eventid"].clone()).collect();
    if !events.is_empty() {
        // change severity only (no message: a message would trigger the action's update notices)
        api.call("event.acknowledge", json!({"eventids": events, "action": 8, "severity": INFORMATION}))?;
    }
    println!("open problems set to Information: {}", events.len());
    Ok(())
}
