#!/usr/bin/env bash
# One-time install of the scheduled rename (needs sudo):  sudo bash install.sh        |  sudo bash install.sh --cancel
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run with sudo"; exit 1; }
here="$(cd "$(dirname "$0")" && pwd)"
if [ "${1:-}" = "--cancel" ]; then
  systemctl disable --now noras-rename-run.timer noras-rename-post.service 2>/dev/null || true
  rm -f /etc/systemd/system/noras-rename-{run.service,run.timer,post.service} /var/lib/noras-rename/pending
  systemctl daemon-reload; echo "cancelled (nothing was renamed by this command)"; exit 0
fi
install -d -m 755 /usr/local/lib/noras-rename /var/lib/noras-rename
install -m 755 "$here/noras-rename-run.sh" "$here/noras-rename-post.sh" "$here/../2-rename-as-root.sh" "$here/../fixup-home.sh" /usr/local/lib/noras-rename/
install -m 644 "$here/noras-rename-run.service" "$here/noras-rename-run.timer" "$here/noras-rename-post.service" /etc/systemd/system/
rm -f /var/lib/noras-rename/started
systemctl daemon-reload
systemctl enable --now noras-rename-run.timer
systemctl list-timers noras-rename-run.timer --no-pager
echo "Scheduled. Log: /var/log/noras-rename.log   Cancel: sudo bash $here/install.sh --cancel"
