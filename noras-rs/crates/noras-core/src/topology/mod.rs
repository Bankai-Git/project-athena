//! Draw the switches' neighbours on the Zabbix map and record them in NetBox (2026-11-26).
//!
//! Zabbix collects the neighbours (template "NORAS Neighbors by SNMP", item `noras.neighbors` =
//! JSON [{proto, local_port, name, remote_port, ip, platform}]). Every TOPOLOGY_SYNC_SECONDS Core
//! asks Zabbix to walk CDP/LLDP now, then syncs; a link-up syslog wakes it at once. Map "Local
//! network": each neighbour gets an element next to its switch and a link "local ⇄ remote"; a gone
//! neighbour's link turns grey and dashed; nothing is deleted. NetBox: device (role "Discovered"),
//! both interfaces, the cable and the primary IPv4.
use crate::http;
use crate::integrations::zabbix_api::{ZabbixApiClient, ZabbixApiError};
use noras_common::{head, pyjson};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};

pub const NEIGHBOR_KEY: &str = "noras.neighbors";
pub const LINK_UP: &str = "00AA00";
pub const LINK_GONE: &str = "AAAAAA";
pub const GONE_MARK: &str = " (ไม่พบล่าสุด)";
const LONG: [(&str, &str); 5] = [("Te", "TenGigabitEthernet"), ("Tw", "TwoGigabitEthernet"), ("Gi", "GigabitEthernet"), ("Fa", "FastEthernet"), ("Po", "Port-channel")];

fn t(v: &Value, k: &str) -> String {
    pyjson::as_text(v.get(k))
}

/// Gi2/0/1 -> GigabitEthernet2/0/1 (NetBox interface names).
pub fn long_port(name: &str) -> String {
    for (short, full) in LONG {
        if let Some(rest) = name.strip_prefix(short) {
            if rest.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                return format!("{full}{rest}");
            }
        }
    }
    name.to_string()
}

pub fn short_name(name: &str) -> String {
    static DOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)\..*$").unwrap());
    DOT.replace(name, "").trim().to_lowercase()
}

pub fn icon_for(platform: &str) -> &'static str {
    let p = platform.to_lowercase();
    let any = |ws: &[&str]| ws.iter().any(|w| p.contains(w));
    if any(&["aironet", "ap software", " air-", "access point"]) {
        "Satellite_antenna_(64)" // this Zabbix has no access-point icon
    } else if any(&["isr", "router", "asr", " c8", "c1100"]) {
        "Router_symbol_(64)"
    } else if any(&["ws-c", "catalyst", "switch", "c9200", "c9300"]) {
        "Switch_(64)"
    } else {
        "Network_(64)"
    }
}

fn host_of(el: &Value) -> String {
    if t(el, "elementtype") != "0" {
        return String::new();
    }
    el.get("elements").and_then(Value::as_array).and_then(|a| a.first()).map(|e| t(e, "hostid")).unwrap_or_default()
}

fn label_name(el: &Value) -> String {
    short_name(t(el, "label").split('\n').next().unwrap_or(""))
}

/// The map element of a neighbour: its Zabbix host, or an image whose label starts with its name.
pub fn find_element<'a>(selements: &'a [Value], neighbor: &Value, hostid: Option<&str>) -> Option<&'a Value> {
    if let Some(h) = hostid.filter(|h| !h.is_empty()) {
        if let Some(el) = selements.iter().find(|e| host_of(e) == h) {
            return Some(el);
        }
    }
    let want = short_name(&t(neighbor, "name"));
    selements.iter().find(|e| t(e, "elementtype") == "4" && label_name(e) == want)
}

/// Zabbix host of a neighbour: same IP on an interface, else same host/visible name.
pub fn match_host(hosts: &[Value], neighbor: &Value) -> Option<String> {
    let ip = pyjson::text_or_empty(neighbor, "ip");
    let name = short_name(&pyjson::text_or_empty(neighbor, "name"));
    if !ip.is_empty() {
        for h in hosts {
            if h.get("interfaces").and_then(Value::as_array).into_iter().flatten().any(|i| t(i, "ip") == ip) {
                return Some(t(h, "hostid"));
            }
        }
    }
    if !name.is_empty() {
        for h in hosts {
            if name == short_name(&t(h, "host")) || name == short_name(&t(h, "name")) {
                return Some(t(h, "hostid"));
            }
        }
    }
    None
}

fn int(v: &Value, k: &str) -> i64 {
    t(v, k).parse().unwrap_or(0)
}

/// Elements to add for neighbours not yet on the map: [(key, element)].
pub fn plan_new_elements(selements: &[Value], switches: &[Value], hosts: &[Value], icons: &Map<String, Value>) -> Vec<(String, Value)> {
    let mut new: Vec<(String, Value)> = Vec::new();
    for sw in switches {
        let Some(anchor) = selements.iter().find(|e| host_of(e) == t(sw, "hostid")) else { continue };
        let mut slot = 0i64;
        for n in sw["neighbors"].as_array().into_iter().flatten() {
            let hostid = match_host(hosts, n);
            if find_element(selements, n, hostid.as_deref()).is_some() || new.iter().any(|(k, _)| *k == short_name(&t(n, "name"))) {
                continue;
            }
            let x = (int(anchor, "x") - 260 + slot * 130).max(20);
            let y = int(anchor, "y") + 170 + (slot / 6) * 130;
            slot += 1;
            let platform = pyjson::text_or_empty(n, "platform");
            let icon = icons.get(icon_for(&platform)).filter(|v| !v.is_null()).or_else(|| icons.get("Network_(64)")).cloned().unwrap_or(Value::Null);
            let el = match &hostid {
                Some(h) => json!({"elementtype": 0, "elements": [{"hostid": h}], "iconid_off": icon, "label": "{HOST.NAME}\n{HOST.CONN}", "x": x, "y": y}),
                None => {
                    let mut label = t(n, "name");
                    if !platform.is_empty() {
                        label += &format!("\n{}", head(&platform, 40));
                    }
                    let ip = pyjson::text_or_empty(n, "ip");
                    if !ip.is_empty() {
                        label += &format!("\n{ip}");
                    }
                    json!({"elementtype": 4, "iconid_off": icon, "label": label, "x": x, "y": y})
                }
            };
            new.push((short_name(&t(n, "name")), el));
        }
    }
    new
}

/// Links this job owns: '⇄' in the label, except the NORAS downlink, which `crate::downlink`
/// keeps from the host's own CDP/LLDP view (2026-11-30).
fn ours(label: &str) -> bool {
    label.contains('⇄') && !label.starts_with(crate::downlink::LABEL_PREFIX)
}

/// Drop each switch's neighbour that is the NORAS host on the downlink (its CDP name differs from
/// the "Zabbix server" host, so it was drawn a second time, found 2026-11-30). The neighbour is
/// recognised by the "Downlink · <iface> ⇄ <port>" link on that switch's element.
pub fn drop_downlink(switches: &mut [Value], selements: &[Value], links: &[Value]) -> usize {
    let mut dropped = 0;
    for sw in switches.iter_mut() {
        let Some(sw_id) = selements.iter().find(|e| host_of(e) == t(sw, "hostid")).map(|e| t(e, "selementid")) else { continue };
        let downlinks: Vec<String> = links.iter()
            .filter(|l| t(l, "label").starts_with(crate::downlink::LABEL_PREFIX) && (t(l, "selementid1") == sw_id || t(l, "selementid2") == sw_id))
            .map(|l| t(l, "label")).collect();
        if downlinks.is_empty() {
            continue;
        }
        let Some(ns) = sw.get_mut("neighbors").and_then(Value::as_array_mut) else { continue };
        let before = ns.len();
        ns.retain(|n| {
            let pair = format!("{} ⇄ {}", t(n, "remote_port"), t(n, "local_port"));
            !downlinks.iter().any(|l| l.find(&pair).map(|i| matches!(l[i + pair.len()..].chars().next(), None | Some(' '))).unwrap_or(false))
        });
        dropped += before - ns.len();
    }
    dropped
}

fn pair_of(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.into(), b.into()) } else { (b.into(), a.into()) }
}

/// All links after the sync and whether anything changed. Only '⇄' links are ours (not the downlink).
pub fn plan_links(selements: &[Value], links: &[Value], switches: &[Value], hosts: &[Value]) -> (Vec<Value>, bool) {
    let mut out: Vec<Value> = links.to_vec();
    let mut changed = false;
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for sw in switches {
        let Some(sw_el) = selements.iter().find(|e| host_of(e) == t(sw, "hostid")) else { continue };
        for n in sw["neighbors"].as_array().into_iter().flatten() {
            let Some(el) = find_element(selements, n, match_host(hosts, n).as_deref()) else { continue };
            let (a, b) = (t(sw_el, "selementid"), t(el, "selementid"));
            let set: BTreeSet<String> = [a.clone(), b.clone()].into();
            let remote = match pyjson::text_or_empty(n, "remote_port") { r if r.is_empty() => "?".to_string(), r => r };
            let label = format!("{} ⇄ {remote}", t(n, "local_port"));
            let pos = out.iter().position(|l| [t(l, "selementid1"), t(l, "selementid2")].into_iter().collect::<BTreeSet<_>>() == set);
            match pos {
                None => {
                    out.push(json!({"selementid1": sw_el["selementid"], "selementid2": el["selementid"], "drawtype": 0, "color": LINK_UP, "label": label}));
                    changed = true;
                }
                Some(i) => {
                    let l = &mut out[i];
                    if ours(&t(l, "label")) && (t(l, "label") != label || t(l, "color") != LINK_UP || t(l, "drawtype") != "0") {
                        l["label"] = json!(label);
                        l["color"] = json!(LINK_UP);
                        l["drawtype"] = json!(0);
                        changed = true;
                    }
                }
            }
            seen.insert(pair_of(&a, &b));
        }
    }
    for link in out.iter_mut() {
        let pair = pair_of(&t(link, "selementid1"), &t(link, "selementid2"));
        let label = t(link, "label");
        if ours(&label) && !seen.contains(&pair) && link.get("linkid").is_some() && !label.ends_with(GONE_MARK) {
            link["label"] = json!(format!("{label}{GONE_MARK}"));
            link["color"] = json!(LINK_GONE);
            link["drawtype"] = json!(2);
            changed = true;
        }
    }
    (out, changed)
}

fn clean_element(el: &Value) -> Value {
    Value::Object(el.as_object().cloned().unwrap_or_default().into_iter().filter(|(k, _)| k != "sysmapid" && k != "permission").collect())
}

pub(crate) fn clean_link(link: &Value) -> Value {
    let mut out = Map::new();
    // Zabbix 7.0 replaces all links on update and refuses "linkid" (found 2026-11-30)
    for k in ["selementid1", "selementid2", "drawtype", "color", "label"] {
        if let Some(v) = link.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    if let Some(trs) = link.get("linktriggers").and_then(Value::as_array).filter(|a| !a.is_empty()) {
        out.insert("linktriggers".into(), Value::Array(trs.iter().map(|tr| json!({"triggerid": tr.get("triggerid"), "drawtype": tr.get("drawtype"), "color": tr.get("color")})).collect()));
    }
    Value::Object(out)
}

#[derive(Clone)]
pub struct NetBoxClient {
    url: String,
    token: String,
}

impl NetBoxClient {
    pub fn new(url: &str, token: &str) -> Self {
        Self { url: url.trim_end_matches('/').to_string(), token: token.to_string() }
    }

    pub async fn request(&self, method: &str, path: &str, body: Option<Value>) -> anyhow::Result<Value> {
        let url = format!("{}/api/{}", self.url, path.trim_start_matches('/'));
        let m = reqwest::Method::from_bytes(method.as_bytes())?;
        let mut req = http::client().request(m, url).timeout(http::secs(15.0))
            .header("Authorization", format!("Bearer {}", self.token)).header("Content-Type", "application/json").header("Accept", "application/json");
        if let Some(b) = body {
            req = req.body(b.to_string());
        }
        let r = req.send().await?;
        if !r.status().is_success() {
            anyhow::bail!("HTTPError {}", r.status().as_u16());
        }
        let raw = r.bytes().await?;
        Ok(if raw.is_empty() { Value::Null } else { serde_json::from_slice(&raw)? })
    }

    pub async fn first(&self, path: &str, query: &[(&str, String)]) -> anyhow::Result<Option<Value>> {
        let q = {
            let mut s = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in query {
                s.append_pair(k, v);
            }
            s.append_pair("limit", "1");
            s.finish()
        };
        let res = self.request("GET", &format!("{path}?{q}"), None).await?;
        Ok(res.get("results").and_then(Value::as_array).and_then(|a| a.first()).cloned())
    }

    pub async fn get_or_create(&self, path: &str, query: &[(&str, String)], body: Value) -> anyhow::Result<Value> {
        match self.first(path, query).await? {
            Some(v) => Ok(v),
            None => self.request("POST", path, Some(body)).await,
        }
    }
}

pub fn slug(text: &str) -> String {
    static NON: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
    let s = head(NON.replace_all(&text.to_lowercase(), "-").trim_matches('-'), 100);
    if s.is_empty() { "unknown".into() } else { s }
}

/// Neighbour device, both interfaces and the cable in NetBox. Returns what was done.
pub async fn sync_netbox(nb: &NetBoxClient, switch_name: &str, n: &Value) -> anyhow::Result<String> {
    let Some(sw) = nb.first("dcim/devices/", &[("name__ie", switch_name.into())]).await? else { return Ok("switch not in NetBox".into()) };
    let name = t(n, "name");
    let mut done = Vec::new();
    let dev = match nb.first("dcim/devices/", &[("name__ie", name.clone())]).await? {
        Some(d) => d,
        None => {
            let platform = match pyjson::text_or_empty(n, "platform") { p if p.is_empty() => "unknown".to_string(), p => p };
            let maker_name = if platform.to_lowercase().contains("cisco") { "Cisco" } else { "Unknown" };
            let maker = nb.get_or_create("dcim/manufacturers/", &[("slug", slug(maker_name))], json!({"name": maker_name, "slug": slug(maker_name)})).await?;
            let model = head(platform.split_whitespace().last().unwrap_or("unknown"), 100);
            let dtype = nb.get_or_create("dcim/device-types/", &[("manufacturer_id", t(&maker, "id")), ("slug", slug(&model))],
                                         json!({"manufacturer": maker["id"], "model": model, "slug": slug(&model)})).await?;
            let role = nb.get_or_create("dcim/device-roles/", &[("slug", "discovered".into())], json!({"name": "Discovered", "slug": "discovered", "color": "9e9e9e"})).await?;
            let dev = nb.request("POST", "dcim/devices/", Some(json!({"name": name, "device_type": dtype["id"], "role": role["id"], "site": sw["site"]["id"],
                "status": "active", "comments": format!("Auto-discovered by N.O.R.A.S. ({}) on {switch_name} {}. Platform: {platform}.", pyjson::py_str(n.get("proto")), t(n, "local_port"))}))).await?;
            done.push("device");
            dev
        }
    };
    let local = long_port(&t(n, "local_port"));
    let remote = long_port(&match pyjson::text_or_empty(n, "remote_port") { r if r.is_empty() => "unknown".to_string(), r => r });
    let a = nb.get_or_create("dcim/interfaces/", &[("device_id", t(&sw, "id")), ("name", local.clone())], json!({"device": sw["id"], "name": local, "type": "other"})).await?;
    let b = nb.get_or_create("dcim/interfaces/", &[("device_id", t(&dev, "id")), ("name", remote.clone())], json!({"device": dev["id"], "name": remote, "type": "other"})).await?;
    let cabled = |x: &Value| x.get("cable").map(crate::analysis::sanitize::truthy).unwrap_or(false);
    if !cabled(&a) && !cabled(&b) {
        nb.request("POST", "dcim/cables/", Some(json!({"a_terminations": [{"object_type": "dcim.interface", "object_id": a["id"]}],
            "b_terminations": [{"object_type": "dcim.interface", "object_id": b["id"]}], "status": "connected",
            "description": format!("{} (N.O.R.A.S.)", pyjson::py_str(n.get("proto")))}))).await?;
        done.push("cable");
    }
    let ip = pyjson::text_or_empty(n, "ip");
    if !ip.is_empty() && !dev.get("primary_ip4").map(crate::analysis::sanitize::truthy).unwrap_or(false) {
        let addr = match nb.first("ipam/ip-addresses/", &[("address", ip.clone())]).await? {
            Some(a) => a,
            None => nb.request("POST", "ipam/ip-addresses/", Some(json!({"address": format!("{ip}/32"), "assigned_object_type": "dcim.interface",
                "assigned_object_id": b["id"], "status": "active", "description": format!("{name} (CDP/LLDP)")}))).await?,
        };
        if addr.get("assigned_object_id") == b.get("id") {
            nb.request("PATCH", &format!("dcim/devices/{}/", t(&dev, "id")), Some(json!({"primary_ip4": addr["id"]}))).await?;
            done.push("ip");
        }
    }
    Ok(if done.is_empty() { "unchanged".into() } else { done.join(", ") })
}

/// One writer at a time for the "Local network" map (topology job and device network).
pub static MAP_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub struct TopologyMapper {
    pub zabbix: ZabbixApiClient,
    pub netbox: Option<NetBoxClient>,
    pub map_name: String,
}

impl TopologyMapper {
    async fn switches(&self) -> Result<Vec<Value>, ZabbixApiError> {
        let items = self.zabbix.call("item.get", json!({"output": ["hostid", "lastvalue"], "filter": {"key_": NEIGHBOR_KEY}, "selectHosts": ["hostid", "host", "name"]})).await?;
        Ok(items.as_array().into_iter().flatten().map(|it| {
            let neighbors: Value = serde_json::from_str(&match pyjson::text_or_empty(it, "lastvalue") { v if v.is_empty() => "[]".into(), v => v }).unwrap_or(json!([]));
            let host = it.get("hosts").and_then(Value::as_array).and_then(|a| a.first()).cloned().unwrap_or(json!({}));
            let ns: Vec<Value> = neighbors.as_array().into_iter().flatten().filter(|n| n.is_object() && !pyjson::text_or_empty(n, "name").is_empty()).cloned().collect();
            json!({"hostid": t(it, "hostid"), "host": t(&host, "host"), "name": t(&host, "name"), "neighbors": ns})
        }).collect())
    }

    /// Ask Zabbix to walk CDP/LLDP on every switch right now (Core's token may do this).
    pub async fn check_now(&self) -> Result<usize, ZabbixApiError> {
        let items = self.zabbix.call("item.get", json!({"output": ["itemid"], "filter": {"key_": format!("{NEIGHBOR_KEY}.raw")}})).await?;
        let items = items.as_array().cloned().unwrap_or_default();
        if !items.is_empty() {
            self.zabbix.call("task.create", Value::Array(items.iter().map(|it| json!({"type": 6, "request": {"itemid": it["itemid"]}})).collect())).await?;
        }
        Ok(items.len())
    }

    async fn map_state(&self) -> Result<Option<Value>, ZabbixApiError> {
        let res = self.zabbix.call("map.get", json!({"output": ["sysmapid", "width", "height"], "filter": {"name": self.map_name},
                                                     "selectSelements": "extend", "selectLinks": "extend"})).await?;
        Ok(res.as_array().and_then(|a| a.first()).cloned())
    }

    pub async fn sync(&self) -> anyhow::Result<Value> {
        let _map = MAP_LOCK.lock().await; // the device network edits the same map (2026-11-30)
        let mut switches = self.switches().await?;
        let mut smap = self.map_state().await?;
        if let Some(m) = &smap {
            let empty = Vec::new();
            drop_downlink(&mut switches, m["selements"].as_array().unwrap_or(&empty), m.get("links").and_then(Value::as_array).unwrap_or(&empty));
        }
        let neighbors: usize = switches.iter().map(|s| s["neighbors"].as_array().map(|a| a.len()).unwrap_or(0)).sum();
        let mut result = json!({"switches": switches.len(), "neighbors": neighbors, "added": 0, "links_changed": false, "netbox": []});
        let Some(mut m) = smap.take() else { return Ok(result) };
        let has_links = m.get("links").and_then(Value::as_array).map(|a| !a.is_empty()).unwrap_or(false);
        if neighbors == 0 && !has_links {
            return Ok(result);
        }
        let hosts = self.zabbix.call("host.get", json!({"output": ["hostid", "host", "name"], "selectInterfaces": ["ip"]})).await?.as_array().cloned().unwrap_or_default();
        let mut names: BTreeSet<&str> = switches.iter().flat_map(|s| s["neighbors"].as_array().cloned().unwrap_or_default())
            .map(|n| icon_for(&pyjson::text_or_empty(&n, "platform"))).collect();
        names.insert("Network_(64)");
        let images = self.zabbix.call("image.get", json!({"output": ["imageid", "name"], "filter": {"name": names.into_iter().collect::<Vec<_>>()}})).await?;
        let icons: Map<String, Value> = images.as_array().into_iter().flatten().map(|i| (t(i, "name"), i["imageid"].clone())).collect();
        let selements = m["selements"].as_array().cloned().unwrap_or_default();
        let new = plan_new_elements(&selements, &switches, &hosts, &icons);
        let mut changed_any = !new.is_empty();
        if !new.is_empty() {
            let mut els: Vec<Value> = selements.iter().map(clean_element).collect();
            els.extend(new.iter().map(|(_, e)| e.clone()));
            self.zabbix.call("map.update", json!({"sysmapid": m["sysmapid"], "selements": els})).await?;
            result["added"] = json!(new.len());
            m = self.map_state().await?.ok_or_else(|| anyhow::anyhow!("map disappeared"))?;
        }
        let selements = m["selements"].as_array().cloned().unwrap_or_default();
        let links = m.get("links").and_then(Value::as_array).cloned().unwrap_or_default();
        let (links, changed) = plan_links(&selements, &links, &switches, &hosts);
        if changed {
            self.zabbix.call("map.update", json!({"sysmapid": m["sysmapid"], "links": links.iter().map(clean_link).collect::<Vec<_>>()})).await?;
            result["links_changed"] = json!(true);
            changed_any = true;
        }
        if let Some(nb) = &self.netbox {
            let mut notes = Vec::new();
            for sw in &switches {
                let swname = match t(sw, "name").split(' ').next().unwrap_or("") { "" => t(sw, "host"), s => s.to_string() };
                for n in sw["neighbors"].as_array().into_iter().flatten() {
                    let done = match sync_netbox(nb, &swname, n).await {
                        Ok(d) => d,
                        Err(e) => format!("failed ({})", e.to_string().split(' ').next().unwrap_or("Error")),
                    };
                    notes.push(json!(format!("{}: {done}", t(n, "name"))));
                }
            }
            result["netbox"] = Value::Array(notes);
        }
        if changed_any {
            tracing::info!("Topology: {result}");
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_icons() {
        assert_eq!(long_port("Gi2/0/1"), "GigabitEthernet2/0/1");
        assert_eq!(long_port("GigabitEthernet1/0/1"), "GigabitEthernet1/0/1");
        assert_eq!(short_name(" SW-2960S-01.lab.local "), "sw-2960s-01");
        assert_eq!(icon_for("cisco WS-C2960S-48TD-L"), "Switch_(64)");
        assert_eq!(icon_for("Cisco AIR-CAP2702I"), "Satellite_antenna_(64)");
        assert_eq!(slug("Cisco WS-C2960S!"), "cisco-ws-c2960s");
    }
    #[test]
    fn never_touches_the_downlink() {
        let l = vec![json!({"linkid": "2", "selementid1": "1", "selementid2": "2", "label": "Downlink · eno49 ⇄ Gi2/0/1 · VLAN 100", "color": "00AA00", "drawtype": "0"})];
        let (out, changed) = plan_links(&[], &l, &[], &[]);
        assert!(!changed);
        assert_eq!(out, l);
    }

    #[test]
    fn skips_the_noras_host_on_the_downlink() {
        let sel = vec![json!({"selementid": "1", "elementtype": "0", "elements": [{"hostid": "10"}]})];
        let links = vec![json!({"selementid1": "9", "selementid2": "1", "label": "Downlink · eno49 ⇄ Gi2/0/1 · VLAN 1"})];
        let mut sw = vec![json!({"hostid": "10", "neighbors": [
            {"name": "thanawut-ProLiant-DL360-Gen9", "local_port": "Gi2/0/1", "remote_port": "eno49"},
            {"name": "AP-1", "local_port": "Gi2/0/10", "remote_port": "eno49"},
            {"name": "AP-2", "local_port": "Gi2/0/2", "remote_port": "Gi0"}]})];
        assert_eq!(drop_downlink(&mut sw, &sel, &links), 1);
        let left: Vec<String> = sw[0]["neighbors"].as_array().unwrap().iter().map(|n| t(n, "name")).collect();
        assert_eq!(left, vec!["AP-1", "AP-2"]);
        let mut none = vec![json!({"hostid": "10", "neighbors": [{"name": "x", "local_port": "Gi2/0/1", "remote_port": "eno49"}]})];
        assert_eq!(drop_downlink(&mut none, &sel, &[]), 0);
    }

    #[test]
    fn plans_elements_and_links() {
        let sel = vec![json!({"selementid": "1", "elementtype": "0", "elements": [{"hostid": "10"}], "x": "400", "y": "100", "label": "{HOST.NAME}"})];
        let sw = vec![json!({"hostid": "10", "neighbors": [{"name": "AP-1.lab", "local_port": "Gi1/0/5", "remote_port": "Gi0", "ip": "10.0.0.9", "platform": "cisco AIR-AP2802I"}]})];
        let icons: Map<String, Value> = [("Satellite_antenna_(64)".to_string(), json!("7")), ("Network_(64)".to_string(), json!("1"))].into_iter().collect();
        let new = plan_new_elements(&sel, &sw, &[], &icons);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].1, json!({"elementtype": 4, "iconid_off": "7", "label": "AP-1.lab\ncisco AIR-AP2802I\n10.0.0.9", "x": 140, "y": 270}));
        let mut sel2 = sel.clone();
        sel2.push(json!({"selementid": "2", "elementtype": "4", "label": "AP-1.lab\nx"}));
        let (links, changed) = plan_links(&sel2, &[], &sw, &[]);
        assert!(changed);
        assert_eq!(links[0]["label"], "Gi1/0/5 ⇄ Gi0");
        let gone = vec![json!({"linkid": "5", "selementid1": "1", "selementid2": "3", "label": "Gi1/0/9 ⇄ Gi0", "color": LINK_UP, "drawtype": "0"})];
        let (links, changed) = plan_links(&sel2, &gone, &[], &[]);
        assert!(changed);
        assert_eq!(links[0]["label"], format!("Gi1/0/9 ⇄ Gi0{GONE_MARK}"));
    }
}
