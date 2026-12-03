#!/bin/sh
# Device network on the downlink eno49 (since 2026-11-30 evening; it was eno50 192.168.10.0/24).
# Run once on the NORAS host:  sudo sh host/devices/install.sh
#   * resets eno50 to an unused port (connection noras-devices, noras-dhcp.service, its ufw rule);
#   * the shared dnsmasq of eno49 (NetworkManager, DHCP + NAT) reports every lease/ARP to Core;
#   * the 1-minute ARP sweep runs on eno49; switches are not devices (downlink-ignore-macs);
#   * the downlink watcher (lldpd) runs as _lldpd.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
down="$here/../downlink"
core_env="$here/../../noras-core/.env"
if [ ! -s /etc/noras/device-token ]; then
  token=$(sed -n 's/^DEVICE_EVENT_TOKEN=//p' "$core_env" | tr -d '"'"'"' \r')
  [ -n "$token" ] || { echo "DEVICE_EVENT_TOKEN missing in noras-core/.env"; exit 1; }
  install -d -m 0750 /etc/noras
  umask 077; printf '%s' "$token" > /etc/noras/device-token; umask 022
fi
# 1. eno50 back to an unused port
systemctl disable --now noras-dhcp.service 2>/dev/null || true
rm -f /etc/systemd/system/noras-dhcp.service /etc/noras/dnsmasq-devices.conf
rm -rf /var/lib/noras-devices
nmcli -t -f NAME con show | grep -qx noras-devices && nmcli con delete noras-devices
if command -v ufw >/dev/null && ufw status | grep -q "Status: active"; then
  ufw delete allow in on eno50 to any port 67 proto udp 2>/dev/null || true
fi
# 2. switches on the downlink are not devices (SW-2960S-01 Vlan1 MAC; add more lines for more switches)
grep -qix 'd0:c7:89:83:9e:40' /etc/noras/downlink-ignore-macs 2>/dev/null || echo 'd0:c7:89:83:9e:40' >> /etc/noras/downlink-ignore-macs
chmod 0644 /etc/noras/downlink-ignore-macs
# 3. device events and sweep on eno49
install -o root -g root -m 0755 "$here/noras-device-event" /usr/local/sbin/noras-device-event
install -o root -g root -m 0755 "$here/noras-device-sweep" /usr/local/sbin/noras-device-sweep
install -o root -g root -m 0644 "$here/noras-device-sweep.service" "$here/noras-device-sweep.timer" /etc/systemd/system/
rm -f /usr/local/sbin/noras-downlink-event
install -d -m 0755 /etc/NetworkManager/dnsmasq-shared.d
install -o root -g root -m 0644 "$down/dnsmasq-shared.conf" /etc/NetworkManager/dnsmasq-shared.d/noras-downlink.conf
# 4. downlink watcher (runs as _lldpd, which owns the lldpd socket)
install -o root -g root -m 0755 "$down/noras-downlink-watch" /usr/local/sbin/noras-downlink-watch
install -o root -g root -m 0644 "$down/noras-downlink-watch.service" /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now noras-device-sweep.timer
systemctl restart noras-downlink-watch.service
# restarts the shared dnsmasq with the new hook (a few seconds without DHCP on eno49); at start it
# reports the current leases again
nmcli connection up noras-mgmt
sleep 8
ip -br link show eno50
systemctl --no-pager --lines=3 status noras-downlink-watch.service || true
journalctl -t noras-downlink --since "-1min" --no-pager || true
echo "done: eno50 unused; devices on eno49 (192.168.100.10-254, DHCP + NAT) -> Core"
