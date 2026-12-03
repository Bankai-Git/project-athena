//! 2026-11-30 (user decision "ตั้งค่าให้ eno49 เป็น Downlink"): Zabbix side of the NORAS downlink.
//! Trappers on "Zabbix server", filled by Core from the host's own CDP/LLDP view (lldpd), and their
//! triggers. Core keeps the map link and NetBox by itself.
use crate::zbx::{merge, Api};
use anyhow::{Context, Result};
use serde_json::{json, Value};

const SERVER_HOST: &str = "Zabbix server";

fn upsert_item(api: &Api, hostid: &str, item: Value) -> Result<()> {
    match api.one("item.get", json!({"hostids": [hostid], "filter": {"key_": item["key_"]}}), "itemid")? {
        Some(i) => api.call("item.update", merge(&item, &json!({"itemid": i})))?,
        None => api.call("item.create", merge(&item, &json!({"hostid": hostid})))?,
    };
    Ok(())
}

fn upsert_trigger(api: &Api, hostid: &str, trg: Value) -> Result<()> {
    match api.one("trigger.get", json!({"hostids": [hostid], "filter": {"description": trg["description"]}}), "triggerid")? {
        Some(x) => api.call("trigger.update", merge(&trg, &json!({"triggerid": x})))?,
        None => api.call("trigger.create", trg)?,
    };
    Ok(())
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let server = api.one("host.get", json!({"filter": {"host": SERVER_HOST}}), "hostid")?.context("host 'Zabbix server' not found")?;
    let tags = json!([{"tag": "component", "value": "downlink"}, {"tag": "interface", "value": "eno49"}]);
    let h = SERVER_HOST;
    upsert_item(&api, &server, json!({"key_": "noras.downlink.port", "name": "Downlink eno49: switch port seen by CDP/LLDP", "type": 2,
        "value_type": 4, "trapper_hosts": "core", "history": "90d", "trends": "0", "tags": tags}))?;
    upsert_item(&api, &server, json!({"key_": "noras.downlink.vlan", "name": "Downlink eno49: access VLAN of the switch port (0 = unknown)", "type": 2,
        "value_type": 3, "trapper_hosts": "core", "history": "90d", "trends": "365d", "tags": tags}))?;
    let triggers = [
        json!({"description": "Downlink eno49 ย้ายพอร์ต: {ITEM.LASTVALUE}", "priority": 1, "manual_close": 1,
            "expression": format!("last(/{h}/noras.downlink.port,#1)<>last(/{h}/noras.downlink.port,#2)"),
            "comments": "The host's CDP/LLDP view of eno49 changed: another switch port, switch, management IP or VLAN. The map link and NetBox follow by themselves."}),
        json!({"description": "Downlink eno49 ไม่เห็นสวิตช์ (ไม่มี CDP/LLDP)", "priority": 3,
            "expression": format!("find(/{h}/noras.downlink.port,,\"like\",\"none:\")=1"),
            "comments": "lldpd on the host hears no switch on eno49: cable out, switch off, or CDP/LLDP disabled on the switch port. Check `ip -br link show eno49` and `sudo lldpcli show neighbors`."}),
        json!({"description": "Downlink eno49 ไม่ได้อยู่ VLAN 1 (VLAN {ITEM.LASTVALUE})", "priority": 2,
            "expression": format!("last(/{h}/noras.downlink.vlan)<>1 and last(/{h}/noras.downlink.vlan)<>0"),
            "comments": "The downlink port must be `switchport access vlan 1`: the switch (Vlan1 192.168.100.2) and the devices share that VLAN with the host's DHCP/NAT on eno49. Config: host/downlink/switch-downlink.txt."}),
        json!({"description": "ไม่มีรายงาน Downlink eno49 จาก NORAS host นาน 10 นาที", "priority": 1,
            "expression": format!("nodata(/{h}/noras.downlink.port,10m)=1"),
            "comments": "Core received nothing from noras-downlink-watch: check `systemctl status noras-downlink-watch lldpd` on the host, and Core."}),
    ];
    for trg in triggers {
        upsert_trigger(&api, &server, merge(&trg, &json!({"tags": tags})))?;
    }
    // removed 2026-11-30 evening: DHCP on eno49 is now the device network's, not an alarm
    // (the old VLAN 100 trigger is replaced by the VLAN 1 one above)
    for old in ["อุปกรณ์ขอ DHCP บนเครือข่าย management (eno49): {ITEM.LASTVALUE}", "Downlink eno49 ไม่ได้อยู่ VLAN 100 (VLAN {ITEM.LASTVALUE})"] {
        if let Some(t) = api.one("trigger.get", json!({"hostids": [&server], "filter": {"description": old}}), "triggerid")? {
            api.call("trigger.delete", json!([t]))?;
        }
    }
    if let Some(i) = api.one("item.get", json!({"hostids": [&server], "filter": {"key_": "noras.downlink.dhcp"}}), "itemid")? {
        api.call("item.delete", json!([i]))?;
    }
    println!("downlink: 2 items and 4 triggers on '{SERVER_HOST}'");
    Ok(())
}
