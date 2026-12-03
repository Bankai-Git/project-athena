"""hermes-tools: fixed, read-only data tools for alert analysis (SERVER UBUNTU 1).

Core calls these tools for the external-AI analysis path (user decision 2026-11-25):
scripts collect the context first, Hermes (local gpt-oss) reviews it once, and the
external AI may ask for a little more through the same tools. The external AI can
only name a tool from TOOLS and pass validated arguments; it never sends SQL or
shell. Every query runs against the read-only hot-standby caches (noras_cache,
netbox_cache) or Loki, and every answer passes through redact() before it leaves.

POST /tools/<name>   body: JSON arguments   header: Authorization: Bearer $HERMES_TOOLS_TOKEN
GET  /health
"""
import hmac
import json
import os
import re
import subprocess
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TOKEN = os.environ.get("HERMES_TOOLS_TOKEN", "")
LOKI = os.environ.get("LOKI_URL", "http://loki:3100")
OXIDIZED = os.environ.get("OXIDIZED_URL", "http://oxidized:8888")
MAX_CHARS = 50000  # Core parses the JSON; truncating would make it unreadable
# Zabbix technical host names may contain inner spaces (e.g. the default host
# "Zabbix server"; rejecting it on 2026-11-26 pushed event 1309 to the slow
# local-only path). Values are bound with psql :'name' quoting, so a space is safe.
HOST_RE = re.compile(r"\A[A-Za-z0-9._:-](?:[A-Za-z0-9 ._:-]{0,126}[A-Za-z0-9._:-])?\Z")
EVENT_RE = re.compile(r"^[0-9]{1,20}$")

# Secrets that must never leave the host (code layer; Core redacts again).
REDACT_PATTERNS = [
    re.compile(r"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|authpass\w*|privpass\w*|"
               r"community|psk|key-string|pre-shared-key)\b(\s*[:=]\s*|\s+(?:[0-9]\s+)?)(\"[^\"]*\"|'[^']*'|\S+)"),
    re.compile(r"(?i)\b(snmp-server\s+(?:community|user|host)\s+)(\S+(?:\s+\S+){0,8})"),
    re.compile(r"(?i)\b(enable\s+(?:secret|password)\s+(?:\d\s+)?)(\S+)"),
    re.compile(r"(?i)\b(username\s+\S+\s+(?:privilege\s+\d+\s+)?(?:secret|password)\s+(?:\d\s+)?)(\S+)"),
    re.compile(r"(?i)\bbearer\s+[A-Za-z0-9._~+/-]{8,}=*"),
    re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----", re.S),
    re.compile(r"\b(?:eyJ[A-Za-z0-9_-]{10,}\.){2}[A-Za-z0-9_-]{10,}\b"),  # JWT
]


def redact(text: str) -> str:
    for pattern in REDACT_PATTERNS:
        if pattern.groups >= 2:
            text = pattern.sub(lambda m: m.group(1) + (m.group(2) if pattern.groups >= 3 else "")
                               + "[REDACTED]", text)
        else:
            text = pattern.sub("[REDACTED]", text)
    return text


def redact_obj(value):
    if isinstance(value, str):
        return redact(value)
    if isinstance(value, dict):
        return {k: redact_obj(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [redact_obj(v) for v in value]
    return value


def sql(service: str, query: str, **params) -> list:
    """Run one read-only query; params are bound with psql :'name' quoting."""
    args = ["psql", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", f"service={service}"]
    for k, v in params.items():
        args += ["-v", f"{k}={v}"]
    body = ("SET default_transaction_read_only = on;\n"
            f"SELECT coalesce(json_agg(t), '[]') FROM ({query}) t;\n")
    out = subprocess.run(args, input=body, capture_output=True, text=True, timeout=20)
    if out.returncode != 0:
        raise RuntimeError(f"query failed: {out.stderr.strip()[:200]}")
    return json.loads(out.stdout.strip() or "[]")  # json_agg may span lines


def need_host(args: dict) -> str:
    host = str(args.get("host", ""))
    if not HOST_RE.match(host):
        raise ValueError("host must be a Zabbix technical host name")
    return host


def get_host(args):
    host = need_host(args)
    return sql("noras_cache", "SELECT technical_name, visible_name, monitored, in_maintenance, "
               "os_short, hardware, location, host_groups FROM noras_zabbix.hosts "
               "WHERE technical_name = :'host'", host=host)


def get_interfaces(args):
    host = need_host(args)
    return sql("noras_cache", "SELECT i.interface_type, i.address, i.port, i.availability, i.error "
               "FROM noras_zabbix.interfaces i WHERE i.technical_name = :'host'", host=host)


def get_host_items(args):
    host = need_host(args)
    return sql("noras_cache", "SELECT l.name, l.key_, l.value, l.units, l.collected_at, i.state, i.error "
               "FROM noras_zabbix.item_latest l JOIN noras_zabbix.items i USING (itemid) "
               "WHERE l.technical_name = :'host' ORDER BY l.collected_at DESC NULLS LAST LIMIT 40",
               host=host)


def get_open_problems(args):
    host = need_host(args)
    return sql("noras_cache", "SELECT eventid, started_at, name, severity_name, acknowledged "
               "FROM noras_zabbix.problems_open WHERE technical_name = :'host' "
               "ORDER BY started_at DESC LIMIT 20", host=host)


def get_recent_events(args):
    host = need_host(args)
    hours = max(1, min(int(args.get("hours", 24)), 72))
    return sql("noras_cache", "SELECT occurred_at, status, name, severity FROM noras_zabbix.trigger_events "
               "WHERE technical_name = :'host' AND occurred_at > now() - make_interval(hours => :hours) "
               "ORDER BY occurred_at DESC LIMIT 30", host=host, hours=hours)


def get_netbox_device(args):
    host = need_host(args)
    rows = sql("netbox_cache", "SELECT d.name, d.status, d.serial, d.description, s.name AS site, "
               "r.name AS role, t.model AS device_type, ip.address AS primary_ip4 "
               "FROM dcim_device d LEFT JOIN dcim_site s ON s.id = d.site_id "
               "LEFT JOIN dcim_devicerole r ON r.id = d.role_id "
               "LEFT JOIN dcim_devicetype t ON t.id = d.device_type_id "
               "LEFT JOIN ipam_ipaddress ip ON ip.id = d.primary_ip4_id "
               "WHERE lower(d.name) = lower(:'host') LIMIT 5", host=host)
    return rows or {"note": "NetBox has no device with this name"}


def search_logs(args):
    host = need_host(args)
    minutes = max(5, min(int(args.get("minutes", 30)), 120))
    around = args.get("around")
    try:
        end = datetime.fromisoformat(around) if around else datetime.now(timezone.utc)
    except ValueError:
        raise ValueError("around must be an ISO-8601 time")
    if end.tzinfo is None:
        end = end.replace(tzinfo=timezone.utc)
    start, stop = end - timedelta(minutes=minutes), end + timedelta(minutes=5)
    q = urllib.parse.urlencode({
        "query": '{job=~".+"} |= `' + host + '`', "limit": 50, "direction": "backward",
        "start": int(start.timestamp() * 1e9), "end": int(stop.timestamp() * 1e9)})
    with urllib.request.urlopen(f"{LOKI}/loki/api/v1/query_range?{q}", timeout=15) as r:
        data = json.load(r)
    lines = [v[1] for s in data.get("data", {}).get("result", []) for v in s.get("values", [])]
    return {"window_minutes": minutes, "lines": lines[:50]} if lines else {"note": "no log lines"}


# --- device configuration, read from Oxidized's backups (user decision 2026-11-27) --------------
# Hermes never logs in to a device: it reads the config Oxidized backed up (within ~30 s of every
# change, hourly otherwise). Every string passes through redact() in do_POST before it leaves.
BKK = timezone(timedelta(hours=7))


def _oxidized(path: str):
    with urllib.request.urlopen(OXIDIZED + path, timeout=15) as r:
        return r.read().decode("utf-8", "replace")


def _versions(host: str) -> list:
    """Backups of this device, newest first; [] when Oxidized does not back it up."""
    nodes = {n.get("name") for n in json.loads(_oxidized("/nodes.json"))}
    if host not in nodes:   # Oxidized answers 500, not 404, for an unknown node
        return []
    return json.loads(_oxidized("/node/version.json?node_full=" + urllib.parse.quote(host)))


def _change(v: dict) -> dict:
    t = datetime.strptime(v["time"], "%Y-%m-%d %H:%M:%S %z").astimezone(BKK)
    msg = str(v.get("message") or "")
    return {"at": t.strftime("%Y-%m-%d %H:%M:%S +07"), "by": (v.get("author") or {}).get("name"),
            "what": msg.split("with message", 1)[-1].strip(" '") if "with message" in msg else msg}


def _version_text(host: str, versions: list, i: int) -> str:
    v = versions[i]
    q = urllib.parse.urlencode({"node": host, "group": "", "oid": v["oid"], "date": v["time"],
                                "num": len(versions) - i, "format": "text"})
    return _oxidized("/node/version/view?" + q)


def get_device_config(args):
    """The device's current configuration (latest Oxidized backup), secrets redacted."""
    host = need_host(args)
    versions = _versions(host)
    if not versions:
        return {"note": "Oxidized has no backup of this device"}
    return {"source": "Oxidized backup", "backed_up": _change(versions[0]),
            "config": _oxidized("/node/fetch/" + urllib.parse.quote(host))}


def get_config_changes(args):
    """Who changed the config and when (newest first), and the diff of the newest change."""
    import difflib
    host = need_host(args)
    count = max(1, min(int(args.get("count", 5)), 10))
    versions = _versions(host)
    if not versions:
        return {"note": "Oxidized has no backup of this device"}
    out = {"changes": [_change(v) for v in versions[:count]]}
    if len(versions) > 1:
        new, old = _version_text(host, versions, 0), _version_text(host, versions, 1)
        diff = [l for l in difflib.unified_diff(old.splitlines(), new.splitlines(), "before", "after",
                                                lineterm="", n=1)
                if not l.startswith(("---", "+++"))]
        out["latest_diff"] = "\n".join(diff[:200]) or "no difference"
    return out


def last_config_change(host: str) -> dict:
    versions = _versions(host)
    return _change(versions[0]) if versions else {"note": "no config backup"}


def collect_context(args):
    """The standard bundle Core gathers before any AI runs."""
    host = need_host(args)
    out = {}
    for name, fn, a in [("host", get_host, {}), ("interfaces", get_interfaces, {}),
                        ("items", get_host_items, {}), ("open_problems", get_open_problems, {}),
                        ("recent_events", get_recent_events, {"hours": 24}),
                        ("netbox", get_netbox_device, {}),
                        ("logs", search_logs, {"minutes": 30, "around": args.get("around")}),
                        ("last_config_change", lambda a: last_config_change(a["host"]), {})]:
        try:
            out[name] = fn(dict(a, host=host))
        except Exception as exc:  # one source down must not lose the others
            out[name] = {"error": f"{name} unavailable: {exc.__class__.__name__}"}
    return out


LEARNING_DIR = os.environ.get("NORAS_LEARNING_DIR", "/learning")
NETWORK_SKILLS = os.environ.get("NORAS_NETWORK_SKILLS", "/skills-network")


def learning_record(args):
    """What Hermes saved since `since` (ISO time): guard 'saved' records with sources and
    the page text it read, plus the current text of each network skill touched. Core only
    (the exam and the learning report); the external AI cannot call this tool."""
    since = datetime.fromisoformat(str(args.get("since")))
    if since.tzinfo is None:
        since = since.replace(tzinfo=timezone.utc)
    saves, blocked = [], 0
    for kind in ("saved", "blocked"):
        path = os.path.join(LEARNING_DIR, f"{kind}.jsonl")
        if not os.path.exists(path):
            continue
        for line in open(path, encoding="utf-8"):
            try:
                rec = json.loads(line)
            except ValueError:
                continue
            if datetime.fromisoformat(rec["at"]) < since:
                continue
            if kind == "saved":
                saves.append(rec)
            else:
                blocked += 1
    # 2026-11-27: the learning phase writes notes (guard notes.jsonl); they are numbered note-1..n
    # (by time since the session start) and judged like skills in the written exam.
    notes, notebook = [], {}
    path = os.path.join(LEARNING_DIR, "note.jsonl")
    if os.path.exists(path):
        for line in open(path, encoding="utf-8"):
            try:
                rec = json.loads(line)
            except ValueError:
                continue
            if datetime.fromisoformat(rec["at"]) < since:
                continue
            nid = f"note-{len(notes) + 1}"
            text = "\n".join(str(o.get("content") or "") for o in rec.get("operations") or [])
            rec = dict(rec, skills=[nid], session_kind="learning", tool="note")
            notes.append(rec)
            notebook[nid] = text[:6000]
    names = sorted({n for r in saves for n in r.get("skills", [])})
    skills = {}
    for name in names:
        path = os.path.join(NETWORK_SKILLS, name, "SKILL.md")
        if re.fullmatch(r"[a-z0-9_-]{1,64}", name) and os.path.isfile(path):
            skills[name] = open(path, encoding="utf-8").read()[:12000]
    if notes:   # notes mode: the exam's material is the notebook, not skills
        return {"saves": saves + notes, "blocked": blocked, "skills": notebook, "notes": True}
    return {"saves": saves, "blocked": blocked, "skills": skills}


def skill_catalog(args):
    """Every learned network skill (text, file times) and the guard's create/patch history
    (without page evidence). Core only: it fills schema learning and the Zabbix skill board."""
    skills = {}
    if os.path.isdir(NETWORK_SKILLS):
        for name in sorted(os.listdir(NETWORK_SKILLS)):
            path = os.path.join(NETWORK_SKILLS, name, "SKILL.md")
            if re.fullmatch(r"[a-z0-9_-]{1,64}", name) and os.path.isfile(path):
                st = os.stat(path)
                skills[name] = {"content": open(path, encoding="utf-8").read()[:20000],
                                "modified": datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat()}
    events = []
    path = os.path.join(LEARNING_DIR, "saved.jsonl")
    if os.path.exists(path):
        for line in open(path, encoding="utf-8"):
            try:
                rec = json.loads(line)
            except ValueError:
                continue
            if rec.get("tool") != "skill_manage":
                continue
            for op in rec.get("operations") or []:
                events.append({"at": rec.get("at"), "action": op.get("action"), "name": op.get("name"),
                               "session_kind": rec.get("session_kind"), "sources": rec.get("sources", [])})
    return {"skills": skills, "events": events}


# --- admin-only: delete a skill (2026-11-27). Core calls it only after it checked a Zabbix Super
# admin's password. A separate token, so the external AI path can never reach it.
ADMIN_TOKEN = os.environ.get("HERMES_TOOLS_ADMIN_TOKEN", "")
TRASH = os.environ.get("NORAS_SKILL_TRASH", "/skill-trash")
MEMORY_FILE = os.environ.get("NORAS_MEMORY_FILE", "/memories/MEMORY.md")


def delete_skill(name: str, by: str) -> dict:
    """Move the skill to the trash (recoverable) and its memory entries with it."""
    import shutil
    if not re.fullmatch(r"[a-z0-9_-]{1,64}", name):
        raise ValueError("bad skill name")
    src = os.path.join(NETWORK_SKILLS, name)
    if not os.path.isfile(os.path.join(src, "SKILL.md")):
        raise ValueError("no such skill")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    dest = os.path.join(TRASH, f"{name}-{stamp}")
    os.makedirs(TRASH, exist_ok=True)
    shutil.move(src, dest)
    removed = 0
    if os.path.exists(MEMORY_FILE):
        entries = open(MEMORY_FILE, encoding="utf-8").read().split("\n§\n")
        keep = [e for e in entries if not re.search(rf"(?i)\bskill:\s*{re.escape(name)}\b", e)]
        removed = len(entries) - len(keep)
        if removed:
            open(os.path.join(dest, "memory-entries.md"), "w", encoding="utf-8").write(
                "\n§\n".join(e for e in entries if e not in keep))
            tmp = MEMORY_FILE + ".tmp"
            open(tmp, "w", encoding="utf-8").write("\n§\n".join(keep))
            os.replace(tmp, MEMORY_FILE)
    open(os.path.join(dest, "DELETED.json"), "w").write(json.dumps({"by": by, "at": stamp}))
    return {"deleted": name, "trash": dest, "memory_entries_removed": removed}


# --- practical exam on real devices (user decision 2026-11-27) -------------------------------
# Core opens it (admin token) for the practical hour only; Hermes then calls POST /exam/cli with the
# exam token Core put in its prompt. Every command must match the allow-list: front ports,
# VLANs (not 1), descriptions, access/trunk, portfast/bpduguard, logging buffered, errdisable
# recovery, and show/ping/traceroute. Never: Fa0 (management), vty, ACLs, users, AAA, SNMP, NTP,
# write/copy/reload/configure replace. The device account (noras-exam) is read from a 0600 file
# outside ~/.hermes; Hermes never sees it. After the exam Core restores the pre-exam config.
import secrets as _secrets
import shlex as _shlex
import tempfile as _tempfile
import threading as _threading
import time as _time

EXAM_SECRET = os.environ.get("NORAS_EXAM_SECRET", "/secrets/exam-device.json")
RESTORE_PORT = int(os.environ.get("NORAS_RESTORE_PORT", "8099"))
RESTORE_HOST = os.environ.get("NORAS_RESTORE_HOST", "192.168.100.1")
PRACTICAL = {"token": None, "until": 0.0, "devices": {}, "log": []}
_PRACTICAL_LOCK = _threading.Lock()
EXEC_OK = [re.compile(p, re.I) for p in (
    r"^show\s+\S[\w\s/.:-]*$", r"^ping\s+[\d.]+(\s+repeat\s+\d{1,3})?$", r"^traceroute\s+[\d.]+$")]
CONFIG_OK = [re.compile(p, re.I) for p in (
    r"^interface\s+(gi|gigabitethernet)\s*\d+/\d+/\d+$",
    r"^interface\s+range\s+(gi|gigabitethernet)\s*\d+/\d+/\d+\s*-\s*\d+$",
    r"^(no\s+)?description(\s+[\w .,:/()-]{1,80})?$", r"^(no\s+)?shutdown$",
    r"^(no\s+)?switchport(\s+mode\s+(access|trunk)|\s+access\s+vlan\s+\d{1,4}|"
    r"\s+trunk\s+allowed\s+vlan\s+[\d,-]{1,40})?$",
    r"^(no\s+)?vlan\s+(?!1$)\d{1,4}$", r"^name\s+[\w-]{1,32}$",
    r"^(no\s+)?spanning-tree\s+(portfast|bpduguard\s+enable)$",
    r"^(no\s+)?logging\s+buffered(\s+\d{4,7})?(\s+(debugging|informational|notifications|warnings|errors|[0-7]))?$",
    r"^(no\s+)?errdisable\s+recovery\s+(cause\s+[\w-]{2,30}|interval\s+\d{2,5})$",
    r"^(exit|end)$")]


def _allowed(mode: str, command: str) -> bool:
    rules = CONFIG_OK if mode == "config" else EXEC_OK
    return any(r.match(command.strip()) for r in rules)


def _ssh(ip: str, lines: list[str], timeout: int = 90) -> str:
    """Run lines on the device as the exam account (OpenSSH + SSH_ASKPASS: the password never
    appears on a command line or in this process's arguments)."""
    if not re.fullmatch(r"\d{1,3}(\.\d{1,3}){3}", ip):
        raise ValueError("bad device address")
    acct = json.load(open(EXAM_SECRET, encoding="utf-8"))
    with _tempfile.TemporaryDirectory() as tmp:
        askpass = os.path.join(tmp, "askpass")
        with open(askpass, "w") as f:
            f.write("#!/usr/bin/env python3\nimport json\n"
                    f"print(json.load(open({EXAM_SECRET!r}))['password'])\n")
        os.chmod(askpass, 0o700)
        env = dict(os.environ, SSH_ASKPASS=askpass, SSH_ASKPASS_REQUIRE="force", DISPLAY="none")
        cmd = ["ssh", "-tt", "-o", "BatchMode=no", "-o", "PubkeyAuthentication=no",
               "-o", "NumberOfPasswordPrompts=1", "-o", "StrictHostKeyChecking=accept-new",
               "-o", f"UserKnownHostsFile={tmp}/known_hosts", "-o", "ConnectTimeout=15",
               "-o", "KexAlgorithms=+diffie-hellman-group1-sha1", "-o", "HostKeyAlgorithms=+ssh-rsa",
               "-o", "PubkeyAcceptedAlgorithms=+ssh-rsa", "-o", "Ciphers=+aes128-cbc,aes256-cbc",
               f"{acct['username']}@{ip}"]
        out = subprocess.run(cmd, input="\n".join(lines) + "\n", capture_output=True, text=True,
                             timeout=timeout, env=env)
    return redact((out.stdout + out.stderr).replace("\r", ""))[-12000:]


def practical_cli(args: dict) -> dict:
    device, mode = str(args.get("device", "")), str(args.get("mode", "exec"))
    commands = [str(c).strip() for c in args.get("commands") or [] if str(c).strip()][:30]
    with _PRACTICAL_LOCK:
        ip = PRACTICAL["devices"].get(device)
    if ip is None:
        raise ValueError(f"device {device!r} is not part of this practical exam")
    if mode not in ("exec", "config") or not commands:
        raise ValueError("mode must be exec or config, with at least one command")
    refused = [c for c in commands if not _allowed(mode, c)]
    if refused:
        entry = {"at": _time.time(), "device": device, "mode": mode, "commands": commands, "refused": refused}
        PRACTICAL["log"].append(entry)
        return {"refused": refused, "why": "not on the practical-exam allow-list (management port, vty, "
                "ACLs, users, AAA, SNMP, NTP, saving and reloading are off limits)"}
    lines = ["terminal length 0"] + (["configure terminal"] + commands + ["end"] if mode == "config"
                                     else commands) + ["exit"]
    output = _ssh(ip, lines)
    PRACTICAL["log"].append({"at": _time.time(), "device": device, "mode": mode, "commands": commands,
                             "output": output[-4000:]})
    return {"device": device, "output": output}


def _serve_once(text: str, seconds: int = 120) -> str:
    """Serve `text` once on RESTORE_PORT under a random path; returns the URL for the switch."""
    import http.server
    path = "/" + _secrets.token_urlsafe(16) + ".cfg"
    body = text.encode()
    done = _threading.Event()

    class H(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != path:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            done.set()

        def log_message(self, *a):
            pass

    srv = http.server.HTTPServer(("0.0.0.0", RESTORE_PORT), H)
    srv.timeout = 1
    def loop():
        end = _time.time() + seconds
        while not done.is_set() and _time.time() < end:
            srv.handle_request()
        srv.server_close()
    _threading.Thread(target=loop, daemon=True).start()
    return f"http://{RESTORE_HOST}:{RESTORE_PORT}{path}"


def admin_action(path: str, args: dict) -> dict:
    if path == "/admin/practical/open":
        devices = {str(k): str(v) for k, v in (args.get("devices") or {}).items()}
        with _PRACTICAL_LOCK:
            PRACTICAL.update(token=_secrets.token_urlsafe(24), devices=devices, log=[],
                             until=_time.time() + 60 * max(1, min(int(args.get("minutes", 50)), 70)))
            return {"token": PRACTICAL["token"], "devices": sorted(devices)}
    if path == "/admin/practical/close":
        with _PRACTICAL_LOCK:
            log = list(PRACTICAL["log"])
            PRACTICAL.update(token=None, until=0.0, devices={})
        return {"log": log}
    if path == "/admin/device/show":     # Core's own checks (grading), exec allow-list only
        cmds = [c for c in args.get("commands") or [] if _allowed("exec", str(c))][:10]
        return {"output": _ssh(str(args.get("ip", "")), ["terminal length 0"] + cmds + ["exit"])}
    if path == "/admin/device/restore":
        url = _serve_once(str(args.get("config", "")))
        out = _ssh(str(args.get("ip", "")), ["terminal length 0", f"configure replace {url} force", "exit"],
                   timeout=240)
        return {"output": out[-6000:]}
    raise ValueError("unknown admin action")


TOOLS = {f.__name__: f for f in (learning_record, collect_context, get_host, get_interfaces, get_host_items,
                                 get_open_problems, get_recent_events, get_netbox_device,
                                 search_logs, get_device_config, get_config_changes,
                                 skill_catalog)}


class Handler(BaseHTTPRequestHandler):
    def _send(self, code, body):
        data = json.dumps(body, ensure_ascii=False, default=str).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self._send(200 if self.path == "/health" else 404, {"status": "ok"} if self.path == "/health" else {})

    def do_POST(self):
        auth = self.headers.get("Authorization", "")
        if self.path == "/exam/cli":   # Hermes, with the exam token, during the practical hour only
            with _PRACTICAL_LOCK:
                token, until = PRACTICAL["token"], PRACTICAL["until"]
            if not token or _time.time() > until or not hmac.compare_digest(auth, f"Bearer {token}"):
                return self._send(403, {"error": "the device tool is closed (only open during the practical exam)"})
            try:
                args = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length", 0)), 8192)) or b"{}")
                return self._send(200, practical_cli(args))
            except ValueError as exc:
                return self._send(400, {"error": str(exc)})
            except Exception as exc:
                return self._send(502, {"error": f"device command failed: {exc.__class__.__name__}"})
        if not TOKEN or not hmac.compare_digest(auth, f"Bearer {TOKEN}"):
            return self._send(401, {"error": "unauthorized"})
        if self.path.startswith("/admin/") and self.path != "/admin/delete_skill":
            if not ADMIN_TOKEN or not hmac.compare_digest(self.headers.get("X-Admin-Token", ""), ADMIN_TOKEN):
                return self._send(403, {"error": "admin token required"})
            try:
                args = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length", 0)), 262144)) or b"{}")
                return self._send(200, admin_action(self.path, args))
            except ValueError as exc:
                return self._send(400, {"error": str(exc)})
            except Exception as exc:
                return self._send(502, {"error": f"{exc.__class__.__name__}: {str(exc)[:200]}"})
        if self.path == "/admin/delete_skill":
            if not ADMIN_TOKEN or not hmac.compare_digest(self.headers.get("X-Admin-Token", ""), ADMIN_TOKEN):
                return self._send(403, {"error": "admin token required"})
            try:
                args = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length", 0)), 4096)) or b"{}")
                return self._send(200, delete_skill(str(args.get("name", "")), str(args.get("by", ""))[:128]))
            except ValueError as exc:
                return self._send(400, {"error": str(exc)})
            except Exception as exc:
                return self._send(502, {"error": f"delete failed: {exc.__class__.__name__}"})
        name = self.path.removeprefix("/tools/")
        if name not in TOOLS:
            return self._send(404, {"error": "unknown tool"})
        try:
            args = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length", 0)), 4096)) or b"{}")
            if not isinstance(args, dict):
                raise ValueError("arguments must be an object")
            result = TOOLS[name](args)
        except ValueError as exc:
            return self._send(400, {"error": str(exc)})
        except Exception as exc:
            return self._send(502, {"error": f"{name} failed: {exc.__class__.__name__}"})
        # Redact every string value (not the JSON text), so the answer stays valid JSON.
        text = json.dumps(redact_obj(result), ensure_ascii=False, default=str)
        if len(text) > MAX_CHARS:
            text = text[:MAX_CHARS] + " …[truncated]"
        self._send(200, {"tool": name, "result": text})

    def log_message(self, fmt, *a):  # no request bodies in logs
        print(f"{self.address_string()} {fmt % a}", flush=True)


if __name__ == "__main__":
    if not TOKEN:
        raise SystemExit("HERMES_TOOLS_TOKEN is not set")
    ThreadingHTTPServer(("0.0.0.0", 8650), Handler).serve_forever()
