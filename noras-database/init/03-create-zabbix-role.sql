-- Zabbix stores its data in the N.O.R.A.S. database (decided 2026-11-24).
-- Role `zabbix` owns only schema `zabbix`; it has no privileges on Core's tables
-- in schema public. Zabbix's own entrypoint creates the tables on first start.
-- Runs on first database initialization only; values come from
-- ZABBIX_DB_USER / ZABBIX_DB_PASSWORD in noras-database/.env (same password as
-- noras-core/noras-monitoring/zabbix/.env).
\getenv zbx_user ZABBIX_DB_USER
\getenv zbx_password ZABBIX_DB_PASSWORD
CREATE ROLE :"zbx_user" LOGIN PASSWORD :'zbx_password';
GRANT CONNECT ON DATABASE noras TO :"zbx_user";
CREATE SCHEMA zabbix AUTHORIZATION :"zbx_user";
ALTER ROLE :"zbx_user" IN DATABASE noras SET search_path = zabbix;
