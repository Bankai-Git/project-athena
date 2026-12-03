//! Data-store items the server versions no longer provide (2026-12-01, user: next bug, "Yes").
//! The Zabbix 7.0-era templates still ask for fields that are gone:
//!   * PostgreSQL 17+ removed `buffers_backend` and `buffers_backend_fsync` from pg_stat_bgwriter
//!     (now pg_stat_io). noras-postgres is 17, netbox-db 18: the two rate items never get a value
//!     (on netbox they also kept an old "broken pipe" error). -> disabled on the template.
//!   * Redis 7+ / Valkey removed `aof_rewrite_buffer_length` from INFO persistence. -> the item
//!     prototype is disabled on the template.
//!   * Valkey 9 reports `server_mode` instead of `redis_mode`. -> the "Redis mode" item reads
//!     whichever is there (so a real Redis still works).
//! Templates: "PostgreSQL by Zabbix agent 2" (noras-postgres, netbox) and "Redis by Zabbix agent 2"
//! (netbox). Run it again after a template re-import or upgrade.
use crate::zbx::{text, Api};
use anyhow::Result;
use serde_json::{json, Value};

fn template_items(api: &Api, method: &str, template: &str, keys: &[&str]) -> Result<Vec<Value>> {
    let t = api.call("template.get", json!({"output": ["templateid"], "filter": {"host": [template]}}))?;
    let Some(tid) = t.as_array().and_then(|a| a.first()).map(|x| x["templateid"].clone()) else {
        println!("{template}: template not found");
        return Ok(vec![]);
    };
    let items = api.call(method, json!({"output": ["itemid", "key_", "status"], "templateids": [tid], "filter": {"key_": keys}}))?;
    Ok(items.as_array().cloned().unwrap_or_default())
}

pub fn run() -> Result<()> {
    let api = Api::login()?;

    for it in template_items(&api, "item.get", "PostgreSQL by Zabbix agent 2",
        &["pgsql.bgwriter.buffers_backend.rate", "pgsql.bgwriter.buffers_backend_fsync.rate"])? {
        api.call("item.update", json!({"itemid": it["itemid"], "status": 1}))?;
        println!("PostgreSQL by Zabbix agent 2: {} -> disabled (gone in PostgreSQL 17+)", text(&it, "key_"));
    }

    for it in template_items(&api, "itemprototype.get", "Redis by Zabbix agent 2",
        &["redis.persistence.aof_rewrite_buffer_length[{#SINGLETON}]"])? {
        // status only covers items created later; "discover: 1" (do not discover) stops it for good
        api.call("itemprototype.update", json!({"itemid": it["itemid"], "status": 1, "discover": 1}))?;
        println!("Redis by Zabbix agent 2: {} -> disabled (gone in Redis 7+ / Valkey)", text(&it, "key_"));
    }
    // ...and the items already discovered on hosts (first run 2026-12-01 left netbox's enabled).
    let found = api.call("item.get", json!({"output": ["itemid", "key_"], "templated": false,
        "search": {"key_": "redis.persistence.aof_rewrite_buffer_length["}, "filter": {"status": 0}, "selectHosts": ["host"]}))?;
    for it in found.as_array().into_iter().flatten() {
        api.call("item.update", json!({"itemid": it["itemid"], "status": 1}))?;
        let host = it["hosts"][0]["host"].as_str().unwrap_or("?").to_string();
        println!("{host}: {} -> disabled", text(it, "key_"));
    }

    for it in template_items(&api, "item.get", "Redis by Zabbix agent 2", &["redis.server.redis_mode"])? {
        api.call("item.update", json!({"itemid": it["itemid"], "preprocessing": [
            {"type": 21, "params": "var i = JSON.parse(value);\nvar m = i.redis_mode || i.server_mode;\nif (m === undefined) throw 'no redis_mode or server_mode in INFO';\nreturn m;",
             "error_handler": 0, "error_handler_params": ""},
            {"type": 20, "params": "1d", "error_handler": 0, "error_handler_params": ""},
        ]}))?;
        println!("Redis by Zabbix agent 2: {} -> reads redis_mode or server_mode (Valkey)", text(&it, "key_"));
    }
    Ok(())
}
