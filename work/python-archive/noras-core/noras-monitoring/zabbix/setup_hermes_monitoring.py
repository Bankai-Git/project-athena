"""Monitor the Zabbix <-> Hermes Agent connection and show it on "Global view" (idempotent).

Host "Hermes Agent" (group "CONTAINER · SERVER UBUNTU 1", named after the diagram box).
All checks run on zabbix-server over noras_observability (no ICMP; transport policy):
  hermes.api.health                 HTTP agent  http://hermes:8642/health  -> 2 Up / 1 Problem / 0 Down
                                    (unreachable = item unsupported -> nodata fires the trigger)
  net.tcp.service.perf[tcp,hermes,8642]   TCP connect time to the Hermes API (s; 0 = down)
  net.tcp.service[tcp,hermes,9119]        Hermes dashboard port up (1/0)
Triggers: API down (High), API slow > 1 s (Warning), dashboard down (Warning).
Adds a row "Zabbix ↔ Hermes Agent" to dashboard "Global view".

Usage (from the NORAS directory):
  ZABBIX_API_PASSWORD=... .venv/bin/python noras-core/noras-monitoring/zabbix/setup_hermes_monitoring.py
"""
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
GROUP = "CONTAINER · SERVER UBUNTU 1"
HOST, NAME = "hermes-agent", "Hermes Agent"
K_HEALTH = "hermes.api.health"
K_PERF = "net.tcp.service.perf[tcp,hermes,8642]"
K_DASH = "net.tcp.service[tcp,hermes,9119]"
TITLE = "Zabbix ↔ Hermes Agent"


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
                               "password": os.environ["ZABBIX_API_PASSWORD"]})


def one(method, params, key):
    res = api(method, dict({"output": [key]}, **params))
    return res[0][key] if res else None


group = one("hostgroup.get", {"filter": {"name": GROUP}}, "groupid") or \
    api("hostgroup.create", {"name": GROUP})["groupids"][0]

# Webhook/Grafana users may read the group, so its alerts reach Core too.
ug = api("usergroup.get", {"output": ["usrgrpid"], "filter": {"name": "NORAS read-only"},
                           "selectHostGroupRights": "extend"})
if ug:
    rights = {r["id"]: r["permission"] for r in ug[0]["hostgroup_rights"]}
    rights[group] = "2"
    api("usergroup.update", {"usrgrpid": ug[0]["usrgrpid"],
                             "hostgroup_rights": [{"id": k, "permission": v} for k, v in rights.items()]})

body = {"host": HOST, "name": NAME, "groups": [{"groupid": group}],
        "description": "Hermes Agent sub-container (SERVER UBUNTU 1). Checked from zabbix-server "
                       "over noras_observability: API :8642 and dashboard :9119."}
hostid = one("host.get", {"filter": {"host": HOST}}, "hostid")
if hostid:
    api("host.update", dict(body, hostid=hostid))
else:
    hostid = api("host.create", body)["hostids"][0]

vm = api("valuemap.get", {"output": ["valuemapid"], "hostids": [hostid], "filter": {"name": "Up/Down"}})
if not vm:
    api("valuemap.create", {"hostid": hostid, "name": "Up/Down",
                            "mappings": [{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Up"}]})
vmid = one("valuemap.get", {"hostids": [hostid], "filter": {"name": "Up/Down"}}, "valuemapid")
# Three-state map for the API health: 0 Down (unreachable), 1 Problem (answers, not ok), 2 Up.
STATUS_MAP = [{"value": "0", "newvalue": "Down"}, {"value": "1", "newvalue": "Problem"},
              {"value": "2", "newvalue": "Up"}]
smid = one("valuemap.get", {"hostids": [hostid], "filter": {"name": "Hermes status"}}, "valuemapid")
if smid:
    api("valuemap.update", {"valuemapid": smid, "mappings": STATUS_MAP})
else:
    smid = api("valuemap.create", {"hostid": hostid, "name": "Hermes status",
                                   "mappings": STATUS_MAP})["valuemapids"][0]
# Unreachable makes the HTTP check fail; step 1 turns that failure into the value 0.
HEALTH_JS = ("var d; try { d = JSON.parse(value); } catch (e) { return 0; }"
             " if (typeof d !== 'object' || d === null) return 0;"
             " return d.status === 'ok' ? 2 : 1;")

ITEMS = [
    {"key_": K_HEALTH, "name": "Hermes API", "type": 19, "value_type": 3,
     "url": "http://hermes:8642/health", "timeout": "5s", "status_codes": "200", "valuemapid": smid,
     "preprocessing": [{"type": 26, "params": "-1", "error_handler": 2, "error_handler_params": "0"},
                       {"type": 21, "params": HEALTH_JS, "error_handler": 0, "error_handler_params": ""}]},
    {"key_": K_PERF, "name": "Response time", "type": 3, "value_type": 0,
     "units": "s"},
    {"key_": K_DASH, "name": "Dashboard", "type": 3, "value_type": 3,
     "valuemapid": vmid},
]
itemid = {}
for it in ITEMS:
    it = dict(it, delay="30s", tags=[{"tag": "component", "value": "hermes"},
                                     {"tag": "scope", "value": "availability"}])
    iid = one("item.get", {"hostids": [hostid], "filter": {"key_": it["key_"]}}, "itemid")
    if iid:
        api("item.update", dict({k: v for k, v in it.items() if k not in ("key_", "type", "value_type")},
                                itemid=iid))
    else:
        iid = api("item.create", dict(it, hostid=hostid))["itemids"][0]
    itemid[it["key_"]] = iid

TRIGGERS = [
    ("Hermes Agent API unreachable from Zabbix", 4, f"max(/{HOST}/{K_HEALTH},2m)=0 or nodata(/{HOST}/{K_HEALTH},2m)=1"),
    ("Hermes Agent API reports a problem", 2, f"last(/{HOST}/{K_HEALTH})=1"),
    ("Hermes Agent API slow (TCP connect > 1 s)", 2, f"min(/{HOST}/{K_PERF},5m)>1"),
    ("Hermes Agent dashboard down", 2, f"max(/{HOST}/{K_DASH},2m)=0"),
]
for desc, prio, expr in TRIGGERS:
    if not one("trigger.get", {"hostids": [hostid], "filter": {"description": desc}}, "triggerid"):
        api("trigger.create", {"description": desc, "priority": prio, "expression": expr,
                               "tags": [{"tag": "component", "value": "hermes"}]})

# ---- Global view: one row "Zabbix ↔ Hermes Agent" below the existing widgets.
dash = api("dashboard.get", {"output": "extend", "selectPages": "extend",
                             "filter": {"name": "Global view"}})[0]
page = dash["pages"][0]
OURS = (TITLE, "Hermes API", "Hermes dashboard", "Hermes ·")
keep = [w for w in page["widgets"] if not w["name"].startswith(OURS)]
row = max((int(w["y"]) + int(w["height"]) for w in keep), default=0)


GREEN, YELLOW, RED = "43A047", "FDD835", "E53935"
# Background colour by value (Zabbix uses the highest threshold the value reaches):
# green = Up, yellow = problem (degraded), red = Down.
STATUS = [(RED, "0"), (YELLOW, "1"), (GREEN, "2")]            # Down / Problem / Up
UPDOWN = [(RED, "0"), (GREEN, "1")]                           # Down / Up
LATENCY = [(RED, "0"), (GREEN, "0.000001"), (YELLOW, "1")]    # 0 s = no connection; > 1 s = slow


def item_widget(name, x, w, iid, thresholds, decimals=0):
    fields = [{"type": 4, "name": "itemid.0", "value": iid},
              # description + value only, sized to fit the box
              {"type": 0, "name": "show.0", "value": 1}, {"type": 0, "name": "show.1", "value": 2},
              {"type": 0, "name": "desc_size", "value": 10}, {"type": 0, "name": "value_size", "value": 24},
              # decimals default to 35 %, larger than the 24 % value; keep them equal
              {"type": 0, "name": "decimal_size", "value": 24},
              {"type": 0, "name": "units_size", "value": 18},
              {"type": 0, "name": "decimal_places", "value": decimals}]
    for n, (color, value) in enumerate(thresholds):
        fields += [{"type": 1, "name": f"thresholds.{n}.color", "value": color},
                   {"type": 1, "name": f"thresholds.{n}.threshold", "value": value}]
    return {"type": "item", "name": name, "x": x, "y": row, "width": w, "height": 4, "view_mode": 0,
            "fields": fields}


new = [
    item_widget("Hermes · API :8642", 0, 14, itemid[K_HEALTH], STATUS),
    item_widget("Hermes · Response", 14, 14, itemid[K_PERF], LATENCY, decimals=2),
    item_widget("Hermes · Web :9119", 28, 14, itemid[K_DASH], UPDOWN),
    {"type": "svggraph", "name": f"{TITLE} · Response time (1 h)", "x": 42, "y": row, "width": 30,
     "height": 4, "view_mode": 0,
     # Data set of type "item list" (dataset_type 0), pinned to the item id.
     "fields": [{"type": 0, "name": "ds.0.dataset_type", "value": 0},
                {"type": 4, "name": "ds.0.itemids.0", "value": itemid[K_PERF]},
                {"type": 1, "name": "ds.0.color.0", "value": GREEN},
                {"type": 0, "name": "ds.0.width", "value": 2},
                {"type": 1, "name": "time_period._reference", "value": "DASHBOARD._timeperiod"},
                {"type": 0, "name": "legend", "value": 1},
                # Shade the graph red while a Hermes problem is open (Down/slow).
                {"type": 0, "name": "show_problems", "value": 1},
                {"type": 1, "name": "problemhosts.0", "value": HOST}]},
]


def clean(w):
    out = {k: w[k] for k in ("type", "name", "x", "y", "width", "height", "view_mode", "fields") if k in w}
    if "widgetid" in w:
        out["widgetid"] = w["widgetid"]
    return out


pages = [{"dashboard_pageid": page["dashboard_pageid"], "name": page["name"],
          "display_period": page["display_period"], "widgets": [clean(w) for w in keep + new]}]
pages += [{"dashboard_pageid": p["dashboard_pageid"]} for p in dash["pages"][1:]]
api("dashboard.update", {"dashboardid": dash["dashboardid"], "pages": pages})
print(f"host {NAME} ({hostid}) and Global view row '{TITLE}' configured")
