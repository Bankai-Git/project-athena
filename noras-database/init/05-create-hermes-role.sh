#!/bin/sh
# Role hermes for Hermes Agent (Container group SERVER UBUNTU 1).
# FULL ACCESS by explicit user decision (2026-11-25): SUPERUSER, plus REPLICATION
# so the Hermes cache (a hot-standby copy in SERVER UBUNTU 1) can stream WAL.
# First initialization only; HERMES_DB_PASSWORD comes from noras-database/.env.
# NetBox PostgreSQL gets the same role by hand (see server-ubuntu-1/README.md).
set -eu
psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -v pw="$HERMES_DB_PASSWORD" <<'SQL'
CREATE ROLE hermes LOGIN SUPERUSER REPLICATION PASSWORD :'pw';
SELECT pg_create_physical_replication_slot('hermes_cache_noras');
ALTER SYSTEM SET max_slot_wal_keep_size = '2GB';
SQL
printf '\n# Hermes cache standby (SERVER UBUNTU 1)\nhost replication hermes samenet scram-sha-256\n' >> "$PGDATA/pg_hba.conf"
