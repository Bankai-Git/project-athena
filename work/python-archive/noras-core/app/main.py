import asyncio
import threading
import logging
import os
from contextlib import asynccontextmanager
from collections.abc import AsyncIterator
from datetime import UTC, datetime
from zoneinfo import ZoneInfo

from fastapi import FastAPI
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse
from starlette.exceptions import HTTPException as StarletteHTTPException
from sqlalchemy.engine import Engine
from sqlalchemy.exc import SQLAlchemyError

from app import __version__
from app.analysis.service import AnalysisSettings, AnalysisWorker
from app.api.routes import router
from app.api.skills_admin import router as skills_router
from app.analysis.pipeline import AlertAnalyzer, HybridAnalyzer, LocalAnalyzer
from app.integrations.external_ai import ExternalAIClient
from app.integrations.hermes import HermesClient
from app.integrations.hermes_tools import HermesToolsClient
from app.integrations.zabbix_api import ZabbixApiClient
from app.database.engine import create_database_engine
from app.events.postgres_repository import PostgresEventRepository
from app.log_intelligence.patterns import PatternDetector, PatternSettings

logger = logging.getLogger(__name__)


def _truthy(name: str) -> bool:
    return os.getenv(name, "false").strip().lower() in {"1", "true", "yes"}


def _analysis_settings() -> AnalysisSettings:
    return AnalysisSettings(
        enabled=_truthy("HERMES_ENABLED"),
        min_severity=int(os.getenv("HERMES_MIN_SEVERITY", "2")),
        settle_seconds=float(os.getenv("ANALYSIS_SETTLE_SECONDS", "120")),
        boot_grace_seconds=float(os.getenv("ANALYSIS_BOOT_GRACE_SECONDS", "900")),
    )


async def _run_analysis_worker(worker: AnalysisWorker, poll_seconds: float) -> None:
    """Drain the Hermes/Zabbix Outbox one message at a time (Hermes runs on CPU)."""
    recovered = await asyncio.to_thread(worker.recover_interrupted)
    if recovered:
        logger.info("Requeued %s interrupted analysis messages", recovered)
    while True:
        try:
            handled = await asyncio.to_thread(worker.process_due, 1)
        except SQLAlchemyError:
            logger.warning("Analysis worker: database unavailable", exc_info=True)
            handled = 0
        if not handled:
            await asyncio.sleep(poll_seconds)

def _exam_runner(engine, hermes_base: str, hermes_token: str, tz: str):
    """Nightly exam set and certified by the external AI; None when it is disabled."""
    if not (_truthy("EXTERNAL_AI_ENABLED") and os.getenv("EXTERNAL_AI_API_KEY", "").strip()):
        return None
    from app.analysis.exam import ExamRunner
    from app.integrations.discord import DiscordNotifier
    return ExamRunner(
        engine,
        HermesToolsClient(os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"),
                          os.getenv("HERMES_TOOLS_TOKEN", ""), timeout=120),
        ExternalAIClient(os.getenv("EXTERNAL_AI_BASE_URL", "").strip(),
                         os.getenv("EXTERNAL_AI_API_KEY", "").strip(),
                         os.getenv("EXTERNAL_AI_MODEL", "").strip(), timeout=180),
        lambda seconds: HermesClient(hermes_base, hermes_token, read_timeout=seconds),
        DiscordNotifier(os.getenv("DISCORD_BOT_TOKEN", ""), os.getenv("DISCORD_CHANNEL_ID", "")),
        tz=tz, window=os.getenv("HERMES_LEARNING_WINDOW", "01:00-05:00"),
    )


def _learning_internet(engine, zabbix=None) -> dict:
    """Internet check, outage log (+ Zabbix trapper) and make-up offers (sessions.py)."""
    from app.analysis.sessions import NetCheck, OutageTracker, zabbix_internet
    from app.integrations.discord import DiscordNotifier
    from app.integrations.zabbix_sender import send

    def to_zabbix(value: int) -> None:
        send(os.getenv("ZABBIX_SERVER_HOST", "zabbix-server"), int(os.getenv("ZABBIX_SERVER_PORT", "10051")),
             os.getenv("LEARNING_ZABBIX_HOST", "hermes-agent"), "noras.learning.internet", str(value))

    ai = os.getenv("EXTERNAL_AI_BASE_URL", "").strip() if _truthy("EXTERNAL_AI_ENABLED") else ""
    check = (lambda: zabbix_internet(zabbix)) if zabbix is not None else None
    return {"net": NetCheck(ai, zabbix=check), "tracker": OutageTracker(engine, to_zabbix),
            "notifier": DiscordNotifier(os.getenv("DISCORD_BOT_TOKEN", ""), os.getenv("DISCORD_CHANNEL_ID", ""))}


def _practical_exam(engine, hermes_base: str, hermes_token: str, zabbix):
    """Hour 5 of a learning session: practical exam on the real devices (app/analysis/practical.py)."""
    if not (_truthy("EXTERNAL_AI_ENABLED") and os.getenv("EXTERNAL_AI_API_KEY", "").strip()
            and os.getenv("HERMES_TOOLS_ADMIN_TOKEN", "").strip()):
        return None
    from app.access.guacamole import zabbix_devices
    from app.analysis.practical import PracticalExam
    from app.integrations.discord import DiscordNotifier
    from app.integrations.oxidized import OxidizedClient
    return PracticalExam(
        engine, os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"), os.getenv("HERMES_TOOLS_TOKEN", ""),
        os.getenv("HERMES_TOOLS_ADMIN_TOKEN", ""),
        ExternalAIClient(os.getenv("EXTERNAL_AI_BASE_URL", "").strip(), os.getenv("EXTERNAL_AI_API_KEY", "").strip(),
                         os.getenv("EXTERNAL_AI_MODEL", "").strip(), timeout=180),
        lambda seconds: HermesClient(hermes_base, hermes_token, read_timeout=seconds),
        DiscordNotifier(os.getenv("DISCORD_BOT_TOKEN", ""), os.getenv("DISCORD_CHANNEL_ID", "")),
        lambda: zabbix_devices(zabbix), OxidizedClient(os.getenv("OXIDIZED_URL", "http://oxidized:8888")))


def _daily_reporter(engine, tz: str):
    """Morning summary on Discord (user decision 2026-11-25); None when disabled."""
    if os.getenv("DAILY_REPORT_ENABLED", "true").strip().lower() not in {"1", "true", "yes"}:
        return None
    from app.analysis.daily_report import DailyReporter
    from app.integrations.discord import DiscordNotifier
    external = None
    if _truthy("EXTERNAL_AI_ENABLED") and os.getenv("EXTERNAL_AI_API_KEY", "").strip():
        external = ExternalAIClient(os.getenv("EXTERNAL_AI_BASE_URL", "").strip(),
                                    os.getenv("EXTERNAL_AI_API_KEY", "").strip(),
                                    os.getenv("EXTERNAL_AI_MODEL", "").strip(), timeout=60)
    return DailyReporter(
        engine, DiscordNotifier(os.getenv("DISCORD_BOT_TOKEN", ""), os.getenv("DISCORD_CHANNEL_ID", "")),
        tools=HermesToolsClient(os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"),
                                os.getenv("HERMES_TOOLS_TOKEN", "")),
        external=external, at=os.getenv("DAILY_REPORT_AT", "05:30"), tz=tz)


def _topology_mapper():
    """Neighbours -> map "Local network" + NetBox (user request 2026-11-26); None when off."""
    if not _truthy("TOPOLOGY_ENABLED") or not os.getenv("ZABBIX_API_TOKEN", "").strip():
        return None
    from app.integrations.zabbix_api import ZabbixApiClient
    from app.topology.mapper import NetBoxClient, TopologyMapper
    netbox = None
    if os.getenv("NETBOX_URL", "").strip() and os.getenv("NETBOX_TOKEN", "").strip():
        netbox = NetBoxClient(os.environ["NETBOX_URL"].strip(), os.environ["NETBOX_TOKEN"].strip())
    return TopologyMapper(
        ZabbixApiClient(os.getenv("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php"),
                        os.getenv("ZABBIX_API_TOKEN", "")),
        netbox, map_name=os.getenv("TOPOLOGY_MAP", "Local network"))


TOPOLOGY_BURST = (2, 8, 20, 30)   # seconds between checks after a link-up event


async def _topology_round(mapper) -> None:
    try:
        if await asyncio.to_thread(mapper.check_now):
            await asyncio.sleep(4)          # Zabbix polls and preprocesses the walk
        await asyncio.to_thread(mapper.sync)
    except Exception:
        logger.warning("Topology sync failed", exc_info=True)


async def _run_topology(mapper, seconds: float, wake: asyncio.Event) -> None:
    """Every `seconds`, or at once when a switch reports a port up (syslog -> wake)."""
    while True:
        try:
            await asyncio.wait_for(wake.wait(), timeout=seconds)
            burst = True
        except TimeoutError:
            burst = False
        wake.clear()
        if burst:
            logger.info("Topology: link-up event, checking neighbours now")
            for pause in TOPOLOGY_BURST:
                await asyncio.sleep(pause)
                await _topology_round(mapper)
        else:
            await _topology_round(mapper)


async def _run_guacamole_sync(engine, seconds: float) -> None:
    """Guacamole device connections follow Zabbix's network devices (app/access/guacamole.py)."""
    from app.access.guacamole import sync_connections, zabbix_devices
    zabbix = ZabbixApiClient(os.getenv("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php"),
                             os.getenv("ZABBIX_API_TOKEN", ""))
    while True:
        try:
            devices = await asyncio.to_thread(zabbix_devices, zabbix)
            await asyncio.to_thread(sync_connections, engine, devices)
        except Exception:
            logger.warning("Guacamole sync failed; retrying later", exc_info=True)
        await asyncio.sleep(seconds)


def _skills_job(engine):
    """Skill catalogue: hermes-tools -> schema learning -> Zabbix host hermes-skills."""
    import json as _json
    from app.analysis import skills as catalog
    tools = HermesToolsClient(os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"),
                              os.getenv("HERMES_TOOLS_TOKEN", ""), timeout=60)
    lock = threading.Lock()

    def run() -> None:
        if not lock.acquire(blocking=False):
            return
        try:
            catalog.sync(engine, _json.loads(tools.call("skill_catalog", {})))
            info = catalog.push(engine, os.getenv("ZABBIX_SERVER_HOST", "zabbix-server"),
                                int(os.getenv("ZABBIX_SERVER_PORT", "10051")))
            logger.debug("Skills pushed to Zabbix: %s", info)
        except Exception:
            logger.warning("Skill catalogue sync failed; retrying later", exc_info=True)
        finally:
            lock.release()
    return run


async def _run_skills(job, seconds: float) -> None:
    while True:
        await asyncio.to_thread(job)
        await asyncio.sleep(seconds)


async def _run_daily_report(reporter) -> None:
    while True:
        try:
            await asyncio.to_thread(reporter.run)
        except Exception:
            logger.warning("Daily report failed", exc_info=True)
        await asyncio.sleep(60)


async def _run_learning(scanner, worker, scan_seconds: float) -> None:
    """Find admin-confirmed resolutions (any time) and learn only inside the night window."""
    await asyncio.to_thread(worker.recover_interrupted)
    last_scan = 0.0
    while True:
        try:
            if asyncio.get_running_loop().time() - last_scan >= scan_seconds:
                await asyncio.to_thread(scanner.scan)
                last_scan = asyncio.get_running_loop().time()
            handled = await asyncio.to_thread(worker.process_one)
        except Exception:
            logger.warning("Learning loop failed", exc_info=True)
            handled = 0
        if not handled:
            await asyncio.sleep(60)


@asynccontextmanager
async def lifespan(application: FastAPI) -> AsyncIterator[None]:
    database_url = os.getenv("DATABASE_URL")
    engine: Engine | None = create_database_engine(database_url) if database_url else None
    application.state.database_engine = engine
    pattern_settings = PatternSettings(
        window_seconds=int(os.getenv("LOG_PATTERN_WINDOW_SECONDS", "300")),
        baseline_windows=int(os.getenv("LOG_PATTERN_BASELINE_WINDOWS", "24")),
        minimum_baseline_windows=int(os.getenv("LOG_PATTERN_MIN_BASELINE_WINDOWS", "6")),
        minimum_events=int(os.getenv("LOG_PATTERN_MIN_EVENTS", "10")),
        sigma_multiplier=float(os.getenv("LOG_PATTERN_SIGMA_MULTIPLIER", "3")),
    )
    application.state.pattern_detector = PatternDetector(pattern_settings)
    application.state.zabbix_webhook_token = os.getenv("ZABBIX_WEBHOOK_TOKEN", "").strip()
    application.state.zabbix_timezone = ZoneInfo(
        os.getenv("ZABBIX_TIMEZONE", "Asia/Bangkok").strip() or "Asia/Bangkok"
    )
    application.state.analysis_settings = _analysis_settings()
    worker_task: asyncio.Task | None = None
    learning_task: asyncio.Task | None = None
    if engine is not None and application.state.analysis_settings.enabled:
        hermes = HermesClient(
            os.getenv("HERMES_BASE_URL", "http://hermes:8642"),
            os.getenv("HERMES_API_TOKEN", ""),
            connect_timeout=float(os.getenv("HERMES_CONNECT_TIMEOUT_SECONDS", "10")),
            read_timeout=float(os.getenv("HERMES_READ_TIMEOUT_SECONDS", "2700")),
        )
        analyzer: AlertAnalyzer = LocalAnalyzer(hermes)
        if _truthy("EXTERNAL_AI_ENABLED") and os.getenv("EXTERNAL_AI_API_KEY", "").strip():
            # Hybrid (user decision 2026-11-25): any OpenAI-compatible provider; set
            # EXTERNAL_AI_ENABLED=false to remove it and stay fully local.
            analyzer = HybridAnalyzer(
                hermes,
                HermesToolsClient(os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"),
                                  os.getenv("HERMES_TOOLS_TOKEN", "")),
                ExternalAIClient(os.getenv("EXTERNAL_AI_BASE_URL", "").strip(),
                                 os.getenv("EXTERNAL_AI_API_KEY", "").strip(),
                                 os.getenv("EXTERNAL_AI_MODEL", "").strip(),
                                 timeout=float(os.getenv("EXTERNAL_AI_TIMEOUT_SECONDS", "120"))),
                fallback=analyzer,
            )
            logger.info("Alert analysis: hybrid with external AI %s", os.getenv("EXTERNAL_AI_MODEL"))
        else:
            logger.info("Alert analysis: local Hermes only")
        zabbix = ZabbixApiClient(
            os.getenv("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php"),
            os.getenv("ZABBIX_API_TOKEN", ""),
        )
        worker_task = asyncio.create_task(_run_analysis_worker(
            AnalysisWorker(engine, analyzer, zabbix),
            float(os.getenv("ANALYSIS_POLL_SECONDS", "5")),
        ))
        if _truthy("HERMES_LEARNING_ENABLED"):
            from app.analysis.learning import LearningScanner, LearningWorker
            base, token = os.getenv("HERMES_BASE_URL", "http://hermes:8642"), os.getenv("HERMES_API_TOKEN", "")
            learning_worker = LearningWorker(
                engine,
                # Each learning call may run until the window closes, never longer.
                lambda seconds: HermesClient(base, token, read_timeout=seconds),
                window=os.getenv("HERMES_LEARNING_WINDOW", "01:00-05:00"),
                tz=application.state.zabbix_timezone.key,
                max_topics=int(os.getenv("HERMES_LEARNING_MAX_TOPICS_PER_NIGHT", "3")),
                exam=_exam_runner(engine, base, token, application.state.zabbix_timezone.key),
                **_learning_internet(engine, zabbix),
            )
            learning_worker._practical = _practical_exam(engine, base, token, zabbix)
            learning_task = asyncio.create_task(_run_learning(
                LearningScanner(engine, zabbix), learning_worker,
                float(os.getenv("HERMES_LEARNING_POLL_SECONDS", "600"))))
    if engine is not None:
        try:
            current_window = int(datetime.now(UTC).timestamp()) // pattern_settings.window_seconds
            oldest_window = current_window - pattern_settings.baseline_windows
            history = PostgresEventRepository(engine).list_selected_logs_since(
                datetime.fromtimestamp(oldest_window * pattern_settings.window_seconds, UTC)
            )
            for event in history:
                application.state.pattern_detector.observe(
                    event.source,
                    event.event_type,
                    event.event_id,
                    int(event.occurred_at.timestamp()),
                )
        except SQLAlchemyError:
            logger.warning(
                "Could not rebuild the persisted log baseline because PostgreSQL is unavailable.",
                exc_info=True,
            )
    report_task: asyncio.Task | None = None
    if engine is not None:
        reporter = _daily_reporter(engine, application.state.zabbix_timezone.key)
        if reporter is not None:
            report_task = asyncio.create_task(_run_daily_report(reporter))
    topology_task: asyncio.Task | None = None
    application.state.topology_wake = asyncio.Event()
    mapper = _topology_mapper()
    if mapper is not None:
        topology_task = asyncio.create_task(_run_topology(
            mapper, float(os.getenv("TOPOLOGY_SYNC_SECONDS", "30")), application.state.topology_wake))
    skills_task: asyncio.Task | None = None
    if engine is not None and _truthy("SKILLS_BOARD_ENABLED"):
        application.state.skills_refresh = _skills_job(engine)
        skills_task = asyncio.create_task(_run_skills(
            application.state.skills_refresh, float(os.getenv("SKILLS_BOARD_SECONDS", "300"))))
    guac_task: asyncio.Task | None = None
    if engine is not None and _truthy("GUACAMOLE_SYNC_ENABLED"):
        guac_task = asyncio.create_task(_run_guacamole_sync(
            engine, float(os.getenv("GUACAMOLE_SYNC_SECONDS", "300"))))
    try:
        yield
    finally:
        if guac_task is not None:
            guac_task.cancel()
        if skills_task is not None:
            skills_task.cancel()
        if report_task is not None:
            report_task.cancel()
        if topology_task is not None:
            topology_task.cancel()
        if worker_task is not None:
            worker_task.cancel()
        if learning_task is not None:
            learning_task.cancel()
        if engine is not None:
            engine.dispose()


app = FastAPI(
    title="N.O.R.A.S. Core",
    version=__version__,
    description="System-first Network Operations event intake API.",
    lifespan=lifespan,
)
app.include_router(router)
app.include_router(skills_router)


@app.exception_handler(RequestValidationError)
async def validation_error_handler(
    _request, exc: RequestValidationError
) -> JSONResponse:
    details = [
        {
            "location": list(error["loc"]),
            "message": error["msg"],
            "type": error["type"],
        }
        for error in exc.errors()
    ]
    return JSONResponse(
        status_code=422,
        content={
            "error": {
                "code": "validation_error",
                "message": "Request data is invalid.",
                "details": details,
            }
        },
    )


@app.exception_handler(StarletteHTTPException)
async def http_error_handler(_request, exc: StarletteHTTPException) -> JSONResponse:
    message = exc.detail if isinstance(exc.detail, str) else "Request failed."
    code = {
        404: "not_found",
        405: "method_not_allowed",
        409: "conflict",
    }.get(exc.status_code, "http_error")
    return JSONResponse(
        status_code=exc.status_code,
        headers=exc.headers,
        content={
            "error": {
                "code": code,
                "message": message,
                "details": None,
            }
        },
    )


@app.exception_handler(SQLAlchemyError)
async def database_error_handler(_request, exc: SQLAlchemyError) -> JSONResponse:
    logger.error(
        "Database operation failed.",
        exc_info=(exc.__class__, exc, exc.__traceback__),
    )
    return JSONResponse(
        status_code=503,
        content={
            "error": {
                "code": "database_unavailable",
                "message": "Database is unavailable.",
                "details": None,
            }
        },
    )


@app.exception_handler(Exception)
async def internal_error_handler(_request, _exc: Exception) -> JSONResponse:
    logger.error(
        "Unhandled request error.",
        exc_info=(_exc.__class__, _exc, _exc.__traceback__),
    )
    return JSONResponse(
        status_code=500,
        content={
            "error": {
                "code": "internal_error",
                "message": "An unexpected server error occurred.",
                "details": None,
            }
        },
    )
