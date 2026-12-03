//! 2026-11-30 (user decisions): "Detect operating system" runs on the NORAS host's own Zabbix
//! agent (nmap inside Docker Desktop only sees the VM's network stack: it guessed "Google
//! Fuchsia" for the Cisco switch). The Zabbix server asks the host agent with zabbix_get; the
//! agent may run only `sudo -n /usr/local/sbin/noras-detect-os <target>` (host/detect-os/).
//! Also: the default discovery rule "Local network" (192.168.0.1-254, not our network) is
//! disabled; new devices are found from the switch instead.
use crate::zbx::{text, Api};
use anyhow::{Context, Result};
use serde_json::json;

pub const SCRIPT_NAME: &str = "Detect operating system";
pub const COMMAND: &str = "zabbix_get -s host.docker.internal -p 10050 -t 28 -k 'system.run[\"sudo -n /usr/local/sbin/noras-detect-os {HOST.CONN}\"]'";

pub fn apply(api: &Api) -> Result<()> {
    let sid = api.one("script.get", json!({"filter": {"name": SCRIPT_NAME}}), "scriptid")?.context("script not found")?;
    api.call("script.update", json!({"scriptid": sid, "command": COMMAND, "execute_on": 2,
        "description": "nmap OS detection run on the NORAS host (Zabbix agent2 -> sudo wrapper that accepts one IPv4/host name). N.O.R.A.S. 2026-11-30."}))?;
    println!("script '{SCRIPT_NAME}': runs on the host agent through noras-detect-os");
    let rules = api.call("drule.get", json!({"output": ["druleid", "name", "status"], "filter": {"name": "Local network"}}))?;
    for r in rules.as_array().into_iter().flatten() {
        if text(r, "status") == "0" {
            api.call("drule.update", json!({"druleid": r["druleid"], "status": 1}))?;
            println!("discovery rule 'Local network' (192.168.0.1-254) disabled");
        }
    }
    Ok(())
}

pub fn run() -> Result<()> {
    apply(&Api::login()?)
}
