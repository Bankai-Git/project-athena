#!/usr/bin/env python3
"""n8n-inventory: the real N.O.R.A.S. structure, read-only, for the n8n canvas page.

Reads the Docker Engine (Docker Desktop VM) through the mounted socket and answers
GET /inventory with a *filtered* summary of every N.O.R.A.S. container: compose
project / service, image, state, health, restarts, networks and ports. It never
returns environment variables, mounts, labels or commands (they hold secrets), and
it only issues GET requests to Docker.

It also checks what lives outside Docker (cached for CHECK_CACHE_SECONDS):
  * HTTPS reachability of the external services (no credentials are sent; a 401
    still proves the service is reachable),
  * TCP to the native host Zabbix agent.

Only n8n can reach it: it sits on the noras-n8n project network and has no host port.
"""
import concurrent.futures
import http.client
import json
import os
import socket
import ssl
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

DOCKER_SOCK = os.environ.get("DOCKER_SOCK", "/var/run/docker.sock")
PROJECT_PREFIX = os.environ.get("PROJECT_PREFIX", "noras")
CHECK_CACHE_SECONDS = float(os.environ.get("CHECK_CACHE_SECONDS", "60"))
# key|https URL  (comma separated)
EXTERNAL_CHECKS = [c.split("|", 1) for c in os.environ.get(
    "EXTERNAL_CHECKS",
    "typhoon|https://api.opentyphoon.ai/v1/models,discord|https://discord.com/api/v10/gateway",
).split(",") if "|" in c]
HOST_AGENT = os.environ.get("HOST_AGENT", "host.docker.internal:10050")


class _UnixHTTPConnection(http.client.HTTPConnection):
    def __init__(self, path: str, timeout: float = 5) -> None:
        super().__init__("localhost", timeout=timeout)
        self._path = path

    def connect(self) -> None:
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self._path)


def docker_get(path: str):
    conn = _UnixHTTPConnection(DOCKER_SOCK)
    try:
        conn.request("GET", path)
        resp = conn.getresponse()
        body = resp.read()
        if resp.status != 200:
            raise RuntimeError(f"docker {path}: HTTP {resp.status}")
        return json.loads(body)
    finally:
        conn.close()


def _ports(inspect: dict) -> list[str]:
    out = []
    for cport, binds in sorted((inspect.get("NetworkSettings") or {}).get("Ports", {}).items()):
        if binds:
            for b in binds:
                out.append(f"{b.get('HostIp') or '0.0.0.0'}:{b.get('HostPort')}→{cport}")
        else:
            out.append(f"{cport} (ภายใน)")
    return out


def containers() -> list[dict]:
    result = []
    for c in docker_get("/containers/json?all=1"):
        labels = c.get("Labels") or {}
        project = labels.get("com.docker.compose.project", "")
        if not project.startswith(PROJECT_PREFIX):
            continue
        inspect = docker_get(f"/containers/{c['Id']}/json")
        state = inspect.get("State") or {}
        result.append({
            "name": inspect.get("Name", "").lstrip("/"),
            "project": project,
            "service": labels.get("com.docker.compose.service", ""),
            "image": c.get("Image", ""),
            "state": state.get("Status", ""),
            "status": c.get("Status", ""),
            "health": (state.get("Health") or {}).get("Status"),
            "restarts": inspect.get("RestartCount", 0),
            "oom_killed": bool(state.get("OOMKilled")),
            "exit_code": state.get("ExitCode"),
            "started_at": state.get("StartedAt"),
            "networks": sorted((inspect.get("NetworkSettings") or {}).get("Networks", {}).keys()),
            "ports": _ports(inspect),
        })
    return sorted(result, key=lambda r: (r["project"], r["service"]))


def _https_check(key: str, url: str) -> dict:
    u = urllib.parse.urlsplit(url)
    t0 = time.monotonic()
    try:
        conn = http.client.HTTPSConnection(u.hostname, u.port or 443, timeout=6,
                                           context=ssl.create_default_context())
        conn.request("GET", u.path or "/", headers={"User-Agent": "noras-inventory"})
        code = conn.getresponse().status
        conn.close()
        ok = code < 500
        return {"key": key, "ok": ok, "ms": round((time.monotonic() - t0) * 1000),
                "detail": f"HTTP {code}" + (" (เข้าถึงได้)" if ok else "")}
    except (OSError, http.client.HTTPException) as exc:
        return {"key": key, "ok": False, "ms": None, "detail": f"ติดต่อไม่ได้: {exc.__class__.__name__}"}


def _tcp_check(key: str, target: str) -> dict:
    host, port = target.rsplit(":", 1)
    t0 = time.monotonic()
    try:
        with socket.create_connection((host, int(port)), timeout=4):
            pass
        return {"key": key, "ok": True, "ms": round((time.monotonic() - t0) * 1000),
                "detail": f"TCP {port} เปิดอยู่"}
    except OSError as exc:
        return {"key": key, "ok": False, "ms": None, "detail": f"TCP {port} ติดต่อไม่ได้: {exc.__class__.__name__}"}


_cache = {"at": 0.0, "data": []}
_lock = threading.Lock()


def outside_checks() -> list[dict]:
    with _lock:
        if time.monotonic() - _cache["at"] < CHECK_CACHE_SECONDS and _cache["data"]:
            return _cache["data"]
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            jobs = [pool.submit(_https_check, k, u) for k, u in EXTERNAL_CHECKS]
            jobs.append(pool.submit(_tcp_check, "host-agent", HOST_AGENT))
            data = [j.result() for j in jobs]
        _cache.update(at=time.monotonic(), data=data)
        return data


class Handler(BaseHTTPRequestHandler):
    def _send(self, code: int, obj) -> None:
        body = json.dumps(obj, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):  # noqa: N802
        if self.path == "/health":
            return self._send(200, {"status": "ok"})
        if self.path != "/inventory":
            return self._send(404, {"error": "not found"})
        try:
            data = {"generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                    "containers": containers(), "outside": outside_checks()}
            return self._send(200, data)
        except Exception as exc:  # report, never crash the server
            return self._send(502, {"error": f"{exc.__class__.__name__}: {exc}"[:300]})

    def log_message(self, fmt, *args):  # quiet: the page refreshes often
        pass


if __name__ == "__main__":
    ThreadingHTTPServer(("0.0.0.0", 8080), Handler).serve_forever()
