//! Make Zabbix monitor every N.O.R.A.S. data store (idempotent). One host per box of "N.O.R.A.S
//! DataBase" on the architecture diagram: Postgres (agent 2), Netbox (its PostgreSQL + Redis +
//! HTTP), Loki (HTTP /ready), Oxidized (HTTP /nodes.json). Secrets come from the ignored .env
//! files and are stored as Zabbix secret macros. Run from the NORAS directory.
use crate::zbx::{id0, merge, text, without, Api};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const GROUP: &str = "N.O.R.A.S DataBase";
const RETIRED_HOSTS: [&str; 3] = ["netbox-web", "netbox-postgres", "netbox-redis"];
const AGENT_DNS: &str = "zabbix-agent2";

fn box_of(host: &str) -> &'static str {
    match host {
        "noras-postgres" => "Postgres",
        "netbox" => "Netbox",
        "noras-loki" => "Loki",
        _ => "Oxidized",
    }
}

fn web_url(host: &str) -> &'static str {
    match host {
        "noras-postgres" => "http://127.0.0.1:8081/?pgsql=postgres&username=zbx_monitor&db=noras",
        "netbox" => "http://127.0.0.1:8008/", // one web server for all of NetBox
        "noras-loki" => "http://127.0.0.1:3000/d/noras-logs",
        _ => "http://127.0.0.1:8888/",
    }
}

/// KEY=value from an .env file (path relative to the NORAS directory).
pub fn env_file(path: &str, key: &str) -> Result<String> {
    let text = std::fs::read_to_string(path).map_err(|e| anyhow!("{path}: {e} (run from the NORAS directory)"))?;
    text.lines().find_map(|l| l.strip_prefix(&format!("{key}=")).map(|v| v.trim().to_string()))
        .ok_or_else(|| anyhow!("{key} not in {path}"))
}

fn one(api: &Api, method: &str, filter: Value, key: &str) -> Result<Option<String>> {
    api.one(method, json!({"filter": filter}), key)
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    let group = api.group("hostgroup", GROUP)?;
    let mut subgroup: BTreeMap<&str, String> = BTreeMap::new();
    for b in ["Loki", "Netbox", "Oxidized", "Postgres"] {
        subgroup.insert(b, api.group("hostgroup", &format!("{GROUP}/{b}"))?);
    }
    // Webhook/Grafana users may read the group, so its alerts reach Core.
    let ug = api.call("usergroup.get", json!({"output": ["usrgrpid"], "filter": {"name": "NORAS read-only"}, "selectHostGroupRights": "extend"}))?;
    if let Some(g) = ug.get(0) {
        let mut rights: BTreeMap<String, String> = g["hostgroup_rights"].as_array().into_iter().flatten().map(|r| (text(r, "id"), text(r, "permission"))).collect();
        for gid in std::iter::once(&group).chain(subgroup.values()) {
            rights.insert(gid.clone(), "2".into());
        }
        api.call("usergroup.update", json!({"usrgrpid": g["usrgrpid"], "hostgroup_rights": rights.iter().map(|(k, v)| json!({"id": k, "permission": v})).collect::<Vec<_>>()}))?;
    }
    let pg_tpl = one(&api, "template.get", json!({"name": "PostgreSQL by Zabbix agent 2"}), "templateid")?.unwrap_or_default();
    let redis_tpl = one(&api, "template.get", json!({"name": "Redis by Zabbix agent 2"}), "templateid")?.unwrap_or_default();
    let agent_iface = json!([{"type": 1, "main": 1, "useip": 0, "ip": "", "dns": AGENT_DNS, "port": "10050"}]);
    let mon_pw = env_file("noras-core/noras-monitoring/zabbix/.env", "ZABBIX_MONITOR_DB_PASSWORD")?;
    let netbox_db = env_file("noras-database/netbox-docker/env/postgres.env", "POSTGRES_DB")?;
    let redis_pw = env_file("noras-database/netbox-docker/env/redis.env", "REDIS_PASSWORD")?;
    let upsert_host = |host: &str, name: &str, templates: &[&str], macros: Vec<Value>, interfaces: Value, description: &str| -> Result<String> {
        let mut macros = macros;
        macros.push(json!({"macro": "{$NORAS.WEB.URL}", "value": web_url(host), "description": "Web UI opened from the Zabbix host menu"}));
        let body = json!({"host": host, "name": name, "status": 0, "groups": [{"groupid": group}, {"groupid": subgroup[box_of(host)]}],
            "description": description, "macros": macros, "templates": templates.iter().map(|t| json!({"templateid": t})).collect::<Vec<_>>()});
        match one(&api, "host.get", json!({"host": host}), "hostid")? {
            Some(h) => {
                api.call("host.update", merge(&body, &json!({"hostid": h})))?;
                Ok(h)
            }
            None => Ok(id0(&api.call("host.create", merge(&body, &json!({"interfaces": interfaces})))?, "hostids")),
        }
    };
    let pg_macros = |conn: &str, db: &str| vec![json!({"macro": "{$PG.CONNSTRING.AGENT2}", "value": conn}), json!({"macro": "{$PG.USER}", "value": "zbx_monitor"}),
        json!({"macro": "{$PG.PASSWORD}", "value": mon_pw, "type": 1}), json!({"macro": "{$PG.DATABASE}", "value": db})];
    upsert_host("noras-postgres", "DataBase · Postgres", &[&pg_tpl], pg_macros("tcp://postgres:5432", "noras"), agent_iface.clone(),
                "N.O.R.A.S. PostgreSQL (Core schema public + Zabbix schema zabbix).")?;
    let http_check = |hostid: &str, host: &str, name: &str, url: &str, js: &str| -> Result<()> {
        let key = format!("noras.http.up[{host}]");
        let item = json!({"name": format!("{name}: service up"), "key_": key, "type": 19, "value_type": 3, "url": url, "delay": "1m", "timeout": "5s",
            "status_codes": "200", "preprocessing": [{"type": 21, "params": js, "error_handler": 0, "error_handler_params": ""}]});
        match one(&api, "item.get", json!({"hostid": hostid, "key_": key}), "itemid")? {
            Some(i) => api.call("item.update", merge(&without(&item, &["key_"]), &json!({"itemid": i})))?,
            None => api.call("item.create", merge(&item, &json!({"hostid": hostid})))?,
        };
        let desc = format!("{name} is down");
        if one(&api, "trigger.get", json!({"description": desc}), "triggerid")?.is_none() {
            api.call("trigger.create", json!({"description": desc, "priority": 4, "expression": format!("last(/{host}/{key})=0 or nodata(/{host}/{key},5m)=1"),
                "tags": [{"tag": "scope", "value": "availability"}, {"tag": "component", "value": host}]}))?;
        }
        Ok(())
    };
    // NetBox: one host covering its web app, its own PostgreSQL, and its task-queue Redis.
    let mut nb_macros = pg_macros("tcp://netbox-db:5432", &netbox_db);
    nb_macros.push(json!({"macro": "{$REDIS.CONN.URI}", "value": "tcp://redis:6379"}));
    nb_macros.push(json!({"macro": "{$REDIS.PASSWORD}", "value": redis_pw, "type": 1}));
    let netbox = upsert_host("netbox", "DataBase · Netbox", &[&pg_tpl, &redis_tpl], nb_macros, agent_iface.clone(),
                             "NetBox (inventory): web app, its own PostgreSQL (netbox-db) and task-queue Redis.")?;
    http_check(&netbox, "netbox", "DataBase · Netbox", "http://netbox:8080/login/", "return 1;")?;
    let loki = upsert_host("noras-loki", "DataBase · Loki", &[], vec![], json!([]), "Raw log store (TCP Syslog).")?;
    http_check(&loki, "noras-loki", "DataBase · Loki", "http://loki:3100/ready", "return value.trim() === 'ready' ? 1 : 0;")?;
    let oxi = upsert_host("oxidized", "DataBase · Oxidized", &[], vec![], json!([]),
                          "Config backup over SSH (read-only account). Enabled 2026-11-26 when router.db got sw-2960s-01.")?;
    http_check(&oxi, "oxidized", "DataBase · Oxidized", "http://oxidized:8888/nodes.json", "return JSON.parse(value).length >= 0 ? 1 : 0;")?;
    let retired = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": RETIRED_HOSTS}}))?;
    let ids: Vec<Value> = retired.as_array().into_iter().flatten().map(|h| h["hostid"].clone()).collect();
    if !ids.is_empty() {
        api.call("host.delete", Value::Array(ids))?;
    }
    let script = json!({"name": "Open web UI", "type": 6, "scope": 2, "menu_path": "NORAS", "url": "{$NORAS.WEB.URL}", "new_window": 1, "groupid": group,
        "description": "Opens this data store's own web page (Adminer, NetBox, Grafana Logs, Oxidized)."});
    match one(&api, "script.get", json!({"name": "Open web UI"}), "scriptid")? {
        Some(s) => api.call("script.update", merge(&script, &json!({"scriptid": s})))?,
        None => api.call("script.create", script)?,
    };
    println!("data store monitoring configured");
    Ok(())
}
