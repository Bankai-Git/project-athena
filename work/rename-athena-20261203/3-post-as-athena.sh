#!/usr/bin/env bash
# STEP 3 — after reboot, log in as athena (GNOME/RDP, same password), open a terminal, run this.
# Dropbox and Docker Desktop autostart with the session (autostart/dropbox.desktop, docker-desktop.service).
set -euo pipefail
OLD=thanawut; NEW=athena; HOSTNEW=project-athena
NORAS="$HOME/Dropbox/Obsidian Vault/MyBrain/ทำงาน/Project/Athena/NORAS"
[ "$(whoami)" = "$NEW" ] || { echo "run as $NEW"; exit 1; }
[ "$(hostname)" = "$HOSTNEW" ] || { echo "hostname is $(hostname), expected $HOSTNEW"; exit 1; }
[ -d "$NORAS" ] || { echo "Dropbox folder not there yet ($NORAS) — start Dropbox, point it to /home/$NEW/Dropbox"; exit 1; }

# 1) Docker Desktop must be up (start it if autostart has not yet)
systemctl --user start docker-desktop
for i in $(seq 1 60); do docker --context desktop-linux info >/dev/null 2>&1 && break; sleep 5; done
docker --context desktop-linux info >/dev/null
docker context use desktop-linux >/dev/null

# 2) recreate the 3 projects so bind mounts use /home/$NEW (compose reads ${HOME}). Data stores first.
#    Project names are fixed by `name:` in each compose.yaml (noras-n8n / noras-server-ubuntu-1 / -2), so nothing is duplicated.
for p in server-ubuntu-2 server-ubuntu-1 n8n; do
  docker compose -f "$NORAS/$p/compose.yaml" up -d --force-recreate
done
n=$(docker ps -q | wc -l); echo "running containers: $n (before: $(wc -l < "$HOME/docker-ps-before.txt"))"
[ "$n" -gt 0 ] || { echo "no containers running"; exit 1; }
if docker inspect $(docker ps -q) --format '{{.Name}} {{range .Mounts}}{{.Source}} {{end}}' | grep "/home/$OLD"; then
  echo "!! containers still bound to /home/$OLD — keep the symlink, investigate"; exit 1
fi
echo "no container bound to /home/$OLD"

# 3) Tailscale name (URL becomes https://$HOSTNEW.<tailnet>.ts.net); the serve config stays
sudo tailscale set --hostname="$HOSTNEW"
tailscale status --self | head -2
tailscale serve status
# 4) lldpd announces the hostname at start; restart so CDP/LLDP on the switch shows the new name
sudo systemctl restart lldpd noras-downlink-watch

# 5) repo references (README URL + test fixture + polkit source copy)
sed -i "s#thanawut-proliant-dl360-gen9\.tail996c38#$HOSTNEW.tail996c38#g" "$NORAS/Remember/README.md"
sed -i "s#thanawut-ProLiant-DL360-Gen9\"#$HOSTNEW\"#" "$NORAS/noras-rs/crates/noras-core/src/topology/mod.rs"
sed -i "s/subject.user == \"$OLD\"/subject.user == \"$NEW\"/" "$NORAS/host/polkit/50-noras-wifi-scan.rules"

# 6) checks
hostnamectl | head -4; docker ps --format '{{.Names}}\t{{.Status}}' | sort
echo "Compare with ~/docker-ps-before.txt. When everything is healthy:  sudo rm /home/$OLD   (removes the symlink only)"
echo "Zabbix: a new 'neighbour' problem for $HOSTNEW on the switch is expected -> close it like problem 3571 (work/zabbix-close-problems-20261130.sh)."
