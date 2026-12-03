"""Make Zabbix monitor every N.O.R.A.S. data store (idempotent).

One host per box of "N.O.R.A.S DataBase" on the architecture diagram
(group "N.O.R.A.S DataBase" + sub-group per box):
  DataBase · Postgres - "PostgreSQL by Zabbix agent 2" via zabbix-agent2 -> postgres:5432
  DataBase · Netbox   - one host for all of NetBox: "PostgreSQL by Zabbix agent 2"
                        -> netbox-db:5432, "Redis by Zabbix agent 2" -> redis:6379, and an
                        HTTP check of http://netbox:8080/login/; its web link is NetBox itself
  DataBase · Loki     - HTTP agent http://loki:3100/ready
  DataBase · Oxidized - HTTP agent http://oxidized:8888/nodes.json (enabled since
                        2026-11-26: router.db lists sw-2960s-01)

Secrets come from the ignored .env files and are stored as Zabbix secret macros.
Usage (from the NORAS directory, Zabbix frontend on 127.0.0.1:8080):
  ZABBIX_API_USER=Admin ZABBIX_API_PASSWORD=... .venv/bin/python noras-core/noras-monitoring/zabbix/setup_datastore_monitoring.py
"""
import json
import os
import pathlib
import urllib.request

NORAS = pathlib.Path(__file__).resolve().parents[3]
URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
GROUP = "N.O.R.A.S DataBase"  # matches the diagram box; was "NORAS/Data stores"
# Sub-groups follow the boxes inside N.O.R.A.S DataBase on the architecture diagram.
BOX = {"noras-postgres": "Postgres", "netbox": "Netbox", "noras-loki": "Loki", "oxidized": "Oxidized"}
# Earlier per-component NetBox hosts, merged into "netbox" on 2026-11-24.
RETIRED_HOSTS = ["netbox-web", "netbox-postgres", "netbox-redis"]
AGENT_DNS = "zabbix-agent2"


def env(path, key):
    for line in (NORAS / path).read_text().splitlines():
        if line.startswith(key + "="):
            return line.split("=", 1)[1].strip()
    raise KeyError(f"{key} not in {path}")


class Api:
    def __init__(self):
        self.token, self.n = None, 0

    def __call__(self, method, params):
        self.n += 1
        req = urllib.request.Request(URL, json.dumps(
            {"jsonrpc": "2.0", "method": method, "params": params, "id": self.n}).encode(),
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


def one(method, flt, key):
    res = api(method, {"output": [key], "filter": flt})
    return res[0][key] if res else None


group = one("hostgroup.get", {"name": GROUP}, "groupid") or \
    api("hostgroup.create", {"name": GROUP})["groupids"][0]
subgroup = {}
for box in sorted(set(BOX.values())):
    name = f"{GROUP}/{box}"
    subgroup[box] = one("hostgroup.get", {"name": name}, "groupid") or \
        api("hostgroup.create", {"name": name})["groupids"][0]

# Webhook/Grafana users may read the group, so its alerts reach Core.
ug = api("usergroup.get", {"output": ["usrgrpid"], "filter": {"name": "NORAS read-only"},
                           "selectHostGroupRights": "extend"})
if ug:
    rights = {r["id"]: r["permission"] for r in ug[0]["hostgroup_rights"]}
    for gid in [group, *subgroup.values()]:
        rights[gid] = "2"
    api("usergroup.update", {"usrgrpid": ug[0]["usrgrpid"],
                             "hostgroup_rights": [{"id": k, "permission": v} for k, v in rights.items()]})

tpl = {n: one("template.get", {"name": n}, "templateid")
       for n in ("PostgreSQL by Zabbix agent 2", "Redis by Zabbix agent 2")}
agent_iface = [{"type": 1, "main": 1, "useip": 0, "ip": "", "dns": AGENT_DNS, "port": "10050"}]
mon_pw = env("noras-core/noras-monitoring/zabbix/.env", "ZABBIX_MONITOR_DB_PASSWORD")
netbox_db = env("noras-database/netbox-docker/env/postgres.env", "POSTGRES_DB")
redis_pw = env("noras-database/netbox-docker/env/redis.env", "REDIS_PASSWORD")


# Each data store opens its own web page from the Zabbix host menu ("NORAS" -> "Open web UI").
# Adminer (127.0.0.1:8081) for PostgreSQL; the password is typed at login, never in the URL.
WEB_URLS = {
    "noras-postgres": "http://127.0.0.1:8081/?pgsql=postgres&username=zbx_monitor&db=noras",
    "netbox": "http://127.0.0.1:8008/",  # one web server for all of NetBox
    "noras-loki": "http://127.0.0.1:3000/d/noras-logs",
    "oxidized": "http://127.0.0.1:8888/",
}


def upsert_host(host, name, templates=(), macros=(), interfaces=(), status=0, description=""):
    hostid = one("host.get", {"host": host}, "hostid")
    macros = list(macros) + [{"macro": "{$NORAS.WEB.URL}", "value": WEB_URLS[host],
                              "description": "Web UI opened from the Zabbix host menu"}]
    body = {"host": host, "name": name, "status": status,
            "groups": [{"groupid": group}, {"groupid": subgroup[BOX[host]]}],
            "description": description, "macros": macros,
            "templates": [{"templateid": t} for t in templates]}
    if hostid:
        api("host.update", dict(body, hostid=hostid))
    else:
        body["interfaces"] = list(interfaces)
        hostid = api("host.create", body)["hostids"][0]
    return hostid


def pg_macros(conn, db):
    return [{"macro": "{$PG.CONNSTRING.AGENT2}", "value": conn},
            {"macro": "{$PG.USER}", "value": "zbx_monitor"},
            {"macro": "{$PG.PASSWORD}", "value": mon_pw, "type": 1},
            {"macro": "{$PG.DATABASE}", "value": db}]


upsert_host("noras-postgres", "DataBase · Postgres", [tpl["PostgreSQL by Zabbix agent 2"]],
            pg_macros("tcp://postgres:5432", "noras"), agent_iface,
            description="N.O.R.A.S. PostgreSQL (Core schema public + Zabbix schema zabbix).")


def http_check(hostid, host, name, url, js):
    key = f"noras.http.up[{host}]"
    itemid = one("item.get", {"hostid": hostid, "key_": key}, "itemid")
    item = {"name": f"{name}: service up", "key_": key, "type": 19, "value_type": 3,
            "url": url, "delay": "1m", "timeout": "5s", "status_codes": "200",
            "preprocessing": [{"type": 21, "params": js,
                               "error_handler": 0, "error_handler_params": ""}]}
    if itemid:
        api("item.update", dict({k: v for k, v in item.items() if k != "key_"}, itemid=itemid))
    else:
        api("item.create", dict(item, hostid=hostid))
    desc = f"{name} is down"
    if not one("trigger.get", {"description": desc}, "triggerid"):
        api("trigger.create", {"description": desc, "priority": 4,
            "expression": f"last(/{host}/{key})=0 or nodata(/{host}/{key},5m)=1",
            "tags": [{"tag": "scope", "value": "availability"}, {"tag": "component", "value": host}]})


# NetBox: one host covering its web app, its own PostgreSQL, and its task-queue Redis.
netbox = upsert_host(
    "netbox", "DataBase · Netbox",
    [tpl["PostgreSQL by Zabbix agent 2"], tpl["Redis by Zabbix agent 2"]],
    pg_macros("tcp://netbox-db:5432", netbox_db)
    + [{"macro": "{$REDIS.CONN.URI}", "value": "tcp://redis:6379"},
       {"macro": "{$REDIS.PASSWORD}", "value": redis_pw, "type": 1}],
    agent_iface,
    description="NetBox (inventory): web app, its own PostgreSQL (netbox-db) and task-queue Redis.")
http_check(netbox, "netbox", "DataBase · Netbox", "http://netbox:8080/login/", "return 1;")

loki = upsert_host("noras-loki", "DataBase · Loki", description="Raw log store (TCP Syslog).")
http_check(loki, "noras-loki", "DataBase · Loki", "http://loki:3100/ready",
           "return value.trim() === 'ready' ? 1 : 0;")
oxi = upsert_host("oxidized", "DataBase · Oxidized", status=0,
                  description="Config backup over SSH (read-only account). Enabled 2026-11-26 when router.db got sw-2960s-01.")
http_check(oxi, "oxidized", "DataBase · Oxidized", "http://oxidized:8888/nodes.json",
           "return JSON.parse(value).length >= 0 ? 1 : 0;")

retired = api("host.get", {"output": ["hostid"], "filter": {"host": RETIRED_HOSTS}})
if retired:
    api("host.delete", [h["hostid"] for h in retired])
script = {"name": "Open web UI", "type": 6, "scope": 2, "menu_path": "NORAS",
          "url": "{$NORAS.WEB.URL}", "new_window": 1, "groupid": group,
          "description": "Opens this data store's own web page (Adminer, NetBox, Grafana Logs, Oxidized)."}
sid = one("script.get", {"name": script["name"]}, "scriptid")
if sid:
    api("script.update", dict(script, scriptid=sid))
else:
    api("script.create", script)
print("data store monitoring configured")
