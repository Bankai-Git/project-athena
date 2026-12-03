"""Script check of tool results before they go to the external AI (user decision 2026-11-25).

The local GPT reviews only the first context. Tool results requested by the external AI
are checked here by code instead, under the rule that no sensitive data goes out:

* Only allow-listed fields per tool are kept. Every other field is dropped, for example
  serial numbers, descriptions and primary IPs.
* Every string is redacted (credentials, keys, tokens, SNMP) and identifiers are masked
  (IPv4, IPv6, MAC addresses).
* Log lines are limited in number and length, and lines that look like configuration
  with credentials are dropped.
* Anything that cannot be parsed is not sent.

Sensitive data, as defined for N.O.R.A.S.: passwords and secrets, keys and tokens, SNMP
community and v3 credentials, private keys, IP and MAC addresses, and serial numbers.
"""

import json
import re
from typing import Any

from app.analysis.redact import redact

_IPV4 = re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}(?:/\d{1,2})?\b")
_MAC = re.compile(r"\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b|\b(?:[0-9A-Fa-f]{4}\.){2}[0-9A-Fa-f]{4}\b")
_IPV6_CANDIDATE = re.compile(r"(?<![\w:])(?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4}(?:/\d{1,3})?(?![\w:])")
_CONFIG_LINE = re.compile(r"(?i)\b(username|password|secret|snmp-server|crypto|key-string|"
                          r"pre-shared|community|tacacs|radius-server|aaa)\b")

MAX_STRING = 200
MAX_LOG_LINES = 20

# tool -> fields that may leave the host (everything else is dropped)
ALLOWED_FIELDS: dict[str, set[str]] = {
    "get_host_items": {"name", "key_", "value", "units", "collected_at", "state", "error"},
    "get_interfaces": {"interface_type", "port", "availability", "error"},
    "get_open_problems": {"started_at", "name", "severity_name", "acknowledged"},
    "get_recent_events": {"occurred_at", "status", "name", "severity"},
    "get_netbox_device": {"status", "site", "role", "device_type", "note"},
    "search_logs": {"window_minutes", "lines", "note"},
    "get_config_changes": {"changes", "latest_diff", "note"},
    "get_device_config": {"backed_up", "config", "note"},
}
MAX_CONFIG_LINES = 150
MAX_DIFF_LINES = 60


def _config_lines(text: str, diff: bool = False) -> list[str]:
    """Config or diff lines safe to send: no '!' comments (Oxidized's header carries serial
    numbers), no credential/SNMP/AAA lines, addresses masked."""
    out = []
    for line in str(text).splitlines():
        body = line[1:] if diff and line[:1] in "+- " and not line.startswith("@@") else line
        if not body.strip() or body.lstrip().startswith("!") or _CONFIG_LINE.search(body):
            continue
        out.append(_clean(line))
    return out[:MAX_DIFF_LINES if diff else MAX_CONFIG_LINES]


def _ipv6(match: re.Match) -> str:
    text = match.group(0)
    # times such as 08:40:37 have two colons and no "::"; real IPv6 has "::" or 5+ colons
    return "[IP]" if "::" in text or text.count(":") >= 5 else text


def mask(text: str) -> str:
    """Redact credentials and mask network identifiers in free text."""
    text = redact(text)
    text = _MAC.sub("[MAC]", text)
    text = _IPV4.sub("[IP]", text)
    return _IPV6_CANDIDATE.sub(_ipv6, text)


def _clean(value: Any) -> Any:
    if isinstance(value, str):
        value = mask(value)
        return value if len(value) <= MAX_STRING else value[:MAX_STRING] + "…"
    if isinstance(value, (int, float, bool)) or value is None:
        return value
    return mask(json.dumps(value, ensure_ascii=False))[:MAX_STRING]


def sanitize_tool_result(name: str, text: str) -> str:
    """Return a JSON string that is safe to send out, or a note that nothing is sent."""
    allowed = ALLOWED_FIELDS.get(name)
    if allowed is None:
        return json.dumps({"error": "tool not allowed"})
    try:
        data = json.loads(text)
    except ValueError:
        return json.dumps({"note": "result withheld: could not be checked"})
    if isinstance(data, dict) and set(data) == {"error"}:
        return json.dumps({"error": _clean(data["error"])})
    rows = data if isinstance(data, list) else [data]
    out = []
    for row in rows[:40]:
        if not isinstance(row, dict):
            continue
        special = {"lines", "changes", "latest_diff", "config", "backed_up"}
        kept = {k: _clean(v) for k, v in row.items() if k in allowed and k not in special}
        if name == "get_config_changes":
            kept["changes"] = [{k: _clean(v) for k, v in c.items() if k in {"at", "by", "what"}}
                               for c in (row.get("changes") or [])[:5] if isinstance(c, dict)]
            if row.get("latest_diff"):
                kept["latest_diff"] = _config_lines(row["latest_diff"], diff=True)
        if name == "get_device_config":
            if isinstance(row.get("backed_up"), dict):
                kept["backed_up"] = {k: _clean(v) for k, v in row["backed_up"].items()
                                     if k in {"at", "by", "what"}}
            if row.get("config"):
                kept["config"] = "\n".join(_config_lines(row["config"]))
        if name == "search_logs" and isinstance(row.get("lines"), list):
            lines = [str(line) for line in row["lines"] if not _CONFIG_LINE.search(str(line))]
            kept["lines"] = [_clean(line) for line in lines[:MAX_LOG_LINES]]
        out.append(kept)
    return json.dumps(out if isinstance(data, list) else (out[0] if out else {}), ensure_ascii=False)
