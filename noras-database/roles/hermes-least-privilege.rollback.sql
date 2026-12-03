-- Rollback of hermes-least-privilege.sql (spec/SPEC-hermes-least-privilege.md).
-- Run as the database superuser on noras-postgres (database noras) AND on netbox-db (database
-- netbox): gives role hermes back exactly the flags it had before 2026-12-01 (SUPERUSER +
-- REPLICATION; see work/hermes-priv-baseline/before/roles-*.sql). The SELECT grants made by the
-- change can stay: a superuser ignores them. Also, if the caches were moved to hermes_replicator:
-- put `host replication hermes samenet scram-sha-256` back in pg_hba.conf (reload), set
-- REPLICATION_USER=hermes / REPLICATION_PASSWORD=$HERMES_DB_PASSWORD in server-ubuntu-1/.env and
-- restart hermes-cache-noras / hermes-cache-netbox.
ALTER ROLE hermes SUPERUSER REPLICATION;
