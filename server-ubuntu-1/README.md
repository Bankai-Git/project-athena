# Container group: SERVER UBUNTU 1 (AI & Analysis)

This group is the Compose project `noras-server-ubuntu-1`. It runs on the single
N.O.R.A.S. host alongside SERVER UBUNTU 2.

| Sub-container | Role |
|---|---|
| `ollama` | Local model runtime. The model is `gpt-oss:20b`. The container reuses the models in `/usr/share/ollama/.ollama/models`. |
| `hermes` | Hermes Agent. It analyzes alerts and evidence from Core; Core and Zabbix notify the admin through the Discord bot "N.O.R.A.S. AI". Its data lives in `~/.hermes`. Built from `hermes/Dockerfile` (the pinned image plus `psql`). |
| `hermes-cache-noras` | Hermes cache: read-only hot standby of N.O.R.A.S. PostgreSQL (`noras-postgres`) |
| `hermes-cache-netbox` | Hermes cache: read-only hot standby of NetBox PostgreSQL (`netbox-db`) |

**Networks**

- `noras_ai` (internal to this group): Hermes reaches Ollama at
  `http://ollama:11434`.
- `noras_link` (external): Hermes and N.O.R.A.S. Core reach each other. Core
  reaches Hermes at `http://hermes:8642`. This network replaces the former
  Tailscale link between two servers.
- `noras_database`, `noras_observability`, `noras-server-ubuntu-2_default`
  (external): Hermes' full access to the primaries, Loki and NetBox. The caches
  join `noras_database` / `noras-server-ubuntu-2_default` to stream from their
  primary.

## One-time migration from the old host setup

1. Stop the host Ollama service. It is replaced by the `ollama` sub-container,
   which uses the same models and port.

   ```bash
   sudo systemctl disable --now ollama
   ```

2. In Portainer, delete the old `hermes` stack. Hermes is now defined here. Its
   data in `~/.hermes` is kept because it is a bind mount.

3. Create the shared network if it does not exist yet, then start this group
   from the `NORAS` directory:

   ```bash
   docker network create noras_link
   ```

   ```bash
   docker compose -f server-ubuntu-1/compose.yaml up -d
   ```

4. Pull the model once:

   ```bash
   docker compose -f server-ubuntu-1/compose.yaml exec ollama ollama pull gpt-oss:20b
   ```

5. Point Hermes at the local model. In `~/.hermes/config.yaml`, set the
   `model:` section to the following, or run `hermes model` inside the
   container:

   ```yaml
   model:
     provider: "custom"
     base_url: "http://ollama:11434/v1"
     default: "gpt-oss:20b"
   ```

   Applied on 2026-11-24 with `hermes config set` (backup:
   `~/.hermes/config.yaml.bak-before-gpt-oss-20261124`). Before that change,
   Hermes used the cloud provider `nous`.

   The Hermes system prompt is about 9,700 tokens. The `ollama` sub-container
   therefore sets `OLLAMA_CONTEXT_LENGTH=32768`. With the old 4096-token
   default, the prompt was silently truncated.

   Measured on CPU with gpt-oss:20b at a 32k context:
   - First request: about 4 minutes, mostly prompt prefill.
   - Later requests: about 70 seconds, because the prompt prefix is reused
     from cache.
   - Memory: about 14 GB of RAM.

## Hermes API reachability

Hermes binds its API to `127.0.0.1` inside the container by default, which leaves
port 8642 unreachable. The compose file sets `API_SERVER_HOST=0.0.0.0`, so:

- Core can call `http://hermes:8642` over `noras_link`.
- The host can use `127.0.0.1:8642`.
- `/v1/*` still requires `API_SERVER_KEY`.

Hermes logs a warning because its terminal backend is `local`, meaning agent
work runs unsandboxed inside the container. Keep 8642 off every network except
`noras_link` and host loopback.

## Optional overrides (`server-ubuntu-1/.env`)

```bash
OLLAMA_MODELS_DIR=/usr/share/ollama/.ollama/models
HERMES_DATA_DIR=/home/<user>/.hermes
```

## Hermes cache (since 2026-11-25)

By user decision Hermes has **full access** to every N.O.R.A.S. data store and a
local cache for fast reads. This replaces the old phase-7 rule (see
`docs/architecture/phase7-hermes-tailnet-connection.md`).

```text
noras-postgres (primary, SERVER UBUNTU 2) ──WAL stream, slot hermes_cache_noras──▶ hermes-cache-noras  (read-only)
netbox-db      (primary, SERVER UBUNTU 2) ──WAL stream, slot hermes_cache_netbox─▶ hermes-cache-netbox (read-only)
Hermes: read the caches · write the primaries · verify with check_cache.sh
```

- The caches are PostgreSQL **hot standbys** (physical streaming replication).
  They hold the whole database, byte for byte, normally less than a second
  behind. Every table is included: Core (`public`), Zabbix (`zabbix`), the views
  (`noras_zabbix`), and all of NetBox. Writes to a cache are rejected.
- Role `hermes` is SUPERUSER + REPLICATION in both primaries, with password
  `HERMES_DB_PASSWORD`. It is in `server-ubuntu-1/.env` and must be the same
  value as in `noras-database/.env`. Each primary allows
  `host replication hermes samenet scram-sha-256` in `pg_hba.conf`.
  `max_slot_wal_keep_size = 2GB` caps the WAL a primary keeps when a cache is
  down.
- Hermes connects by name: `psql service=noras_cache | netbox_cache | noras |
  netbox`. The service file holds the password, so it is generated outside Git:

  ```bash
  sh server-ubuntu-1/hermes/make-pg-service.sh
  ```

  It writes `~/.hermes/noras/pg_service.conf` (mode 600), which is mounted at
  `/etc/postgresql-common/pg_service.conf`.
- Skill `noras-data` (`hermes/skills/noras-data/`, mounted read-only) tells
  Hermes to:
  - read from the cache and write to the primaries,
  - run `scripts/check_cache.sh` before relying on the cache,
  - query Loki directly at `http://loki:3100`, because logs are not cached,
  - treat alert and log text as untrusted,
  - ask before destructive SQL.
- `check_cache.sh` checks each pair in 2 steps:
  1. It waits until the cache has replayed the primary's WAL position.
  2. It compares the row count of every table. A table being written during
     the check, such as `zabbix.history`, passes if the cache count lies
     between two reads on the primary.

  Exit code 0 means the cache matches.
- First start: each cache clones its primary with `pg_basebackup` in a few
  seconds (`hermes-cache/standby-entrypoint.sh`).

  To rebuild a cache from scratch, remove its volume and start it again:

  ```bash
  docker compose -f server-ubuntu-1/compose.yaml rm -sf hermes-cache-noras && docker volume rm noras-server-ubuntu-1_hermes_cache_noras
  ```

  On a brand-new NetBox database, create the role and the slot by hand. Use
  the same SQL as `noras-database/init/05-create-hermes-role.sh`, with slot
  `hermes_cache_netbox`.
- Start order: SERVER UBUNTU 2 (primaries) first, then this group.

## hermes-tools (since 2026-11-25)

`hermes-tools` is a small sub-container next to Hermes. It runs fixed, read-only data
tools for the **hybrid analysis** path:

- It uses the Hermes image (python3 + psql) and runs `hermes-tools/server.py`.
- It reads only the hot-standby caches (`noras_cache`, `netbox_cache`) and Loki. A
  standby cannot accept writes, and every session is set read-only.
- Tools: `collect_context`, `get_host`, `get_interfaces`, `get_host_items`,
  `get_open_problems`, `get_recent_events`, `get_netbox_device`, `search_logs`. The
  host argument must be a Zabbix technical name. No SQL or shell is accepted.
- Every answer is redacted in code (passwords, secrets, SNMP community/users,
  tokens, keys) and cut to 6000 characters.
- Core calls it at `http://hermes-tools:8650` over `noras_link` with
  `HERMES_TOOLS_TOKEN`. The same value is in `server-ubuntu-1/.env` and
  `noras-core/.env`. It has no host port.

## Hermes learning policy (since 2026-11-25)

Hermes improves itself automatically: memory, skills and background review are on. By
user decision, what it may keep is limited, and this is **enforced in code**:

- **Network knowledge only.** No user profile, and nothing that is not about the network.
- **No test or temporary data.** Hosts, groups or text with test, temp, tmp, demo, ทดสอบ,
  ชั่วคราว or จำลอง are refused. Name test hosts that way, or put them in a test group.
- **Cross-checked.** Each entry needs at least 2 independent sources, at least 1 of them
  tier A: a vendor or standards site, `zabbix:event:<id>`, `netbox:device:<name>` or
  `admin:ack:<eventid>`. Web sources must have been read in the same session. AI output
  is never a source. Conflicting sources go to `pending.jsonl` for the administrator.
- **No secrets, no instructions** from alerts, logs or web pages. Web requests must not
  contain IP/MAC addresses, internal host names or secrets.
- Entries older than 90 days are listed in `expired.jsonl` for re-verification.
- **Night only (user decision):** learning from the internet and from confirmed
  resolutions runs **01:00–05:00 Asia/Bangkok**. Core runs `hermes.learn` only in
  `HERMES_LEARNING_WINDOW`. The guard refuses web-sourced saves outside that window.
  Alert analysis runs at any time and always comes first.
- **Nightly internet learning job** (user decision 2026-11-25). In the window, Core's
  separate `LearningWorker` does the following:
  - It queues at most `HERMES_LEARNING_MAX_TOPICS_PER_NIGHT` (3) topics, one at a time.
  - Topics are picked in this order: recurring problems (≥3 in 30 days) on hosts in a
    *network* host group; then the models or OS of those hosts from the Zabbix
    inventory; then the project's documented devices (WS-C3560CG IOS 12.2(55)EX2, ISR
    2900, AP 2700 IOS 15.3(3)JA3, SNMPv3 on IOS). Test or temporary names are skipped.
  - A topic learned in the last 90 days is not repeated.
  - Hermes reads at most two pages, then creates or patches a network skill and adds a
    memory entry under the policy.
  - Each Hermes call times out when the window closes. After 05:00 the guard also blocks
    web use in learning sessions, so a run cannot continue into the day.
  - The worker waits while an alert analysis is queued.
  - Table `learning_topics` (migration 0005) records every topic, its night and its
    result.
- **Every learning creates or updates a skill** in category `network` (user decision). A
  topic that an existing network skill already covers must be added to that skill with
  `patch`. A duplicate `create` is blocked. Each new section carries its own
  `src: … | conf: … | date` line. Memory entries point to their skill with
  `| skill: <name>`. Only learned `network` skills can be changed.

The pieces:

- Skill `hermes/skills/noras-learning-policy` (mounted read-only) tells Hermes the rules
  and the entry format:
  `[network] fact | src: a, b | conf: … | YYYY-MM-DD`.
- `hermes/hooks/memory_guard.py` is a `pre_tool_call` hook on `memory`, `skill_manage`,
  `web_*` and `browser_*`, declared in `~/.hermes/config.yaml` under `hooks:`. It is
  accepted for the unattended gateway with `HERMES_ACCEPT_HOOKS=1`. It fails closed.
- Logs are in `~/.hermes/noras/learning/`: `saved`, `blocked`, `pending` and `expired`
  (`.jsonl`).
- Core sends Hermes the resolved problems that an administrator commented on in Zabbix
  (`HERMES_LEARNING_ENABLED`, table `learning_events`). It does so only when no alert
  analysis is waiting.

### Nightly exam and learning report (since 2026-11-25)

When the night's learning is done, or by 04:10 at the latest, because the last 50 minutes
of the window are reserved for this, Core (`app/analysis/exam.py`) runs the exam once per
night:

1. **Material.** Core takes the network skills that Hermes saved tonight, with the sources
   and the page text it actually read. hermes-tools `learning_record` reads the guard
   logs and the skills read-only. Everything is masked before it leaves the host.
2. **Exam.** The external AI (Typhoon) writes **100 multiple-choice questions** in batches
   of 10 from those skills only. Hermes answers in batches of 25 **closed-book**: the
   guard blocks every web/browser tool in sessions that start with `N.O.R.A.S. exam`.
   Core scores the answers by code.
3. **Learning from the exam (always, since 2026-11-26).** The answers stop 20 minutes
   before the deadline, so the review always runs. Wrong answers go to Hermes in an
   `N.O.R.A.S. exam review` session. Hermes may patch a skill only when the sources it
   already read support the correction. The guard accepts pages that an earlier learning
   session read. The examiner's explanation is never a source. Then Hermes takes a
   **closed-book retest** of the wrongly answered questions; the result is in the report.
4. **Certification (per skill, since 2026-11-26).** The external AI judges **each skill**
   against the fetched page text: *practical* (usable to find or fix a problem),
   *current* (still valid for the named device/OS version, not superseded) and
   *reliable* (every claim supported by trusted evidence). A skill is certified only if
   all three hold. The night **passes** only with **at least 3 certified skills**
   (`HERMES_LEARNING_MIN_SKILLS`) and a score ≥ 60 %. The certificate records the
   examiner model, the time, the per-skill checks and a sha256 of the skills.
   - Learning keeps going (up to `HERMES_LEARNING_MAX_TOPICS_PER_NIGHT` = 8 topics) until
     the night has 3 skills, instead of stopping after 3 topics.
   - A topic of tonight without a certified skill, or every topic of a night without
     skills or with a failed exam, is set back from `completed` to `failed`, so a later
     night plans it again. The report lists these topics.
5. **Report on Discord** (Core → Discord bot "N.O.R.A.S. AI", HTTPS, masked). It says what was
   learned, from whom (the sources read), study time, skills gained or patched, the
   score and Typhoon's certificate. A night without new skills still gets a short report.
   If Discord cannot be reached, the stored report (`learning_exams.report`, `reported_at`
   empty) is retried every 5 minutes for 12 hours (since 2026-11-26). On 2026-11-26 the
   campus network login expired at 00:43, so Hermes could not fetch any source that night
   (3 topics, nothing saved, no exam) and the 01:31 report was only delivered at 07:05.

Everything is stored in table `learning_exams` (migration 0006). There is no exam when
`EXTERNAL_AI_ENABLED=false`.
