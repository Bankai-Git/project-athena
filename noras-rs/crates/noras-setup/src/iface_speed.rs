//! Interface speed items that Linux cannot fill (2026-12-01, user choice "A").
//! "Linux by Zabbix agent" reads /sys/class/net/<if>/speed (Mb/s) and multiplies it by 1,000,000
//! into an unsigned item. Linux gives -1 for a card without link or a virtual card (eno1-4,
//! eno50-52 unplugged, tailscale0) and refuses the read for Wi-Fi (EINVAL), so 9 items on the
//! NORAS host were "not supported". The template item prototype now stores 0 (= unknown / no link)
//! for both cases; a card with link still gets its real speed. Every host on the template follows.
//! Run it again after a template re-import or upgrade (like zabbix-package-info).
use crate::zbx::{text, Api};
use anyhow::Result;
use serde_json::json;

const KEY: &str = "vfs.file.contents[\"/sys/class/net/{#IFNAME}/speed\"]";
const TEMPLATES: [&str; 2] = ["Linux by Zabbix agent", "Linux by Zabbix agent active"];

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let steps = json!([
        // read error (Wi-Fi: "Invalid argument") -> 0
        {"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
        // -1 (no link, virtual card) -> 0
        {"type": 13, "params": "0\n", "error_handler": 2, "error_handler_params": "0"},
        // unchanged from the template: Mb/s -> bit/s, then store only changes (1 h heartbeat)
        {"type": 1, "params": "1000000", "error_handler": 0, "error_handler_params": ""},
        {"type": 20, "params": "1h", "error_handler": 0, "error_handler_params": ""},
    ]);
    for name in TEMPLATES {
        let protos = api.call("itemprototype.get", json!({
            "output": ["itemid", "name"], "templated": true, "inherited": false,
            "filter": {"key_": KEY}, "selectHosts": ["host"],
        }))?;
        let mine: Vec<_> = protos.as_array().into_iter().flatten()
            .filter(|p| p["hosts"].as_array().into_iter().flatten().any(|h| text(h, "host") == name))
            .cloned().collect();
        if mine.is_empty() {
            println!("{name}: item prototype not found (template not imported?)");
        }
        for p in mine {
            api.call("itemprototype.update", json!({"itemid": p["itemid"], "preprocessing": steps}))?;
            println!("{name}: \"{}\" -> no-link/unsupported speed stored as 0", text(&p, "name"));
        }
    }
    // Rediscover now on the NORAS host so its items get the new steps at once (not in up to 1 h).
    // (2026-12-01 first run: `"host": …` is not a discoveryrule.get filter, so the template rules
    // came back too and "check now" on a template rule is refused. Ask by hostid, hosts only.)
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": ["Zabbix server"]}}))?;
    let hostid = host[0]["hostid"].clone();
    let rules = api.call("discoveryrule.get", json!({
        "output": ["itemid"], "hostids": [hostid], "templated": false, "filter": {"key_": "net.if.discovery"},
    }))?;
    let ids: Vec<_> = rules.as_array().into_iter().flatten().map(|r| r["itemid"].clone()).collect();
    if !ids.is_empty() {
        let tasks: Vec<_> = ids.iter().map(|id| json!({"type": 6, "request": {"itemid": id}})).collect();
        api.call("task.create", json!(tasks))?;
        println!("Zabbix server: network interface discovery asked to run now");
    }
    Ok(())
}
