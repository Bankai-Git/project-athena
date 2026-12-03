-- Read-only role for Grafana's "N.O.R.A.S. PostgreSQL" data source.
-- Runs on first database initialization only. Values come from
-- GRAFANA_DB_USER / GRAFANA_DB_PASSWORD in noras-database/.env and must match
-- GF_POSTGRES_USER / GF_POSTGRES_PASSWORD in noras-core/noras-monitoring/.env.
\getenv reader_user GRAFANA_DB_USER
\getenv reader_password GRAFANA_DB_PASSWORD
\getenv app_user NORAS_DB_USER
CREATE ROLE :"reader_user" LOGIN PASSWORD :'reader_password';
GRANT CONNECT ON DATABASE noras TO :"reader_user";
GRANT USAGE ON SCHEMA public TO :"reader_user";
GRANT SELECT ON ALL TABLES IN SCHEMA public TO :"reader_user";
-- Tables created later by Core's Alembic migrations (owned by the app role).
ALTER DEFAULT PRIVILEGES FOR ROLE :"app_user" IN SCHEMA public
  GRANT SELECT ON TABLES TO :"reader_user";
