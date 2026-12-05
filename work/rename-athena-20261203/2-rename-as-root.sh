#!/usr/bin/env bash
# STEP 2 — run as root from a TTY with NO thanawut session:
#   sudo bash /root/2-rename-as-root.sh        (copy this file AND fixup-home.sh to /root/ first)
set -euo pipefail
OLD=thanawut; NEW=athena; HOSTNEW=project-athena; PRETTY="Project Athena"
HERE=$(cd "$(dirname "$0")" && pwd)
[ "$(id -u)" = 0 ] || { echo "need root"; exit 1; }
case "$HERE$PWD" in */home/$OLD*) echo "run from /root, not from /home/$OLD"; exit 1;; esac
# shellcheck source=fixup-home.sh
. "$HERE/fixup-home.sh"
id "$OLD" >/dev/null; ! id "$NEW" >/dev/null 2>&1 || { echo "$NEW already exists"; exit 1; }
[ ! -e "/home/$NEW" ] || { echo "/home/$NEW already exists"; exit 1; }
[ -d /var/backups/noras-rename-20261203 ] || { echo "run step 1 first (no backup found)"; exit 1; }

# usermod refuses while ANY process of the user exists (man usermod, CAVEATS). 2026-12-03 run: after
# terminate-user + SIGTERM, the user manager and the Claude desktop helpers survived, so: stop the user
# manager, SIGTERM, then SIGKILL (this also ends the Claude app, as expected).
loginctl terminate-user "$OLD" 2>/dev/null || true
systemctl stop "user@$(id -u "$OLD").service" 2>/dev/null || true
sleep 3
pgrep -u "$OLD" >/dev/null && { pkill -u "$OLD" || true; sleep 3; }
for i in 1 2 3 4 5; do
  pgrep -u "$OLD" >/dev/null || break
  pkill -KILL -u "$OLD" || true; sleep 2
done
if pgrep -u "$OLD" >/dev/null; then echo "processes of $OLD still running:"; ps -u "$OLD"; exit 1; fi

# login name + home (same filesystem: instant) + primary group  — usermod -m requires -d (man usermod)
usermod -l "$NEW" -d "/home/$NEW" -m "$OLD"
groupmod -n "$NEW" "$OLD"
# subuid/subgid (idempotent: newer shadow may already have done it)
sed -i "s/^$OLD:/$NEW:/" /etc/subuid /etc/subgid
# AccountsService (GDM user list/session), cron (owner must be fixed manually per man usermod), mail
[ -f "/var/lib/AccountsService/users/$OLD" ] && mv "/var/lib/AccountsService/users/$OLD" "/var/lib/AccountsService/users/$NEW"
if [ -f "/var/spool/cron/crontabs/$OLD" ]; then
  mv "/var/spool/cron/crontabs/$OLD" "/var/spool/cron/crontabs/$NEW"; chown "$NEW:crontab" "/var/spool/cron/crontabs/$NEW"
fi
[ -f "/var/mail/$OLD" ] && mv "/var/mail/$OLD" "/var/mail/$NEW"
# polkit rule (Wi-Fi scan prompt in the RDP session)
if [ -f /etc/polkit-1/rules.d/50-noras-wifi-scan.rules ]; then
  sed -i "s/subject.user == \"$OLD\"/subject.user == \"$NEW\"/" /etc/polkit-1/rules.d/50-noras-wifi-scan.rules
else echo "WARNING: polkit rule not installed in /etc/polkit-1/rules.d/"; fi

# hostname: static+transient (+pretty), /etc/hosts
OLDHOST=$(hostname)
hostnamectl set-hostname "$HOSTNEW"
hostnamectl set-hostname --pretty "$PRETTY"
sed -i "s/\b$OLDHOST\b/$HOSTNEW/g" /etc/hosts

# temporary compatibility symlink: containers still bound to /home/$OLD/... keep starting until step 3 recreates them
ln -s "/home/$NEW" "/home/$OLD"

fixup_home "$OLD" "$NEW" "$HOSTNEW" "/home/$NEW"

echo "== text files still mentioning /home/$OLD (review; caches/logs/history are harmless) =="
{ grep -rIl --exclude-dir=Cache --exclude-dir='Code Cache' --exclude-dir=logs --exclude-dir=buildx --exclude-dir=projects \
    --exclude-dir=Dropbox --exclude-dir=node_modules --exclude-dir=.cache --exclude-dir=snap --exclude-dir=desktop \
    --exclude=history.jsonl -e "/home/$OLD" "/home/$NEW/.config" "/home/$NEW/.hermes" "/home/$NEW/.agents" \
    "/home/$NEW/.ssh" "/home/$NEW/.local" "/home/$NEW/.claude" 2>/dev/null || true; } | head -40
echo "== account =="; id "$NEW"; getent group docker sudo | cut -c1-90; hostnamectl | head -4
echo "Reboot now:  systemctl reboot"
