#!/bin/sh
# Re-install the downlink watcher and DHCP hook after a change (no apt, no lldpd restart):
#   sudo sh host/downlink/update.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
install -o root -g root -m 0755 "$here/noras-downlink-watch" /usr/local/sbin/noras-downlink-watch
install -o root -g root -m 0644 "$here/noras-downlink-watch.service" /etc/systemd/system/
install -o root -g root -m 0755 "$here/noras-downlink-event" /usr/local/sbin/noras-downlink-event
install -o root -g root -m 0644 "$here/dnsmasq-shared.conf" /etc/NetworkManager/dnsmasq-shared.d/noras-downlink.conf
systemctl daemon-reload
systemctl restart noras-downlink-watch.service
# restarts the shared dnsmasq with the new options (a few seconds without DHCP on eno49);
# at start dnsmasq reports the current leases again
nmcli connection up noras-mgmt
sleep 8
systemctl --no-pager --lines=5 status noras-downlink-watch.service || true
journalctl -t noras-downlink --since "-1min" --no-pager || true
echo "done"
