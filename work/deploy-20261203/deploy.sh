#!/bin/bash
# 2026-12-03 06:30 (user: "ลงมือ deploy พรุ่งนี้ 6.30 แล้วทดสอบรอบพิเศษ 5 ชม."): deploy noras-core with the
# certification appeal (migration 0018), then open a 5-hour make-up on L2 vs L3 switches + basic configuration.
# Refuses to deploy while a learning step, exam or practical is still running.
set -uo pipefail
cd "$(dirname "$0")"
D="docker --context desktop-linux"
NORAS="$(cd ../.. && pwd)"
log(){ echo "$(date +%H:%M:%S) $*" | tee -a deploy.log; }
psqlq(){ $D exec -i noras-postgres sh -c 'psql -U "$POSTGRES_USER" -d noras -v ON_ERROR_STOP=1 -At'; }

# 1. nothing of the night may still run (wait up to 60 min)
for i in $(seq 1 60); do
  busy=$(psqlq <<'SQL'
SELECT (SELECT count(*) FROM outbox_records WHERE status='processing')
     + (SELECT count(*) FROM learning_exams WHERE status='running')
     + (SELECT count(*) FROM learning.practical_exams WHERE status='running')
     + (SELECT count(*) FROM hermes_runs);
SQL
)
  [ "$busy" = "0" ] && break
  log "busy ($busy): waiting"; sleep 60
done
[ "$busy" = "0" ] || { log "ABORT: the night session is still busy after 60 min"; exit 2; }

# 2. the binary built and tested on 2026-12-02 22:48
[ "$(sha256sum "$NORAS/noras-rs/dist/noras-core" | cut -c1-16)" = "$(cat noras-core.sha)" ] || { log "ABORT: dist/noras-core changed since it was tested"; exit 3; }

# 3. deploy (image build + recreate core; migrations run at start-up)
$D compose -f "$NORAS/server-ubuntu-2/compose.yaml" build core >> deploy.log 2>&1 || { log "ABORT: image build failed"; exit 4; }
$D compose -f "$NORAS/server-ubuntu-2/compose.yaml" up -d --no-deps core >> deploy.log 2>&1 || { log "ABORT: core did not start"; exit 5; }
for i in $(seq 1 30); do
  st=$($D inspect -f '{{.State.Health.Status}}' noras-server-ubuntu-2-core-1 2>/dev/null); [ "$st" = "healthy" ] && break; sleep 5
done
[ "$st" = "healthy" ] || { log "ABORT: core not healthy ($st)"; exit 6; }
rev=$(echo "SELECT version_num FROM alembic_version; SELECT to_regclass('learning.cert_appeals');" | psqlq | tr '\n' ' ')
log "core healthy; schema: $rev"
case "$rev" in *0018_cert_appeals*learning.cert_appeals*) ;; *) log "ABORT: migration 0018 missing"; exit 7;; esac
$D logs --since 2m noras-server-ubuntu-2-core-1 2>&1 | grep -E "WARN|ERROR" | grep -v Downlink | tail -5 >> deploy.log

# user 2026-12-03 06:29: the alert pause goes in before the make-up; SKIP_MAKEUP=1 deploys only
if [ "${SKIP_MAKEUP:-}" = "1" ]; then log "make-up not opened (SKIP_MAKEUP=1)"; exit 0; fi
# 4. the make-up: from now for 5 hours, three topics (user: L2 vs L3 + basic configuration)
psqlq >> deploy.log 2>&1 <<'SQL'
BEGIN;
INSERT INTO learning_makeup_windows (makeup_id, start_at, end_at, approved_by)
  VALUES (gen_random_uuid(), date_trunc('minute', now()), date_trunc('minute', now()) + interval '5 hours',
          'admin chat 2026-12-02 22:50 (L2/L3 make-up after deploy)');
WITH t(k, topic) AS (VALUES
 ('config:l2-vs-l3', 'Layer 2 vs Layer 3 switches (Cisco Catalyst): what each forwards (MAC frames vs IP routing between VLANs), VLAN interfaces (SVI) and routed ports, which models do which (Catalyst 2960S LAN Base vs 3560/3750), and how to tell from show commands'),
 ('config:l2-basic', 'Basic configuration of a Layer 2 switch, Catalyst WS-C2960S-48TD-L (IOS 12.2(55)SE7): hostname, management VLAN interface with an IP address and ip default-gateway, access ports in a VLAN, and verifying with show ip interface brief, show vlan brief and show running-config'),
 ('config:l3-basic', 'Basic configuration of a Layer 3 switch, Catalyst 3560/3750 (IOS 12.2/15.0): ip routing, SVIs as VLAN gateways, a routed port with no switchport, a static route, and verifying with show ip route and show ip interface brief')),
ins AS (INSERT INTO learning_topics (topic_id, topic_key, night, origin, topic, status, session_start)
  SELECT gen_random_uuid(), k, (now() AT TIME ZONE 'Asia/Bangkok')::date, 'admin', topic, 'pending', date_trunc('minute', now()) FROM t
  RETURNING topic_id)
INSERT INTO outbox_records (outbox_id, message_type, payload, status, attempts, available_at)
  SELECT gen_random_uuid(), 'hermes.learn_topic', json_build_object('topic_id', topic_id::text), 'pending', 0, now() FROM ins;
COMMIT;
SQL
start=$(echo "SELECT to_char(start_at AT TIME ZONE 'Asia/Bangkok','YYYY-MM-DD HH24:MI') FROM learning_makeup_windows ORDER BY start_at DESC LIMIT 1;" | psqlq)
log "make-up opened at $start for 5 hours"
echo "$start" > makeup_start.txt
