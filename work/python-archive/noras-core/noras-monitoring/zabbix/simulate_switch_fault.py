"""Fault drill for SW-2960S-01 without touching the switch (user request 2026-11-26).

start: host-level macros on sw-2960s-01 lower two thresholds, so the switch's REAL values
       raise real problems through the whole chain (Zabbix -> Discord + Core -> Hermes):
         {$CPU.UTIL.CRIT} 90 -> 5      "High CPU utilization"            (Warning, 5 min avg)
         {$TEMP_WARN}     50 -> 20     "Temperature is above warning"    (Warning)
stop:  deletes exactly these host macros (marked "NORAS fault drill"); the template values
       apply again and the problems resolve on the next checks.

urgent-start / urgent-stop: a temporary severity-0 (Not classified) trigger on the switch that
       fires on a trapper value starting with "DRILL0 " (Core sends it), to test the urgent path.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/simulate_switch_fault.py start|stop|urgent-start|urgent-stop
"""
import getpass
import json
import os
import sys
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
HOST, MARK = "sw-2960s-01", "NORAS fault drill (2026-11-26) - delete with simulate_switch_fault.py stop"
DRILL = {"{$CPU.UTIL.CRIT}": "5", "{$TEMP_WARN}": "20"}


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


mode = (sys.argv[1:] or [""])[0]
if mode not in ("start", "stop", "urgent-start", "urgent-stop"):
    raise SystemExit("usage: simulate_switch_fault.py start|stop|urgent-start|urgent-stop")
tok = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                         "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
hostid = api("host.get", {"output": ["hostid"], "filter": {"host": HOST}}, tok)[0]["hostid"]
existing = api("usermacro.get", {"output": ["hostmacroid", "macro", "value", "description"], "hostids": [hostid]}, tok)
ours = [m for m in existing if m.get("description") == MARK]
URGENT_NAME = "NORAS drill: unknown-severity problem on {HOST.NAME} ({ITEM.LASTVALUE})"
if mode.startswith("urgent"):
    found = api("trigger.get", {"output": ["triggerid"], "hostids": [hostid],
                                "filter": {"description": URGENT_NAME}}, tok)
    prio = int((sys.argv[2:] or ["0"])[0])   # urgent-start 5 = Disaster
    if mode == "urgent-start" and not found:
        api("trigger.create", {"description": URGENT_NAME, "priority": prio, "type": 1, "manual_close": 1,
                               "recovery_mode": 2, "comments": MARK,
                               "expression": f'find(/{HOST}/noras.syslog.alert,,"regexp","^DRILL[05] ")=1'}, tok)
    if mode == "urgent-stop" and found:
        api("trigger.delete", [t["triggerid"] for t in found], tok)
    print(mode, "done")
    raise SystemExit(0)
if mode == "start":
    for macro, value in DRILL.items():
        if any(m["macro"] == macro and m.get("description") != MARK for m in existing):
            raise SystemExit(f"{macro} already set on the host by someone else; not touching it")
    for macro, value in DRILL.items():
        mine = next((m for m in ours if m["macro"] == macro), None)
        if mine:
            api("usermacro.update", {"hostmacroid": mine["hostmacroid"], "value": value}, tok)
        else:
            api("usermacro.create", {"hostid": hostid, "macro": macro, "value": value, "description": MARK}, tok)
    print("fault drill STARTED:", ", ".join(f"{k}={v}" for k, v in DRILL.items()))
else:
    if ours:
        api("usermacro.delete", [m["hostmacroid"] for m in ours], tok)
    left = [m["macro"] for m in api("usermacro.get", {"output": ["macro", "description"], "hostids": [hostid]}, tok)
            if m.get("description") == MARK]
    print("fault drill STOPPED: removed", len(ours), "macro(s); remaining drill macros:", left or "none")
