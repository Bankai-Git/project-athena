//! eno49 is the NORAS **downlink** (user decisions 2026-11-30): the host's management NIC is cabled
//! to a switch data port, an access port in VLAN 1 (switch SVI Vlan1 = 192.168.100.2, host
//! 192.168.100.1; the devices share this network, see `crate::devices`). Before, eno49 went to the out-of-band port
//! Fa0, and nothing noticed when the cable moved to a Gi port or the switch was factory-reset.
//!
//! The host tells Core what it sees itself, so this works even when SNMP to the switch is down:
//!   * `noras-downlink-watch` (lldpd, CDP + LLDP on eno49 only) posts `lldpcli -f keyvalue` on every
//!     change and every 60 s → which switch, which port, which VLAN;
//! Core then keeps (1) the map link "Downlink · eno49 ⇄ <port> · VLAN n" between the NORAS host and
//! the switch, (2) trappers on "Zabbix server" (port, VLAN) with their triggers, (3) the
//! switch port's description in NetBox.
use crate::integrations::{zabbix_api::ZabbixApiClient, zabbix_sender};
use noras_common::head;
use serde_json::{json, Value};
use std::sync::Mutex;

pub const LABEL_PREFIX: &str = "Downlink";
pub const IFACE: &str = "eno49";
/// The downlink port is an access port in VLAN 1, together with the devices (user decision
/// 2026-11-30 evening; the VLAN 100 plan was dropped when the device network moved to eno49).
pub const DOWNLINK_VLAN: i64 = 1;
pub const SERVER_HOST: &str = "Zabbix server";
const COLOR_OK: &str = "00AA00";
const COLOR_WRONG_VLAN: &str = "FB8C00";
const COLOR_GONE: &str = "AAAAAA";
const HEARTBEAT_SECONDS: f64 = 300.0;

/// What the host sees on eno49 through CDP/LLDP.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Seen {
    pub proto: String,
    pub switch: String,
    pub port: String,
    pub mgmt_ip: String,
    pub vlan: Option<i64>,
    pub platform: String,
}

/// GigabitEthernet2/0/1 -> Gi2/0/1 (the short form people read on the map).
pub fn short_port(name: &str) -> String {
    const SHORT: [(&str, &str); 5] = [("TenGigabitEthernet", "Te"), ("TwoGigabitEthernet", "Tw"), ("GigabitEthernet", "Gi"), ("FastEthernet", "Fa"), ("Port-channel", "Po")];
    for (full, short) in SHORT {
        if let Some(rest) = name.strip_prefix(full) {
            return format!("{short}{rest}");
        }
    }
    name.to_string()
}

/// Parse `lldpcli -f keyvalue show neighbors ports eno49 details`. Lines look like
/// `lldp.eno49.chassis.name=Switch`; continuation lines of a multi-line value have no key and are
/// skipped. None = no neighbour (cable out, or the switch sends neither CDP nor LLDP).
pub fn parse_keyvalue(text: &str, iface: &str) -> Option<Seen> {
    let prefix = format!("lldp.{iface}.");
    let mut s = Seen::default();
    let mut any = false;
    let mut port_id = String::new();
    let mut port_descr = String::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix(&prefix) else { continue };
        let Some((k, v)) = rest.split_once('=') else { continue };
        let v = v.trim();
        any = true;
        match k {
            "via" => s.proto = head(v, 20),
            "chassis.name" => s.switch = head(v, 64),
            "chassis.mgmt-ip" if s.mgmt_ip.is_empty() => s.mgmt_ip = head(v, 45),
            "chassis.descr" if s.platform.is_empty() => s.platform = head(v, 120),
            "port.ifname" | "port.local" => port_id = head(v, 64),
            "port.descr" => port_descr = head(v, 64),
            "vlan.vlan-id" | "port.vlan.vlan-id" => s.vlan = v.parse().ok().or(s.vlan),
            _ => {}
        }
    }
    if !any {
        return None;
    }
    // CDP sends the port name as the id; LLDP from IOS sends "Gi2/0/1" as id and the long name as descr
    let port = if port_id.chars().any(|c| c.is_ascii_alphabetic()) { port_id } else if !port_descr.is_empty() { port_descr } else { port_id };
    s.port = short_port(&port);
    Some(s)
}

/// The map label for what is seen (None = nothing seen).
pub fn label(seen: Option<&Seen>, last_port: &str) -> String {
    match seen {
        Some(s) => {
            let vlan = s.vlan.map(|v| format!("VLAN {v}")).unwrap_or_else(|| "VLAN ?".into());
            let warn = if s.vlan == Some(DOWNLINK_VLAN) { "" } else { " ⚠ ไม่ใช่ VLAN 1" };
            format!("{LABEL_PREFIX} · {IFACE} ⇄ {} · {vlan}{warn}", if s.port.is_empty() { "?" } else { &s.port })
        }
        None => format!("{LABEL_PREFIX} · {IFACE} ⇄ {} (ไม่พบล่าสุด)", if last_port.is_empty() { "?" } else { last_port }),
    }
}

pub fn color_and_draw(seen: Option<&Seen>) -> (&'static str, i64) {
    match seen {
        Some(s) if s.vlan == Some(DOWNLINK_VLAN) => (COLOR_OK, 0),
        Some(_) => (COLOR_WRONG_VLAN, 0),
        None => (COLOR_GONE, 2),
    }
}

/// Text for trapper noras.downlink.port.
pub fn port_text(seen: Option<&Seen>) -> String {
    match seen {
        Some(s) => format!("{} on {} ({}, mgmt {}, VLAN {})", if s.port.is_empty() { "?" } else { &s.port },
                           if s.switch.is_empty() { "?" } else { &s.switch }, s.proto,
                           if s.mgmt_ip.is_empty() { "-" } else { &s.mgmt_ip }, s.vlan.map(|v| v.to_string()).unwrap_or_else(|| "?".into())),
        None => "none: no CDP/LLDP neighbour on eno49".into(),
    }
}

struct Last {
    seen: Option<Seen>,
    port: String,
    pushed: f64,
    initialised: bool,
}

static LAST: Mutex<Last> = Mutex::new(Last { seen: None, port: String::new(), pushed: 0.0, initialised: false });
/// One run at a time (the host posts every 60 s and on every change).
static RUN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn now_f() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Handle one report from the host. Returns what was done (for the API answer and the log).
pub async fn on_lldp(text: &str, netbox: Option<&crate::topology::NetBoxClient>) -> Value {
    let _run = RUN.lock().await;
    let seen = parse_keyvalue(text, IFACE);
    let (changed, due, last_port) = {
        let l = LAST.lock().unwrap();
        (!l.initialised || l.seen != seen, now_f() - l.pushed > HEARTBEAT_SECONDS, l.port.clone())
    };
    let mut out = json!({"seen": port_text(seen.as_ref()), "changed": changed});
    if !changed && !due {
        return out;
    }
    let values = [
        (SERVER_HOST.to_string(), "noras.downlink.port".to_string(), port_text(seen.as_ref())),
        (SERVER_HOST.to_string(), "noras.downlink.vlan".to_string(), seen.as_ref().and_then(|s| s.vlan).unwrap_or(0).to_string()),
    ];
    let (server, port) = crate::config::zabbix_server();
    let pushed = match zabbix_sender::send_many(&server, port, &values).await {
        Ok(info) => {
            out["zabbix"] = json!(info);
            true
        }
        Err(e) => {
            tracing::warn!("Downlink: Zabbix sender failed: {e}");
            out["zabbix"] = json!(format!("failed: {e}"));
            false
        }
    };
    if changed {
        match update_map(seen.as_ref(), &last_port).await {
            Ok(m) => out["map"] = json!(m),
            Err(e) => {
                tracing::warn!("Downlink: map not updated: {e}");
                out["map"] = json!(format!("failed: {e}"));
            }
        }
        if let (Some(nb), Some(s)) = (netbox, seen.as_ref()) {
            out["netbox"] = json!(match update_netbox(nb, s).await {
                Ok(d) => d,
                Err(e) => format!("failed ({})", e.to_string().split(' ').next().unwrap_or("Error")),
            });
        }
        tracing::info!("Downlink {IFACE}: {}", out);
    }
    let mut l = LAST.lock().unwrap();
    if pushed || changed {
        l.initialised = true;
        if let Some(s) = &seen {
            l.port = s.port.clone();
        }
        l.seen = seen;
    }
    if pushed {
        l.pushed = now_f();
    }
    out
}

fn txt(v: &Value, k: &str) -> String {
    noras_common::pyjson::as_text(v.get(k))
}

async fn group_id(z: &ZabbixApiClient, name: &str) -> Option<String> {
    let g = z.call("hostgroup.get", json!({"output": ["groupid"], "filter": {"name": [name]}})).await.ok()?;
    g.get(0).map(|x| txt(x, "groupid"))
}

/// Keep the link between the NORAS host and the switch on the map. The switch is the one whose
/// name matches the CDP/LLDP name, else the only switch on the map (a reset switch is "Switch").
async fn update_map(seen: Option<&Seen>, last_port: &str) -> Result<String, String> {
    let _map = crate::topology::MAP_LOCK.lock().await;
    let z = ZabbixApiClient::from_env();
    let name = crate::config::env("TOPOLOGY_MAP", "Local network");
    let m = z.call("map.get", json!({"output": ["sysmapid"], "filter": {"name": name}, "selectSelements": "extend", "selectLinks": "extend"}))
        .await.map_err(|e| e.0)?;
    let Some(m) = m.get(0).cloned() else { return Err(format!("map {name} not found")) };
    let els = m["selements"].as_array().cloned().unwrap_or_default();
    let host_of = |e: &Value| e["elements"].get(0).map(|x| txt(x, "hostid")).unwrap_or_default();
    let server = z.call("host.get", json!({"output": ["hostid"], "filter": {"host": [SERVER_HOST]}})).await.map_err(|e| e.0)?;
    let server_id = server.get(0).map(|h| txt(h, "hostid")).ok_or("host 'Zabbix server' not found")?;
    let gid = group_id(&z, crate::devices::SWITCH_GROUP).await.ok_or("switch group not found")?;
    let switches = z.call("host.get", json!({"output": ["hostid", "host", "name"], "groupids": [gid]})).await.map_err(|e| e.0)?;
    let switches: Vec<Value> = switches.as_array().cloned().unwrap_or_default();
    let on_map: Vec<&Value> = els.iter().filter(|e| txt(e, "elementtype") == "0" && switches.iter().any(|s| txt(s, "hostid") == host_of(e))).collect();
    let want = seen.map(|s| crate::topology::short_name(&s.switch)).unwrap_or_default();
    let by_name = on_map.iter().find(|e| switches.iter().any(|s| txt(s, "hostid") == host_of(e)
        && !want.is_empty() && (crate::topology::short_name(&txt(s, "host")) == want || crate::topology::short_name(txt(s, "name").split(' ').next().unwrap_or("")) == want)));
    let sw = match (by_name, on_map.len()) {
        (Some(e), _) => (*e).clone(),
        (None, 1) => on_map[0].clone(),
        _ => return Err("cannot tell which switch on the map".into()),
    };
    let Some(host_el) = els.iter().find(|e| txt(e, "elementtype") == "0" && host_of(e) == server_id) else {
        return Err("NORAS host is not on the map".into());
    };
    let (a, b) = (txt(host_el, "selementid"), txt(&sw, "selementid"));
    let new_label = label(seen, last_port);
    let (color, draw) = color_and_draw(seen);
    let mut links: Vec<Value> = m["links"].as_array().cloned().unwrap_or_default();
    let pos = links.iter().position(|l| {
        let (x, y) = (txt(l, "selementid1"), txt(l, "selementid2"));
        (x == a && y == b) || (x == b && y == a)
    });
    match pos {
        Some(i) => {
            let l = &links[i];
            if txt(l, "label") == new_label && txt(l, "color") == color && txt(l, "drawtype") == draw.to_string() {
                return Ok("unchanged".into());
            }
            links[i]["label"] = json!(new_label);
            links[i]["color"] = json!(color);
            links[i]["drawtype"] = json!(draw);
        }
        None => links.push(json!({"selementid1": a, "selementid2": b, "drawtype": draw, "color": color, "label": new_label})),
    }
    let links: Vec<Value> = links.iter().map(crate::topology::clean_link).collect();
    z.call("map.update", json!({"sysmapid": m["sysmapid"], "links": links})).await.map_err(|e| e.0)?;
    Ok(format!("link set: {new_label}"))
}

/// The switch port's description in NetBox says it is the NORAS downlink; a port that had it before
/// loses it (the cable moved).
async fn update_netbox(nb: &crate::topology::NetBoxClient, s: &Seen) -> anyhow::Result<String> {
    // by the CDP/LLDP name; a factory-reset switch calls itself "Switch", so then the only access switch
    let by_name = if s.switch.is_empty() { None } else { nb.first("dcim/devices/", &[("name__ie", s.switch.clone())]).await? };
    let sw = match by_name {
        Some(d) => d,
        None => {
            let all = nb.request("GET", "dcim/devices/?role=access-switch&limit=2", None).await?;
            match all["results"].as_array().map(|a| a.as_slice()) {
                Some([one]) => one.clone(),
                _ => return Ok("switch not found in NetBox".into()),
            }
        }
    };
    if s.port.is_empty() {
        return Ok("no port".into());
    }
    let port = crate::topology::long_port(&s.port);
    let descr = format!("{LABEL_PREFIX}: NORAS host {IFACE} (VLAN {})", s.vlan.map(|v| v.to_string()).unwrap_or_else(|| "?".into()));
    let swid = noras_common::pyjson::as_text(sw.get("id"));
    let old = nb.request("GET", &format!("dcim/interfaces/?device_id={swid}&description__isw={LABEL_PREFIX}&limit=50"), None).await?;
    for i in old["results"].as_array().into_iter().flatten() {
        if txt(i, "name") != port {
            nb.request("PATCH", &format!("dcim/interfaces/{}/", txt(i, "id")), Some(json!({"description": ""}))).await?;
        }
    }
    let iface = nb.get_or_create("dcim/interfaces/", &[("device_id", swid.clone()), ("name", port.clone())],
                                 json!({"device": sw["id"], "name": port, "type": "1000base-t"})).await?;
    if txt(&iface, "description") != descr {
        nb.request("PATCH", &format!("dcim/interfaces/{}/", txt(&iface, "id")), Some(json!({"description": descr}))).await?;
        return Ok(format!("{port} described"));
    }
    Ok("unchanged".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CDP: &str = "lldp.eno49.via=CDPv2\nlldp.eno49.rid=1\nlldp.eno49.age=0 day, 00:01:02\nlldp.eno49.chassis.local=Switch\n\
lldp.eno49.chassis.name=Switch\nlldp.eno49.chassis.descr=cisco WS-C2960S-48TD-L running on\nCisco IOS Software, C2960S Software\n\
lldp.eno49.chassis.mgmt-ip=192.168.100.38\nlldp.eno49.chassis.Bridge.enabled=on\nlldp.eno49.port.ifname=GigabitEthernet2/0/1\n\
lldp.eno49.port.descr=GigabitEthernet2/0/1\nlldp.eno49.port.ttl=180\nlldp.eno49.vlan.vlan-id=1\nlldp.eno49.vlan.pvid=yes\n";

    #[test]
    fn parses_cdp_from_a_reset_switch() {
        let s = parse_keyvalue(CDP, "eno49").unwrap();
        assert_eq!(s, Seen { proto: "CDPv2".into(), switch: "Switch".into(), port: "Gi2/0/1".into(), mgmt_ip: "192.168.100.38".into(),
                             vlan: Some(1), platform: "cisco WS-C2960S-48TD-L running on".into() });
        assert_eq!(label(Some(&s), ""), "Downlink · eno49 ⇄ Gi2/0/1 · VLAN 1");
        assert_eq!(color_and_draw(Some(&s)), ("00AA00", 0));
        let wrong = Seen { vlan: Some(100), ..s };
        assert_eq!(label(Some(&wrong), ""), "Downlink · eno49 ⇄ Gi2/0/1 · VLAN 100 ⚠ ไม่ใช่ VLAN 1");
        assert_eq!(color_and_draw(Some(&wrong)), ("FB8C00", 0));
    }

    #[test]
    fn lldp_short_id_uses_long_descr_and_vlan_1_is_green() {
        let t = "lldp.eno49.via=LLDP\nlldp.eno49.chassis.name=SW-2960S-01.lab\nlldp.eno49.port.local=Gi1/0/1\nlldp.eno49.port.descr=GigabitEthernet1/0/1\nlldp.eno49.port.vlan.vlan-id=1\n";
        let s = parse_keyvalue(t, "eno49").unwrap();
        assert_eq!(s.port, "Gi1/0/1");
        assert_eq!(s.vlan, Some(1));
        assert_eq!(label(Some(&s), ""), "Downlink · eno49 ⇄ Gi1/0/1 · VLAN 1");
        assert_eq!(color_and_draw(Some(&s)), ("00AA00", 0));
    }

    #[test]
    fn nothing_seen_is_grey_dashed_with_last_port() {
        assert_eq!(parse_keyvalue("", "eno49"), None);
        assert_eq!(parse_keyvalue("lldp.eno50.via=CDPv2\n", "eno49"), None);
        assert_eq!(label(None, "Gi2/0/1"), "Downlink · eno49 ⇄ Gi2/0/1 (ไม่พบล่าสุด)");
        assert_eq!(color_and_draw(None), ("AAAAAA", 2));
        assert_eq!(port_text(None), "none: no CDP/LLDP neighbour on eno49");
    }

    #[test]
    fn downlink_links_are_not_the_topology_jobs() {
        assert!(label(None, "").starts_with(LABEL_PREFIX));
        assert_eq!(short_port("FastEthernet0"), "Fa0");
        assert_eq!(short_port("Gi1/0/1"), "Gi1/0/1");
    }
}
