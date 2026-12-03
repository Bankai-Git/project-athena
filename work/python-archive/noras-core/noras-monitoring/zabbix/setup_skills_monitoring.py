"""Zabbix skill board (idempotent, user decision 2026-11-27).

Host "Hermes Skills" (hermes-skills, group NORAS/Learning) is filled by Core every 5 minutes with
the Zabbix sender (allowed host "core"), from schema learning (app/analysis/skills.py):

  noras.skills.discovery          LLD: one entry per skill ({#SKILL} {#DEVICE} {#DEVCLASS} {#LAYER} {#KIND})
  noras.skill.status[{#SKILL}]    1 certified, 2 waiting for the exam, 3 not certified,
                                  4 learning/updating now, 5 update queued by an admin
  noras.skill.age[{#SKILL}]       days since the skill was created
  noras.skill.info[{#SKILL}]      the full card: category, created when/by, sources (teachers),
                                  certifier, topic origin, next update, whole text
  noras.skills.board / total / certified / queued, noras.learning.current / last_exam

Item tags carry the category (class, device, layer, kind), so Latest data and the dashboard can
filter and group by them. Trigger prototype (Information): skill not certified by Typhoon.
Host menu "NORAS -> Manage skills (Admin)" opens Core /skills, where update (one skill or a whole
category) and delete need a Zabbix Super admin password.

Usage (from the NORAS directory):
  .venv/bin/python noras-core/noras-monitoring/zabbix/setup_skills_monitoring.py
"""
import getpass
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
GROUP, HOST, NAME = "NORAS/Learning", "hermes-skills", "Hermes Skills"
DASHBOARD = "N.O.R.A.S. Skills"
TRAP = {"type": 2, "trapper_hosts": "core"}
TAG = [{"tag": "component", "value": "skill"}]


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


def first(rows, key):
    return rows[0][key] if rows else None


def upsert(tok, kind, idkey, filt, obj, create_extra):
    found = api(f"{kind}.get", dict(filt, output=[idkey]), tok)
    if found:
        api(f"{kind}.update", dict(obj, **{idkey: found[0][idkey]}), tok)
        return found[0][idkey]
    return api(f"{kind}.create", dict(obj, **create_extra), tok)[f"{idkey}s"][0]


tok = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                         "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
gid = first(api("hostgroup.get", {"output": ["groupid"], "filter": {"name": [GROUP]}}, tok), "groupid") \
    or api("hostgroup.create", {"name": GROUP}, tok)["groupids"][0]
hostid = upsert(tok, "host", "hostid", {"filter": {"host": HOST}},
                {"name": NAME, "groups": [{"groupid": gid}],
                 "description": "What Hermes learned (schema learning). Pushed by Core every 5 minutes.",
                 "tags": TAG}, {"host": HOST})
vmid = upsert(tok, "valuemap", "valuemapid", {"hostids": [hostid], "filter": {"name": "Skill status"}},
              {"mappings": [{"value": "1", "newvalue": "✅ รับรองแล้ว"},
                            {"value": "2", "newvalue": "⚠️ รอสอบ/รอรับรอง"},
                            {"value": "3", "newvalue": "❌ ไม่ผ่านการรับรอง"},
                            {"value": "4", "newvalue": "🔄 กำลังเรียน/อัปเดต"},
                            {"value": "5", "newvalue": "⏳ รออัปเดต"}]},
              {"hostid": hostid, "name": "Skill status"})

items = {}
for key, name, vtype in [
        ("noras.skills.total", "Skills: total", 3), ("noras.skills.certified", "Skills: certified", 3),
        ("noras.skills.queued", "Skills: update queued", 3),
        ("noras.learning.current", "Learning: now", 4), ("noras.learning.last_exam", "Learning: last exam", 4),
        ("noras.skills.board", "Skills: board", 4)]:
    items[key] = upsert(tok, "item", "itemid", {"hostids": [hostid], "filter": {"key_": key}},
                        dict(TRAP, name=name, value_type=vtype, history="365d",
                             trends="365d" if vtype == 3 else "0", tags=TAG),
                        {"hostid": hostid, "key_": key})

rule = upsert(tok, "discoveryrule", "itemid", {"hostids": [hostid], "filter": {"key_": "noras.skills.discovery"}},
              dict(TRAP, name="Skills discovery", lifetime_type=2, enabled_lifetime_type=2,
                   description="Core sends the list of live skills; a deleted skill disappears at once."),
              {"hostid": hostid, "key_": "noras.skills.discovery"})
ptags = TAG + [{"tag": "skill", "value": "{#SKILL}"}, {"tag": "device", "value": "{#DEVICE}"},
               {"tag": "class", "value": "{#DEVCLASS}"}, {"tag": "layer", "value": "{#LAYER}"},
               {"tag": "kind", "value": "{#KIND}"}]
for key, name, vtype, extra in [
        ("noras.skill.status[{#SKILL}]", "Skill {#SKILL}: status", 3, {"valuemapid": vmid}),
        ("noras.skill.age[{#SKILL}]", "Skill {#SKILL}: days learned", 3, {"units": " วัน"}),
        ("noras.skill.info[{#SKILL}]", "Skill {#SKILL}: card", 4, {})]:
    upsert(tok, "itemprototype", "itemid", {"discoveryids": [rule], "filter": {"key_": key}},
           dict(TRAP, name=name, value_type=vtype, history="365d", trends="365d" if vtype == 3 else "0",
                tags=ptags, **extra), {"hostid": hostid, "ruleid": rule, "key_": key})
upsert(tok, "triggerprototype", "triggerid",
       {"discoveryids": [rule], "filter": {"description": "Skill {#SKILL} ไม่ผ่านการรับรองจาก Typhoon"}},
       {"priority": 1, "expression": f"last(/{HOST}/noras.skill.status[{{#SKILL}}])=3",
        "comments": "Typhoon judged the skill not practical, current or reliable against the pages Hermes "
                    "read. It is re-learned on a later night; an admin can also update it now (Manage skills).",
        "tags": TAG}, {"description": "Skill {#SKILL} ไม่ผ่านการรับรองจาก Typhoon"})

script = {"name": "Manage skills (Admin)", "type": 6, "scope": 2, "menu_path": "NORAS", "new_window": 1,
          "groupid": gid, "url": "http://127.0.0.1:8000/skills",
          "description": "Skill cards; update one skill or a whole category, or delete a skill. "
                         "Needs a Zabbix Super admin password."}
sid = first(api("script.get", {"output": ["scriptid"], "filter": {"name": script["name"]}}, tok), "scriptid")
api("script.update", dict(script, scriptid=sid), tok) if sid else api("script.create", script, tok)


def w(wtype, name, x, y, width, height, fields):
    return {"type": wtype, "name": name, "x": x, "y": y, "width": width, "height": height, "view_mode": 0,
            "fields": fields}


def text_item(name, key, x, y, width, height):
    return w("plaintext", name, x, y, width, height,
             [{"type": 4, "name": "itemids.0", "value": items[key]},
              {"type": 0, "name": "show_lines", "value": 1}])


base = [
    text_item("กำลังเรียนอยู่", "noras.learning.current", 0, 0, 36, 2),
    text_item("สอบล่าสุด", "noras.learning.last_exam", 36, 0, 36, 2),
    text_item("รายการ skill (สถานะ | ชื่อ | อุปกรณ์ | Class | Layer | สร้าง)", "noras.skills.board", 0, 2, 72, 6),
    w("problems", "Skill ที่ไม่ผ่านการรับรอง", 0, 8, 36, 4, [{"type": 3, "name": "hostids.0", "value": hostid}]),
    w("url", "จัดการ skill (Admin)", 36, 8, 36, 4,
      [{"type": 1, "name": "url", "value": "http://127.0.0.1:8000/skills"}]),
]
navigator = w("itemnavigator", "Skills ตามหมวด (คลิกชื่อ → History เพื่อดูการ์ดเต็ม)", 0, 12, 72, 8,
              [{"type": 3, "name": "hostids.0", "value": hostid},
               {"type": 1, "name": "items.0", "value": "*status*"},
               {"type": 0, "name": "group_by.0.attribute", "value": 3},
               {"type": 1, "name": "group_by.0.tag_name", "value": "class"},
               {"type": 0, "name": "group_by.1.attribute", "value": 3},
               {"type": 1, "name": "group_by.1.tag_name", "value": "layer"}])
dash = {"name": DASHBOARD, "display_period": 60, "auto_start": 0, "private": 0,
        "pages": [{"widgets": base + [navigator]}]}
did = first(api("dashboard.get", {"output": ["dashboardid"], "filter": {"name": DASHBOARD}}, tok), "dashboardid")
try:
    api("dashboard.update", dict(dash, dashboardid=did), tok) if did else api("dashboard.create", dash, tok)
    note = "with the item navigator"
except RuntimeError as exc:   # older/newer widget field names: keep the dashboard without it
    dash["pages"] = [{"widgets": base}]
    api("dashboard.update", dict(dash, dashboardid=did), tok) if did else api("dashboard.create", dash, tok)
    note = f"without the item navigator ({str(exc)[:120]})"
print(f"{NAME}: items, discovery, trigger prototype, menu 'NORAS -> Manage skills (Admin)' and "
      f"dashboard '{DASHBOARD}' ready {note}")
