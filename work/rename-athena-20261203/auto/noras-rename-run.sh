#!/usr/bin/env bash
# Scheduled, unattended run (root, from noras-rename-run.timer). Waits until Hermes learning is idle,
# backs up, stops NORAS, renames account + hostname (2-rename-as-root.sh) and reboots.
# Post-boot recovery is noras-rename-post.sh. Log: /var/log/noras-rename.log
set -uo pipefail
LIB=/usr/local/lib/noras-rename
OLD=thanawut; NEW=athena
STATE=/var/lib/noras-rename; BK=/var/backups/noras-rename-20261203
FORCE_AT=$(date -d '2026-12-03 23:30' +%s)          # latest time to wait for learning to go idle
ON_DEADLINE=abort                                    # abort = change nothing; force = kill learning and rename (was used for the 14:00 maintenance)
export DOCKER_HOST="unix:///home/$OLD/.docker/desktop/docker.sock"
exec >>/var/log/noras-rename.log 2>&1
log(){ echo "$(date '+%F %T') [run] $*"; }
mkdir -p "$STATE"; [ -e "$STATE/started" ] && { log "already started once; refusing to run again"; exit 0; }
umask 077

psql_q(){ docker exec noras-postgres psql -U postgres -d noras -Atc "$1" 2>/dev/null; }
idle(){   # prints reason and returns 1 when learning is still busy or the state cannot be read
  local r
  r=$(psql_q "select (select count(*) from hermes_runs)||' '||
                     (select count(*) from learning_topics where status='learning')||' '||
                     (select count(*) from learning_exams where status='running')||' '||
                     (select count(*) from learning.practical_exams where status='running')||' '||
                     (select (now() >= coalesce(max(end_at),'-infinity'))::int from learning_makeup_windows)") || { echo "db-unreadable"; return 1; }
  [ -n "$r" ] || { echo "db-empty"; return 1; }
  [ "$r" = "0 0 0 0 1" ] && return 0
  echo "busy(runs topics exams practical windows_over)=$r"; return 1
}

log "started; waiting for learning to finish; deadline ($ON_DEADLINE) at $(date -d @$FORCE_AT '+%F %T')"
ok=0
while [ "$(date +%s)" -lt "$FORCE_AT" ]; do
  if why=$(idle); then ok=$((ok+1)); log "idle check $ok/5"; else ok=0; log "$why"; fi
  [ "$ok" -ge 5 ] && break         # idle for 5 consecutive minutes
  sleep 60
done
force_stop_learning(){
  log "deadline reached and learning is still busy ($(idle 2>&1)): KILLING learning, then renaming as planned"
  local pr; pr=$(psql_q "select count(*) from learning.practical_exams where status='running'")
  [ "${pr:-0}" = 0 ] || log "WARNING: a practical exam on the real switch was running. After the restart compare the switch config with the Oxidized 'before' backup (noras-setup oxidized-restore list/diff)."
  # Core and the bot first (no new Hermes runs, no alert pause), then Hermes and the AI backends
  docker stop -t 20 noras-server-ubuntu-2-core-1 noras-server-ubuntu-2-discord-bot-1 || true
  docker stop -t 20 hermes hermes-sandbox hermes-sandbox-gate noras-server-ubuntu-1-hermes-tools-1 noras-server-ubuntu-1-ollama-1 || true
  # rows left in hermes_runs and topics in status 'learning' are cleaned by Core at its next start
  # (stop_leftover_runs, recover_interrupted: topics go back to 'pending')
}
if [ "$ok" -lt 5 ]; then
  [ "$ON_DEADLINE" = force ] || { log "deadline reached, learning never idle: NOTHING CHANGED"; exit 0; }
  force_stop_learning
fi
touch "$STATE/started"

rollback_start(){
  log "rolling back: starting Docker Desktop and Dropbox for $OLD again"
  systemctl --user --machine="$OLD@.host" start docker-desktop.service || true
  pgrep -u "$OLD" -f dropbox-lnx >/dev/null || runuser -u "$OLD" -- bash -c 'nohup "$HOME"/.dropbox-dist/dropbox-lnx.*/dropbox >/dev/null 2>&1 &' || true
}
fail(){ log "FAILED: $*"; rollback_start; systemctl disable noras-rename-post.service >/dev/null 2>&1; rm -f "$STATE/pending"; exit 1; }

# ---- backup (same set as 1-prepare.sh) ----
install -d -m 700 "$BK"
docker compose ls > "$STATE/compose-ls-before.txt" 2>&1
docker ps --format '{{.Names}}' | sort > "$STATE/docker-ps-before.txt"
[ -s "$STATE/docker-ps-before.txt" ] || fail "docker ps empty before stopping (cannot compare later)"
tar --xattrs -cpf "$BK/home-config.tar" -C / \
  --exclude='*/Cache' --exclude='*/Code Cache' --exclude='*/GPUCache' --exclude='*/Crashpad' --exclude='*/CacheStorage' \
  "home/$OLD/.hermes" "home/$OLD/.config" "home/$OLD/.docker/config.json" "home/$OLD/.docker/contexts" \
  "home/$OLD/.dropbox/info.json" "home/$OLD/.claude.json" "home/$OLD/.claude/plugins" "home/$OLD/.ssh" "home/$OLD/.agents" \
  "home/$OLD/.local/bin" "home/$OLD/.cargo/config.toml" || fail "config backup failed"
tar -tf "$BK/home-config.tar" >/dev/null || fail "backup tar unreadable"
cp -a /etc/passwd /etc/group /etc/shadow /etc/gshadow /etc/subuid /etc/subgid /etc/hosts /etc/hostname "$BK/"
cp -a /etc/polkit-1/rules.d "$BK/polkit-rules.d" 2>/dev/null
tar -cpf "$BK/accountsservice.tar" /var/lib/AccountsService/users 2>/dev/null
cp -a /var/spool/cron/crontabs "$BK/crontabs" 2>/dev/null
cp -a "/home/$OLD/Dropbox/Obsidian Vault/MyBrain/ทำงาน/Project/Athena/NORAS/Remember/README.md" "$BK/Remember-README.md" 2>/dev/null

# ---- stop NORAS (Docker Desktop + containers) and Dropbox ----
log "stopping Docker Desktop and Dropbox"
systemctl --user --machine="$OLD@.host" stop docker-desktop.service
pkill -u "$OLD" -f 'dropbox-lnx'
for i in $(seq 1 30); do
  docker info >/dev/null 2>&1 || break
  sleep 2
done
docker info >/dev/null 2>&1 && fail "Docker Desktop did not stop"

# ---- arm the post-boot recovery, then rename ----
echo "stage=rename $(date -Is)" > "$STATE/pending"
systemctl enable noras-rename-post.service || fail "could not enable post-boot service"
log "renaming account and hostname"
( cd / && bash "$LIB/2-rename-as-root.sh" ) || fail "2-rename-as-root.sh failed (account may be half renamed: see $BK)"
getent passwd "$NEW" >/dev/null || fail "$NEW does not exist after rename"
echo "stage=booting $(date -Is)" > "$STATE/pending"
log "rename done; rebooting"
sync; systemctl reboot
