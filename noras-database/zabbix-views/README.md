# Zabbix inside the N.O.R.A.S. database

The user decided on 2026-11-24 that **Zabbix has no database of its own**.
Zabbix server and the Zabbix frontend connect directly to N.O.R.A.S. PostgreSQL
(`noras-postgres`) on the `noras_database` network.

| Schema in database `noras` | Owner | Who may read |
|---|---|---|
| `public` (Core: events, incidents, …) | Core role | Core (read-write), Grafana (read-only). The `zabbix` role cannot read it. |
| `zabbix` (all ~200 Zabbix tables) | role `zabbix` | Zabbix only. Core and Grafana cannot read it. |
| `noras_zabbix` (curated views) | `postgres` | Core and Grafana (`SELECT`) |

The views leave out Zabbix secrets: `items.password`, `hosts.ipmi_*`, and
`alerts.sendto`, which holds the webhook token.

| View | Content |
|---|---|
| `noras_zabbix.hosts` | Monitored hosts with host groups, inventory, and maintenance state |
| `noras_zabbix.interfaces` | Agent and SNMP interfaces with their availability |
| `noras_zabbix.items` | Items with key, units, value type, state, and error |
| `noras_zabbix.item_latest` | Latest numeric value per item (last 24 h) |
| `noras_zabbix.problems_open` | Open problems with severity, host, and tags |
| `noras_zabbix.trigger_events` | Trigger problem/ok events |
| `noras_zabbix.trends_hourly` | Hourly min/avg/max summaries |

Zabbix alerts still reach Core through the webhook
(`POST /integrations/zabbix/events`) and are stored as Events.

## Setup

- **Fresh install:** `init/03-create-zabbix-role.sql` creates role `zabbix` and
  schema `zabbix`. It needs `ZABBIX_DB_USER` and `ZABBIX_DB_PASSWORD` in
  `noras-database/.env`; the password must match `zabbix/.env`. Zabbix creates
  its tables on its first start.
- **After Zabbix has created its tables:** run
  `bash noras-database/zabbix-views/apply.sh`.

## Notes

- Zabbix history grows inside the N.O.R.A.S. database. Zabbix housekeeping
  trims it.
- Back up the whole `noras` database to include Zabbix.
- The data from the former separate Zabbix DB was migrated with history intact.
  - The pre-merge dump is in
    `Athena/work/backups/zabbix-db-before-merge-2026-11-24.dump`.
  - The old Docker volume `noras-zabbix_db_data` was deleted on 2026-11-24, so
    the dump is now the only copy of the pre-merge Zabbix DB.
