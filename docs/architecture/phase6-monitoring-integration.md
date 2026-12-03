# Phase 6 — Monitoring Integration

## Scope and constraints

- Keep each external service in its own container and persistent storage.
- N.O.R.A.S. Core remains independent of monitoring services and receives selected evidence through its API.
- Transport policy (revised 2026-11-24, replaces the earlier TCP-only rule): device monitoring uses **SNMP**, polled by Zabbix. Use **SNMPv3 `authPriv`** only (SHA-family auth, AES privacy) with a read-only view and a device ACL limited to the Zabbix server; do not enable SNMPv1/v2c communities or SNMP write access. SNMP polling (UDP/161) is the only UDP exception. Other integrations stay TCP (HTTP APIs, TCP Syslog, SSH for Oxidized). SNMP traps (UDP/162) and ICMP probes stay disabled unless separately approved.
- Network-device access is read-only. Do not provide configuration-write tasks to Core, Zabbix, or Oxidized; SNMP views must not include write access.
- Alerting is owned by Zabbix: triggers fire actions that send a webhook to Core (`POST /integrations/zabbix/events`, Bearer token). Prometheus is kept for service metrics only.
- Treat device output, inventory fields, and saved configurations as untrusted evidence.
- Use service/API credentials with least privilege. (Revised 2026-11-24.) The earlier rule "external services must not connect to Core PostgreSQL directly" dated from the Netmiko design, when the collector had no database of its own. With Zabbix as the monitoring and management platform, **Zabbix may connect directly to every N.O.R.A.S. data store**: N.O.R.A.S. PostgreSQL (its own schema `zabbix`), NetBox PostgreSQL and Redis, Loki, and Oxidized. Access level (explicit user decision, 2026-11-24): the user granted Zabbix **full access** — role `zbx_monitor` (used by the Zabbix agent2 sidecar) is **SUPERUSER** in N.O.R.A.S. PostgreSQL and NetBox PostgreSQL, and the NetBox Redis password gives full Redis access; `zabbix` remains owner of schema `zabbix`. This deliberately overrides least privilege for Zabbix; protect the `zbx_monitor` password (secret macro in Zabbix, ignored `.env` files) accordingly. Other services (Prometheus, Loki, NetBox, Oxidized, Hermes) still must not connect to N.O.R.A.S. PostgreSQL.
- Database boundary (2026-11-24): Zabbix has no separate database; Zabbix server/web use schema `zabbix` in database `noras` as role `zabbix` (no privileges on Core's `public` tables). Core and Grafana read Zabbix data only through the secret-free views in schema `noras_zabbix`.
- Management: **Zabbix is the primary management console** (hosts, templates, triggers, problems, actions, maintenance). Grafana remains the complementary visualization layer and links to Zabbix; both are used together in practice.

## GitHub repository comparison

| Role | Repository | Fit for N.O.R.A.S. | Decision |
|---|---|---|---|
| Metrics and time-series storage | [prometheus/prometheus](https://github.com/prometheus/prometheus) | Scrapes HTTP/TCP endpoints and stores metrics; metrics remain outside Core PostgreSQL. Latest checked release: `v3.16.0`. | Adopt for server/application metrics. |
| TCP/HTTP availability checks | [prometheus/blackbox_exporter](https://github.com/prometheus/blackbox_exporter) | Supports TCP and HTTP probes, which fit the transport policy. Latest checked release: `v0.29.1`. | Adopt for service/device TCP reachability checks; do not use ICMP probes. |
| Host metrics | [prometheus/node_exporter](https://github.com/prometheus/node_exporter) | Exposes host metrics for Prometheus scraping over HTTP/TCP. Latest checked release: `v1.12.1`. | Use on Ubuntu host with a loopback or firewall-restricted listener. |
| Network inventory / source of truth | [netbox-community/netbox](https://github.com/netbox-community/netbox) and [netbox-community/netbox-docker](https://github.com/netbox-community/netbox-docker) | NetBox provides inventory/IPAM/DCIM and an API. The community Docker deployment is a starting point; NetBox has separate PostgreSQL and Redis requirements. Latest checked: NetBox `v4.7.5`, netbox-docker `5.1.1`. | Adopt later with its own PostgreSQL, Redis, and volumes; connect Core through a restricted API token, never direct DB access. |
| Configuration backup | [ytti/oxidized](https://github.com/ytti/oxidized) | Retrieves device configuration and can keep Git history. Latest checked release: `0.37.0`. Its README advertises UDP syslog triggers, which must stay disabled for this project. | Adopt after device compatibility and maintenance review; use SSH/TCP and a read-only account. |
| Visualization | [grafana/grafana](https://github.com/grafana/grafana) | Visualizes Prometheus metrics and Loki logs without becoming a primary database. Latest checked release: `v13.3.1`. | Adopt; configure Prometheus and Loki as data sources. |
| Device polling, triggers, alerting | [zabbix/zabbix-docker](https://github.com/zabbix/zabbix-docker) (Zabbix 8.0 LTS; upgraded from 7.0 LTS on 2026-11-30) | Polls network devices over SNMP with vendor templates (Cisco IOS by SNMP), host groups, triggers, and actions; webhook media types deliver alerts. Used by the related research in `Remember/` (Zabbix + SNMP + Docker + Grafana + webhook/LINE). Checked image: `8.0.0` (was `7.0.32`). | **Adopted 2026-11-24.** Own container set and PostgreSQL; webhook to Core; Grafana via Zabbix plugin. Replaces Netmiko. |
| ~~Read-only CLI diagnostics~~ | [ktbyers/netmiko](https://github.com/ktbyers/netmiko) | SSH/TCP CLI library; was the first PoC collector. | **Removed 2026-11-24** — replaced by Zabbix SNMP polling; collector, Core poller, dashboards, and venv package deleted. |
| Multi-device dispatch | [nornir-automation/nornir](https://github.com/nornir-automation/nornir) + [ktbyers/nornir_netmiko](https://github.com/ktbyers/nornir_netmiko) | Nornir manages inventory/task dispatch; the plugin supplies Netmiko tasks. The plugin exposes both read and write operations, so the application must restrict task selection. Latest checked: Nornir `v3.6.1`; plugin `1.0.1` (2023). | Not planned: Zabbix handles multi-device polling. |
| CLI output parsing | [networktocode/ntc-templates](https://github.com/networktocode/ntc-templates) | TextFSM templates parse command output into structured records. Latest checked release: `v9.3.0`. | Not planned: no CLI collector after Netmiko removal. |
| Alternative SSH/CLI library | [carlmontanari/scrapli](https://github.com/carlmontanari/scrapli) | Supports SSH/TCP and network devices; latest checked release: `v2.0.3`. | Not planned: no CLI collector after Netmiko removal. |
| Offline configuration analysis | [batfish/batfish](https://github.com/batfish/batfish) | Analyzes configuration snapshots without direct device access, aligning with evidence-based and least-privilege principles. Latest checked release: `v2026.08.27`. | Defer until Oxidized provides versioned snapshots. |
| SNMP metrics | [prometheus/snmp_exporter](https://github.com/prometheus/snmp_exporter) | Official exporter for SNMP metrics; its documented default workflow targets switches, APs, and routers. Its SNMP role is now covered by Zabbix. | Not needed: Zabbix performs SNMPv3 polling directly. |

## Recommended order

1. Prometheus with persistent storage and a loopback/restricted listener, for service metrics only.
2. Grafana with Prometheus, Loki, and Zabbix (plugin) as data sources; use read-only credentials/tokens.
3. Zabbix 7.0 LTS using N.O.R.A.S. PostgreSQL (schema `zabbix`); add devices with SNMPv3 `authPriv` and Cisco SNMP templates, one target at a time.
4. Zabbix webhook media type → Core `POST /integrations/zabbix/events`; trigger action for problem, recovery, and update.
5. NetBox Docker deployment with isolated PostgreSQL/Redis storage and a restricted API token for Core integration.
6. Oxidized over SSH/TCP after confirming model support for the exact Cisco router, Catalyst switch, and AP IOS versions. Store backups in a restricted Git repository and disable UDP triggers.
7. Batfish against saved Oxidized snapshots afterward.

## Current implementation checkpoint

- Zabbix stack (`noras-core/noras-monitoring/zabbix/`): server and frontend, data in N.O.R.A.S. PostgreSQL schema `zabbix`; ICMP pingers and SNMP traps disabled. No device hosts are configured yet.
- Core accepts Zabbix webhooks at `POST /integrations/zabbix/events` (Bearer token, validation, deduplication by Zabbix event ID and status) and stores them as `zabbix.*` Events.
- The importable webhook media type is `zabbix/media-types/noras-core-webhook.yaml`.
- Grafana installs the Zabbix app plugin and provisions a `Zabbix` data source plus the *N.O.R.A.S. Devices (Zabbix SNMP)* dashboard; it stays empty until a device is polled.
- Prometheus scrapes itself, Loki, and Fluent Bit. Its alerting role was dropped.
- Netmiko was removed: collector container, Core poller (`app/integrations/netmiko.py`), its tests, Netmiko-only dashboards (devices, interfaces, topology), env variables, and the venv packages.
- Not running on a host yet: Zabbix templates against real devices, NetBox, and Oxidized remain future work. CDP/LLDP topology is not collected after Netmiko removal.

## Compatibility and validation gates

- Test the listed Cisco 2900, WS-C3560CG-8TC-S, IOS 12.2(55)EX2, and AP 2700 IOS 15.3(3)JA3 individually. Upstream platform labels alone do not prove exact-version compatibility.
- Do not configure a device credential until the target-specific read-only privilege model is verified (SNMPv3 user + read-only view + ACL).
- Keep Core and inventory services connected by API, not unrestricted database access.
- Monitor cardinality and storage separately: Prometheus owns service metrics; Zabbix owns device metrics, triggers, and alert history; Loki owns raw logs; NetBox owns inventory; Oxidized/Git owns configuration history.
- Keep N.O.R.A.S. project version at `0.0.1`; upstream component releases do not change it.
