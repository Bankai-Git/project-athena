"""Skill admin page (user decision 2026-11-27): list, update (re-learn) and delete skills.

GET  /skills          every skill as a card (same data as the Zabbix skill board), grouped by class
POST /skills/action   update one skill / update every skill of a category / delete one skill

Every action needs a Zabbix **Super admin** user name and password. Core checks them with the
Zabbix API (user.login + user.checkAuthentication, then logs out) and never stores them. The
password is the authorization; who acted is recorded in learning.skill_events.

* Update = the skill goes first in the learning queue (an "admin" topic that patches it). It is
  learned in the next session (01:00-05:00), or at once if "start now" is ticked: that opens a
  2-hour make-up session approved by this admin (same rule as the Discord make-up button).
* Delete = hermes-tools moves the skill and its memory entries to the trash (recoverable in
  ~/.hermes/noras/skill-trash); the catalogue keeps the record with who deleted it.
"""

import html
import json
import logging
import os
import threading
import urllib.parse
import urllib.request
from datetime import UTC, datetime, timedelta
from uuid import uuid4

from fastapi import APIRouter, Request
from fastapi.responses import HTMLResponse
from sqlalchemy import select
from sqlalchemy.orm import Session

from app.analysis import skills as catalog
from app.database.models import (LearningMakeupWindowModel, SkillEventModel, SkillModel,
                                 SkillUpdateRequestModel)

logger = logging.getLogger(__name__)
router = APIRouter()
SUPER_ADMIN = 3
MAKEUP_HOURS = 2
CATEGORY_FIELDS = {"device_class": "Class", "device": "อุปกรณ์", "layers": "Layer", "kind": "ประเภท"}


def _zabbix(method: str, params: dict, token: str | None = None) -> object:
    url = os.getenv("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php")
    req = urllib.request.Request(url, json.dumps({"jsonrpc": "2.0", "method": method, "params": params,
                                                  "id": 1}).encode(), {"Content-Type": "application/json-rpc"})
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req, timeout=15) as r:
        body = json.load(r)
    if "error" in body:
        raise PermissionError(str(body["error"].get("data", "")))
    return body["result"]


def verify_super_admin(username: str, password: str) -> str:
    """The Zabbix user name if these are a Super admin's credentials; raises otherwise."""
    if not username or not password:
        raise PermissionError("ต้องใส่ชื่อผู้ใช้และรหัสผ่าน Zabbix Admin")
    token = _zabbix("user.login", {"username": username, "password": password})
    try:
        me = _zabbix("user.checkAuthentication", {"token": token})
        if int(me.get("type", 0)) != SUPER_ADMIN:
            raise PermissionError("ผู้ใช้นี้ไม่ใช่ Zabbix Super admin")
        return str(me.get("username") or username)
    finally:
        try:
            _zabbix("user.logout", {}, token)
        except Exception:
            pass


def _delete_in_hermes(name: str, by: str) -> dict:
    base = os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650")
    req = urllib.request.Request(base + "/admin/delete_skill", json.dumps({"name": name, "by": by}).encode(),
                                 {"Authorization": f"Bearer {os.getenv('HERMES_TOOLS_TOKEN', '')}",
                                  "X-Admin-Token": os.getenv("HERMES_TOOLS_ADMIN_TOKEN", ""),
                                  "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def refresh_soon(app) -> None:
    """Re-sync the catalogue and Zabbix right after an action (background)."""
    job = getattr(app.state, "skills_refresh", None)
    if job is not None:
        threading.Thread(target=job, daemon=True).start()


def request_update(engine, names: list[str], by: str, start_now: bool, now: datetime) -> int:
    queued = 0
    with Session(engine) as session, session.begin():
        for name in names:
            busy = session.scalars(select(SkillUpdateRequestModel).where(
                SkillUpdateRequestModel.skill == name,
                SkillUpdateRequestModel.status.in_(("queued", "learning")))).first()
            if busy:
                continue
            session.add(SkillUpdateRequestModel(request_id=uuid4(), skill=name, requested_by=by,
                                                requested_at=now, status="queued"))
            session.add(SkillEventModel(event_id=uuid4(), skill=name, at=now, event="update_requested",
                                        actor=by, detail={"start_now": start_now}))
            queued += 1
        if queued and start_now:
            active = session.scalars(select(LearningMakeupWindowModel).where(
                LearningMakeupWindowModel.start_at <= now, LearningMakeupWindowModel.end_at > now)).first()
            if not active:
                session.add(LearningMakeupWindowModel(makeup_id=uuid4(), for_session=None, start_at=now,
                                                      end_at=now + timedelta(hours=MAKEUP_HOURS),
                                                      approved_by=f"{by} (skills page)"))
    return queued


def delete_skill(engine, name: str, by: str, now: datetime) -> dict:
    result = _delete_in_hermes(name, by)
    with Session(engine) as session, session.begin():
        row = session.get(SkillModel, name)
        if row is not None:
            row.deleted_at, row.deleted_by = now, by
        session.add(SkillEventModel(event_id=uuid4(), skill=name, at=now, event="deleted", actor=by,
                                    detail={"trash": result.get("trash"),
                                            "memory_entries_removed": result.get("memory_entries_removed")}))
    return result


# ------------------------------------------------------------------------------------ pages
CSS = """
:root{--bg:#f6f7f9;--card:#fff;--fg:#1d2330;--mut:#5b6475;--bd:#d9dee7;--acc:#d6312b}
@media (prefers-color-scheme:dark){:root{--bg:#14171c;--card:#1d2128;--fg:#e6e9ef;--mut:#9aa3b2;--bd:#323946}}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,sans-serif}
main{max-width:1100px;margin:0 auto;padding:16px}
h1{font-size:22px}h2{font-size:17px;margin-top:28px;border-bottom:1px solid var(--bd)}
.card{background:var(--card);border:1px solid var(--bd);border-radius:8px;padding:12px;margin:10px 0}
.card pre{white-space:pre-wrap;font:13px/1.45 ui-monospace,monospace;margin:0}
details summary{cursor:pointer;font-weight:600}
form{background:var(--card);border:1px solid var(--bd);border-radius:8px;padding:12px;display:grid;gap:8px}
label{display:grid;gap:2px}input,select{font:inherit;padding:6px;border:1px solid var(--bd);border-radius:6px;
background:var(--bg);color:var(--fg)}button{font:inherit;padding:8px;border-radius:6px;border:0;
background:var(--acc);color:#fff;cursor:pointer}.mut{color:var(--mut)}.msg{padding:10px;border-radius:6px;
border:1px solid var(--bd);background:var(--card)}
"""


def _page(body: str) -> HTMLResponse:
    return HTMLResponse(f"<!doctype html><html lang=th><head><meta charset=utf-8>"
                        f"<meta name=viewport content='width=device-width,initial-scale=1'>"
                        f"<title>N.O.R.A.S. Skills</title><style>{CSS}</style></head><body><main>{body}"
                        f"</main></body></html>", headers={"Cache-Control": "no-store"})


@router.get("/skills", response_class=HTMLResponse, tags=["skills"], summary="Skill catalogue and admin actions")
def skills_page(request: Request, msg: str = "") -> HTMLResponse:
    engine = request.app.state.database_engine
    now = datetime.now(UTC)
    with Session(engine) as session:
        rows = session.scalars(select(SkillModel).where(SkillModel.deleted_at.is_(None))
                               .order_by(SkillModel.device_class, SkillModel.name)).all()
        reqs = {r.skill: r for r in session.scalars(select(SkillUpdateRequestModel).order_by(
            SkillUpdateRequestModel.requested_at)).all()}
        deleted = session.scalars(select(SkillModel).where(SkillModel.deleted_at.is_not(None))
                                  .order_by(SkillModel.deleted_at.desc()).limit(10)).all()
    e = html.escape
    names = "".join(f"<option value='{e(r.name)}'>{e(r.name)}</option>" for r in rows)
    cats = ""
    for field, label in CATEGORY_FIELDS.items():
        for value in sorted({getattr(r, field) for r in rows}):
            cats += f"<option value='{field}={e(value)}'>{e(label)}: {e(value)}</option>"
    out = [f"<h1>📘 N.O.R.A.S. Skills</h1><p class=mut>{len(rows)} skill · ข้อมูลชุดเดียวกับ "
           f"Zabbix host “Hermes Skills” · อัปเดตทุก 5 นาที</p>"]
    if msg:
        out.append(f"<p class=msg>{e(msg)}</p>")
    out.append(f"""<form method=post action=/skills/action>
<b>จัดการ skill (ต้องใช้รหัส Zabbix Super admin)</b>
<label>การทำงาน<select name=op required>
<option value=update>อัปเดต skill เดียว</option><option value=update_category>อัปเดตทั้งหมวด</option>
<option value=delete>ลบ skill เดียว (ย้ายไปถังขยะ กู้คืนได้)</option></select></label>
<label>Skill (สำหรับงาน skill เดียว)<select name=skill><option value=''>-</option>{names}</select></label>
<label>หมวด (สำหรับอัปเดตทั้งหมวด)<select name=category><option value=''>-</option>{cats}</select></label>
<label><span><input type=checkbox name=start_now value=1> เริ่มเรียนทันที (เปิดรอบชดเชย {MAKEUP_HOURS} ชม.)
ถ้าไม่ติ๊ก จะเรียนในรอบ 01:00–05:00</span></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>""")
    group = None
    for r in rows:
        if r.device_class != group:
            group = r.device_class
            out.append(f"<h2>{e(group)}</h2>")
        req = reqs.get(r.name)
        code = catalog.status_code(r, req.status if req else None)
        out.append(f"<div class=card id='{e(r.name)}'><details><summary>{e(catalog.STATUS_TH[code])} · "
                   f"{e(r.name)} <span class=mut>· {e(r.device)} · {e(r.layers)} · {e(r.kind)}</span>"
                   f"</summary><pre>{e(catalog.card(r, code, req, now))}</pre></details></div>")
    if deleted:
        out.append("<h2>ลบล่าสุด</h2>" + "".join(
            f"<div class=card>🗑 {e(d.name)} <span class=mut>· ลบโดย {e(d.deleted_by or '-')} เมื่อ "
            f"{e(catalog._fmt(d.deleted_at))}</span></div>" for d in deleted))
    return _page("".join(out))


@router.post("/skills/action", response_class=HTMLResponse, tags=["skills"], summary="Update or delete skills")
async def skills_action(request: Request) -> HTMLResponse:
    form = {k: v[0] for k, v in urllib.parse.parse_qs((await request.body()).decode("utf-8", "replace"),
                                                        keep_blank_values=True).items()}
    engine = request.app.state.database_engine
    now = datetime.now(UTC)
    op, skill, category = form.get("op", ""), form.get("skill", ""), form.get("category", "")
    try:
        user = verify_super_admin(form.get("username", ""), form.get("password", ""))
    except PermissionError as exc:
        logger.warning("Skills page: admin check failed (%s)", exc)
        return skills_page(request, msg=f"❌ ไม่อนุญาต: {exc or 'ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง'}")
    except Exception:
        return skills_page(request, msg="❌ ตรวจรหัสกับ Zabbix ไม่ได้ (Zabbix ไม่ตอบ)")
    with Session(engine) as session:
        live = {r.name: r for r in session.scalars(select(SkillModel).where(SkillModel.deleted_at.is_(None))).all()}
    if op in ("update", "delete") and skill not in live:
        return skills_page(request, msg="❌ เลือก skill ก่อน")
    if op == "update":
        n = request_update(engine, [skill], user, form.get("start_now") == "1", now)
        msg = f"✅ {user}: สั่งอัปเดต {skill} แล้ว" if n else f"ℹ️ {skill} อยู่ในคิวอัปเดตอยู่แล้ว"
    elif op == "update_category":
        field, _, value = category.partition("=")
        if field not in CATEGORY_FIELDS:
            return skills_page(request, msg="❌ เลือกหมวดก่อน")
        names = [n for n, r in live.items() if getattr(r, field) == value]
        n = request_update(engine, names, user, form.get("start_now") == "1", now)
        msg = f"✅ {user}: สั่งอัปเดต {n}/{len(names)} skill ในหมวด {CATEGORY_FIELDS[field]}: {value}"
    elif op == "delete":
        try:
            result = delete_skill(engine, skill, user, now)
        except Exception as exc:
            logger.warning("Skill delete failed", exc_info=True)
            return skills_page(request, msg=f"❌ ลบไม่สำเร็จ: {exc.__class__.__name__}")
        msg = (f"🗑 {user}: ลบ {skill} แล้ว (ย้ายไปถังขยะ, memory {result.get('memory_entries_removed', 0)} "
               f"รายการ) กู้คืนได้จาก {result.get('trash')}")
    else:
        return skills_page(request, msg="❌ ไม่รู้จักการทำงานนี้")
    if form.get("start_now") == "1" and op != "delete":
        msg += f" — เปิดรอบชดเชย {MAKEUP_HOURS} ชม. เริ่มเรียนทันที"
    logger.info("Skills page: %s", msg)
    refresh_soon(request.app)
    return skills_page(request, msg=msg)
