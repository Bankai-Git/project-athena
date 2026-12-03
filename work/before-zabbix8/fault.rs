//! Fault drill for SW-2960S-01 without touching the switch (user request 2026-11-26).
//! start: host macros lower {$CPU.UTIL.CRIT} (90 -> 5) and {$TEMP_WARN} (50 -> 20), so the switch's
//! real values raise real problems through the whole chain; stop: deletes exactly those macros.
//! urgent-start [prio] / urgent-stop: a temporary severity-0 (or 5) trigger on "DRILL0 " values.
//! cpu-levels [from] [to] (2026-11-30, user request "Alert 5 ระดับ ... CPU 100 เปอร์เซ็น"): one level at
//! a time, a temporary trigger "CPU at 100% (simulated)" on the switch's REAL CPU item with that
//! severity; waits for Core's analysis on the problem and the Discord message, closes the problem,
//! deletes the trigger, then the next level. The switch itself is never touched. cpu-levels-stop
//! removes any leftover drill trigger.
use crate::zbx::{text, Api};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

const HOST: &str = "sw-2960s-01";
const MARK: &str = "NORAS fault drill (2026-11-26) - delete with noras-setup zabbix-fault stop";
const OLD_MARK: &str = "NORAS fault drill (2026-11-26) - delete with simulate_switch_fault.py stop";
const DRILL: [(&str, &str); 2] = [("{$CPU.UTIL.CRIT}", "5"), ("{$TEMP_WARN}", "20")];
const URGENT_NAME: &str = "NORAS drill: unknown-severity problem on {HOST.NAME} ({ITEM.LASTVALUE})";

pub fn run(args: &[String]) -> Result<()> {
    let mode = args.first().map(String::as_str).unwrap_or("");
    if !["start", "stop", "urgent-start", "urgent-stop", "cpu-levels", "cpu-levels-stop"].contains(&mode) {
        bail!("usage: noras-setup zabbix-fault start|stop|urgent-start [0|5]|urgent-stop|cpu-levels [from] [to]|cpu-levels-stop");
    }
    let api = Api::login()?;
    if mode.starts_with("cpu-levels") {
        return cpu_levels(&api, mode == "cpu-levels-stop", args);
    }
    let host = api.call("host.get", json!({"output": ["hostid"], "filter": {"host": HOST}}))?;
    let hostid = text(host.get(0).context("switch host not found")?, "hostid");
    let existing = api.call("usermacro.get", json!({"output": ["hostmacroid", "macro", "value", "description"], "hostids": [hostid]}))?;
    let existing = existing.as_array().cloned().unwrap_or_default();
    let mine = |m: &Value| [MARK, OLD_MARK].contains(&text(m, "description").as_str());
    let ours: Vec<Value> = existing.iter().filter(|m| mine(m)).cloned().collect();
    if mode.starts_with("urgent") {
        let found = api.call("trigger.get", json!({"output": ["triggerid"], "hostids": [hostid], "filter": {"description": URGENT_NAME}}))?;
        let found = found.as_array().cloned().unwrap_or_default();
        let prio: i64 = args.get(1).and_then(|p| p.parse().ok()).unwrap_or(0); // urgent-start 5 = Disaster
        if mode == "urgent-start" && found.is_empty() {
            api.call("trigger.create", json!({"description": URGENT_NAME, "priority": prio, "type": 1, "manual_close": 1, "recovery_mode": 2, "comments": MARK,
                "expression": format!("find(/{HOST}/noras.syslog.alert,,\"regexp\",\"^DRILL[05] \")=1")}))?;
        }
        if mode == "urgent-stop" && !found.is_empty() {
            api.call("trigger.delete", Value::Array(found.iter().map(|t| t["triggerid"].clone()).collect()))?;
        }
        println!("{mode} done");
        return Ok(());
    }
    if mode == "start" {
        for (macro_, _) in DRILL {
            if existing.iter().any(|m| text(m, "macro") == macro_ && !mine(m)) {
                bail!("{macro_} already set on the host by someone else; not touching it");
            }
        }
        for (macro_, value) in DRILL {
            match ours.iter().find(|m| text(m, "macro") == macro_) {
                Some(m) => api.call("usermacro.update", json!({"hostmacroid": m["hostmacroid"], "value": value}))?,
                None => api.call("usermacro.create", json!({"hostid": hostid, "macro": macro_, "value": value, "description": MARK}))?,
            };
        }
        println!("fault drill STARTED: {}", DRILL.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "));
    } else {
        if !ours.is_empty() {
            api.call("usermacro.delete", Value::Array(ours.iter().map(|m| m["hostmacroid"].clone()).collect()))?;
        }
        let left: Vec<String> = api.call("usermacro.get", json!({"output": ["macro", "description"], "hostids": [hostid]}))?
            .as_array().into_iter().flatten().filter(|m| mine(m)).map(|m| text(m, "macro")).collect();
        println!("fault drill STOPPED: removed {} macro(s); remaining drill macros: {}", ours.len(), if left.is_empty() { "none".into() } else { left.join(", ") });
    }
    Ok(())
}

const CPU_KEY: &str = "system.cpu.util[cpmCPUTotal5minRev.1]";
const CPU_PREFIX: &str = "NORAS drill: CPU at 100% (simulated) level";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn drill_triggers(api: &Api) -> Result<Vec<Value>> {
    Ok(api.call("trigger.get", json!({"output": ["triggerid", "description"], "host": HOST,
        "search": {"description": CPU_PREFIX}, "startSearch": true}))?.as_array().cloned().unwrap_or_default())
}

fn cpu_levels(api: &Api, stop: bool, args: &[String]) -> Result<()> {
    let old = drill_triggers(api)?;
    if !old.is_empty() {
        api.call("trigger.delete", Value::Array(old.iter().map(|t| t["triggerid"].clone()).collect()))?;
        println!("removed {} leftover drill trigger(s)", old.len());
    }
    if stop {
        return Ok(());
    }
    let from: i64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0).clamp(0, 5);
    let to: i64 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(5).clamp(from, 5);
    for level in from..=to {
        let name = noras_common::severity::label(level);
        let started = now();
        println!("\n=== level {level} ({name}) — {}", chrono::Local::now().format("%H:%M:%S"));
        let created = api.call("trigger.create", json!({
            "description": format!("{CPU_PREFIX} {level} ({{ITEM.LASTVALUE}})"), "priority": level, "manual_close": 1,
            "comments": MARK, "expression": format!("last(/{HOST}/{CPU_KEY})>=0")}))?;
        let tid = created["triggerids"][0].clone();
        let result = watch_level(api, &tid, level, started);
        if let Err(e) = &result {
            println!("  level {level}: {e}");
        }
        api.call("trigger.delete", json!([tid]))?;
        println!("  trigger deleted (problem resolved)");
        std::thread::sleep(std::time::Duration::from_secs(20));
    }
    println!("\ncpu-levels done; leftover drill triggers: {}", drill_triggers(api)?.len());
    Ok(())
}

/// Wait for the problem, Core's analysis message (not for Information) and the Discord alert, then close it.
fn watch_level(api: &Api, tid: &Value, level: i64, started: i64) -> Result<()> {
    let deadline = started + if level == 1 { 360 } else { 1800 };
    let mut eventid = String::new();
    let (mut analysed, mut discord) = (false, false);
    let mut analysed_at = 0i64;
    while now() < deadline {
        std::thread::sleep(std::time::Duration::from_secs(15));
        if eventid.is_empty() {
            let ev = api.call("problem.get", json!({"output": ["eventid", "clock"], "objectids": [tid]}))?;
            if let Some(e) = ev.get(0) {
                eventid = text(e, "eventid");
                println!("  problem eventid {eventid} after {} s", now() - started);
            }
            continue;
        }
        let ev = api.call("event.get", json!({"eventids": [eventid], "output": ["eventid"], "select_acknowledges": ["userid", "message", "clock"]}))?;
        let acks = ev[0]["acknowledges"].as_array().cloned().unwrap_or_default();
        if !analysed {
            if let Some(a) = acks.iter().find(|a| text(a, "message").chars().count() > 150) {
                analysed = true;
                analysed_at = text(a, "clock").parse().unwrap_or_else(|_| now()); // when Core posted it
                let msg = text(a, "message");
                println!("  analysis posted after {} s: {}", now() - started, msg.chars().take(160).collect::<String>().replace('\n', " "));
            }
        }
        let alerts = api.call("alert.get", json!({"eventids": [eventid], "output": ["alertid", "status", "error", "clock"],
            "selectMediatypes": ["name"]}))?;
        let sent: Vec<&Value> = alerts.as_array().into_iter().flatten()
            .filter(|a| a["mediatypes"].as_array().map(|m| m.iter().any(|t| text(t, "name").contains("Discord"))).unwrap_or(false))
            .collect();
        let ok = sent.iter().filter(|a| text(a, "status") == "1").count();
        let failed: Vec<String> = sent.iter().filter(|a| text(a, "status") == "2").map(|a| text(a, "error")).collect();
        if ok > 0 && !discord {
            discord = true;
            println!("  Discord message(s) sent: {ok}");
        }
        if !failed.is_empty() {
            println!("  Discord FAILED: {}", failed.join("; "));
        }
        let want_analysis = level != 1;
        // 2026-11-30: closing right after the analysis lost the Discord update (levels 3-5): wait
        // for the update message (a 2nd Discord alert), at most 5 minutes after the analysis.
        if discord && !want_analysis {
            break;
        }
        // a repeat of an urgent alert (levels 0 and 5) is not the update: count only messages after the analysis
        let after = sent.iter().filter(|a| text(a, "status") == "1"
            && text(a, "clock").parse::<i64>().unwrap_or(0) >= analysed_at - 5).count();
        if discord && analysed && (after >= 1 || now() - analysed_at > 300) {
            if after == 0 {
                println!("  WARNING: the analysis update did not reach Discord within 5 minutes");
            } else {
                println!("  Discord analysis update sent after {} s", now() - started);
            }
            break;
        }
    }
    if eventid.is_empty() {
        bail!("no problem appeared");
    }
    if level != 1 && !analysed {
        println!("  WARNING: no analysis message on the problem before the deadline");
    }
    if !discord {
        println!("  WARNING: no Discord message was sent");
    }
    api.call("event.acknowledge", json!({"eventids": [eventid], "action": 1 | 2 | 4,
        "message": "NORAS drill finished: closed by noras-setup zabbix-fault cpu-levels (switch not touched)"}))?;
    println!("  problem acknowledged and closed after {} s", now() - started);
    Ok(())
}
