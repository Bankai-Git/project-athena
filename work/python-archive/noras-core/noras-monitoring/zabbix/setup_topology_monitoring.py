"""Neighbour discovery for the NORAS switches and an auto-drawn map (idempotent, user request 2026-11-26).

Template "NORAS Neighbors by SNMP" (linked to every host in "NORAS/Network devices"):
  noras.neighbors.raw    SNMP walk every 5 min: CDP cache, LLDP remote + management address,
                         LLDP local ports, ifName (read-only, SNMPv3 of the host)
  noras.neighbors        dependent, JavaScript topology/neighbors.js -> JSON
                         [{proto, local_port, name, remote_port, ip, platform}]
  noras.neighbors.count  dependent, number of neighbours
  noras.neighbors.names  dependent, "name @ local_port" list for the alert text
  Trigger (Information, below the Hermes threshold): the count went up -> "New neighbour on
  <switch>: ...". It stays open until the administrator closes it in Zabbix (manual close),
  and reaches Discord through action "N.O.R.A.S. Discord" like every alert.

Map "Local network" is shared read-write with user noras-core: Core's topology job
(app/topology/mapper.py) adds the neighbours and the links every 10 minutes.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/setup_topology_monitoring.py
"""
import getpass
import json
import os
import pathlib
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
TEMPLATE, TGROUP = "NORAS Neighbors by SNMP", "Templates/Network devices"
HOSTS_GROUP, MAP, CORE_USER = "NORAS/Network devices", "Local network", "noras-core"
JS = (pathlib.Path(__file__).parent / "topology" / "neighbors.js").read_text(encoding="utf-8")
WALK = ("walk[1.3.6.1.4.1.9.9.23.1.2.1.1,1.0.8802.1.1.2.1.4.1.1,1.0.8802.1.1.2.1.4.2.1.3,"
        "1.0.8802.1.1.2.1.3.7.1.4,1.3.6.1.2.1.31.1.1.1.1]")
NAMES_JS = ("var l = JSON.parse(value); return l.map(function (n) { return n.name + ' @ ' + "
            "n.local_port + (n.ip ? ' (' + n.ip + ')' : ''); }).join(', ') || '-';")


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


api = Api()
api.token = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                               "password": os.getenv("ZABBIX_API_PASSWORD")
                               or getpass.getpass("Zabbix Admin password: ")})


def one(method, params, key):
    res = api(method, dict({"output": [key]}, **params))
    return res[0][key] if res else None


tgroup = one("templategroup.get", {"filter": {"name": TGROUP}}, "groupid") or \
    api("templategroup.create", {"name": TGROUP})["groupids"][0]
tid = one("template.get", {"filter": {"host": TEMPLATE}}, "templateid")
desc = "CDP/LLDP neighbours of NORAS switches (2026-11-26). Read-only SNMP walk; Core draws the map."
if tid:
    api("template.update", {"templateid": tid, "description": desc})
else:
    tid = api("template.create", {"host": TEMPLATE, "groups": [{"groupid": tgroup}],
                                  "description": desc})["templateids"][0]

TAGS = [{"tag": "component", "value": "topology"}]
raw = {"key_": "noras.neighbors.raw", "name": "Neighbours: SNMP walk (CDP/LLDP)", "type": 20,
       "snmp_oid": WALK, "value_type": 4, "delay": "5m", "history": "1d", "trends": "0", "tags": TAGS}


def upsert(item):
    iid = one("item.get", {"templateids": [tid], "filter": {"key_": item["key_"]}}, "itemid")
    if iid:
        api("item.update", dict({k: v for k, v in item.items() if k not in ("key_", "type", "value_type")},
                                itemid=iid))
        return iid
    return api("item.create", dict(item, hostid=tid))["itemids"][0]


raw_id = upsert(raw)
dep = {"type": 18, "master_itemid": raw_id, "delay": "0", "tags": TAGS}
upsert(dict(dep, key_="noras.neighbors", name="Neighbours (JSON)", value_type=4, history="7d", trends="0",
            preprocessing=[{"type": 21, "params": JS, "error_handler": 0, "error_handler_params": ""}]))
neigh_id = one("item.get", {"templateids": [tid], "filter": {"key_": "noras.neighbors"}}, "itemid")
dep2 = dict(dep, master_itemid=neigh_id)
upsert(dict(dep2, key_="noras.neighbors.count", name="Neighbours: count", value_type=3, history="30d",
            preprocessing=[{"type": 12, "params": "$.length()", "error_handler": 0, "error_handler_params": ""}]))
upsert(dict(dep2, key_="noras.neighbors.names", name="Neighbours: list", value_type=4, history="7d",
            trends="0", preprocessing=[{"type": 21, "params": NAMES_JS, "error_handler": 0,
                                        "error_handler_params": ""}]))

# SNMP liveness (fault drill 2026-11-26): when the switch answers the SNMPv3 probe but no data
# (ACL/view change, hung agent, busy CPU), Zabbix keeps the interface "available" and only marks
# items unsupported - no problem at all. This item turns every failure into 0, so it never
# becomes unsupported, and the trigger below fires after 3 minutes without data.
upsert({"key_": "noras.snmp.alive", "name": "SNMP data received (1 = yes, 0 = no)", "type": 20,
        "snmp_oid": "get[1.3.6.1.2.1.1.3.0]", "value_type": 3, "delay": "30s", "history": "7d",
        "trends": "30d", "tags": [{"tag": "component", "value": "health"}],
        "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                          {"type": 21, "params": "return Number(value) > 0 ? 1 : 0;",  # keep the 0 from step 1
                           "error_handler": 0, "error_handler_params": ""}]})

# Fast detection (user request 2026-11-26, after the fault drill): the Cisco template waits
# 5-minute windows on 5-minute averages. These items/triggers sit next to it (nothing of the
# vendor template is changed) and fire within about 1-3 minutes.
WORST_JS = ("var w = 0; value.split('\\n').forEach(function (l) { var m = l.match(/= [A-Z]+: (\\d+)/);"
            " if (!m) return; var s = parseInt(m[1], 10); if (s === 5) return; if (s === 6) s = 2;"
            " if (s > w) w = s; }); return w;")
MAX_JS = ("var w = 0; value.split('\\n').forEach(function (l) { var m = l.match(/= [A-Za-z0-9]+: (\\d+)/);"
          " if (m && parseInt(m[1], 10) > w) w = parseInt(m[1], 10); }); return w;")
upsert({"key_": "noras.cpu.1min", "name": "CPU utilization, 1-minute average (fast)", "type": 20,
        "snmp_oid": "walk[1.3.6.1.4.1.9.9.109.1.1.1.1.7]", "value_type": 3, "units": "%", "delay": "30s",
        "history": "7d", "trends": "90d", "tags": [{"tag": "component", "value": "cpu"}],
        "preprocessing": [{"type": 21, "params": MAX_JS, "error_handler": 0, "error_handler_params": ""}]})
upsert({"key_": "noras.env.worst", "name": "Environment worst state (temperature/fan/power)", "type": 20,
        "snmp_oid": "walk[1.3.6.1.4.1.9.9.13.1.3.1.6,1.3.6.1.4.1.9.9.13.1.4.1.3,1.3.6.1.4.1.9.9.13.1.5.1.3]",
        "value_type": 3, "delay": "30s", "history": "7d", "trends": "90d",
        "tags": [{"tag": "component", "value": "health"}],
        "description": "CISCO-ENVMON-MIB worst state: 1 normal, 2 warning (or notFunctioning), "
                       "3 critical, 4 shutdown; notPresent is ignored.",
        "preprocessing": [{"type": 21, "params": WORST_JS, "error_handler": 0, "error_handler_params": ""}]})

# Instant alerts from the switch's own syslog (user request 2026-11-26): fluent-bit-mgmt posts
# error-level lines (Cisco severity 0-3) to Core, which sends them here with the Zabbix sender
# protocol (trapper, only from container "core"). Value: "SEVn %FAC-n-MNEMONIC: text".
upsert({"key_": "noras.syslog.alert", "name": "Switch syslog alert (error level)", "type": 2,
        "value_type": 4, "trapper_hosts": "core", "history": "30d", "trends": "0",
        "tags": [{"tag": "component", "value": "syslog"}]})

# Config changes (user decision 2026-11-27): the switch logs %SYS-5-CONFIG_I, Core asks Oxidized
# for a backup at once and sends "config changed by <user> via <line> (<address>)" here.
upsert({"key_": "noras.config.change", "name": "Config change (who / how)", "type": 2,
        "value_type": 4, "trapper_hosts": "core", "history": "365d", "trends": "0",
        "tags": [{"tag": "component", "value": "config"}]})

T = TEMPLATE
alive = {"description": "No SNMP data from {HOST.NAME} (2 checks in a row)", "priority": 3,
         "expression": f"max(/{T}/noras.snmp.alive,#2)=0",
         "comments": "The switch does not return SNMP data (down, unreachable, SNMP ACL/view/user changed, "
                     "or agent busy). Zabbix may still show the interface as available because the "
                     "SNMPv3 engine probe answers. Check the switch and its SNMP configuration.",
         "tags": [{"tag": "component", "value": "health"}]}
SYSLOG = [
    (4, "0-2", "Switch {HOST.NAME} reports: {ITEM.LASTVALUE}"),
    (3, "3", "Switch {HOST.NAME} reports: {ITEM.LASTVALUE}"),
]
syslog_triggers = [{"description": f"[syslog sev {sev}] " + name, "priority": prio, "type": 1,
                    "expression": f'find(/{T}/noras.syslog.alert,,"regexp","^SEV[{sev}] ")=1',
                    "recovery_mode": 2, "manual_close": 1,
                    "comments": "Sent by the switch itself over syslog (TCP) and forwarded by Core within "
                                "seconds. Close it after checking.",
                    "tags": [{"tag": "component", "value": "syslog"}]} for prio, sev, name in SYSLOG]
FAST = syslog_triggers + [alive,
        {"description": "CPU over {$CPU.UTIL.CRIT}% for 2 minutes on {HOST.NAME} (fast)", "priority": 2,
         "expression": f"min(/{T}/noras.cpu.1min,2m)>{{$CPU.UTIL.CRIT}}",
         "comments": "1-minute CPU average above the threshold for 2 minutes. The Cisco template's "
                     "own trigger confirms it after 5 more minutes.", "tags": [{"tag": "component", "value": "cpu"}]},
        {"description": "Environment WARNING on {HOST.NAME} (temperature/fan/power)", "priority": 2,
         "expression": f"last(/{T}/noras.env.worst)=2",
         "tags": [{"tag": "component", "value": "health"}]},
        {"description": "Environment CRITICAL on {HOST.NAME} (temperature/fan/power)", "priority": 4,
         "expression": f"last(/{T}/noras.env.worst)>=3",
         "comments": "A sensor, fan or power supply reports critical or shutdown. Check the switch now.",
         "tags": [{"tag": "component", "value": "health"}]}]
# 2026-11-27: when the device cannot be reached at all (e.g. the host lost eno49 for 5 minutes after
# a NetworkManager upgrade), Zabbix stops collecting instead of storing 0, so "max(#2)=0" never
# fires. nodata() covers that case.
FAST.append({"description": "No data from {HOST.NAME} for 90 seconds (unreachable)", "priority": 3,
             "expression": f"nodata(/{T}/noras.snmp.alive,90s)=1",
             "comments": "Zabbix received nothing from the device for 90 s: the device, its cable, or the "
                         "host's management interface (eno49 / NetworkManager connection noras-mgmt) is down. "
                         "Check `ip -br addr show eno49` on the host first.",
             "tags": [{"tag": "component", "value": "health"}]})
FAST.append({"description": "Config of {HOST.NAME} changed: {ITEM.LASTVALUE}", "priority": 1,
             # nodata() is evaluated on a timer; count() only when a new value arrives, so the
             # first version (count(...,10m)>0) never cleared (stuck from 06:21, 2026-11-27).
             "expression": f"nodata(/{T}/noras.config.change,10m)=0",
             "comments": "Someone left configuration mode on the device. Oxidized backed it up within "
                         "about 30 seconds (see the diff in Oxidized). Restore an older version with "
                         "noras-core/noras-monitoring/oxidized/restore_config.py. Clears after 10 minutes.",
             "tags": [{"tag": "component", "value": "config"}]})
# The first version of the liveness trigger had another name; remove it.
old = one("trigger.get", {"templateids": [tid], "filter": {"description": "No SNMP data from {HOST.NAME} for 3 minutes"}},
          "triggerid")
if old:
    api("trigger.delete", [old])
for trg in FAST:
    xid = one("trigger.get", {"templateids": [tid], "filter": {"description": trg["description"]}}, "triggerid")
    if xid:
        api("trigger.update", dict(trg, triggerid=xid))
    else:
        api("trigger.create", trg)

trigger = {"description": "New neighbour on {HOST.NAME}: {ITEM.LASTVALUE2}", "priority": 1,
           "expression": f"last(/{T}/noras.neighbors.count)>last(/{T}/noras.neighbors.count,#2)"
                         f" and length(last(/{T}/noras.neighbors.names))>=0",
           "recovery_mode": 2, "manual_close": 1, "type": 1,
           "comments": "A device appeared on a switch port (CDP/LLDP). Core adds it to map "
                       "'Local network' within 10 minutes. Close this problem after checking it.",
           "tags": TAGS}
trid = one("trigger.get", {"templateids": [tid], "filter": {"description": trigger["description"]}}, "triggerid")
if trid:
    api("trigger.update", dict(trigger, triggerid=trid))
else:
    api("trigger.create", trigger)

# Link the template to every host of the network-devices group.
gid = one("hostgroup.get", {"filter": {"name": HOSTS_GROUP}}, "groupid")
hosts = api("host.get", {"output": ["hostid"], "groupids": [gid]}) if gid else []
if hosts:
    api("host.massadd", {"hosts": hosts, "templates": [{"templateid": tid}]})

# Share the map read-write with Core's user (its token draws the neighbours).
uid = one("user.get", {"filter": {"username": CORE_USER}}, "userid")
smap = api("map.get", {"output": ["sysmapid"], "filter": {"name": MAP}, "selectUsers": "extend"})
if smap and uid:
    users = [u for u in smap[0]["users"] if u["userid"] != uid] + [{"userid": uid, "permission": 3}]
    api("map.update", {"sysmapid": smap[0]["sysmapid"],
                       "users": [{"userid": u["userid"], "permission": u["permission"]} for u in users]})
print(f"template {TEMPLATE} ({tid}) linked to {len(hosts)} host(s); map '{MAP}' shared with {CORE_USER}")
