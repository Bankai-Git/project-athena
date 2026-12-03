//! 2026-11-30 (user decisions): Zabbix side of the device network (NORAS host eno49,
//! 192.168.100.0/24 since the evening; it was eno50 192.168.10.0/24). Everything is shown in Zabbix, no web page:
//!   * every device is a host in NORAS/Devices from the moment it is seen, drawn on the map
//!     "Local network" next to the switch (Core);
//!   * host menu NORAS → Link / NORAS → Unlink (Zabbix administrators, with a confirmation) call
//!     Core, which writes the host with the API token of user noras-devices (Admin type,
//!     read-write on NORAS/Devices only, read on the templates it may link; no frontend access);
//!   * linked devices get "NORAS Device by ARP" (presence from the host's 1-minute ARP sweep);
//!   * "Zabbix server" has noras.devices.online / unlinked / list (Core).
use crate::discord::{read_env, set_macro};
use crate::zbx::{id0, merge, text, Api};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

const TEMPLATE: &str = "NORAS Device by ARP";
const TGROUP: &str = "Templates/NORAS";
const GROUP: &str = "NORAS/Devices";
const SERVER_HOST: &str = "Zabbix server";
const API_USER: &str = "noras-devices";
const API_GROUP: &str = "NORAS devices (API)";
const CORE_GROUP: &str = "NORAS read-only";
const ENV: &str = "noras-core/.env";
const LINKABLE: [&str; 5] = [TEMPLATE, "Linux by Zabbix agent", "Windows by Zabbix agent", "Cisco IOS by SNMP", "Generic by SNMP"];
const OLD_SCRIPTS: [&str; 2] = ["Detect (Link อุปกรณ์เข้า Zabbix)", "Undetect (Unlink อุปกรณ์นี้)"];

fn upsert_item(api: &Api, hostid: &str, owner: &str, item: Value) -> Result<()> {
    match api.one("item.get", json!({owner: [hostid], "filter": {"key_": item["key_"]}}), "itemid")? {
        Some(i) => api.call("item.update", merge(&item, &json!({"itemid": i})))?,
        None => api.call("item.create", merge(&item, &json!({"hostid": hostid})))?,
    };
    Ok(())
}

fn upsert_trigger(api: &Api, tid: &str, trg: Value) -> Result<()> {
    match api.one("trigger.get", json!({"templateids": [tid], "filter": {"description": trg["description"]}}), "triggerid")? {
        Some(x) => api.call("trigger.update", merge(&trg, &json!({"triggerid": x})))?,
        None => api.call("trigger.create", trg)?,
    };
    Ok(())
}

fn upsert_script(api: &Api, script: Value) -> Result<()> {
    match api.one("script.get", json!({"filter": {"name": script["name"]}}), "scriptid")? {
        Some(s) => api.call("script.update", merge(&script, &json!({"scriptid": s})))?,
        None => api.call("script.create", script)?,
    };
    Ok(())
}

/// Replace (or add) KEY=value in noras-core/.env, keeping its mode (0600).
fn write_env(key: &str, value: &str) -> Result<()> {
    let text = std::fs::read_to_string(ENV)?;
    let mut found = false;
    let mut out: Vec<String> = text.lines().map(|l| {
        if l.split_once('=').map(|(k, _)| k.trim() == key).unwrap_or(false) && !l.trim_start().starts_with('#') {
            found = true;
            format!("{key}={value}")
        } else {
            l.to_string()
        }
    }).collect();
    if !found {
        out.push(format!("{key}={value}"));
    }
    std::fs::write(ENV, out.join("\n") + "\n")?;
    Ok(())
}

fn script(action: &str, label: &str, confirm: &str, groupid: &str) -> Value {
    json!({"name": label, "type": 0, "execute_on": 2, "scope": 2, "menu_path": "NORAS", "groupid": groupid, "usrgrpid": "7",
        "host_access": 3, "confirmation": confirm,
        "command": format!("curl -sS -m 25 -X POST http://core:8000/api/v1/devices/zabbix-action -H 'Authorization: Bearer {{$NORAS.DEVICE.TOKEN}}' \
-H 'Content-Type: application/json' -d '{{\"action\":\"{action}\",\"host\":\"{{HOST.HOST}}\",\"user\":\"{{USER.USERNAME}}\"}}'"),
        "description": format!("N.O.R.A.S. device network: {action} this device (Core writes the host with the noras-devices token).")})
}

pub fn run() -> Result<()> {
    let envs = read_env(ENV)?;
    let action_token = envs.get("DEVICE_ACTION_TOKEN").cloned().unwrap_or_default();
    if action_token.is_empty() {
        bail!("DEVICE_ACTION_TOKEN missing in {ENV}");
    }
    let api = Api::login()?;
    let devgroup = api.group("hostgroup", GROUP)?;
    let tgroup = api.group("templategroup", TGROUP)?;
    // --- template for linked devices
    let desc = "N.O.R.A.S. device network (192.168.100.0/24 behind SW-2960S-01, host eno49): presence from the NORAS host's ARP sweep every minute, sent by Core.";
    let tid = match api.one("template.get", json!({"filter": {"host": TEMPLATE}}), "templateid")? {
        Some(t) => {
            api.call("template.update", json!({"templateid": t, "description": desc}))?;
            t
        }
        None => id0(&api.call("template.create", json!({"host": TEMPLATE, "groups": [{"groupid": tgroup}], "description": desc}))?, "templateids"),
    };
    let tags = json!([{"tag": "component", "value": "device-network"}]);
    upsert_item(&api, &tid, "templateids", json!({"key_": "noras.device.online", "name": "Connected to the device network (1 = yes, 0 = gone)",
        "type": 2, "value_type": 3, "trapper_hosts": "core", "history": "30d", "trends": "365d", "tags": tags}))?;
    let t = TEMPLATE;
    upsert_trigger(&api, &tid, json!({"description": "อุปกรณ์ {HOST.NAME} หลุดจากเครือข่ายอุปกรณ์", "priority": 2,
        "expression": format!("last(/{t}/noras.device.online)=0"), "tags": tags,
        "comments": "The device no longer answers ARP on the NORAS device network (cable out, powered off or moved). Seen by the host's 1-minute sweep."}))?;
    upsert_trigger(&api, &tid, json!({"description": "ไม่มีข้อมูลการเชื่อมต่อของ {HOST.NAME} นาน 10 นาที", "priority": 1,
        "expression": format!("nodata(/{t}/noras.device.online,10m)=1"), "tags": tags,
        "comments": "Core sent nothing for this device: check the host timer noras-device-sweep and Core."}))?;
    // --- Zabbix always knows the whole device network
    let server = api.one("host.get", json!({"filter": {"host": SERVER_HOST}}), "hostid")?.context("host 'Zabbix server' not found")?;
    let stags = json!([{"tag": "component", "value": "device-network"}]);
    upsert_item(&api, &server, "hostids", json!({"key_": "noras.devices.online", "name": "Device network: devices connected", "type": 2,
        "value_type": 3, "trapper_hosts": "core", "history": "90d", "trends": "365d", "tags": stags}))?;
    upsert_item(&api, &server, "hostids", json!({"key_": "noras.devices.unlinked", "name": "Device network: connected but not linked to Zabbix",
        "type": 2, "value_type": 3, "trapper_hosts": "core", "history": "90d", "trends": "365d", "tags": stags}))?;
    upsert_item(&api, &server, "hostids", json!({"key_": "noras.devices.list", "name": "Device network: who is connected", "type": 2,
        "value_type": 4, "trapper_hosts": "core", "history": "30d", "trends": "0", "tags": stags}))?;
    // --- API user noras-devices: read-write on NORAS/Devices, read on the linkable templates
    let tgroups: Vec<String> = api.call("template.get", json!({"output": ["templateid"], "filter": {"host": LINKABLE}, "selectTemplateGroups": ["groupid"]}))?
        .as_array().into_iter().flatten().flat_map(|t| t["templategroups"].as_array().cloned().unwrap_or_default()).map(|g| text(&g, "groupid")).collect();
    let mut tg: Vec<String> = tgroups;
    tg.sort();
    tg.dedup();
    let group_body = json!({"name": API_GROUP, "gui_access": 3, "users_status": 0,
        "hostgroup_rights": [{"id": devgroup, "permission": 3}],
        "templategroup_rights": tg.iter().map(|g| json!({"id": g, "permission": 2})).collect::<Vec<_>>()});
    let ugid = match api.one("usergroup.get", json!({"filter": {"name": API_GROUP}}), "usrgrpid")? {
        Some(g) => {
            api.call("usergroup.update", merge(&group_body, &json!({"usrgrpid": g})))?;
            g
        }
        None => id0(&api.call("usergroup.create", group_body)?, "usrgrpids"),
    };
    let roleid = api.one("role.get", json!({"filter": {"name": "Admin role"}}), "roleid")?.context("role 'Admin role' not found")?;
    let userid = match api.one("user.get", json!({"filter": {"username": API_USER}}), "userid")? {
        Some(u) => {
            api.call("user.update", json!({"userid": u, "roleid": roleid, "usrgrps": [{"usrgrpid": ugid}]}))?;
            u
        }
        None => id0(&api.call("user.create", json!({"username": API_USER, "name": "N.O.R.A.S.", "surname": "Device network", "roleid": roleid,
            "passwd": noras_common::token_urlsafe(32), "usrgrps": [{"usrgrpid": ugid}]}))?, "userids"),
    };
    // a fresh token every run (the old one is removed), written straight into noras-core/.env
    let old = api.call("token.get", json!({"output": ["tokenid"], "userids": [userid], "filter": {"name": "noras-core"}}))?;
    let old: Vec<Value> = old.as_array().into_iter().flatten().map(|t| t["tokenid"].clone()).collect();
    if !old.is_empty() {
        api.call("token.delete", Value::Array(old))?;
    }
    let tokenid = id0(&api.call("token.create", json!({"name": "noras-core", "userid": userid, "description": "Core writes device hosts (2026-11-30)"}))?, "tokenids");
    let generated = api.call("token.generate", json!([tokenid]))?;
    let token = generated.get(0).map(|g| text(g, "token")).filter(|t| !t.is_empty()).context("token.generate returned nothing")?;
    write_env("DEVICE_ZABBIX_TOKEN", &token)?;
    // --- Core's own read-only group may see the device hosts (to draw them on the map)
    let core = api.call("usergroup.get", json!({"output": ["usrgrpid"], "filter": {"name": CORE_GROUP}, "selectHostGroupRights": "extend"}))?;
    let core = core.get(0).cloned().context("user group 'NORAS read-only' not found")?;
    let mut rights: Vec<Value> = core["hostgroup_rights"].as_array().cloned().unwrap_or_default().iter()
        .map(|r| json!({"id": r["id"], "permission": r["permission"]})).collect();
    if !rights.iter().any(|r| text(r, "id") == devgroup) {
        rights.push(json!({"id": devgroup, "permission": 2}));
        api.call("usergroup.update", json!({"usrgrpid": core["usrgrpid"], "hostgroup_rights": rights}))?;
    }
    // --- the menu: Link / Unlink on device hosts (old Detect/Undetect URL scripts removed)
    set_macro(&api, "{$NORAS.DEVICE.TOKEN}", &action_token, true, "Zabbix scripts NORAS -> Link/Unlink call Core with this (2026-11-30)")?;
    for name in OLD_SCRIPTS {
        if let Some(s) = api.one("script.get", json!({"filter": {"name": name}}), "scriptid")? {
            api.call("script.delete", json!([s]))?;
        }
    }
    upsert_script(&api, script("link", "Link", "Link {HOST.NAME} เข้ากับ Zabbix? (Zabbix จะเริ่มมอนิเตอร์อุปกรณ์นี้)", &devgroup))?;
    upsert_script(&api, script("unlink", "Unlink", "Unlink {HOST.NAME}? (Zabbix หยุดมอนิเตอร์ ข้อมูลเดิมของ template ถูกลบ host ยังอยู่บนแผนที่)", &devgroup))?;
    println!("device network ready: group {GROUP}, template {TEMPLATE}, user {API_USER} (token written to {ENV}), menu NORAS → Link / Unlink");
    println!("restart Core so it reads DEVICE_ZABBIX_TOKEN");
    Ok(())
}
