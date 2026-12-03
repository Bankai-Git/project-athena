//! Zabbix skill board (idempotent, user decision 2026-11-27). Host "Hermes Skills" (hermes-skills,
//! group NORAS/Learning) is filled by Core every 5 minutes with the Zabbix sender: LLD
//! noras.skills.discovery, per skill status/age/info, board items; trigger prototype "not
//! certified"; host menu "NORAS -> Manage skills (Admin)"; dashboard "N.O.R.A.S. Skills".
use crate::zbx::{id0, merge, Api};
use anyhow::Result;
use serde_json::{json, Value};

const GROUP: &str = "NORAS/Learning";
const HOST: &str = "hermes-skills";
const NAME: &str = "Hermes Skills";
const DASHBOARD: &str = "N.O.R.A.S. Skills";

fn trap() -> Value {
    json!({"type": 2, "trapper_hosts": "core"})
}

fn upsert(api: &Api, kind: &str, idkey: &str, filter: Value, obj: Value, extra: Value) -> Result<String> {
    if let Some(id) = api.one(&format!("{kind}.get"), filter, idkey)? {
        api.call(&format!("{kind}.update"), merge(&obj, &json!({idkey: id})))?;
        return Ok(id);
    }
    Ok(id0(&api.call(&format!("{kind}.create"), merge(&obj, &extra))?, &format!("{idkey}s")))
}

fn w(kind: &str, name: &str, x: i64, y: i64, width: i64, height: i64, fields: Value) -> Value {
    json!({"type": kind, "name": name, "x": x, "y": y, "width": width, "height": height, "view_mode": 0, "fields": fields})
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let tag = json!([{"tag": "component", "value": "skill"}]);
    let gid = api.group("hostgroup", GROUP)?;
    let hostid = upsert(&api, "host", "hostid", json!({"filter": {"host": HOST}}),
        json!({"name": NAME, "groups": [{"groupid": gid}], "description": "What Hermes learned (schema learning). Pushed by Core every 5 minutes.", "tags": tag}),
        json!({"host": HOST}))?;
    let vmid = upsert(&api, "valuemap", "valuemapid", json!({"hostids": [hostid], "filter": {"name": "Skill status"}}),
        json!({"mappings": [{"value": "1", "newvalue": "✅ รับรองแล้ว"}, {"value": "2", "newvalue": "⚠️ รอสอบ/รอรับรอง"}, {"value": "3", "newvalue": "❌ ไม่ผ่านการรับรอง"},
                            {"value": "4", "newvalue": "🔄 กำลังเรียน/อัปเดต"}, {"value": "5", "newvalue": "⏳ รออัปเดต"}]}),
        json!({"hostid": hostid, "name": "Skill status"}))?;
    let mut items = std::collections::HashMap::new();
    for (key, name, vtype) in [("noras.skills.total", "Skills: total", 3), ("noras.skills.certified", "Skills: certified", 3),
                               ("noras.skills.queued", "Skills: update queued", 3), ("noras.learning.current", "Learning: now", 4),
                               ("noras.learning.last_exam", "Learning: last exam", 4), ("noras.skills.board", "Skills: board", 4)] {
        let id = upsert(&api, "item", "itemid", json!({"hostids": [hostid], "filter": {"key_": key}}),
            merge(&trap(), &json!({"name": name, "value_type": vtype, "history": "365d", "trends": if vtype == 3 { "365d" } else { "0" }, "tags": tag})),
            json!({"hostid": hostid, "key_": key}))?;
        items.insert(key, id);
    }
    let rule = upsert(&api, "discoveryrule", "itemid", json!({"hostids": [hostid], "filter": {"key_": "noras.skills.discovery"}}),
        merge(&trap(), &json!({"name": "Skills discovery", "lifetime_type": 2, "enabled_lifetime_type": 2,
                               "description": "Core sends the list of live skills; a deleted skill disappears at once."})),
        json!({"hostid": hostid, "key_": "noras.skills.discovery"}))?;
    let ptags = json!([{"tag": "component", "value": "skill"}, {"tag": "skill", "value": "{#SKILL}"}, {"tag": "device", "value": "{#DEVICE}"},
                       {"tag": "class", "value": "{#DEVCLASS}"}, {"tag": "layer", "value": "{#LAYER}"}, {"tag": "kind", "value": "{#KIND}"}]);
    for (key, name, vtype, extra) in [("noras.skill.status[{#SKILL}]", "Skill {#SKILL}: status", 3, json!({"valuemapid": vmid})),
                                      ("noras.skill.age[{#SKILL}]", "Skill {#SKILL}: days learned", 3, json!({"units": " วัน"})),
                                      ("noras.skill.info[{#SKILL}]", "Skill {#SKILL}: card", 4, json!({}))] {
        upsert(&api, "itemprototype", "itemid", json!({"discoveryids": [rule], "filter": {"key_": key}}),
            merge(&merge(&trap(), &json!({"name": name, "value_type": vtype, "history": "365d", "trends": if vtype == 3 { "365d" } else { "0" }, "tags": ptags})), &extra),
            json!({"hostid": hostid, "ruleid": rule, "key_": key}))?;
    }
    let tdesc = "Skill {#SKILL} ไม่ผ่านการรับรองจาก Typhoon";
    upsert(&api, "triggerprototype", "triggerid", json!({"discoveryids": [rule], "filter": {"description": tdesc}}),
        json!({"priority": 1, "expression": format!("last(/{HOST}/noras.skill.status[{{#SKILL}}])=3"),
               "comments": "Typhoon judged the skill not practical, current or reliable against the pages Hermes read. It is re-learned on a later night; an admin can also update it now (Manage skills).",
               "tags": tag}), json!({"description": tdesc}))?;
    let script = json!({"name": "Manage skills (Admin)", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1, "groupid": gid,
        "url": "http://127.0.0.1:8000/skills", "description": "Skill cards; update one skill or a whole category, or delete a skill. Needs a Zabbix Super admin password."});
    match api.one("script.get", json!({"filter": {"name": "Manage skills (Admin)"}}), "scriptid")? {
        Some(s) => api.call("script.update", merge(&script, &json!({"scriptid": s})))?,
        None => api.call("script.create", script)?,
    };
    let text_item = |name: &str, key: &str, x: i64, y: i64, width: i64, height: i64| {
        w("plaintext", name, x, y, width, height, json!([{"type": 4, "name": "itemids.0", "value": items[key]}, {"type": 0, "name": "show_lines", "value": 1}]))
    };
    let base = vec![
        text_item("กำลังเรียนอยู่", "noras.learning.current", 0, 0, 36, 2),
        text_item("สอบล่าสุด", "noras.learning.last_exam", 36, 0, 36, 2),
        text_item("รายการ skill (สถานะ | ชื่อ | อุปกรณ์ | Class | Layer | สร้าง)", "noras.skills.board", 0, 2, 72, 6),
        w("problems", "Skill ที่ไม่ผ่านการรับรอง", 0, 8, 36, 4, json!([{"type": 3, "name": "hostids.0", "value": hostid}])),
        w("url", "จัดการ skill (Admin)", 36, 8, 36, 4, json!([{"type": 1, "name": "url", "value": "http://127.0.0.1:8000/skills"}])),
    ];
    let navigator = w("itemnavigator", "Skills ตามหมวด (คลิกชื่อ → History เพื่อดูการ์ดเต็ม)", 0, 12, 72, 8, json!([
        {"type": 3, "name": "hostids.0", "value": hostid}, {"type": 1, "name": "items.0", "value": "*status*"},
        {"type": 0, "name": "group_by.0.attribute", "value": 3}, {"type": 1, "name": "group_by.0.tag_name", "value": "class"},
        {"type": 0, "name": "group_by.1.attribute", "value": 3}, {"type": 1, "name": "group_by.1.tag_name", "value": "layer"}]));
    let did = api.one("dashboard.get", json!({"filter": {"name": DASHBOARD}}), "dashboardid")?;
    let save = |widgets: Vec<Value>| -> Result<()> {
        let dash = json!({"name": DASHBOARD, "display_period": 60, "auto_start": 0, "private": 0, "pages": [{"widgets": widgets}]});
        match &did {
            Some(d) => api.call("dashboard.update", merge(&dash, &json!({"dashboardid": d})))?,
            None => api.call("dashboard.create", dash)?,
        };
        Ok(())
    };
    let mut all = base.clone();
    all.push(navigator);
    let note = match save(all) {
        Ok(()) => "with the item navigator".to_string(),
        // older/newer widget field names: keep the dashboard without it
        Err(e) => {
            save(base)?;
            format!("without the item navigator ({})", noras_common::head(&e.to_string(), 120))
        }
    };
    println!("{NAME}: items, discovery, trigger prototype, menu 'NORAS -> Manage skills (Admin)' and dashboard '{DASHBOARD}' ready {note}");
    Ok(())
}
