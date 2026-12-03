-- Apache Guacamole (web CLI to network devices, user decision 2026-11-27) stores its data in the
-- N.O.R.A.S. database, like Zabbix: role `guacamole` owns only schema `guacamole` and has no
-- privileges on Core's tables. The tables come from noras-access/guacamole-initdb.sql.
-- Core (role noras_core) may read connections and keep the device list in sync (grants below
-- are applied by noras-access/apply-db.sh after the tables exist).
-- Runs on first database initialization only; the password is GUACAMOLE_DB_PASSWORD in
-- noras-database/.env.
\getenv guac_password GUACAMOLE_DB_PASSWORD
CREATE ROLE guacamole LOGIN PASSWORD :'guac_password';
GRANT CONNECT ON DATABASE noras TO guacamole;
CREATE SCHEMA guacamole AUTHORIZATION guacamole;
ALTER ROLE guacamole IN DATABASE noras SET search_path = guacamole;
