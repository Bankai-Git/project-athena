"""Lower "Linux: Number of installed packages has been changed" to Information (user decision 2026-11-27).

Why: Ubuntu's unattended-upgrades changes packages by itself (security updates), so the Warning
fired for routine updates and, being Warning, started a Hermes analysis each time. As
Information it stays visible in Zabbix (Problems, host dashboard) without the AI analysis
(analysis runs for Warning and above).

The trigger is inherited from the template (Linux by Zabbix agent), so the template trigger is
changed; every host linked to that template follows. Open problems of the trigger are set to
Information too (event.acknowledge, change severity). Re-importing or upgrading the template
would restore Warning: run this script again afterwards.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/set_package_trigger_info.py
"""
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
NAME = "Linux: Number of installed packages has been changed"
INFORMATION = 1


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
templated = api("trigger.get", {"output": ["triggerid", "priority"], "templated": True,
                                "selectHosts": ["host"], "filter": {"description": NAME}}, tok)
for t in templated:
    if t["priority"] != str(INFORMATION):
        api("trigger.update", {"triggerid": t["triggerid"], "priority": INFORMATION}, tok)
    print(f"template trigger {t['triggerid']} ({', '.join(h['host'] for h in t['hosts'])}) -> Information")
inherited = api("trigger.get", {"output": ["triggerid"], "templated": False, "selectHosts": ["host"],
                                "filter": {"description": NAME}}, tok)
print("hosts that follow it:", ", ".join(h["host"] for t in inherited for h in t["hosts"]) or "none")
open_problems = api("problem.get", {"output": ["eventid", "severity"],
                                    "objectids": [t["triggerid"] for t in inherited]}, tok) if inherited else []
ids = [p["eventid"] for p in open_problems if p["severity"] != str(INFORMATION)]
if ids:
    # change severity only (no message: a message would trigger the action's update notices)
    api("event.acknowledge", {"eventids": ids, "action": 8, "severity": INFORMATION}, tok)
print(f"open problems set to Information: {len(ids)}")
