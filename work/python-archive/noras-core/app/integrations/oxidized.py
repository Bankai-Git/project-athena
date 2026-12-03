"""Back up a device in Oxidized right after its config changes (user decision 2026-11-27).

Cisco IOS logs `%SYS-5-CONFIG_I: Configured from vty0 by admin (192.168.100.1)` when someone
leaves configuration mode. fluent-bit-mgmt forwards that line to Core
(/integrations/syslog/config-changes); Core waits CONFIG_QUIET_SECONDS for the edits to settle
(several `conf t` sessions in a row give one backup), then asks Oxidized to back the device up
now (REST `PUT /node/next/<node>`, with `next_adds_job: true` in Oxidized's config). Oxidized
stores each version in Git, so every change can be compared and restored
(noras-core/noras-monitoring/oxidized/restore_config.py). The change is also pushed to Zabbix
(trapper `noras.config.change` on the device) so it shows in the central console.
"""

import json
import logging
import os
import re
import threading
import urllib.error
import urllib.request
from typing import Callable

logger = logging.getLogger(__name__)

CONFIG_I = re.compile(
    r"%SYS-5-CONFIG_I:\s*Configured from (?P<src>\S+) by (?P<user>[^\s(]+)"
    r"(?:\s+on\s+(?P<line>\S+))?(?:\s*\((?P<addr>[^)]+)\))?")
CONFIG_QUIET_SECONDS = float(os.getenv("CONFIG_BACKUP_QUIET_SECONDS", "20"))


def parse_config_change(message: str) -> dict | None:
    """{'by', 'via', 'from'} for a CONFIG_I line; None for anything else."""
    m = CONFIG_I.search(message or "")
    if not m:
        return None
    via = m["line"] or m["src"]
    return {"by": m["user"], "via": via, "from": (m["addr"] or "").strip()}


def describe(change: dict) -> str:
    text = f"config changed by {change['by']} via {change['via']}"
    return text + (f" ({change['from']})" if change.get("from") else "")


class OxidizedClient:
    def __init__(self, base_url: str, *, timeout: float = 10) -> None:
        self._base, self._timeout = base_url.rstrip("/"), timeout

    def backup_now(self, node: str, user: str = "noras-core", msg: str = "") -> None:
        body = json.dumps({"user": user, "email": "noras-core@localhost", "msg": msg}).encode()
        req = urllib.request.Request(f"{self._base}/node/next/{node}", body, method="PUT",
                                     headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=self._timeout) as r:
                r.read()
        except urllib.error.HTTPError as exc:   # oxidized-web answers the PUT with 303 See Other
            if not 300 <= exc.code < 400:
                raise


class ConfigBackupScheduler:
    """One backup per device after its edits have been quiet for `quiet` seconds."""

    def __init__(self, backup: Callable[[str, str, str], None], *, quiet: float = CONFIG_QUIET_SECONDS,
                 timer: Callable = threading.Timer) -> None:
        self._backup, self._quiet, self._timer = backup, quiet, timer
        self._pending: dict[str, object] = {}
        self._lock = threading.Lock()

    def changed(self, node: str, change: dict) -> None:
        with self._lock:
            old = self._pending.pop(node, None)
            if old is not None:
                old.cancel()
            t = self._timer(self._quiet, self._fire, args=(node, change))
            t.daemon = True
            self._pending[node] = t
            t.start()

    def _fire(self, node: str, change: dict) -> None:
        with self._lock:
            self._pending.pop(node, None)
        try:
            self._backup(node, change["by"], describe(change))
            logger.info("Oxidized: backup of %s requested (%s)", node, describe(change))
        except Exception:
            logger.warning("Oxidized backup of %s could not be requested; the hourly run will catch it",
                           node, exc_info=True)


_scheduler: ConfigBackupScheduler | None = None


def scheduler() -> ConfigBackupScheduler:
    global _scheduler
    if _scheduler is None:
        client = OxidizedClient(os.getenv("OXIDIZED_URL", "http://oxidized:8888"))
        _scheduler = ConfigBackupScheduler(client.backup_now)
    return _scheduler
