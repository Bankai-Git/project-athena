#!/usr/bin/env bash
# One-off (2026-11-30, user: "แก้ไข problem ทั้งหมดใน Zabbix"). Closes the 5 open problems whose
# cause is known and expected, each with a message saying why, and stops the Fa0 one from coming
# back (Fa0 is shut on purpose in the switch baseline). Admin user/password are typed here and
# never stored; the session is logged out at the end.
set -euo pipefail
API=http://127.0.0.1:8080/api_jsonrpc.php

call() { # method params-json [token]
  local auth=()
  [ -n "${3:-}" ] && auth=(-H "Authorization: Bearer $3")
  curl -sS -m 30 -H 'Content-Type: application/json-rpc' "${auth[@]}" "$API" \
    -d "{\"jsonrpc\":\"2.0\",\"method\":\"$1\",\"params\":$2,\"id\":1}"
}
check() { if echo "$1" | jq -e .error >/dev/null; then echo "ผิดพลาด: $(echo "$1" | jq -c .error)"; exit 1; fi; }

read -rp "Zabbix Admin user [Admin]: " U; U=${U:-Admin}
read -rsp "รหัสผ่าน: " P; echo
R=$(call user.login "$(jq -nc --arg u "$U" --arg p "$P" '{username:$u,password:$p}')"); unset P
check "$R"; T=$(echo "$R" | jq -r .result)
trap 'call user.logout "[]" "$T" >/dev/null 2>&1 || true' EXIT

close() { # eventid message
  local r; r=$(call event.acknowledge "$(jq -nc --argjson e "$1" --arg m "$2" '{eventids:[$e],action:5,message:$m}')" "$T")
  check "$r"; echo "ปิด event $1 แล้ว"
}

close 3575 "ปิดโดยผู้ดูแล (2026-11-30): Fa0 ถูก shutdown โดยตั้งใจใน baseline หลัง factory reset (host/console/switch-baseline.txt) ใช้ downlink Gi2/0/1 VLAN 1 แทน item ของ Fa0 ถูกปิดเพราะ LLD ไม่พบแล้ว จึงไม่มีค่าที่จะทำให้หายเอง ตั้ง {\$IFCONTROL:\"Fa0\"}=0 บน host แล้ว เพื่อไม่ให้แจ้งซ้ำ"
close 3544 "ปิดโดยผู้ดูแล (2026-11-30): อัปเกรด Zabbix 7.0.32 → 8.0.0 ตามคำขอผู้ใช้ เวลา 15:25 (ดู Remember: Zabbix 8.0 LTS)"
close 3554 "ปิดโดยผู้ดูแล (2026-11-30): unattended-upgrades เปลี่ยน package ตามปกติ (trigger นี้เป็น Information โดยตั้งใจ)"
close 3571 "ปิดโดยผู้ดูแล (2026-11-30): neighbour ใหม่คือ NORAS host เอง (thanawut-ProLiant-DL360-Gen9, eno49 ⇄ Gi2/0/1, CDP+LLDP) จาก lldpd ของ downlink ที่ตั้งไว้"
close 3573 "ปิดโดยผู้ดูแล (2026-11-30): ซ้ำกับ event 3571 (neighbour = NORAS host ผ่าน downlink eno49 ⇄ Gi2/0/1)"

H=$(call host.get '{"filter":{"host":["sw-2960s-01"]},"output":["hostid"]}' "$T" | jq -r '.result[0].hostid')
M=$(call usermacro.get "$(jq -nc --arg h "$H" '{hostids:[$h],filter:{macro:"{$IFCONTROL:\"Fa0\"}"},output:["hostmacroid"]}')" "$T" | jq -r '.result[0].hostmacroid // empty')
if [ -z "$M" ]; then
  R=$(call usermacro.create "$(jq -nc --arg h "$H" '{hostid:$h,macro:"{$IFCONTROL:\"Fa0\"}",value:"0",description:"Fa0 is shut on purpose (baseline 2026-11-30); no link-down alert"}')" "$T")
  check "$R"; echo 'ตั้ง {$IFCONTROL:"Fa0"}=0 บน sw-2960s-01 แล้ว'
else
  echo 'มี {$IFCONTROL:"Fa0"} อยู่แล้ว ไม่ได้เปลี่ยน'
fi
# User decision 2026-11-30: Information (1) problems are not shown. Problem widgets on the
# Global view (7 by severity, 9 current problems) and Zabbix server health (10) list severities
# 0,2,3,4,5. The Skills dashboard widget is left alone: it lists "not certified" (Information) on
# purpose. Notifications (Discord) are not changed.
for D in 1 2; do
  G=$(call dashboard.get "$(jq -nc --arg d "$D" '{dashboardids:[$d],selectPages:"extend",output:["dashboardid"]}')" "$T"); check "$G"
  P=$(echo "$G" | jq -c '.result[0].pages | map({dashboard_pageid,name,display_period,widgets:(.widgets|map(
        if (.widgetid|tostring|IN("7","9","10")) then
          .fields = ([.fields[] | select(.name|startswith("severities")|not)]
                     + ([0,2,3,4,5] | to_entries | map({type:"0",name:"severities.\(.key)",value:"\(.value)"})))
        else . end))})')
  R=$(call dashboard.update "$(jq -nc --arg d "$D" --argjson p "$P" '{dashboardid:$d,pages:$p}')" "$T"); check "$R"
  echo "dashboard $D: ซ่อน Information แล้ว"
done
echo "เสร็จ"
