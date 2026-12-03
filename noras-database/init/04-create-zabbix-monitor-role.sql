-- Zabbix access role for agent2 (template "PostgreSQL by Zabbix agent 2").
-- SUPERUSER by explicit user decision (2026-11-24): Zabbix may fully access the DBs.
-- First initialization only; ZABBIX_MONITOR_DB_PASSWORD comes from noras-database/.env.
-- The same role is created manually in NetBox's PostgreSQL (see
-- noras-core/noras-monitoring/README.md, "Zabbix monitors every data store").
\getenv mon_password ZABBIX_MONITOR_DB_PASSWORD
CREATE ROLE zbx_monitor LOGIN PASSWORD :'mon_password';
GRANT pg_monitor TO zbx_monitor;
-- 2026-11-24: user granted Zabbix full access to the databases.
ALTER ROLE zbx_monitor SUPERUSER;
GRANT CONNECT ON DATABASE noras TO zbx_monitor;
