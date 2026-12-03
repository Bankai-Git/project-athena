//! Monitor the first switch SW-2960S-01 by SNMPv3 and put it on map "Local network" (idempotent).
//! The passphrases are asked twice without echo, checked against the switch first, and stored
//! only in the SECRET host macros {$SNMPV3_AUTHPASS}/{$SNMPV3_PRIVPASS}. Also: host in
//! "NORAS/Network devices", template "Cisco IOS by SNMP", inventory, map element and link.
use crate::zbx::{id0, merge, text, Api};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

const GROUP: &str = "NORAS/Network devices";
const TEMPLATE: &str = "Cisco IOS by SNMP";
const HOST: &str = "sw-2960s-01";
const NAME: &str = "SW-2960S-01 · Cisco WS-C2960S-48TD-L";
const IP: &str = "192.168.100.2";
const SNMP_USER: &str = "noras-zabbix";
const MAP: &str = "Local network";
const NORAS_HOST: &str = "Zabbix server";

fn ask_twice(label: &str) -> Result<String> {
    let first = rpassword::prompt_password(format!("{label}: "))?;
    if rpassword::prompt_password(format!("{label} (again): "))? != first {
        bail!("{label}: the two entries differ; nothing was changed");
    }
    if first.chars().count() < 8 {
        bail!("SNMPv3 passphrases must have at least 8 characters");
    }
    Ok(first)
}

/// `noras-setup snmp-check`: try the passphrases against the switch directly (stores nothing).
pub fn check() -> Result<()> {
    let auth = crate::zbx::secret("NORAS_SNMP_AUTH", &format!("SNMPv3 auth passphrase of {SNMP_USER}: "))?;
    let privacy = crate::zbx::secret("NORAS_SNMP_PRIV", &format!("SNMPv3 priv passphrase of {SNMP_USER}: "))?;
    let ip = crate::zbx::env("NORAS_SWITCH_IP", IP);
    match crate::snmp::get(&ip, SNMP_USER, &auth, &privacy, "1.3.6.1.2.1.1.5.0") {
        Ok(name) => println!("OK: sysName = {name}"),
        Err(e) => println!("ERROR: {e}"),
    }
    Ok(())
}

fn host_of(el: &Value) -> String {
    el.get("elements").and_then(|e| e.get(0)).map(|e| text(e, "hostid")).unwrap_or_default()
}

pub fn run() -> Result<()> {
    let admin_pw = crate::zbx::secret("ZABBIX_API_PASSWORD", "Zabbix Admin password: ")?;
    let auth = ask_twice(&format!("SNMPv3 auth passphrase of {SNMP_USER}"))?;
    let privacy = ask_twice(&format!("SNMPv3 priv passphrase of {SNMP_USER}"))?;
    let name = crate::snmp::get(IP, SNMP_USER, &auth, &privacy, "1.3.6.1.2.1.1.5.0")
        .map_err(|e| anyhow::anyhow!("the switch refused these passphrases ({e}); nothing was changed in Zabbix"))?;
    println!("switch accepted the passphrases: sysName = {name}");
    std::env::set_var("ZABBIX_API_PASSWORD", admin_pw);
    let api = Api::login()?;
    let group = api.group("hostgroup", GROUP)?;
    let template = api.one("template.get", json!({"filter": {"host": TEMPLATE}}), "templateid")?.with_context(|| format!("template '{TEMPLATE}' not found"))?;
    let interface = json!({"type": 2, "main": 1, "useip": 1, "ip": IP, "dns": "", "port": "161",
        "details": {"version": 3, "bulk": 1, "securityname": SNMP_USER, "contextname": "", "securitylevel": 2, "authprotocol": 1, "privprotocol": 1,
                    "authpassphrase": "{$SNMPV3_AUTHPASS}", "privpassphrase": "{$SNMPV3_PRIVPASS}"}});
    let macros = json!([{"macro": "{$SNMPV3_AUTHPASS}", "value": auth, "type": 1, "description": "SNMPv3 auth passphrase (secret)"},
                        {"macro": "{$SNMPV3_PRIVPASS}", "value": privacy, "type": 1, "description": "SNMPv3 priv passphrase (secret)"}]);
    let body = json!({"host": HOST, "name": NAME, "groups": [{"groupid": group}], "templates": [{"templateid": template}], "macros": macros, "inventory_mode": 0,
        "inventory": {"hardware": "WS-C2960S-48TD-L", "os_short": "IOS 12.2(55)SE7", "vendor": "Cisco", "type": "Switch", "location": "Cabled to the NORAS host eno49 (management port Fa0)"},
        "tags": [{"tag": "role", "value": "access-switch"}, {"tag": "site", "value": "athena"}],
        "description": "First NORAS switch. Management port FastEthernet0 on 192.168.100.0/24 (host eno49 = .1). SNMPv3 authPriv user noras-zabbix, ACL NORAS-SNMP. Config backup: Oxidized (sw-2960s-01)."});
    let hostid = match api.one("host.get", json!({"filter": {"host": HOST}}), "hostid")? {
        Some(h) => {
            // Zabbix 8.0 removed hostinterface.create/update: send the whole interface list with host.update.
            let ifaces = api.call("hostinterface.get", json!({"output": ["interfaceid", "type", "main", "useip", "ip", "dns", "port", "details"], "hostids": [h]}))?;
            let mut list: Vec<Value> = Vec::new();
            let mut placed = false;
            for i in ifaces.as_array().into_iter().flatten() {
                if !placed && text(i, "type") == "2" && text(i, "main") == "1" {
                    list.push(merge(&interface, &json!({"interfaceid": i["interfaceid"]})));
                    placed = true;
                } else {
                    let mut keep = i.clone();
                    if text(i, "type") != "2" {
                        if let Some(o) = keep.as_object_mut() { o.remove("details"); }
                    }
                    list.push(keep);
                }
            }
            if !placed {
                list.push(interface.clone());
            }
            api.call("host.update", merge(&body, &json!({"hostid": h, "interfaces": list})))?;
            h
        }
        None => id0(&api.call("host.create", merge(&body, &json!({"interfaces": [interface]})))?, "hostids"),
    };
    // ---- map "Local network": the switch, linked to the NORAS host
    let smap = api.call("map.get", json!({"output": ["sysmapid", "width", "height"], "filter": {"name": MAP}, "selectSelements": "extend", "selectLinks": "extend"}))?;
    if let Some(mut m) = smap.get(0).cloned() {
        let icon = match api.one("image.get", json!({"filter": {"name": "Switch_(64)"}}), "imageid")? { Some(i) => Some(i), None => api.one("image.get", json!({"filter": {"name": "Switch_(48)"}}), "imageid")? };
        let noras_id = api.one("host.get", json!({"filter": {"host": NORAS_HOST}}), "hostid")?.unwrap_or_default();
        let els = m["selements"].as_array().cloned().unwrap_or_default();
        let is_host = |e: &Value, id: &str| text(e, "elementtype") == "0" && host_of(e) == id;
        if !els.iter().any(|e| is_host(e, &hostid)) {
            let anchor = els.iter().find(|e| is_host(e, &noras_id));
            let x = anchor.map(|a| text(a, "x").parse::<i64>().unwrap_or(0) + 250).unwrap_or(300);
            let y = anchor.map(|a| text(a, "y").parse::<i64>().unwrap_or(0)).unwrap_or(200);
            let mut keep: Vec<Value> = els.iter().map(|e| {
                let mut o = serde_json::Map::new();
                for k in ["selementid", "elementtype", "elements", "iconid_off", "x", "y", "label"] {
                    if let Some(v) = e.get(k) {
                        o.insert(k.into(), v.clone());
                    }
                }
                Value::Object(o)
            }).collect();
            keep.push(json!({"elementtype": 0, "elements": [{"hostid": hostid}], "iconid_off": icon, "label": format!("{{HOST.NAME}}\n{IP}"), "x": x, "y": y}));
            api.call("map.update", json!({"sysmapid": m["sysmapid"], "selements": keep}))?;
            m = api.call("map.get", json!({"output": ["sysmapid"], "sysmapids": [m["sysmapid"]], "selectSelements": "extend", "selectLinks": "extend"}))?[0].clone();
        }
        let els = m["selements"].as_array().cloned().unwrap_or_default();
        let sw = els.iter().find(|e| is_host(e, &hostid)).cloned().context("switch element missing")?;
        if let Some(noras) = els.iter().find(|e| is_host(e, &noras_id)) {
            let pair = [text(&sw, "selementid"), text(noras, "selementid")];
            let links = m["links"].as_array().cloned().unwrap_or_default();
            let linked = links.iter().any(|l| { let p = [text(l, "selementid1"), text(l, "selementid2")]; (p[0] == pair[0] && p[1] == pair[1]) || (p[0] == pair[1] && p[1] == pair[0]) });
            if !linked {
                let mut out: Vec<Value> = links.iter().map(|l| json!({"linkid": l["linkid"], "selementid1": l["selementid1"], "selementid2": l["selementid2"],
                    "drawtype": l["drawtype"], "color": l["color"], "label": l["label"]})).collect();
                out.push(json!({"selementid1": noras["selementid"], "selementid2": sw["selementid"], "drawtype": 0, "color": "00AA00", "label": "eno49 ↔ Fa0 · 192.168.100.0/24"}));
                api.call("map.update", json!({"sysmapid": m["sysmapid"], "links": out}))?;
            }
        }
    }
    println!("host {HOST} ({hostid}) configured and placed on map '{MAP}'");
    Ok(())
}
