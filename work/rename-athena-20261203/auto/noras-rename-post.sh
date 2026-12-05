#!/usr/bin/env bash
# After the reboot (root, noras-rename-post.service): bring NORAS back up as it was.
# Log: /var/log/noras-rename.log
set -uo pipefail
OLD=thanawut; NEW=athena; HOSTNEW=project-athena
STATE=/var/lib/noras-rename
exec >>/var/log/noras-rename.log 2>&1
log(){ echo "$(date '+%F %T') [post] $*"; }
[ -e "$STATE/pending" ] || { log "nothing pending"; exit 0; }
NUID=$(id -u "$NEW") || { log "user $NEW missing"; exit 1; }
HOMEN=/home/$NEW
NORAS="$HOMEN/Dropbox/Obsidian Vault/MyBrain/ทำงาน/Project/Athena/NORAS"
export DOCKER_HOST="unix://$HOMEN/.docker/desktop/docker.sock"
as_new(){ runuser -u "$NEW" -- env HOME="$HOMEN" XDG_RUNTIME_DIR="/run/user/$NUID" \
          DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$NUID/bus" DOCKER_HOST="$DOCKER_HOST" "$@"; }
log "boot recovery started; hostname=$(hostname)"
[ "$(hostname)" = "$HOSTNEW" ] || log "WARNING hostname is $(hostname), expected $HOSTNEW"

# 1) user manager of athena at boot (nobody logs in): linger, then start Docker Desktop's backend
loginctl enable-linger "$NEW"
for i in $(seq 1 60); do systemctl is-active --quiet "user@$NUID.service" && break; sleep 2; done
systemctl --user --machine="$NEW@.host" start docker-desktop.service || log "systemd start of docker-desktop failed"
up(){ docker info >/dev/null 2>&1; }
for i in $(seq 1 60); do up && break; sleep 5; done             # up to 5 min
if ! up; then
  log "falling back to: docker desktop start"
  as_new docker desktop start || true
  for i in $(seq 1 120); do up && break; sleep 5; done          # up to 10 more min
fi
up || { log "FAILED: Docker Desktop did not come up. Log in as $NEW (RDP/console) and run 3-post-as-athena.sh by hand. Pending kept."; exit 1; }
log "Docker Desktop is up"

# 2) Dropbox (the repo lives in it; files are local, so this is best effort)
( as_new bash -c 'nohup "$HOME"/.dropbox-dist/dropbox-lnx.*/dropbox >/dev/null 2>&1 &' ) || true
[ -d "$NORAS" ] || { log "FAILED: $NORAS missing"; exit 1; }
sleep 60   # let containers with restart policy come back first

# 3) recreate the 3 projects from the new path (data stores first); names are fixed by name: in each compose.yaml
rc=0
for p in server-ubuntu-2 server-ubuntu-1 n8n; do
  log "compose up $p"
  as_new docker compose -f "$NORAS/$p/compose.yaml" up -d --force-recreate || { log "compose $p FAILED"; rc=1; }
done

# 4) Tailscale name, lldpd announces the new hostname, downlink watcher
tailscale set --hostname="$HOSTNEW" || log "tailscale set failed"
systemctl restart lldpd noras-downlink-watch || log "restart lldpd/noras-downlink-watch failed"

# 5) repo references (same as 3-post-as-athena.sh)
as_new sed -i "s#thanawut-proliant-dl360-gen9\.tail996c38#$HOSTNEW.tail996c38#g" "$NORAS/Remember/README.md"
as_new sed -i "s#thanawut-ProLiant-DL360-Gen9\"#$HOSTNEW\"#" "$NORAS/noras-rs/crates/noras-core/src/topology/mod.rs"
as_new sed -i "s/subject.user == \"$OLD\"/subject.user == \"$NEW\"/" "$NORAS/host/polkit/50-noras-wifi-scan.rules"

# 6) verify against the list taken before the stop
sleep 90
docker ps --format '{{.Names}}' | sort > "$STATE/docker-ps-after.txt"
missing=$(comm -23 "$STATE/docker-ps-before.txt" "$STATE/docker-ps-after.txt")
bound=$(docker inspect $(docker ps -q) --format '{{.Name}} {{range .Mounts}}{{.Source}} {{end}}' 2>/dev/null | grep -c "/home/$OLD")
log "containers before=$(wc -l < "$STATE/docker-ps-before.txt") after=$(wc -l < "$STATE/docker-ps-after.txt") still-bound-to-old-path=$bound"
[ -z "$missing" ] || { log "MISSING containers: $(echo $missing)"; rc=1; }
[ "$bound" = 0 ] || { log "containers still bound to /home/$OLD (symlink kept)"; rc=1; }

if [ "$rc" = 0 ]; then
  log "DONE: NORAS is back. Symlink /home/$OLD -> /home/$NEW kept; remove with: sudo rm /home/$OLD"
  rm -f "$STATE/pending"; systemctl disable noras-rename-post.service >/dev/null 2>&1
else
  log "FINISHED WITH PROBLEMS: pending kept for inspection (see lines above)"; exit 1
fi
