#!/bin/sh
# Hermes cache = a read-only hot standby of a N.O.R.A.S. PostgreSQL primary.
# On first start it clones the primary with pg_basebackup through a physical
# replication slot, then streams WAL forever, so the copy stays identical to the
# primary (only replication lag apart). Hermes reads here and writes to the primary.
#
# Env: PRIMARY_HOST, REPLICATION_SLOT, REPLICATION_USER, REPLICATION_PASSWORD, PGDATA.
# 2026-12-01 (Hermes least privilege): replication uses its own role hermes_replicator, whose
# password lives only in server-ubuntu-1/.env (a replication role can copy the whole database).
# Without REPLICATION_USER the old role hermes / HERMES_DB_PASSWORD is used (rollback).
set -eu
REPL_USER=${REPLICATION_USER:-hermes}
REPL_PASSWORD=${REPLICATION_PASSWORD:-${HERMES_DB_PASSWORD:-}}

if [ ! -s "$PGDATA/PG_VERSION" ]; then
  mkdir -p "$PGDATA"
  chown -R postgres:postgres "$(dirname "$PGDATA")"
  chmod 700 "$PGDATA"
  export PGPASSWORD="$REPL_PASSWORD"
  until pg_isready -q -h "$PRIMARY_HOST" -p 5432; do
    echo "waiting for primary $PRIMARY_HOST"; sleep 3
  done
  echo "cloning $PRIMARY_HOST through slot $REPLICATION_SLOT"
  gosu postgres pg_basebackup -h "$PRIMARY_HOST" -U "$REPL_USER" -D "$PGDATA" \
    -X stream -S "$REPLICATION_SLOT" -c fast -P
  gosu postgres touch "$PGDATA/standby.signal"
fi

# Keep the connection settings in sync with .env on every start.
gosu postgres sh -c "cat > '$PGDATA/conf.d.hermes-standby.conf'" <<EOF
primary_conninfo = 'host=$PRIMARY_HOST port=5432 user=$REPL_USER password=$REPL_PASSWORD application_name=$REPLICATION_SLOT'
primary_slot_name = '$REPLICATION_SLOT'
hot_standby = on
hot_standby_feedback = on
max_standby_streaming_delay = 30s
EOF
chmod 600 "$PGDATA/conf.d.hermes-standby.conf"
grep -q "conf.d.hermes-standby.conf" "$PGDATA/postgresql.conf" ||
  echo "include_if_exists = 'conf.d.hermes-standby.conf'" >> "$PGDATA/postgresql.conf"

exec docker-entrypoint.sh postgres
