//! Device network (user decisions 2026-11-30): NORAS owns the network behind the switch and always
//! knows. Since 2026-11-30 evening (user: "Reset eno50 … ย้ายค่า nat และการแจก dhcp ไป eno49") it is
//! the downlink's network: host eno49 = 192.168.100.1/24, NetworkManager shared mode (DHCP
//! 192.168.100.10-254 with router + NAT, so devices reach the Internet); eno50 is unused. Before,
//! it was eno50 192.168.10.0/24 with no gateway and no NAT. NORAS always knows
//! who is connected, like Windows knows a USB device was plugged in. The host's dnsmasq
//! (dhcp-script) and a 1-minute ARP sweep post events here; a new device is profiled at once
//! (nmap OS guess + open ports; ICMP approved for this network only) and announced on Discord.
//!
//! Everything is shown in Zabbix (user: "no new web page"): every device becomes a Zabbix host in
//! NORAS/Devices at once ("❗ ยังไม่ link · …", no templates) and is drawn on the map "Local
//! network" next to the switch. Its host menu has NORAS → Link (templates chosen from the
//! profile) and NORAS → Unlink (templates removed, the host stays on the map). Hosts are written
//! with the API token of Zabbix user noras-devices (Admin type, read-write on NORAS/Devices only);
//! the map with Core's own token (shared read-write, like the topology job).
use crate::db::Pool;
use crate::integrations::zabbix_api::ZabbixApiClient;
use chrono::{DateTime, Utc};
use noras_common::{head, pyjson};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

pub const NETWORK: &str = "192.168.100.0/24";
pub const GROUP: &str = "NORAS/Devices";
pub const SWITCH_GROUP: &str = "NORAS/Network devices";
pub const ZABBIX_HOST: &str = "Zabbix server"; // trapper items noras.devices.* live here
pub const MAC_TAG: &str = "noras.device.mac";
pub const STATE_TAG: &str = "noras.device.state";
pub const ARP_TEMPLATE: &str = "NORAS Device by ARP";
pub const ONLINE_KEY: &str = "noras.device.online";
pub const UNLINKED_MARK: &str = "❗ ยังไม่ link · ";
pub const MAP_LINK_LABEL: &str = "เครือข่ายอุปกรณ์";
/// Wait for the profile before announcing a new device (it comes a few seconds after the lease).
pub const ANNOUNCE_AFTER_SECONDS: u64 = 25;

static MAC: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?i)([0-9a-f]{2}:){5}[0-9a-f]{2}$").unwrap());
static IPV4: Lazy<Regex> = Lazy::new(|| Regex::new(r"^192\.168\.100\.(\d{1,3})$").unwrap());
static SAFE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^A-Za-z0-9 ._:/(),+-]").unwrap());

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Device {
    pub mac: String,
    pub ip: String,
    pub hostname: String,
    pub vendor: String,
    pub os_guess: String,
    pub open_ports: String,
    pub online: bool,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub profiled_at: Option<DateTime<Utc>>,
    pub zabbix_hostid: Option<String>,
    pub zabbix_host: Option<String>,
    pub templates: String,
    pub linked_at: Option<DateTime<Utc>>,
    pub linked_by: Option<String>,
}

pub const COLS: &str = "mac, ip, hostname, vendor, os_guess, open_ports, online, first_seen, last_seen, profiled_at, \
    zabbix_hostid, zabbix_host, templates, linked_at, linked_by";

impl Device {
    /// Linked = Zabbix monitors it (templates on); every device has a Zabbix host anyway.
    pub fn linked(&self) -> bool {
        self.linked_at.is_some()
    }
    /// What people call it: the DHCP name, else the vendor, else "อุปกรณ์".
    pub fn label(&self) -> String {
        if !self.hostname.is_empty() { self.hostname.clone() } else if !self.vendor.is_empty() { self.vendor.clone() } else { "อุปกรณ์".into() }
    }
    pub fn zabbix_name(&self) -> String {
        format!("dev-{}", self.mac.replace(':', ""))
    }
    /// The visible name in Zabbix (unique: the address, else the MAC).
    pub fn visible_name(&self, linked: bool) -> String {
        let at = if self.ip.is_empty() { self.mac.clone() } else { self.ip.clone() };
        format!("{}{} ({at})", if linked { "" } else { UNLINKED_MARK }, self.label())
    }
    fn icon(&self) -> &'static str {
        let t = format!("{} {} {}", self.os_guess, self.vendor, self.open_ports).to_lowercase();
        if t.contains("printer") || t.contains("9100/tcp") { "Printer_(64)" }
        else if t.contains("cisco") || t.contains("switch") || t.contains("router") { "Switch_(64)" }
        else if t.contains("phone") || t.contains("android") || t.contains("ios ") { "Phone_(64)" }
        else if t.contains("windows") || t.contains("3389/tcp") { "Workstation_(64)" }
        else if t.contains("linux") || t.contains("22/tcp") { "Server_(64)" }
        else { "Notebook_(64)" }
    }
}

pub fn norm_mac(mac: &str) -> Option<String> {
    let m = mac.trim().to_lowercase();
    MAC.is_match(&m).then_some(m)
}

/// Only addresses of the device network are kept (anything else is dropped, not trusted).
pub fn norm_ip(ip: &str) -> String {
    // .1 is NORAS, .2-.9 are kept for switches (static); devices get .10-.254 from the host's DHCP
    match IPV4.captures(ip.trim()) {
        Some(c) if c[1].parse::<u16>().map(|n| (10..=254).contains(&n)).unwrap_or(false) => ip.trim().to_string(),
        _ => String::new(),
    }
}

fn clean(s: &str, n: usize) -> String {
    head(&SAFE.replace_all(s.trim(), "").to_string(), n)
}

/// How a device is linked, chosen from its profile (user choice "เลือกอัตโนมัติตามชนิด").
#[derive(Debug, PartialEq)]
pub struct LinkPlan {
    pub templates: Vec<&'static str>,
    pub agent: bool,
    pub snmp: bool,
}

pub fn plan(open_ports: &str, os: &str, vendor: &str, snmp_credentials: bool) -> LinkPlan {
    let open: Vec<&str> = open_ports.split(',').map(str::trim).collect();
    let text = format!("{os} {vendor}").to_lowercase();
    // Every device: up/down from the host's 1-minute ARP sweep (2026-11-30: ICMP from the Zabbix
    // container does not cross Docker Desktop's network, 100% loss even to the switch).
    let mut templates = vec![ARP_TEMPLATE];
    let agent = open.contains(&"10050/tcp");
    if agent {
        templates.push(if text.contains("windows") { "Windows by Zabbix agent" } else { "Linux by Zabbix agent" });
    }
    // SNMPv3 authPriv only (transport policy): only when an admin put the credentials on the host
    // as macros ({$SNMPV3_USER}, {$SNMPV3_AUTHPASS}, {$SNMPV3_PRIVPASS}); nothing is guessed.
    let snmp = snmp_credentials && open.contains(&"161/udp");
    if snmp {
        templates.push(if text.contains("cisco") { "Cisco IOS by SNMP" } else { "Generic by SNMP" });
    }
    LinkPlan { templates, agent, snmp }
}

pub async fn get(pool: &Pool, mac: &str) -> sqlx::Result<Option<Device>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM devices WHERE mac = $1")).bind(mac).fetch_optional(pool).await
}

pub async fn by_zabbix_host(pool: &Pool, host: &str) -> sqlx::Result<Option<Device>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM devices WHERE zabbix_host = $1")).bind(host).fetch_optional(pool).await
}

pub async fn all(pool: &Pool) -> sqlx::Result<Vec<Device>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM devices ORDER BY online DESC, (linked_at IS NULL) DESC, last_seen DESC")).fetch_all(pool).await
}

async fn log_event(pool: &Pool, mac: &str, event: &str, actor: &str, detail: Value) {
    let _ = sqlx::query("INSERT INTO device_events (mac, event, actor, detail) VALUES ($1,$2,$3,$4)")
        .bind(mac).bind(event).bind(actor).bind(detail).execute(pool).await;
}

/// A device was seen (lease, ARP, sweep). Returns true when it is new to NORAS.
pub async fn seen(pool: &Pool, mac: &str, ip: &str, hostname: &str, source: &str) -> sqlx::Result<bool> {
    let before = get(pool, mac).await?;
    sqlx::query("INSERT INTO devices (mac, ip, hostname, source, online, last_seen) VALUES ($1,$2,$3,$4,true,now()) \
                 ON CONFLICT (mac) DO UPDATE SET ip = CASE WHEN $2 <> '' THEN $2 ELSE devices.ip END, \
                 hostname = CASE WHEN $3 <> '' THEN $3 ELSE devices.hostname END, source = $4, online = true, last_seen = now()")
        .bind(mac).bind(ip).bind(clean(hostname, 64)).bind(source).execute(pool).await?;
    match &before {
        None => log_event(pool, mac, "new", source, json!({"ip": ip, "hostname": hostname})).await,
        Some(b) if !b.online => log_event(pool, mac, "back", source, json!({"ip": ip})).await,
        Some(b) if !ip.is_empty() && b.ip != ip => {
            log_event(pool, mac, "ip_changed", source, json!({"from": b.ip, "to": ip})).await;
            if let Some(d) = get(pool, mac).await? {
                follow_ip(&d).await;
            }
        }
        _ => {}
    }
    Ok(before.is_none())
}

pub async fn gone(pool: &Pool, mac: &str, source: &str) -> sqlx::Result<()> {
    let r = sqlx::query("UPDATE devices SET online = false WHERE mac = $1 AND online").bind(mac).execute(pool).await?;
    if r.rows_affected() > 0 {
        log_event(pool, mac, "gone", source, json!({})).await;
    }
    Ok(())
}

pub async fn profiled(pool: &Pool, mac: &str, os: &str, vendor: &str, open: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE devices SET os_guess = $2, vendor = CASE WHEN $3 <> '' THEN $3 ELSE vendor END, open_ports = $4, profiled_at = now() WHERE mac = $1")
        .bind(mac).bind(clean(os, 200)).bind(clean(vendor, 128)).bind(clean(open, 200)).execute(pool).await?;
    log_event(pool, mac, "profile", "host", json!({"os": os, "vendor": vendor, "open": open})).await;
    Ok(())
}

/// A sweep lists everyone who answers now: the rest of the online devices have left.
pub async fn snapshot(pool: &Pool, present: &[(String, String)]) -> sqlx::Result<Vec<String>> {
    let mut new = Vec::new();
    for (mac, ip) in present {
        if seen(pool, mac, ip, "", "sweep").await? {
            new.push(mac.clone());
        }
    }
    let macs: Vec<String> = present.iter().map(|(m, _)| m.clone()).collect();
    let left: Vec<String> = sqlx::query_scalar("SELECT mac FROM devices WHERE online AND NOT (mac = ANY($1))").bind(&macs).fetch_all(pool).await?;
    for mac in left {
        gone(pool, &mac, "sweep").await?;
    }
    Ok(new)
}

// ------------------------------------------------------------------------------ Zabbix

/// The noras-devices API token (read-write on NORAS/Devices only).
pub fn writer() -> Option<ZabbixApiClient> {
    let t = crate::config::env_trim("DEVICE_ZABBIX_TOKEN");
    (!t.is_empty()).then(|| ZabbixApiClient::new(&crate::config::zabbix_api_url(), &t))
}

fn txt(v: &Value, k: &str) -> String {
    pyjson::text_or_empty(v, k)
}

async fn group_id(z: &ZabbixApiClient, name: &str) -> Result<String, String> {
    let g = z.call("hostgroup.get", json!({"output": ["groupid"], "filter": {"name": [name]}})).await.map_err(|e| e.0)?;
    g.get(0).map(|x| txt(x, "groupid")).ok_or_else(|| format!("host group {name} not found (run noras-setup zabbix-devices)"))
}

fn tags(d: &Device, linked: bool) -> Value {
    json!([{"tag": MAC_TAG, "value": d.mac}, {"tag": STATE_TAG, "value": if linked { "linked" } else { "unlinked" }}])
}

/// Every device is a Zabbix host from the moment it is seen (not monitored until Link).
pub async fn ensure_host(pool: &Pool, mac: &str) -> Result<(), String> {
    let Some(d) = get(pool, mac).await.map_err(|e| e.to_string())? else { return Ok(()) };
    let z = writer().ok_or("DEVICE_ZABBIX_TOKEN is not set (run noras-setup zabbix-devices)")?;
    let hostid = match &d.zabbix_hostid {
        Some(h) => {
            z.call("host.update", json!({"hostid": h, "name": d.visible_name(d.linked())})).await.map_err(|e| e.0)?;
            h.clone()
        }
        None => {
            let found = z.call("host.get", json!({"output": ["hostid"], "filter": {"host": [d.zabbix_name()]}})).await.map_err(|e| e.0)?;
            let id = match found.get(0) {
                Some(h) => txt(h, "hostid"),
                None => {
                    let gid = group_id(&z, GROUP).await?;
                    let at = if d.ip.is_empty() { "0.0.0.0".to_string() } else { d.ip.clone() };
                    let c = z.call("host.create", json!({"host": d.zabbix_name(), "name": d.visible_name(false), "groups": [{"groupid": gid}],
                        "interfaces": [{"type": 1, "main": 1, "useip": 1, "ip": at, "dns": "", "port": "10050"}], "tags": tags(&d, false),
                        "description": format!("Device network {NETWORK}, seen by N.O.R.A.S. {}. Use NORAS → Link to monitor it.", d.first_seen.format("%Y-%m-%d %H:%M:%S UTC"))}))
                        .await.map_err(|e| e.0)?;
                    pyjson::as_text(c.pointer("/hostids/0"))
                }
            };
            sqlx::query("UPDATE devices SET zabbix_hostid = $2, zabbix_host = $3 WHERE mac = $1")
                .bind(&d.mac).bind(&id).bind(d.zabbix_name()).execute(pool).await.map_err(|e| e.to_string())?;
            log_event(pool, &d.mac, "zabbix_host", "core", json!({"hostid": id})).await;
            id
        }
    };
    place_on_map(&hostid, &d).await
}

/// A device got another address from DHCP: move its Zabbix interfaces and name along.
async fn follow_ip(d: &Device) {
    let (Some(hostid), Some(z)) = (&d.zabbix_hostid, writer()) else { return };
    if let Ok(mut ifaces) = host_interfaces(&z, hostid).await {
        if !ifaces.is_empty() {
            for i in ifaces.iter_mut() {
                i["ip"] = json!(d.ip);
            }
            if let Err(e) = set_interfaces(&z, hostid, ifaces).await {
                tracing::warn!("Device {}: Zabbix interface not moved to {}: {e}", d.mac, d.ip);
            }
        }
    }
    let _ = z.call("host.update", json!({"hostid": hostid, "name": d.visible_name(d.linked())})).await;
}

/// A host's interfaces in the shape `host.update` accepts back. Zabbix 8.0 removed
/// `hostinterface.create/update/delete`, so interfaces are always set as a whole list.
async fn host_interfaces(z: &ZabbixApiClient, hostid: &str) -> Result<Vec<Value>, String> {
    let r = z.call("hostinterface.get", json!({"output": ["interfaceid", "type", "main", "useip", "ip", "dns", "port", "details"],
        "hostids": [hostid]})).await.map_err(|e| e.0)?;
    Ok(r.as_array().into_iter().flatten().map(|i| {
        let mut i = i.clone();
        // `details` only belongs to SNMP interfaces; the API returns [] for the others.
        if txt(&i, "type") != "2" {
            if let Some(o) = i.as_object_mut() { o.remove("details"); }
        }
        i
    }).collect())
}

/// Replace a host's interfaces (existing ones keep their `interfaceid`, so their items stay bound).
async fn set_interfaces(z: &ZabbixApiClient, hostid: &str, ifaces: Vec<Value>) -> Result<(), String> {
    z.call("host.update", json!({"hostid": hostid, "interfaces": ifaces})).await.map(|_| ()).map_err(|e| e.0)
}

/// Draw the device next to the switch on "Local network" (once), with Core's own token.
async fn place_on_map(hostid: &str, d: &Device) -> Result<(), String> {
    let _map = crate::topology::MAP_LOCK.lock().await;
    let z = ZabbixApiClient::from_env();
    let name = crate::config::env("TOPOLOGY_MAP", "Local network");
    let get_map = || z.call("map.get", json!({"output": ["sysmapid", "width", "height"], "filter": {"name": name}, "selectSelements": "extend", "selectLinks": "extend"}));
    let m = get_map().await.map_err(|e| e.0)?;
    let Some(m) = m.get(0).cloned() else { return Err(format!("map {name} not found")) };
    let els = m["selements"].as_array().cloned().unwrap_or_default();
    let host_of = |e: &Value| e["elements"].get(0).map(|x| txt(x, "hostid")).unwrap_or_default();
    let on_map = els.iter().any(|e| txt(e, "elementtype") == "0" && host_of(e) == hostid);
    let switch_ids: Vec<String> = z.call("host.get", json!({"output": ["hostid"], "groupids": [group_id(&z, SWITCH_GROUP).await?]})).await
        .map_err(|e| e.0)?.as_array().into_iter().flatten().map(|h| txt(h, "hostid")).collect();
    let Some(sw) = els.iter().find(|e| txt(e, "elementtype") == "0" && switch_ids.contains(&host_of(e))).cloned() else {
        return Err("switch is not on the map".into());
    };
    if on_map {
        // drawn already: only add the line to the switch if it is missing (2026-11-30 linkid bug)
        let ids = |id: &str| els.iter().find(|e| txt(e, "elementtype") == "0" && host_of(e) == id).map(|e| txt(e, "selementid"));
        let (a, b) = (txt(&sw, "selementid"), ids(hostid).unwrap_or_default());
        let linked = m["links"].as_array().into_iter().flatten().any(|l| {
            let (x, y) = (txt(l, "selementid1"), txt(l, "selementid2"));
            (x == a && y == b) || (x == b && y == a)
        });
        if linked {
            return Ok(());
        }
    }
    let device_ids: Vec<String> = z.call("host.get", json!({"output": ["hostid"], "groupids": [group_id(&z, GROUP).await?]})).await
        .map_err(|e| e.0)?.as_array().into_iter().flatten().map(|h| txt(h, "hostid")).collect();
    let n = els.iter().filter(|e| txt(e, "elementtype") == "0" && device_ids.contains(&host_of(e))).count() as i64;
    let num = |v: &Value, k: &str| txt(v, k).parse::<i64>().unwrap_or(0);
    let (w, h) = (num(&m, "width").max(800), num(&m, "height").max(600));
    let x = (num(&sw, "x") - 350 + (n % 8) * 100).clamp(10, w - 80);
    let y = (num(&sw, "y") + 190 + (n / 8) * 110).clamp(10, h - 80);
    let icon = z.call("image.get", json!({"output": ["imageid"], "filter": {"name": [d.icon()]}})).await.map_err(|e| e.0)?;
    let iconid = icon.get(0).map(|i| txt(i, "imageid")).ok_or("map icon not found")?;
    if !on_map {
        let mut all: Vec<Value> = els.iter().map(|e| Value::Object(e.as_object().cloned().unwrap_or_default().into_iter()
            .filter(|(k, _)| k != "sysmapid" && k != "permission").collect())).collect();
        all.push(json!({"elementtype": 0, "elements": [{"hostid": hostid}], "iconid_off": iconid, "label": "{HOST.NAME}\n{HOST.CONN}",
                        "label_location": 0, "x": x, "y": y}));
        z.call("map.update", json!({"sysmapid": m["sysmapid"], "selements": all})).await.map_err(|e| e.0)?;
    }
    let m = get_map().await.map_err(|e| e.0)?;
    let m = m.get(0).cloned().unwrap_or(json!({}));
    let new_el = m["selements"].as_array().into_iter().flatten().find(|e| txt(e, "elementtype") == "0" && host_of(e) == hostid).cloned();
    let sw_el = m["selements"].as_array().into_iter().flatten().find(|e| txt(e, "elementtype") == "0" && switch_ids.contains(&host_of(e))).cloned();
    if let (Some(a), Some(b)) = (sw_el, new_el) {
        let mut links: Vec<Value> = m["links"].as_array().cloned().unwrap_or_default().iter().map(|l| {
            let mut o = serde_json::Map::new();
            // Zabbix 7.0 replaces all links on update and refuses "linkid" ("Wrong fields for map link")
            for k in ["selementid1", "selementid2", "drawtype", "color", "label"] {
                if let Some(v) = l.get(k) {
                    o.insert(k.into(), v.clone());
                }
            }
            Value::Object(o)
        }).collect();
        links.push(json!({"selementid1": a["selementid"], "selementid2": b["selementid"], "drawtype": 0, "color": "2F6FDB", "label": MAP_LINK_LABEL}));
        z.call("map.update", json!({"sysmapid": m["sysmapid"], "links": links})).await.map_err(|e| e.0)?;
    }
    tracing::info!("Device {} drawn on map {name}", d.mac);
    Ok(())
}

/// Zabbix always knows the device network (trapper items on "Zabbix server").
pub async fn push_zabbix(pool: &Pool) {
    let Ok(rows) = all(pool).await else { return };
    let online: Vec<&Device> = rows.iter().filter(|d| d.online).collect();
    let unlinked = online.iter().filter(|d| !d.linked()).count();
    let tz: chrono_tz::Tz = crate::config::tz_name().parse().unwrap_or(chrono_tz::Asia::Bangkok);
    let list: Vec<String> = online.iter().map(|d| format!("{} | {} | {} | {} | {} | {} | seen {}",
        if d.linked() { format!("LINKED by {}", d.linked_by.as_deref().unwrap_or("-")) } else { "NOT LINKED".into() },
        d.zabbix_host.as_deref().unwrap_or("(no Zabbix host yet)"), d.mac, if d.ip.is_empty() { "-" } else { &d.ip }, d.label(),
        if d.profiled_at.is_none() { "profiling…" } else if d.os_guess.is_empty() { "OS unknown" } else { &d.os_guess },
        d.last_seen.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S"))).collect();
    let mut values = vec![
        (ZABBIX_HOST.to_string(), "noras.devices.online".to_string(), online.len().to_string()),
        (ZABBIX_HOST.to_string(), "noras.devices.unlinked".to_string(), unlinked.to_string()),
        (ZABBIX_HOST.to_string(), "noras.devices.list".to_string(), if list.is_empty() { "(none)".into() } else { list.join("\n") }),
    ];
    // per linked device: present (1) or gone (0) on the device network
    for d in rows.iter().filter(|d| d.linked()) {
        values.push((d.zabbix_name(), ONLINE_KEY.to_string(), if d.online { "1" } else { "0" }.to_string()));
    }
    let (server, port) = crate::config::zabbix_server();
    if let Err(e) = crate::integrations::zabbix_sender::send_many(&server, port, &values).await {
        tracing::warn!("Devices: Zabbix values not sent: {e}");
    }
}

/// The Discord message for a device NORAS has not seen before (once per device).
pub fn announce_text(d: &Device) -> String {
    let os = if d.os_guess.is_empty() { "ยังไม่ทราบ".to_string() } else { d.os_guess.clone() };
    let ports = if d.open_ports.is_empty() { "-".to_string() } else { d.open_ports.clone() };
    format!("🔌 **พบอุปกรณ์ใหม่ในเครือข่ายอุปกรณ์ ({NETWORK})**\nชื่อ: {}\nMAC: `{}`\nIP: {}\nยี่ห้อ: {}\nระบบ (เดา): {os}\nบริการที่เปิด: {ports}\n\
สถานะ: ❗ ยังไม่ link กับ Zabbix\nวิธี Link: Zabbix → Monitoring → Maps → Local network → คลิกอุปกรณ์ “{}” → NORAS → Link",
        d.label(), d.mac, if d.ip.is_empty() { "-" } else { &d.ip }, if d.vendor.is_empty() { "-" } else { &d.vendor }, d.visible_name(false))
}

/// New device: Zabbix host + map at once, Discord after the profile has had time to arrive.
pub async fn on_new(pool: Pool, mac: String) {
    if let Err(e) = ensure_host(&pool, &mac).await {
        tracing::warn!("New device {mac}: not added to Zabbix: {e}");
    }
    tokio::time::sleep(std::time::Duration::from_secs(ANNOUNCE_AFTER_SECONDS)).await;
    let Ok(Some(d)) = get(&pool, &mac).await else { return };
    if d.zabbix_hostid.is_some() {
        let _ = ensure_host(&pool, &mac).await; // the profile may have given it a better name / icon
    }
    let claimed = sqlx::query("UPDATE devices SET notified_at = now() WHERE mac = $1 AND notified_at IS NULL").bind(&mac).execute(&pool).await;
    if !matches!(claimed, Ok(r) if r.rows_affected() == 1) {
        return;
    }
    if let Err(e) = crate::integrations::discord::DiscordNotifier::from_env().send(&announce_text(&d), None).await {
        tracing::warn!("New device {mac}: Discord not sent: {e}");
    }
}

// ------------------------------------------------------------------------- link / unlink

/// NORAS → Link (Zabbix script, run by a Zabbix administrator): monitor the device.
pub async fn link(pool: &Pool, d: &Device, by: &str) -> Result<String, String> {
    let (Some(hostid), Some(z)) = (&d.zabbix_hostid, writer()) else { return Err("อุปกรณ์นี้ยังไม่มี host ใน Zabbix".into()) };
    if d.linked() {
        return Err(format!("{} link อยู่แล้ว ({})", d.label(), d.templates));
    }
    if d.ip.is_empty() {
        return Err("อุปกรณ์นี้ยังไม่มี IP ในเครือข่ายอุปกรณ์".into());
    }
    let macros = z.call("usermacro.get", json!({"output": ["macro"], "hostids": [hostid]})).await.map_err(|e| e.0)?;
    let have: Vec<String> = macros.as_array().into_iter().flatten().map(|m| txt(m, "macro")).collect();
    let creds = ["{$SNMPV3_USER}", "{$SNMPV3_AUTHPASS}", "{$SNMPV3_PRIVPASS}"].iter().all(|m| have.iter().any(|h| h == m));
    let p = plan(&d.open_ports, &d.os_guess, &d.vendor, creds);
    let found = z.call("template.get", json!({"output": ["templateid", "host"], "filter": {"host": p.templates}})).await.map_err(|e| e.0)?;
    let tids: Vec<Value> = found.as_array().into_iter().flatten().map(|x| json!({"templateid": x["templateid"]})).collect();
    let names = found.as_array().into_iter().flatten().map(|x| txt(x, "host")).collect::<Vec<_>>().join(", ");
    if p.snmp {
        let mut ifaces = host_interfaces(&z, hostid).await?;
        if !ifaces.iter().any(|i| txt(i, "type") == "2") {
            ifaces.push(json!({"type": 2, "main": 1, "useip": 1, "ip": d.ip, "dns": "", "port": "161",
                "details": {"version": 3, "bulk": 1, "securityname": "{$SNMPV3_USER}", "contextname": "", "securitylevel": 2, "authprotocol": 1,
                "privprotocol": 1, "authpassphrase": "{$SNMPV3_AUTHPASS}", "privpassphrase": "{$SNMPV3_PRIVPASS}"}}));
            set_interfaces(&z, hostid, ifaces).await?;
        }
    }
    z.call("host.update", json!({"hostid": hostid, "templates": tids, "name": d.visible_name(true), "tags": tags(d, true)})).await.map_err(|e| e.0)?;
    sqlx::query("UPDATE devices SET templates = $2, linked_at = now(), linked_by = $3 WHERE mac = $1")
        .bind(&d.mac).bind(&names).bind(by).execute(pool).await.map_err(|e| e.to_string())?;
    log_event(pool, &d.mac, "linked", by, json!({"hostid": hostid, "templates": names})).await;
    let snmp_note = if d.open_ports.contains("161/udp") && !creds {
        " · เปิด SNMP อยู่: ถ้าต้องการ template SNMP ให้ใส่ macro {$SNMPV3_USER}/{$SNMPV3_AUTHPASS}/{$SNMPV3_PRIVPASS} ที่ host แล้ว Unlink + Link ใหม่"
    } else { "" };
    Ok(format!("✅ Link {} แล้ว โดย {by} · template: {names}{snmp_note}", d.label()))
}

/// NORAS → Unlink: stop monitoring (templates and their data removed); the host stays on the map.
pub async fn unlink(pool: &Pool, d: &Device, by: &str) -> Result<String, String> {
    let (Some(hostid), Some(z)) = (&d.zabbix_hostid, writer()) else { return Err("อุปกรณ์นี้ยังไม่มี host ใน Zabbix".into()) };
    if !d.linked() {
        return Err(format!("{} ยังไม่ได้ link", d.label()));
    }
    let h = z.call("host.get", json!({"output": ["hostid"], "hostids": [hostid], "selectParentTemplates": ["templateid"]})).await.map_err(|e| e.0)?;
    let tids: Vec<Value> = h.get(0).and_then(|x| x["parentTemplates"].as_array()).cloned().unwrap_or_default()
        .iter().map(|t| json!({"templateid": t["templateid"]})).collect();
    z.call("host.update", json!({"hostid": hostid, "templates_clear": tids, "name": d.visible_name(false), "tags": tags(d, false)})).await.map_err(|e| e.0)?;
    let ifaces = host_interfaces(&z, hostid).await?;
    if ifaces.iter().any(|i| txt(i, "type") == "2") {
        let keep: Vec<Value> = ifaces.into_iter().filter(|i| txt(i, "type") != "2").collect();
        if let Err(e) = set_interfaces(&z, hostid, keep).await {
            tracing::warn!("Device {}: SNMP interface not removed: {e}", d.mac);
        }
    }
    sqlx::query("UPDATE devices SET templates = '', linked_at = NULL, linked_by = NULL WHERE mac = $1")
        .bind(&d.mac).execute(pool).await.map_err(|e| e.to_string())?;
    log_event(pool, &d.mac, "unlinked", by, json!({"hostid": hostid})).await;
    Ok(format!("✅ Unlink {} แล้ว โดย {by} · Zabbix หยุดมอนิเตอร์ (host ยังอยู่บนแผนที่ในสถานะยังไม่ link)", d.label()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_plan_follows_the_profile() {
        assert_eq!(plan("", "", "", false), LinkPlan { templates: vec![ARP_TEMPLATE], agent: false, snmp: false });
        let p = plan("22/tcp,10050/tcp", "Linux 5.X", "Dell", false);
        assert_eq!(p.templates, vec![ARP_TEMPLATE, "Linux by Zabbix agent"]);
        assert!(p.agent);
        assert_eq!(plan("3389/tcp,10050/tcp", "Microsoft Windows 11", "", false).templates[1], "Windows by Zabbix agent");
        // SNMP only with SNMPv3 credentials on the host (no v1/v2c guessing)
        assert_eq!(plan("161/udp", "Cisco IOS 15", "Cisco Systems", false).templates, vec![ARP_TEMPLATE]);
        assert_eq!(plan("161/udp", "Cisco IOS 15", "Cisco Systems", true).templates, vec![ARP_TEMPLATE, "Cisco IOS by SNMP"]);
        assert_eq!(plan("161/udp", "", "HP", true).templates, vec![ARP_TEMPLATE, "Generic by SNMP"]);
    }

    #[test]
    fn only_device_network_values_are_kept() {
        assert_eq!(norm_mac("AA:BB:cc:dd:ee:ff").as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        assert!(norm_mac("aa-bb-cc-dd-ee-ff").is_none());
        assert_eq!(norm_ip("192.168.100.120"), "192.168.100.120");
        assert_eq!(norm_ip("192.168.100.1"), ""); // NORAS itself
        assert_eq!(norm_ip("192.168.100.2"), ""); // the switch
        assert_eq!(norm_ip("192.168.10.120"), ""); // the old eno50 network
        assert_eq!(norm_ip("172.18.144.5"), "");
        assert_eq!(clean("Cisco <script>\"x\"", 50), "Cisco scriptx");
    }

    #[test]
    fn names_show_the_link_state() {
        let d = Device { mac: "aa:bb:cc:dd:ee:ff".into(), ip: "192.168.100.101".into(), hostname: "".into(), vendor: "Dell".into(),
            os_guess: "Linux 5.X".into(), open_ports: "22/tcp".into(), online: true, first_seen: Utc::now(), last_seen: Utc::now(),
            profiled_at: None, zabbix_hostid: None, zabbix_host: None, templates: "".into(), linked_at: None, linked_by: None };
        assert_eq!(d.visible_name(false), "❗ ยังไม่ link · Dell (192.168.100.101)");
        assert_eq!(d.visible_name(true), "Dell (192.168.100.101)");
        assert_eq!(d.zabbix_name(), "dev-aabbccddeeff");
        assert_eq!(d.icon(), "Server_(64)");
    }
}
