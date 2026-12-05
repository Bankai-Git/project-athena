#!/usr/bin/env bash
# Deploy in the gap after the VLAN make-up (23:15) and before the 00:00 session (user approved 2026-12-04 ~20:20).
# 1. memory-guard: host_name_found (trusted site names are not host names), topic_terms (network acronyms).
# 2. core: EventFeed (stay subscribed to run events; Hermes drops them after 300 s otherwise) + one log line per watch tick.
# 3. guard: the Typhoon helper may read fetched pages in ~/.hermes/cache/web/ (sandbox).
# Refuses to run while any Hermes work is due or in flight.
set -euo pipefail
cd "$(dirname "$0")/.."
D="docker --context desktop-linux"
P="$D exec noras-postgres psql -U postgres -d noras -At -c"

busy=$($P "select count(*) from outbox_records where status in ('pending','processing') and message_type like 'hermes.%' and (status='processing' or available_at <= now())")
# an open make-up window counts only while its session is not closed (user 21:50: the make-up closed early at 21:15, deploy now)
active=$($P "select count(*) from learning_makeup_windows m where m.start_at <= now() and m.end_at > now() and not exists (select 1 from learning.session_phases p where p.session_start = m.start_at and p.closed_at is not null)")
hour=$(TZ=Asia/Bangkok date +%H)
if [ "$busy" != "0" ] || [ "$active" != "0" ] || [ "$hour" = "00" ]; then
  echo "NOT NOW: hermes work=$busy, active make-up=$active, hour=$hour"; exit 1
fi

echo "== guard"
cp -p server-ubuntu-1/hermes/hooks/memory-guard work/memory-guard.before-$(date +%Y%m%d-%H%M)
cp noras-rs/dist/memory-guard server-ubuntu-1/hermes/hooks/memory-guard
$D exec hermes hermes hooks revoke /opt/noras-hooks/memory-guard || true
$D restart hermes
for i in $(seq 1 30); do
  sleep 5
  $D exec hermes hermes hooks doctor >/tmp/hooks-doctor.txt 2>&1 && break || true
done
tail -5 /tmp/hooks-doctor.txt
$D exec hermes sh -c 'grep -n "gateway_mode" /opt/data/config.yaml'

echo "== core"
$D compose -f server-ubuntu-2/compose.yaml build core
$D compose -f server-ubuntu-2/compose.yaml up -d --no-deps core discord-bot
sleep 20
$D ps --format '{{.Names}} {{.Status}}' | grep -E "core|discord|hermes$"
echo "done"
