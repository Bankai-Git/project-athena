#!/bin/sh
# Run once on the NORAS host:  sudo sh host/downlink/install.sh
# eno49 = the NORAS downlink (2026-11-30): lldpd (CDP + LLDP, eno49 only) tells Core which switch
# port and VLAN it is plugged into.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
core_env="$here/../../noras-core/.env"
if [ ! -s /etc/noras/device-token ]; then
  token=$(sed -n 's/^DEVICE_EVENT_TOKEN=//p' "$core_env" | tr -d '"'"'"' \r')
  [ -n "$token" ] || { echo "DEVICE_EVENT_TOKEN missing in noras-core/.env"; exit 1; }
  install -d -m 0750 /etc/noras
  umask 077; printf '%s' "$token" > /etc/noras/device-token; umask 022
fi
# 1. lldpd on eno49 only, CDP on
DEBIAN_FRONTEND=noninteractive apt-get install -y lldpd
install -d -m 0755 /etc/lldpd.d
install -o root -g root -m 0644 "$here/lldpd.conf" /etc/lldpd.d/noras-downlink.conf
if grep -q '^DAEMON_ARGS=' /etc/default/lldpd; then
  sed -i 's/^DAEMON_ARGS=.*/DAEMON_ARGS="-c"/' /etc/default/lldpd
else
  echo 'DAEMON_ARGS="-c"' >> /etc/default/lldpd
fi
systemctl enable lldpd
systemctl restart lldpd
# 2. reporter to Core
install -o root -g root -m 0755 "$here/noras-downlink-watch" /usr/local/sbin/noras-downlink-watch
install -o root -g root -m 0644 "$here/noras-downlink-watch.service" /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now noras-downlink-watch.service
systemctl restart noras-downlink-watch.service
# 3. noras-mgmt never becomes the default route (DHCP/devices on eno49: host/devices/install.sh)
nmcli connection modify noras-mgmt ipv4.never-default yes
sleep 5
echo "--- lldpd sees on eno49:"
lldpcli show neighbors ports eno49 summary || true
systemctl --no-pager --lines=3 status noras-downlink-watch.service || true
echo "done: eno49 is the downlink; Core gets CDP/LLDP from it. Next: sudo sh host/devices/install.sh"
