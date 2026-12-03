//! "Zabbix server health" items for server processes NORAS does not run (2026-12-01, user: next
//! bug, "Yes"). The template watches every kind of server process, but NORAS starts none of:
//! ICMP pingers (ZBX_STARTPINGERS=0: ICMP is off by the transport policy), SNMP trapper (traps are
//! off), IPMI, Java, VMware, scheduled reports (no web service) and connectors. Their items answer
//! "No ... processes started" / "connector is not initialized" for ever (12 on "Zabbix server").
//! The items are found from that error on the host and disabled on the template, so their
//! "utilization is high" triggers stop too. If one of those processes is ever started, enable its
//! items again on the template. Safe to run again (after a template re-import or upgrade).
use crate::zbx::{text, Api};
use anyhow::Result;
use serde_json::json;

const TEMPLATE: &str = "Zabbix server health";

fn not_running(error: &str) -> bool {
    (error.starts_with("No \"") && error.contains("processes started")) || error.starts_with("connector is not initialized")
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": ["Zabbix server"]}}))?;
    let hostid = host[0]["hostid"].clone();
    let items = api.call("item.get", json!({
        "output": ["itemid", "key_", "error", "templateid"], "hostids": [hostid],
        "filter": {"state": 1, "status": 0}, "inherited": true,
    }))?;
    let mut done = 0;
    for it in items.as_array().into_iter().flatten().filter(|i| not_running(&text(i, "error"))) {
        // disable the template item (the host item follows); fall back to the host item
        let target = if text(it, "templateid") != "0" { it["templateid"].clone() } else { it["itemid"].clone() };
        api.call("item.update", json!({"itemid": target, "status": 1}))?;
        println!("{TEMPLATE}: {} -> disabled ({})", text(it, "key_"), text(it, "error"));
        done += 1;
    }
    println!("{done} item(s) disabled");
    Ok(())
}
