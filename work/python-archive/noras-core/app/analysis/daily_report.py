"""Morning summary of the previous 24 hours, sent to the administrator on Discord.

User decision 2026-11-25:
* The report is written **by code**. No AI writes it, and nothing goes to the external AI.
* It is sent **every day**, also when nothing happened. A morning without this message
  means Core or the system is down.
* (The LINE push quota line was removed on 2026-11-25; the admin channel is Discord now.)
* It is **stored** in table `daily_reports`.
* If Discord cannot be reached (2026-11-26: the campus network's login expired at night
  and its portal intercepted HTTPS), the stored report is retried every RETRY_MINUTES
  until noon, instead of giving up after 3 tries one minute apart.

The report covers alerts, administrator fixes, Zabbix configuration changes, AI analyses,
last night's learning and exam, security signals and current health.
"""

import json
import logging
from collections import Counter
from datetime import UTC, date, datetime, time as dtime, timedelta
from typing import Any
from zoneinfo import ZoneInfo

from sqlalchemy import text
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import DailyReportModel

logger = logging.getLogger(__name__)
RETRY_MINUTES = 5

SERVICE_USERS = ("noras-core", "noras-webhook", "noras-discord", "noras-teams", "noras-line", "noras-grafana")
SEVERITY_TH = ["ระบุไม่ได้", "การแจ้งเตือนข้อมูล", "คำเตือน", "ปานกลาง", "สูง", "ร้ายแรงมาก"]
TOP = 5


def _rows(session: Session, sql: str, **params) -> list[dict]:
    try:
        return [dict(r._mapping) for r in session.execute(text(sql), params)]
    except Exception:
        session.rollback()
        logger.warning("Daily report query failed: %s", sql[:80], exc_info=True)
        return []


def collect(engine: Engine, start: datetime, end: datetime) -> dict[str, Any]:
    p = {"s": start, "e": end}
    with Session(engine) as session:
        problems = _rows(session, """
            SELECT payload->>'name' AS name, coalesce(payload->'host'->>'visible_name','') AS host,
                   (payload->>'severity_level')::int AS sev
            FROM events WHERE source = 'zabbix' AND event_type = 'zabbix.problem'
              AND received_at >= :s AND received_at < :e""", **p)
        recoveries = _rows(session, """
            SELECT payload->>'name' AS name, coalesce(payload->'host'->>'visible_name','') AS host,
                   extract(epoch FROM occurred_at - (payload->>'problem_started_at')::timestamptz) AS secs
            FROM events WHERE source = 'zabbix' AND event_type = 'zabbix.recovery'
              AND received_at >= :s AND received_at < :e""", **p)
        open_now = _rows(session, """
            SELECT technical_name, name, severity, started_at FROM noras_zabbix.problems_open
            ORDER BY severity DESC, started_at""")
        fixes = _rows(session, """
            SELECT u.at, u.username, u.message, u.closed, t.name
            FROM noras_zabbix.problem_updates u
            LEFT JOIN noras_zabbix.trigger_events t ON t.eventid = u.eventid
            WHERE u.at >= :s AND u.at < :e AND u.username <> ALL(:svc)
            ORDER BY u.at""", svc=list(SERVICE_USERS), **p)
        audit = _rows(session, """
            SELECT username, action, resource, resourcename FROM noras_zabbix.audit_recent
            WHERE at >= :s AND at < :e""", **p)
        analyses = _rows(session, """
            SELECT status, coalesce(model,'') AS model,
                   extract(epoch FROM completed_at - requested_at) AS secs
            FROM alert_analyses WHERE requested_at >= :s AND requested_at < :e""", **p)
        exam = _rows(session, """
            SELECT status, questions, correct, certified, details->'skills' AS skills,
                   details->'studied' AS studied, report IS NOT NULL AS has_report
            FROM learning_exams WHERE started_at >= :s ORDER BY started_at DESC LIMIT 1""", **p)

    changes = [a for a in audit if a["action"] not in ("login", "logout", "failed_login", "push")]
    completed = [a for a in analyses if a["status"] == "completed"]
    return {
        "problems": len(problems),
        "by_severity": dict(Counter(int(x["sev"] or 0) for x in problems)),
        "top_hosts": Counter(x["host"] for x in problems).most_common(TOP),
        "resolved": len(recoveries),
        "avg_resolve_min": round(sum(float(r["secs"] or 0) for r in recoveries) / len(recoveries) / 60)
        if recoveries else None,
        "open_now": [{"host": o["technical_name"], "name": o["name"], "severity": o["severity"]}
                     for o in open_now],
        "fixes": [{"user": f["username"], "problem": f["name"] or "", "message": (f["message"] or "")[:150],
                   "closed": f["closed"]} for f in fixes],
        "changes": len(changes),
        "changes_by": Counter(f"{c['username']}: {c['action']} {c['resource']}" for c in changes).most_common(TOP),
        "changed_names": [n for n, _ in Counter(c["resourcename"] for c in changes
                                                if c["resourcename"]).most_common(TOP)],
        "failed_logins": sum(1 for a in audit if a["action"] == "failed_login"),
        "logins": Counter(a["username"] for a in audit if a["action"] == "login").most_common(TOP),
        "analyses": len(analyses),
        "analyses_completed": len(completed),
        "analyses_failed": sum(1 for a in analyses if a["status"] == "failed"),
        "analyses_skipped": sum(1 for a in analyses if a["status"] == "skipped"),
        "analyses_external": sum(1 for a in completed if " review" in a["model"]),
        "analyses_fallback": sum(1 for a in completed if "fallback" in a["model"]),
        "analysis_avg_min": round(sum(float(a["secs"] or 0) for a in completed) / len(completed) / 60, 1)
        if completed else None,
        "exam": exam[0] if exam else None,
    }


def build(day: date, data: dict[str, Any], extra: dict[str, Any]) -> str:
    lines = [f"🌅 N.O.R.A.S. สรุปประจำวัน {day.isoformat()} (24 ชม.ที่ผ่านมา)"]
    quiet = (not data["problems"] and not data["open_now"] and not data["changes"]
             and not data["fixes"] and not data["failed_logins"])
    if quiet:
        lines.append("✅ เมื่อวานปกติ ไม่มีปัญหา ไม่มีการเปลี่ยนแปลง")

    lines.append(f"\n🚨 Alert: เกิดใหม่ {data['problems']} · หายแล้ว {data['resolved']}"
                 + (f" (เฉลี่ย {data['avg_resolve_min']} นาที)" if data["avg_resolve_min"] is not None else ""))
    if data["by_severity"]:
        lines.append("ตามระดับ: " + ", ".join(f"{SEVERITY_TH[s]} {n}"
                                              for s, n in sorted(data["by_severity"].items(), reverse=True)))
    if data["top_hosts"]:
        lines.append("host ที่มีปัญหาบ่อย: " + ", ".join(f"{h} ({n})" for h, n in data["top_hosts"]))
    if data["open_now"]:
        lines.append(f"⏳ ยังค้างอยู่ {len(data['open_now'])}:")
        lines += [f"• [{SEVERITY_TH[int(o['severity'])]}] {o['host']}: {o['name'][:80]}"
                  for o in data["open_now"][:TOP]]

    lines.append(f"\n🛠 การแก้ไขของ Admin: {len(data['fixes'])}")
    lines += [f"• {f['user']}{' (ปิดปัญหา)' if f['closed'] else ''}: {f['problem'][:60]} — {f['message'][:80]}"
              for f in data["fixes"][:TOP]]

    lines.append(f"\n🔧 การเปลี่ยนแปลงใน Zabbix: {data['changes']}")
    lines += [f"• {who} ×{n}" for who, n in data["changes_by"]]
    if data["changed_names"]:
        lines.append("ที่เปลี่ยน: " + ", ".join(n[:40] for n in data["changed_names"]))

    lines.append(f"\n🤖 AI วิเคราะห์ {data['analyses']} ครั้ง: สำเร็จ {data['analyses_completed']}"
                 f" (Typhoon {data['analyses_external']} · ในเครื่อง {data['analyses_fallback']})"
                 f" · ล้มเหลว {data['analyses_failed']}"
                 + (f" · ข้าม {data['analyses_skipped']} (หายเองก่อนวิเคราะห์)"
                    if data.get("analyses_skipped") else "")
                 + (f" · เฉลี่ย {data['analysis_avg_min']} นาที" if data["analysis_avg_min"] is not None else ""))

    exam = data.get("exam")
    if exam:
        skills = exam.get("skills") or []
        if exam["status"] == "completed":
            lines.append(f"\n📘 เรียนรู้เมื่อคืน: skill {len(skills)} ({', '.join(skills[:3])}) · "
                         f"สอบ {exam['correct']}/{exam['questions']} · "
                         + ("✅ Typhoon รับรอง" if exam["certified"] else "❌ ไม่ผ่านการรับรอง"))
        else:
            lines.append(f"\n📘 เรียนรู้เมื่อคืน: {exam['status']} (ไม่ได้ skill ใหม่)"
                         if exam["status"] == "no_learning" else f"\n📘 เรียนรู้เมื่อคืน: {exam['status']}")
    else:
        lines.append("\n📘 เรียนรู้เมื่อคืน: ไม่มีการเรียนหรือสอบ")

    lines.append(f"\n🔐 ความปลอดภัย: login Zabbix ไม่สำเร็จ {data['failed_logins']} ครั้ง"
                 + (f" · guard ปฏิเสธการบันทึกความรู้ {extra['guard_blocked']} ครั้ง"
                    if extra.get("guard_blocked") is not None else ""))
    if data["logins"]:
        lines.append("เข้าระบบ Zabbix: " + ", ".join(f"{u} ({n})" for u, n in data["logins"]))

    health = "✅ ทุกบริการปกติ" if not data["open_now"] else f"⚠️ มีปัญหาค้าง {len(data['open_now'])} รายการ"
    typhoon = extra.get("typhoon")
    lines.append(f"\n💚 สุขภาพระบบ: {health}"
                 + (f" · Typhoon {'✅ ตอบได้' if typhoon else '❌ ติดต่อไม่ได้'}" if typhoon is not None else ""))

    return "\n".join(lines)[:20000]  # Discord splits long text into embeds/messages


class DailyReporter:
    def __init__(self, engine: Engine, notifier: Any, *, tools: Any = None,
                 external: Any = None, at: str = "05:30", tz: str = "Asia/Bangkok") -> None:
        self._engine, self._notifier = engine, notifier
        self._tools, self._external = tools, external
        self._at = dtime(*(int(x) for x in at.split(":")))
        self._tz = ZoneInfo(tz)
        self._next_try: datetime | None = None

    def due(self, now: datetime) -> date | None:
        local = now.astimezone(self._tz)
        if local.time() < self._at or local.hour >= 12:
            return None
        with Session(self._engine) as session:
            row = session.get(DailyReportModel, local.date())
            if row is None:
                return local.date()
            if row.sent_at is None:  # retried until noon (see RETRY_MINUTES)
                return local.date()
        return None

    def run(self, now: datetime | None = None) -> bool:
        now = now or datetime.now(UTC)
        if self._next_try is not None and now < self._next_try:
            return False
        day = self.due(now)
        if day is None:
            return False
        with Session(self._engine) as session:
            row = session.get(DailyReportModel, day)
            report = row.report if row else None
        if report is None:
            end = now
            start = end - timedelta(hours=24)
            data = collect(self._engine, start, end)
            extra: dict[str, Any] = {}
            if self._tools is not None:
                try:
                    extra["guard_blocked"] = json.loads(self._tools.call(
                        "learning_record", {"since": start.isoformat()})).get("blocked")
                except Exception:
                    extra["guard_blocked"] = None
            if self._external is not None:
                try:  # one tiny request: is the external AI reachable?
                    self._external.chat([{"role": "user", "content": "ping"}], max_tokens=5)
                    extra["typhoon"] = True
                except Exception:
                    extra["typhoon"] = False
            report = build(day, data, extra)
            with Session(self._engine) as session, session.begin():
                session.add(DailyReportModel(report_date=day, period_from=start, period_to=end,
                                             data=json.loads(json.dumps({**data, "extra": extra},
                                                                        default=str)),
                                             report=report, attempts=0))
        error = None
        try:
            self._notifier.send(report)
        except Exception as exc:
            error = f"{exc.__class__.__name__}: {exc}"[:300]
            logger.warning("Daily report %s not sent: %s", day, error)
        with Session(self._engine) as session, session.begin():
            row = session.get(DailyReportModel, day)
            row.attempts += 1
            row.error = error
            if error is None:
                row.sent_at = datetime.now(UTC)
        self._next_try = None if error is None else now + timedelta(minutes=RETRY_MINUTES)
        return error is None
