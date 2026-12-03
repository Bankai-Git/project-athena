"""Zabbix side of the web CLI (idempotent, user decision 2026-11-27).

Network devices (group "NORAS/Network devices") get two entries in their host menu, also when
clicked on a map:
  NORAS -> Open CLI                  Core /cli/{HOST.HOST} -> Guacamole SSH session (login there)
  NORAS -> Config history (Oxidized)  every backed-up version of the device and its diffs
A config change made in the CLI logs %SYS-5-CONFIG_I; Core then has Oxidized back it up at once.

Guacamole itself is monitored: host "Access · Guacamole" (group "NORAS/Device access"), HTTP
check of its API every minute, trigger after 3 failed checks.

Usage (from the NORAS directory):
  .venv/bin/python noras-access/setup_zabbix.py
"""
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
DEVICES = "NORAS/Network devices"
ACCESS_GROUP, HOST, NAME = "NORAS/Device access", "guacamole", "Access · Guacamole"
KEY = "noras.http.up[guacamole]"


def api(method, params, token=None):
    req = urllib.request.Request(URL, json.dumps({"jsonrpc": "2.0", "method": method, "params": params,
                                                  "id": 1}).encode(), headers={"Content-Type": "application/json-rpc"})
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req, timeout=30) as r:
        body = json.load(r)
    if "error" in body:
        raise RuntimeError(f"{method}: {body['error']}")
    return body["result"]


def first(result, key):
    return result[0][key] if result else None


tok = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                         "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
devices = first(api("hostgroup.get", {"output": ["groupid"], "filter": {"name": [DEVICES]}}, tok), "groupid")

for script in (
    {"name": "Open CLI", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1, "groupid": devices,
     "url": "http://127.0.0.1:8000/cli/{HOST.HOST}",
     "description": "Web SSH terminal to this device (Apache Guacamole). Log in to Guacamole, then to the "
                    "device; nothing is stored. Sessions are recorded. Config changes are backed up by "
                    "Oxidized within about 30 s."},
    {"name": "Config history (Oxidized)", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1,
     "groupid": devices, "url": "http://127.0.0.1:8888/node/version?node_full={HOST.HOST}",
     "description": "Every backed-up version of this device's config, with diffs. Restore with "
                    "noras-core/noras-monitoring/oxidized/restore_config.py."},
):
    sid = first(api("script.get", {"output": ["scriptid"], "filter": {"name": script["name"]}}, tok), "scriptid")
    if sid:
        api("script.update", dict(script, scriptid=sid), tok)
    else:
        api("script.create", script, tok)

gid = first(api("hostgroup.get", {"output": ["groupid"], "filter": {"name": [ACCESS_GROUP]}}, tok), "groupid") \
    or api("hostgroup.create", {"name": ACCESS_GROUP}, tok)["groupids"][0]
hostid = first(api("host.get", {"output": ["hostid"], "filter": {"host": HOST}}, tok), "hostid")
host = {"name": NAME, "groups": [{"groupid": gid}],
        "description": "Apache Guacamole web CLI (noras-access). Data in schema guacamole of database noras.",
        "tags": [{"tag": "component", "value": "access"}]}
if hostid:
    api("host.update", dict(host, hostid=hostid), tok)
else:
    hostid = api("host.create", dict(host, host=HOST), tok)["hostids"][0]
item = {"name": "Guacamole web/API", "type": 19, "value_type": 3, "delay": "1m", "timeout": "10s",
        "url": "http://noras-guacamole:8080/guacamole/api/languages", "status_codes": "200",
        "history": "30d", "trends": "365d", "tags": [{"tag": "component", "value": "access"}],
        "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                          {"type": 21, "params": "return value === '0' ? 0 : 1;",
                           "error_handler": 0, "error_handler_params": ""}]}
iid = first(api("item.get", {"output": ["itemid"], "hostids": [hostid], "filter": {"key_": KEY}}, tok), "itemid")
if iid:
    api("item.update", dict(item, itemid=iid), tok)
else:
    api("item.create", dict(item, hostid=hostid, key_=KEY), tok)
trg = {"description": "Guacamole web CLI is down", "priority": 3, "expression": f"max(/{HOST}/{KEY},#3)=0",
       "comments": "The web CLI to network devices does not answer (container noras-guacamole, or its "
                   "database schema guacamole). PuTTY/console still work.",
       "tags": [{"tag": "component", "value": "access"}]}
tid = first(api("trigger.get", {"output": ["triggerid"], "hostids": [hostid],
                                "filter": {"description": trg["description"]}}, tok), "triggerid")
if tid:
    api("trigger.update", dict(trg, triggerid=tid), tok)
else:
    api("trigger.create", trg, tok)
print("Zabbix: 'Open CLI' and 'Config history (Oxidized)' on network devices; Guacamole monitored")
