"""Learning sessions that survive Internet loss (user decisions 2026-11-26).

A learning SESSION is the regular night window (01:00-05:00 Asia/Bangkok) or a make-up window
the administrator approved on Discord. Everything below is plain code, no AI.

1. Before each topic Core checks the Internet (HTTPS with certificate checks): a tier-A
   vendor site for learning and the external AI for the exam. The web result is cross-checked
   with Zabbix, which tests HTTPS from the host OS (item `noras.internet.up` on "Zabbix
   server", setup_internet_monitoring.py): it is an Internet outage only when BOTH say down.
   When they disagree, NORAS itself (container path or host) has the fault, not the Internet,
   so learning is not paused for it; when Zabbix has no fresh value, Core's probe decides.
2. Without the Internet, learning PAUSES (no topic is planned or started, so none is wasted)
   and resumes by itself when it is back, inside the same session.
3. The exam waits for the external AI while enough of the session is left; if it never comes
   back, the exam fails and the topics go back to the queue (exam.py).
4. Each loss is recorded (learning_outages), shown in the learning report, and raised in
   Zabbix through the trapper item `noras.learning.internet` on host "hermes-agent"
   (0 = paused, 1 = back) - Zabbix is local, so the problem shows even while Discord is
   unreachable.
5. When a night lost at least MAKEUP_MIN_LOST minutes, Core asks the administrator on Discord
   (buttons) whether to make it up; nothing is learned outside the night without that "yes".
   The offer is sent as soon as Discord is reachable and expires at MAKEUP_OFFER_UNTIL
   (22:00) the same day. An approved make-up lasts MAKEUP_HOURS from the click.
"""

import logging
import os
import ssl
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from datetime import UTC, datetime, time as dtime, timedelta
from typing import Any
from uuid import UUID, uuid4
from zoneinfo import ZoneInfo

from sqlalchemy import select
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import (LearningMakeupOfferModel, LearningMakeupWindowModel,
                                 LearningOutageModel)

logger = logging.getLogger(__name__)

NET_CHECK_SECONDS = 120          # how often the Internet is checked while paused
EXAM_MIN_SECONDS = 25 * 60       # the exam waits for the external AI until this much is left
MAKEUP_MIN_LOST = 15             # minutes lost before the administrator is asked
MAKEUP_HOURS = int(os.getenv("HERMES_MAKEUP_HOURS", "2"))
MAKEUP_OFFER_UNTIL = dtime(22, 0)
WEB_PROBE = os.getenv("LEARNING_WEB_PROBE", "https://www.cisco.com/")
ZABBIX_INTERNET_HOST = os.getenv("ZABBIX_INTERNET_HOST", "Zabbix server")
ZABBIX_INTERNET_KEY = "noras.internet.up"
ZABBIX_FRESH_SECONDS = 120


def zabbix_internet(client: Any, *, now: float | None = None) -> tuple[bool | None, str]:
    """Zabbix's view from the host OS: (True/False, detail), or (None, why) when unknown."""
    try:
        items = client.call("item.get", {
            "output": ["lastvalue", "lastclock"], "host": ZABBIX_INTERNET_HOST,
            "filter": {"key_": ZABBIX_INTERNET_KEY}}) or []
    except Exception as exc:
        return None, f"Zabbix unreachable ({exc.__class__.__name__})"
    if not items:
        return None, "Zabbix has no Internet item"
    age = (now or time.time()) - int(items[0].get("lastclock") or 0)
    if age > ZABBIX_FRESH_SECONDS:
        return None, f"Zabbix value is {int(age)} s old"
    up = str(items[0].get("lastvalue")) == "1"
    return up, "Zabbix(OS) up" if up else "Zabbix(OS) down"


@dataclass(frozen=True)
class LearningSession:
    start: datetime
    end: datetime
    makeup_id: UUID | None = None

    @property
    def is_makeup(self) -> bool:
        return self.makeup_id is not None


def regular_session(now: datetime, window: str, tz: str) -> LearningSession | None:
    """The night window that contains `now`, or None."""
    zone = ZoneInfo(tz)
    (sh, sm), (eh, em) = ((int(x) for x in part.split(":")) for part in window.split("-"))
    local = now.astimezone(zone)
    start = local.replace(hour=sh, minute=sm, second=0, microsecond=0)
    end = local.replace(hour=eh, minute=em, second=0, microsecond=0)
    if end <= start:                      # a window over midnight
        if local < end:
            start -= timedelta(days=1)
        else:
            end += timedelta(days=1)
    if start <= local < end:
        return LearningSession(start.astimezone(UTC), end.astimezone(UTC))
    return None


def last_regular_session(now: datetime, window: str, tz: str) -> LearningSession:
    """The most recent night window that has already ended (today's or yesterday's)."""
    zone = ZoneInfo(tz)
    sh, sm = (int(x) for x in window.split("-")[0].split(":"))
    ended = []
    for days in (0, 1, 2):
        day = now.astimezone(zone) - timedelta(days=days)
        start = day.replace(hour=sh, minute=sm, second=0, microsecond=0)
        s = regular_session((start + timedelta(minutes=1)).astimezone(UTC), window, tz)
        if s and s.end <= now:
            ended.append(s)
    if not ended:
        raise ValueError("no ended session found")
    return max(ended, key=lambda x: x.end)


def active_makeup(engine: Engine, now: datetime) -> LearningSession | None:
    with Session(engine) as session:
        row = session.scalars(select(LearningMakeupWindowModel).where(
            LearningMakeupWindowModel.start_at <= now, LearningMakeupWindowModel.end_at > now)
            .order_by(LearningMakeupWindowModel.start_at.desc()).limit(1)).first()
    return LearningSession(row.start_at, row.end_at, row.makeup_id) if row else None


def current_session(engine: Engine, now: datetime, window: str, tz: str) -> LearningSession | None:
    return regular_session(now, window, tz) or active_makeup(engine, now)


# ------------------------------------------------------------------------------- Internet
class NetCheck:
    """HTTPS with certificate verification; an intercepting portal therefore counts as down."""

    def __init__(self, ai_base_url: str = "", *, timeout: float = 8,
                 web_url: str = WEB_PROBE, zabbix: Any = None) -> None:
        self._web, self._timeout = web_url, timeout
        self._zabbix = zabbix          # callable () -> (bool | None, detail); see zabbix_internet
        self._ai = ai_base_url.rstrip("/") + "/models" if ai_base_url else ""
        self._ctx = ssl.create_default_context()
        self._cache: tuple[float, tuple[bool, bool, str]] | None = None

    def _probe(self, url: str) -> tuple[bool, str]:
        req = urllib.request.Request(url, method="GET", headers={"User-Agent": "noras-core-netcheck"})
        try:
            with urllib.request.urlopen(req, timeout=self._timeout, context=self._ctx) as r:
                return r.status < 500, f"HTTP {r.status}"
        except urllib.error.HTTPError as exc:          # the TLS session worked; the API answered
            return exc.code < 500, f"HTTP {exc.code}"
        except Exception as exc:
            return False, f"{exc.__class__.__name__}: {str(exc)[:120]}"

    def status(self, *, max_age: float = NET_CHECK_SECONDS) -> tuple[bool, bool, str]:
        """(web_ok, ai_ok, detail), cached for `max_age` seconds."""
        if self._cache and time.monotonic() - self._cache[0] < max_age:
            return self._cache[1]
        local_ok, web_detail = self._probe(self._web)
        web_ok, web_detail = self._agree(local_ok, f"Core {web_detail}")
        ai_ok, ai_detail = self._probe(self._ai) if self._ai else (True, "no external AI")
        result = (web_ok, ai_ok, f"web {web_detail}; AI {ai_detail}")
        self._cache = (time.monotonic(), result)
        return result


    def _agree(self, local_ok: bool, detail: str) -> tuple[bool, str]:
        """Internet down = Core's probe AND Zabbix (host OS) both down."""
        if self._zabbix is None:
            return local_ok, detail
        zbx_ok, zbx_detail = self._zabbix()
        detail = f"{detail}, {zbx_detail}"
        if zbx_ok is None or zbx_ok == local_ok:
            return local_ok, detail
        logger.warning("Internet checks disagree (%s): a NORAS-side fault, not an Internet outage", detail)
        return True, detail + " (disagree: not an Internet outage)"


# ------------------------------------------------------------------------------- outages
class OutageTracker:
    def __init__(self, engine: Engine, sender: Any = None) -> None:
        self._engine, self._sender = engine, sender   # sender(value: int) -> None (Zabbix trapper)
        self._last_sent: int | None = None

    def _signal(self, value: int) -> None:
        if self._sender is None or self._last_sent == value:
            return
        try:
            self._sender(value)
            self._last_sent = value
        except Exception:
            logger.warning("Could not tell Zabbix the learning Internet state", exc_info=True)

    def down(self, session_start: datetime, now: datetime, detail: str) -> None:
        with Session(self._engine) as s, s.begin():
            open_row = s.scalars(select(LearningOutageModel).where(
                LearningOutageModel.session_start == session_start,
                LearningOutageModel.ended_at.is_(None))).first()
            if open_row is None:
                s.add(LearningOutageModel(outage_id=uuid4(), session_start=session_start,
                                          started_at=now, detail=detail[:500]))
                logger.warning("Learning paused: no Internet (%s)", detail)
        self._signal(0)

    def up(self, now: datetime) -> None:
        with Session(self._engine) as s, s.begin():
            rows = s.scalars(select(LearningOutageModel).where(LearningOutageModel.ended_at.is_(None))).all()
            for row in rows:
                row.ended_at = now
                logger.info("Learning Internet back after %s", now - row.started_at)
        self._signal(1)

    def lost_minutes(self, session: LearningSession, now: datetime) -> int:
        with Session(self._engine) as s:
            rows = s.scalars(select(LearningOutageModel).where(
                LearningOutageModel.session_start == session.start)).all()
        total = timedelta()
        for r in rows:
            a, b = max(r.started_at, session.start), min(r.ended_at or now, session.end)
            if b > a:
                total += b - a
        return int(total.total_seconds() // 60)

    def spans(self, session_start: datetime) -> list[tuple[datetime, datetime | None]]:
        with Session(self._engine) as s:
            return [(r.started_at, r.ended_at) for r in s.scalars(select(LearningOutageModel).where(
                LearningOutageModel.session_start == session_start)
                .order_by(LearningOutageModel.started_at)).all()]


# ------------------------------------------------------------------------------- make-up
def offer_text(lost: int, session: LearningSession, tz: str, expires: datetime) -> str:
    z = ZoneInfo(tz)
    return (f"🌐 N.O.R.A.S. การเรียนรู้ของ Hermes เสียเวลาเพราะเน็ตหลุด\n"
            f"รอบเรียน {session.start.astimezone(z):%d/%m %H:%M}–{session.end.astimezone(z):%H:%M} "
            f"เสียไป {lost} นาที (Hermes หยุดรอ ไม่ได้เรียนหัวข้อใหม่ในช่วงนั้น)\n"
            f"ต้องการเปิดรอบเรียนชดเชย {MAKEUP_HOURS} ชั่วโมง เริ่มทันทีที่กดหรือไม่?\n"
            f"ถ้าไม่ตอบภายใน {expires.astimezone(z):%H:%M} น. จะไม่ชดเชย และหัวข้อที่ค้างจะเรียนในคืนถัดไป")


def plan_offer(engine: Engine, tracker: OutageTracker, now: datetime, window: str, tz: str) -> UUID | None:
    """Create the offer for the last ended night if it lost enough time (once per night)."""
    try:
        session = last_regular_session(now, window, tz)
    except ValueError:
        return None
    lost = tracker.lost_minutes(session, now)
    if lost < MAKEUP_MIN_LOST:
        return None
    z = ZoneInfo(tz)
    expires = datetime.combine(session.end.astimezone(z).date(), MAKEUP_OFFER_UNTIL, tzinfo=z).astimezone(UTC)
    if now >= expires:
        return None
    with Session(engine) as s, s.begin():
        if s.scalars(select(LearningMakeupOfferModel).where(
                LearningMakeupOfferModel.session_start == session.start)).first():
            return None
        offer_id = uuid4()
        s.add(LearningMakeupOfferModel(offer_id=offer_id, session_start=session.start,
                                       lost_minutes=lost, expires_at=expires))
    return offer_id


def send_due_offers(engine: Engine, notifier: Any, now: datetime, tz: str) -> int:
    """Post unsent offers (needs Discord) and expire the unanswered ones."""
    sent = 0
    with Session(engine) as s, s.begin():
        for row in s.scalars(select(LearningMakeupOfferModel).where(
                LearningMakeupOfferModel.decision.is_(None))).all():
            if now >= row.expires_at:
                row.decision, row.decided_at = "expired", now
                continue
            if row.offered_at is not None:
                continue
            session = LearningSession(row.session_start, row.session_start + timedelta(hours=4))
            buttons = [{"type": 1, "components": [
                {"type": 2, "style": 3, "label": f"✅ ชดเชย {MAKEUP_HOURS} ชั่วโมง (เริ่มทันที)",
                 "custom_id": f"noras_makeup:{row.offer_id}:{MAKEUP_HOURS}"},
                {"type": 2, "style": 4, "label": "❌ ไม่ชดเชย",
                 "custom_id": f"noras_makeup:{row.offer_id}:0"}]}]
            try:
                notifier.send_components(offer_text(row.lost_minutes, session, tz, row.expires_at), buttons)
            except Exception as exc:
                logger.warning("Make-up offer not sent yet: %s", exc)
                continue
            row.offered_at = now
            sent += 1
    return sent


def decide_offer(engine: Engine, offer_id: str, hours: int, who: str, now: datetime | None = None,
                 tz: str = "Asia/Bangkok") -> str:
    """The administrator's click (discord-bot). Returns the Thai answer to show."""
    now = now or datetime.now(UTC)
    z = ZoneInfo(tz)
    with Session(engine) as s, s.begin():
        row = s.get(LearningMakeupOfferModel, UUID(offer_id))
        if row is None:
            return "ไม่พบข้อเสนอนี้"
        if row.decision is not None:
            return f"ข้อเสนอนี้ตัดสินแล้ว ({row.decision} โดย {row.decided_by or '-'})"
        if now >= row.expires_at:
            row.decision, row.decided_at = "expired", now
            return "ข้อเสนอนี้หมดเวลาแล้ว หัวข้อที่ค้างจะเรียนในคืนถัดไป"
        row.decided_by, row.decided_at = who[:64], now
        if hours <= 0:
            row.decision = "declined"
            return f"❌ {who} เลือกไม่ชดเชย หัวข้อที่ค้างจะเรียนในคืนถัดไป"
        row.decision = "approved"
        end = now + timedelta(hours=min(hours, 4))
        s.add(LearningMakeupWindowModel(makeup_id=uuid4(), for_session=row.session_start,
                                        start_at=now, end_at=end, approved_by=who[:64]))
        return (f"✅ {who} อนุมัติรอบเรียนชดเชย {now.astimezone(z):%H:%M}–{end.astimezone(z):%H:%M} น. "
                f"Hermes จะเริ่มเรียนภายใน 1 นาที (สอบช่วงท้ายรอบ) และรายงานผลใน Discord")
