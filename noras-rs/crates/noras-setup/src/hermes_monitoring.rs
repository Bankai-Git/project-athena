//! Monitor the Zabbix <-> Hermes Agent connection and show it on "Global view" (idempotent).
//! Host "Hermes Agent" (group "CONTAINER · SERVER UBUNTU 1"): hermes.api.health (2 Up / 1 Problem
//! / 0 Down), TCP connect time to :8642, dashboard :9119; triggers; a "Global view" row.
use crate::zbx::{id0, merge, text, without, Api};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const GROUP: &str = "CONTAINER · SERVER UBUNTU 1";
const HOST: &str = "hermes-agent";
const NAME: &str = "Hermes Agent";
const K_HEALTH: &str = "hermes.api.health";
const K_PERF: &str = "net.tcp.service.perf[tcp,hermes,8642]";
const K_DASH: &str = "net.tcp.service[tcp,hermes,9119]";
const TITLE: &str = "Zabbix ↔ Hermes Agent";
const HEALTH_JS: &str = "var d; try { d = JSON.parse(value); } catch (e) { return 0; } if (typeof d !== 'object' || d === null) return 0; return d.status === 'ok' ? 2 : 1;";
const GREEN: &str = "43A047";
const YELLOW: &str = "FDD835";
const RED: &str = "E53935";

fn item_widget(name: &str, x: i64, w: i64, row: i64, iid: &str, thresholds: &[(&str, &str)], decimals: i64) -> Value {
    let mut fields = vec![json!({"type": 4, "name": "itemid.0", "value": iid}),
        json!({"type": 0, "name": "show.0", "value": 1}), json!({"type": 0, "name": "show.1", "value": 2}),
        json!({"type": 0, "name": "desc_size", "value": 10}), json!({"type": 0, "name": "value_size", "value": 24}),
        json!({"type": 0, "name": "decimal_size", "value": 24}), json!({"type": 0, "name": "units_size", "value": 18}),
        json!({"type": 0, "name": "decimal_places", "value": decimals})];
    for (n, (color, value)) in thresholds.iter().enumerate() {
        fields.push(json!({"type": 1, "name": format!("thresholds.{n}.color"), "value": color}));
        fields.push(json!({"type": 1, "name": format!("thresholds.{n}.threshold"), "value": value}));
    }
    json!({"type": "item", "name": name, "x": x, "y": row, "width": w, "height": 4, "view_mode": 0, "fields": fields})
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let group = api.group("hostgroup", GROUP)?;
    // Webhook/Grafana users may read the group, so its alerts reach Core too.
    let ug = api.call("usergroup.get", json!({"output": ["usrgrpid"], "filter": {"name": "NORAS read-only"}, "selectHostGroupRights": "extend"}))?;
    if let Some(g) = ug.get(0) {
        let mut rights: BTreeMap<String, String> = g["hostgroup_rights"].as_array().into_iter().flatten().map(|r| (text(r, "id"), text(r, "permission"))).collect();
        rights.insert(group.clone(), "2".into());
        api.call("usergroup.update", json!({"usrgrpid": g["usrgrpid"], "hostgroup_rights": rights.iter().map(|(k, v)| json!({"id": k, "permission": v})).collect::<Vec<_>>()}))?;
    }
    let body = json!({"host": HOST, "name": NAME, "groups": [{"groupid": group}],
        "description": "Hermes Agent sub-container (SERVER UBUNTU 1). Checked from zabbix-server over noras_observability: API :8642 and dashboard :9119."});
    let hostid = match api.one("host.get", json!({"filter": {"host": HOST}}), "hostid")? {
        Some(h) => {
            api.call("host.update", merge(&body, &json!({"hostid": h})))?;
            h
        }
        None => id0(&api.call("host.create", body)?, "hostids"),
    };
    if api.one("valuemap.get", json!({"hostids": [hostid], "filter": {"name": "Up/Down"}}), "valuemapid")?.is_none() {
        api.call("valuemap.create", json!({"hostid": hostid, "name": "Up/Down", "mappings": [{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Up"}]}))?;
    }
    let vmid = api.one("valuemap.get", json!({"hostids": [hostid], "filter": {"name": "Up/Down"}}), "valuemapid")?.unwrap_or_default();
    let smid = crate::internet::valuemap(&api, &hostid, "Hermes status",
        json!([{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Problem"}, {"value": "2", "newvalue": "Up"}]))?;
    let items = vec![
        json!({"key_": K_HEALTH, "name": "Hermes API", "type": 19, "value_type": 3, "url": "http://hermes:8642/health", "timeout": "5s", "status_codes": "200", "valuemapid": smid,
               "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                                 {"type": 21, "params": HEALTH_JS, "error_handler": 0, "error_handler_params": ""}]}),
        json!({"key_": K_PERF, "name": "Response time", "type": 3, "value_type": 0, "units": "s"}),
        json!({"key_": K_DASH, "name": "Dashboard", "type": 3, "value_type": 3, "valuemapid": vmid}),
    ];
    let mut itemid: BTreeMap<String, String> = BTreeMap::new();
    for it in items {
        let it = merge(&it, &json!({"delay": "30s", "tags": [{"tag": "component", "value": "hermes"}, {"tag": "scope", "value": "availability"}]}));
        let key = text(&it, "key_");
        let iid = match api.one("item.get", json!({"hostids": [hostid], "filter": {"key_": key}}), "itemid")? {
            Some(i) => {
                api.call("item.update", merge(&without(&it, &["key_", "type", "value_type"]), &json!({"itemid": i})))?;
                i
            }
            None => id0(&api.call("item.create", merge(&it, &json!({"hostid": hostid})))?, "itemids"),
        };
        itemid.insert(key, iid);
    }
    let triggers = [
        ("Hermes Agent API unreachable from Zabbix", 4, format!("max(/{HOST}/{K_HEALTH},2m)=0 or nodata(/{HOST}/{K_HEALTH},2m)=1")),
        ("Hermes Agent API reports a problem", 2, format!("last(/{HOST}/{K_HEALTH})=1")),
        ("Hermes Agent API slow (TCP connect > 1 s)", 2, format!("min(/{HOST}/{K_PERF},5m)>1")),
        ("Hermes Agent dashboard down", 2, format!("max(/{HOST}/{K_DASH},2m)=0")),
    ];
    for (desc, prio, expr) in triggers {
        if api.one("trigger.get", json!({"hostids": [hostid], "filter": {"description": desc}}), "triggerid")?.is_none() {
            api.call("trigger.create", json!({"description": desc, "priority": prio, "expression": expr, "tags": [{"tag": "component", "value": "hermes"}]}))?;
        }
    }
    // ---- Global view: one row "Zabbix ↔ Hermes Agent" below the existing widgets.
    let dash = api.call("dashboard.get", json!({"output": "extend", "selectPages": "extend", "filter": {"name": "Global view"}}))?;
    let dash = dash.get(0).cloned().context("dashboard 'Global view' not found")?;
    let pages = dash["pages"].as_array().cloned().unwrap_or_default();
    let page = pages.first().cloned().context("Global view has no page")?;
    let ours = [TITLE, "Hermes API", "Hermes dashboard", "Hermes ·"];
    let keep: Vec<Value> = page["widgets"].as_array().into_iter().flatten().filter(|w| !ours.iter().any(|o| text(w, "name").starts_with(o))).cloned().collect();
    let row = keep.iter().map(|w| text(w, "y").parse::<i64>().unwrap_or(0) + text(w, "height").parse::<i64>().unwrap_or(0)).max().unwrap_or(0);
    let status = [(RED, "0"), (YELLOW, "1"), (GREEN, "2")];
    let updown = [(RED, "0"), (GREEN, "1")];
    let latency = [(RED, "0"), (GREEN, "0.000001"), (YELLOW, "1")];
    let mut widgets = keep.clone();
    widgets.push(item_widget("Hermes · API :8642", 0, 14, row, &itemid[K_HEALTH], &status, 0));
    widgets.push(item_widget("Hermes · Response", 14, 14, row, &itemid[K_PERF], &latency, 2));
    widgets.push(item_widget("Hermes · Web :9119", 28, 14, row, &itemid[K_DASH], &updown, 0));
    widgets.push(json!({"type": "svggraph", "name": format!("{TITLE} · Response time (1 h)"), "x": 42, "y": row, "width": 30, "height": 4, "view_mode": 0,
        "fields": [{"type": 0, "name": "ds.0.dataset_type", "value": 0}, {"type": 4, "name": "ds.0.itemids.0", "value": itemid[K_PERF]},
                   {"type": 1, "name": "ds.0.color.0", "value": GREEN}, {"type": 0, "name": "ds.0.width", "value": 2},
                   {"type": 1, "name": "time_period._reference", "value": "DASHBOARD._timeperiod"}, {"type": 0, "name": "legend", "value": 1},
                   {"type": 0, "name": "show_problems", "value": 1}, {"type": 1, "name": "problemhosts.0", "value": HOST}]}));
    let clean = |w: &Value| -> Value {
        let mut out = serde_json::Map::new();
        for k in ["type", "name", "x", "y", "width", "height", "view_mode", "fields", "widgetid"] {
            if let Some(v) = w.get(k) {
                out.insert(k.into(), v.clone());
            }
        }
        Value::Object(out)
    };
    let mut new_pages = vec![json!({"dashboard_pageid": page["dashboard_pageid"], "name": page["name"], "display_period": page["display_period"],
                                    "widgets": widgets.iter().map(clean).collect::<Vec<_>>()})];
    new_pages.extend(pages.iter().skip(1).map(|p| json!({"dashboard_pageid": p["dashboard_pageid"]})));
    api.call("dashboard.update", json!({"dashboardid": dash["dashboardid"], "pages": new_pages}))?;
    println!("host {NAME} ({hostid}) and Global view row '{TITLE}' configured");
    Ok(())
}
