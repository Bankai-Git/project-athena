"""Zabbix checks the Internet from the host OS (idempotent, user decision 2026-11-26).

The native Zabbix agent 2 on the NORAS host (Zabbix host "Zabbix server", reached at
host.docker.internal:10050) opens HTTPS to outside sites and verifies each certificate
(`web.certificate.get`). A campus captive portal that intercepts HTTPS therefore counts as
"no Internet", the same rule Core uses.

  web.certificate.get[<site>,443]  1 = certificate verified, 0 = no answer / bad certificate
  noras.internet.up          1 when ANY site works (one site's own outage is not "no Internet")
  trigger "NORAS host: no Internet (HTTPS to outside fails)" after 90 s without any site.

Core (app/analysis/sessions.py) reads noras.internet.up and compares it with its own HTTPS
probe from the container: only when both say "down" is it an Internet outage. NORAS's own
network (containers, Zabbix, DB, switch) is checked separately and keeps working.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/setup_internet_monitoring.py
"""
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
HOST = "Zabbix server"
SITES = ["www.cisco.com", "api.opentyphoon.ai", "www.google.com"]
KEY = "noras.internet.up"
NAME = "NORAS host: no Internet (HTTPS to outside fails)"
LEARNING_TRIGGER = ("hermes-agent", "Hermes learning paused: no Internet")
TAGS = [{"tag": "component", "value": "internet"}]
TO_BIT = ('try { return JSON.parse(value).result.value === "valid" ? 1 : 0; }'
          ' catch (e) { return 0; }')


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


def upsert_item(tok, hostid, key, item):
    found = api("item.get", {"output": ["itemid"], "hostids": [hostid], "filter": {"key_": key}}, tok)
    if found:
        api("item.update", dict(item, itemid=found[0]["itemid"]), tok)
    else:
        api("item.create", dict(item, hostid=hostid, key_=key), tok)


def upsert_trigger(tok, hostid, name, trg):
    found = api("trigger.get", {"output": ["triggerid"], "hostids": [hostid], "filter": {"description": name}}, tok)
    if found:
        api("trigger.update", dict(trg, triggerid=found[0]["triggerid"]), tok)
        return found[0]["triggerid"]
    return api("trigger.create", dict(trg, description=name), tok)["triggerids"][0]


tok = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                         "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
host = api("host.get", {"output": ["hostid"], "filter": {"host": HOST},
                        "selectInterfaces": ["interfaceid", "type"]}, tok)[0]
hostid = host["hostid"]
agent_if = next(i["interfaceid"] for i in host["interfaces"] if i["type"] == "1")

vm = api("valuemap.get", {"output": ["valuemapid"], "hostids": [hostid], "filter": {"name": "NORAS Internet"}}, tok)
mappings = [{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Up"}]
if vm:
    vmid = vm[0]["valuemapid"]
    api("valuemap.update", {"valuemapid": vmid, "mappings": mappings}, tok)
else:
    vmid = api("valuemap.create", {"hostid": hostid, "name": "NORAS Internet", "mappings": mappings},
               tok)["valuemapids"][0]

site_keys = []
for site in SITES:
    key = f"web.certificate.get[{site},443]"
    site_keys.append(key)
    # "Check for not supported" turns a failed connection into "{}" so the JS step gives 0
    # (its custom value flows on to the next step).
    upsert_item(tok, hostid, key, {
        "name": f"Internet: HTTPS to {site}", "type": 0, "value_type": 3, "interfaceid": agent_if,
        "delay": "30s", "timeout": "10s", "valuemapid": vmid, "history": "30d", "trends": "365d",
        "tags": TAGS,
        "preprocessing": [
            {"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "{}"},
            {"type": 21, "params": TO_BIT, "error_handler": 0, "error_handler_params": ""}]})

formula = "max(" + ",".join(f"last(//{k})" for k in site_keys) + ")"
upsert_item(tok, hostid, KEY, {
    "name": "Internet: reachable from the NORAS host (any site)", "type": 15, "value_type": 3,
    "params": formula, "delay": "30s", "valuemapid": vmid, "history": "90d", "trends": "365d",
    "tags": TAGS})

inet_tid = upsert_trigger(tok, hostid, NAME, {
    "priority": 3, "expression": f"max(/{HOST}/{KEY},90s)=0",
    "recovery_mode": 1, "recovery_expression": f"last(/{HOST}/{KEY})=1",
    "comments": "The host OS cannot open verified HTTPS to any outside site (" + ", ".join(SITES) + "). "
                "Usually the campus network login expired (its portal intercepts HTTPS) or the uplink "
                "eno52 is down. NORAS's own network keeps working; Discord and Typhoon are unreachable "
                "until it is back.",
    "tags": TAGS})

# The learning trigger fires only when Core and this check agree, so it would duplicate this
# one: make it depend on it (it still records the pause in Latest data).
lh, ln = LEARNING_TRIGGER
lt = api("trigger.get", {"output": ["triggerid"], "filter": {"description": ln},
                         "host": lh}, tok)
if lt:
    api("trigger.update", {"triggerid": lt[0]["triggerid"], "dependencies": [{"triggerid": inet_tid}]}, tok)
print(f"{HOST}: {len(SITES)} HTTPS checks, item {KEY} and trigger '{NAME}' ready"
      + (" (learning trigger depends on it)" if lt else ""))
