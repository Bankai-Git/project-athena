"""Zabbix alert -> Hermes AI analysis -> Core database -> Zabbix Alerting.

Flow (user decision 2026-11-25, diagram v2):
  1. Zabbix posts a problem to Core (webhook). Core stores the Event.
  2. For a new `zabbix.problem` with severity >= HERMES_MIN_SEVERITY, Core records an
     `alert_analyses` row and queues Outbox message `hermes.analyze_alert`.
  3. The worker analyzes the alert (app.analysis.pipeline: local Hermes, or hybrid
     with an external AI), stores the answer, and queues `zabbix.post_analysis`.
  4. The worker adds the answer to the Zabbix problem as a message. Zabbix Alerting
     then runs the action's update operations and notifies the administrator.

Only `zabbix.problem` events are analyzed, so the `zabbix.problem_update` that step 4
causes never loops back to Hermes. Event intake never waits for Hermes.

Crash / power-loss safety (user request 2026-11-26). After the restart at 14:17 that
day, 4 boot-time problems (services "restarted", Hermes unreachable while starting)
were analyzed for 10-24 minutes each although all of them recovered within 1-9 minutes.
  * Settle: an analysis starts only after the problem has lasted
    ANALYSIS_SETTLE_SECONDS (default 120 s).
  * Boot grace: while the host (Docker Desktop VM) has been up for less than
    ANALYSIS_BOOT_GRACE_SECONDS (default 900 s), analyses wait until the grace
    period is over. Boot noise recovers by then; real problems are still open.
  * Resolved first: if Zabbix has already sent the recovery when the analysis is
    due, it is marked `skipped` and Hermes is not called.
  * Fresh Hermes session per run: Hermes keys sessions by the prompt text and keeps
    their history on disk, so a run that a crash interrupted would resume with the
    half-finished history. Every run gets its own run tag in the prompt.
  * An analysis interrupted by a Core crash is queued again (recover_interrupted)
    and then passes the same checks.
"""

import logging
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import Any, Protocol
from uuid import UUID, uuid4

from sqlalchemy import select, update
from sqlalchemy.dialects.postgresql import insert
from sqlalchemy.engine import Engine
from sqlalchemy.orm import Session

from app.database.models import AlertAnalysisModel, EventModel, OutboxRecordModel
from app.database.repositories import OutboxRepository
from app.analysis.pipeline import AlertAnalyzer
from app.integrations.hermes import HermesError, HermesTimeout
from app.integrations.zabbix_api import ZabbixApiError

logger = logging.getLogger(__name__)

MSG_ANALYZE = "hermes.analyze_alert"
MSG_POST = "zabbix.post_analysis"
MESSAGE_TYPES = (MSG_ANALYZE, MSG_POST)
# Retry delays after attempt 1, 2, ...; after the last one the message fails.
RETRY_DELAYS = (timedelta(minutes=1), timedelta(minutes=5), timedelta(minutes=15))


@dataclass(frozen=True, slots=True)
class AnalysisSettings:
    enabled: bool = False
    min_severity: int = 2  # Zabbix: 2 Warning, 3 Average, 4 High, 5 Disaster
    settle_seconds: float = 120
    boot_grace_seconds: float = 900


def host_uptime_seconds() -> float | None:
    """Uptime of the host kernel Core runs on (the Docker Desktop VM), or None."""
    try:
        with open("/proc/uptime", encoding="ascii") as f:
            return float(f.read().split()[0])
    except (OSError, ValueError, IndexError):
        return None


def analysis_start_at(now: datetime, settings: AnalysisSettings,
                      uptime: float | None) -> datetime:
    """When a newly received problem may be analyzed (settle + boot grace)."""
    start = now + timedelta(seconds=settings.settle_seconds)
    if uptime is not None and uptime < settings.boot_grace_seconds:
        start = max(start, now + timedelta(seconds=settings.boot_grace_seconds - uptime))
    return start


class ProblemMessenger(Protocol):
    def add_problem_message(self, zabbix_event_id: str, analysis: str) -> None: ...


URGENT_SEVERITY = 0   # Zabbix "Not classified" (user decision 2026-11-26)


def is_urgent(payload: dict[str, Any]) -> bool:
    """Severity 0 (Not classified): not knowing how bad it is, is the danger itself, so it is
    analyzed at once and before everything else (user decision 2026-11-26)."""
    try:
        return int(payload.get("severity_level", -1)) == URGENT_SEVERITY
    except (TypeError, ValueError):
        return False


def should_analyze(event_type: str, payload: dict[str, Any], settings: AnalysisSettings) -> bool:
    if not settings.enabled or event_type != "zabbix.problem":
        return False
    if is_urgent(payload):
        return True
    try:
        return int(payload.get("severity_level", -1)) >= settings.min_severity
    except (TypeError, ValueError):
        return False


def request_analysis(engine: Engine, event_id: UUID, zabbix_event_id: str,
                     settings: AnalysisSettings | None = None, *, urgent: bool = False) -> UUID | None:
    """Record one analysis per Event and queue it; a repeated request is ignored.

    The Outbox message becomes due only after the settle time / boot grace, so a
    problem that recovers by itself meanwhile is skipped instead of analyzed.
    """
    available_at = analysis_start_at(datetime.now(UTC), settings or AnalysisSettings(),
                                     host_uptime_seconds())
    if urgent:
        # No settle wait, and an earlier due time than anything queued: it is taken next.
        available_at = datetime.now(UTC) - timedelta(days=1)
    analysis_id = uuid4()
    with Session(engine) as session, session.begin():
        inserted = session.execute(
            insert(AlertAnalysisModel)
            .values(analysis_id=analysis_id, event_id=event_id,
                    zabbix_event_id=zabbix_event_id, status="pending")
            .on_conflict_do_nothing(constraint="uq_alert_analyses_event")
            .returning(AlertAnalysisModel.analysis_id)
        ).scalar_one_or_none()
        if inserted is None:
            return None
        session.add(OutboxRecordModel(outbox_id=uuid4(), message_type=MSG_ANALYZE,
                                      payload={"analysis_id": str(analysis_id)},
                                      status="pending", attempts=0, available_at=available_at))
    return analysis_id


def recovered_at(session: Session, zabbix_event_id: str) -> datetime | None:
    """When Zabbix reported the problem resolved, or None while it is still open."""
    return session.execute(
        select(EventModel.occurred_at)
        .where(EventModel.event_type == "zabbix.recovery",
               EventModel.payload["zabbix_event_id"].astext == zabbix_event_id)
        .order_by(EventModel.occurred_at).limit(1)
    ).scalar_one_or_none()


class AnalysisWorker:
    def __init__(self, engine: Engine, analyzer: AlertAnalyzer, zabbix: ProblemMessenger) -> None:
        self._engine = engine
        self._outbox = OutboxRepository(engine)
        self._analyzer = analyzer
        self._zabbix = zabbix

    def recover_interrupted(self) -> int:
        """Return messages left 'processing' by a Core restart to the queue."""
        with Session(self._engine) as session, session.begin():
            result = session.execute(
                update(OutboxRecordModel)
                .where(OutboxRecordModel.status == "processing",
                       OutboxRecordModel.message_type.in_(MESSAGE_TYPES))
                .values(status="pending", available_at=datetime.now(UTC))
            )
            session.execute(update(AlertAnalysisModel)
                            .where(AlertAnalysisModel.status == "analyzing")
                            .values(status="pending"))
            return result.rowcount or 0

    def process_due(self, limit: int = 1) -> int:
        """Handle due messages: every finished result first, then `limit` analyses.

        Posting a result to Zabbix takes under a second, while an analysis takes
        minutes. Claiming both in one queue order made a finished result wait
        behind every older queued analysis (seen 2026-11-25: 39 minutes), so
        results are posted before the next analysis starts.
        """
        handled = self._handle(self._outbox.claim_due(limit=20, message_types=(MSG_POST,)))
        handled += self._handle(self._outbox.claim_due(limit=limit, message_types=(MSG_ANALYZE,)))
        # Learning has its own night-time worker (app.analysis.learning.LearningWorker), so a
        # long learning run never blocks alert analysis.
        return handled

    def _handle(self, records: list[OutboxRecordModel]) -> int:
        for record in records:
            try:
                if record.message_type == MSG_ANALYZE:
                    self._analyze(UUID(record.payload["analysis_id"]))
                else:
                    self._post(UUID(record.payload["analysis_id"]))
            except HermesTimeout as exc:
                # Hermes is still running this analysis; a resend would queue behind it.
                self._retry_or_fail(record, str(exc), retry=False)
            except (HermesError, ZabbixApiError) as exc:
                self._retry_or_fail(record, str(exc))
            except Exception as exc:  # keep the worker alive; record what happened
                logger.exception("Outbox message %s failed", record.outbox_id)
                self._retry_or_fail(record, f"unexpected: {exc.__class__.__name__}")
            else:
                self._outbox.mark_delivered(record.outbox_id)
        return len(records)

    def _retry_or_fail(self, record: OutboxRecordModel, error: str, *, retry: bool = True) -> None:
        delay = (RETRY_DELAYS[record.attempts - 1]
                 if retry and record.attempts <= len(RETRY_DELAYS) else None)
        retry_at = datetime.now(UTC) + delay if delay else None
        self._outbox.mark_failed(record.outbox_id, error=error, retry_at=retry_at)
        analysis_id = UUID(record.payload["analysis_id"])
        with Session(self._engine) as session, session.begin():
            analysis = session.get(AlertAnalysisModel, analysis_id)
            if analysis is None:
                return
            if record.message_type == MSG_ANALYZE:
                analysis.error = error[:4000]
                analysis.status = "pending" if retry_at else "failed"
            else:
                analysis.zabbix_delivery_error = error[:4000]
        logger.warning("%s for analysis %s failed (attempt %s): %s",
                       record.message_type, analysis_id, record.attempts, error)

    def _analyze(self, analysis_id: UUID) -> None:
        with Session(self._engine) as session, session.begin():
            analysis = session.get(AlertAnalysisModel, analysis_id)
            if analysis is None or analysis.status in ("completed", "skipped"):
                return
            resolved = recovered_at(session, analysis.zabbix_event_id)
            if resolved is not None:
                # The problem ended before Hermes got to it (boot noise, a flap):
                # nothing to analyze, and nothing to post to Zabbix.
                analysis.status = "skipped"
                analysis.error = (f"resolved at {resolved.astimezone(UTC):%Y-%m-%d %H:%M:%S} UTC"
                                  " before the analysis started")
                analysis.completed_at = datetime.now(UTC)
                logger.info("Analysis %s skipped: Zabbix event %s already resolved",
                            analysis_id, analysis.zabbix_event_id)
                return
            event = session.get(EventModel, analysis.event_id)
            payload = dict(event.payload)
            analysis.status = "analyzing"
        # A run tag in the prompt gives every run its own Hermes session, so a run that
        # a crash interrupted never resumes with its half-finished history.
        run_tag = f"{analysis_id} run-{uuid4().hex[:8]}"
        # Minutes on CPU (local) or about 3 minutes (hybrid); no DB session held.
        result = self._analyzer.analyze_alert(run_tag, payload)
        with Session(self._engine) as session, session.begin():
            analysis = session.get(AlertAnalysisModel, analysis_id)
            analysis.status = "completed"
            analysis.result = result.text
            analysis.model = result.model
            analysis.error = None
            analysis.completed_at = datetime.now(UTC)
            session.add(OutboxRecordModel(outbox_id=uuid4(), message_type=MSG_POST,
                                          payload={"analysis_id": str(analysis_id)},
                                          status="pending", attempts=0))
        logger.info("Analysis %s completed with %s", analysis_id, result.model)

    def _post(self, analysis_id: UUID) -> None:
        with Session(self._engine) as session:
            analysis = session.get(AlertAnalysisModel, analysis_id)
            if analysis is None or analysis.zabbix_delivered_at or not analysis.result:
                return
            zabbix_event_id, text = analysis.zabbix_event_id, analysis.result
        self._zabbix.add_problem_message(zabbix_event_id, text)
        with Session(self._engine) as session, session.begin():
            analysis = session.get(AlertAnalysisModel, analysis_id)
            analysis.zabbix_delivered_at = datetime.now(UTC)
            analysis.zabbix_delivery_error = None
        logger.info("Analysis %s posted to Zabbix event %s", analysis_id, zabbix_event_id)


def latest_analyses(engine: Engine, limit: int = 20) -> list[AlertAnalysisModel]:
    with Session(engine) as session:
        rows = list(session.scalars(select(AlertAnalysisModel)
                                    .order_by(AlertAnalysisModel.requested_at.desc()).limit(limit)))
        for row in rows:
            session.expunge(row)
        return rows
