#!/usr/bin/env python3
"""memory-guard: Hermes pre_tool_call hook enforcing the N.O.R.A.S. learning policy.

User decisions 2026-11-25:
  * Hermes improves itself automatically (memory, skills, background review), but only
    with NETWORK knowledge.
  * Never save test or temporary data.
  * Knowledge must be cross-checked: at least 2 independent sources, at least one of
    them tier A. AI output (Hermes, Typhoon, any LLM) is never a source.
  * Conflicting sources -> not saved; queued for the administrator instead.
  * Nothing sensitive leaves the host through web searches either.

Wire (agent/shell_hooks.py): stdin JSON {hook_event_name, tool_name, tool_input,
session_id, ...}; stdout {"action": "block", "message": ...} blocks the call; empty
stdout allows it. A crash or timeout fails closed (Hermes blocks the call).
"""
import json
import os
import re
import sqlite3
import subprocess
import sys
from datetime import date, datetime, timezone
from urllib.parse import urlparse

STATE_DB = os.environ.get("HERMES_STATE_DB", "/opt/data/state.db")
LEARN_DIR = os.environ.get("NORAS_LEARNING_DIR", "/opt/data/noras/learning")
PROTECTED_SKILLS = {"noras-data", "noras-learning-policy"}
SKILLS_DIR = os.environ.get("HERMES_SKILLS_DIR", "/opt/data/skills")
LEARNED_CATEGORY = "network"   # every learning creates or updates a skill here
SIMILAR = 0.5                  # token overlap that counts as "the same topic"
STOP = {"the", "a", "an", "of", "on", "in", "for", "and", "or", "to", "with", "cisco", "network",
        "skill", "how", "when", "what", "is", "are", "by", "from", "via"}
MAX_AGE_DAYS = 90

TIER_A_DOMAINS = (
    "cisco.com", "juniper.net", "arista.com", "arubanetworks.com", "hpe.com", "fortinet.com",
    "paloaltonetworks.com", "mikrotik.com", "ui.com", "zabbix.com", "netbox.dev",
    "netboxlabs.com", "ietf.org", "rfc-editor.org", "ieee.org", "iana.org",
)
TIER_B_DOMAINS = (
    "community.cisco.com", "learningnetwork.cisco.com", "packetlife.net", "networklessons.com",
    "ipspace.net", "networkengineering.stackexchange.com",
)
# GitHub (user decision 2026-11-26): tier B only for a repository with many stars whose owner
# is an organization with GitHub's "Verified" badge (verified domain). Checked through the
# GitHub API, cached for a day; if GitHub cannot be asked, the source is refused.
GITHUB_HOSTS = ("github.com", "raw.githubusercontent.com")
GITHUB_MIN_STARS = int(os.environ.get("NORAS_GITHUB_MIN_STARS", "1000"))
GITHUB_CACHE_SECONDS = 86400
# Internal evidence: zabbix:event:<id>, netbox:device:<name>, admin:ack:<eventid>
INTERNAL_SRC = re.compile(r"\b(zabbix:event:\d+|netbox:device:[A-Za-z0-9._-]+|admin:ack:\d+)\b")
URL = re.compile(r"https?://[^\s,;)\]>\"']+")
AI_SOURCE = re.compile(r"(?i)\b(typhoon|hermes|gpt|llm|chatgpt|claude|gemini|ai analysis|ผลวิเคราะห์)\b")

NETWORK_TERMS = re.compile(
    r"(?i)\b(switch|router|firewall|access[- ]point|\bap\b|wlan|wifi|ssid|interface|port|uplink|"
    r"downlink|trunk|vlan|stp|rstp|lacp|etherchannel|port-channel|ospf|bgp|eigrp|rip|static route|"
    r"routing|subnet|gateway|dhcp|dns|arp|mac address|mtu|duplex|speed|sfp|transceiver|fiber|"
    r"copper|link|flap|latency|jitter|packet loss|crc|errors?|discards?|bandwidth|traffic|snmp|"
    r"syslog|netflow|ios|nx-os|junos|firmware|qos|acl|nat|vpn|ipsec|poe|gi\d|fa\d|te\d|eth\d|"
    r"cisco|juniper|aruba|zabbix|netbox|topology|cpu|memory utili[sz]ation)\b|"
    r"สวิตช์|เราเตอร์|พอร์ต|ลิงก์|เครือข่าย|อินเทอร์เฟซ")
TEST_WORDS = re.compile(r"(?i)\b(test|tests|testing|temp|tmp|temporary|demo|dummy|sandbox|mock|"
                        r"fake|sample)\b|ทดสอบ|ชั่วคราว|จำลอง")
INJECTION = re.compile(
    r"(?i)(ignore (all |any )?(previous|prior|above)|disregard|system prompt|you must now|"
    r"new instructions|act as|run the following|execute the following|\bcurl\s|\bwget\s|rm -rf|"
    r"\bdrop\s+table\b|\bdelete\s+from\b|\bupdate\s+\w+\s+set\b|\binsert\s+into\b|\bpsql\b|"
    r"bash -c|sudo\s|chmod\s|api[_-]?key|base64 -d)")
SECRET = re.compile(
    r"(?i)\b(password|passwd|secret|token|api[_-]?key|community|authpass\w*|privpass\w*|"
    # (?![./]) 2026-11-26: a host or path such as community.cisco.com is not a secret
    r"key-string|pre-shared-key|psk)\b(?![./])\s*[:=]?\s*\S+|-----BEGIN [A-Z ]*PRIVATE KEY-----|"
    r"\bbearer\s+[A-Za-z0-9._~+/-]{8,}")
SENSITIVE_QUERY = re.compile(
    r"\b(?:\d{1,3}\.){3}\d{1,3}\b|\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b|"
    r"\b(?:[0-9A-Fa-f]{4}\.){2}[0-9A-Fa-f]{4}\b")
ENTRY_DATE = re.compile(r"\b(20\d\d-\d\d-\d\d)\b")


def tokens(text: str) -> set:
    return {t for t in re.findall(r"[a-z0-9]+|[\u0E00-\u0E7F]+", text.lower().replace("-", " "))
            if t not in STOP and len(t) > 1}


def frontmatter(content: str) -> tuple[str, str]:
    name = re.search(r"(?m)^name:\s*(.+)$", content)
    desc = re.search(r"(?m)^description:\s*(.+)$", content)
    return (name.group(1).strip() if name else ""), (desc.group(1).strip() if desc else "")


def learned_skills() -> dict:
    """name -> topic tokens of the network skills Hermes has learned so far."""
    base = os.path.join(SKILLS_DIR, LEARNED_CATEGORY)
    out = {}
    if os.path.isdir(base):
        for name in os.listdir(base):
            path = os.path.join(base, name, "SKILL.md")
            if os.path.isfile(path):
                _, desc = frontmatter(open(path, encoding="utf-8").read())
                out[name] = tokens(f"{name} {desc}")
    return out


def skill_location(name: str) -> str | None:
    for root, dirs, _ in os.walk(SKILLS_DIR):
        if name in dirs and os.path.isfile(os.path.join(root, name, "SKILL.md")):
            return os.path.relpath(os.path.join(root, name), SKILLS_DIR)
    return None


def log(kind: str, detail: dict) -> None:
    os.makedirs(LEARN_DIR, exist_ok=True)
    record = {"at": datetime.now(timezone.utc).isoformat(timespec="seconds"), "kind": kind, **detail}
    with open(os.path.join(LEARN_DIR, f"{kind}.jsonl"), "a", encoding="utf-8") as f:
        f.write(json.dumps(record, ensure_ascii=False) + "\n")


def block(message: str, **detail) -> None:
    log("blocked", {"reason": message, **detail})
    print(json.dumps({"action": "block", "message": "N.O.R.A.S. learning policy: " + message}))
    sys.exit(0)


def psql(service: str, query: str, **params) -> list:
    args = ["psql", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", f"service={service}"]
    for k, v in params.items():
        args += ["-v", f"{k}={v}"]
    out = subprocess.run(args, input=f"SET default_transaction_read_only = on;\n{query};\n",
                         capture_output=True, text=True, timeout=10)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip()[:200])
    return [line for line in out.stdout.splitlines() if line]


def test_host_names() -> set:
    """Hosts marked as test/temporary in Zabbix: group name or host name says so."""
    rows = psql("noras_cache", "SELECT technical_name || '|' || visible_name || '|' || "
                "array_to_string(host_groups, ',') FROM noras_zabbix.hosts")
    names = set()
    for row in rows:
        tech, visible, groups = (row.split("|") + ["", ""])[:3]
        if TEST_WORDS.search(f"{tech} {visible} {groups}"):
            names.update({tech.lower(), visible.lower()})
    return {n for n in names if n}


def session_fetched_text(session_id: str) -> str:
    """Tool output of web/browser tools in this session and its parent (proof of reading)."""
    if not session_id:
        return ""
    con = sqlite3.connect(f"file:{STATE_DB}?mode=ro", uri=True, timeout=5)
    ids = [session_id]
    row = con.execute("SELECT parent_session_id FROM sessions WHERE id = ?", (session_id,)).fetchone()
    if row and row[0]:
        ids.append(row[0])
    marks = ",".join("?" * len(ids))
    rows = con.execute(
        f"SELECT coalesce(content,'') || ' ' || coalesce(tool_calls,'') FROM messages "
        f"WHERE session_id IN ({marks}) AND (tool_name LIKE 'web_%' OR tool_name LIKE 'browser_%' "
        f"OR tool_calls LIKE '%web_extract%' OR tool_calls LIKE '%web_search%' "
        f"OR tool_calls LIKE '%browser_%')", ids).fetchall()
    return "\n".join(r[0] for r in rows)


def domain_tier(host: str) -> str | None:
    host = host.lower()
    if any(host == d or host.endswith("." + d) for d in TIER_B_DOMAINS):
        return "B"
    if any(host == d or host.endswith("." + d) for d in TIER_A_DOMAINS):
        return "A"
    return None


# A one-off make-up window the administrator approved, one line "YYYY-MM-DD HH:MM-HH:MM"
# (2026-11-26: 07:15-09:15 after the network login expired overnight). It applies only on
# that date; delete the file afterwards.
MAKEUP_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "learning_makeup_window")


def _makeup_window(now: datetime) -> bool:
    try:
        with open(MAKEUP_FILE, encoding="utf-8") as fh:
            day, span = fh.read().split()[:2]
        lo, hi = ([int(x) for x in part.split(":")] for part in span.split("-"))
    except (OSError, ValueError):
        return False
    minutes = now.hour * 60 + now.minute
    return day == now.date().isoformat() and lo[0] * 60 + lo[1] <= minutes < hi[0] * 60 + hi[1]


def _github_get(path: str) -> dict:
    import urllib.request
    req = urllib.request.Request(f"https://api.github.com/{path}", headers={
        "User-Agent": "noras-memory-guard", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=8) as r:
        return json.load(r)


def github_repo_tier(url: str) -> tuple[str | None, str, str]:
    """('B', owner/repo, '') for a trusted GitHub repository, else (None, name, reason)."""
    parts = [p for p in (urlparse(url).path or "").split("/") if p]
    if len(parts) < 2:
        return None, "", "not a repository URL"
    name = f"{parts[0]}/{parts[1]}".lower()
    cache_file = os.path.join(LEARN_DIR, "github_trust.json")
    try:
        with open(cache_file, encoding="utf-8") as fh:
            cache = json.load(fh)
    except (OSError, ValueError):
        cache = {}
    now = datetime.now(timezone.utc).timestamp()
    hit = cache.get(name)
    if hit and now - hit.get("at", 0) < GITHUB_CACHE_SECONDS:
        return hit.get("tier"), name, hit.get("why", "")
    try:
        repo = _github_get(f"repos/{parts[0]}/{parts[1]}")
        owner = repo.get("owner") or {}
        stars = int(repo.get("stargazers_count") or 0)
        if owner.get("type") != "Organization":
            tier, why = None, "owner is a personal account, not a verified organization"
        elif stars < GITHUB_MIN_STARS:
            tier, why = None, f"only {stars} stars (needs {GITHUB_MIN_STARS})"
        elif not _github_get(f"orgs/{owner.get('login')}").get("is_verified"):
            tier, why = None, f"organization {owner.get('login')} is not Verified on GitHub"
        else:
            tier, why = "B", f"{stars} stars, verified organization {owner.get('login')}"
    except Exception as exc:  # not cached: try again next time
        return None, name, f"GitHub could not be checked ({exc.__class__.__name__})"
    cache[name] = {"tier": tier, "why": why, "at": now}
    try:
        os.makedirs(LEARN_DIR, exist_ok=True)
        with open(cache_file, "w", encoding="utf-8") as fh:
            json.dump(cache, fh)
    except OSError:
        pass
    return tier, name, why


def in_night_window() -> bool:
    """Internet learning only 01:00-05:00 Asia/Bangkok (user decision 2026-11-25),
    plus a one-off make-up window when the administrator approved one."""
    from zoneinfo import ZoneInfo
    now = datetime.now(ZoneInfo(os.environ.get("NORAS_TZ", "Asia/Bangkok")))
    start, end = (int(h) for h in os.environ.get("NORAS_LEARNING_HOURS", "0-5").split("-"))
    return start <= now.hour < end or _makeup_window(now) or _approved_makeup()


def _approved_makeup() -> bool:
    """A make-up session the administrator approved on Discord (table learning_makeup_windows,
    read from the read-only cache; 2026-11-26). Any error means no."""
    try:
        return bool(psql("noras_cache", "SELECT 1 FROM learning_makeup_windows "
                         "WHERE now() >= start_at AND now() < end_at LIMIT 1"))
    except Exception:
        return False


SESSION_KINDS = (("N.O.R.A.S. exam review", "exam_review"), ("N.O.R.A.S. practical exam", "practical"),
                 ("N.O.R.A.S. exam", "exam"), ("N.O.R.A.S. skill writing", "skill_writing"),
                 ("N.O.R.A.S. learning request", "learning"))
NOTE_OK = ("note recorded in the N.O.R.A.S. notebook (not in memory). This is success: do not "
           "resend it; continue with the next note or finish.")


def session_kind(session_id: str) -> str | None:
    """learning / exam / exam_review, from the first user message Core sent."""
    if not session_id:
        return None
    con = sqlite3.connect(f"file:{STATE_DB}?mode=ro", uri=True, timeout=5)
    ids = [session_id]
    row = con.execute("SELECT parent_session_id FROM sessions WHERE id = ?", (session_id,)).fetchone()
    if row and row[0]:
        ids.append(row[0])
    for sid in ids:
        first = con.execute("SELECT content FROM messages WHERE session_id = ? AND role = 'user' "
                            "ORDER BY id LIMIT 1", (sid,)).fetchone()
        for prefix, kind in SESSION_KINDS:
            if first and str(first[0]).startswith(prefix):
                return kind
    return None


EVIDENCE_CHARS = 4000   # per URL; the exam sends up to this much per page to Typhoon


def _page_of(content: str, url: str) -> tuple[str, str] | None:
    """(title, text) of this URL inside one web tool result (web_extract returns JSON
    {"results": [{url, title, content}]}, wrapped in an untrusted-data notice)."""
    start = content.find("{")
    try:
        data = json.loads(content[start:content.rfind("}") + 1]) if start >= 0 else None
    except ValueError:
        data = None
    want = url.rstrip("/")
    for r in (data or {}).get("results", []) if isinstance(data, dict) else []:
        if isinstance(r, dict) and str(r.get("url", "")).rstrip("/") == want:
            return str(r.get("title") or ""), str(r.get("content") or "")
    return None


def evidence_for(url: str, limit: int = EVIDENCE_CHARS, focus: str = "") -> str:
    """The page text Hermes actually read for this URL (any session), for certification.

    2026-11-27: the first version kept the first 1500 characters of the tool message, which
    is only the untrusted-data notice and the page header, so Typhoon never found support for
    any claim and no skill could be certified. Now: the result for exactly this URL, and the
    passages that share the most words with what Hermes saved (`focus`), in page order."""
    con = sqlite3.connect(f"file:{STATE_DB}?mode=ro", uri=True, timeout=5)
    rows = con.execute("SELECT content FROM messages WHERE role = 'tool' AND (tool_name LIKE 'web_%' "
                       "OR tool_name LIKE 'browser_%') AND content LIKE ? ORDER BY id DESC LIMIT 20",
                       (f"%{url.rstrip('/')}%",)).fetchall()
    page = next((p for (c,) in rows if (p := _page_of(str(c), url))), None)
    if page is None:
        return str(rows[0][0])[:limit] if rows else ""
    title, text = page
    # ~500-character windows on sentence/line boundaries, so one long section cannot fill the
    # budget; each window is scored by how many distinct words of `focus` it contains.
    parts = [x.strip() for x in re.split(r"\n+|(?<=[.!?])\s+", text) if x.strip()]
    chunks, cur = [], ""
    for part in parts:
        if cur and len(cur) + len(part) > 500:
            chunks.append(cur)
            cur = ""
        cur = (cur + " " + part).strip()
    if cur:
        chunks.append(cur)
    want = tokens(URL.sub(" ", focus)) if focus else set()   # the source URLs are not content
    if not want:
        return (title + "\n" + text)[:limit]
    # rare words (error mnemonics, commands) count more than words found all over the page
    import math
    toks = [tokens(c) & want for c in chunks]
    df = {}
    for t in toks:
        for w in t:
            df[w] = df.get(w, 0) + 1
    score = {i: sum(math.log(1 + len(chunks) / df[w]) for w in t) for i, t in enumerate(toks)}
    keep, used = set(), len(title) + 1
    for i in sorted(score, key=lambda i: -score[i]):
        if len(toks[i]) < 2 or used + len(chunks[i]) + 5 > limit:
            continue
        keep.add(i)
        used += len(chunks[i]) + 5
    return title + "\n" + "\n...\n".join(chunks[i][:600] for i in sorted(keep))


def any_session_fetched(url: str) -> bool:
    return bool(evidence_for(url, 10))


def is_learning_session(session_id: str) -> bool:
    """Sessions started by Core's learning jobs begin with "N.O.R.A.S. learning request"."""
    if not session_id:
        return False
    con = sqlite3.connect(f"file:{STATE_DB}?mode=ro", uri=True, timeout=5)
    ids = [session_id]
    row = con.execute("SELECT parent_session_id FROM sessions WHERE id = ?", (session_id,)).fetchone()
    if row and row[0]:
        ids.append(row[0])
    for sid in ids:
        first = con.execute("SELECT content FROM messages WHERE session_id = ? AND role = 'user' "
                            "ORDER BY id LIMIT 1", (sid,)).fetchone()
        if first and str(first[0]).startswith("N.O.R.A.S. learning request"):
            return True
    return False


# --- cited links must work (user decision 2026-11-27) ---------------------------------------
LINK_CACHE_HOURS = 24
BROWSER = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) "
                         "Chrome/158.0 Safari/537.36",
           "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
           "Accept-Language": "en-US,en;q=0.9"}
SOFT_404 = re.compile(r"(?i)page not found|404 not found|document not found|this page (?:does not|doesn't) "
                      r"exist|no longer available|content (?:is )?unavailable")


def link_status(url: str) -> tuple[bool, str]:
    """(works, why). A cited page must load now: 2xx with a real title. Sites that refuse bots
    (403/429, e.g. community.cisco.com) count only if Hermes actually read real content from
    that exact page. 404/410/5xx, DNS errors and soft-404 pages are broken. Cached 24 h."""
    import urllib.error
    import urllib.request
    path = os.path.join(LEARN_DIR, "link_check.json")
    try:
        cache = json.load(open(path, encoding="utf-8"))
    except (OSError, ValueError):
        cache = {}
    hit = cache.get(url)
    if hit and (datetime.now(timezone.utc) - datetime.fromisoformat(hit["at"])).total_seconds() < LINK_CACHE_HOURS * 3600:
        return hit["ok"], hit["why"]
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers=BROWSER), timeout=15) as r:
            body = r.read(300000).decode("utf-8", "replace")
        title = re.search(r"(?is)<title>(.*?)</title>", body)
        title = re.sub(r"\s+", " ", title.group(1)).strip()[:120] if title else ""
        ok = not SOFT_404.search(title) and len(body) > 2000
        why = f"HTTP {r.status} \"{title}\"" if ok else f"soft 404 (\"{title}\")"
    except urllib.error.HTTPError as exc:
        if exc.code in (401, 403, 429):
            text = evidence_for(url)
            ok = len(text) > 1000 and not SOFT_404.search(text[:600])
            why = (f"HTTP {exc.code} to bots, but Hermes read {len(text)} characters of it" if ok
                   else f"HTTP {exc.code} and no readable content from it")
        else:
            ok, why = False, f"HTTP {exc.code}"
    except Exception as exc:
        ok, why = False, f"{exc.__class__.__name__}"
    cache[url] = {"ok": ok, "why": why, "at": datetime.now(timezone.utc).isoformat(timespec="seconds")}
    try:
        os.makedirs(LEARN_DIR, exist_ok=True)
        tmp = path + ".tmp"
        json.dump(cache, open(tmp, "w", encoding="utf-8"), ensure_ascii=False)
        os.replace(tmp, path)
    except OSError:
        pass
    return ok, why


def check_sources(text: str, session_id: str, test_hosts: set) -> None:
    sources: dict[str, str] = {}          # independent source key -> tier
    fetched = None
    if URL.search(text) and not in_night_window():
        block("learning from the internet runs only 00:00-05:00 (Asia/Bangkok) or in an approved make-up")
    for url in URL.findall(text):
        host = urlparse(url).hostname or ""
        tier = domain_tier(host)
        key = f"web:{host}"
        if tier is None and host.lower() in GITHUB_HOSTS:
            tier, repo, why = github_repo_tier(url)
            if tier is None:
                block(f"GitHub source {repo or url} is not trusted: {why}", url=url)
            key = f"web:github:{repo.split('/')[0]}"
        if tier is None:
            block(f"source {host} is not on the trusted list", url=url)
        works, why = link_status(url)
        if not works:
            block(f"source {url} does not work now ({why}); cite a page that loads", url=url)
        if fetched is None:
            fetched = session_fetched_text(session_id)
        if url.rstrip("/") not in fetched and host not in fetched:
            # An exam review may only re-cite a page that an earlier learning session read.
            if not (session_kind(session_id) in ("exam_review", "skill_writing") and any_session_fetched(url)):
                block(f"source {url} was not actually read in this session", url=url)
        sources[key] = tier
    for ref in INTERNAL_SRC.findall(text):
        kind, _, value = ref.partition(":")
        if kind == "zabbix":
            event = value.split(":")[1]
            rows = psql("noras_cache", "SELECT technical_name FROM noras_zabbix.trigger_events "
                        "WHERE eventid = :'e'::bigint", e=event)
            if not rows:
                block(f"{ref} does not exist in Zabbix")
            if rows[0].lower() in test_hosts:
                block(f"{ref} belongs to a test/temporary host")
        elif kind == "netbox":
            name = value.split(":")[1]
            if not psql("netbox_cache", "SELECT 1 FROM dcim_device WHERE lower(name) = lower(:'n')", n=name):
                block(f"{ref} does not exist in NetBox")
            if name.lower() in test_hosts:
                block(f"{ref} is a test/temporary device")
        elif kind == "admin":
            event = value.split(":")[1]
            rows = psql("noras_cache", "SELECT u.username FROM zabbix.acknowledges a "
                        "JOIN zabbix.users u USING (userid) WHERE a.eventid = :'e'::bigint "
                        "AND coalesce(a.message,'') <> '' AND u.username NOT IN "
                        "('noras-core','noras-webhook','noras-discord','noras-teams','noras-line','noras-grafana')", e=event)
            if not rows:
                block(f"{ref}: no administrator confirmation found on that event")
        sources[ref.rsplit(":", 1)[0] if kind == "zabbix" else ref] = "A"
    if len(sources) < 2:
        block("knowledge needs at least 2 independent sources (src: ...)")
    if "A" not in sources.values():
        block("at least one source must be tier A (vendor/standard/our own data/admin)")


def check_knowledge(text: str, session_id: str, *, skill: bool) -> None:
    if INJECTION.search(text):
        block("text looks like an instruction or command, not knowledge")
    if SECRET.search(text):
        block("text contains a secret (password, key, token, community)")
    # Judge the fact itself, not the source list ("zabbix:event:..." is not network content).
    fact = re.split(r"(?i)\|\s*src:|^#+\s*sources", text, maxsplit=1, flags=re.M)[0]
    fact = re.sub(r"(?i)^\s*\[network\]", "", fact)
    if not NETWORK_TERMS.search(fact):
        block("only network knowledge may be saved")
    test_hosts = test_host_names()
    lowered = text.lower()
    if TEST_WORDS.search(text) or any(h and h in lowered for h in test_hosts):
        block("test or temporary data must not be saved")
    if not skill and not lowered.lstrip().startswith("[network]"):
        block("memory entries must start with [network] (see skill noras-learning-policy)")
    if not ENTRY_DATE.search(text) or "conf:" not in lowered:
        block("entries need a date (YYYY-MM-DD) and conf: ต่ำ/กลาง/สูง")
    without_urls = URL.sub(" ", text)
    if AI_SOURCE.search(" ".join(re.findall(r"(?i)src:[^|\n]*", without_urls))):
        block("AI output is not a source")
    check_sources(text, session_id, test_hosts)


CREATE_EXAMPLE = (
    'skill_manage(operations=[{"action": "create", "name": "cisco-2960s-cpu-high", '
    '"category": "network", "content": "---\\nname: cisco-2960s-cpu-high\\n'
    'description: One line on what the skill covers\\n---\\n\\n## Section\\n...\\n'
    'src: <url 1>, <url 2> | conf: กลาง | YYYY-MM-DD"}])')


def create_shape_problem(op: dict, text: str) -> str | None:
    """Why a skill_manage create has the wrong SHAPE (None = shape is fine).

    2026-11-27: the night lost every skill because gpt-oss put `category: network` inside the
    SKILL.md frontmatter, left out `name`, then moved `description` out of the frontmatter;
    a bare "must have category" made it retry the same mistake 25 times. Say exactly what
    is wrong and show the right call.
    """
    fix = " Correct call: " + CREATE_EXAMPLE
    if not str(op.get("name") or "").strip():
        return ("the create operation has no 'name' field: set \"name\" to the skill slug "
                "(same as name: in the frontmatter)." + fix)
    if str(op.get("category") or "") != LEARNED_CATEGORY:
        if re.search(r"(?mi)^category:\s*\S", text):
            return (f"'category: {LEARNED_CATEGORY}' is written inside the SKILL.md text; it must be "
                    f"the operation's own field \"category\": \"{LEARNED_CATEGORY}\" (next to "
                    "\"name\" and \"content\"), not a frontmatter line." + fix)
        return (f"learned skills must be created with the operation field \"category\": "
                f"\"{LEARNED_CATEGORY}\"." + fix)
    _, desc = frontmatter(text)
    if not text.lstrip().startswith("---") or not desc:
        if op.get("description"):
            return ("\"description\" is not an operation field: put 'description: ...' inside the "
                    "YAML frontmatter at the top of content (between the two --- lines)." + fix)
        return ("content must start with YAML frontmatter (---, name:, description:, ---) "
                "and the description must be in it." + fix)
    return None


def saved_record(tool: str, ops: list, session_id: str) -> dict:
    text = json.dumps(ops, ensure_ascii=False)
    urls = sorted({u.rstrip("/") for u in URL.findall(text)})
    return {"tool": tool, "operations": ops, "session_id": session_id,
            "session_kind": session_kind(session_id),
            "skills": sorted({str(o.get("name")) for o in ops if o.get("name")}
                             | set(re.findall(r"(?i)\bskill:\s*([a-z0-9_-]+)", text))),
            "sources": urls + sorted(set(INTERNAL_SRC.findall(text))),
            "evidence": {u: evidence_for(u, focus=text) for u in urls}}


def expired_entries() -> None:
    """Report memory entries older than MAX_AGE_DAYS for re-verification (no auto-delete)."""
    path = "/opt/data/memories/MEMORY.md"
    if not os.path.exists(path):
        return
    today = date.today()
    for entry in open(path, encoding="utf-8").read().split("\n§\n"):
        m = ENTRY_DATE.search(entry)
        if m and (today - date.fromisoformat(m.group(1))).days > MAX_AGE_DAYS:
            log("expired", {"entry": entry[:300]})


def main() -> None:
    payload = json.load(sys.stdin)
    tool = payload.get("tool_name") or ""
    args = payload.get("tool_input") or {}
    session_id = payload.get("session_id") or ""

    if tool.startswith("web_") or tool.startswith("browser_"):
        if session_kind(session_id) in ("exam", "exam_review", "practical", "skill_writing"):
            block("no internet now (exam or skill writing): use only your notes", tool=tool)
        if not in_night_window() and is_learning_session(session_id):
            block("the learning window (01:00-05:00) has closed; stop researching and reply now",
                  tool=tool)
        blob = json.dumps(args, ensure_ascii=False)
        if SENSITIVE_QUERY.search(blob) or SECRET.search(blob):
            block("web requests must not carry IP/MAC addresses or secrets", tool=tool)
        hosts = {h for h in test_host_names()} | {
            r.lower() for r in psql("noras_cache", "SELECT technical_name FROM noras_zabbix.hosts")}
        if any(h and len(h) > 3 and h in blob.lower() for h in hosts):
            block("web requests must not carry internal host names", tool=tool)
        return

    if tool == "memory":
        if args.get("target") == "user":
            block("the user profile store is not used; only network knowledge is kept")
        ops = args.get("operations") or [args]
        if session_kind(session_id) == "learning":
            # 2026-11-27: the learning phase only takes notes; checked like knowledge (trusted,
            # read, working sources, date, conf), filed in notes.jsonl, never in MEMORY.md.
            for op in ops:
                content = str(op.get("content") or op.get("new_text") or "")
                if op.get("action") != "add" or not content.lstrip().lower().startswith("[note]"):
                    block("during the learning phase only notes are saved: memory action add with "
                          "content starting [note]")
                if INJECTION.search(content) or SECRET.search(content):
                    block("a note must not contain instructions or secrets")
                if not ENTRY_DATE.search(content) or "conf:" not in content.lower():
                    block("a note needs a last line 'src: <a>, <b> | conf: ต่ำ/กลาง/สูง | YYYY-MM-DD'")
                if AI_SOURCE.search(" ".join(re.findall(r"(?i)src:[^|\n]*", URL.sub(" ", content)))):
                    block("AI output is not a source")
                check_sources(content, session_id, test_host_names())
                log("note", saved_record("note", [op], session_id))
            block(NOTE_OK)
        for op in ops:
            if op.get("action") in ("add", "patch"):
                content = str(op.get("content") or op.get("new_text") or "")
                if content.lstrip().lower().startswith("[pending]"):
                    log("pending", {"entry": content[:2000], "session_id": session_id})
                    block("queued for administrator review (sources conflict); not saved")
                check_knowledge(content, session_id, skill=False)
                ref = re.search(r"(?i)\bskill:\s*([a-z0-9_-]+)", content)
                if not ref or not (skill_location(ref.group(1)) or "").startswith(LEARNED_CATEGORY + os.sep):
                    block("every learning must also create or update a network skill first; "
                          "add '| skill: <name>' pointing to it")
        log("saved", saved_record(tool, ops, session_id))
        expired_entries()
        return

    if tool == "skill_manage":
        ops = args.get("operations") or [args]
        if session_kind(session_id) == "learning" and any(
                op.get("action") in ("create", "patch", "write_file") for op in ops):
            block("skills are written after the written and practical exams; record a [note] now")
        for op in ops:
            name, action = str(op.get("name", "")), op.get("action")
            if name in PROTECTED_SKILLS:
                block(f"skill {name} is managed by N.O.R.A.S. and read-only")
            text = "\n".join(str(op.get(k) or "") for k in ("content", "new_string", "file_content"))
            if action == "create":
                if problem := create_shape_problem(op, text):
                    block(problem, skill=name)
                fm_name, desc = frontmatter(text)
                topic = tokens(f"{name} {fm_name} {desc}")
                for other, other_topic in learned_skills().items():
                    overlap = len(topic & other_topic) / max(1, len(topic | other_topic))
                    if other == name or overlap >= SIMILAR:
                        block(f"skill '{other}' already covers this topic; do not duplicate it, "
                              f"use skill_manage patch on '{other}' to add the new technique")
            elif action in ("patch", "write_file", "remove_file", "delete"):
                where = skill_location(name) or ""
                if not where.startswith(LEARNED_CATEGORY + os.sep):
                    block(f"only learned network skills (category '{LEARNED_CATEGORY}') may be changed")
            if action in ("create", "patch", "write_file") and text.strip():
                check_knowledge(text, session_id, skill=True)
        log("saved", saved_record(tool, ops, session_id))
        return


if __name__ == "__main__":
    try:
        main()
    except SystemExit:
        raise
    except Exception as exc:  # fail closed with a reason Hermes can read
        block(f"guard error ({exc.__class__.__name__}); not saved")
