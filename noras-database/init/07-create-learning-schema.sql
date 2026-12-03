-- Schema `learning` (user decision 2026-11-27): the catalogue of what Hermes learned (skills,
-- their history, admin update/delete requests). Owned by Core's role, which creates the tables
-- with Alembic (migration 0012). Grafana may read it. Hermes is SUPERUSER and sees it anyway.
-- Runs on first database initialization only.
\getenv core_user NORAS_DB_USER
CREATE SCHEMA IF NOT EXISTS learning AUTHORIZATION :"core_user";
GRANT USAGE ON SCHEMA learning TO grafana_reader;
ALTER DEFAULT PRIVILEGES FOR ROLE :"core_user" IN SCHEMA learning GRANT SELECT ON TABLES TO grafana_reader;
