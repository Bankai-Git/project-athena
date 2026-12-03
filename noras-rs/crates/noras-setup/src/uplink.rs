//! 2026-12-01 (user decisions): noras-uplink's state in Zabbix, and the "open eno52 for the
//! university login" action (option A, 2026-12-01; since 2026-12-02 the Wi-Fi is switched off during the
//! login, because the FortiGate refuses the login page while the host's Wi-Fi session exists; was: the Internet
//! stays on Wi-Fi).
//! - Items `noras.uplink[mode]` / `noras.uplink[portal]` on "Zabbix server" (host agent 2,
//!   UserParameter -> `noras-uplink get`).
//! - Triggers: portal (Warning, tag noras_button=uplink_login: Discord adds the login button),
//!   backup (Warning), login wait (Information, shows the login page URL), off (Information).
//! - Script "เปิด eno52 เพื่อ login มหาวิทยาลัย" in the host menu (map) of the NORAS host: the
//!   Zabbix server asks the host agent with zabbix_get, which may run only
//!   `sudo -n /usr/local/sbin/noras-uplink login-mode` (no arguments).
//! Then the Discord media type is updated (it adds the button), with the same login.
use crate::internet::{upsert_item, upsert_trigger};
use crate::zbx::{merge, text, Api};
use anyhow::{Context, Result};
use serde_json::{json, Value};

const HOST: &str = "Zabbix server";
pub const MODE: &str = "noras.uplink[mode]";
pub const PORTAL: &str = "noras.uplink[portal]";
pub const REASON: &str = "noras.uplink[reason]";
/// 2026-12-02: Wi-Fi backup health (ok | portal | down | nolink | none), probed by noras-uplink.
pub const BACKUP_KEY: &str = "noras.uplink[backup]";
pub const TOKEN_MACRO: &str = "{$NORAS.UPLINK.TOKEN}";
pub const SCRIPT_NAME: &str = "เปิด eno52 เพื่อ login มหาวิทยาลัย";
/// The agent key the Discord bot (Core) asks too: one path for both buttons. The token (secret
/// macro here, NORAS_UPLINK_TOKEN in Core) must equal /etc/noras/uplink-token (review 2026-12-01).
pub const AGENT_KEY: &str = "noras.uplink.login[{$NORAS.UPLINK.TOKEN}]";
pub const T_PORTAL: &str = "Uplink: eno52 ติดหน้า login มหาวิทยาลัย ปิด eno52 แล้ว ใช้ Wi-Fi สำรอง";
pub const T_BACKUP: &str = "Uplink: eno52 ไม่มีอินเทอร์เน็ต ใช้ Wi-Fi สำรอง";
pub const T_LOGIN: &str = "Uplink: รอ Admin login หน้ามหาวิทยาลัยผ่าน eno52 (ไม่เกิน 10 นาที)";
pub const T_TIMEOUT: &str = "Uplink: login ไม่สำเร็จภายใน 10 นาที eno52 ถูกปิดอีกครั้ง";
pub const T_WIFI: &str = "Uplink: Wi-Fi สำรองใช้อินเทอร์เน็ตไม่ได้ (ถ้า eno52 หลุดจะไม่มีทางออก)";
pub const T_OFF: &str = "Uplink: eno52 ถูกปิดอยู่ (ไม่ได้ปิดโดย noras-uplink)";

/// 2026-12-02 (user decision): the admin already knows these events (they press the login button), so
/// Hermes does not analyze them (Core: analysis::service::ai_skipped).
/// 2026-12-02 (user rules): the alert's login button works once; a retry is asked from the
/// "💬 คุยกับ AI" thread of an alert with this tag (the bot adds the button there).
fn uplink_chat() -> Value {
    json!({"tag": "noras_uplink", "value": "login"})
}

fn ai_skip() -> Value {
    json!({"tag": "noras_ai", "value": "skip"})
}

pub fn command() -> String {
    format!("zabbix_get -s host.docker.internal -p 10050 -t 28 -k '{AGENT_KEY}'")
}

fn mode_is(m: &str) -> String {
    format!("last(/{HOST}/{MODE})=\"{m}\"")
}

/// Trigger definitions: (name, priority, expression, operational data, extra tags, comments).
pub fn triggers() -> Vec<(&'static str, i64, String, &'static str, Value, &'static str)> {
    vec![
        (T_PORTAL, 2, format!("{} or {}", mode_is("portal"), mode_is("login")), "",
         json!([{"tag": "noras_button", "value": "uplink_login"}, ai_skip(), uplink_chat()]),
         "eno52 has an address but HTTPS is answered by the university login page, so noras-uplink disconnected eno52 and the Internet uses Wi-Fi. \
To log in: press 'เปิด eno52 เพื่อ login' in Discord, or run the script 'เปิด eno52 เพื่อ login มหาวิทยาลัย' on the NORAS host in the map; \
then, within 10 minutes, from a browser on the NORAS host (RDP to 172.18.144.59 over the LAN, or the console) open https://example.com: \
the FortiGate shows its login page. The Wi-Fi is switched off 60 s after the button (the FortiGate answers the login page with an empty reply while the host's Wi-Fi session exists) and comes back by itself. Resolves when eno52 carries the Internet again."),
        (T_TIMEOUT, 2, format!("{} and last(/{HOST}/{REASON})=\"login-timeout\"", mode_is("portal")), "",
         json!([ai_skip(), uplink_chat()]),
         "Login mode ended after 10 minutes without a working login, so eno52 was disconnected again (the Internet stays on Wi-Fi). \
To retry: press '💬 คุยกับ AI' on this alert, then '🔓 ขอเปิด eno52 อีกครั้ง' in the thread (administrators; at least 10 minutes between requests), \
or the Zabbix script on the NORAS host. Resolves when login mode starts again or eno52 carries the Internet."),
        (T_BACKUP, 2, mode_is("backup"), "", json!([]),
         "eno52 is connected but no probe site answers through it (not the login page): the Internet uses Wi-Fi and eno52 comes back by itself after 30 s of good probes."),
        (T_LOGIN, 1, format!("{} and length(last(/{HOST}/{PORTAL}))>=0", mode_is("login")), "วิธี login: {ITEM.LASTVALUE2}",
         json!([{"tag": "noras_end", "value": "login สำเร็จ (กลับไปใช้ eno52 และ Wi-Fi ต่อกลับเอง) หรือครบ 10 นาที (Wi-Fi ต่อกลับ, eno52 ถูกปิดอีกครั้ง)"}]),
         "eno52 is connected for the university login and the Wi-Fi is off (60 s after the button, at most 10 minutes): Discord/Tailscale are down until the login is done. \
From a browser on the NORAS host (RDP 172.18.144.59 over the LAN, or the console) open any https site, e.g. https://example.com; the FortiGate shows its login page."),
        // Only while eno52 is primary: in the other modes the Wi-Fi already carries the Internet
        // (its loss shows up as "no Internet"), and in login mode it is off on purpose.
        // String values compare with = (Zabbix 8.0 manual, config/triggers/expression:
        // "When returning strings, comparison is possible with the = and <> operators").
        (T_WIFI, 2, format!("{} and (last(/{HOST}/{BACKUP_KEY})=\"down\" or last(/{HOST}/{BACKUP_KEY})=\"portal\" or last(/{HOST}/{BACKUP_KEY})=\"nolink\" or last(/{HOST}/{BACKUP_KEY})=\"none\")",
                            mode_is("primary")), "Wi-Fi: {ITEM.LASTVALUE2}", json!([]),
         "noras-uplink probes the Wi-Fi backup every ~60 s (3 bad probes in a row): it cannot reach the Internet (portal = the Wi-Fi's own login page, down = no answer, nolink/none = no Wi-Fi connection). eno52 still works, but if it fails there is no failover. Check the USB Wi-Fi and log the Wi-Fi in."),
        (T_OFF, 1, mode_is("off"), "", json!([{"tag": "noras_end", "value": "มีคนเปิด eno52 กลับ (เช่น sudo nmcli device connect eno52)"}]),
         "eno52 was disconnected by somebody (not by noras-uplink). noras-uplink leaves it alone until it is connected again."),
    ]
}

pub fn run() -> Result<()> {
    let api = Api::login()?;
    apply(&api)?;
    crate::discord::run() // the media type adds the login button (same password, typed once)
}

pub fn apply(api: &Api) -> Result<()> {
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": HOST},
        "selectInterfaces": ["interfaceid", "type"], "selectHostGroups": ["groupid", "name"]}))?;
    let host = host.get(0).cloned().context("host 'Zabbix server' not found")?;
    let hostid = text(&host, "hostid");
    let agent_if = host["interfaces"].as_array().into_iter().flatten().find(|i| text(i, "type") == "1")
        .map(|i| text(i, "interfaceid")).context("no agent interface")?;
    let tags = json!([{"tag": "component", "value": "uplink"}]);
    upsert_item(api, &hostid, MODE, json!({"name": "Uplink: mode (primary/backup/portal/login/off)", "type": 0, "value_type": 1,
        "interfaceid": agent_if, "delay": "10s", "history": "90d", "trends": "0", "tags": tags,
        "description": "noras-uplink state on the NORAS host (/run/noras-uplink/state). portal = eno52 off because of the university login page."}))?;
    upsert_item(api, &hostid, REASON, json!({"name": "Uplink: reason (portal/login-timeout/down/nolink)", "type": 0, "value_type": 1,
        "interfaceid": agent_if, "delay": "10s", "history": "30d", "trends": "0", "tags": tags}))?;
    // the login-mode token: noras-core/.env (written by the host install) -> secret global macro
    let envs = crate::discord::read_env("noras-core/.env")?;
    let token = envs.get("NORAS_UPLINK_TOKEN").cloned().unwrap_or_default();
    anyhow::ensure!(token.len() >= 32 && token.chars().all(|c| c.is_ascii_hexdigit()),
        "NORAS_UPLINK_TOKEN missing in noras-core/.env: run the host install (apply-20261201.sh) first");
    crate::discord::set_macro(api, TOKEN_MACRO, &token, true, "noras-uplink login-mode token (= /etc/noras/uplink-token); N.O.R.A.S. 2026-12-01")?;
    upsert_item(api, &hostid, BACKUP_KEY, json!({"name": "Uplink: Wi-Fi backup health (ok/portal/down/nolink/none)", "type": 0, "value_type": 1,
        "interfaceid": agent_if, "delay": "30s", "history": "30d", "trends": "0", "tags": tags}))?;
    upsert_item(api, &hostid, PORTAL, json!({"name": "Uplink: university login page URL", "type": 0, "value_type": 1,
        "interfaceid": agent_if, "delay": "10s", "history": "30d", "trends": "0", "tags": tags}))?;
    for (name, prio, expr, opdata, extra, comments) in triggers() {
        let all_tags: Vec<Value> = tags.as_array().unwrap().iter().chain(extra.as_array().unwrap().iter()).cloned().collect();
        upsert_trigger(api, &hostid, name, json!({"priority": prio, "expression": expr, "opdata": opdata,
            "comments": comments, "tags": all_tags, "manual_close": 0}))?;
    }
    // the map / host menu action: only on the NORAS host's groups, Zabbix administrators, write access
    let groupid = host["hostgroups"].as_array().into_iter().flatten()
        .find(|g| text(g, "name") == "Zabbix servers").or_else(|| host["hostgroups"].get(0))
        .map(|g| text(g, "groupid")).context("host has no group")?;
    let admins = api.one("usergroup.get", json!({"filter": {"name": "Zabbix administrators"}}), "usrgrpid")?
        .context("user group 'Zabbix administrators' not found")?;
    let script = json!({"name": SCRIPT_NAME, "type": 0, "scope": 2, "execute_on": 2, "command": command(),
        "groupid": groupid, "usrgrpid": admins, "host_access": 3, "menu_path": "N.O.R.A.S.",
        "confirmation": "เปิด eno52 ให้ login หน้ามหาวิทยาลัย? (เว้นคำขออย่างน้อย 10 นาที) Wi-Fi จะปิดใน 60 วินาที (Discord/Tailscale หลุดจนกว่า login เสร็จ, ไม่เกิน 10 นาที): ใช้ RDP 172.18.144.59 ทาง LAN แล้วเปิด https://example.com บนเครื่อง NORAS",
        "description": "noras-uplink login mode (2026-12-02): connects eno52, switches the Wi-Fi off 60 s later for the university login (at most 10 minutes, Wi-Fi comes back by itself). Works only while eno52 is off because of the login page. Same action as the Discord button."});
    match api.one("script.get", json!({"filter": {"name": SCRIPT_NAME}}), "scriptid")? {
        Some(id) => api.call("script.update", merge(&script, &json!({"scriptid": id})))?,
        None => api.call("script.create", script)?,
    };
    wifi_link_override(api, &hostid)?;
    println!("{HOST}: items {MODE}, {PORTAL}; {} triggers; script '{SCRIPT_NAME}' (host menu, Zabbix administrators)", triggers().len());
    Ok(())
}

pub const TEMPLATE: &str = "Linux by Zabbix agent";
pub const WIFI_OVERRIDE: &str = "N.O.R.A.S.: Wi-Fi link down is information";

/// 2026-12-02 (user decision): the Wi-Fi link goes down on purpose in login mode, so its
/// "Link down" is แจ้งเตือนข้อมูล (Information, so no AI analysis), not Average. A real loss of the
/// Wi-Fi backup is the Warning T_WIFI. The trigger comes from the template's interface discovery and
/// cannot be changed on the host, so this is an LLD override on the template rule (Zabbix 8.0 API
/// discoveryrule object: operationobject 1 = trigger prototype, operator 2 = contains, filter
/// condition operator 8 = matches regular expression). discoveryrule.update replaces all overrides,
/// so the others are kept as read.
pub fn wifi_override() -> Value {
    json!({"name": WIFI_OVERRIDE, "stop": 0,
        "filter": {"evaltype": 0, "conditions": [{"macro": "{#IFNAME}", "operator": 8, "value": "^wl"}]},
        "operations": [{"operationobject": 1, "operator": 2, "value": "Link down",
            "opseverity": {"severity": 1},
            "optag": [{"tag": "noras_end", "value": "Wi-Fi ต่อกลับ (ถ้าเกิดจากโหมด login จะต่อกลับเองเมื่อ login สำเร็จหรือครบ 10 นาที)"}]}]})
}

fn wifi_link_override(api: &Api, hostid: &str) -> Result<()> {
    let rule = api.call("discoveryrule.get", json!({"output": ["itemid"], "templated": true, "filter": {"key_": "net.if.discovery"},
        "selectHosts": ["host"], "selectOverrides": "extend"}))?;
    let rule = rule.as_array().into_iter().flatten()
        .find(|r| r["hosts"].as_array().into_iter().flatten().any(|h| text(h, "host") == TEMPLATE))
        .cloned().with_context(|| format!("net.if.discovery of template '{TEMPLATE}' not found"))?;
    let mut overrides: Vec<Value> = rule["overrides"].as_array().cloned().unwrap_or_default().into_iter()
        .filter(|o| text(o, "name") != WIFI_OVERRIDE)
        .map(|mut o| { if let Some(f) = o.get_mut("filter").and_then(Value::as_object_mut) { f.remove("eval_formula"); } o })
        .collect();
    let step = overrides.iter().filter_map(|o| text(o, "step").parse::<i64>().ok()).max().unwrap_or(0) + 1;
    overrides.push(merge(&wifi_override(), &json!({"step": step})));
    api.call("discoveryrule.update", json!({"itemid": text(&rule, "itemid"), "overrides": overrides}))?;
    // rediscover the host's interfaces now (task "Execute now"), so the trigger changes at once
    if let Some(id) = api.one("discoveryrule.get", json!({"hostids": hostid, "filter": {"key_": "net.if.discovery"}}), "itemid")? {
        api.call("task.create", json!([{"type": 6, "request": {"itemid": id}}]))?;
    }
    println!("{TEMPLATE}: override '{WIFI_OVERRIDE}' (Wi-Fi Link down -> Information)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_key_for_both_buttons() {
        assert_eq!(command(), "zabbix_get -s host.docker.internal -p 10050 -t 28 -k 'noras.uplink.login[{$NORAS.UPLINK.TOKEN}]'");
        let t = triggers();
        assert_eq!(t[0].2, "last(/Zabbix server/noras.uplink[mode])=\"portal\" or last(/Zabbix server/noras.uplink[mode])=\"login\"");
        assert_eq!(t[0].4, json!([{"tag": "noras_button", "value": "uplink_login"}, {"tag": "noras_ai", "value": "skip"}, {"tag": "noras_uplink", "value": "login"}]));
        assert_eq!(t[1].2, "last(/Zabbix server/noras.uplink[mode])=\"portal\" and last(/Zabbix server/noras.uplink[reason])=\"login-timeout\"");
        assert_eq!(t[1].4, json!([{"tag": "noras_ai", "value": "skip"}, {"tag": "noras_uplink", "value": "login"}]), "the button is sent once (on the portal alert only)");
        for (name, prio, _, _, tags, _) in &t {
            let end = tags.as_array().unwrap().iter().any(|x| x["tag"] == "noras_end");
            assert_eq!(*prio == 1, end, "{name}: Information needs noras_end (one Discord message says how it ends)");
            for x in tags.as_array().unwrap() { assert!(x["value"].as_str().unwrap().chars().count() <= 255); }
        }
        assert!(t[3].2.contains("length(last(/Zabbix server/noras.uplink[portal]))"));
        assert_eq!(t[3].1, 1);
        let wifi = t.iter().find(|x| x.0 == T_WIFI).unwrap();
        assert_eq!(wifi.1, 2);
        let o = wifi_override();
        assert_eq!(o["operations"][0]["opseverity"]["severity"], 1);
        assert_eq!(o["filter"]["conditions"][0]["value"], "^wl");
        assert!(o["operations"][0]["optag"][0]["value"].as_str().unwrap().chars().count() <= 255);
        assert!(wifi.2.starts_with("last(/Zabbix server/noras.uplink[mode])=\"primary\" and (last(/Zabbix server/noras.uplink[backup])=\"down\""), "{}", wifi.2); // waiting for the login is แจ้งเตือนข้อมูล, not a problem
    }
}
