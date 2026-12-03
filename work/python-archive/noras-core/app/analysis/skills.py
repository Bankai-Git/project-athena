"""Skill catalogue: what Hermes learned, in schema learning and on the Zabbix skill board.

User decisions 2026-11-27:
* Every network skill is listed with its status (certified / waiting for the exam / not
  certified / learning now / update queued), its category (device, device class, OSI layers,
  kind of knowledge) and a full card: when it was created, by whom, who taught it (the sources),
  who certified it, where the topic came from, how many days it has been learned, when it will
  be updated, and the whole text.
* The board lives in Zabbix (the primary console): host "Hermes Skills" gets a low-level
  discovery list of skills and one set of items per skill (setup_skills_monitoring.py).
* Update (re-learn) and delete need a Zabbix Super admin password (app/api/skills_admin.py).

Everything here is plain code (no AI): the category comes from keyword rules on the skill text
and its topic.
"""

import logging
import re
from datetime import UTC, datetime, timedelta
from typing import Any
from urllib.parse import urlparse
from uuid import uuid4
from zoneinfo import ZoneInfo

from sqlalchemy import func, select
from sqlalchemy.dialects.postgresql import insert
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import (LearningExamModel, LearningTopicModel, SkillEventModel,
                                 SkillModel, SkillUpdateRequestModel)

logger = logging.getLogger(__name__)

BKK = ZoneInfo("Asia/Bangkok")
RELEARN_DAYS = 90                      # learning.RELEARN_AFTER: knowledge expires after 90 days
CREATOR = "Hermes (gpt-oss:20b, local)"
ZBX_HOST = "hermes-skills"

STATUS = {"certified": 1, "pending": 2, "failed": 3, "learning": 4, "queued": 5}
STATUS_TH = {1: "✅ รับรองแล้ว", 2: "⚠️ รอสอบ/รอรับรอง", 3: "❌ Typhoon ไม่รับรอง",
             4: "🔄 กำลังเรียน/อัปเดต", 5: "⏳ รออัปเดต (admin สั่ง)"}
ORIGIN_TH = {"seed": "N.O.R.A.S. (อุปกรณ์ในเอกสารโครงการ)",
             "inventory": "Zabbix (รุ่นอุปกรณ์ใน inventory)",
             "recurring": "Zabbix (ปัญหาที่เกิดซ้ำ)",
             "resolution": "Admin (ปัญหาที่ปิดพร้อมคำอธิบาย)",
             "admin": "Admin สั่งอัปเดต"}
TIER_A = ("cisco.com", "juniper.net", "arista.com", "arubanetworks.com", "hpe.com", "fortinet.com",
          "paloaltonetworks.com", "mikrotik.com", "ui.com", "zabbix.com", "netbox.dev",
          "netboxlabs.com", "ietf.org", "rfc-editor.org", "ieee.org", "iana.org")
TIER_B = ("community.cisco.com", "learningnetwork.cisco.com", "packetlife.net", "networklessons.com",
          "ipspace.net", "networkengineering.stackexchange.com", "github.com")

# --------------------------------------------------------------------------- classification
MODELS = [  # (regex, device name, device class)
    (r"ws-?c2960s?[-\w]*", None, "Switch L2 (Access)"),
    (r"ws-?c2960x?[-\w]*", None, "Switch L2 (Access)"),
    (r"ws-?c3560[-\w]*", None, "Switch L3 (Access/Distribution)"),
    (r"ws-?c3750[-\w]*", None, "Switch L3 (Distribution)"),
    (r"catalyst\s*9\d{3}[-\w]*", None, "Switch L3"),
    (r"isr\s*\d{4}|c(?:isco)?\s*29\d\d\b|isr4\d{3}", None, "Router"),
    (r"aironet\s*\d{4}|air-cap\w*", None, "Access Point"),
    (r"\basa\s*\d{4}|firepower", None, "Firewall"),
]
LAYERS = [
    ("L1", r"cable|tdr|sfp|transceiver|duplex|speed|crc|input error|optic|power inline|\bpoe\b|link-?flap"),
    ("L2", r"vlan|spanning|\bstp\b|\bmac\b|trunk|err-?disable|etherchannel|\bcdp\b|\blldp\b|port-security|broadcast storm"),
    ("L3", r"routing|ospf|eigrp|\bbgp\b|ip route|\bacl\b|access-list|\bnat\b|hsrp|\bsvi\b|wan"),
    ("L4", r"\btcp\b|\budp\b|port number"),
    ("L7/Mgmt", r"syslog|logging|snmp|\bntp\b|\bssh\b|netflow|config_i|\baaa\b"),
]
KINDS = [
    ("Troubleshooting", r"troubleshoot|flap|problem|error|fail|diagnos|symptom"),
    ("Configuration", r"configur|conf t|command to enable"),
    ("Monitoring", r"monitor|syslog|snmp|logging|netflow"),
    ("Security", r"security|acl|aaa|port-security|password"),
]


def classify(*texts: str) -> dict[str, str]:
    blob = " ".join(t for t in texts if t).lower()
    device, device_class = "ทั่วไป", "ทั่วไป"
    for pattern, name, cls in MODELS:
        m = re.search(pattern, blob)
        if m:
            device = name or ("Cisco " + m.group(0).upper().replace(" ", ""))
            device_class = cls
            break
    layers = [layer for layer, pat in LAYERS if re.search(pat, blob)]
    kinds = [kind for kind, pat in KINDS if re.search(pat, blob)]
    return {"device": device, "device_class": device_class,
            "layers": ", ".join(layers) or "-", "kind": kinds[0] if kinds else "ทั่วไป"}


def parse_skill(content: str) -> dict[str, Any]:
    desc = re.search(r"(?m)^description:\s*(.+)$", content or "")
    urls = sorted({u.rstrip(".,)") for u in re.findall(r"https?://[^\s,|)]+", content or "")})
    sources = []
    for u in urls:
        host = (urlparse(u).hostname or "").lower()
        tier = ("B" if any(host == d or host.endswith("." + d) for d in TIER_B)
                else "A" if any(host == d or host.endswith("." + d) for d in TIER_A) else "-")
        sources.append({"url": u, "domain": host, "tier": tier})
    confs = re.findall(r"conf:\s*(ต่ำ|กลาง|สูง)", content or "")
    return {"description": desc.group(1).strip() if desc else "", "sources": sources,
            "confidence": confs[-1] if confs else ""}


def _ts(value: str | None) -> datetime | None:
    try:
        return datetime.fromisoformat(str(value)) if value else None
    except ValueError:
        return None


# --------------------------------------------------------------------------- sync
def _topic_for(session: Session, at: datetime) -> LearningTopicModel | None:
    """The learning topic whose run produced a save at `at` (Hermes may finish after Core
    stopped waiting, so allow two hours after completion)."""
    rows = session.scalars(select(LearningTopicModel).where(
        LearningTopicModel.requested_at <= at,
        LearningTopicModel.requested_at > at - timedelta(hours=6))
        .order_by(LearningTopicModel.requested_at.desc())).all()
    for row in rows:
        if row.completed_at is None or at <= row.completed_at + timedelta(hours=2):
            return row
    return rows[0] if rows else None


def _certification(session: Session, name: str) -> tuple[str, str, datetime | None, str]:
    """(status, reason, when, examiner) from the newest exam that judged this skill."""
    exams = session.scalars(select(LearningExamModel).where(LearningExamModel.certificate.is_not(None))
                            .order_by(LearningExamModel.started_at.desc()).limit(30)).all()
    for exam in exams:
        cert = exam.certificate or {}
        for entry in (cert.get("skill_checks") or cert.get("skills") or []):
            if isinstance(entry, dict) and entry.get("name") == name:
                ok = entry.get("certified") is True or all(entry.get(k) is True for k in
                                                           ("practical", "current", "reliable"))
                return ("certified" if ok else "failed", str(entry.get("reason_th", ""))[:300],
                        exam.finished_at or exam.started_at, str(cert.get("examiner", "")))
    return "pending", "", None, ""


def sync(engine: Engine, catalog: dict, now: datetime | None = None) -> int:
    """Fill schema learning from hermes-tools' skill_catalog. Returns the number of live skills."""
    now = now or datetime.now(UTC)
    files = catalog.get("skills") or {}
    events = [e for e in catalog.get("events") or [] if e.get("name")]
    with Session(engine) as session, session.begin():
        for name, info in files.items():
            content = info.get("content", "")
            mine = sorted((e for e in events if e["name"] == name), key=lambda e: e.get("at") or "")
            creates = [e for e in mine if e.get("action") == "create"]
            created_at = _ts(creates[-1]["at"]) if creates else _ts(info.get("modified"))
            patches = [e for e in mine if e.get("action") == "patch" and
                       (_ts(e["at"]) or now) > (created_at or now - timedelta(days=9999))]
            updated_at = _ts(patches[-1]["at"]) if patches else created_at
            topic = _topic_for(session, created_at) if created_at else None
            req = session.scalars(select(SkillUpdateRequestModel).where(
                SkillUpdateRequestModel.skill == name).order_by(
                SkillUpdateRequestModel.requested_at.desc()).limit(1)).first()
            meta = parse_skill(content)
            cat = classify(name, meta["description"], topic.topic if topic else "", content[:3000])
            cert, reason, cert_at, examiner = _certification(session, name)
            if cert_at and updated_at and cert_at < updated_at:
                cert, reason = "pending", "แก้ไขหลังสอบครั้งล่าสุด รอสอบใหม่"
            origin = topic.origin if topic else ""
            row = session.get(SkillModel, name) or SkillModel(name=name)
            row.description, row.content = meta["description"], content
            row.device, row.device_class, row.layers, row.kind = (cat["device"], cat["device_class"],
                                                                  cat["layers"], cat["kind"])
            row.sources, row.confidence = meta["sources"], meta["confidence"]
            row.created_at, row.updated_at = created_at, updated_at
            row.created_by = CREATOR
            row.session_kind = (creates[-1].get("session_kind") if creates else "") or ""
            row.topic = topic.topic if topic else ""
            row.topic_origin = origin
            row.topic_by = (req.requested_by if origin == "admin" and req else ORIGIN_TH.get(origin, origin))
            row.patch_count = len(patches)
            row.cert_status, row.cert_reason, row.cert_at, row.certifier = cert, reason, cert_at, examiner
            row.next_update = (updated_at or now) + timedelta(days=RELEARN_DAYS)
            row.deleted_at, row.deleted_by = None, None
            row.synced_at = now
            session.add(row)
            for e in mine:
                at = _ts(e.get("at"))
                if at:
                    session.execute(insert(SkillEventModel).values(
                        event_id=uuid4(), skill=name, at=at, event=e.get("action") or "save",
                        actor=CREATOR, detail={"sources": e.get("sources", []),
                                               "session_kind": e.get("session_kind")})
                        .on_conflict_do_nothing(constraint="uq_skill_events"))
            if cert_at:
                session.execute(insert(SkillEventModel).values(
                    event_id=uuid4(), skill=name, at=cert_at, event=f"exam:{cert}",
                    actor=examiner, detail={"reason": reason}).on_conflict_do_nothing(
                    constraint="uq_skill_events"))
        # skills whose files are gone (deleted outside the admin page) are marked, not dropped
        for row in session.scalars(select(SkillModel).where(SkillModel.deleted_at.is_(None))).all():
            if row.name not in files:
                row.deleted_at, row.deleted_by = now, row.deleted_by or "(file removed)"
        # update requests follow their learning topic
        for req in session.scalars(select(SkillUpdateRequestModel).where(
                SkillUpdateRequestModel.status.in_(("queued", "scheduled", "learning")))).all():
            if req.topic_id:
                t = session.get(LearningTopicModel, req.topic_id)
                if t and t.status in ("completed", "failed"):
                    req.status = "done" if t.status == "completed" else "failed"
                elif t and t.status == "learning":
                    req.status = "learning"
    return len(files)


# --------------------------------------------------------------------------- the board
def _fmt(dt: datetime | None, with_time: bool = True) -> str:
    if not dt:
        return "-"
    return dt.astimezone(BKK).strftime("%d/%m/%Y %H:%M" if with_time else "%d/%m/%Y")


def status_code(row: SkillModel, request_status: str | None) -> int:
    if request_status == "learning":
        return STATUS["learning"]
    if request_status in ("queued", "scheduled"):
        return STATUS["queued"]
    return STATUS.get(row.cert_status, STATUS["pending"])


def card(row: SkillModel, code: int, request: SkillUpdateRequestModel | None, now: datetime) -> str:
    days = (now - row.created_at).days if row.created_at else 0
    sources = "\n".join(f"  - {s['domain']} (tier {s['tier']}): {s['url']}" for s in row.sources) or "  -"
    nxt = (f"รออัปเดตตามที่ {request.requested_by} สั่งเมื่อ {_fmt(request.requested_at)}"
           if request and request.status in ("queued", "scheduled", "learning")
           else f"{_fmt(row.next_update, False)} (ทบทวนทุก {RELEARN_DAYS} วัน)")
    cert = STATUS_TH[code]
    if row.cert_at:
        cert += f" — สอบเมื่อ {_fmt(row.cert_at)}"
    if row.cert_reason:
        cert += f": {row.cert_reason}"
    return (
        f"📘 {row.name}\n{row.description}\n\n"
        f"สถานะ: {cert}\n"
        f"หมวดหมู่: อุปกรณ์ {row.device} | Class: {row.device_class} | Layer: {row.layers} | "
        f"ประเภท: {row.kind}\n"
        f"สร้างเมื่อ: {_fmt(row.created_at)} (เรียนมาแล้ว {days} วัน) | แก้ล่าสุด: {_fmt(row.updated_at)} "
        f"(patch {row.patch_count} ครั้ง)\n"
        f"ผู้สร้าง: {row.created_by}" + (f" ในรอบเรียน {row.session_kind}" if row.session_kind else "") + "\n"
        f"ผู้สอน (แหล่งที่เรียนมา):\n{sources}\n"
        f"ผู้ตรวจรับรอง: Typhoon ({row.certifier or 'ยังไม่ได้สอบ'})\n"
        f"หัวข้อมาจาก: {row.topic_by or '-'}" + (f" — \"{row.topic}\"" if row.topic else "") + "\n"
        f"ความมั่นใจ: {row.confidence or '-'}\n"
        f"อัปเดตครั้งถัดไป: {nxt}\n"
        f"\n----- เนื้อหาเต็ม -----\n{row.content}")[:60000]


def zabbix_values(engine: Engine, now: datetime | None = None) -> tuple[list[dict], list[tuple[str, str]]]:
    """(LLD rows, [(key, value)]) for host hermes-skills."""
    now = now or datetime.now(UTC)
    lld, values, board = [], [], []
    with Session(engine) as session:
        rows = session.scalars(select(SkillModel).where(SkillModel.deleted_at.is_(None))
                               .order_by(SkillModel.device_class, SkillModel.name)).all()
        for row in rows:
            req = session.scalars(select(SkillUpdateRequestModel).where(
                SkillUpdateRequestModel.skill == row.name).order_by(
                SkillUpdateRequestModel.requested_at.desc()).limit(1)).first()
            code = status_code(row, req.status if req else None)
            lld.append({"{#SKILL}": row.name, "{#DEVICE}": row.device, "{#DEVCLASS}": row.device_class,
                        "{#LAYER}": row.layers, "{#KIND}": row.kind})
            values += [(f"noras.skill.status[{row.name}]", str(code)),
                       (f"noras.skill.age[{row.name}]",
                        str((now - row.created_at).days if row.created_at else 0)),
                       (f"noras.skill.info[{row.name}]", card(row, code, req, now))]
            board.append(f"{STATUS_TH[code][:2]} {row.name} | {row.device} | {row.device_class} | "
                         f"{row.layers} | สร้าง {_fmt(row.created_at, False)}")
        learning = session.scalars(select(LearningTopicModel).where(
            LearningTopicModel.status == "learning").order_by(LearningTopicModel.requested_at.desc())).first()
        current = (f"🔄 กำลังเรียน: {learning.topic} (เริ่ม {_fmt(learning.requested_at)}, "
                   f"หัวข้อจาก {ORIGIN_TH.get(learning.origin, learning.origin)})" if learning
                   else "ไม่ได้เรียนอยู่ (รอบปกติ 01:00–05:00)")
        exam = session.scalars(select(LearningExamModel).order_by(
            LearningExamModel.started_at.desc()).limit(1)).first()
        last_exam = "-"
        if exam:
            cert = exam.certificate or {}
            last_exam = (f"{_fmt(exam.finished_at or exam.started_at)}: {exam.status}, "
                         f"คะแนน {cert.get('score', f'{exam.correct}/{exam.questions}')}, "
                         f"รับรอง {len(cert.get('certified_skills') or [])}/{cert.get('min_skills', 3)} skill, "
                         f"{'ผ่าน' if exam.certified else 'ไม่ผ่าน'}")
        queued = session.scalar(select(func.count()).select_from(SkillUpdateRequestModel).where(
            SkillUpdateRequestModel.status == "queued"))
    values += [("noras.skills.total", str(len(rows))),
               ("noras.skills.certified", str(sum(1 for r in rows if r.cert_status == "certified"))),
               ("noras.skills.queued", str(queued or 0)),
               ("noras.learning.current", current),
               ("noras.learning.last_exam", last_exam),
               ("noras.skills.board", "\n".join(board) or "ยังไม่มี skill")]
    return lld, values


def push(engine: Engine, server: str, port: int, now: datetime | None = None) -> str:
    import json

    from app.integrations.zabbix_sender import send_many
    lld, values = zabbix_values(engine, now)
    info = send_many(server, port, [(ZBX_HOST, "noras.skills.discovery", json.dumps(lld, ensure_ascii=False))])
    info += " | " + send_many(server, port, [(ZBX_HOST, k, v) for k, v in values])
    return info
