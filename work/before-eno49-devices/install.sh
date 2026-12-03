#!/bin/sh
# Run once on the NORAS host:  sudo sh host/devices/install.sh
# eno50 = 192.168.10.1/24 (no gateway, no NAT), DHCP for devices, events to Core, 1-minute sweep.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
core_env="$here/../../noras-core/.env"
token=$(sed -n 's/^DEVICE_EVENT_TOKEN=//p' "$core_env" | tr -d '"'"'"' \r')
[ -n "$token" ] || { echo "DEVICE_EVENT_TOKEN missing in noras-core/.env"; exit 1; }
install -d -m 0750 /etc/noras
umask 077; printf '%s' "$token" > /etc/noras/device-token; umask 022
install -o root -g root -m 0644 "$here/dnsmasq.conf" /etc/noras/dnsmasq-devices.conf
install -o root -g root -m 0755 "$here/noras-device-event" /usr/local/sbin/noras-device-event
install -o root -g root -m 0755 "$here/noras-device-sweep" /usr/local/sbin/noras-device-sweep
install -o root -g root -m 0644 "$here/noras-dhcp.service" "$here/noras-device-sweep.service" "$here/noras-device-sweep.timer" /etc/systemd/system/
if ! nmcli -t -f NAME con show | grep -qx noras-devices; then
  nmcli con add type ethernet ifname eno50 con-name noras-devices ipv4.method manual ipv4.addresses 192.168.10.1/24 \
    ipv4.never-default yes ipv6.method disabled connection.autoconnect yes
fi
nmcli con up noras-devices || echo "eno50 has no cable yet: plug it into a switch port, it comes up by itself"
if command -v ufw >/dev/null && ufw status | grep -q "Status: active"; then
  ufw allow in on eno50 to any port 67 proto udp comment 'NORAS device DHCP'
fi
systemctl daemon-reload
systemctl enable --now noras-dhcp.service noras-device-sweep.timer
echo "done: eno50 192.168.10.1/24, DHCP 192.168.10.100-250 (no gateway), events -> Core, sweep every minute"
