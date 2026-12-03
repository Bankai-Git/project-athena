#!/usr/bin/env bash
# STEP 1 — run as thanawut (normal user, from the GNOME/RDP session). Backs up, then stops everything that touches /home/thanawut.
set -euo pipefail
OLD=thanawut
BK=/var/backups/noras-rename-20261203
[ "$(whoami)" = "$OLD" ] || { echo "run as $OLD"; exit 1; }
echo "!! Confirm: no Hermes learning/exam session is running (hold-restart rule)."
echo "!! NORAS Core/Zabbix webhooks will be DOWN until step 3 finishes (~15 min)."
read -r -p "Type YES to continue: " a; [ "$a" = YES ]

sudo install -d -m 700 "$BK"
docker compose ls > "$HOME/compose-ls-before.txt" 2>&1 || true
docker ps --format '{{.Names}}\t{{.Status}}' > "$HOME/docker-ps-before.txt" 2>&1 || true
[ -s "$HOME/docker-ps-before.txt" ] || echo "WARNING: docker ps empty (Docker Desktop already stopped?)"

# config backup (caches excluded; ~/.docker VM disk is NOT copied — it is moved, not rewritten)
sudo tar --xattrs -cpf "$BK/home-config.tar" -C / \
  --exclude='*/Cache' --exclude='*/Code Cache' --exclude='*/GPUCache' --exclude='*/Crashpad' --exclude='*/CacheStorage' \
  "home/$OLD/.hermes" "home/$OLD/.config" "home/$OLD/.docker/config.json" "home/$OLD/.docker/contexts" \
  "home/$OLD/.dropbox/info.json" "home/$OLD/.claude.json" "home/$OLD/.claude/plugins" "home/$OLD/.ssh" "home/$OLD/.agents" \
  "home/$OLD/.local/bin" "home/$OLD/.cargo/config.toml"
sudo tar -tf "$BK/home-config.tar" >/dev/null && echo "backup tar OK: $(sudo du -h "$BK/home-config.tar" | cut -f1)"
sudo cp -a /etc/passwd /etc/group /etc/shadow /etc/gshadow /etc/subuid /etc/subgid /etc/hosts /etc/hostname "$BK/"
sudo cp -a /etc/polkit-1/rules.d "$BK/polkit-rules.d" 2>/dev/null || true
sudo tar -cpf "$BK/accountsservice.tar" /var/lib/AccountsService/users 2>/dev/null || true
sudo cp -a /var/spool/cron/crontabs "$BK/crontabs" 2>/dev/null || true

# stop Docker Desktop (and its containers) and Dropbox, then wait until they are really gone
systemctl --user stop docker-desktop || true
pkill -u "$OLD" -f 'dropbox-lnx' || true
for i in $(seq 1 30); do
  if ! docker --context desktop-linux info >/dev/null 2>&1 && ! pgrep -u "$OLD" -f 'dropbox-lnx' >/dev/null; then break; fi
  sleep 2
done
docker --context desktop-linux info >/dev/null 2>&1 && { echo "Docker Desktop still running"; exit 1; }
echo "Backups in $BK . Now LOG OUT of every session (also the RDP one and the Claude/VS Code/Chrome apps),"
echo "switch to a text TTY (Ctrl+Alt+F3), log in as root (or another sudoer), copy 2-rename-as-root.sh AND fixup-home.sh to /root/ and run it there."
