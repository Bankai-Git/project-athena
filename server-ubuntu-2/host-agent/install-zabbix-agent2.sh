#!/usr/bin/env bash
# Install Zabbix agent 2 natively on the N.O.R.A.S. host so Zabbix monitors the
# real machine (CPU, RAM, disks, network). The containers run inside Docker
# Desktop's VM, so an agent container would only see the VM.
#
# Zabbix server (in Docker Desktop) reaches the agent at host.docker.internal:10050;
# those connections arrive on the host from 127.0.0.1, so the agent listens on
# loopback only and is not exposed to the LAN.
#
# Usage:  sudo bash server-ubuntu-2/host-agent/install-zabbix-agent2.sh
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "Run with sudo." >&2
  exit 1
fi

CONF=/etc/zabbix/zabbix_agent2.conf

apt-get update -qq
apt-get install -y zabbix-agent2

cp -n "$CONF" "$CONF.orig" 2>/dev/null || true

# set_param KEY VALUE: replace an active or commented line, or append.
set_param() {
  local key=$1 value=$2
  if grep -qE "^${key}=" "$CONF"; then
    sed -i -E "s|^${key}=.*|${key}=${value}|" "$CONF"
  elif grep -qE "^# ?${key}=" "$CONF"; then
    sed -i -E "0,/^# ?${key}=.*/s||${key}=${value}|" "$CONF"
  else
    echo "${key}=${value}" >> "$CONF"
  fi
}

set_param Server 127.0.0.1
set_param ListenIP 127.0.0.1
set_param ListenPort 10050
# Must equal the host name in Zabbix ("Zabbix server").
set_param Hostname "Zabbix server"
# Passive checks only: the Zabbix server port 10051 is not published on the host.
sed -i -E 's|^ServerActive=.*|# ServerActive= (disabled for N.O.R.A.S.: passive checks only)|' "$CONF"

systemctl enable zabbix-agent2
systemctl restart zabbix-agent2
sleep 2

systemctl --no-pager --lines=3 status zabbix-agent2 || true
echo
echo "Listening:"; ss -ltn | grep ':10050 ' || echo "  (not listening yet)"
echo "Self-test:"; zabbix_agent2 -t system.cpu.num 2>/dev/null || true
