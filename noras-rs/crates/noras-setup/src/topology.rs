//! Neighbour discovery for the NORAS switches and an auto-drawn map (idempotent, 2026-11-26).
//!
//! Template "NORAS Neighbors by SNMP" (linked to every host in "NORAS/Network devices"): the CDP/
//! LLDP walk, neighbours JSON (topology/neighbors.js), count and list; SNMP liveness, fast CPU
//! and environment items; trappers for switch syslog alerts and config changes; their triggers.
//! Map "Local network" is shared read-write with user noras-core (Core's topology job).
use crate::zbx::{id0, merge, text, without, Api};
use anyhow::Result;
use serde_json::{json, Value};

const TEMPLATE: &str = "NORAS Neighbors by SNMP";
const TGROUP: &str = "Templates/Network devices";
const HOSTS_GROUP: &str = "NORAS/Network devices";
const MAP: &str = "Local network";
const CORE_USER: &str = "noras-core";
const WALK: &str = "walk[1.3.6.1.4.1.9.9.23.1.2.1.1,1.0.8802.1.1.2.1.4.1.1,1.0.8802.1.1.2.1.4.2.1.3,1.0.8802.1.1.2.1.3.7.1.4,1.3.6.1.2.1.31.1.1.1.1]";
const NAMES_JS: &str = "var l = JSON.parse(value); return l.map(function (n) { return n.name + ' @ ' + n.local_port + (n.ip ? ' (' + n.ip + ')' : ''); }).join(', ') || '-';";
const WORST_JS: &str = "var w = 0; value.split('\\n').forEach(function (l) { var m = l.match(/= [A-Z]+: (\\d+)/); if (!m) return; var s = parseInt(m[1], 10); if (s === 5) return; if (s === 6) s = 2; if (s > w) w = s; }); return w;";
const MAX_JS: &str = "var w = 0; value.split('\\n').forEach(function (l) { var m = l.match(/= [A-Za-z0-9]+: (\\d+)/); if (m && parseInt(m[1], 10) > w) w = parseInt(m[1], 10); }); return w;";

pub fn run() -> Result<()> {
    let js_path = crate::zbx::env("NORAS_NEIGHBORS_JS", "noras-core/noras-monitoring/zabbix/topology/neighbors.js");
    let js = std::fs::read_to_string(&js_path).map_err(|e| anyhow::anyhow!("{js_path}: {e} (run from the NORAS directory)"))?;
    let api = Api::login()?;
    let tgroup = api.group("templategroup", TGROUP)?;
    let desc = "CDP/LLDP neighbours of NORAS switches (2026-11-26). Read-only SNMP walk; Core draws the map.";
    let tid = match api.one("template.get", json!({"filter": {"host": TEMPLATE}}), "templateid")? {
        Some(t) => {
            api.call("template.update", json!({"templateid": t, "description": desc}))?;
            t
        }
        None => id0(&api.call("template.create", json!({"host": TEMPLATE, "groups": [{"groupid": tgroup}], "description": desc}))?, "templateids"),
    };
    let tags = json!([{"tag": "component", "value": "topology"}]);
    let upsert = |item: Value| -> Result<String> {
        if let Some(iid) = api.one("item.get", json!({"templateids": [tid], "filter": {"key_": item["key_"]}}), "itemid")? {
            api.call("item.update", merge(&without(&item, &["key_", "type", "value_type"]), &json!({"itemid": iid})))?;
            return Ok(iid);
        }
        Ok(id0(&api.call("item.create", merge(&item, &json!({"hostid": tid})))?, "itemids"))
    };
    let pre = |kind: i64, params: &str| json!([{"type": kind, "params": params, "error_handler": 0, "error_handler_params": ""}]);
    let raw_id = upsert(json!({"key_": "noras.neighbors.raw", "name": "Neighbours: SNMP walk (CDP/LLDP)", "type": 20, "snmp_oid": WALK,
                               "value_type": 4, "delay": "5m", "history": "1d", "trends": "0", "tags": tags}))?;
    let dep = json!({"type": 18, "master_itemid": raw_id, "delay": "0", "tags": tags});
    upsert(merge(&dep, &json!({"key_": "noras.neighbors", "name": "Neighbours (JSON)", "value_type": 4, "history": "7d", "trends": "0", "preprocessing": pre(21, &js)})))?;
    let neigh_id = api.one("item.get", json!({"templateids": [tid], "filter": {"key_": "noras.neighbors"}}), "itemid")?.unwrap_or_default();
    let dep2 = merge(&dep, &json!({"master_itemid": neigh_id}));
    upsert(merge(&dep2, &json!({"key_": "noras.neighbors.count", "name": "Neighbours: count", "value_type": 3, "history": "30d", "preprocessing": pre(12, "$.length()")})))?;
    upsert(merge(&dep2, &json!({"key_": "noras.neighbors.names", "name": "Neighbours: list", "value_type": 4, "history": "7d", "trends": "0", "preprocessing": pre(21, NAMES_JS)})))?;
    // SNMP liveness (fault drill 2026-11-26): every failure becomes 0, so the item never turns
    // unsupported and the trigger below fires after 2 checks without data.
    upsert(json!({"key_": "noras.snmp.alive", "name": "SNMP data received (1 = yes, 0 = no)", "type": 20, "snmp_oid": "get[1.3.6.1.2.1.1.3.0]",
        "value_type": 3, "delay": "30s", "history": "7d", "trends": "30d", "tags": [{"tag": "component", "value": "health"}],
        "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                          {"type": 21, "params": "return Number(value) > 0 ? 1 : 0;", "error_handler": 0, "error_handler_params": ""}]}))?;
    // Fast detection (2026-11-26): next to the vendor template, fires within about 1-3 minutes.
    upsert(json!({"key_": "noras.cpu.1min", "name": "CPU utilization, 1-minute average (fast)", "type": 20, "snmp_oid": "walk[1.3.6.1.4.1.9.9.109.1.1.1.1.7]",
        "value_type": 3, "units": "%", "delay": "30s", "history": "7d", "trends": "90d", "tags": [{"tag": "component", "value": "cpu"}], "preprocessing": pre(21, MAX_JS)}))?;
    upsert(json!({"key_": "noras.env.worst", "name": "Environment worst state (temperature/fan/power)", "type": 20,
        "snmp_oid": "walk[1.3.6.1.4.1.9.9.13.1.3.1.6,1.3.6.1.4.1.9.9.13.1.4.1.3,1.3.6.1.4.1.9.9.13.1.5.1.3]", "value_type": 3, "delay": "30s",
        "history": "7d", "trends": "90d", "tags": [{"tag": "component", "value": "health"}],
        "description": "CISCO-ENVMON-MIB worst state: 1 normal, 2 warning (or notFunctioning), 3 critical, 4 shutdown; notPresent is ignored.",
        "preprocessing": pre(21, WORST_JS)}))?;
    // Instant alerts from the switch's own syslog (2026-11-26) and config changes (2026-11-27), from Core.
    upsert(json!({"key_": "noras.syslog.alert", "name": "Switch syslog alert (error level)", "type": 2, "value_type": 4, "trapper_hosts": "core",
        "history": "30d", "trends": "0", "tags": [{"tag": "component", "value": "syslog"}]}))?;
    upsert(json!({"key_": "noras.config.change", "name": "Config change (who / how)", "type": 2, "value_type": 4, "trapper_hosts": "core",
        "history": "365d", "trends": "0", "tags": [{"tag": "component", "value": "config"}]}))?;
    let t = TEMPLATE;
    let mut fast: Vec<Value> = [(4, "0-2"), (3, "3")].iter().map(|(prio, sev)| json!({
        "description": format!("[syslog sev {sev}] Switch {{HOST.NAME}} reports: {{ITEM.LASTVALUE}}"), "priority": prio, "type": 1,
        "expression": format!("find(/{t}/noras.syslog.alert,,\"regexp\",\"^SEV[{sev}] \")=1"), "recovery_mode": 2, "manual_close": 1,
        "comments": "Sent by the switch itself over syslog (TCP) and forwarded by Core within seconds. Close it after checking.",
        "tags": [{"tag": "component", "value": "syslog"}]})).collect();
    fast.push(json!({"description": "No SNMP data from {HOST.NAME} (2 checks in a row)", "priority": 3, "expression": format!("max(/{t}/noras.snmp.alive,#2)=0"),
        "comments": "The switch does not return SNMP data (down, unreachable, SNMP ACL/view/user changed, or agent busy). Zabbix may still show the interface as available because the SNMPv3 engine probe answers. Check the switch and its SNMP configuration.",
        "tags": [{"tag": "component", "value": "health"}]}));
    fast.push(json!({"description": "CPU over {$CPU.UTIL.CRIT}% for 2 minutes on {HOST.NAME} (fast)", "priority": 2,
        "expression": format!("min(/{t}/noras.cpu.1min,2m)>{{$CPU.UTIL.CRIT}}"),
        "comments": "1-minute CPU average above the threshold for 2 minutes. The Cisco template's own trigger confirms it after 5 more minutes.",
        "tags": [{"tag": "component", "value": "cpu"}]}));
    fast.push(json!({"description": "Environment WARNING on {HOST.NAME} (temperature/fan/power)", "priority": 2, "expression": format!("last(/{t}/noras.env.worst)=2"),
        "tags": [{"tag": "component", "value": "health"}]}));
    fast.push(json!({"description": "Environment CRITICAL on {HOST.NAME} (temperature/fan/power)", "priority": 4, "expression": format!("last(/{t}/noras.env.worst)>=3"),
        "comments": "A sensor, fan or power supply reports critical or shutdown. Check the switch now.", "tags": [{"tag": "component", "value": "health"}]}));
    // 2026-11-27: an unreachable device stores nothing, so "max(#2)=0" never fires; nodata() does.
    fast.push(json!({"description": "No data from {HOST.NAME} for 90 seconds (unreachable)", "priority": 3, "expression": format!("nodata(/{t}/noras.snmp.alive,90s)=1"),
        "comments": "Zabbix received nothing from the device for 90 s: the device, its cable, or the host's management interface (eno49 / NetworkManager connection noras-mgmt) is down. Check `ip -br addr show eno49` on the host first.",
        "tags": [{"tag": "component", "value": "health"}]}));
    // nodata() is evaluated on a timer; count() only on new values, so it never cleared (2026-11-27).
    fast.push(json!({"description": "Config of {HOST.NAME} changed: {ITEM.LASTVALUE}", "priority": 1, "expression": format!("nodata(/{t}/noras.config.change,10m)=0"),
        "comments": "Someone left configuration mode on the device. Oxidized backed it up within about 30 seconds (see the diff in Oxidized). Restore an older version with noras-setup oxidized-restore. Clears after 10 minutes.",
        "tags": [{"tag": "component", "value": "config"}]}));
    if let Some(old) = api.one("trigger.get", json!({"templateids": [tid], "filter": {"description": "No SNMP data from {HOST.NAME} for 3 minutes"}}), "triggerid")? {
        api.call("trigger.delete", json!([old]))?;
    }
    let trigger = json!({"description": "New neighbour on {HOST.NAME}: {ITEM.LASTVALUE2}", "priority": 1,
        "expression": format!("last(/{t}/noras.neighbors.count)>last(/{t}/noras.neighbors.count,#2) and length(last(/{t}/noras.neighbors.names))>=0"),
        "recovery_mode": 2, "manual_close": 1, "type": 1,
        "comments": "A device appeared on a switch port (CDP/LLDP). Core adds it to map 'Local network' within 10 minutes. Close this problem after checking it.",
        "tags": tags});
    fast.push(trigger);
    for trg in fast {
        match api.one("trigger.get", json!({"templateids": [tid], "filter": {"description": trg["description"]}}), "triggerid")? {
            Some(x) => api.call("trigger.update", merge(&trg, &json!({"triggerid": x})))?,
            None => api.call("trigger.create", trg)?,
        };
    }
    // Link the template to every host of the network-devices group.
    let gid = api.one("hostgroup.get", json!({"filter": {"name": HOSTS_GROUP}}), "groupid")?;
    let hosts = match &gid { Some(g) => api.call("host.get", json!({"output": ["hostid"], "groupids": [g]}))?, None => json!([]) };
    let n = hosts.as_array().map(|a| a.len()).unwrap_or(0);
    if n > 0 {
        api.call("host.massadd", json!({"hosts": hosts, "templates": [{"templateid": tid}]}))?;
    }
    // Share the map read-write with Core's user (its token draws the neighbours).
    let uid = api.one("user.get", json!({"filter": {"username": CORE_USER}}), "userid")?;
    let smap = api.call("map.get", json!({"output": ["sysmapid"], "filter": {"name": MAP}, "selectUsers": "extend"}))?;
    if let (Some(m), Some(uid)) = (smap.as_array().and_then(|a| a.first()), &uid) {
        let mut users: Vec<Value> = m["users"].as_array().into_iter().flatten().filter(|u| text(u, "userid") != *uid)
            .map(|u| json!({"userid": u["userid"], "permission": u["permission"]})).collect();
        users.push(json!({"userid": uid, "permission": 3}));
        api.call("map.update", json!({"sysmapid": m["sysmapid"], "users": users}))?;
    }
    println!("template {TEMPLATE} ({tid}) linked to {n} host(s); map '{MAP}' shared with {CORE_USER}");
    Ok(())
}
