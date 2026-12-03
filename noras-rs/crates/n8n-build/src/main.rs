//! Build the n8n workflow "N.O.R.A.S. · โครงสร้างโปรเจค" (n8n/workflows/noras-structure.json) and
//! the flowchart (flowchart.svg). Rust port (2026-11-30) of build_noras_structure.py/flowchart.py.
//!
//! The page http://localhost:5678/webhook/noras-structure is built from the LIVE system on every
//! request (n8n-inventory + HTTP probes). Curated here: the Thai roles, categories and lines in
//! n8n/workflows/structure-data.json, and the page script n8n/workflows/structure-page.js.
//! Run from the NORAS directory (or pass the workflows folder); re-import with n8n/workflows/import.sh.
mod flowchart;

use noras_common::pyjson;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

fn node_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn http_node(name: &str, url: &str, x: i64, y: i64) -> Value {
    json!({"id": node_id(), "name": name, "type": "n8n-nodes-base.httpRequest", "typeVersion": 4.2, "position": [x, y], "executeOnce": true,
           "alwaysOutputData": true, "onError": "continueRegularOutput",
           "parameters": {"url": url, "options": {"timeout": 8000, "response": {"response": {"fullResponse": true, "neverError": true, "responseFormat": "text"}}}}})
}

fn sticky(name: &str, x: i64, color: i64, width: i64, content: &str) -> Value {
    json!({"id": node_id(), "name": name, "type": "n8n-nodes-base.stickyNote", "typeVersion": 1, "position": [x, 80],
           "parameters": {"color": color, "width": width, "height": 420, "content": content}})
}

pub fn build(data: &Value, page_js: &str) -> Value {
    let s = |k: &str| data[k].as_str().unwrap_or("").to_string();
    let probes: Vec<Value> = data["probes"].as_array().cloned().unwrap_or_default();
    let mut js = page_js.to_string();
    let repl: Vec<(&str, Value)> = vec![
        ("__PROJECTS__", data["projects"].clone()), ("__SERVICES__", data["services"].clone()), ("__CATEGORIES__", data["categories"].clone()),
        ("__OUTSIDE__", data["outside"].clone()), ("__PSEUDO__", data["pseudo_projects"].clone()), ("__ROWS__", data["rows"].clone()), ("__ORG__", data["org"].clone()), ("__EDGES__", data["edges"].clone()), ("__FLOW__", data["flow"].clone()),
        ("__PROBES__", Value::Array(probes.iter().map(|p| json!([p[0], p[1]])).collect())),
        ("__INVENTORY_NODE__", json!(s("inventory_node"))), ("__WEBHOOK_NODE__", json!(s("webhook_node"))),
        ("__FLOWCHART__", json!(flowchart::svg())),
    ];
    for (key, value) in repl {
        js = js.replace(key, &pyjson::dumps(&value));
    }
    let mut nodes = vec![
        sticky("กลุ่ม · อ่านโครงสร้างจริง", -60, 7, 520, "## อ่านโครงสร้างจริง\nเปิดหน้า → อ่านทุก container ของ N.O.R.A.S. จาก Docker ผ่าน `n8n-inventory` (อ่านอย่างเดียว: สถานะ, health, เครือข่าย, พอร์ต) และตรวจ Typhoon, Discord, Zabbix agent บนเครื่อง\n\ncontainer ใหม่จะขึ้นในผังเองอัตโนมัติ"),
        sticky("กลุ่ม · SERVER UBUNTU 1", 500, 6, 520, "## กลุ่ม SERVER UBUNTU 1\n**AI และการวิเคราะห์** · `noras-server-ubuntu-1`\n\nollama · hermes · hermes-tools · hermes-cache-noras · hermes-cache-netbox\n\nn8n ตรวจ Hermes และ hermes-tools ทาง HTTP ส่วนตัวอื่นอ่านสถานะจาก Docker"),
        sticky("กลุ่ม · SERVER UBUNTU 2", 1060, 4, 1800, "## กลุ่ม SERVER UBUNTU 2\n**Core และแพลตฟอร์มข้อมูล** · `noras-server-ubuntu-2`\n\ncore · discord-bot · zabbix-server/web/agent2 · postgres · adminer · netbox (+worker, db, redis, redis-cache) · loki · fluent-bit · fluent-bit-mgmt · oxidized · prometheus · grafana"),
        sticky("กลุ่ม · สร้างหน้าผัง", 2900, 5, 520, "## สร้างหน้าผัง (ภาษาไทย)\nรวมข้อมูลจริงกับคำอธิบาย แล้วตอบกลับเป็นหน้าเว็บ\n\nเปิด: http://localhost:5678/webhook/noras-structure\n(ตาราง: `?view=table` · JSON สถานะ: `?view=status`)\n\nแก้ได้ที่ `n8n/workflows/structure-data.json` และ `structure-page.js` (สร้างด้วย n8n-build)"),
    ];
    let mut connections = Map::new();
    let mut link = |src: &str, dst: &str| {
        let e = connections.entry(src.to_string()).or_insert_with(|| json!({"main": [[]]}));
        e["main"][0].as_array_mut().unwrap().push(json!({"node": dst, "type": "main", "index": 0}));
    };
    let webhook = json!({"id": node_id(), "name": s("webhook_node"), "type": "n8n-nodes-base.webhook", "typeVersion": 2, "position": [-20, 300],
        "webhookId": "5d1f6c1e-6f43-4f1b-9a51-6e6f72617301", "parameters": {"httpMethod": "GET", "path": s("webhook_path"), "responseMode": "responseNode", "options": {}}});
    nodes.push(webhook);
    nodes.push(http_node(&s("inventory_node"), &s("inventory_url"), 220, 300));
    link(&s("webhook_node"), &s("inventory_node"));
    let mut prev = s("inventory_node");
    let (xs, mut count) = ([540, 1100], [0, 0]);
    for p in &probes {
        let (svc, name, url) = (p[0].as_str().unwrap_or(""), p[1].as_str().unwrap_or(""), p[2].as_str().unwrap_or(""));
        let g = if svc == "hermes" || svc == "hermes-tools" { 0 } else { 1 };
        nodes.push(http_node(name, url, xs[g] + count[g] * 220, 300));
        count[g] += 1;
        link(&prev, name);
        prev = name.to_string();
    }
    nodes.push(json!({"id": node_id(), "name": "สร้างหน้าผัง", "type": "n8n-nodes-base.code", "typeVersion": 2, "position": [2960, 300],
                      "parameters": {"mode": "runOnceForAllItems", "jsCode": js}}));
    nodes.push(json!({"id": node_id(), "name": "ส่งหน้าเว็บกลับ", "type": "n8n-nodes-base.respondToWebhook", "typeVersion": 1.1, "position": [3200, 300],
        "parameters": {"respondWith": "text", "responseBody": "={{ $json.html }}", "options": {"responseHeaders": {"entries": [
            {"name": "Content-Type", "value": "={{ $json.ctype }}"}, {"name": "Cache-Control", "value": "no-store"}]}}}}));
    link(&prev, "สร้างหน้าผัง");
    link("สร้างหน้าผัง", "ส่งหน้าเว็บกลับ");
    // POST on the same path saves the editor drawing (2026-12-02): the page is CSP-sandboxed
    // by n8n, so it has no localStorage; the drawing goes to the workflow's static data.
    nodes.push(json!({"id": node_id(), "name": "รับการแก้ไขผัง", "type": "n8n-nodes-base.webhook", "typeVersion": 2, "position": [2720, 560],
        "webhookId": "5d1f6c1e-6f43-4f1b-9a51-6e6f72617302", "parameters": {"httpMethod": "POST", "path": s("webhook_path"), "responseMode": "responseNode", "options": {}}}));
    nodes.push(json!({"id": node_id(), "name": "บันทึกการแก้ไขผัง", "type": "n8n-nodes-base.code", "typeVersion": 2, "position": [2960, 560],
        "parameters": {"mode": "runOnceForAllItems", "jsCode": s("editor_save_js")}}));
    nodes.push(json!({"id": node_id(), "name": "ตอบผลการบันทึก", "type": "n8n-nodes-base.respondToWebhook", "typeVersion": 1.1, "position": [3200, 560],
        "parameters": {"respondWith": "json", "responseBody": "={{ $json }}", "options": {}}}));
    link("รับการแก้ไขผัง", "บันทึกการแก้ไขผัง");
    link("บันทึกการแก้ไขผัง", "ตอบผลการบันทึก");
    json!({"id": s("workflow_id"), "name": "N.O.R.A.S. · โครงสร้างโปรเจค", "nodes": nodes, "connections": connections,
           "settings": {"executionOrder": "v1", "saveDataSuccessExecution": "none"}, "active": false, "pinData": {}})
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "n8n/workflows".into()));
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_else(|e| panic!("{}: {e} (run from the NORAS directory)", dir.join(f).display()));
    let mut data: Value = serde_json::from_str(&read("structure-data.json")).expect("structure-data.json is not JSON");
    data["editor_save_js"] = json!(read("editor-save.js"));
    // canvas-client.js (line jumps + editor, 2026-12-02) is embedded as a JS string literal
    let page = read("structure-page.js").replace("__EDITOR_JS__", &pyjson::dumps(&json!(read("canvas-client.js"))));
    let wf = build(&data, &page);
    std::fs::write(dir.join("noras-structure.json"), pyjson::dumps_opts(&wf, false, Some(2), None) + "\n").expect("write");
    std::fs::write(dir.join("flowchart.svg"), flowchart::svg()).expect("write");
    println!("{}", dir.join("noras-structure.json").display());
}
