"""Show in Zabbix when Hermes' learning is paused for lack of Internet (idempotent, 2026-11-26).

Host "Hermes Agent" (hermes-agent) gets trapper item `noras.learning.internet`, pushed by Core
(app/analysis/sessions.py, Zabbix sender, allowed host "core"): 0 = the learning session is
paused because HTTPS to the Internet fails (or is intercepted), 1 = back.
Trigger (Warning): "Hermes learning paused: no Internet". Zabbix is local, so the problem is
visible in the frontend even while Discord cannot be reached; Discord gets it when it is back.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/setup_learning_monitoring.py
"""
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
HOST, KEY = "hermes-agent", "noras.learning.internet"
NAME = "Hermes learning paused: no Internet"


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


tok = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                         "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
hostid = api("host.get", {"output": ["hostid"], "filter": {"host": HOST}}, tok)[0]["hostid"]
vm = api("valuemap.get", {"output": ["valuemapid"], "hostids": [hostid], "filter": {"name": "Learning Internet"}}, tok)
mappings = [{"value": "0", "newvalue": "Paused (no Internet)"}, {"value": "1", "newvalue": "OK"}]
if vm:
    vmid = vm[0]["valuemapid"]
    api("valuemap.update", {"valuemapid": vmid, "mappings": mappings}, tok)
else:
    vmid = api("valuemap.create", {"hostid": hostid, "name": "Learning Internet", "mappings": mappings},
               tok)["valuemapids"][0]
item = {"name": "Learning: Internet for Hermes (Core)", "type": 2, "value_type": 3, "trapper_hosts": "core",
        "valuemapid": vmid, "history": "90d", "trends": "365d",
        "tags": [{"tag": "component", "value": "learning"}]}
iid = api("item.get", {"output": ["itemid"], "hostids": [hostid], "filter": {"key_": KEY}}, tok)
if iid:
    api("item.update", dict(item, itemid=iid[0]["itemid"]), tok)
else:
    api("item.create", dict(item, hostid=hostid, key_=KEY), tok)
trg = {"description": NAME, "priority": 2, "expression": f"last(/{HOST}/{KEY})=0",
       "comments": "Core found no working HTTPS to the Internet during a learning session (often the campus "
                   "network login expired and its portal intercepts HTTPS). Hermes waits and resumes by "
                   "itself; if the night loses 15 minutes or more, Core asks on Discord whether to make it up.",
       "tags": [{"tag": "component", "value": "learning"}]}
tid = api("trigger.get", {"output": ["triggerid"], "hostids": [hostid], "filter": {"description": NAME}}, tok)
if tid:
    api("trigger.update", dict(trg, triggerid=tid[0]["triggerid"]), tok)
else:
    api("trigger.create", trg, tok)
print(f"{HOST}: item {KEY} and trigger '{NAME}' ready")
