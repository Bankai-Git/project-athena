#!/usr/bin/env python3
"""Watch the 2026-12-04 08:00-13:00 make-up (first run of Typhoon's supervision). Appends one line per
change to watch.log next to this file. Never opens Hermes' state.db (2026-12-04 WAL incident)."""
import json, os, subprocess, time, datetime as dt
HERE = os.path.dirname(os.path.abspath(__file__)); LOG = os.path.join(HERE, "watch.log")
BKK = dt.timezone(dt.timedelta(hours=7))
START = dt.datetime(2026, 12, 4, 8, 0, tzinfo=BKK); END = START + dt.timedelta(hours=5, minutes=30)
LEARN = os.path.expanduser("~/.hermes/noras/learning")
D = ["docker", "--context", "desktop-linux"]
def now(): return dt.datetime.now(BKK)
def log(kind, msg):
    with open(LOG, "a") as f: f.write(f"{now():%H:%M:%S} [{kind}] {msg}\n")
def sh(a, t=60):
    try: return subprocess.run(a, capture_output=True, text=True, timeout=t).stdout
    except Exception as e: return f"ERR {e}"
def psql(sql):
    return sh(D + ["exec", "-i", "noras-postgres", "sh", "-c", 'psql -U "$POSTGRES_USER" -d noras -At -F" | "'], 60) if False else \
        subprocess.run(D + ["exec", "-i", "noras-postgres", "sh", "-c", 'psql -U "$POSTGRES_USER" -d noras -At -F" | "'], input=sql, capture_output=True, text=True, timeout=60).stdout.strip()
S = START.isoformat()
QUERIES = {
 "topic": f"SELECT topic_key, status, coalesce(supervision->>'vet',''), left(coalesce(result, error, ''), 200) FROM learning_topics WHERE requested_at >= '{S}' ORDER BY requested_at;",
 "run": "SELECT purpose FROM hermes_runs ORDER BY started_at;",
 "plan": "SELECT parent_key, status, jsonb_array_length(subtopics) FROM learning.topic_plans ORDER BY created_at;",
 "exam": f"SELECT status, questions, correct, certified, details->>'guessed', left(coalesce(error,''),200) FROM learning_exams WHERE started_at >= '{S}';",
 "appeal": f"SELECT note, status, record->>'appeals', left(record->>'weaknesses',200) FROM learning.cert_appeals WHERE updated_at >= '{S}' ORDER BY note;",
 "pause": f"SELECT to_char(started_at AT TIME ZONE 'Asia/Bangkok','HH24:MI') || '+' || round(extract(epoch FROM ended_at-started_at)/60) || 'm' FROM learning_pauses WHERE started_at >= '{S}';",
 "practical": f"SELECT status, left(coalesce(details::text,''), 300) FROM learning.practical_exams WHERE started_at >= '{S}';",
}
seen = {}; offsets = {}; since = {"core": None, "hermes": None}; watch_seen = set()
for f in os.listdir(LEARN):
    if f.endswith(".jsonl"): offsets[f] = os.path.getsize(os.path.join(LEARN, f))
log("start", f"watcher up; make-up {START:%H:%M}-{END:%H:%M}")
while now() < START - dt.timedelta(minutes=2): time.sleep(30)
t0 = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"); since["core"] = since["hermes"] = t0
while now() < END:
    for k, q in QUERIES.items():
        v = psql(q)
        if seen.get(k) != v:
            seen[k] = v; log(k, v.replace("\n", " || ") or "(none)")
    rows = psql(f"SELECT watch_id, kind, steered, left(verdict::text, 400) FROM learning.topic_watch WHERE at >= '{S}' ORDER BY at;")
    for line in rows.splitlines():
        wid = line.split(" | ")[0]
        if wid not in watch_seen:
            watch_seen.add(wid); log("watch", line[39:])
    for f in sorted(os.listdir(LEARN)):
        if not f.endswith(".jsonl"): continue
        p = os.path.join(LEARN, f); size = os.path.getsize(p); off = offsets.get(f, 0)
        if size > off:
            with open(p) as fh:
                fh.seek(off)
                for l in fh:
                    try: r = json.loads(l)
                    except Exception: continue
                    if f == "blocked.jsonl": log("blocked", r.get("reason", "")[:300])
                    elif f == "note.jsonl": log("note", str((r.get("operations") or [{}])[0].get("content", ""))[:300].replace("\n", " "))
                    elif f == "saved.jsonl": log("saved", f"{r.get('kind')} {r.get('skills')} {r.get('session_kind','')}")
            offsets[f] = size
    for name, c in [("core", "noras-server-ubuntu-2-core-1"), ("hermes", "hermes")]:
        t1 = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        out = subprocess.run(D + ["logs", "--since", since[name], c], capture_output=True, text=True, timeout=60)
        since[name] = t1
        for l in (out.stdout + out.stderr).splitlines():
            if name == "core" and any(w in l for w in ("WARN", "ERROR", "Steered", "Typhoon", "learning")) and "health" not in l:
                log("core", l[:300])
            if name == "hermes" and any(w in l for w in ("ERROR", "FATAL", "Traceback", "retired WAL", "returned error")):
                log("hermes", l[:300])
    for c in ["hermes", "noras-server-ubuntu-2-core-1", "noras-server-ubuntu-1-hermes-tools-1"]:
        st = sh(D + ["inspect", "-f", "{{.State.StartedAt}} {{.State.Status}}", c]).strip()
        if seen.get("c:" + c) not in (None, st): log("CRITICAL", f"{c} restarted/changed: {st}")
        seen["c:" + c] = st
    time.sleep(45)
log("end", "watcher done")
