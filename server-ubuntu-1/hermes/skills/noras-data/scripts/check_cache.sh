#!/bin/bash
# Is the Hermes cache fresh? (cache-only check, 2026-12-02)
#   check_cache.sh            # both caches: noras_cache and netbox_cache
#   check_cache.sh noras      # one cache (noras | netbox)
# Hermes' tools run in hermes-sandbox, which reaches the caches only, never the primaries
# (user decision 2026-12-02 "ใช้แค่ Cache"); the earlier row-by-row comparison with the primaries
# is kept in work/check_cache.with-primaries.sh for the administrator. Per cache:
#   1. the cache is a standby (in recovery), replay is not paused, it receives a WAL stream, and
#      within 30 s it has applied all WAL it received (PostgreSQL 17 recovery functions
#      pg_last_wal_receive_lsn / pg_last_wal_replay_lsn / pg_wal_lsn_diff, readable by role hermes);
#   2. Zabbix (its data is in noras_cache) says the cache's primary has >= 1 standby and lag under
#      16 MB, and that value is under 5 minutes old (stale data also means noras_cache stopped).
# Exit 0 = OK; 1 = FAIL (then do not trust the cache: tell the administrator what failed).
set -uo pipefail
MAX_AGE_S=300
MAX_LAG_B=16777216
q() { psql "service=$1" -XAtq -v ON_ERROR_STOP=1 -c "$2"; }

check() {
  local db=$1 cache=$1_cache zhost
  case "$db" in noras) zhost=noras-postgres ;; netbox) zhost=netbox ;; *) echo "FAIL: unknown cache '$db' (noras | netbox)"; return 1 ;; esac
  echo "== $cache"
  local st
  st=$(q "$cache" "SELECT pg_is_in_recovery(), pg_is_wal_replay_paused()") || { echo "FAIL: $cache unreachable"; return 1; }
  [ "${st%%|*}" = t ] || { echo "FAIL: $cache is not a standby"; return 1; }
  [ "${st##*|}" = f ] || { echo "FAIL: replay is paused on $cache"; return 1; }
  local i caught=""
  for i in $(seq 1 30); do
    # replay >= receive: after a restart the receive position starts at the segment it resumed
    # from, behind what was already replayed; NULL receive = no WAL stream at all
    caught=$(q "$cache" "SELECT CASE WHEN pg_last_wal_receive_lsn() IS NULL THEN 'nostream'
      WHEN pg_wal_lsn_diff(pg_last_wal_replay_lsn(), pg_last_wal_receive_lsn()) >= 0 THEN 't' ELSE 'f' END") || caught=""
    [ "$caught" = t ] && break
    sleep 1
  done
  [ "$caught" = nostream ] && { echo "FAIL: $cache receives no WAL stream from its primary"; return 1; }
  [ "$caught" = t ] || { echo "FAIL: $cache has received WAL it has not applied after 30 s"; return 1; }
  local z
  z=$(q noras_cache "SELECT
        max(value::numeric) FILTER (WHERE name = 'Replication: Standby count'),
        max(value::numeric) FILTER (WHERE name = 'Replication: Lag in bytes'),
        floor(extract(epoch FROM now() - max(collected_at)))::int
      FROM noras_zabbix.item_latest
      WHERE technical_name = '$zhost' AND name IN ('Replication: Standby count', 'Replication: Lag in bytes')") \
    || { echo "FAIL: cannot read Zabbix replication items from noras_cache"; return 1; }
  local count lag age
  IFS='|' read -r count lag age <<<"$z"
  [ -n "$count" ] && [ -n "$age" ] || { echo "FAIL: no Zabbix replication data for $zhost"; return 1; }
  [ "$age" -le "$MAX_AGE_S" ] || { echo "FAIL: Zabbix data for $zhost is ${age} s old (noras_cache not updating, or Zabbix stopped)"; return 1; }
  [ "${count%.*}" -ge 1 ] || { echo "FAIL: Zabbix says $zhost has no standby (cache disconnected)"; return 1; }
  [ "${lag%.*}" -le "$MAX_LAG_B" ] || { echo "FAIL: replication lag of $zhost is $lag bytes"; return 1; }
  echo "OK: standby, all received WAL applied; Zabbix ${age} s ago: $count standby, lag $lag bytes"
}

rc=0
for db in ${1:-noras netbox}; do check "$db" || rc=1; done
[ $rc -eq 0 ] && echo "OK" || echo "MISMATCH: do not trust the cache; tell the administrator the lines above"
exit $rc
