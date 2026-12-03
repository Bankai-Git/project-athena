//! Zabbix side of the web CLI (idempotent, 2026-11-27): network devices get "NORAS -> Open CLI"
//! (Core /cli/{HOST.HOST} -> Guacamole) and "NORAS -> Config history (Oxidized)" in their host
//! menu; host "Access · Guacamole" (group "NORAS/Device access") checks Guacamole's API.
use crate::internet::{upsert_item, upsert_trigger};
use crate::zbx::{id0, merge, Api};
use anyhow::Result;
use serde_json::json;

const DEVICES: &str = "NORAS/Network devices";
const ACCESS_GROUP: &str = "NORAS/Device access";
const HOST: &str = "guacamole";
const NAME: &str = "Access · Guacamole";
const KEY: &str = "noras.http.up[guacamole]";

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let devices = api.one("hostgroup.get", json!({"filter": {"name": [DEVICES]}}), "groupid")?;
    for script in [
        json!({"name": "Open CLI", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1, "groupid": devices, "url": "http://127.0.0.1:8000/cli/{HOST.HOST}",
               "description": "Web SSH terminal to this device (Apache Guacamole). Log in to Guacamole, then to the device; nothing is stored. Sessions are recorded. Config changes are backed up by Oxidized within about 30 s."}),
        json!({"name": "Config history (Oxidized)", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1, "groupid": devices,
               "url": "http://127.0.0.1:8888/node/version?node_full={HOST.HOST}",
               "description": "Every backed-up version of this device's config, with diffs. Restore with noras-setup oxidized-restore."}),
    ] {
        match api.one("script.get", json!({"filter": {"name": script["name"]}}), "scriptid")? {
            Some(s) => api.call("script.update", merge(&script, &json!({"scriptid": s})))?,
            None => api.call("script.create", script)?,
        };
    }
    let gid = api.group("hostgroup", ACCESS_GROUP)?;
    let host = json!({"name": NAME, "groups": [{"groupid": gid}], "description": "Apache Guacamole web CLI (noras-access). Data in schema guacamole of database noras.",
                      "tags": [{"tag": "component", "value": "access"}]});
    let hostid = match api.one("host.get", json!({"filter": {"host": HOST}}), "hostid")? {
        Some(h) => {
            api.call("host.update", merge(&host, &json!({"hostid": h})))?;
            h
        }
        None => id0(&api.call("host.create", merge(&host, &json!({"host": HOST})))?, "hostids"),
    };
    upsert_item(&api, &hostid, KEY, json!({"name": "Guacamole web/API", "type": 19, "value_type": 3, "delay": "1m", "timeout": "10s",
        "url": "http://noras-guacamole:8080/guacamole/api/languages", "status_codes": "200", "history": "30d", "trends": "365d",
        "tags": [{"tag": "component", "value": "access"}],
        "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                          {"type": 21, "params": "return value === '0' ? 0 : 1;", "error_handler": 0, "error_handler_params": ""}]}))?;
    upsert_trigger(&api, &hostid, "Guacamole web CLI is down", json!({"description": "Guacamole web CLI is down", "priority": 3, "expression": format!("max(/{HOST}/{KEY},#3)=0"),
        "comments": "The web CLI to network devices does not answer (container noras-guacamole, or its database schema guacamole). PuTTY/console still work.",
        "tags": [{"tag": "component", "value": "access"}]}))?;
    println!("Zabbix: 'Open CLI' and 'Config history (Oxidized)' on network devices; Guacamole monitored");
    Ok(())
}
