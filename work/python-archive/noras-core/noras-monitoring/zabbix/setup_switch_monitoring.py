"""Monitor the first switch SW-2960S-01 by SNMPv3 and put it on map "Local network" (idempotent).

Switch (Remember/README.md "Device management network", 2026-11-26): Cisco WS-C2960S-48TD-L,
IOS 12.2(55)SE7, FastEthernet0 = 192.168.100.2, cabled to the host NIC eno49 (192.168.100.1).
zabbix-server reaches it through Docker Desktop, so the switch sees 192.168.100.1.

On the switch (typed by the administrator, who also types the secrets):
  ip access-list standard NORAS-SNMP
   permit 192.168.100.1
  snmp-server view NORAS-RO iso included
  snmp-server group NORAS-RO v3 priv read NORAS-RO access NORAS-SNMP
  snmp-server user noras-zabbix NORAS-RO v3 auth sha <AUTH> priv aes 128 <PRIV> access NORAS-SNMP
  write memory

This script (Zabbix API as Admin):
  * host sw-2960s-01 in group "NORAS/Network devices", template "Cisco IOS by SNMP"
    (IOS 12.2(3.5) and later), SNMPv3 authPriv SHA/AES128, user noras-zabbix;
  * the passphrases go only into SECRET host macros {$SNMPV3_AUTHPASS}/{$SNMPV3_PRIVPASS};
  * inventory hardware/OS, so Hermes' nightly learning picks this real model;
  * map "Local network": the switch with a link to the NORAS host ("Zabbix server").

Usage (from the NORAS directory; asks for the secrets without echo, twice for SNMPv3, and
checks them against the switch before saving anything):
  .tools/bin/uv run --no-project --with pysnmp --with cryptography python -I \
      noras-core/noras-monitoring/zabbix/setup_switch_monitoring.py
"""
import asyncio
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
GROUP, TEMPLATE = "NORAS/Network devices", "Cisco IOS by SNMP"
HOST, NAME, IP = "sw-2960s-01", "SW-2960S-01 · Cisco WS-C2960S-48TD-L", "192.168.100.2"
SNMP_USER = "noras-zabbix"
MAP, NORAS_HOST = "Local network", "Zabbix server"


class Api:
    def __init__(self):
        self.token = None

    def __call__(self, method, params):
        req = urllib.request.Request(URL, json.dumps(
            {"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).encode(),
            headers={"Content-Type": "application/json-rpc"})
        if self.token:
            req.add_header("Authorization", f"Bearer {self.token}")
        with urllib.request.urlopen(req, timeout=30) as r:
            body = json.load(r)
        if "error" in body:
            raise RuntimeError(f"{method}: {body['error']}")
        return body["result"]


admin_pw = os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")


def ask_twice(label: str) -> str:
    first = getpass.getpass(f"{label}: ")
    if getpass.getpass(f"{label} (again): ") != first:
        raise SystemExit(f"{label}: the two entries differ; nothing was changed")
    if len(first) < 8:
        raise SystemExit("SNMPv3 passphrases must have at least 8 characters")
    return first


auth_pw = ask_twice(f"SNMPv3 auth passphrase of {SNMP_USER}")
priv_pw = ask_twice(f"SNMPv3 priv passphrase of {SNMP_USER}")


async def _snmp_check() -> str:
    from pysnmp.hlapi.v3arch.asyncio import (ContextData, ObjectIdentity, ObjectType, SnmpEngine,
                                             UdpTransportTarget, UsmUserData, get_cmd,
                                             usmAesCfb128Protocol, usmHMACSHAAuthProtocol)
    err, status, _, binds = await get_cmd(
        SnmpEngine(), UsmUserData(SNMP_USER, auth_pw, priv_pw, authProtocol=usmHMACSHAAuthProtocol,
                                  privProtocol=usmAesCfb128Protocol),
        await UdpTransportTarget.create((IP, 161), timeout=3, retries=1), ContextData(),
        ObjectType(ObjectIdentity("1.3.6.1.2.1.1.5.0")))
    if err or status:
        raise SystemExit(f"the switch refused these passphrases ({err or status.prettyPrint()}); "
                         "nothing was changed in Zabbix")
    return str(binds[0][1])


print("switch accepted the passphrases: sysName =", asyncio.run(_snmp_check()))

api = Api()
api.token = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"), "password": admin_pw})


def one(method, params, key):
    res = api(method, dict({"output": [key]}, **params))
    return res[0][key] if res else None


group = one("hostgroup.get", {"filter": {"name": GROUP}}, "groupid") or \
    api("hostgroup.create", {"name": GROUP})["groupids"][0]
template = one("template.get", {"filter": {"host": TEMPLATE}}, "templateid")
if not template:
    raise SystemExit(f"template {TEMPLATE!r} not found")

interface = {"type": 2, "main": 1, "useip": 1, "ip": IP, "dns": "", "port": "161",
             "details": {"version": 3, "bulk": 1, "securityname": SNMP_USER, "contextname": "",
                         "securitylevel": 2,           # authPriv
                         "authprotocol": 1,            # SHA1 (IOS 12.2(55)SE: sha)
                         "privprotocol": 1,            # AES128 (IOS: aes 128)
                         "authpassphrase": "{$SNMPV3_AUTHPASS}",
                         "privpassphrase": "{$SNMPV3_PRIVPASS}"}}
macros = [{"macro": "{$SNMPV3_AUTHPASS}", "value": auth_pw, "type": 1,
           "description": "SNMPv3 auth passphrase (secret)"},
          {"macro": "{$SNMPV3_PRIVPASS}", "value": priv_pw, "type": 1,
           "description": "SNMPv3 priv passphrase (secret)"}]
body = {"host": HOST, "name": NAME, "groups": [{"groupid": group}],
        "templates": [{"templateid": template}], "macros": macros,
        "inventory_mode": 0,
        "inventory": {"hardware": "WS-C2960S-48TD-L", "os_short": "IOS 12.2(55)SE7",
                      "vendor": "Cisco", "type": "Switch",
                      "location": "Cabled to the NORAS host eno49 (management port Fa0)"},
        "tags": [{"tag": "role", "value": "access-switch"}, {"tag": "site", "value": "athena"}],
        "description": "First NORAS switch. Management port FastEthernet0 on 192.168.100.0/24 "
                       "(host eno49 = .1). SNMPv3 authPriv user noras-zabbix, ACL NORAS-SNMP. "
                       "Config backup: Oxidized (sw-2960s-01)."}
hostid = one("host.get", {"filter": {"host": HOST}}, "hostid")
if hostid:
    ifaces = api("hostinterface.get", {"output": ["interfaceid"], "hostids": [hostid],
                                        "filter": {"type": 2, "main": 1}})
    if ifaces:
        api("hostinterface.update", dict(interface, interfaceid=ifaces[0]["interfaceid"]))
    else:
        api("hostinterface.create", dict(interface, hostid=hostid))
    api("host.update", dict(body, hostid=hostid))
else:
    hostid = api("host.create", dict(body, interfaces=[interface]))["hostids"][0]

# ---- map "Local network": the switch, linked to the NORAS host
smap = api("map.get", {"output": ["sysmapid", "width", "height"], "filter": {"name": MAP},
                       "selectSelements": "extend", "selectLinks": "extend"})
if smap:
    smap = smap[0]
    icon = one("image.get", {"filter": {"name": "Switch_(64)"}}, "imageid") or \
        one("image.get", {"filter": {"name": "Switch_(48)"}}, "imageid")

    def host_of(el):
        return str((el.get("elements") or [{}])[0].get("hostid", ""))

    noras_id = one("host.get", {"filter": {"host": NORAS_HOST}}, "hostid")
    els = smap["selements"]
    if not any(e["elementtype"] == "0" and host_of(e) == str(hostid) for e in els):
        anchor = next((e for e in els if e["elementtype"] == "0" and host_of(e) == str(noras_id)), None)
        x = int(anchor["x"]) + 250 if anchor else 300
        y = int(anchor["y"]) if anchor else 200
        keep = [{k: e[k] for k in ("selementid", "elementtype", "elements", "iconid_off", "x", "y",
                                   "label") if k in e} for e in els]
        keep.append({"elementtype": 0, "elements": [{"hostid": hostid}], "iconid_off": icon,
                     "label": "{HOST.NAME}\n" + IP, "x": x, "y": y})
        api("map.update", {"sysmapid": smap["sysmapid"], "selements": keep})
        smap = api("map.get", {"output": ["sysmapid"], "sysmapids": [smap["sysmapid"]],
                               "selectSelements": "extend", "selectLinks": "extend"})[0]
    sw = next(e for e in smap["selements"] if e["elementtype"] == "0" and host_of(e) == str(hostid))
    noras = next((e for e in smap["selements"] if e["elementtype"] == "0" and host_of(e) == str(noras_id)), None)
    if noras and not any({l["selementid1"], l["selementid2"]} == {sw["selementid"], noras["selementid"]}
                         for l in smap["links"]):
        links = [{k: l[k] for k in ("linkid", "selementid1", "selementid2", "drawtype", "color", "label")}
                 for l in smap["links"]]
        links.append({"selementid1": noras["selementid"], "selementid2": sw["selementid"],
                      "drawtype": 0, "color": "00AA00", "label": "eno49 ↔ Fa0 · 192.168.100.0/24"})
        api("map.update", {"sysmapid": smap["sysmapid"], "links": links})
print(f"host {HOST} ({hostid}) configured and placed on map '{MAP}'")
