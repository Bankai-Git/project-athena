//! N.O.R.A.S. setup and admin tools (Rust port of the Python scripts, 2026-11-29).
//! Run from the NORAS directory. Zabbix tools log in as ZABBIX_API_USER (Admin) with
//! ZABBIX_API_PASSWORD or a password typed without echo.
mod access;
mod datastore;
mod detect_os;
mod devices;
mod downlink;
mod discord;
mod exam_account;
mod fault;
mod geolocation;
mod guacamole_admin;
mod hermes_monitoring;
mod db_items;
mod iface_speed;
mod internet;
mod learning_monitoring;
mod oxidized_restore;
mod package_trigger;
mod server_health;
mod skills_monitoring;
mod sandbox;
mod snmp;
mod switch;
mod topology;
mod uplink;
mod zbx;

const HELP: &str = "noras-setup <command>
  zabbix-topology      neighbours template, fast checks, syslog/config triggers, map sharing
  zabbix-internet      host-OS Internet checks and trigger
  zabbix-learning      'Hermes learning paused: no Internet' item and trigger
  zabbix-hermes        Zabbix <-> Hermes Agent checks and Global view row
  zabbix-datastores    data-store hosts (Postgres, Netbox, Loki, Oxidized)
  zabbix-discord       Discord media type, user and actions
  zabbix-devices       device network: template, items, Detect/Undetect menu (2026-11-30)
  zabbix-downlink      downlink eno49: port/VLAN/DHCP items and triggers on 'Zabbix server' (2026-11-30)
  zabbix-detect-os     'Detect operating system' via the host agent; disable the default discovery rule
  zabbix-apply-20261130  zabbix-discord + zabbix-detect-os with one login (severity names/colours 2026-11-30)
  zabbix-skills        Hermes Skills host, discovery, dashboard, admin menu
  zabbix-switch        SW-2960S-01 by SNMPv3 (checks the passphrases first) and map
  zabbix-package-info  package-change trigger -> Information
  zabbix-iface-speed   interface speed items: no link / unreadable -> 0 (Linux templates, 2026-12-01)
  zabbix-db-items      PostgreSQL 17+/Valkey: disable gone items, Redis mode from server_mode (2026-12-01)
  zabbix-server-health disable 'Zabbix server health' items of processes NORAS does not run (2026-12-01)
  zabbix-geolocation   hosts on the Geomap
  zabbix-fault start|stop|urgent-start [0|5]|urgent-stop|cpu-levels [from] [to]|cpu-levels-stop   fault drill on the switch
  zabbix-access        'Open CLI' / 'Config history' menus, Guacamole monitoring
  zabbix-uplink        noras-uplink mode items/triggers, map script 'open eno52 for login', Discord button (2026-12-01)
  snmp-check           try SNMPv3 passphrases against the switch (stores nothing)
  oxidized-restore list|diff <ver>|serve <ver> [node] [--minutes N]
  guacamole-admin      create or reset a Guacamole administrator
  exam-account         store the noras-exam switch account (0600, outside Dropbox)
  sandbox-keys         hermes-sandbox: client key, pinned host key, cache-only pg_service (2026-12-02)";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).map(|s| s.to_vec()).unwrap_or_default();
    let result = match args.first().map(String::as_str) {
        Some("zabbix-topology") => topology::run(),
        Some("zabbix-internet") => internet::run(),
        Some("zabbix-learning") => learning_monitoring::run(),
        Some("zabbix-hermes") => hermes_monitoring::run(),
        Some("zabbix-datastores") => datastore::run(),
        Some("zabbix-discord") => discord::run(),
        Some("zabbix-detect-os") => detect_os::run(),
        Some("zabbix-devices") => devices::run(),
        Some("zabbix-downlink") => downlink::run(),
        Some("zabbix-apply-20261130") => discord::run().and_then(|_| detect_os::run()),
        Some("zabbix-skills") => skills_monitoring::run(),
        Some("zabbix-switch") => switch::run(),
        Some("zabbix-package-info") => package_trigger::run(),
        Some("zabbix-iface-speed") => iface_speed::run(),
        Some("zabbix-db-items") => db_items::run(),
        Some("zabbix-server-health") => server_health::run(),
        Some("zabbix-geolocation") => geolocation::run(),
        Some("zabbix-fault") => fault::run(&rest),
        Some("zabbix-access") => access::run(),
        Some("zabbix-uplink") => uplink::run(),
        Some("snmp-check") => switch::check(),
        Some("oxidized-restore") => oxidized_restore::run(&rest),
        Some("guacamole-admin") => guacamole_admin::run(),
        Some("exam-account") => exam_account::run(),
        Some("sandbox-keys") => sandbox::run(),
        _ => {
            println!("{HELP}");
            return;
        }
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
