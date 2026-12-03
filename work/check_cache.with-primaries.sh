#!/bin/bash
# Verify that the Hermes cache matches the N.O.R.A.S. databases.
#   check_cache.sh            # check both pairs: noras/noras_cache and netbox/netbox_cache
#   check_cache.sh noras      # check one pair
# For each pair it:
#   1. reads the primary's flushed WAL position and waits (up to 30 s) until the
#      cache has replayed at least that far,
#   2. compares the exact row count of every table on both sides,
#   3. re-checks any differing table once (a busy table can change between reads).
# Exit 0 = cache matches; 1 = mismatch or cache unreachable/stale.
# 2026-12-01 (Hermes least privilege): role hermes may not read every table any more. Only the
# tables it may read are compared; a table it may read only in part (secret columns hidden) is
# counted through its first readable column, the same way on both sides. Replication state comes
# from WAL positions only (pg_stat_replication details need extra rights).
set -uo pipefail
q() { psql "service=$1" -XAtq -v ON_ERROR_STOP=1 -c "$2"; }

# counts <service> [table]: "schema.table|rows" for every table hermes may read (or just one)
counts() {
  local only=""
  [ -n "${2:-}" ] && only="AND n.nspname||'.'||c.relname = '$2'"
  q "$1" "SELECT name, (xpath('/row/c/text()',
      query_to_xml(format('SELECT count(%s) AS c FROM %I.%I', e, nsp, rel), false, true, '')))[1]::text
    FROM (SELECT n.nspname AS nsp, c.relname AS rel, n.nspname||'.'||c.relname AS name,
                 CASE WHEN has_table_privilege(c.oid, 'SELECT') THEN '*'
                      ELSE (SELECT quote_ident(a.attname) FROM pg_attribute a
                            WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
                              AND has_column_privilege(c.oid, a.attnum, 'SELECT')
                            ORDER BY a.attnum LIMIT 1) END AS e
          FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
          WHERE c.relkind IN ('r','p') AND n.nspname NOT IN ('pg_catalog','information_schema')
            AND n.nspname NOT LIKE 'pg_toast%' $only) s
    WHERE e IS NOT NULL ORDER BY 1"
}

check() {
  local db=$1 cache=$1_cache rc=0
  echo "== $db -> $cache"
  local target replay
  target=$(q "$db" "SELECT pg_current_wal_flush_lsn()") || { echo "FAIL: primary $db unreachable"; return 1; }
  for _ in $(seq 1 30); do
    replay=$(q "$cache" "SELECT pg_last_wal_replay_lsn()") || { echo "FAIL: cache $cache unreachable"; return 1; }
    [ "$(q "$db" "SELECT '$replay'::pg_lsn >= '$target'::pg_lsn")" = t ] && break
    sleep 1
  done
  local lag delay
  lag=$(q "$db" "SELECT greatest(0, pg_wal_lsn_diff('$target', '$replay'))")
  delay=$(q "$cache" "SELECT coalesce(round(extract(epoch FROM now() - pg_last_xact_replay_timestamp()))::text || 's ago', 'none yet')")
  echo "primary WAL $target | cache replayed $replay | behind ${lag} bytes | last replayed txn ${delay}"
  if [ "${lag%.*}" -gt 0 ] 2>/dev/null; then echo "FAIL: cache did not catch up within 30 s"; rc=1; fi

  local a b diff
  a=$(counts "$db"); b=$(counts "$cache")
  diff=$(diff <(echo "$a") <(echo "$b") | grep '^[<>]' | cut -c3- | cut -d'|' -f1 | sort -u)
  # A table being written right now (e.g. zabbix.history) changes between reads.
  # Re-read it as: primary count x1 -> cache caught up past that point -> cache
  # count y -> primary count x2. The cache is consistent when y == x1, or y lies
  # between x1 and x2 (it shows the primary at some moment during the check).
  local still="" busy=""
  for t in $diff; do
    local x1 x2 y lsn ok=""
    for _ in 1 2 3; do
      x1=$(counts "$db" "$t" | cut -d'|' -f2) ; lsn=$(q "$db" "SELECT pg_current_wal_flush_lsn()")
      for _ in $(seq 1 10); do
        [ "$(q "$db" "SELECT '$(q "$cache" "SELECT pg_last_wal_replay_lsn()")'::pg_lsn >= '$lsn'")" = t ] && break; sleep 0.5
      done
      y=$(counts "$cache" "$t" | cut -d'|' -f2); x2=$(counts "$db" "$t" | cut -d'|' -f2)
      lo=$(( x1 < x2 ? x1 : x2 )); hi=$(( x1 > x2 ? x1 : x2 ))
      if [ "$y" -ge "$lo" ] && [ "$y" -le "$hi" ]; then ok=1; [ "$x1" != "$x2" ] && busy+="$t "; break; fi
      sleep 1
    done
    [ -z "$ok" ] && still+="$t primary=$x1..$x2 cache=$y"$'\n'
  done
  echo "tables compared: $(echo "$a" | wc -l)"
  [ -n "$busy" ] && echo "busy tables (changing during the check, cache within range): $busy"
  if [ -n "$still" ]; then echo "MISMATCH:"; printf '%s' "$still"; rc=1; else echo "OK: every table matches the primary"; fi
  return $rc
}

status=0
for db in ${1:-noras netbox}; do check "$db" || status=1; done
exit $status
