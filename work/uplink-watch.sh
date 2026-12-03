#!/bin/bash
# Read-only watcher for the next real eno52 login-page event (2026-12-02).
# Records every change of noras-uplink's state, the NetworkManager device states and the default
# routes, then (at the end) noras-uplink's journal, NetworkManager's audit lines and the Zabbix
# alerts sent in that window. It never sends anything through eno52 and changes nothing.
# Ends: 30 min after the uplink is back to primary following a portal event, or 3 h after the
# portal event, or after MAX_WAIT_H hours without any event.
set -u
OUT=${1:?log file}
MAX_WAIT_H=${MAX_WAIT_H:-16}
start=$(date '+%F %T'); t0=$(date +%s)
snap() {
    local s; s=$(grep -E '^(mode|reason|backup|deadline)=' /run/noras-uplink/state 2>/dev/null | tr '\n' ' ')
    local d; d=$(nmcli -t -f DEVICE,STATE device 2>/dev/null | grep -E '^(eno52|wlx)' | tr '\n' ' ')
    local r; r=$(ip -4 route show default | sed -E 's/ proto [a-z]+//; s/ src [0-9.]+//' | tr '\n' ';')
    echo "$s| $d| $r"
}
echo "watch started $start (pid $$)" > "$OUT"
last=""; portal_at=0; back_at=0
while :; do
    now=$(date +%s); cur=$(snap)
    if [ "$cur" != "$last" ]; then echo "$(date '+%F %T') $cur" >> "$OUT"; last=$cur; fi
    mode=$(sed -n 's/^mode=//p' /run/noras-uplink/state 2>/dev/null)
    [ "$portal_at" = 0 ] && [ "$mode" = portal ] && portal_at=$now
    if [ "$portal_at" != 0 ] && [ "$mode" = primary ] && [ "$back_at" = 0 ]; then back_at=$now; fi
    if [ "$back_at" != 0 ] && [ "$mode" != primary ]; then back_at=0; fi   # flapped: keep watching
    [ "$back_at" != 0 ] && [ $((now - back_at)) -ge 1800 ] && break
    [ "$portal_at" != 0 ] && [ $((now - portal_at)) -ge 10800 ] && break
    [ "$portal_at" = 0 ] && [ $((now - t0)) -ge $((MAX_WAIT_H * 3600)) ] && break
    sleep 2
done
{
    echo; echo "=== noras-uplink journal since $start"
    journalctl -t noras-uplink --since "$start" --no-pager -o short-iso | grep -v 'refused: wrong token'
    echo; echo "=== NetworkManager audit / rfkill since $start"
    journalctl -u NetworkManager --since "$start" --no-pager -o short-iso | grep -E 'audit:|rfkill' | grep -v 'connection.timestamp'
    echo; echo "=== Zabbix alerts (Uplink) since $start"
    docker exec noras-postgres sh -c "psql -U \${POSTGRES_USER:-postgres} -d noras -At -F ' | ' -c \"SELECT to_char(to_timestamp(clock) AT TIME ZONE 'Asia/Bangkok','HH24:MI:SS'), status, left(subject,100) FROM zabbix.alerts WHERE clock >= $t0 AND subject LIKE '%Uplink%' ORDER BY clock\""
    echo; echo "=== login button presses (Zabbix event notes) since $start"
    docker exec noras-postgres sh -c "psql -U \${POSTGRES_USER:-postgres} -d noras -At -F ' | ' -c \"SELECT to_char(to_timestamp(clock) AT TIME ZONE 'Asia/Bangkok','HH24:MI:SS'), left(message,160) FROM zabbix.acknowledges WHERE clock >= $t0 AND message LIKE '%eno52%' ORDER BY clock\""
    echo; echo "watch ended $(date '+%F %T')"
} >> "$OUT" 2>&1
echo "ended: $OUT"
