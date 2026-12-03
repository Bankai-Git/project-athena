import hmac
import logging
import os
import re
from uuid import UUID

from fastapi import APIRouter, Header, HTTPException, Request, Response, status
from sqlalchemy import text
from sqlalchemy.exc import SQLAlchemyError

from app import __version__
from app.events.domain import EventConflictError
from app.events.schemas import EventInput, EventRecord, IngestResult
from app.events.service import EventService
from app.events.postgres_repository import PostgresEventRepository
from app.incidents.schemas import (
    EventCorrelation, EvidenceAvailabilityUpdate, EvidenceCreate, IncidentCreate,
    IncidentTransition, IncidentView,
)
from app.incidents.service import IncidentService
from app.analysis.service import is_urgent, latest_analyses, request_analysis, should_analyze
from app.integrations.zabbix import ZabbixWebhookInput, is_authorized
from app.integrations.zabbix import to_event_input as zabbix_event_input
from app.log_intelligence.normalization import SelectedLogInput
from app.log_intelligence.patterns import PatternSignal

logger = logging.getLogger(__name__)
router = APIRouter()


@router.get("/health", tags=["health"])
def health(request: Request, response: Response) -> dict[str, object]:
    engine = request.app.state.database_engine
    database_status = "unconfigured"
    if engine is not None:
        try:
            with engine.connect() as connection:
                connection.execute(text("SELECT 1"))
            database_status = "ok"
        except SQLAlchemyError:
            database_status = "unavailable"

    is_healthy = database_status == "ok"
    response.status_code = status.HTTP_200_OK if is_healthy else status.HTTP_503_SERVICE_UNAVAILABLE
    return {
        "status": "ok" if is_healthy else "unavailable",
        "service": "noras-core",
        "version": __version__,
        "database": database_status,
    }


@router.post(
    "/events",
    response_model=IngestResult,
    status_code=status.HTTP_201_CREATED,
    tags=["events"],
    summary="Receive an event",
)
def ingest_event(event: EventInput, request: Request, response: Response) -> IngestResult:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Database is not configured.",
        )
    event_service = EventService(PostgresEventRepository(engine))
    try:
        record, created = event_service.ingest(event)
    except EventConflictError as exc:
        raise HTTPException(
            status_code=status.HTTP_409_CONFLICT,
            detail="source and source_event_id already identify a different event.",
        ) from exc
    except SQLAlchemyError as exc:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Database is unavailable.",
        ) from exc

    response.status_code = (
        status.HTTP_201_CREATED if created else status.HTTP_200_OK
    )
    return IngestResult(
        accepted=True,
        duplicate=not created,
        event=EventRecord.model_validate(record, from_attributes=True),
    )


@router.post(
    "/integrations/zabbix/events",
    response_model=IngestResult,
    status_code=status.HTTP_201_CREATED,
    tags=["integrations"],
    summary="Receive a Zabbix webhook alert",
)
def ingest_zabbix_alert(
    alert: ZabbixWebhookInput,
    request: Request,
    response: Response,
    authorization: str | None = Header(default=None),
) -> IngestResult:
    """Store a Zabbix problem, recovery, or update as a deduplicated Event."""
    token = request.app.state.zabbix_webhook_token
    if not token:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Zabbix webhook is not configured.",
        )
    if not is_authorized(authorization, token):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Invalid webhook credentials.",
            headers={"WWW-Authenticate": "Bearer"},
        )
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Database is not configured.",
        )
    event = zabbix_event_input(alert, request.app.state.zabbix_timezone)
    try:
        record, created = EventService(PostgresEventRepository(engine)).ingest(event)
    except EventConflictError as exc:
        raise HTTPException(
            status_code=status.HTTP_409_CONFLICT,
            detail="source and source_event_id already identify a different event.",
        ) from exc
    except SQLAlchemyError as exc:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Database is unavailable.",
        ) from exc

    if created and should_analyze(record.event_type, record.payload,
                                  request.app.state.analysis_settings):
        # Queue a Hermes analysis; intake succeeds even if this step fails.
        try:
            request_analysis(engine, record.event_id, alert.event_id,
                             request.app.state.analysis_settings, urgent=is_urgent(record.payload))
        except SQLAlchemyError:
            logger.warning("Could not queue Hermes analysis for Zabbix event %s",
                           alert.event_id, exc_info=True)

    response.status_code = status.HTTP_201_CREATED if created else status.HTTP_200_OK
    return IngestResult(
        accepted=True,
        duplicate=not created,
        event=EventRecord.model_validate(record, from_attributes=True),
    )


@router.get("/integrations/hermes/analyses", tags=["integrations"],
            summary="Latest Hermes analyses of Zabbix alerts")
def list_alert_analyses(request: Request, limit: int = 20) -> list[dict[str, object]]:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    return [
        {
            "analysis_id": str(row.analysis_id),
            "event_id": str(row.event_id),
            "zabbix_event_id": row.zabbix_event_id,
            "status": row.status,
            "model": row.model,
            "result": row.result,
            "error": row.error,
            "requested_at": row.requested_at,
            "completed_at": row.completed_at,
            "zabbix_delivered_at": row.zabbix_delivered_at,
            "zabbix_delivery_error": row.zabbix_delivery_error,
        }
        for row in latest_analyses(engine, max(1, min(limit, 100)))
    ]


@router.post("/log-intelligence/selected", tags=["log-intelligence"])
def ingest_selected_log(data: SelectedLogInput, request: Request) -> dict[str, object]:
    """Ingest a preselected normalized log; raw log streams stay in Loki."""
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    event = EventInput(
        source=data.source,
        source_event_id=data.source_event_id,
        event_type=data.event_type,
        occurred_at=data.occurred_at,
        payload={
            "severity": data.severity,
            "message": data.message,
            "evidence_reference": data.evidence_reference,
            "timestamp_quality": data.timestamp_quality,
            "attributes": data.attributes,
            "_noras_selected_log": True,
        },
    )
    try:
        record, created = EventService(PostgresEventRepository(engine)).ingest(event)
    except EventConflictError as exc:
        raise HTTPException(status_code=409, detail="Event identity conflicts with stored data.") from exc
    except SQLAlchemyError as exc:
        raise HTTPException(status_code=503, detail="Database is unavailable.") from exc

    signal: PatternSignal | None = None
    if created:
        signal = request.app.state.pattern_detector.observe(
            record.source,
            record.event_type,
            record.event_id,
            int(record.occurred_at.timestamp()),
        )
    return {
        "accepted": True,
        "duplicate": not created,
        "event_id": str(record.event_id),
        "pattern": None if signal is None else {
            "status": signal.status,
            "source": signal.source,
            "event_type": signal.event_type,
            "window_start": signal.window_start,
            "observed_count": signal.observed_count,
            "baseline_mean": signal.baseline_mean,
            "threshold": signal.threshold,
            "evidence_event_ids": [str(value) for value in signal.evidence_event_ids],
        },
    }


@router.post("/incidents", response_model=IncidentView, status_code=201, tags=["incidents"])
def create_incident(data: IncidentCreate, request: Request) -> IncidentView:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    incident = IncidentService(engine).create(data)
    return IncidentView.model_validate(incident, from_attributes=True)


@router.get("/incidents/{incident_id}", response_model=IncidentView, tags=["incidents"])
def get_incident(incident_id: UUID, request: Request) -> IncidentView:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    incident = IncidentService(engine).get(incident_id)
    if incident is None:
        raise HTTPException(status_code=404, detail="Incident not found.")
    return IncidentView.model_validate(incident, from_attributes=True)


@router.post("/incidents/{incident_id}/transitions", response_model=IncidentView, tags=["incidents"])
def transition_incident(incident_id: UUID, data: IncidentTransition, request: Request) -> IncidentView:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    incident = IncidentService(engine).transition(incident_id, data)
    return IncidentView.model_validate(incident, from_attributes=True)


@router.post("/incidents/{incident_id}/events", status_code=201, tags=["incidents"])
def correlate_event(incident_id: UUID, data: EventCorrelation, request: Request) -> dict[str, str]:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    IncidentService(engine).correlate(
        incident_id, data.event_id, relationship_type=data.relationship_type,
        reason=data.reason, actor=data.actor,
    )
    return {"status": "correlated"}


@router.post("/incidents/{incident_id}/evidence", status_code=201, tags=["incidents"])
def add_evidence(incident_id: UUID, data: EvidenceCreate, request: Request) -> dict[str, str]:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    evidence_id = IncidentService(engine).add_evidence(
        incident_id, data, data.actor
    )
    return {"evidence_id": str(evidence_id), "status": "recorded"}


@router.patch("/incidents/{incident_id}/evidence/{evidence_id}", tags=["incidents"])
def update_evidence_availability(
    incident_id: UUID, evidence_id: UUID, data: EvidenceAvailabilityUpdate, request: Request
) -> dict[str, str]:
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database is not configured.")
    IncidentService(engine).update_evidence_availability(
        incident_id, evidence_id, data.availability, data.actor, data.note
    )
    return {"status": data.availability}


LINK_UP = re.compile(r"%(LINK-3-UPDOWN|LINEPROTO-5-UPDOWN): .*changed state to up")


@router.post("/integrations/topology/link-events", status_code=status.HTTP_202_ACCEPTED,
             tags=["integrations"], summary="Switch syslog (link up) from fluent-bit-mgmt")
async def topology_link_events(request: Request, authorization: str | None = Header(default=None)) -> dict:
    """A switch port came up: wake the topology job so the new neighbour appears within seconds."""
    token = os.getenv("TOPOLOGY_EVENT_TOKEN", "").strip()
    if not token:
        raise HTTPException(status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                            detail="Topology events are not configured.")
    if not hmac.compare_digest(authorization or "", f"Bearer {token}"):
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid credentials.",
                            headers={"WWW-Authenticate": "Bearer"})
    try:
        body = await request.json()
    except ValueError:
        raise HTTPException(status_code=400, detail="JSON expected.")
    records = body if isinstance(body, list) else [body]
    ups = [str(r.get("message") or r.get("log") or "")[:300] for r in records
           if isinstance(r, dict) and LINK_UP.search(str(r.get("message") or r.get("log") or ""))]
    wake = getattr(request.app.state, "topology_wake", None)
    if ups and wake is not None:
        wake.set()
        logger.info("Topology: %d link-up message(s), e.g. %s", len(ups), ups[0])
    return {"link_up": len(ups), "woken": bool(ups and wake is not None)}


# --------------------------------------------------------------------------- switch syslog alerts
SYSLOG_MSG = re.compile(r"%(?P<fac>[A-Z0-9_]+)-(?P<sev>[0-7])-(?P<mn>[A-Z0-9_]+):\s*(?P<text>.*)")
SYSLOG_DEDUP_SECONDS = 60
_syslog_seen: dict[str, float] = {}
_switch_cache: dict[str, object] = {"at": 0.0, "hosts": []}


def _network_switches() -> list[dict]:
    """Zabbix hosts in NORAS/Network devices (cached 5 min): [{host, name}]."""
    import time
    if time.time() - float(_switch_cache["at"]) < 300 and _switch_cache["hosts"]:
        return list(_switch_cache["hosts"])
    from app.integrations.zabbix_api import ZabbixApiClient
    z = ZabbixApiClient(os.getenv("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php"),
                        os.getenv("ZABBIX_API_TOKEN", ""))
    groups = z.call("hostgroup.get", {"output": ["groupid"], "filter": {"name": ["NORAS/Network devices"]}}) or []
    hosts = z.call("host.get", {"output": ["host", "name"], "groupids": [g["groupid"] for g in groups]}) if groups else []
    _switch_cache.update(at=time.time(), hosts=hosts or [])
    return list(hosts or [])


def syslog_alert_value(message: str) -> str | None:
    """'SEVn %FAC-n-MNEMONIC: text' for error-level lines (0-3); None for others and link-up."""
    m = SYSLOG_MSG.search(message or "")
    if not m or int(m["sev"]) > 3:
        return None
    if m["mn"] == "UPDOWN" and "changed state to up" in m["text"]:
        return None
    return f"SEV{m['sev']} %{m['fac']}-{m['sev']}-{m['mn']}: {m['text'].strip()}"[:500]


def pick_switch(message: str, hosts: list[dict]) -> str | None:
    """The Zabbix host a syslog line belongs to: its name in the line, else the only switch."""
    low = (message or "").lower()
    for h in hosts:
        for name in (h.get("host", ""), str(h.get("name", "")).split(" ")[0]):
            if name and name.lower() in low:
                return h["host"]
    return hosts[0]["host"] if len(hosts) == 1 else None


@router.post("/integrations/syslog/alerts", status_code=status.HTTP_202_ACCEPTED, tags=["integrations"],
             summary="Error-level switch syslog from fluent-bit-mgmt -> Zabbix problem at once")
def syslog_alerts(records: list[dict] | dict, authorization: str | None = Header(default=None)) -> dict:
    import time
    token = os.getenv("TOPOLOGY_EVENT_TOKEN", "").strip()
    if not token:
        raise HTTPException(status_code=status.HTTP_503_SERVICE_UNAVAILABLE, detail="Syslog alerts are not configured.")
    if not hmac.compare_digest(authorization or "", f"Bearer {token}"):
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid credentials.",
                            headers={"WWW-Authenticate": "Bearer"})
    from app.integrations.zabbix_sender import ZabbixSenderError, send
    sent, skipped = 0, 0
    now = time.time()
    for record in records if isinstance(records, list) else [records]:
        message = str(record.get("message") or record.get("log") or "") if isinstance(record, dict) else ""
        value = syslog_alert_value(message)
        if value is None:
            skipped += 1
            continue
        key = re.sub(r"\d+", "#", value)        # the same alert with other counters is a duplicate
        if now - _syslog_seen.get(key, 0) < SYSLOG_DEDUP_SECONDS:
            skipped += 1
            continue
        try:
            host = pick_switch(message, _network_switches())
            if host is None:
                logger.warning("Syslog alert without a matching switch: %s", value[:120])
                skipped += 1
                continue
            send(os.getenv("ZABBIX_SERVER_HOST", "zabbix-server"), int(os.getenv("ZABBIX_SERVER_PORT", "10051")),
                 host, "noras.syslog.alert", value)
            _syslog_seen[key] = now
            sent += 1
        except (ZabbixSenderError, OSError, ValueError) as exc:
            logger.warning("Syslog alert not sent to Zabbix: %s", exc)
            skipped += 1
    return {"sent": sent, "skipped": skipped}


# --------------------------------------------------------------------------- config change -> backup
@router.post("/integrations/syslog/config-changes", status_code=status.HTTP_202_ACCEPTED,
             tags=["integrations"], summary="Switch CONFIG_I syslog -> Oxidized backup at once")
def syslog_config_changes(records: list[dict] | dict, authorization: str | None = Header(default=None)) -> dict:
    """Someone left configuration mode: back the device up in Oxidized (after a short quiet time)
    and tell Zabbix who changed it (app/integrations/oxidized.py)."""
    token = os.getenv("TOPOLOGY_EVENT_TOKEN", "").strip()
    if not token:
        raise HTTPException(status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                            detail="Config-change events are not configured.")
    if not hmac.compare_digest(authorization or "", f"Bearer {token}"):
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid credentials.",
                            headers={"WWW-Authenticate": "Bearer"})
    from app.integrations.oxidized import describe, parse_config_change, scheduler
    from app.integrations.zabbix_sender import ZabbixSenderError, send
    queued, skipped = 0, 0
    for record in records if isinstance(records, list) else [records]:
        message = str(record.get("message") or record.get("log") or "") if isinstance(record, dict) else ""
        change = parse_config_change(message)
        if change is None:
            skipped += 1
            continue
        try:
            host = pick_switch(message, _network_switches())
        except Exception:
            logger.warning("Config change: Zabbix host list unavailable", exc_info=True)
            host = None
        if host is None:
            logger.warning("Config change without a matching device: %s", message[:160])
            skipped += 1
            continue
        scheduler().changed(host, change)          # Oxidized node name = Zabbix host name
        try:
            send(os.getenv("ZABBIX_SERVER_HOST", "zabbix-server"), int(os.getenv("ZABBIX_SERVER_PORT", "10051")),
                 host, "noras.config.change", describe(change))
        except (ZabbixSenderError, OSError, ValueError) as exc:
            logger.warning("Config change not sent to Zabbix: %s", exc)
        queued += 1
    return {"queued": queued, "skipped": skipped}


# --------------------------------------------------------------------------- web CLI (Guacamole)
@router.get("/cli/{host}", tags=["integrations"], summary="Open the device's CLI in Guacamole")
def open_cli(host: str, request: Request) -> Response:
    """Zabbix host menu "NORAS -> Open CLI" lands here; Guacamole asks for its own login."""
    from app.access.guacamole import client_url, connection_id
    engine = request.app.state.database_engine
    if engine is None:
        raise HTTPException(status_code=503, detail="Database unavailable.")
    try:
        cid = connection_id(engine, host)
    except SQLAlchemyError:
        raise HTTPException(status_code=503, detail="Guacamole data unavailable.")
    if cid is None:
        raise HTTPException(status_code=404, detail=f"No CLI connection for {host} yet (synced every 5 minutes).")
    return Response(status_code=302, headers={"Location": client_url(cid)})
