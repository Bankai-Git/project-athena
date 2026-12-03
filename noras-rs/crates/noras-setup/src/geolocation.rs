//! Place the N.O.R.A.S. hosts on the Zabbix Geomap (idempotent). The location comes from
//! NORAS_GEO_LATLON ("13.9207,100.646"), else your own browser (a one-shot page on
//! http://127.0.0.1:8765 asks for its location), else NORAS_GEO_SOURCE=ip (ipinfo.io, city level).
use crate::zbx::{text, Api};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};

const HOSTS: [&str; 5] = ["Zabbix server", "noras-postgres", "netbox", "noras-loki", "oxidized"];
const ZOOM: i64 = 17;
const PORT: u16 = 8765;
const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>NORAS location</title>
<body style="font:18px sans-serif;max-width:640px;margin:40px auto">
<h2>ตำแหน่งเครื่อง N.O.R.A.S.</h2>
<p id="s">กำลังขอตำแหน่ง… กด <b>Allow / อนุญาต</b> ที่เบราว์เซอร์</p>
<script>
const s = document.getElementById('s');
navigator.geolocation.getCurrentPosition(p => {
  const c = p.coords;
  fetch('/location', {method: 'POST', headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({lat: c.latitude, lon: c.longitude, accuracy: c.accuracy})})
  .then(r => r.text()).then(t => { s.textContent = t; });
}, e => {
  s.textContent = 'ไม่ได้ตำแหน่ง: ' + e.message;
  fetch('/location', {method: 'POST', body: JSON.stringify({error: e.message})});
}, {enableHighAccuracy: true, timeout: 30000, maximumAge: 0});
</script>"#;

fn reply(s: &mut std::net::TcpStream, ctype: &str, text: &str) {
    let _ = write!(s, "HTTP/1.0 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n{text}", text.len());
}

fn from_browser(max_acc: f64) -> Result<(String, String, String)> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", PORT))?;
    println!("Open http://127.0.0.1:{PORT} in your browser and allow location access...");
    for conn in listener.incoming() {
        let mut s = conn?;
        let mut reader = BufReader::new(s.try_clone()?);
        let mut first = String::new();
        reader.read_line(&mut first)?;
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line.trim().is_empty() {
                break;
            }
            if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
        if first.starts_with("GET") {
            reply(&mut s, "text/html; charset=utf-8", PAGE);
            continue;
        }
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body)?;
        let data: Value = serde_json::from_slice(&body).unwrap_or(json!({"error": "bad answer"}));
        if let Some(e) = data.get("error") {
            reply(&mut s, "text/plain; charset=utf-8", &format!("ยกเลิก: {}", noras_common::pyjson::as_text(Some(e))));
            bail!("browser gave no location: {}", noras_common::pyjson::as_text(Some(e)));
        }
        let acc = data["accuracy"].as_f64().unwrap_or(f64::MAX);
        if acc > max_acc {
            reply(&mut s, "text/plain; charset=utf-8", &format!("ไม่ใช้: ความแม่นยำ ±{acc:.0} ม. หยาบเกิน {max_acc:.0} ม. (น่าจะมาจาก IP)"));
            bail!("accuracy ±{acc:.0} m is worse than {max_acc:.0} m; nothing changed");
        }
        reply(&mut s, "text/plain; charset=utf-8", &format!("บันทึกแล้ว ±{acc:.0} ม. ปิดหน้านี้ได้"));
        return Ok((format!("{:.6}", data["lat"].as_f64().unwrap_or(0.0)), format!("{:.6}", data["lon"].as_f64().unwrap_or(0.0)), format!("browser ±{acc:.0} m")));
    }
    Err(anyhow!("no answer from the browser"))
}

pub fn run() -> Result<()> {
    let max_acc: f64 = crate::zbx::env("NORAS_GEO_MAX_ACCURACY", "200").parse().unwrap_or(200.0);
    let (lat, lon, place) = if let Ok(v) = std::env::var("NORAS_GEO_LATLON") {
        let parts: Vec<f64> = v.split(',').map(|s| s.trim().parse::<f64>()).collect::<Result<_, _>>()
            .map_err(|_| anyhow!("NORAS_GEO_LATLON must be real numbers, e.g. 13.9207,100.646"))?;
        if parts.len() != 2 {
            bail!("NORAS_GEO_LATLON must be real numbers, e.g. 13.9207,100.646");
        }
        (format!("{:.6}", parts[0]), format!("{:.6}", parts[1]), "manual".to_string())
    } else if crate::zbx::env("NORAS_GEO_SOURCE", "") == "ip" {
        let info: Value = ureq::get("https://ipinfo.io/json").call()?.into_json()?;
        let loc = text(&info, "loc");
        let (a, b) = loc.split_once(',').ok_or_else(|| anyhow!("ipinfo gave no location"))?;
        let place: Vec<String> = ["city", "region"].iter().map(|k| text(&info, k)).filter(|x| !x.is_empty()).collect();
        (a.to_string(), b.to_string(), format!("public IP {}", place.join(", ")))
    } else {
        from_browser(max_acc)?
    };
    let api = Api::login()?;
    let inventory = json!({"location": format!("N.O.R.A.S. host ({place})"), "location_lat": lat, "location_lon": lon});
    for h in api.call("host.get", json!({"output": ["hostid", "host"], "filter": {"host": HOSTS}}))?.as_array().into_iter().flatten() {
        api.call("host.update", json!({"hostid": h["hostid"], "inventory_mode": 1, "inventory": inventory}))?;
        println!("located {}", text(h, "host"));
    }
    for d in api.call("dashboard.get", json!({"output": "extend", "selectPages": "extend"}))?.as_array().into_iter().flatten() {
        let mut changed = false;
        let mut pages = Vec::new();
        for p in d["pages"].as_array().into_iter().flatten() {
            let mut widgets = Vec::new();
            for w in p["widgets"].as_array().into_iter().flatten() {
                let mut fields: Vec<Value> = w["fields"].as_array().cloned().unwrap_or_default();
                if text(w, "type") == "geomap" {
                    fields.retain(|f| text(f, "name") != "default_view");
                    fields.push(json!({"type": "1", "name": "default_view", "value": format!("{lat},{lon},{ZOOM}")}));
                    changed = true;
                }
                widgets.push(json!({"widgetid": w["widgetid"], "type": w["type"], "name": w["name"], "x": w["x"], "y": w["y"], "width": w["width"],
                                    "height": w["height"], "view_mode": w["view_mode"], "fields": fields}));
            }
            pages.push(json!({"dashboard_pageid": p["dashboard_pageid"], "name": p["name"], "display_period": p["display_period"], "widgets": widgets}));
        }
        if changed {
            api.call("dashboard.update", json!({"dashboardid": d["dashboardid"], "pages": pages}))?;
            println!("geomap view set on dashboard {}", text(d, "name"));
        }
    }
    println!("location: {place} {lat},{lon}");
    Ok(())
}
