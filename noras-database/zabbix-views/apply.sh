#!/usr/bin/env bash
# (Re)create the curated Zabbix views in schema noras_zabbix. Run from the NORAS
# directory after Zabbix has created its tables in schema zabbix:
#   bash noras-database/zabbix-views/apply.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
set -a; . noras-database/.env; set +a
docker exec -i -e NORAS_DB_USER -e GRAFANA_DB_USER noras-postgres \
  psql -v ON_ERROR_STOP=1 -q -U postgres -d noras < noras-database/zabbix-views/views.sql
docker exec noras-postgres psql -U postgres -d noras -Atc \
  "select 'noras_zabbix views: ' || count(*) from information_schema.views where table_schema='noras_zabbix'"
