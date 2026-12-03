#!/bin/sh
# Run once on the NORAS host:  sudo sh host/detect-os/install.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
apt-get install -y nmap
install -o root -g root -m 0755 "$here/noras-detect-os" /usr/local/sbin/noras-detect-os
install -o root -g root -m 0440 "$here/zabbix-detect-os.sudoers" /etc/sudoers.d/zabbix-detect-os
visudo -cf /etc/sudoers.d/zabbix-detect-os
install -o root -g root -m 0644 "$here/noras-detect-os.conf" /etc/zabbix/zabbix_agent2.d/noras-detect-os.conf
grep -q '^Include=/etc/zabbix/zabbix_agent2.d/\*.conf' /etc/zabbix/zabbix_agent2.conf || echo "WARNING: zabbix_agent2.conf has no Include for zabbix_agent2.d/*.conf"
systemctl restart zabbix-agent2
echo "done: $(command -v nmap), wrapper, sudoers and agent rule installed"
