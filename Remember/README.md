# Remember

This directory is the project's reference memory. Before starting each new
request, inspect this directory and read every file in it so work stays aligned
with its requirements and does not drift from the intended project direction.

Use this directory for project requirements, architecture, decisions,
instructions, project structure references, system diagrams, and other durable
context. Keep source documents intact; add summaries or indexes as separate
files and identify which source they describe.

## Current reference

- `NORAS_System_Architecture_v2.pdf` is the current deployment and container
  architecture diagram. **Since 2026-11-30 21:41 it is REV. 04 · AS-BUILT** (user: "อัพเดท
  NORAS_System_Architecture_v2.pdf ให้ตรงกับโครงสร้างปัจจุบัน"), redrawn from `docker ps` the same
  evening: 27 containers in 3 Compose projects (n8n added; guacamole + guacd, fluent-bit-mgmt,
  Core and tools in Rust), network `noras_access`, the switch SW-2960S-01 on the eno49 downlink
  (192.168.100.0/24) instead of the old LAN box, the host-side strip (agent2, eno49
  lldpd/DHCP/NAT, uplink eno52 + Wi-Fi failover + Tailscale serve, Ollama models, noras-setup),
  the ports on 192.168.100.1 (5514, 8099) as the only non-localhost ones, and the alert flow with
  "GPT on Ollama chooses tools → Typhoon writes" called by Core. Generator:
  `../work/render_noras_v2_rev04.py` (`uv run --no-project --with weasyprint python -I <it> <out.pdf>`);
  REV. 03 PDF: `../work/backups/NORAS_System_Architecture_v2.before-rev04-2026-11-30.pdf`.
  **History (REV. 03):** since 2026-11-25 it was **REV. 03 · AS-BUILT**, redrawn
  from the running system (`docker ps`, networks, ports): one card per container
  (22), the Docker Desktop VM inside the host, the native host Zabbix agent, the
  networks `noras_link`, `noras_database`, `noras_observability` and `noras_ai`
  (Ollama, Hermes, hermes-tools, caches), every port bound to 127.0.0.1 only,
  Typhoon and Discord drawn outside the host, and the numbered alert flow.
  Generator: `../work/render_noras_v2_actual.py` (WeasyPrint); the previous
  drawing is in `../work/backups/`.
- `คู่มือระบบป้องกัน.pdf` (Thai *Defensive Security Handbook*, 2nd ed., scanned) is the
  **reference for how NORAS is defended** (user decision 2026-11-30). Summary, rules and a
  checklist of NORAS against it: `defense-handbook-ocr/defense-handbook.md`. Its full OCR
  text (Typhoon OCR, 2026-11-30) is in the same folder (`defense-handbook-ocr.md`, 1.5 MB,
  and 390 page files in `pages/`). Read `defense-handbook-ocr/defense-handbook.md` each time.
  For Security work `pages/` is the primary handbook (grep it, do not read all 390 files);
  when a figure or exact text is needed, re-OCR that page of `คู่มือระบบป้องกัน.pdf` with
  Typhoon OCR, which is the authoritative source (rules in "How to use the handbook").

## Rust (since 2026-11-30, user decision 2026-11-29: "ย้ายจาก Python ทั้งหมด ไป Rust")

All N.O.R.A.S. code is Rust in `noras-rs/` (Cargo workspace). Python is gone from the running
system; the old code is kept read-only in `work/python-archive/` (same paths). Only third-party
software stays as it is (Hermes, NetBox, Zabbix, Oxidized, n8n, Guacamole). JavaScript that runs
inside Zabbix or n8n is still JavaScript.

| Was (Python) | Now (Rust) |
|---|---|
| noras-core/app (FastAPI, workers, Discord bot) | `crates/noras-core`: `noras-core serve`, `discord-bot`, `migrate`, `health`, `diag` |
| Alembic migrations | `noras-core migrate`: the same revisions as SQL (`crates/noras-core/migrations`), table alembic_version kept |
| hermes-tools/server.py | `crates/hermes-tools` (image noras/hermes-tools:rust; psql + OpenSSH; askpass is the binary itself) |
| hermes/hooks/memory_guard.py | `crates/memory-guard`; Hermes hook command `/opt/noras-hooks/memory-guard` (binary in server-ubuntu-1/hermes/hooks/) |
| Zabbix/Oxidized/Guacamole scripts, set_exam_account.py | `noras-setup <command>` (run `noras-rs/dist/noras-setup` from the NORAS directory for the list) |
| n8n/inventory/server.py | `crates/n8n-inventory` (image noras/n8n-inventory:rust) |
| n8n/workflows/build_noras_structure.py, flowchart.py | `crates/n8n-build`; curated data in `n8n/workflows/structure-data.json`, page script in `structure-page.js` |

- Build: `noras-rs/build.sh` (cargo in a Docker builder; build output in Docker volumes, never in
  Dropbox) puts static binaries in `noras-rs/dist/`; images: `noras-rs/docker/*.Dockerfile`.
- Release build is fully optimised (2026-11-30): fat LTO, codegen-units 1, `target-cpu=x86-64-v3`
  (`noras-rs/.cargo/config.toml`: this host has AVX2; delete that file before running on an older CPU),
  and mimalloc as allocator in the servers (core, hermes-tools, n8n-inventory; musl malloc is slow
  under tokio). Measured on Core: `/skills` 8.6→4.8 ms, analyses list 24→13.6 ms (16 parallel).
- Before the switch every part was compared with the Python version on the same data (identical
  schema, API answers and stored rows, exam reports, daily reports, skill board; guard decisions
  and evidence; hermes-tools answers; n8n workflow and flowchart). Details: `noras-rs/PORTING.md`.
- Deliberate changes: texts showing the learning window now say 00:00–05:00; the practical exam
  matches the device name loosely (2026-11-30: the examiner wrote "SW-2960S-01" and every task was
  dropped); a syslog body that is not a dict/list of dicts gets 422.
- Script names below that end in `.py` are historical: use the `noras-setup` command with the
  same purpose (setup_topology_monitoring.py = `noras-setup zabbix-topology`, restore_config.py =
  `noras-setup oxidized-restore`, set_admin.py = `noras-setup guacamole-admin`, …).

## Architecture captured from the diagram

Revised 2026-11-24 (SINGLE HOST · REV. 02 · ZABBIX):

- Runtime (changed 2026-11-24): the Docker Engine is **Docker Desktop's**
  engine (context `desktop-linux`, a VM on the same host), not the system
  docker-ce engine. Docker Desktop settings that NORAS depends on:
  - About 94 GiB of VM RAM and 40 CPUs (raised from 32 GB on 2026-11-25 so
    gpt-oss:20b keeps its prompt cache).
  - `/usr/share/ollama` shared (for the Ollama models).
  - Resource Saver off.
  - Starts on login.
  - `default-address-pools` 172.24.0.0/13 in `~/.docker/daemon.json`, so no
    network overlaps the LAN 172.18.144.0/24 (SNMP polling).

  NORAS starts only after the user logs in. Bind-mounted host directories must
  be owned by the host user (uid 1000).
- Everything runs on **one Ubuntu server** (one Docker Engine). The former two
  servers became two **container groups** (Docker Compose projects). Each group
  is made of **sub-containers**:
  - **Container SERVER UBUNTU 1** (`server-ubuntu-1/compose.yaml`, project
    `noras-server-ubuntu-1`): AI & Analysis.
    - Ollama container, model `gpt-oss:20b` (MXFP4), reusing the host's model
      files. CPU only (the host has no GPU).
    - **Hermes Agent tuning** (2026-11-30, user approval "Fix 1–3"; backup
      `~/.hermes/config.yaml.bak-before-tuning-20261130`, old compose in
      `work/compose-ubuntu-1.before-ctx64k.yaml`):
      - Context: `OLLAMA_CONTEXT_LENGTH=65536` and Hermes `model.context_length: 65536`
        (they must match; before, Hermes assumed 131072 while Ollama served 32768, so it
        never compressed in time). Hermes refuses any model under 64,000 tokens, so do
        not lower either value below 65536.
      - Toolsets for Core's runs (`platform_toolsets.api_server`): browser, code_execution,
        file, memory, session_search, skills, terminal, todo, web, and since 2026-11-30 delegation
        (children on Typhoon, web only; see below). Removed: connections (Nous gateway, no credits),
        cronjob (Core schedules), image_gen, vision.
      - Skills hidden from Core's runs (`skills.platform_disabled.api_server`, 65
        names): creative, media, email, apple, productivity (except pdf), social, coding
        skills. Visible: everything in `network/` and `noras/` (so newly learned network
        skills appear automatically), pdf, grounded-citations, security-and-hardening,
        blocked-page-recovery, hermes-agent. The CLI still sees all skills.
      - Effect: fixed prompt per run 55 KB → 40 KB (skills index 5.5 → 0.7 KB); a test run
        on 2026-11-30 used 7.8k input tokens.
      - The `memory-guard` hook was re-approved on 2026-11-30 07:20 (user ran
        `hermes hooks revoke /opt/noras-hooks/memory-guard`, then restarted hermes;
        `HERMES_ACCEPT_HOOKS=1` re-approves on start). `hermes hooks doctor`: all healthy.
        Do the same after every rebuild of the memory-guard binary.
    - **Sub-agents, skill proposals and fine-tune traces** (2026-11-30, user decisions "โยนการรันหลายๆ
      Agent ไป typhoon", "สร้างได้ทันทีถ้ามีแหล่งยืนยัน", trace "ให้ GPT เป็นคนเรียกใช้ Tools"; backups
      `~/.hermes/config.yaml.bak-before-delegation-20261130`, `~/.hermes/.env.bak-before-delegation-20261130`,
      `work/memory-guard.before-20261130-delegation`, `work/noras-core-compose.before-toolai-20261130.yaml`,
      `work/noras-learning-policy.SKILL.before-20261130.md`):
      - **Sub-agents run on Typhoon.** Toolset `delegation` is on for Core's runs; `delegation.base_url`
        `https://api.opentyphoon.ai/v1`, model `typhoon-v2.5-30b-a3b-instruct`, key `${NORAS_TYPHOON_API_KEY}`
        (in `~/.hermes/.env`, copied from Core's `EXTERNAL_AI_API_KEY`), at most 3 at once, depth 1, no
        orchestrators, no fallback, 40 turns each. Hermes itself stays on gpt-oss.
      - Because children talk to Typhoon, **they get public web tools only** (user choice "ใช้ได้แค่ web"):
        `memory-guard` (matcher now includes `delegate_task`) blocks a call unless every child has
        `toolsets=["web"]`, blocks tasks carrying IP/MAC, secrets or internal host names, blocks
        `role=orchestrator`, and blocks sub-agents in exam, practical and skill-writing sessions and after
        the learning window. Pages a child read count as read by its parent (`with_family`). Hermes has no
        config to pin child toolsets; without the guard a child would inherit every tool.
      - **Live test 2026-11-30 found that toolset `web` is not enough**: it is only web_search +
        web_extract, yet Hermes still gave the Typhoon child `read_file` (its cache of fetched pages),
        `browser_exec` and `execute_code`. So the hook matcher is now `".*"` and the guard checks
        **every tool of a sub-agent session** (`sessions.source = 'subagent'`): web_search, web_extract,
        browser_* and `read_file` under `/opt/data/cache/web/` only (no `..`); everything else is blocked
        (terminal, execute_code, files, memory, skills, tool_call, delegate_task…). For other sessions the
        guard returns at once for tools it does not own (~170 ms per call including `docker exec` in the
        test). The meta tool `tool_call` is split into ordinary calls before the hook, so it cannot get
        round it.
      - **Typhoon accepts at most 50 messages per request** (HTTP 422 `too_long`, "List should have at
        most 50 items"): a child that made 26 tool calls failed. `delegation.max_iterations` is 15 and the
        policy skill tells Hermes to give children small tasks (≤ 6 tool calls).
      - **Rule (user decisions 2026-11-30): one request to Typhoon = at most 50 messages, each
        request waits for the previous one to finish, and the size is PLANNED before sending — never
        cut when it reaches 50.**
        - One at a time: Core and the Discord bot pass every external request through a gate, an
          in-process semaphore of 1 plus PostgreSQL `pg_advisory_lock` (key "NORASTYP") on its own
          connection, so they wait for each other (stop after 900 s, "external AI busy"). The local
          GPT (Ollama) is not gated. Hermes sub-agents: `delegation.max_concurrent_children: 1`. Not
          covered: a Hermes child and a Core request can still reach Typhoon at the same moment.
        - Message plan per caller (checked at compile time with `const` asserts):
          - Alert analysis: system + summary (2) + at most 2 per tool call (GPT: one call per turn =
            assistant + result) + closing "answer now" (1): 2 + 2×6 + 1 = 15.
          - Discord chat: system + alert context pair + question (4) + one tool round of 1 assistant
            + at most 6 results (7, extra calls are not kept) → history room 39. Older history is
            **folded** (`fold_history`): the newest whole question/answer pairs stay, everything
            older becomes one "EARLIER CONVERSATION (condensed)" message pair (up to 6000 chars,
            newest part kept). Up to 200 stored messages are read; before, only the last 24 were sent
            and older ones were dropped.
          - Exams, certification, practical grading, health ping: 1 message each.
          - Hermes sub-agents: one tool per turn (`delegation.request_overrides:
            {parallel_tool_calls: false}`, Typhoon accepts it) and 15 turns → largest request
            1 system + 1 task + 2×15 + 1 = **33**. The first plan said 32; a live run measured 33
            because Hermes adds its own messages. From Hermes' source: a broken stream adds an
            assistant placeholder + user correction (2, and uses a turn), the iteration-budget
            notice goes inside a tool result (0), and the "maximum iterations, answer now" message
            comes once at the end (1). verify-on-stop is off, there is no pre_verify hook and children
            have no kanban, so no stop-gate nudges. Before every child tool the guard predicts the
            next request (system + stored + assistant + result + that final notice) and asks the
            child to answer if it would pass 50.
        - `ExternalAIClient::chat` refuses (does not trim) a request above 50 and logs "planned
          badly": that can only be a planning bug.
        - Tests before deploy (2026-11-30, user: "if it passes deploy, if not I decide"; then "have
          you tested many possibilities?"):
          - Mock servers for Typhoon, Ollama and hermes-tools run the real analysis loop
            (`message_plan_scenarios`):
            - GPT calls one tool every turn: stops at 6, 15 messages.
            - GPT asks 3 per turn: 11. GPT says ENOUGH: 2. GPT down: 2.
            - Typhoon chooses and asks 30 tools: 2, then 10.
            - 51 messages: refused and never sent. 50: sent.
            - 4 concurrent requests: never overlapped.
          - The chat plan was tested with 0–200 history messages, with and without alert context, and
            30 tool calls asked: always ≤ 50, newest message kept.
          - Live tests:
            - Real alert dry-run: 4 GPT calls, 11 messages (= plan).
            - Typhoon child: 14 turns, one tool each, 33 messages (= plan), no 422.
            - Core and the Discord bot (`noras-core diag gate-test`): the bot got the lock exactly
              when Core released it.
          - Not tested live: the Discord chat (unit tests only). Deployed 2026-11-30 13:08.
      - **Skills Hermes makes by itself, joined to the learning flow.** Outside Core's learning sessions
        (alert analysis, chat): a skill backed by an administrator-confirmed resolution
        (`zabbix:event:<id>, admin:ack:<eventid>`) is saved at once (unchanged rule). Anything else that
        passes the content rules (network only, no secret, no test data, no instruction) is **not
        lost**: the guard records it in `noras/learning/proposal.jsonl` and answers "skill proposal
        recorded" (success). hermes-tools `skill_catalog` returns the proposals, Core's 5-minute skill
        sync stores them in `learning.skill_proposals` (migration 0014), and the nightly planner queues
        them as topics with origin `agent` ("Hermes เสนอเอง") right after admin update requests. They go
        through notes → written + practical exam → Typhoon certification → skill writing like every
        topic; a failed topic returns to the queue. The policy skill `noras-learning-policy` has both
        new sections. The curator stays off: it would archive or merge skills outside the Super-admin
        delete/update rule and the Zabbix skill board.
      - **Tool calls by the local GPT, answer by Typhoon, trace for fine-tuning** (see the alert flow,
        step 3).
    - `hermes-tools` (since 2026-11-25): fixed read-only data tools with code
      redaction, used by the hybrid analysis.
    - **Hermes self-learning** (since 2026-11-25, user decision) is automatic
      but limited:
      - network knowledge only, and never test or temporary data;
      - every fact is cross-checked with ≥2 independent trusted sources, at least
        one of them tier A (vendor/standard documents, our Zabbix/NetBox data or
        an administrator's confirmation). AI output is never a source;
      - GitHub counts as tier B only (since 2026-11-26, user decision) for a
        repository with ≥1,000 stars owned by an organization with GitHub's
        **Verified** badge; checked by `memory-guard` through the GitHub API;
      - sources come from the internet and from resolved problems that an
        administrator confirmed (Core → Hermes);
      - runs only at night, 01:00–05:00 Asia/Bangkok (internet + confirmed resolutions);
      - a nightly job picks topics (recurring network problems → device models →
        the project's documented devices → generic Cisco topics) and learns them from
        the internet; since 2026-11-26 (user decision) it **keeps learning until the
        night has at least 3 skills** (`HERMES_LEARNING_MIN_SKILLS`, hard cap 8 topics);
      - after learning, Hermes takes a **closed-book 100-question exam** set by the
        external AI (Typhoon) from tonight's skills, **always** reviews its wrong answers
        (original sources only; 20 minutes are reserved), then takes a **closed-book
        retest** of those questions;
      - Typhoon certifies **each skill** as practical, current and reliable against the
        pages Hermes read. The night **passes** only with **≥3 certified skills** and a
        score ≥60 %. A topic without a certified skill (or a night with no skill or a
        failed exam) goes **back to the queue** for a later night;
      - the report (topics, sources, time, skills, score, retest, per-skill
        certification, pass/fail, requeued topics) goes to the administrator on Discord;
      - **Internet loss during learning** (since 2026-11-26, user decision;
        `noras-core/app/analysis/sessions.py`, migration 0011; no AI involved):
        - Before each topic Core checks HTTPS, with certificate checks, to a tier-A site
          and to Typhoon. A captive portal therefore counts as "down".
        - **Cross-check with Zabbix** (since 2026-11-26, user decision): the web result
          is compared with Zabbix's own check from the host OS (`noras.internet.up` on
          host "Zabbix server"). It is an Internet outage **only when both say down**.
          If they disagree, the fault is inside NORAS (container path or host), not the
          Internet, so learning is not paused (a warning is logged). If Zabbix has no
          value newer than 2 minutes, Core's own probe decides.
        - While the Internet is down, learning **pauses** (no topic is planned or started)
          and resumes by itself in the same session.
        - The exam waits for Typhoon until 25 minutes are left. If Typhoon is still down,
          the exam fails and the topics are requeued.
        - Each loss is stored (`learning_outages`), shown in the report, and raised in
          Zabbix: trapper `noras.learning.internet` on Hermes Agent, trigger
          "Hermes learning paused: no Internet" (Warning).
        - If the Internet is still down after 05:00, the session simply closes:
          - topics are requeued, and the reports are retried (learning 12 h, daily report
            until noon);
          - Core keeps checking every 5 minutes;
          - when a night lost **≥15 minutes**, Core asks on Discord (buttons) **"make up 2
            hours now?"** as soon as Discord is reachable. The offer expires at 22:00 that
            day; without a "yes" nothing is learned outside the night;
          - "Yes" writes `learning_makeup_windows`, and both Core and memory-guard honour it
            (no file or .env edit).
        - Topics and exams belong to a learning **session** (its start time), not to a
          date, so a daytime make-up never collides with the next night.
      - every learning creates or updates a skill (category `network`); a skill is
        never duplicated: a new technique patches the existing skill;
      - enforced by skill `noras-learning-policy` and the `memory-guard` hook.
      - **New learning format** (since 2026-11-27, user decision; replaces the earlier
        night window and "skills during learning"):
        - The night session is **00:00–05:00** (`HERMES_LEARNING_WINDOW`; guard
          `NORAS_LEARNING_HOURS` default 0-5). Every session (night or approved make-up) has
          three phases (`HERMES_LEARNING_PHASES=3,1,1`): **3 h learning → 1 h written exam →
          1 h practical exam**.
        - **Topics come from the database only**: admin update requests, recurring problems
          and device models in Zabbix. The built-in seed list is no longer used.
        - **Learning = note-taking only.** Hermes saves `[note]` entries with the memory tool.
          The guard checks them like knowledge (trusted, actually read, working links, date,
          conf), files them in `~/.hermes/noras/learning/note.jsonl` (singular `note`), and refuses the memory write with
          "note recorded". Skills and memory entries cannot be written in learning sessions.
        - **Every cited link must work now**: guard `link_status()`. 2xx with a real page
          title is OK. Sites that refuse bots (403/429, e.g. community.cisco.com) count only
          if Hermes really read that page's content. 404/410/5xx/DNS/soft-404 are blocked.
          Results are cached 24 h in `link_check.json`.
        - **Exams are offline** and use the notes only. The guard blocks web tools in exam,
          practical and skill-writing sessions.
        - **Practical exam on the real switch** (user decisions): through a controlled tool
          (allow-list, no Fa0/vty/NORAS ACLs/users/AAA/SNMP/write memory, revert timer) with
          a dedicated switch account `noras-exam` that the user creates. Its password is kept
          in a 0600 secret file that only hermes-tools reads; Hermes never sees it.
          - Before the exam, Oxidized backs up every device and the admin is notified.
          - The guard opens the tool only during the practical exam and closes it afterwards.
          - The config is then restored from the pre-exam Oxidized version.
        - **Skills are written after the exams**, from the notes, in a "N.O.R.A.S. skill
          writing" session (sources may come from earlier learning sessions).
        - How it is built (2026-11-27):
          - Written exam: hermes-tools `learning_record` numbers the notes note-1..n. Typhoon
            asks questions from them, Hermes answers with the notes in its prompt, and every
            note is certified like a skill.
          - Practical exam (`app/analysis/practical.py`, table `learning.practical_exams`,
            migration 0013):
            1. Oxidized backs up every device ("before") and Discord is told.
            2. Typhoon writes 2–3 tasks (ports Gi1/0/40–48, VLANs, descriptions…).
            3. hermes-tools `/admin/practical/open` creates an exam token.
            4. Hermes calls `POST http://hermes-tools:8650/exam/cli` with curl (allow-list,
               refused commands are logged).
            5. The tool is closed, Core runs its own show checks, and Typhoon grades.
            6. `configure replace http://192.168.100.1:8099/<random>.cfg force` restores the
               "before" version (hermes-tools publishes 192.168.100.1:8099). A new backup must
               then equal the "before" config, ignoring comments and ntp clock-period.
            7. Hermes writes the skills.
          - Account: the `noras-exam` password is in `~/.config/noras-secrets/exam-device.json`
            (0600, outside Dropbox and ~/.hermes), read-only in hermes-tools as `/secrets`.
            The script is `server-ubuntu-1/hermes-tools/set_exam_account.py`. SSH uses OpenSSH
            with SSH_ASKPASS, so the password is never on a command line.
          - ufw must allow 192.168.100.0/24 → 192.168.100.1:8099/tcp (added by the user).
            Without it the switch cannot fetch the file and the restore is reported as
            failed.
        - First run: make-up 2026-11-27 13:00–18:00 (approved in chat).
        - Admin update requests can be **scheduled** (`status='scheduled'`, taken when
          `requested_at <= now()`). First use: `cisco-2960s-logging-troubleshooting` (not
          certified by Typhoon), re-learned in the 2026-11-28 00:00 session at the user's
          request in chat. An update topic now takes notes on the skill's claims, and the skill
          is patched in skill writing.
        - **A failed update/proposal goes back to the queue** (fix 2026-11-30, user: "แก้ปัญหา ซะ").
          A topic is `completed` once its notes are taken and becomes `failed` only after the exams
          certify nothing. The 5-minute skill sync used to mark the request `done` in between and
          never looked again, so the 2026-11-30 00:00 re-learn of `cisco-2960s-logging-troubleshooting`
          failed and was lost. Now the sync (`skills::follow_topic`) also checks `done` requests and
          proposals: topic `failed` → `queued`. If a newer open request for the same skill exists, the
          old one becomes `superseded` instead. Requeued by hand for the 2026-12-01 00:00 session
          (request 21ae316b…); the old request 4465c51c… is `superseded`.
        - **More notes, more topics, fair pass mark** (2026-11-30, user decision after the
          2026-11-30 night: 2 notes, 12/13, 1/2 certified, failed because 3 certified were needed):
          - The topic prompt allows up to **5 pages** (≥1 tier-A, every note backed by two pages
            that agree; was "at most TWO pages") and asks for **3–5 short [note]s** per topic, only
            what the pages say (note-1 was refused for causes Hermes added from memory).
          - **Model topics are split by aspect** (`learning::model_aspects`), key
            `model:<hw os>:<aspect>`: interfaces, stp + vlan (Catalyst), poe (only PoE port codes
            with a 'P', e.g. 48LPD/8PC; the 2960S-48TD-L has none), routing (routers), logging
            last. The old key `model:<hw os>` is no longer planned.
          - **Pass mark** (`exam::required_skills`): certified skills needed =
            `HERMES_LEARNING_MIN_SKILLS` (3) but at most the number of topics that completed with
            notes that session, at least 1. Score ≥60 % is unchanged. "Keep learning until 3
            skills" (`enough_skills`) is unchanged.
          - **Fix 2026-12-01 01:28 (live, during the session):** `enough_skills` counted the
            notebook (note-1..n from `learning_record`), so three notes from admin-confirmed
            resolutions (hermes.learn, run first at 00:00) stopped topic planning at 00:55. It now
            counts the session's topics completed with notes (`learning::topics_with_notes`).
          - **Fixes after the 2026-12-01 night** (watched by Claude; log of the night in the session):
            - Certification: Typhoon judged under its own names (cisco-2960s-link-flap…) because
              the log carried the guard's skill tags, so `skill_checks` was empty and 3 grounded
              notes certified nothing (the night would have passed: 9/10, 1 needed). The log has no
              names now and the prompt lists the exact keys note-1..n (core deployed 04:57).
            - memory-guard: a note's fact must be ≥25 chars, network terms, no TEST_WORDS
              (`note_fact_problem`; "[note] test" was filed at 02:33). The two-sources block now
              says "different sites", lists what was found and shows an example line (Hermes
              retried 6× / 15 min with two pages of one site). Deployed 05:35 with revoke + hermes
              restart; `hermes hooks doctor` healthy. Previous binary:
              scratchpad memory-guard.before-20261201.
          - **Follow-up fixes 2026-12-01 07:56** (user: "แก้เลย"):
            - Discord learning report: notes are shown as "📝 โน้ตที่จด: N โน้ต … ยังไม่ใช่ skill
              จนกว่าจะผ่านการสอบและรับรอง" instead of "🧩 Skill ที่ได้".
            - No new topic is planned with less than 30 min of the note phase left
              (`learning::PLAN_MIN_SECONDS` = 1800; a topic planned with 13 min left timed out).
            - Ollama `OLLAMA_NUM_PARALLEL: "2"` (server-ubuntu-1/compose.yaml): an alert analysis no
              longer queues behind / evicts Hermes' learning run (900 s stall at 02:10). Each slot
              keeps its prompt cache; tested two parallel requests, both answered.
            - memory-guard `note_grounding_problem`: a web-sourced note is refused if it gives a
              Catalyst model without 'P' in its port code a PoE fact, or if >40 % of its meaningful
              words are not in the pages read this session (admin:ack notes are exempt).
            - Deployed core + memory-guard (revoke, hermes restart, doctor healthy). Previous guard:
              scratchpad memory-guard.before-20261201b.
      - **Hermes learns more, by itself and about N.O.R.A.S.** (2026-12-01, user decisions 1–7; these
        REPLACE "network knowledge only", "resolutions inside the night", "internet sources only at
        night outside the sessions" and "up to 5 pages" above). Deployed 08:15 (core, hermes-tools,
        memory-guard, hermes recreated with new mounts; migration 0016; hooks doctor healthy):
        1. **Certification checks NetBox specs** (`exam::spec_conflict`; specs come from hermes-tools
           `device_specs`, which reads the NetBox cache, because Core's NetBox token gets 403 on
           interface templates):
           Typhoon gets every NetBox device type (ports by type, PoE ports, comments) as authoritative
           "DEVICE SPECS", and Core itself un-certifies a note that gives a model a PoE fact when its
           NetBox spec lists ports but no PoE port. A model without interface templates is not judged.
           NetBox spec of WS-C2960S-48TD-L added 2026-12-01 (user: "เพิ่มสเปกได้เลย"): 51 interface
           templates (GigabitEthernet1/0/1–48 1000base-t, TenGigabitEthernet1/0/1–2 10gbase-x-sfpp,
           FastEthernet0 100base-tx mgmt-only, no PoE), part number and a comment citing the Cisco
           2960-S data sheet. Core's NetBox token may not create templates (403), so they were made
           with `manage.py nbshell`; the device type comment went through the API.
        2. **Admin-confirmed resolutions never use session time**: `hermes.learn` runs only between
           sessions (`LearningWorker::learn_resolution`, ≤ 30 min each, not within 35 min of a
           session), sessions claim only `hermes.learn_topic` (`SESSION_TYPES`). Prompt header
           "N.O.R.A.S. resolution learning" = guard kind `resolution` (not `learning`).
        3. **Pages are dynamic 3–5** (`learning::pages_for`): ≥ 90 min of note phase left → 5,
           ≥ 60 → 4, else 3; the prompt says start with 3 and read more only if needed.
        4. **Notes kept 90 days** as the reference of the skills: the guard prunes `note.jsonl`
           lines older than 90 days (`prune_notes`); hermes-tools `notebook` → Core table
           `learning.notes` (migration 0016, every 5 min, `skills::sync_notes`); a skill-writing save
           links the notes of the 6 h before it; the Zabbix skill card shows "โน้ตอ้างอิง: N โน้ต
           (เก็บถึง …)".
        5. The note "Zabbix server upgraded to 8.0.0" stays (part of the system).
        6. **Hermes learns N.O.R.A.S. itself** (category `noras-system`, memory prefix `[noras]`):
           - Read-only mounts in the hermes container: `Remember/` → `/opt/noras/docs/Remember`,
             `docs/` → `/opt/noras/docs/docs`, `noras-rs/crates` → `/opt/noras/code` (scanned for
             secrets first; .env files and `~/.config/noras-secrets` are not mounted). Plus the live
             system through skill `noras-data`.
           - Sources (tier A): `noras:doc:<path>`, `noras:code:<path>`, `noras:live:<what>`; doc, code
             and live are three independent kinds. The guard checks the file exists under its root
             (no `..`/absolute paths) and that a tool call of this session named it.
           - Planner topics `noras:<slug>` (`learning::NORAS_TOPICS`, 10 parts of the system) after
             the network topics; own prompt (no internet). Content rules accept `NORAS_TERMS`.
           - hermes-tools reads `skills/network` and `skills/noras-system`
             (`/skills-noras-system`); delete works in both. Typhoon gets the notes masked as before.
        7. **Self-learning to the full:**
           - Hermes background review after every run: `memory.nudge_interval: 1` (was 10, never
             fired for Core's one-turn runs), `skills.creation_nudge_interval: 5` (was 15). Backup
             `~/.hermes/config.yaml.bak-before-selflearn-20261201`. Costs CPU on gpt-oss.
           - Skills are saved at once outside the learning sessions whenever two independent sources
             incl. tier A were really read/queried — now at any time of day (the night-window check
             applies only to "N.O.R.A.S. learning request" sessions). Otherwise → proposal (unchanged).
           - Sub-agents are encouraged in the topic prompt and the policy skill; still one at a time
             on Typhoon (`max_concurrent_children: 1`, 50-message plan unchanged).
           - Policy skill `noras-learning-policy` 1.2.0 (backup in scratchpad
             noras-learning-policy.SKILL.before-20261201.md).
      - **Core stops Hermes runs a restart left behind** (2026-12-01, user: "เตรียมแก้ในจุดนี้ด้วยหากมีเคส
        Alert เข้ามา"): on 2026-12-01 14:05 another session recreated Core during a make-up session; the
        learning run kept going inside Hermes next to the new one, and an alert analysis at 14:44 had to
        share Ollama's 2 slots with both. Now `HermesClient` writes each run id to table `hermes_runs`
        (migration 0017) while it runs, and `serve` stops all leftover runs at start
        (`hermes::stop_leftover_runs`) before any worker starts. Learning and alert runs alike; the
        Discord bot never stops runs. Live since 15:36 (another session's build included it).
        **Lost runs** (2026-12-01 17:15, user: "Deploy fix เลย"): a run created just before Hermes
        restarted is reported "unknown" by the new gateway forever; the zabbix:alerting topic waited
        63 min for it. `HermesClient` now stops and fails a run whose status stays ""/"unknown" for
        `LOST_RUN_SECONDS` (300 s): "Hermes lost the run … (restarted?)".
      - **Make-up 2026-12-01 13:40–18:40 (Zabbix topics, admin chat)** — first session that PASSED
        (12/12, note-5 certified, 1 needed), skill `cisco-switch-snmp-troubleshooting`. Found and fixed
        (memory-guard deployed 19:01, revoke + hermes restart, doctor healthy):
        - **Guard bypass:** after skill_manage refused a create 17× (content had literal `\n`), Hermes
          wrote the SKILL.md with `write_file`. Now `protected_write_problem` blocks file tools and
          terminal/code writes into `/opt/data/skills`, `/opt/data/memories`, `/opt/data/noras`,
          `/opt/noras` (reading stays allowed), and `create_shape_problem` names the literal-`\n` mistake.
          The bypass-written skill was moved to the trash on the user's request (2026-12-01 19:11,
          hermes-tools `/admin/delete_skill`, `~/.hermes/noras/skill-trash/cisco-switch-snmp-troubleshooting-20261201T121130Z`,
          3 memory entries removed with it, recoverable). The topic `zabbix:snmp-cisco` was queued
          again for the 2026-12-02 00:00 session (user: "ใส่คิวรอบหน้า"), together with the
          `noras:zabbix-setup` topic the make-up never reached (rows moved to that session; outbox
          available from 00:00). Manual keys like `zabbix:*` are not planner candidates, so a failed
          one does not come back by itself; zabbix:alerting was queued for the same session by hand
          (user: "ใส่ด้วย").
        - Duplicate notes are filed once (`note_already_filed`).
        - A web-sourced memory entry must be grounded in the session's reads or the notebook's
          evidence ("[noras] skill_manage requires YAML frontmatter" was saved citing SNMP pages).
        - Practical exam cannot run: `noras-exam` gets "Permission denied" on SW-2960S-01 (account
          gone after the 2026-11-30 factory reset); Typhoon also wrote no valid task from a
          troubleshooting-only note. **Fixed 2026-12-01 19:49:** the user recreated
          `username noras-exam privilege 15` on SW-2960S-01 (`write memory`; Oxidized backup shows it)
          and stored the same password with `noras-setup exam-account`. The switch has a new SSH RSA
          host key since the reset (SHA256:HWLqjNcqqQQrzfydT7Fc2M7FU7fTnpABHb5kybnL9/I; the host's
          known_hosts was updated). Advised: a stronger password for this account.
      - **Training-code review fixes (2026-12-02 11:15, user: "แก้ไข 1-5"; guard re-approved,
        hermes-tools + core rebuilt; night 2026-12-02 had 5 NORAS notes rejected, alerting 105 min
        with 0 notes, SNMP never started):**
        1. NORAS notes get evidence: `saved_record` stores, for `noras:doc|code` sources, the file
           passages that best match the note (`noras_evidence`, read from `/opt/noras/{docs,code}`),
           for `noras:live` the matching session tool output. Core masks it (`sanitize::mask`)
           before Typhoon. The certify prompt now treats N.O.R.A.S. docs/code/live data as the
           authority for how N.O.R.A.S. works ("practical/current" also cover the system).
        2. Skills written around the guard: hermes-tools `skill_catalog` marks each skill
           `guarded` (a guard-approved `skill_manage` naming it 1 min after to 10 min before the
           SKILL.md time, `guard_wrote`); Core's 5-min skill loop moves `guarded=false` skills to
           the trash (`/admin/delete_skill`, recoverable) and posts a Discord notice. Works whatever
           the write route (curl -o, wget -O, encoded python…). Checked on the live files first:
           the one real skill is guarded.
        3. A topic gets a fair share of the notes phase: `topic_budget` = remaining time / (this +
           waiting topics), between 30 and 90 min (90 min still gives 5 pages, 60 min 4).
        4. `note_already_filed` dedupes only within the session family, so a topic learned again
           in a later session files its notes there.
        5. Test `grounding_threshold_is_forty_percent` (3 and 4 of 10 words missing pass, 5 is
           blocked); the earlier `*4`→`*8` mutation now fails it.
      - **Review "consider" items (2026-12-02 11:25, user: "แก้ข้อที่ควรพิจารณาด้วย"; core + guard
        redeployed, hook doctor healthy):**
        - Lost Hermes runs follow Hermes v0.23.1's own source (`gateway/platforms/
          api_server_authority_runs.py` `run_projection`, `api_server_runs.py`): statuses are queued,
          running, waiting_for_approval, unknown, stopping and terminal completed / failed /
          cancelled / interrupted. Only "unknown" counts as lost (an empty status no longer stops a
          run), "interrupted" now ends the poll as a failure, and a lost run is ended with
          `POST /v1/runs/{id}/resolve-unknown {admission_id, execution_generation}` (from GET);
          `/stop` refuses unknown runs (`unknown_execution`), so it is only the fallback.
        - `plan_topic` counts only due work (processing, or pending with `available_at <= now()`),
          so a topic queued for tonight does not keep a make-up from planning.
        - Topics queued by hand (origin `admin`, e.g. `zabbix:*`, not `update:`) come back as
          planner candidates after a failed try, at most 3 failed tries in 30 days
          (`ADMIN_TOPIC_TRIES`, `admin_topics_to_retry`); then the administrator decides. At deploy
          `zabbix:alerting` (2 failures) is a candidate again.
        - `memory-guard/src/lib.rs` (1,795 lines) split into modules without behaviour changes:
          settings, stop, util, skills_fs, db, window, sessions, evidence, github, links, sources,
          writes, notes, knowledge, delegation, hook (`lib.rs` only declares and re-exports them;
          private items became `pub(crate)`). All 28 guard tests pass.
      - **Live test of the review fixes (2026-12-02 11:30–14:20, user: "ทดสอบ… จำลองจากสถานการณ์จริง
        รัน AI จริงๆ และทดสอบ…ช่องโหว่"):** make-up 11:37–14:07 (`learning_makeup_windows`, approved
        "admin chat 2026-12-02 (review fix test)") with `noras:zabbix-setup` queued; real Hermes,
        Typhoon and SW-2960S-01.
        - Verified live: Hermes restarted mid-run reports `unknown`; `/stop` answers
          `unknown_execution`, `resolve-unknown` ends it (`cancelled`) — the Core fix is right.
          Canary skill written straight to disk was trashed by Core in 1 min 45 s (item 2). SNMP topic
          got its share (finished in 34 min, 1 note with 2-site evidence); the NORAS topic was stopped
          at its budget (3307 s). Guard replay in the NORAS run's real session: notes get
          `noras:doc|code` evidence (~3.9k chars each), a repeat is filed once, ungrounded or unread
          sources are refused. Swapping the guard binary keeps it active at once (doctor only warns).
        - Found and fixed (TDD, deployed 14:15: core, guard re-approved, hermes-tools):
          - guard holes (live probe; Hermes' own approval check does not flag them either): `curl -o`,
            `wget`, `tar`/`rsync`/`git clone`/`unzip` into skills, redirects after `cd` into a
            protected dir; tools reading/writing `state.db` (the guard's proof of reading), `.env`,
            `auth.json`, hook allowlist, `config.yaml`; the Hermes CLI (`hermes hooks|config|skills…`)
            and `kill 1`/`pkill`/`killall` (`writes.rs`, tests `tests/bypass.rs`).
          - item-2 check covers every file in a skill folder (`newest_file_time`), not only SKILL.md;
            noras evidence never follows a symlink out of its root (`inside_root`).
          - skill writing: gpt-oss sent `\n` as two characters 8× (10 refusals, no skill). The guard now
            repairs such `skill_manage` text and answers `{"action":"modify","args":…}` (Hermes v0.23.1
            `agent/shell_hooks.py`); Hermes' exact refused call now passes.
          - written exam: in a 30-min phase the fixed 20-min reserve left Hermes 1 min, so the main
            answers were skipped silently (0/13). `answer_deadline` = reserve capped at 40 % of the
            time left. Typhoon's key was "A" for all 13 and Hermes printed "A" ×13 with execute_code
            (13/13 in the retest): choices are shuffled (`shuffle_choices`, rand 0.8), one letter for
            ≥5 answers counts as not answered (`looks_guessed`), the prompt forbids tools.
          - NORAS topic searched 55 min (47 steps) without a note: the NORAS prompt now says record
            each note at once and stop after the file budget (MUST record).
          - practical: notes with no task in the device scope (Zabbix/system knowledge) are
            `skipped` (`no_task`), tasks are written before the switch backup, skills still written.
        - Open (needs a decision): Python that builds the path from pieces (`'sk'+'ills'`) still
          writes anywhere; only skills are caught afterwards. The full fix is running terminal/code
          tools in a separate sandbox (Hermes `terminal.backend`) without `/opt/data`.
      - **hermes-sandbox (in progress, plan `tasks/plan-hermes-sandbox.md`, todo
        `tasks/todo-hermes-sandbox.md`; user decisions 2026-12-02: caches only, wiped at every
        restart, no internet, tasks in order with two checkpoints).** Tasks 1–3 done 15:20:
        - Container `hermes-sandbox` (image `noras/hermes-sandbox:latest`,
          `noras-rs/docker/hermes-sandbox.Dockerfile` + `hermes-sandbox-sshd_config`): sshd on 2222 as
          uid 10001, read-only root, cap_drop ALL, no-new-privileges, tmpfs home//workspace//tmp,
          1 CPU / 1 GB; read-only mounts docs, code, skill noras-data, cache-only pg_service.conf.
        - Network `noras_hermes_sandbox` (`internal: true`): sandbox, hermes, both caches,
          hermes-tools, Loki (`noras-database/noras-logs/compose.yaml`). Checked: no internet (name or
          IP), no `/opt/data`, caches + hermes-tools + Loki reachable, primaries not defined.
        - `noras-setup sandbox-keys` (idempotent): client key `~/.hermes/sandbox-ssh/id_ed25519`,
          `~/.config/noras-secrets/hermes-sandbox/{authorized_keys (restrict), pg_service.conf
          (noras_cache, netbox_cache only)}`, host key pinned in `~/.hermes/.ssh/known_hosts` with
          `~/.hermes/.ssh/config` StrictHostKeyChecking yes (gateway HOME=/opt/data). Rebuilding the
          image makes a new host key: run the command again. Checked: unknown host key refused,
          -L/-R forwarding refused.
        - Hermes v0.23.1 facts for task 4: terminal, file tools and execute_code share the backend
          (`tools/code_execution_tool.py:406`; execute_code RPC calls still pass pre_tool_call);
          the ssh backend ALWAYS syncs `~/.hermes` skills/cache into the sandbox and `sync_back()`
          writes changed files back outside the guard → `terminal.sync_back_max_bytes: 0`
          (spike: "skipping extraction", host file unchanged); the image sets
          `HERMES_WRITE_SAFE_ROOT=/opt/data` → set `/workspace` for hermes; `check_cache.sh` needs the
          primaries → cache-only freshness check (task 5).
        - **Task 4 done 2026-12-02 15:40 (user: "อนุมัติ ทำงาน 4"): live Hermes runs its terminal, file
          tools and execute_code in hermes-sandbox.** `~/.hermes/config.yaml` terminal: backend ssh,
          ssh_host hermes-sandbox, ssh_user sandbox, ssh_port 2222, ssh_key
          /opt/data/sandbox-ssh/id_ed25519, sync_back_max_bytes 0, cwd /workspace; compose hermes env
          `HERMES_WRITE_SAFE_ROOT: /workspace`. Verified by real runs (uid 10001, no /opt/data, no
          internet, cache reachable, guard still blocks). Rollback (tested): restore
          `~/.hermes/config.yaml.bak-before-sandbox-20261202` (cwd /workspace does not exist locally, so
          not just the backend line), remove HERMES_WRITE_SAFE_ROOT, `compose up -d hermes`.
        - **Task 5 done 2026-12-02 16:00 (user: "ทำงาน 5 ต่อ").** `noras-data/scripts/check_cache.sh`
          is cache-only: standby, replay not paused, WAL stream present, replay >= receive within 30 s
          (after a restart the receive LSN restarts behind the replayed one), plus Zabbix replication
          items of the primary read from noras_cache (>= 1 standby, lag <= 16 MB, <= 5 min old).
          Tested OK / FAIL (cache stopped) / OK after restart. Skill noras-data 1.1.0: caches only, on
          FAIL tell the admin (old script: work/check_cache.with-primaries.sh). Practical exam path
          from the sandbox to hermes-tools /exam/cli tested on SW-2960S-01 (`show clock`). Hermes
          v0.23.1 denies execute_code in unattended API runs on the ssh backend (tools/approval.py
          `check_execute_code_guard`: ssh is not an isolated container backend); terminal is used
          instead — kept. Checkpoint B = tonight's 00:00 session.
        - **Make-up 2026-12-02 16:15–21:15 + review fixes (user: "อนุญาต และอุดช่องโหว่ … review …"),
          deployed 21:30–22:00** (findings: `work/makeup-20261202/findings.md`):
          - **hermes-sandbox-gate** (`noras-rs/docker/hermes-sandbox-gate.Dockerfile` +
            `hermes-sandbox-gate-nginx.conf`, nginx as www-data, read-only, cap_drop ALL). Review found
            the sandbox could reach Hermes' dashboard (:9119, password login with NO rate limit in
            Hermes v0.23.1 `hermes_cli/dashboard_auth`) and API (:8642, key), and could POST to
            Loki (push/delete: plant or erase logs; book ch. 6/22). Now Hermes shares no network with
            the sandbox: hermes is on `noras_hermes_gate` (internal, 10.242.17.0/29, fixed because
            Docker Desktop's address pools are used up) where the gate has the alias `hermes-sandbox`
            and passes TCP 2222 to the sandbox sshd (alias `sandbox-sshd`; same host key, config and
            known_hosts unchanged). On `noras_hermes_sandbox` the gate has the alias `loki` and
            passes GET on Loki's read API only (push/delete/config/flush → 403). Loki left
            `noras_hermes_sandbox`; hermes-tools uses `LOKI_URL=http://noras-loki:3100`. Verified from
            the sandbox: hermes has no DNS/route, Loki reads 200, writes 403; Hermes ssh works.
            Rollback: `work/compose.server-ubuntu-1.before-gate.yaml`,
            `work/compose.noras-logs.before-gate.yaml`, `compose up -d` hermes, loki, sandbox.
          - Guard OFF_LIMITS (second layer): SSH keys (`sandbox-ssh`, `.ssh/`, `id_ed25519|rsa|ecdsa`),
            `noras-secrets`, `/secrets`, `hermes:9119|8642`, Loki push/delete/flush/config. Replayed
            all 815 past tool calls: 0 would be blocked.
          - Skill files changed around the guard (hermes-tools `skill_catalog` "guarded"): the time is
            the later of mtime and ctime (live probe: `touch -r SKILL.md` back-dating passed), and any
            symlink in a skill makes it unguarded (Core moves it to the trash). Restore a trashed
            skill with `mv`, not `cp` (a copy gets a new ctime).
          - hermes-tools `limit_result`: Core-only tools (learning_record, notebook, skill_catalog,
            device_specs) are sent whole up to 4 MB or fail with an error, never cut inside JSON
            (both exams of the make-up failed: learning_record was 50,013 chars, cut at 50,000).
          - Core stores a topic result as "<n> notes recorded by the guard. Hermes said: …" (n from
            learning_record since the topic started; Hermes said 4, the guard filed 2). 0 → retried
            like an empty topic; hermes-tools down → Hermes' reply kept.
          - **Written exam: no tools at all** (guard `exam_tool_problem`, session kind "exam", 22:00).
            Before, only web/browser were refused there; 8 past exams show `skill_view` and
            `execute_code` calls, and terminal/read_file/search_files/session_search could open the
            documents or old sessions instead of the notes. Live check: terminal refused, Hermes
            answered from the request. The answer key stays in Core's memory until the answers are
            in (not in the DB, so not in the cache); the practical is graded on Core's own show
            commands. Practical, learning and skill writing keep their tools.
          - **Certification appeal (user decisions 2026-12-02 22:40, grill-me; CODED + TESTED; deploy
            scheduled 2026-12-03 06:30 by `work/deploy-20261203/deploy.sh` (user), then a 5-hour make-up
            "L2 vs L3 switch + basic configuration" (topics config:l2-vs-l3, config:l2-basic, config:l3-basic)).** `analysis/appeal.rs`,
            migration `0018_cert_appeals` (`learning.cert_appeals`). Each note is judged on its own.
            A refusal must give criterion, the exact claim of the note, the standard, and decisive
            evidence (`evidence_key` + exact `evidence_quote`, or `checked` sources when evidence is
            missing); Core checks claim and quote word for word (normalised spacing/case/quotes). A
            void refusal is judged again (MAX_REJUDGE 2, not an appeal). Hermes then ACCEPTs or
            APPEALs (prompt "N.O.R.A.S. exam appeal …" = guard kind exam: no tools; only the evidence
            saved with that note; it may cut claims, never add; no answer = accept), at most 3
            appeals; Typhoon answers every point and, on a pass, says why and why the earlier verdict
            was wrong. After 3 failed appeals the refusal is final, unless Core found a weakness
            (a void verdict left, criteria changed while the note did not) → Admin decides on
            `/skills` (Zabbix Super admin, final). Rounds left at the deadline (< 10 min) are
            `pending` and continue at the start of the next session (Act::Learn, once). Discord
            report: per note ✅/❌, appeals, which appeal passed, reason, "รับรองครบทุกโน้ต". Skills
            use the revised text of a note that passed on appeal; notes certified later (resumed
            appeal or Admin) are written by the next practical (`used_at`). NetBox spec clashes stay
            Core's own authoritative refusal (appealable).
          - **Alerts pause learning (user decisions 2026-12-03 06:29, grill-me Q1–Q8; deployed 06:42).**
            An alert Core analyses (severity 0 urgent, or >= 2) holds `ALERT_GATE` (integrations/hermes.rs);
            every learning run (learning request, exam, review, appeal, skill writing, resolution
            learning) stops within ~3 s, its Hermes session is the snapshot; when no analysis or post is
            left (FIFO, one alert at a time) the run continues in the SAME session (POST /v1/runs with
            `session_id`, tested live: the continued run remembered the first message) and its deadline
            grows by the time waited. The practical exam instead stops, closes the device tool,
            restores the switch and starts over (status `paused`). Each pause goes to
            `learning_pauses` (migration 0019); the session end (night or make-up) is extended by
            them, and the guard's window (`extended_session`, read from the cache) follows. Discord:
            "⏸️ พักการเรียน …" / "▶️ กลับมาเรียนต่อ … ขยายเวลา N นาที". Background review (decision 7):
            Core writes Hermes' managed config `~/.config/noras-hermes-managed/config.yaml` (hermes
            /etc/hermes ro, core /hermes-managed rw): nudge_interval 0 in learning sessions, 1 outside
            (re-read per run, no restart; tested). Rollback: work/compose.*.before-alertpause.yaml.
          - Guard fixes 2026-12-03 05:31: "community" is a secret only as an SNMP community string;
            a skill_manage patch may name the skill only in its header (name filled into the save log).
          - Skills written from notes take their certification from those notes (2026-12-03 06:16).
          - Make-up 2026-12-03 06:43–11:43 (L2 vs L3 + basic configuration; deploy time given back).
          - **Deployed 2026-12-03 13:34–13:44** (after the failed account rename stopped Docker
            11:47–13:25; NetBox redis AOF truncated by 151 bytes with valkey-check-aof --fix, backup
            appendonlydir.bak-20261203 in volume noras-netbox_netbox-redis-data):
            - Guard (user decisions): values (IPs, numbers, `commands`) must be in the CITED pages;
              a cited page about another model must be named in the note (NORAS_DEVICE_FAMILIES,
              default 2960-s); only opened pages (web_extract/browser) count as read or as evidence,
              never search results; a site's home page is never a source; skill installs from tools
              refused (`npx skills`, `skills add`); a reworded resend of saved skill pointers is
              acknowledged. Replay on 36 past notes: 19 flagged, all true cases.
            - External skills (Admin installs on the host with `npx skills add`): hermes-tools
              `external_skills` (Hermes skills root + ~/.agents/.skill-lock.json, read-only), Core
              table learning.external_skills (migration 0020), scan with the guard's patterns, one
              Discord summary per sync, /skills section "🔌 สกิลภายนอก". 31 found at first sync
              (11 with scan findings). Hermes suggests with `SKILL-SUGGEST: owner/repo@skill — why`.
              Live test: Hermes' `npx skills add` refused by the guard. Policy 1.4.0.
            - Background review: Core pins memory.nudge_interval AND skills.creation_nudge_interval
              to 0 in learning sessions, nothing outside.
            - Appeals: claims checked against the masked note; a void refusal goes to the Admin even
              if Hermes accepts. Make-up note-2 (10.0.0.1 from a 2960-L guide) is in the Admin queue.
          - **Typhoon supervises the learning (user decisions 2026-12-04 05:10, grill-me Q1–Q9; deployed
            2026-12-04 05:38–06:10).** `analysis/supervisor.rs`, migration `0021_topic_supervision`
            (learning.topic_plans, learning.topic_watch; learning_topics.started_at, .supervision).
            - Fixes from the 2026-12-04 08:00–13:00 make-up (deployed 13:02): reading list and checkpoints
              must cover two different sites (cisco-only hints never make a valid note); `ask_json` retries
              once with 2× tokens and its error keeps the raw answer head; the note check lists only broken
              rules (claim = note words); an appeal revision must keep the note's `src:` line whole.
              Topic check (2026-12-04 13:40): a suggested page that loads must hold the topic's feature
              words (`topic_terms`: no digits/model tokens, no generic words; all of ≤2, else all but one),
              else PageCheck::OffTopic and it is left out (RFC 3804 for errdisable recovery was cut).
              Open: Typhoon still often suggests cisco.com only (blocked, unchecked) despite the 2-site rule.
              Superseded 14:30 by the source-list decisions below (Core gives search terms, not URLs).
          - **Timeout fixes from the VLAN make-up (2026-12-04 18:15–21:15, deployed 2026-12-05 06:38; log
            work/vlan-run-20261204.md).** Every topic of that make-up and of the 00:00 night ended with 0 notes.
            - Hermes `delegation.gateway_mode: inline` (/opt/data/config.yaml, set 19:35, backup
              config.yaml.before-20261204-gateway-inline): under `auto` an API run delegated in the background and
              ended its turn ("Awaiting Typhoon results"), so the run finished with no notes.
            - Core `EventFeed` (integrations/hermes.rs): one SSE subscription for the whole run. Hermes v0.23 drops a
              run's event buffer 300 s after the run starts when nobody is subscribed (`_RUN_STREAM_TTL`,
              `_sweep_orphaned_runs_once`); Core used to read 3 s a minute, so after minute 5 every read was 404 and
              Typhoon's checkpoints saw nothing ("no pages visited") and steered the same advice again. Only tool.*
              events are kept; a lost stream is told to Typhoon (`feed.lost`). Log line per tick: "watch <run>: N events".
            - Helper prompt: the Typhoon helper must open pages from at least two sites (Cisco + another on the list);
              it had opened 7 cisco.com pages only, so no note could have its second site.
            - memory-guard: `host_name_found` takes whole trusted site names out first ("netbox.dev" matched the
              Zabbix host "netbox", refusing every helper call); `topic_terms` counts NETWORK_ACRONYMS (VTP, STP, PoE,
              ACL …, whole words); the helper may read fetched pages in ~/.hermes/cache/web/ (sandbox), where they are.
            - Open (pre-existing): host names are not normalised (SW_2960S_01, double spaces), Zabbix visible_name not
              checked, a topic with no feature word passes any page (these three: fixed 2026-12-05, see below).
            - **Open items 8–11 (user 2026-12-05 morning, deployed ~07:10):**
              - 9: the guard's host-name check (`host_name_found`) ignores fullwidth/zero-width characters and
                '-' '_' '.' spaces between parts ("SW_2960S_01"); names of 3 letters or fewer count only as whole
                words; host-like words of Zabbix visible names count too (`host_like_words`). Topics named by a
                versioned protocol have feature words ("IPv6", "OSPFv3", "802.1X").
              - 10: PUBLIC_PRODUCT_NAMES (netbox, oxidized, guacamole, Zabbix server, Hermes Agent): the product
                name alone may leave the host (docs, searches); our host's address ("netbox.x.lan", "netbox:8080")
                may not. readthedocs.io, github.com, apache.org may be named (PUBLIC_DOC_SITES; not note sources).
              - 11: the run stream carries only subagent.start/complete of the helper (Hermes drops the child's tool
                events); Core shows them to Typhoon ("helper started/done, N tool calls, summary") and holds a
                checkpoint while the helper runs (a steer would wait anyway), at most one extra interval.
              - 8 (not fixable in our code): Ollama 0.40.17 answers HTTP 500 "error parsing tool call: raw='…'" when
                gpt-oss writes its final text where a tool call is expected (upstream ollama/ollama#12884, open);
                the text is lost. Hermes retries the call (3 attempts). Seen 6 times in 40 h. Options later: a newer
                Ollama with a fix, or a Hermes-side fallback that keeps the raw text.
            - **Known limit, accepted for budget (user 2026-12-05):** gpt-oss:20b runs on CPU, 1–13 min per model step and
              ~25 min per context compaction, so a 90-min topic fits ~15–30 steps. Can be raised later if wanted: a GPU
              (or a faster CPU / more RAM channels) for Ollama, or a smaller/faster local model for the helper side.
              Nothing in the code depends on the speed; budgets are in HERMES_LEARNING_PHASES and the topic budget.
          - **Phases move up when one ends early (user decisions 2026-12-04 ~17:45, grill Q1–Q8; core with
            migration 0024_session_phases, deployed 17:48).** Before: phases were fixed clock times
            (learning to 03:00, written to 04:00, practical to 05:00), so a finished phase left idle time and a
            skipped practical kept the session open to 05:00. Now (`learning::decide` + `Progress`, only when
            the exam runner exists):
            - Learning ends early when no topic is pending (before the learning clock end) or processing AND
              (enough topics with notes OR the planner found nothing), seen at two checks ≥ 9 min apart
              (`idle_since`); Discord "📚→📝 … เริ่มสอบข้อเขียนเร็วกว่ากำหนด …".
            - Each phase keeps its normal length from its real start: written = 1 h from learning's end;
              practical starts when the written exam has its result (status ≠ running) and gets the rest
              of the session after the written phase (sess.end − written clock end, so given-back alert
              time is kept); Discord "📝→🧪 …".
            - Practical completed/skipped/failed (or no practical configured) -> Act::Close: closed_at in
              learning.session_phases; Core treats the session as over (background review, admin-confirmed
              resolutions may run; the resolution gate now asks "is the session ahead still open");
              the auditor's night audit ready_at moves up to the close time; Discord "🏁 ปิดรอบเรียน …"
              with the real phase times. Make-up sessions follow the same rules. Guard unchanged (exam web
              blocks go by session kind).
          - **Auditor AI "ผู้ตรวจการ" (user decisions 2026-12-04 evening, grill Q1–Q15; deployed ~16:50:
            core (migration 0022_auditor) and memory-guard (previous: work/memory-guard.before-20261204-auditor;
            hook revoked, hermes restarted, hooks doctor healthy)). Code: noras-core analysis/auditor.rs,
            integrations/gemini.rs; guard auditor_rules.rs.**
            - Gemini `gemini-3.8-flash`, FREE tier (Google may use the data and humans may read it), via the
              Interactions API (POST v1beta/interactions, x-goog-api-key, Api-Revision 2026-05-20,
              response_format JSON schema). Gemini 4 Live was refused: WebSocket audio model, no
              structured output, 131k input. Key: user puts GEMINI_API_KEY in
              ~/.config/noras-secrets/gemini.env (core env_file, optional); without it the auditor is off.
              Settings: NORAS_AUDITOR_ENABLED (true), NORAS_AUDITOR_SHADOW (true = report only),
              NORAS_AUDITOR_MODEL, NORAS_AUDITOR_DAILY_TOKENS (1 500 000).
            - **Guard + Gemini topic check (user decisions 2026-12-05 Q1-Q5, "yes to all")**: the guard counts
              words (strict); when that says a cited page or a learning search is OFF the topic, the guard
              asks Core (POST /internal/guard/topic-check, Bearer GUARD_CORE_TOKEN from
              ~/.config/noras-secrets/guard-core.env; the guard reads the same value from
              /opt/data/noras/guard-core.token) and Core asks Gemini by meaning (redacted; topic, query or
              URL, title, 3000-char page excerpt; never the note). Only those two rules; security rules
              and the other note rules stay with the guard alone. Only Core's `applied: true` lets it
              through; no key/quota/Gemini down/timeout = still blocked. Waits: 8 s per model
              (`ask_chain_with` quick, one round, no all-down notice), Core 25 s, guard 30 s, Hermes hook
              45 s with **fail_closed: true** (2026-12-05: before, a guard that timed out or crashed let the
              tool through). **Role change (Q5)**: this is the one place Gemini may let something through
              (not tighten-only); such a note still goes through Typhoon's exam and certification. Shadow
              first: NORAS_GUARD_GEMINI_SHADOW (default true) records the verdict in
              auditor.guard_topic_checks and the guard still blocks; compare after the 2026-12-06 night,
              then the user decides to set it false.
            - Redaction before anything leaves (`auditor::redact`): comment and secret config lines,
              serials, credentials/tokens, IP/MAC, our host names (Zabbix hosts + devices) -> [HOST].
            - Only observes (Q1/Q5): never teaches, writes questions or grades. Acts by holding a certified
              note (auditor.holds; /skills section "🛡️ … รอ Admin": release -> cert_appeals admin_certified,
              used by the NEXT skill writing; reject), withholding a steering hint that hands over content,
              removing leaked questions (only while ≥10 remain, else every certified note is held).
            - Checkpoints (Q10): topic plan (blind plan + comparison; disagreement -> Typhoon revises once
              (`supervisor::vet_with` feedback), still different -> Typhoon's plan used + flag); each steer;
              exam questions vs the night's guidance (quote must be real); after certificate+appeals:
              decision review (lenient/harsh/invented_text/weak_appeal, quote must be real), 20 % question
              sample, notes saved after the questions / copying a question (code). Night audit after the
              practical (ready = exam deadline + 70 min), loop every 10 min, retried 12 h, then the night's
              certified notes are held (Q12). Discord "🛡️ รายงานผู้ตรวจการ" + immediate notices.
            - Q7: every learning/exam/practical call Core makes to Typhoon is kept masked in auditor.ai_calls
              (`ExternalAIClient::recorded`). Schema auditor: Core role owns it (created by the superuser:
              Core's role may not create schemas — the first deploy failed on this, core was down 6 min);
              role hermes has no grant.
            - Guard rules (Q6): kinds search_query / fetch_url / note_text, BLOCK only, regex must compile,
              catch its real example from the log and none of BENIGN. Shadow -> status proposed (Admin can
              activate on /skills), else active. Guard reads them with role noras_guard (password
              NORAS_GUARD_DB_PASSWORD in server-ubuntu-1/.env, section [noras_guard] written by
              make-pg-service.sh; SELECT (kind, pattern, status) only); hermes-sandbox has no such service.
              The block message never shows the rule.
            - Shadow mode for the first 2 nights (Q15), then the user decides to turn it on.
            - **VLAN make-up 2026-12-05 09:40–12:40 (log work/vlan-run-20261205/, report-th.md).** 0 notes in 2
              sub-topics. Fixed + deployed 12:47: (F3) Hermes' API admission path sends no subagent.* events, the
              helper result reaches Core only as delegate_task's tool.completed preview (≤500 chars), which Core cut
              to 160, so every checkpoint said "search again" and Hermes re-delegated; now a "helper done" line of
              600 chars, helper_running also from delegate_task start/complete, and the checkpoint prompt forbids
              advising a new search when the helper found pages from two sites. (F6) guard URL regex took a
              sentence's full stop ("swvlan.html.") -> "not read"; a URL no longer ends with . : ! ?. Open (Admin):
              F1 Hermes v0.23 delegate_task has no model-facing `toolsets` (ignored; children inherit the parent's
              tools, only the guard's child_tool_problem keeps them to web) while prompt and guard demand it;
              F7 tell which read page holds a missing value; F2/F4 whole-page reads fill the 64k context.
              All fixed + deployed 13:44 (user "แก้ทุก F ตอนนี้"): F1 prompt gives delegate_task(tasks=[{"goal":…}]),
              guard no longer demands toolsets (a non-web toolset is still refused; child_tool_problem allow-list
              is the only boundary: re-check sessions.source = 'subagent' after every Hermes update); F2/F4
              guard cache_read_problem: read_file under the web cache needs limit <= 200 in learning sessions,
              prompt/skill 1.7.0 say search_files first; F7 cited text includes the cached full page of each
              opened cited page, refusal names the read page holding the value (value_hint).
            - **Model order, tiers, 429 fallback, per-job caps (user decisions 2026-12-05 grill Q1-Q9,
              "yes to all" except Q5 = Gemini only; core with migration 0026_auditor_caps).** Replaces the
              chain below where they differ. Light chain NORAS_AUDITOR_MODELS_LIGHT (default 3.5-flash-lite,
              3.1-flash-lite, 3.6-flash, 3.8-flash, 4-hydrogen) for guard, steer, plan, leak, test; Heavy chain
              NORAS_AUDITOR_MODELS_HEAVY (default 4-hydrogen, 3.8-flash, 3.6-flash, then the lite models marked
              "small model" in the report) for certificate and night audit. NORAS_AUDITOR_MODELS is no longer
              read. At most MAX_TRIES = 3 models per question. 429 -> that model rests Retry-After (header or
              error.details retryDelay) or 60 s, max 1 h, then the next model; RPM/TPM are no longer learned
              from 429s (0026 cleared learned_rpm/tpm). Caps NORAS_AUDITOR_CAPS
              "guard=15,steer=6,plan=3,night_parts=6,night_total=150": guard 15 Gemini questions per topic per
              12 h (the same page/search for the same topic within 12 h reuses the earlier verdict, error
              'reused'; over the cap = 'cap', the word count stands), steer 6 per topic, plan 3, leak and
              certificate 1 per exam, night audit at most 6 parts, 150 calls per Bangkok day in total.
              Every capped job in auditor.job_asks; the report says "⛔ ถึงเพดานการเรียก Gemini".
              Live 09:28: 3.5-flash-lite gave a bad answer (rested 2 min), 3.1-flash-lite answered; the repeat
              was reused. Retry-After parsing is unit-tested, not yet seen live.
            - **Model chain + own token counting (user decisions 2026-12-04 ~17:30, grill Q1–Q6; core with
              migration 0023_auditor_models; analysis/auditor_models.rs).** No API shows the free-tier limits
              (checked live: no rate-limit headers; models.list only has token windows; limits only on the
              AI Studio page behind a login). Chain NORAS_AUDITOR_MODELS (default 3.8-flash, 4-hydrogen,
              3.7-flash, 3.6-flash, 3.5-flash, 3.5-flash-lite, 3.1-flash-lite), two rounds 20 s apart.
              503/500/504/timeout/bad answer -> next model, this one rests 2 min; 429 rate_limit -> rests
              2 min + learns RPM or TPM (90 %); 429 quota -> skipped until midnight Pacific (15:00 Bangkok)
              + learns RPD; 400/404 -> skipped 24 h. NORAS_AUDITOR_LIMITS "3.8-flash=10/250000/250"
              (RPM/TPM input/RPD, "-" unknown) beats learned limits; a request that would pass a known
              limit skips the model before sending. Every attempt in auditor.model_calls; chars per token
              per model corrected by each answer (auditor.model_state). Request timeout 45 s + 3 s per
              1000 tokens, max 180 s (a hung 3.8-flash held a 44-token request 180 s). Night audit in parts
              of NORAS_AUDITOR_CHUNK_TOKENS (40 000, at 2.5 chars/token), 30 s apart, resumable
              (night_audits.report.parts), joined by one summary call. Report "📊 การใช้ Gemini" per model.
              `noras-core diag auditor-test` = one live request through the chain + usage. Live 17:27:
              3.8-flash and 4-hydrogen 503, 3.7-flash timeout, 3.6-flash answered (53 s in all).
          - **Source list enforced + Typhoon helper first (user decisions 2026-12-04 afternoon, grill Q1–Q12;
            deployed 14:30: memory-guard (previous: work/memory-guard.before-20261204-tiers; hook revoked,
            hermes restarted, hooks doctor healthy) and core; policy SKILL.md 1.6.0).**
            - One list: memory-guard `settings.rs` TIER_A/TIER_B (+ developer.cisco.com); noras-core
              skills.rs uses `memory_guard::domain_tier`; a test keeps SKILL.md in step (cargo.sh mounts
              server-ubuntu-1/hermes/skills read-only at /policy-skills).
            - Cisco GitHub orgs cisco/CiscoDevNet/CiscoTestAutomation (Verified, any stars) = tier A;
              every Cisco page/forum/repo is ONE source (`source_key` → "web:cisco").
            - Guard, nightly internet learning (`learning_web_problem`, hook.rs): no web_* before a
              delegate_task (the Typhoon helper); web_search must name a topic word or the model
              (`search_query_problem`); web_extract/browser only on A/B hosts (`fetch_host_problem`,
              GitHub per repo). A cited page without the topic words is no source (`page_on_topic`).
              Topic = "Topic:" line of the learning request (`session_topic`).
              2026-12-05 (user "fix all"): topic words are singular (vlans=vlan), filler words dropped
              (running, including, capture, event...), 5+ letter words ending in e match their forms
              (create=creating); a page needs 60% of the topic words (min 2; 1-2 words: all); a search
              may name the model number alone (2960); every read of a page counts and #section = same
              page; the refusal names only the missing words (tests/guard_flex_20261205.rs).
              08:15 (user "fix what is still loose"): "mode" is generic; 4-letter topic words count as
              whole words only; the on-topic check also reads the full cached page of a page the
              session read (`topic_page_text`, /opt/data/cache/web/extract-index.json); the model alone
              carries a search only with generic words (`feature_words`).
            - Q10 fix: a page counts as read only from a web_extract RESULT with content
              (`pages_read`); the call arguments used to count, so failed URLs were "read".
            - B-only notes: guard accepts ≥2 B sites with `[note] [B-only]` + conf ต่ำ (`tier_mix_problem`);
              certification asks Typhoon for b_only {no_tier_a (searches recorded as topic_watch
              kind "search"), feedback_key/quote (checked word for word), commands_safe}; a failure is
              not re-judged/appealed; risky commands → needs_admin (report tag "รอ Admin").
            - Core's Typhoon gives search terms only (reading list and checkpoints); the learning prompt's
              FIRST step is delegate_task with the topic and the site list.
            - Not yet seen live: the hook rules and the helper run only in a nightly learning session.
            - Verify + split (Q1–Q4): the picked topic goes to Typhoon (scope, device, not_duplicate,
              official_docs). Size rule: one feature, ~4 commands, one model, 1–2 vendor pages; 2–6
              sub-topics `<parent>/<slug>`, learned in order, one try each, as many as a night allows,
              the rest next night (sub-topics of a started plan come first). A topic that timed out is
              ALWAYS split. Refused non-admin topic -> plan status admin, Discord, `/skills` section
              "🧭 หัวข้อเรียนที่ Typhoon ไม่ผ่าน" (allow -> whole / drop). Admin topics are never refused,
              only reported. Typhoon down -> learned whole, report "ไม่ได้ verify"; a timed-out topic
              waits instead. A sub-topic failing 3 times leaves the queue.
            - While learning (Q5/Q6): Typhoon's reading list (Core checks each page: loads -> passed;
              403/429 -> passed marked "NOT checked" because www.cisco.com refuses every bot request;
              broken -> dropped). Hermes v0.23.1 `GET /v1/runs/{id}/events` (SSE tool events) every
              60 s; checkpoint every 20 min; Typhoon's hints go into the SAME run with
              `POST /v1/runs/{id}/steer` (no stop, no lost context; tested live 06:00: event seen,
              steer accepted and obeyed). Hints only: guard rules unchanged. Never in exams.
            - Note check (Q8): each note the guard filed is checked by Typhoon against NOTE_POLICY
              (P1–P7) within ~1 min; a flag must name the rule, the claim and decisive proof
              (evidence_key may be "note"); Core checks it word for word (appeal::rejection_problems).
              Hermes hears of it at the next checkpoint; a standing flag refuses the note at
              certification (criterion "policy"), Hermes may appeal 3 times.
            - Certification (Q7): 4th criterion `on_topic` (note -> the topic that started last before
              it); "certified" decides (skills.rs no longer passes a note on the three old criteria).
            - Report (Q9): section "🧭 Typhoon คุมการเรียน" (splits and progress, refused/unverified
              topics, checkpoints/steers/note checks, flagged notes and their outcome).
            - Fixed in passing: `exam::parse_json` tried `[` before `{`, so an object ending in a list
              came back as that inner list (Typhoon's plan failed "no criteria").
            - Live dry runs: `noras-core supervise-dry vet|reading <topic_key>` and `supervise-dry steer`
              (inside the core container; nothing saved). Policy skill 1.5.0 (section "The examiner
              during learning").
            - Incident 2026-12-04 05:52: Hermes refused new sessions ("retired WAL generation held by
              PID 183"): state.db-wal/-shm were re-created by root at 03:10 while the gateway held the
              old ones. Fixed as `hermes doctor` says: restart hermes (never delete the WAL); the
              writes after 03:10 are kept in /opt/data/state.db.retired-wal-20261203-225211-183.
            - At deploy: config:edge-protection and config:basic-device have 3 failures (Admin decides,
              ADMIN_TOPIC_TRIES); tonight's candidates are l2-vs-l3 (will be split), vlans-ports,
              zabbix:alerting.
            - Admin (chat 2026-12-04 06:13: "นำกลับมาตอน 8.00 น วันนี้"): both brought back as Typhoon's
              split plans (`supervise-dry vet <key> --save`, 4 sub-topics each; sub-topics of a split plan
              are planned even when the parent used up its tries) and a 5-hour make-up 08:00–13:00.
          - Was open (decided 2026-12-03 Q7): Hermes' background review (`memory.nudge_interval: 1`) re-reads
            the whole topic (~36k tokens, 20 min) while the next topic starts; both slow down on the
            CPU and the VLAN topic timed out.

      - **Core stops Hermes runs it stops waiting for** (since 2026-11-27, user decision).
        Before this, a plain chat completion kept running after Core's timeout (the ISR 2900
        topic ran from 09:52 to ~11:50, Ollama ~2000% CPU, and the night before until 05:13).
        `HermesClient` now uses Hermes' async API: `POST /v1/runs` → poll
        `GET /v1/runs/{id}` → at its deadline `POST /v1/runs/{id}/stop` (cancelled within
        ~3 s). Each run has its own session. A timeout while starting a run is still not
        retried. The leftover run was stopped by restarting the hermes container (11:51).
      - **Skill catalogue and Zabbix skill board** (since 2026-11-27, user decision):
        - Schema `learning` in database `noras` (owned by `noras_core`; init
          `07-create-learning-schema.sql`, migration 0012) has `skills`, `skill_events` and
          `update_requests`.
        - Every 5 minutes Core (`app/analysis/skills.py`) reads hermes-tools `skill_catalog`
          and fills the schema. Category comes from plain keyword rules: device, Class
          (Switch L2/L3, Router, Access Point, Firewall), OSI layers, kind of knowledge.
          Each card shows: created when/by (Hermes gpt-oss), who taught it (sources with
          tier), certifier (Typhoon), where the topic came from, days learned, next update
          (+90 days or an admin request), and the full text.
        - Core pushes everything to Zabbix host `hermes-skills` "Hermes Skills" (group
          `NORAS/Learning`): LLD `noras.skills.discovery`; per skill `noras.skill.status/age/info`
          with tags class/device/layer/kind; host items `noras.learning.current` (learning now),
          `last_exam`, `skills.board/total/certified/queued`; trigger prototype (Information)
          "not certified"; dashboard "N.O.R.A.S. Skills"; menu `NORAS → Manage skills (Admin)`.
          Setup: `setup_skills_monitoring.py` (Admin).
        - Core page `/skills` (127.0.0.1:8000) lets an admin update one skill or a whole
          category (queued first in the next session, or at once with a 2-hour make-up), or
          delete a skill. Every action needs a **Zabbix Super admin user name and password**,
          checked through the Zabbix API and never stored; the actor is recorded.
        - Delete moves the skill and its memory entries to `~/.hermes/noras/skill-trash`
          (recoverable). It goes through hermes-tools `/admin/delete_skill`, which needs
          `HERMES_TOOLS_ADMIN_TOKEN` (Core only). hermes-tools mounts skills/network, memories
          and skill-trash read-write for this.
      - **Skill create shape** (2026-11-27, after a night with 0 skills): Hermes put
        `category: network` in the SKILL.md frontmatter, left out `name`, then moved
        `description` out of the frontmatter, and the guard blocked all 31 tries. Now
        the policy skill and Core's topic prompt show the exact call (`name` and
        `category` are operation fields; `description` is inside the frontmatter).
        The guard's block message says what is wrong and shows the right call
        (`create_shape_problem`, tests in `server-ubuntu-1/hermes/tests/`). The rules
        themselves did not change.
        - Verification make-up (user decision 2026-11-27): 08:00–12:00 the same day,
          4 hours (longer than the usual 2-hour button make-up, approved directly by the
          administrator in chat), with the same topics as the night. If the skills are
          created, build the `learning` schema next; if not, notify, fix, retest, then
          build it.
          - Result: the first skill was created (08:22). The exam scored 10/10 but nothing
            was certified (`grounded: []`). Cause: the guard stored only the first 1500
            characters of each page (the untrusted-data notice and the page header), and
            the exam cut that to 1200 characters.
          - Fix (2026-11-27): `evidence_for()` takes the result for exactly that URL and
            picks the passages that share rare words with what Hermes saved (500-character
            windows, IDF weighting, up to 4000 characters). The exam sends up to 4000 per
            page and 24000 in total. A dry run on the same skill grounded 7 claims and
            rejected it only for really unsupported ones.
          - Rule added: **one skill per device model/family and topic**. Hermes had patched
            3560CG content into the 2960S skill; the policy skill and Core's prompt now say
            that a skill about another model does not cover the topic.
        Details are in `server-ubuntu-1/README.md`.
      - **Alert drill, levels 0–5 (2026-11-30, user request; "simulated in Zabbix" chosen over really
        loading the switch):** `noras-setup zabbix-fault cpu-levels [from] [to]` (Admin password typed
        by the user) creates, one level at a time, the trigger "NORAS drill: CPU at 100% (simulated)
        level N" on the switch's real CPU item (`system.cpu.util[cpmCPUTotal5minRev.1]`). It waits
        for Core's analysis and the Discord update, then closes the problem and deletes the trigger;
        `cpu-levels-stop` removes leftovers. The switch is never touched. Log of the run:
        `work/cpu-levels-drill-20261130.log`. Results:
        - Every level raised a problem; levels 2–5 took ~272 s because the CPU item polls every 5 min.
        - Levels 0 and 2–5 were analysed by GPT tools + Typhoon in 9–15 min and posted to Zabbix.
          Level 1 was not analysed (rule).
        - Levels 0 and 5 repeated on Discord after 5 min.
        - No trace was stored (drill filter).
        - Problem found: the Discord analysis update arrived for levels 0 and 2 only. The drill
          closed the problem and deleted the trigger seconds after Core's message, before Zabbix
          sent the update. Fixed afterwards: the drill waits up to 5 min for a Discord message sent
          after the analysis. Levels 3–5 Discord updates have not been re-tested.
      - The external AI (Typhoon) is not trained. It only receives learned
        knowledge inside the masked summary.
    - Hermes Agent: receives Zabbix alerts via N.O.R.A.S. Core, analyzes them,
      and returns the analysis to Core. Core stores it and posts it to Zabbix
      Alerting, which notifies the admin on Discord.
    - **Hermes cache** (since 2026-11-25): `hermes-cache-noras` and
      `hermes-cache-netbox`, read-only PostgreSQL hot standbys that stream from
      `noras-postgres` and `netbox-db`. Hermes reads from them and checks that the
      cache matches with skill `noras-data`.
      **Since 2026-12-01 (user decision, spec `spec/SPEC-hermes-least-privilege.md`): role
      `hermes` reads operational data only: NOSUPERUSER, no writes, no secrets.** It replaces
      the "full access / SUPERUSER" of 2026-11-25.
      - Grants: `noras-database/roles/hermes-least-privilege.sql` (noras) and `.netbox.sql`
        (netbox), re-runnable; **run them again after a Zabbix or NetBox upgrade**. public/learning/
        noras_zabbix: everything (+ future tables of noras_core/postgres). zabbix: every table except
        20 secret tables (macros, tokens, sessions, interface_snmp, …) and without secret columns
        (pass/psk/secret/token/key/community/securityname…). guacamole: nothing. NetBox: no
        tokens/sessions/social-auth/webhooks/datasources, no password / Wi-Fi PSK columns.
      - The caches replicate as `hermes_replicator` (REPLICATION only; password only in
        `server-ubuntu-1/.env` `REPLICATION_USER/REPLICATION_PASSWORD`; pg_hba
        `host replication hermes_replicator samenet`). `hermes` lost REPLICATION.
      - Rollback: `noras-database/roles/hermes-least-privilege.rollback.sql` (+ netbox), old
        pg_hba `pg_hba.conf.before-20261201` in both data dirs, entrypoint falls back to `hermes`
        without REPLICATION_USER. Before/after evidence: `work/hermes-priv-baseline/`
        (`capture.sh`, `probe.sh`).
      - Still to rotate (readable until now): Discord bot token, `{$NORAS.DEVICE.TOKEN}`,
        `{$NORAS.UPLINK.TOKEN}`. `zbx_monitor` is still SUPERUSER (separate decision). Loki is queried directly and is not cached. Details:
      `docs/architecture/phase7-hermes-tailnet-connection.md`.
  - **Container SERVER UBUNTU 2** (`server-ubuntu-2/compose.yaml`, project
    `noras-server-ubuntu-2`): Core & Data Platform. It includes the existing
    sub-stacks:
    - N.O.R.A.S. Core: API, events, and Zabbix webhook intake.
    - Zabbix Server: SNMPv3 polling, templates, and triggers. Its data is in
      N.O.R.A.S. PostgreSQL (schema `zabbix`).
    - Zabbix Alerting: Trigger → Action → Webhook to Core and Admin.
    - Grafana + Prometheus (service metrics only).
    - PostgreSQL (Event/Incident), NetBox, Loki, and Oxidized.
    - **Core waits for PostgreSQL (2026-12-04, user: "แก้ไขเลย").** `noras-core/compose.yaml` core has
      `depends_on: postgres: condition: service_healthy` (postgres comes from noras-database via the
      include; `docker compose config` resolves it). Why: on 2026-12-03 after the rename reboot, Core
      started before postgres, failed `migration failed … Name does not resolve` 29 times (15:07–15:29)
      and made the whole `compose up server-ubuntu-2` fail, leaving 17 containers created but not
      started. Previous file: `work/compose.noras-core.before-core-dependson-20261204.yaml`.
      - `depends_on` is **not** part of compose's config hash, so a plain `up -d` keeps the old Core
        container. To recreate Core alone: `docker compose -f server-ubuntu-2/compose.yaml up -d
        --force-recreate --no-deps --no-build --wait --wait-timeout 120 core`. Never `--force-recreate`
        without a service name (it recreates all 20 services).
        Done 2026-12-04 05:32 (user-approved, after the daily report): ~10 s gap, healthy, restart
        count 0, no failed Core alerts. With `--no-deps` the container's depends_on label is empty;
        `docker compose config` still shows the dependency, which is what start-up uses.
      - **Open weak spots found 2026-12-04 (recorded only, fix one at a time when the user asks):**
        - Core has no SIGTERM/shutdown handler (PID 1 via `sh -c … exec`), so `docker stop` waits 10 s and
          SIGKILLs it; every stop is a hard kill.
        - A written or practical exam running when Core restarts stays `running` forever
          (`learning_exams` / `learning.practical_exams`); nothing resets it, so that night has no result.
        - fluent-bit-mgmt to Core: memory buffer and `Retry_Limit 2` (link-events, syslog alerts), so
          events during a ~30 s Core gap can be dropped.
        - Zabbix media type "N.O.R.A.S. Core": 3 attempts 10 s apart, then the alert is failed for good
          and Core never gets it.
        - Core restart also stops every in-flight Hermes run (`stop_leftover_runs`); a topic stopped after
          the learn phase is not retried that night.
- **Severity names and colours (user decision 2026-11-30, the same everywhere in the project).**
  One source: `noras-rs/crates/noras-common/src/severity.rs`. People see "ไทย (English)" in Zabbix,
  in Discord and in the reports.

  | level | English | ไทย | colour |
  |---|---|---|---|
  | 0 | Not classified | ระบุไม่ได้ | white `FFFFFF` |
  | 1 | Information | แจ้งเตือนข้อมูล | blue `2196F3` |
  | 2 | Warning | คำเตือน | yellow `FDD835` |
  | 3 | Average | ปานกลาง | orange `FB8C00` |
  | 4 | High | รุนแรง | red `E53935` |
  | 5 | Disaster | ภัยพิบัติ | black `000000` (Discord `010101`: 0 means "no colour") |

  - Replaced old Thai names: การแจ้งเตือนข้อมูล, สูง, ร้ายแรงมาก. Replaced old Discord colours:
    grey/brown/…, and red for urgent alerts. Urgent alerts (0 and 5) keep 🚨, "ด่วน!" and the ping,
    and now use the level colour.
  - The Disaster ping text is now "ปัญหาระดับภัยพิบัติ ต้องตรวจสอบทันที". The urgent action is
    renamed "N.O.R.A.S. Discord URGENT (ระบุไม่ได้ + ภัยพิบัติ)".
  - Zabbix frontend `severity_name_N` and `severity_color_N`, plus the Discord media type script,
    are set by `noras-setup zabbix-discord` (or `zabbix-apply-20261130`).
  - **Information is not a problem (user decision 2026-12-01: "การแจ้งเตือนข้อมูลจะไม่ใช่การเกิดปัญหา
    ให้ใช้คำว่า แจ้งเตือนข้อมูล").** `noras_common::severity::{INFO, is_info}`. Severity 1 messages
    in Discord say แจ้งเตือนข้อมูล / แจ้งเตือนเมื่อ / เรื่อง: / ข้อมูลขณะแจ้งเตือน / รหัสแจ้งเตือน /
    แจ้งเตือนข้อมูลสิ้นสุดแล้ว (media type script `INFO_WORDS`); the bot reads both รหัสปัญหา and
    รหัสแจ้งเตือน. `/problems` lists problems, then "แจ้งเตือนข้อมูล (n)" apart (title counts only
    problems); `/status` shows แจ้งเตือนข้อมูล on its own line; the chat-thread card uses the same
    words. Core + bot deployed 14:05 (previous image `noras/core:rust-before-info-20261201`).
  - **One Discord message per Information event (user decisions 2026-12-02, grilling Q1-Q4).**
    The start message says how it ends ("จะสิ้นสุดเมื่อ:" from the trigger tag `noras_end`, default
    "เงื่อนไขของการแจ้งเตือนนี้กลับเป็นปกติ"); updates (acks, button notes, Hermes notes) send
    nothing; the end does not post: it edits that message (✅ title, green, "✅ สิ้นสุดเมื่อ …"). The
    message ID is the event tag `__noras_discord_msg` (media type Process tags = on; the script
    returns `{tags: {...}}`, read back with `{EVENT.TAGS.__noras_discord_msg}`); without it (events
    older than the change) the end is posted as before. Warning+ unchanged.
  - **Wi-Fi "Link down" is Information** (2026-12-02): LLD override "N.O.R.A.S.: Wi-Fi link down is
    information" on template "Linux by Zabbix agent" ({#IFNAME} ~ `^wl`, trigger "Link down" ->
    severity 1 + tag noras_end); written by `noras-setup zabbix-uplink`. Login mode switches the
    Wi-Fi off on purpose; a real Wi-Fi backup loss is the Warning "Uplink: Wi-Fi สำรองใช้…". eno52's
    Link down stays Average.
  - **eno52 login requests (user rules 2026-12-02):** (1) the alert's "🔓 เปิด eno52 เพื่อ login"
    button works once per alert: an accepted request (noras-uplink answered "OK") writes
    "ปุ่มเปิด eno52 ของ alert นี้ถูกใช้แล้ว" on the Zabbix event (checked with event.get
    `selectAcknowledges`) and the bot disables the button on the alert message; refusals do not use it
    up. (2) Asking again: only the "💬 คุยกับ AI" thread of an alert tagged `noras_uplink=login`
    (portal and login-timeout), button "🔓 ขอเปิด eno52 อีกครั้ง", admins, unlimited. The
    login-timeout alert has no login button any more, and neither has any **update** message of the
    portal problem (2026-12-03 user rule: the button is on the first portal message only; updates
    show the "ask in 💬 คุยกับ AI" hint instead). The Zabbix map script stays (user choice).
    noras-uplink refuses requests less than 10 min apart on every path (`LOGIN_COOLDOWN=600`,
    `/var/lib/noras-uplink/login-request`).
  - **Trigger tag `noras_ai=skip`: Hermes does not analyze** (Core `analysis::service::ai_skipped`,
    2026-12-02): on "Uplink: eno52 ติดหน้า login…" and "Uplink: login ไม่สำเร็จ…" (the admin handles
    them with the button). Severity 1 is never analyzed anyway (HERMES_MIN_SEVERITY=2).
  - Core logic uses only the number (`nseverity`); the name in the webhook payload is display only.
  - **Information (1) is not shown as a problem (user decision 2026-11-30).** Zabbix has no global
    switch, so it is set per view: Admin's default Monitoring → Problems filter (profile
    `web.monitoring.problem.properties`, severities 0,2,3,4,5; old value in
    `work/zabbix-admin-problem-filter.before-20261130.json`), and the problem widgets on Global view
    (7, 9) and Zabbix server health (10) (`work/zabbix-close-problems-20261130.sh`, Admin). Kept on
    purpose: the Skills widget "Skill ที่ไม่ผ่านการรับรอง" (it lists Information), map colours, and
    Discord notifications. Information problems are still created and stored. A new user or a new
    dashboard needs the same filter. Admin's Problems filter also has host = Zabbix server only
    (set before; not changed).
  - Same day, all 5 open problems were closed with a reason (Fa0 shut on purpose → host macro
    `{$IFCONTROL:"Fa0"}=0` on sw-2960s-01; Zabbix 8.0 version change; package change; 2× new
    neighbour = the NORAS host over the eno49 downlink).
- **24-hour clock everywhere (user decision 2026-11-30).**
  - The Rust code already used `%H` everywhere. Zabbix shows 24-hour times by default.
  - Grafana: `GF_DATE_FORMATS_*` (no browser locale).
  - n8n structure page: `hour12: false`.
  - NetBox 4 ignores `DATE_FORMAT`/`TIME_FORMAT` in configuration. It uses Django's
    language formats (English = 12-hour), so
    `noras-database/netbox-docker/noras-overrides/django-en-formats.py` (24-hour, `Y-m-d H:i:s`)
    is mounted over Django's `en/formats.py`. The mount path holds `python3.14`: update it if
    the NetBox image changes Python.
  - Discord embed timestamps follow each viewer's own Discord setting; the message texts use 24-hour.
- **"Detect operating system" (Zabbix script, checked 2026-11-30).**
  - What it was: Zabbix's built-in `sudo /usr/bin/nmap -O {HOST.CONN}`, run on the Zabbix server,
    Zabbix administrators only. It installs no agent; it only sends nmap probes.
  - It never worked: the container has no sudo, and user zabbix is not root.
  - Running it in the container as root does not help: the Cisco switch came out as "Google Fuchsia
    93%", because nmap fingerprints Docker Desktop's network stack, not the device.
  - User decision: run it on the NORAS host's own Zabbix agent2, with root for this script only.
    - Files in `host/detect-os/`, installed with `sudo sh host/detect-os/install.sh`:
      - nmap is installed on the host.
      - `/usr/local/sbin/noras-detect-os` takes exactly one IPv4 address or host name (no options,
        so no `--script`), runs `nmap -O -n -T4 --max-os-tries 1 --top-ports 200` (50 s limit) and
        writes a log line.
      - `/etc/sudoers.d/zabbix-detect-os` lets zabbix run that wrapper only.
      - `/etc/zabbix/zabbix_agent2.d/noras-detect-os.conf` has
        `AllowKey=system.run[sudo -n /usr/local/sbin/noras-detect-os *]` and then
        `DenyKey=system.run[*]`.
    - The script command in Zabbix (`noras-setup zabbix-detect-os`) is
      `zabbix_get -s host.docker.internal -p 10050 -t 28 -k 'system.run["sudo -n /usr/local/sbin/noras-detect-os {HOST.CONN}"]'`,
      run on the server. The server allows only 30 s for this kind of script.
    - Tested 2026-11-30:
      - The switch came out as "Cisco 2950/2960/3560… (IOS 12.1–15.0)" with its Cisco MAC, in 5 s.
      - `system.run["id"]` is refused (`Unknown metric`).
      - Extra arguments (`--script x`) are refused by the wrapper.
      - The user clicked it in Zabbix on sw-2960s-01 at 13:58:39. The host log shows "requested by root
        (SUDO_USER=zabbix)". Afterwards nothing had changed on the switch or in Zabbix: same
        interface (SNMP only), item types, host count, autoregistration (0), no config-change
        syslog, and Oxidized's fresh fetch (13:59) stored no new version (still `49f5aaa`). The
        script installs nothing. Repeated at the user's request (clicks at 14:02:50 and 14:05:05): same
        result, no switch syslog or config event, and Oxidized's 14:06 fetch is still `49f5aaa`.
      - Note for the user, who asked to remove the "agent" from the switch first: a Cisco switch has
        no Zabbix agent; its SNMP agent is part of IOS (`snmp-server` config). Zabbix is only the
        SNMP manager that polls it, so it was kept.
      - The install log is in the user's terminal. Zabbix names, colours, the media type and the
        urgent action were applied by `zabbix-apply-20261130`; the script update needed a second
        run (`zabbix-detect-os`).
  - The default discovery rule "Local network" (192.168.0.1-254, not ours; no action enabled) is
    disabled.
  - Networks:
    - `eno49` 192.168.100.1/24 is the **NORAS downlink** to the switch and, since 2026-11-30
      evening, also the device network (see "Downlink eno49"); switch 192.168.100.2 on Vlan1.
    - `eno50` and `eno51` are unused (eno50 was the device network until 2026-11-30 evening).
    - `eno52` 172.18.144.0/24 is the organisation LAN; scanning it needs the IT department's
      approval (defense handbook).
    - **eno52 is off limits (user rule 2026-11-30: "ห้ามไปยุ่งกับ eno52 เด็ดขาด").** No agent
      (Claude, Hermes, its sub-agents) touches eno52 or the LAN 172.18.144.0/24: no config,
      no scan, no connection, no lldpd/CDP on it. Enforced for Hermes in `memory-guard`
      (`ENO52`, `eno52_problem`): the first check in `decide()`, for every tool of every
      session, blocks any call whose arguments name `eno52` or a `172.18.144.*` address. Tests
      `crates/memory-guard/tests/eno52.rs`. Deployed 17:57 (previous binary
      `work/memory-guard.before-eno52-20261130`), hook re-approved (revoke + Hermes restart),
      `hermes hooks doctor` healthy.
      **2026-12-01 fix (bug review):** the old text pattern let `172.18.144/24`, supernets
      (`172.18.0.0/16`, `172.16.0.0/12`), leading-zero/octal parts (`172.018.144.5`,
      `172.18.0220.5`), inet_aton forms (`172.18.36869`, `2886897669`) and `eno52x`/`eno52_x`
      through. Now `ipv4_hits_eno52_lan` parses every IPv4-looking token and blocks anything
      overlapping 172.18.144.0/24 (prefixes shorter than /8, e.g. a default route 0.0.0.0/0,
      are not counted); the name matches `eno52` not followed by a digit (eno520 passes).
      Hex forms (0xAC.…) are not parsed. Deployed 09:27 (previous binary
      `work/memory-guard.before-eno52-cidr-20261201`); hook revoked + Hermes restarted 09:33,
      re-approved, `hermes hooks doctor` healthy.
      **eno52 disconnected 2026-12-01 ~09:50 (user: "ปิดใช้งาน eno52 ไว้ก่อน", user ran
      `sudo nmcli device disconnect eno52`).** The user brought it back themselves at 14:14 with a
      **static address 172.18.144.59/24** (was DHCP .72; gateway/DNS set by hand), turned Wi-Fi off
      14:42 and on again ~14:55, so noras-uplink failover (eno52 primary, Mobile-RMUTT backup) works
      again; policy rule table 152 follows the new address. Do not change eno52 unless the user asks.
      Not affected: the host's own `noras-uplink.service` and the
      Zabbix agent's HTTPS checks, which are host services the user set up, not agents.
    - New devices are to be found from the switch itself (user choice: link-up syslog + the switch's
      MAC/CDP/LLDP tables, no scanning). Not built yet.
- **Device network: NORAS always knows who is connected; Link / Unlink in Zabbix
  (user decisions 2026-11-30).**
  - **Moved to eno49 on 2026-11-30 evening** (user: "Reset eno50 ให้เป็นปกติ ย้ายค่า nat และการแจก
    dhcp ไป eno49"). Network 192.168.100.0/24: `.1` NORAS, `.2`–`.9` switches (static), devices get
    `.10`–`.254` from NetworkManager's shared dnsmasq on eno49 **with router and NAT** (devices reach
    the Internet now). `noras-device-event` is that dnsmasq's `dhcp-script` + `script-arp`
    (`/etc/NetworkManager/dnsmasq-shared.d/noras-downlink.conf`); the sweep runs on eno49; MACs in
    `/etc/noras/downlink-ignore-macs` (the switch `d0:c7:89:83:9e:40`) are not devices. Core keeps
    only `.10`–`.254`. `sudo sh host/devices/install.sh` resets eno50 (deletes `noras-devices`,
    `noras-dhcp.service`, its ufw rule). **The text below describes the eno50 version and is history
    where it says eno50 / 192.168.10.0/24 / no NAT.**
  - **Why a network of our own:**
    - Only the switch's out-of-band `Fa0` has an address (192.168.100.2 on `eno49`); `Vlan1` has
      none. Devices on the data ports (VLAN 1) were unreachable from NORAS, so Zabbix could not
      link them.
    - User choice "NORAS เป็นเจ้าของเครือข่าย": the host's `eno50` is cabled to a switch data port
      and becomes 192.168.10.1/24 (NetworkManager connection `noras-devices`, no gateway).
    - A separate dnsmasq (`noras-dhcp.service`, DHCP only, `eno50` only, `bind-interfaces` next to
      NetworkManager's shared dnsmasq on `eno49`) leases 192.168.10.100–250 with **no router and no
      DNS**. There is no NAT, so devices cannot reach the organisation LAN or the Internet.
    - Files are in `host/devices/`; install with `sudo sh host/devices/install.sh`, which copies
      `DEVICE_EVENT_TOKEN` from `noras-core/.env` to `/etc/noras/device-token`.
  - **Always aware ("like a USB device being plugged in"):**
    - dnsmasq `dhcp-script` = `/usr/local/sbin/noras-device-event` (also `script-arp`). Every
      lease or ARP event is posted at once to Core `POST /api/v1/devices/events`
      (Bearer `DEVICE_EVENT_TOKEN`).
    - A new device is profiled in the background (`nmap -O` plus ports 22, 23, 80, 443, 3389,
      5900, 8080, 10050/tcp and 161/udp).
    - `noras-device-sweep.timer` sends an ARP sweep every minute (`nmap -sn -e eno50`).
    - Core keeps tables `devices` and `device_events` (migration 0015).
  - **Everything in Zabbix, no web page** (user, 2026-11-30: "ลบ /devices … ย้ายมาที่ Zabbix …
    map.view"; the first version's page `/devices` was removed):
    - Every device becomes at once a Zabbix host `dev-<mac>` in `NORAS/Devices`, named
      "❗ ยังไม่ link · <name> (<ip>)", with no templates and tags `noras.device.mac` /
      `noras.device.state`.
    - It is drawn on the map **Local network** next to the switch, with a link labelled
      "เครือข่ายอุปกรณ์" and an icon from its profile. Core's topology job and the device code
      share one lock (`topology::MAP_LOCK`) for that map.
    - Discord announces a new device once (25 s later, with its profile) and says where to click.
    - `Zabbix server` has `noras.devices.online`, `noras.devices.unlinked` and
      `noras.devices.list`.
  - **Link / Unlink** (`noras-setup zabbix-devices`):
    - Host menu **NORAS → Link** and **NORAS → Unlink** on `NORAS/Devices` hosts: Zabbix
      administrators only, with a confirmation. No password is typed again, and Zabbix logs who
      ran them.
    - The scripts run `curl` on the Zabbix server to Core `POST /api/v1/devices/zabbix-action`
      (Bearer `DEVICE_ACTION_TOKEN` = secret global macro `{$NORAS.DEVICE.TOKEN}`; host and
      `{USER.USERNAME}` sent).
    - Link adds templates chosen from the profile:
      - always `NORAS Device by ARP` (trapper `noras.device.online` from the sweep; triggers
        "หลุดจากเครือข่ายอุปกรณ์" Warning and "ไม่มีข้อมูล 10 นาที" Information);
      - port 10050 open: Linux or Windows by Zabbix agent;
      - 161/udp open **and** the admin has put `{$SNMPV3_USER}`/`{$SNMPV3_AUTHPASS}`/
        `{$SNMPV3_PRIVPASS}` on the host: Cisco IOS or Generic by SNMP (authPriv). No v1/v2c
        guessing.
    - Link removes the ❗ mark. Unlink clears the templates (their data too) and the SNMP
      interface; the host stays on the map, unlinked.
    - Accounts (user approval 2026-11-30):
      - Zabbix user **noras-devices**: Admin role, group "NORAS devices (API)", no frontend,
        read-write on `NORAS/Devices`, read on the linkable templates' groups. Its API token
        (`DEVICE_ZABBIX_TOKEN` in `noras-core/.env`) is recreated by every `zabbix-devices` run.
      - Core's group "NORAS read-only" also reads `NORAS/Devices`, so it can draw them. Editing a
        map needs only read on its hosts plus the map's read-write share, which Core already had.
  - **ICMP:**
    - The user approved ICMP for 192.168.10.0/24 only, and profiling as soon as a device is
      plugged in.
    - But ICMP from the Zabbix container does not cross Docker Desktop's network (fping 100% loss
      even to the switch), so pingers stay off. Presence comes from the host's ARP sweep instead.
  - Not covered yet: which switch port a device is on (needs the switch MAC table over SNMP), and
    devices whose static address is outside 192.168.10.0/24.
- **Alert analysis flow** (since 2026-11-25, user decision; diagram updated):
  1. Zabbix sends a webhook to Core.
  2. For problems of severity **Warning or higher** (since 2026-11-25), Core asks Hermes to
     analyze the problem.
     **Severity 0 "Not classified" is URGENT** (since 2026-11-26, user decision: "not knowing
     is the danger"):
     - Zabbix and the bot call it **"ระบุไม่ได้"** (`severity_name_0`).
     - Hermes analyzes it **at once**: no 2-minute settle, and it goes ahead of every queued
       analysis.
     - Discord shows a red "🚨 ด่วน!" message and pings `{$NORAS.DISCORD.URGENT_MENTION}`
       (default `@here`; the bot needs the "Mention @everyone, @here and All Roles"
       permission on the alert channel).
     - Action "N.O.R.A.S. Discord URGENT (not classified)" repeats the alert every 5 minutes
       until somebody acknowledges the problem in Zabbix.
     - Tested 2026-11-26: problem within 1 s, Discord at once, Hermes started within 3 s,
       repeat at +5 min, analysis posted back to Zabbix and Discord. Test trigger: script
       `simulate_switch_fault.py urgent-start|urgent-stop`.
     Severities 1 (Information) are still not analyzed.
     **Severity 5 Disaster** gets the same urgent Discord handling (since 2026-11-26, user
     decision): "🚨 ด่วน!", the ping "ปัญหาร้ายแรงมาก ต้องตรวจสอบทันที", and a repeat every
     5 minutes until acknowledged. The action is now "N.O.R.A.S. Discord URGENT (ระบุไม่ได้ +
     Disaster)", with severity = 0 OR 5. Its Hermes analysis follows the normal queue (no
     jump). Tested 2026-11-26 21:02: ping at once, repeat at 21:07:44.
  3. Hermes returns the analysis to Core, which stores it in table
     `alert_analyses`.
     **Hybrid since 2026-11-25 (user decision, for speed):**
     - Container `hermes-tools` (SERVER UBUNTU 1) collects the data by script and
       redacts it. It is read-only.
     - Hermes (gpt-oss) reviews and summarizes it once.
     - **Since 2026-11-30 (user decision) the local GPT gathers the extra data**: Core asks gpt-oss on
       Ollama directly (`TOOL_AI_*`, Core joined network `noras_ai`) with the masked summary and the
       8 read-only tools. gpt-oss on Ollama makes one call per turn, so Core loops (it sees each
       script-checked result) until it says ENOUGH or 6 calls. `reasoning_effort` must be **low**:
       at medium it spent all 2000 tokens thinking (215 s) and called nothing; at low a turn takes
       ~12 s. Arguments other than the allowed ones (and the host) are dropped before anything is
       sent or stored. `TOOL_AI_ENABLED=false` lets the external AI choose the tools again.
     - An **external AI** (any OpenAI-compatible API; now SCB 10X Typhoon
       `typhoon-v2.5-30b-a3b-instruct`) writes the Thai analysis from the summary and the checked
       results, with no tool use.
     - **Fine-tune trace**: every completed hybrid analysis stores the masked OpenAI-format exchange
       (system, summary, GPT's tool calls, checked results, Typhoon's answer) in table
       `analysis_traces` (model names, call count). Alerts on test/temporary hosts and drills
       ("drill", "simulated") are not stored (rule: no test data). Nothing is trained yet; the model
       to fine-tune and where are still to be decided. Export:
       `docker exec noras-postgres sh -c 'psql -U "$POSTGRES_USER" -d noras -At -c "select json_build_object('"'"'messages'"'"', messages) from analysis_traces order by created_at"' > traces.jsonl`
     - `noras-core analyze-dry <analysis_id>` re-runs the analysis of a stored alert and prints the
       answer and trace without saving or posting anything.
     - Raw data never leaves the host, and **no sensitive data is sent**
       (credentials, keys, SNMP secrets, IP/MAC, serials), over HTTPS only.
       - The local GPT reviews the first context once.
       - The external AI gets one tool round. Its results are checked **by
         script**: field allow-list, redaction and IP/MAC masking. There is no
         second GPT pass.
     - The external AI has no database access of its own.
     - The external AI must always be removable or swappable:
       `EXTERNAL_AI_ENABLED=false` makes the analysis fully local.
     - If the external AI fails, Hermes analyzes locally instead.
     **Crash / power-loss safety (since 2026-11-26, user request):**
     - An analysis starts only after the problem has lasted
       `ANALYSIS_SETTLE_SECONDS` (120 s).
     - While the host (Docker Desktop VM) has been up for less than
       `ANALYSIS_BOOT_GRACE_SECONDS` (900 s), analyses wait until the grace
       period ends.
     - A problem that Zabbix already resolved is marked `skipped`: Hermes is not
       called and nothing is posted.
     - Every run gets its own Hermes session (a run tag in the prompt), so a run
       a crash interrupted never resumes half-finished history.
     - A Hermes timeout (`HERMES_READ_TIMEOUT_SECONDS`, 2700 s) is not retried,
       because Hermes keeps running.
     - The daily summary counts skipped analyses.
  4. Core adds the analysis to the Zabbix problem as a message
     (`event.acknowledge`).
  5. Zabbix Alerting (update operations) notifies the administrator.
     Since 2026-11-25 the administrator channel is **Discord** only (user
     decision): our own bot **"N.O.R.A.S. AI"** (own name/icon, no monthly quota).
     Zabbix posts directly via the Discord REST API (action `N.O.R.A.S. Discord`,
     user `noras-discord`, media type `N.O.R.A.S. Discord Bot`, token in a secret
     macro), Thai LINE-like messages. Script:
     `noras-core/noras-monitoring/zabbix/setup_discord_bot.py`. LINE (300 msgs/month
     per member) and Microsoft Teams (university tenant forbids our own bot) were
     removed.

  **Chat with the AI (since 2026-11-25):** every Discord alert has a "💬 คุยกับ AI"
  button that opens a thread in `#noras-chat` with the alert's context; the chat talks
  to the external AI (Typhoon) directly (Hermes bypassed for speed), with masked
  context and script-checked read-only host data (service `discord-bot`).
  `/clear` makes the AI forget the thread/channel and deletes its messages in Discord
  (pins and alert-thread starters kept; masked audit rows kept in the database).
  No slash command works in the notification channel `#noras-notification` (alerts
  only); commands work only in `#noras-chat` and its threads.

  **Daily summary (since 2026-11-25):** Core posts a code-written Discord summary of
  the last 24 h every day at 05:30 (alerts, open problems, admin fixes, Zabbix
  changes, AI analyses, learning/exam, security, health), even on quiet
  days, and stores it in `daily_reports`.

  Hermes never notifies the administrator directly. Zabbix updates that this
  flow causes are never sent back to Hermes, so it cannot loop. Details:
  `docs/architecture/phase7-hermes-tailnet-connection.md`.
- **n8n** (since 2026-11-26, user request): workflow automation in its own
  Compose project `noras-n8n` (`n8n/compose.yaml`), image `n8nio/n8n:2.49.6`.
  - Web UI at `127.0.0.1:5678`.
  - **Exception to "every port on 127.0.0.1" (user decision 2026-11-30):** the structure page
    alone is published on the tailnet only, with no password, through `tailscale serve`
    (HTTPS, tailnet only, no Funnel; not on the LAN, no ufw change):
    `https://project-athena.tail996c38.ts.net/webhook/noras-structure?view=canvas`
    → proxy `http://127.0.0.1:5678/webhook/noras-structure`. Every other path (editor, REST,
    other webhooks) is 404 there; the n8n editor stays localhost only. Set with
    `sudo tailscale serve --bg --https=443 --set-path=/webhook/noras-structure http://127.0.0.1:5678/webhook/noras-structure`
    (persists across reboots); remove with `sudo tailscale serve --https=443 off`. The page
    uses relative URLs only, so it works behind the proxy unchanged.
  - Data, including the credential encryption key, lives in volume
    `noras-n8n_n8n_data`.
  - Since 2026-11-26 (user request) it is connected to NORAS through
    `noras_link` and `noras_observability` only. It is deliberately not on
    `noras_database` or `noras_ai`.
  - Workflow **"N.O.R.A.S. · โครงสร้างโปรเจค"** (id `norasStructure01`,
    published) is at http://localhost:5678/webhook/noras-structure.
    - Its n8n editor canvas mirrors the container groups. Node names, notes
      and the whole page are in **Thai** (user request 2026-11-26).
    - The page is a **canvas** (since 2026-11-26, user request). It is built
      from the **live system on every request**, so it matches the project
      exactly (user request 2026-11-26).
      - Sub-container **`n8n-inventory`** (`n8n/inventory/server.py`, project
        `noras-n8n`) reads the Docker Engine through the socket, read-only.
        It returns only a filtered summary of every `noras*` container:
        project/service, image, state, health, restarts, networks and ports.
        It never returns env, mounts or labels.
      - `n8n-inventory` also checks HTTPS reachability of Typhoon and Discord
        (no credentials sent) and TCP to the host Zabbix agent.
      - `n8n-inventory` is only on the project network and has no host port.
      - Every container is a node in the frame of its compose project, plus
        Typhoon, Discord and the host agent. Every node has a live status from
        Docker state and healthcheck, plus an HTTP probe where n8n can reach
        the service.
      - A container that is not yet described still appears as
        "container ใหม่", and the page redraws when containers are added or
        removed.
      - **Categories (หมวดหมู่, user request 2026-11-26).** Inside each group
        frame, nodes sit in labelled category boxes, each with its own status
        summary. The categories are:
        - Outside Docker: external services, host
        - SERVER UBUNTU 2: event intake and alerting, Zabbix, N.O.R.A.S.
          database, metrics and dashboards, config backup, NetBox, logs,
          device access / Web CLI (guacamole, guacd, since 2026-11-29)
        - SERVER UBUNTU 1: AI analysis, Hermes database caches
        - n8n: structure canvas
        - Uncategorized services go to "อื่น ๆ (ยังไม่จัดหมวด)".
      - Cards are large and readable at 100 %. The page opens at a readable
        zoom ("ขนาดอ่านง่าย"; "ดูทั้งหมด" fits everything).
      - A side list of categories jumps to each one.
      - The table view is grouped the same way.
      - **Workflow-style lines (user request 2026-11-26).** Lines are routed
        on a grid with right angles only (A*).
        - They never run along another line (they may only cross at a right
          angle) and never pass through a card, a title or a label.
        - Labels sit where no card, label or line is.
        - Checked in the browser: 46 lines, 0 overlaps, 0 card, label or title
          hits.
        - Routes are cached in the workflow's static data and recomputed only
          when the structure changes, so the page loads in about 1 s.
      - **Problems panel:** "ระบบที่มีปัญหาตอนนี้" lists every red or amber
        system, with a change history since the page opened. History is kept
        in the URL hash across reloads.
      - **Real-time test (2026-11-26):** Hermes was stopped for 1 minute.
        - n8n showed it red within about 2 s (22:49:52), with exit 137, the
          "AI วิเคราะห์" category at "ผิดปกติ 1/3", and a history entry.
        - It turned green 20–30 s after the restart, once its HTTP API was up.
        - Zabbix raised nothing, because its Hermes triggers need 2 minutes of
          failure (`max(...,2m)`).
        - The same run also caught a real internet outage at 22:53, when
          Typhoon and Discord were unreachable.
      - **Restarts rule (2026-12-04):** a running container with more than 3 restarts is
        "เฝ้าระวัง" only while it has been up less than 1 hour. Docker's restart count only resets
        when the container is recreated, so Core stayed yellow at "รีสตาร์ต 29 ครั้ง" for 11 hours
        after the 2026-12-03 start-up loop. The count is still shown. Previous script:
        `work/structure-page.before-restart-rule-20261204.js`.
      - **Flowchart** (`?view=flow`, source `n8n/workflows/flowchart.py`) is
        the alert flow end to end, drawn with standard flowchart symbols:
        - Symbols: terminator, process, decision, data, database, document,
          connector.
        - One start; every decision has exactly the exits ใช่ and ไม่ใช่;
          lines never cross (connectors A and B instead).
        - Verified by script. Update it whenever the flow in Core changes.
      - Lines show the alert flow, data, replication, monitoring and n8n
        probes, and can be toggled.
      - Drag to pan, scroll to zoom, click a node for its role, networks and
        ports.
      - `?view=table` shows the same data as tables.
      - Status refreshes automatically (default every 30 s; selectable from
        off, 10 s, 30 s, 1 min and 5 min) through `?view=status` (JSON).
        - Nodes are recoloured in place without a reload.
        - If the browser blocks that request, the page reloads instead and
          keeps zoom, toggles and the selected node in the URL hash.
    - Source: `n8n/workflows/structure-data.json` + `structure-page.js`, built by Rust `n8n-build`.
      Re-import with `bash n8n/workflows/import.sh`.
    - Only the Thai roles (`SERVICES`), categories (`CATEGORIES`) and lines
      (`EDGES`) are curated there. Add an entry when a new service appears.
    - **Brought up to date 2026-11-30 21:30** (user: "อัพเดท n8n ให้ตรงกับโครงสร้างโปรเจคตอนนี้";
      old files in `work/before-n8n-structure-20261130/`):
      - Roles: Core (Rust, topology / Downlink / devices), Zabbix 8.0, Ollama also used by Core
        to choose tools, Hermes sub-agents on Typhoon (web only), fluent-bit-mgmt TCP 5514.
      - Outside node `switch` = SW-2960S-01 in category "อุปกรณ์เครือข่าย"; its status is a TCP
        connect to 192.168.100.2:22 (no login) from `n8n-inventory` env
        `TCP_CHECKS="switch|192.168.100.2:22"` (`n8n/compose.yaml`; format `key|host:port,...`).
        `host-agent` is now "เครื่อง NORAS (host)" (agent2 + lldpd/DHCP on eno49).
      - New lines: Core→Ollama "2 GPT เลือกเครื่องมือ" (flow), Hermes→Typhoon, Core→NetBox (no
        label: the page drops a label it cannot place), switch→fluent-bit-mgmt, Oxidized→switch,
        guacd→switch, host→Core "Downlink LLDP / อุปกรณ์ใหม่", Zabbix→switch SNMPv3.
      - Flow text and flowchart step: "GPT ในเครื่องเลือกเครื่องมือ (≤6 ครั้ง) → Typhoon เขียนผลภาษาไทย".
      - Checked: 31 nodes all green (switch "TCP 22 เปิดอยู่"), every new label drawn but Core→NetBox.
    - **Apple-style look (2026-12-01, user: "เปลี่ยน การตรวจ จากเส้นสีเทาเป็นสีส้ม … ให้ดูเหมือนไอเดียของ
      Apple")**, canvas, table and (same day, "ปรับด้วย") flowchart pages (`structure-page.js`; the
      flowchart symbols use Apple tints: terminator green, process blue with 12 px corners, decision
      orange, data indigo, database teal, document pink, lines grey `#8e8e93`; `flowchart.rs` rx 4→12):
      Apple system colours light/dark (`--bg #f5f5f7`/`#000`, ink `#1d1d1f`), frosted-glass header and
      panels (backdrop blur), 18 px corners, pill buttons, hairlines, soft shadows; fonts
      -apple-system/SF, then **Inter + Noto Sans Thai from Google Fonts** (the browser pane has no SF
      and fell back to a serif). Lines: **การตรวจ = orange `#ff9500` dotted** (was grey), n8n ตรวจ =
      purple `#af52de` (was the same pink as the alert flow), data blue `#0071e3`, alert flow
      `#ff2d55`, replication `#30b0c7`; เฝ้าระวัง = yellow so it never looks like a monitoring line.
      Group colours: SERVER UBUNTU 2 `#0071e3`, SERVER UBUNTU 1 `#5856d6`, n8n `#af52de`. Normal cards
      have no coloured border; only problem cards do.
    - **Liquid glass + system theme (2026-12-01, user: "โหมดมืดหรือสว่างแบบ Dynamic ตามระบบ … liquid
      glass ของ Apple")**: light/dark follow the OS live through `prefers-color-scheme` (no reload;
      `meta color-scheme` + `theme-color` per scheme). Glass only on the control layer (header, side
      panels, problems panel, info panel, alert-flow box, buttons); content cards stay solid. Material
      tokens `--lg-*`: sheen gradient over a translucent fill, `blur(28px) saturate(200%)`, inner top
      highlight, specular rim (`::before` gradient border with mask). The header is a floating capsule
      (12 px from the edges, 26 px radius) on both canvas and flowchart; panels sit below it via `--top`,
      re-measured after web fonts load and on resize. `prefers-reduced-transparency` → solid
      `--lg-solid`; buttons press-scale only without `prefers-reduced-motion`.
    - **Live, clearer glass, foldable header (2026-12-01, user: "รีเฟรชเป็นโหมด Live", "โปร่งแสงอีก 40%",
      "แบนเนอร์ … ย่อหน้าต่างได้")**:
      - Update menu: **Live (default)** = `?view=status` every 3 s, recoloured in place, a green pulsing
        "Live" pill by the title (no pulse with reduced motion); paused while the tab is hidden. Also
        หยุดอัปเดต / 10 s / 30 s / 1 min / 5 min. Hash key renamed `rf` → `up`, so old saved "30 s" links
        open in Live. If the browser blocks the status request (the Claude app's browser pane blocks every
        page fetch: `ERR_BLOCKED_BY_CLIENT`), the page falls back to `m=reload` and Live becomes a reload
        every 30 s (no Live pill) instead of every 3 s. One status request takes ~0.85 s.
      - Glass fill and sheen alphas × 0.6 (light fill .40 → .24, dark .36 → .22).
      - Header has a − / + button (`data-panel="hdr"`, kept in the hash `c=`): folded it is a small
        capsule at the top right with the title, Live pill and status chips only; panels move up.
    - **Top-down layout, organization page, real glass (2026-12-02, user: "เพิ่มหน้า organization …
      จัดเรียงผังใหม่ บนลงล่าง ซ้ายไปขวา … เส้นห้ามทับกัน … หัวลูกศร workflow … ลด blur … เงาสีดำ")**;
      old files `work/before-n8n-layout-20261202/`:
      - Rows (data `rows`): 1 "ต้นทาง" (switch, host) · 2 SERVER UBUNTU 2 in one line of 8 categories
        in workflow order (Zabbix, Core, DB, Metric, Log, NetBox, backup, Web CLI) · 3 SERVER UBUNTU 1 +
        n8n side by side · 4 "ปลายทาง" (Typhoon, Discord, new outside node `admin` = ผู้ดูแลระบบ, not counted
        in the status chips). Outside nodes take the pseudo group (`pseudo_projects` `__src`/`__out`) of
        their category. Every row has the same width, columns spread evenly; card gap 132.
      - Lines leave from the side facing the other card (bottom→top between rows, left/right in a row);
        stub ends are kept free of other lines; A* searches a box around both ends first (route time
        ~1–5 s in n8n). Alert flow is one chain numbered 1–10 (switch → Zabbix → Core → hermes-tools →
        Hermes → Ollama → Typhoon → postgres → Zabbix → Discord → admin); the SNMPv3 monitoring line
        became step 1. Checked by `n8n/workflows/check/check_routes.py`: 58 lines, **0 overlaps, 0
        lines through cards, all routed**.
      - **`?view=org` "ผังองค์กรและสิทธิ์"** (data `org`, curated): 4 tiers (ผู้ดูแลระบบ → ระบบควบคุมหลัก →
        AI วิเคราะห์ → บัญชีบริการ) with each actor's rights per system, then a matrix ใคร × (Zabbix, DB,
        NetBox, switch, Discord, AI/skill) with levels ผู้ดูแลเต็ม / อ่าน-เขียน / เขียนบางส่วน / อ่านอย่างเดียว /
        ไม่มีสิทธิ์ / สูงเกินจำเป็น (`zbx_monitor` SUPERUSER). Facts from the live DB roles, Zabbix and NetBox
        users on 2026-12-02 and this file; **update `org` when a role or account changes.** Linked from
        every page header.
      - Glass blur 28 → **8 px** (`--lg-blur`), buttons 4 px, saturate 160 %; deeper black shadows
        (`--lg-shadow`, `--card-shadow`, card drop-shadows).
    - **Compact masonry + strict routing (2026-12-02 afternoon, user: "หน้าต่างหมวดหมู่โปร่งใสขึ้น 40%",
      "พื้นหลังกล่องโปร่งใสน้อยลง 40%", "ห้ามทับเส้น ห้ามทับข้อความ ห้ามทับกล่องข้อความ", "ใช้พื้นที่ว่างให้เป็น
      ประโยชน์")**; old file `work/before-n8n-compact-20261202/`:
      - Side panels (หมวดหมู่, ระบบที่มีปัญหา, info, alert-flow box) use `--lg-fill-p`/`--lg-sheen-p` =
        header glass × 0.6; canvas category boxes fill-opacity .60 → .76.
      - Layout: inside a group, categories fill columns left → right in workflow order and short ones
        stack (masonry, no column taller than the tallest category); rows keep their natural width.
        SERVER UBUNTU 2 is now 5 columns (Zabbix | Core+DB | Metric+Log | NetBox | backup+Web CLI).
        Canvas 3568 × 3696 (was 4524 × 3400 with half of it empty). CAT_HEAD 72 (title above top
        ports), FRAME_HEAD 100 and host title 110 above the groups (corridors for lines), COL_GAP 230.
      - Routing: category/frame/host titles are hard obstacles (widths estimated from the text incl.
        the "· n รายการ" count); the first card's top ports sit right of its category title; A* first
        forbids running on another line, another stub end or a line label, then retries softer only if
        no path exists; BOX_PEN 6 per cell inside a category box, CROSS_PEN 20. `check_routes.py` now
        also counts titles and labels crossed and right-angle crossings. Result: 58 lines, **0
        overlaps, 0 titles, 0 labels, 0 cards crossed, all routed**; 163 right-angle crossings remain
        (unavoidable for this graph; they never run along each other). First route ~5 s, then cached.
    - **Straight lines, line jumps, opaque containers, Editor mode (2026-12-02 evening, user: "ปรับเส้น
      ให้ตรง", "กล่อง container ทึบขึ้น 70%", "สร้างโหมด Editor … เหมือน word หรือ Visio … ctrl+z …
      เส้นลากจัดเรียงใหม่ได้ … จุดต้นและจุดปลายไม่หลุดออกจากกล่อง", "ห้ามเส้นไขว้กัน")**; old files
      `work/before-n8n-editor-20261202/`:
      - Every size/position is a multiple of the routing grid G = 12 (card 324 × 108, stubs 36, gaps
        96/132/144/228) → no 6 px jogs; BEND_PEN 24. Check: 58 lines, 0 overlaps / titles / labels /
        cards; 102 right-angle crossings among the default lines (flow+data+repl) cannot be removed
        for this graph, so the browser draws a **line jump** (5 px arc) on the horizontal line at every
        visible crossing (recomputed when a line type is toggled). Flow labels search further away
        before being forced onto a line.
      - Group frames fill = card colour + 9 % group tint at opacity .71 (host frame stays clear);
        category boxes .90.
      - **Editor** (`n8n/workflows/canvas-client.js`, embedded by n8n-build as `__EDITOR_JS__`): button
        "แก้ไขผัง" (pauses status updates) opens a glass tool bar: select/move, connector, text,
        rectangle, rounded, start/end, ellipse, decision, data, database, document; 5 fills; undo/redo
        (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z, 200 steps), Delete, export/import JSON, clear all. Double-click
        or Enter types text. Connectors start and end on a box (live card or user shape) and follow it
        when it moves; their ends can be dragged to another box only. **Any line** (structure or user)
        is reshaped by dragging its middle-segment handles; ends never move. Delete on a structure
        line restores the computed route (real connections cannot be deleted).
      - **Saving:** n8n serves webhook HTML with `Content-Security-Policy: sandbox` (no
        allow-same-origin) → no localStorage, origin `null`. So the drawing is POSTed (text/plain, no
        preflight) to the same path `/webhook/noras-structure` (new nodes "รับการแก้ไขผัง" →
        "บันทึกการแก้ไขผัง" (`editor-save.js`: validates types/colours/numbers, text ≤ 500, body ≤ 300 KB)
        → "ตอบผลการบันทึก"), stored in the workflow static data `editorDoc`, and embedded in the page as
        `window.NORAS_SAVED`. n8n answers `Access-Control-Allow-Origin: null`, so it works in Chrome;
        the Claude app's browser pane blocks every page fetch, so saving shows an error there. The
        tailnet `tailscale serve` path also forwards POST: anyone on the tailnet can change the drawing
        (annotations only, never the system). Tested in the pane: insert/type/connect/reshape/undo/
        delete; server save tested with curl (then reset to empty).
    - **Ends slide on the box, fewer lines by default, line explanations (2026-12-02 late, user:
      "จุดต้นและจุดปลาย … ขยับตามขอบของกล่องได้", "ลดการทับซ้อนของเส้น … ให้เด็ก ม.3 มองออก", "คลิกที่เส้น
      … อธิบายจากต้นทางไปปลายทาง … เลือกหลายเส้น A ไป B ไป C")**; old files `work/before-n8n-explain-20261202/`:
      - Editor: the ends of **every** line (structure lines too) have handles; dragging slides the end
        along its own box's border (it cannot leave the box). A user connector dropped on another box
        moves there. A reshaped structure line stays valid while both ends lie on their cards' borders.
      - Progressive disclosure (the readability fix): by default only the alert workflow (1–10) is
        shown; data/replication/monitoring/n8n lines are ticked on in the header. Clicking a card shows
        all of its lines even when their type is off and fades the rest. Hash key for line types renamed
        `k` → `ln` (old links open with the new default).
      - Click a line (view mode) → glass panel "A → B": what the line carries (its label or the line
        type in plain Thai) and what A and B are (their roles). Shift/Ctrl/⌘-click more lines → they are
        ordered into one path (start = a box nobody points to; reversed hops are marked) and explained
        step by step "เริ่มที่ … ผ่าน … ไปจบที่ …"; if they do not form one path, the panel says so.
        Other lines and cards fade; Esc or × clears. Lines have a 16 px invisible hit area.
      - Tested in the pane: default view, single and multi-line explanation (real Shift-click), end
        sliding on core's border.
    - **n8n owner reset 2026-11-30 ~21:20** (user forgot the password; no SMTP): `n8n
      user-management:reset`; DB copy before it in the volume as
      `database.sqlite.before-owner-reset-20261130`. The user creates the new owner on `/setup`.
  - n8n is not wired into the alert flow and is not in the architecture
    diagram.
- The groups talk over the internal Docker network `noras_link`, which replaces
  the former Tailscale VPN. The monitoring services share `noras_observability`.
- Database networks (2026-11-24):
  - Core PostgreSQL is only on `noras_database`. That network is shared with
    Core (read-write), Zabbix server/web (role `zabbix`), and Grafana (read-only
    role `grafana_reader`).
  - **Zabbix has no database of its own** (since 2026-11-24). Zabbix
    server/web connect directly to N.O.R.A.S. PostgreSQL on `noras_database`
    and store everything in schema `zabbix` of database `noras`, as role
    `zabbix`. That role owns only that schema and cannot read Core's tables.
  - Core and Grafana read Zabbix data through the secret-free views in schema
    `noras_zabbix` (hosts, interfaces, items, latest values, open problems,
    trigger events, hourly trends). They do not read the raw Zabbix tables.
  - Zabbix alerts still reach Core by webhook.
  - Details: `noras-database/zabbix-views/README.md`.
- Zabbix monitors the Zabbix ↔ Hermes connection (since 2026-11-25). The
  host is **Hermes Agent** in group `CONTAINER · SERVER UBUNTU 1`. The checks
  are an HTTP check of `hermes:8642/health`, the TCP response time, and TCP on
  dashboard port `:9119`. A row "Zabbix ↔ Hermes Agent" on dashboard Global
  view shows them. Created by
  `noras-core/noras-monitoring/zabbix/setup_hermes_monitoring.py`.
- The host machine itself is monitored by Zabbix agent 2 installed natively on
  the host and reached at `host.docker.internal:10050`.
  - **Interface speed items (2026-12-01, user choice "A: แก้ template").** "Linux by Zabbix agent"
    (and "... active") reads `/sys/class/net/<if>/speed` × 1,000,000 into an unsigned item. Linux
    gives -1 for a card without link or a virtual one (eno1–4, eno50–52 unplugged, tailscale0) and
    refuses the read for Wi-Fi, so 9 items were "not supported". `noras-setup zabbix-iface-speed`
    (Admin) puts two steps first on the template item prototype: "check for not supported → 0" and
    "in range ≥0 → 0", then the original ×1,000,000 and 1 h heartbeat. 0 = unknown / no link; a card
    with link keeps its real speed. Run it again after a template re-import or upgrade.
  - **Server processes NORAS does not run (2026-12-01, `noras-setup zabbix-server-health`, Admin).**
    Template "Zabbix server health" watches every process type; NORAS starts no ICMP pinger
    (`ZBX_STARTPINGERS=0`, ICMP off), SNMP trapper (traps off), IPMI, Java, VMware, report or
    connector processes, so 12 items said "No … processes started" for ever. They are disabled on
    the template (their "utilization is high" triggers stop too); the 33 items of processes that do
    run are unchanged. Found by that error, so it is safe to re-run after a template re-import. If
    one of those processes is ever started, enable its items on the template again.
  - Trigger "Linux: Number of installed packages has been changed" is **Information**
    (since 2026-11-27, user decision): unattended-upgrades changes packages routinely, so
    it no longer starts a Hermes analysis. Changed on the template trigger by
    `noras-core/noras-monitoring/zabbix/set_package_trigger_info.py` (Admin). Run it again
    after a template re-import or upgrade.
- **Internet check from the host OS** (since 2026-11-26, user decision). Zabbix
  agent 2 on the host opens HTTPS with certificate verification
  (`web.certificate.get[<site>,443]`, every 30 s, 1/0) to `www.cisco.com`,
  `api.opentyphoon.ai` and `www.google.com`. A captive portal counts as down.
  - `noras.internet.up` = 1 when **any** site works, so one site's own outage is
    not "no Internet".
  - Trigger "NORAS host: no Internet (HTTPS to outside fails)" (Average) fires
    after 90 s with no site. The learning trigger "Hermes learning paused: no
    Internet" depends on it, so it is not reported twice.
  - Core reads this item to cross-check its own probe (see Internet loss during
    learning). NORAS's internal network is monitored separately and is not
    affected.
  - Created by `noras-core/noras-monitoring/zabbix/setup_internet_monitoring.py`
    (Admin password).
- **Internet failover eno52 → Wi-Fi** (2026-11-30, user request): `noras-uplink.service`.
  - **Portal mode + login button (2026-12-01, user request; option A chosen by the user).**
    When eno52 has an address but the university login page answers HTTPS, noras-uplink
    **disconnects eno52** (mode `portal`), Wi-Fi carries everything, and Zabbix raises
    "Uplink: eno52 ติดหน้า login มหาวิทยาลัย ปิด eno52 แล้ว ใช้ Wi-Fi สำรอง" (Warning, tag
    `noras_button=uplink_login`) -> Discord alert with the button **🔓 เปิด eno52 เพื่อ login**
    (bot: Administrator/Manage Server only, confirm step, writes the press on the Zabbix event).
    The same action is the Zabbix script **"เปิด eno52 เพื่อ login มหาวิทยาลัย"** (host menu of
    "Zabbix server" on the map, Zabbix administrators, `zabbix_get … system.run`). Both run
    `sudo -n /usr/local/sbin/noras-uplink login-mode` through the host agent (no arguments;
    AllowKey in `/etc/zabbix/zabbix_agent2.d/noras-detect-os.conf`, sudoers
    `/etc/sudoers.d/zabbix-noras-uplink`; Core uses `integrations/host_agent.rs`).
    - Login mode (`login`): eno52 connected with metric 2000 (Internet stays on Wi-Fi), only the
      login page's addresses routed via eno52 (metric 5); URL in `noras.uplink[portal]` and the
      Information trigger "Uplink: รอ Admin login …". Login done -> `primary`; 10 min without
      login -> eno52 off again. Other failures keep the old `backup` behaviour; `off` = eno52
      disconnected by somebody else, left alone.
    - Zabbix items `noras.uplink[mode]`, `noras.uplink[portal]` (UserParameter ->
      `noras-uplink get`), made by `noras-setup zabbix-uplink` (Admin; also re-applies the Discord
      media type). memory-guard also blocks `noras-uplink` and `system.run` for Hermes.
    - Files staged and installed by the user with sudo (`apply-20261201.sh`); old copies
      `/opt/noras/uplink/*.before-20261201b`. Drill: `sudo bash /opt/noras/uplink/drill-portal.sh`
      (eno52 goes down ~2 min: run it over Tailscale). Core image before: `noras/core:rust-before-uplink-20261201`,
      memory-guard before: `work/memory-guard.before-uplink-20261201` (hook re-approved 15:37).
    - **Review fixes 2026-12-01 evening (INSTALLED 20:39 host, 20:40 Zabbix, 20:45 core+bot; were applied with `sudo sh …/uplink/apply-20261201.sh`, then
      `noras-setup zabbix-uplink`, then redeploy core + discord-bot):** portal needs TLS refusal from
      >= 2 sites; login mode brings eno52 up with the profile metric temporarily 2000 (no ~11 s on
      the portal); login timeout -> reason=login-timeout + Warning trigger "Uplink: login ไม่สำเร็จ…"
      with the button; login-mode needs a token (`/etc/noras/uplink-token`, NORAS_UPLINK_TOKEN in
      noras-core/.env, secret macro {$NORAS.UPLINK.TOKEN}; agent key `noras.uplink.login[<token>]`,
      the system.run AllowKey for it is removed); heartbeat check; Wi-Fi gateway/DNS never routed via
      eno52; `/var/lib/noras-uplink/portal` flag demotes eno52 after a reboot; one nmcli listing per
      round. (The residual "Hermes reads the secret macro as DB superuser" is closed since 21:10:
      Hermes least privilege.)
    - **Review fixes 2026-12-02 (staged; user installs with `sudo sh …/uplink/apply-20261202.sh`):**
      unplugged eno52 (NM `unavailable`) = backup/nolink, not off; token on stdin to
      `login-mode` (sudo-rs 0.2.13 logs arguments and has no `log_allowed`), sudoers = exactly
      `login-mode`; tests in `/opt/noras/uplink/test/run-tests.sh` (30 checks, stubs, no root) —
      run after every script change. The uplink token was logged once by sudo (2026-12-01 20:39):
      rotate it with the pending token rotation.
    - **Login mode switches the Wi-Fi off (2026-12-02, user: "แก้เลย" after the first real portal
      event 00:42).** The FortiGate (F2K60F, portal 172.16.255.1:1000/1003) answers its login page
      with an **empty reply while the host's Wi-Fi session exists**: option A (only the login page via
      eno52) failed 06:27–06:47; the login worked with the Wi-Fi off (2026-12-01 14:39, 2026-12-02
      06:49 by hand). Button/map script now: eno52 up (Internet on Wi-Fi), **Wi-Fi off 60 s later**,
      admin uses RDP **172.18.144.59 over the LAN** (or the console) and opens https://example.com ->
      FortiGate login page; success/timeout/stop/crash all reconnect the Wi-Fi. Discord confirm text,
      Zabbix trigger/script texts updated (core redeployed 07:02, image before
      `noras/core:rust-before-wifioff-20261202`; trigger texts need `noras-setup zabbix-uplink`).
      Script installed with `apply-20261202b.sh` (44 tests). RDP over Wi-Fi drops when the Wi-Fi
      goes off.
    - **Wi-Fi backup health (2026-12-02 review):** the Wi-Fi is probed every ~60 s (not in login
      mode), 3 bad probes -> state `backup=portal|down|nolink|none`; Zabbix item `noras.uplink[backup]`
      + Warning "Uplink: Wi-Fi สำรองใช้อินเทอร์เน็ตไม่ได้ (ถ้า eno52 หลุดจะไม่มีทางออก)" while mode is
      primary. `/opt/noras/uplink/README.md` rewritten as one flow (modes table). 55 tests.
      Installed with `apply-20261202c.sh` + `noras-setup zabbix-uplink`.
  - **The files are on the host's own disk, not in Dropbox** (user decision 2026-11-30).
    They are in `/opt/noras/uplink/` (root-owned): `noras-uplink`, `noras-uplink.service`,
    `install.sh`, `drill.sh` and `README.md`. The project folder `host/uplink/` was removed.
    Edit them there with sudo, then run `sudo sh /opt/noras/uplink/install.sh`.
    - `install.sh` copies the script to `/usr/local/sbin/noras-uplink` and **restarts** the
      service, so the new copy really runs.
    - Optional overrides go in `/etc/noras/uplink.conf`.
  - The backup is the USB Wi-Fi `wlx0cef1547abaa` (RTL8188EUS), connected to the
    university network `Mobile-RMUTT`. It stays connected with route metric 600.
  - Every 3 s the service checks HTTPS through each card on its own (cisco, opentyphoon,
    google).
    - When eno52 fails 2 rounds in a row, eno52's metric is set to 2000 for now only
      (`nmcli device modify`).
    - When eno52 works for 10 rounds, the service runs `nmcli device reapply`.
  - SSH: policy rule `from <eno52 address> lookup 152` (default via eno52), so SSH to
    172.18.144.x keeps working during failover. From outside the LAN, use Tailscale.
    ufw denies 22/tcp in on the Wi-Fi.
  - NAT: eno49 shared-mode NAT follows the default route, so the switch uses Wi-Fi during
    failover; since 2026-11-30 evening that includes the devices on eno49. eno50 is unused.
  - **While failed over, all NORAS Internet traffic (Typhoon, Discord, updates) goes
    through the university Wi-Fi.** The user accepted this when asking for the failover.
  - Drills 2026-11-30 (`sudo bash /opt/noras/uplink/drill.sh` cuts only HTTPS out of eno52):
    - 16:34 (first install): switched to Wi-Fi after 9 s. Internet worked from
      172.16.150.251. Switched back 35 s after the cut was removed.
    - 16:39, from `/opt` after a restart (PID 2629051, one log line per event):
      switched to Wi-Fi after 11 s, back after 36 s.
    - The SSH rule stayed in place both times.
  - Not tested yet: NAT from the switch during failover, because the switch was
    factory-reset at 16:07 and has no IP.
  - **University login on eno52 (found 2026-12-01).** The campus network logs the host out
    **9 hours after its last login** (NetworkManager CONNECTED_SITE at 30 Nov 05:02:06, 14:03:09,
    23:03:24, each 9 h after the previous return). eno52 keeps link and its DHCP address, but HTTPS
    gets the login page's certificate (apps logged `net_error -202`). Someone logged in at 05:03
    and 14:03; nobody did at 23:03, so eno52 stayed on Wi-Fi until its link dropped at 02:06–02:08
    (cable or the campus switch port; nothing on the host before it). Nothing logs in
    automatically (that would need the university password stored on the host; not decided).
  - **Fix 2026-12-01 07:10 (user: "แก้ … เริ่มที่ noras-uplink", keep the current method, do not
    shut eno52 while on Wi-Fi).** Bug: in backup mode the loop re-demoted eno52 whenever its metric
    was "not 2000"; NetworkManager's connectivity penalty raises it above 2000 when there is no
    Internet, so it ran `nmcli device modify` every 3 s (≈3,300 times, 23:03–02:08; no DHCP storm,
    eno52 sent ~7.7 packets/s). Now it re-demotes only when the metric is **below** 2000, and start-up
    treats ≥2000 as backup. The probe now names the cause once per change in the journal:
    `university login needed` (curl 35/51/60, certificate not the site's), `no link (cable or the
    switch port)`, `no answer from any probe site`, and `eno52 has Internet again (was: …)`;
    `noras-uplink check` prints it too. Old copy `/opt/noras/uplink/noras-uplink.before-20261201`.
    Checked after install: 0 reapplies on eno52 while on Wi-Fi with eno52 unplugged. Not yet seen
    live: the login-needed message and the switch back after a real university login.
  - Polkit rule `host/polkit/50-noras-wifi-scan.rules` allows only Wi-Fi scans for
    thanawut. It stops the endless prompt in the remote-desktop session.
- **SW-2960S-01 was factory-reset on 2026-11-30 16:07** (user request: `write erase`,
  `delete flash:vlan.dat`, reload without saving).
  - Everything about the switch below (IP, SSH, accounts, SNMPv3, ACLs, NTP, syslog,
    archive) is gone until it is set up again.
  - **Oxidized history deleted 2026-11-30 17:06** (user: "ลบข้อมูลทั้งหมดจาก oxidize เพราะเรา
    factory reset แล้ว", then "ลบ"). All 11 versions of `sw-2960s-01` (last `49f5aaa`) were removed
    from volume `noras-oxidized_oxidized_data`; Oxidized starts a new repository with the next
    backup. Copy kept outside Dropbox: `~/noras-backups/oxidized-configs-before-delete-20261130.tar.gz`
    (mode 600, checked: 11 commits). `router.db` still lists `sw-2960s-01` (Oxidized will not
    start with an empty list); its backups fail (`no_connection`) until the switch has its IP, SSH
    and the `oxidized` account again. `oxidized-restore` and the practical-exam restore have no
    version to use until then.
  - When it booted, Fa0 had no cable and eno49's cable was in Gi2/0/1. The switch took a
    DHCP lease from eno49's shared dnsmasq and tried TFTP autoinstall from
    192.168.100.1, which failed.
- **SW-2960S-01 re-configured after the reset (2026-11-30 20:12, user: "ทำ … วาง switch-downlink.txt
  ผ่าน console")**: Claude sent `host/console/switch-baseline.txt` over the console with
  `host/console/switch-console.py` (pyserial; stops at any password prompt, sends no secrets).
  - The baseline is the old Oxidized version 49f5aaa without secrets, plus the downlink: hostname,
    domain `noras.local`, ICT, SSH v2 (RSA 2048, key `SW-2960S-01.noras.local`), archive, ACLs
    `NORAS-MGMT`/`NORAS-SNMP`, SNMP view/group `NORAS-RO`, privilege level 5 commands, syslog TCP
    5514, NTP (synchronised, stratum 4), vty `login local` + SSH only, Gi2/0/1 access VLAN 1
    (portfast, bpduguard), Fa0 shut, Vlan1 192.168.100.2 static, `lldp run`, `write memory`.
  - Changed against 49f5aaa: `no ip http server` / `no ip http secure-server` (telnet 23, HTTP
    80/443 now closed; handbook ch. 15).
  - Left to the administrator (secrets): `enable secret`, `username admin|oxidized|noras-exam`,
    `snmp-server user noras-zabbix NORAS-RO v3 auth sha … priv aes 128 …`. Until then SSH has no
    user, Zabbix SNMP and Oxidized fail. The console has no login (as before the reset).
  - Live check: the host's lldpd now sees "SW-2960S-01.noras.local", Gi2/0/1, mgmt 192.168.100.2
    over LLDP and CDP; Core updated Zabbix by itself.
  - 20:24–20:48 the administrator typed `username admin`, `username oxidized` (Oxidized backed up
    the switch again at 20:24) and the SNMPv3 user `noras-zabbix` (group NORAS-RO, SHA/AES128).
    Zabbix polls the switch again from 20:48 (interface available, `noras.snmp.alive` = 1), with the
    passphrases already in the secret macros. No `enable secret` (user choice: console `enable` is
    then password-less). `line con 0` has `login local`.
  - **Open (defense handbook ch. 15):** the oxidized password and both SNMPv3 passphrases are one
    short, guessable value and were shown on the terminal while typed. Change them to long,
    different values (switch, `router.db`, `noras-setup zabbix-switch`).
- **Downlink eno49** (user decisions 2026-11-30: "ตั้งค่าให้ eno49 เป็น Downlink"; map + NetBox,
  automatic, switch side and host side; port = "wherever the cable is now").
  - **Revised the same evening** (user: "Reset eno50 ให้เป็นปกติ ย้ายค่า nat และการแจก dhcp ไป eno49",
    confirmed "ใช่"): the VLAN 100 plan is **dropped**. eno49 is one network for the switch and the
    devices: the switch port (now **Gi2/0/1**) is an access port in **VLAN 1**, the switch keeps
    192.168.100.2 static on **Vlan1**, and the host's shared DHCP (192.168.100.10–254, router + NAT)
    serves the devices, which can therefore reach the Internet. This knowingly mixes management and
    devices (defense handbook ch. 16 asks for a separate management network): user's choice.
    eno50 is reset to an unused port (see "Device network").
  - Replaces "eno49 → Fa0 (out-of-band)"; Fa0 is shut.
  - Switch side: `host/downlink/switch-downlink.txt` (console paste).
  - Host side: `sudo sh host/downlink/install.sh` → lldpd (CDP via `-c`, on eno49 only, no OS
    version sent), `noras-downlink-watch.service` (runs as `_lldpd`, which owns the lldpd socket; a
    DynamicUser could not read it), posts `lldpcli -f keyvalue` to Core on every change and every
    60 s, and `noras-mgmt ipv4.never-default yes` (the connection keeps its name `noras-mgmt`).
    Device events on eno49: `host/devices/install.sh`.
  - Core (`crates/noras-core/src/downlink`, `api/downlink.rs`; Bearer `DEVICE_EVENT_TOKEN`):
    `POST /api/v1/downlink/lldp`. It works from the host's own view, so it still works when SNMP to
    the switch is down (the gap of 2026-11-30 15:25–16:13: nothing noticed the cable move or the
    factory reset). The first version also had `/api/v1/downlink/dhcp` (a DHCP lease on eno49 =
    alarm); it was removed when the device network moved to eno49.
    - Map "Local network": the link NORAS host ⇄ switch is "Downlink · eno49 ⇄ <port> · VLAN n":
      green in VLAN 1, orange with "⚠ ไม่ใช่ VLAN 1" otherwise, grey dashed "(ไม่พบล่าสุด)" when
      nothing is heard. The topology job never touches links whose label starts with "Downlink".
      It replaced the hand-drawn "eno49 ↔ Fa0 · 192.168.100.0/24".
    - Zabbix (`noras-setup zabbix-downlink`, Admin): trappers on "Zabbix server"
      `noras.downlink.port` / `.vlan`; triggers: port moved (Information), no switch heard
      (Average), not VLAN 1 (Warning), no report for 10 min (Information). A re-run deletes the old
      DHCP item/trigger and the VLAN 100 trigger. The switch's Zabbix IP is **not** changed
      automatically (a reset switch has no SNMPv3 user).
    - NetBox: the switch port gets the description "Downlink: NORAS host eno49 (VLAN n)"; a port
      that had it before is cleared. Found by CDP/LLDP name, else the only `access-switch`.
  - Deployed: Core 2026-11-30 17:01, 17:19, 19:18 (rollback tag
    `noras/core:rust-before-downlink-20261130`). Live: lldpd saw Gi2/0/1 VLAN 1 by CDP; Core set the
    map, Zabbix and NetBox (GigabitEthernet2/0/1 described) from a real report at 18:06.
    Old host files: `work/before-eno49-devices/`.
- **Zabbix 8.0 LTS** (upgraded from 7.0.32 on 2026-11-30 15:25, user request).
  - Images: `zabbix-server-pgsql`, `zabbix-web-nginx-pgsql` and the `zabbix-agent2`
    sidecar, all `alpine-8.0.0`. The native host agent2 stays 7.0; it is supported.
  - The DB upgrade (dbversion 7000000 → 8000000) ran automatically when the server
    started. It took 4 s and logged no warnings. Supported PostgreSQL is 15–18.
  - **Before any future Zabbix upgrade, drop the `noras_zabbix` views.** They reference
    Zabbix tables and would block ALTERs:
    `docker exec noras-postgres psql -U postgres -d noras -c 'DROP SCHEMA noras_zabbix CASCADE'`.
    After the upgrade, run `bash noras-database/zabbix-views/apply.sh`.
  - Backups are outside Dropbox, in `~/noras-backups/` (mode 700):
    - `noras-before-zabbix8-final-20261130T0824Z.dump` (pg_dump -Fc of `noras`);
    - `globals-before-zabbix8.sql`.
    - The earlier dump was restore-tested into a scratch PostgreSQL 17; row counts
      matched. This is the first tested backup (defense handbook D11). It is still a
      one-off, not a schedule.
  - Rollback: stop zabbix-server/web, drop and restore `noras` from the dump, then go
    back to the `alpine-7.0.32` images. Copies of the old files are in
    `work/before-zabbix8/`. Data collected after the upgrade would be lost.
  - **API removed in 8.0 that our code used**, now ported:
    - `hostinterface.create/update/delete` → `host.update` with the whole
      `interfaces` list. Existing interfaces keep their `interfaceid`, so their items
      stay bound. Used in Core `devices/mod.rs` (Link, Unlink, IP follow) and
      `noras-setup` `switch.rs`.
    - `event.get` `select_acknowledges` → `selectAcknowledges` (`noras-setup` `fault.rs`).
    - Tested on 7.0 and on 8.0 with a temporary host in `NORAS/Devices` (add SNMP
      interface, move IP, remove it). The test host was deleted afterwards.
  - Other 8.0 changes checked:
    - Every trapper item already names allowed host `core`. A field left empty would
      now deny every sender.
    - No code uses the removed `auth` field or the removed macros.
    - TLS verification is a new default only for vendor templates and media types
      that are re-imported. Our Discord media type is unchanged.
  - Grafana Zabbix app is 6.12.0 (6.11 adds Zabbix 8.0 support). Grafana's read-only
    token works against 8.0.
  - Not yet re-tested after the upgrade: the full alert chain with the drill
    (`noras-setup zabbix-fault`, Admin password), and the switch.
    - At 15:25:11–34, the same minute as the upgrade, eno49 lost link, and the FTDI
      console adapter re-attached on USB. Since then 192.168.100.2 does not answer
      ARP, so SNMP to the switch times out. This is a physical or link problem, not
      Zabbix.
- **Zabbix is the primary management console** (since 2026-11-24). It is used
  for hosts, templates, triggers, problems and acknowledgement, actions, and
  maintenance. Grafana is the complementary dashboard layer and is used
  alongside Zabbix. Its home page (*N.O.R.A.S. Home*) and every N.O.R.A.S.
  dashboard link to Zabbix. The administrator receives notifications (Zabbix
  webhook + Hermes) and manages the system through Zabbix.
- **Zabbix monitors every data store**, in host group `N.O.R.A.S DataBase` (sub-groups Postgres, Netbox, Loki, Oxidized, matching the diagram):
  - One Zabbix host per diagram box: `DataBase · Postgres`, `DataBase · Netbox`,
    `DataBase · Loki`, and `DataBase · Oxidized`.
    - `DataBase · Netbox` covers NetBox's web app plus its own PostgreSQL
      (`netbox-db`) and Redis.
  - PostgreSQL is checked through the `zabbix-agent2` sidecar with role
    `zbx_monitor`. The user granted Zabbix full access, so that role is
    **SUPERUSER** in both databases (2026-11-24).
  - **Items the server versions no longer provide (2026-12-01, `noras-setup zabbix-db-items`,
    Admin; run again after a template re-import or upgrade).** PostgreSQL 17+ (noras-postgres 17,
    netbox-db 18) removed `buffers_backend` / `buffers_backend_fsync` from pg_stat_bgwriter: both
    rate items disabled on template "PostgreSQL by Zabbix agent 2". NetBox's cache is **Valkey
    9.1** (reports `redis_version:7.2.4`): `aof_rewrite_buffer_length` is gone, so that item
    prototype is "create disabled + do not discover" on "Redis by Zabbix agent 2" and the discovered
    item on netbox is disabled; Valkey says `server_mode`, not `redis_mode`, so "Redis mode" reads
    either (now `standalone`). NetBox host: 0 unsupported items after this.
  - Loki and the NetBox web app are checked by HTTP.
  - Oxidized, by HTTP. This host stays disabled until `router.db` lists real
    devices, because Oxidized will not start with an empty list. Since
    2026-11-26 `router.db` lists `sw-2960s-01` and Oxidized runs, so this
    Zabbix host is **enabled** (the user turned it on in the web UI on
    2026-11-26). Its first check gave `noras.http.up[oxidized]` = 1.
    `setup_datastore_monitoring.py` now creates the host enabled
    (`status=0`). The Core API token cannot call `host.update`, so changing
    hosts needs an Admin login.
  - Each of these Zabbix hosts links to its own web page through the host menu
    **NORAS → Open web UI**:
    - **Adminer** (`127.0.0.1:8081`), the web server for the PostgreSQL data
      stores, opened on the N.O.R.A.S. or NetBox database.
    - The NetBox UI (`127.0.0.1:8008`) as the single web server for all of
      NetBox.
    - Grafana "N.O.R.A.S. Logs" for Loki.
    - The Oxidized web UI.
  - The rule change and its reason (Netmiko had no database; Zabbix does) are
    in `docs/architecture/phase6-monitoring-integration.md`.
- **Device management network** (since 2026-11-26, user decision): the host's
  NIC `eno49` is cabled directly to the management port `FastEthernet0` of the
  first switch, a Cisco **WS-C2960S-48TD-L** (IOS 12.2(55)SE7, hostname
  `SW-2960S-01`).
  - The network is `192.168.100.0/24`. The host is `192.168.100.1`
    (NetworkManager connection `noras-mgmt`, `ipv4.method shared`, which NATs
    the switch to the internet through `eno52`). The switch is `192.168.100.2`
    with gateway `.1`.
  - This network is separate from the LAN 172.18.144.0/24.
  - **Incident 2026-11-27 06:47–06:52:** unattended-upgrades upgraded `network-manager`
    and restarted it. The old shared-mode dnsmasq kept `192.168.100.1`, so `noras-mgmt`
    could not start and the switch was unreachable. Zabbix sent no alert, because an
    unreachable device stores no values and `max(#2)=0` never fired. Fixes:
    - drop-in `docs/host/networkmanager-noras-dnsmasq.conf`
      (`/etc/systemd/system/NetworkManager.service.d/`) kills NetworkManager's dnsmasq on
      stop and before start;
    - trigger "No data from {HOST.NAME} for 90 seconds (unreachable)"
      (`nodata(noras.snmp.alive,90s)`, Average) in template "NORAS Neighbors by SNMP".
    - Manual recovery if it happens again: `sudo pkill -f pid-file=/run/nm-dnsmasq-` and
      then `sudo nmcli connection up noras-mgmt`.
  - SSH is v2 only, with a 2048-bit RSA key. `line vty 0 15` accepts SSH only,
    with `login local` and ACL `NORAS-MGMT`, which permits only `192.168.100.1`.
  - The console is `/dev/ttyUSB0` (FTDI) at 9600 8N1.
  - Local accounts are created by the user, who types the secrets. Secrets are
    never written here.
    - `admin` has privilege 15.
    - `oxidized` has privilege 5 and is read-only. Level 5 allows only these
      commands: `show running-config view full`, `show version`,
      `show vtp status`, `show inventory`, and `terminal length`/`width`.
  - The switch config is saved with `write memory`.
  - **Zabbix monitors it** (since 2026-11-26): host `sw-2960s-01` in group
    `NORAS/Network devices`, template "Cisco IOS by SNMP", SNMPv3 authPriv
    (user `noras-zabbix`, group/view `NORAS-RO` read-only, SHA + AES128, ACL
    `NORAS-SNMP` permits only `192.168.100.1`). The passphrases are only in the
    secret host macros `{$SNMPV3_AUTHPASS}`/`{$SNMPV3_PRIVPASS}`. It is on map
    "Local network", linked to the NORAS host. Inventory hardware/OS are set, so
    Hermes' nightly learning picks this model. It is also in NetBox
    (`SW-2960S-01`, site Athena, role Access Switch, Fa0 192.168.100.2/24).
    Script: `noras-core/noras-monitoring/zabbix/setup_switch_monitoring.py` (checks
    the passphrases against the switch before saving). After changing SNMPv3
    passphrases, run `zabbix_server -R snmp_cache_reload` in zabbix-server.
- **Automatic topology** (since 2026-11-26, user request):
  - Template **NORAS Neighbors by SNMP**, linked to every host in
    `NORAS/Network devices`, walks CDP and LLDP every 5 minutes (read-only SNMPv3).
    The JavaScript `noras-core/noras-monitoring/zabbix/topology/neighbors.js` turns
    the walk into item `noras.neighbors` (JSON: local port, name, remote port, IP,
    platform).
  - When the count goes up, an **Information** problem "New neighbour on …" is raised.
    It is below the Hermes threshold, reaches Discord, and stays open until the
    administrator closes it in Zabbix.
  - Core job `app/topology/mapper.py` runs every 10 minutes (`TOPOLOGY_*` in
    `noras-core/.env`). It uses Core's read-only Zabbix token; map "Local network" is
    shared read-write with user `noras-core`.
    - It adds each neighbour under its switch: the matching Zabbix host by IP or
      name, otherwise an image with name, platform and IP.
    - It draws a link labelled `port ⇄ port`. A neighbour that disappears keeps its
      element, and its link turns grey and dashed with "(ไม่พบล่าสุด)". Nothing is
      deleted, and hand-drawn links (`↔`) and the "Downlink …" link are never touched.
    - **Dynamic size (2026-12-01, user: "ขยายพื้นที่ MAP ให้เต็ม" → "ทำขนาดเป็น dynamic ได้ไหม"):**
      a map in Monitoring → Maps is always drawn at its fixed size, but the dashboard **Map widget**
      draws it with an SVG viewBox and scales it to the widget (down only, never above the map's own
      size). So:
      - Dashboard **"N.O.R.A.S. Network map"** (id 402, public, owner `noras-core` because Core's
        token created it): one Map widget, 72 columns × 11 rows (770 px), no header, map Local network.
      - Map **1440 × 810** (16:9), title shape `{MAP.NAME}` 1440 wide; Zabbix server at (250, 330),
        switch at (900, 324). Tested: 1193 px window → drawn 1158 wide; 1900 px → 1440 (the cap).
      - Device code puts new devices below the switch and assumes ≥ 800 × 600.
    - A neighbour that is the NORAS host on the downlink (CDP `<remote> ⇄ <local>` matches the
      "Downlink · eno49 ⇄ <port>" link on that switch) is skipped (`topology::drop_downlink`,
      2026-11-30, user: "รวมให้เลย"): its CDP name `thanawut-ProLiant-DL360-Gen9` matched no Zabbix
      host, so it was drawn a second time beside "Zabbix server". The duplicate element and link
      `Gi2/0/1 ⇄ eno49` were removed from the map (backup of the map before the edit in the session
      scratchpad only). Core rollback tag `noras/core:rust-before-topology-dedup-20261130`.
    - It records the neighbour in NetBox: role "Discovered", the switch's site, both
      interfaces, the cable and the IP. It uses NetBox user `noras-core` (view/add/
      change on dcim and ipam only) and `NETBOX_TOKEN` in `noras-core/.env`.
  - **Near real time** (2026-11-26, user decision, both levels):
    - Level 1: every 30 s (`TOPOLOGY_SYNC_SECONDS`) Core asks Zabbix to walk CDP/LLDP
      now (`task.create` check-now with Core's token), then syncs the map. The
      template's own 5-minute interval is only a fallback.
    - Level 2: the switch sends syslog over **TCP** (allowed by the transport policy;
      no SNMP traps) to `192.168.100.1:5514`. A separate container
      `noras-fluent-bit-mgmt` receives it (`noras-database/noras-logs/fluent-bit/
      fluent-bit-mgmt.conf`), so the main fluent-bit stays independent of eno49.
      - Every line goes to Loki (`job=network_syslog, network=mgmt`).
      - Checked 2026-11-27: real switch lines 32–41 arrived with no gap. The five test/drill
        lines (16:18 ×2 and 20:36 on 26/11, `noras-test` ×2 on 27/11) were removed with
        the Loki delete API; Loki's `delete_request_cancel_period` is now 10m.
      - The main `noras-fluent-bit` (127.0.0.1:1514/5514) has received **0 records**: it
        is a loopback-only syslog receiver kept for future LAN devices. Host journald and
        container logs are **not** collected into Loki (not decided).
      - "%LINK-3-UPDOWN … changed state to up" is posted to Core
        `/integrations/topology/link-events` (Bearer `TOPOLOGY_EVENT_TOKEN`, the same
        value in `noras-core/.env` and `noras-database/.env`). Core then checks and
        syncs at +2, +10, +30 and +60 s.
    - Switch side (typed by the administrator):
      `logging host 192.168.100.1 transport tcp port 5514`.
    - Host firewall: ufw is active; the administrator added
      `ufw allow in on eno49 from 192.168.100.0/24 to 192.168.100.1 port 5514 proto tcp`
      (2026-11-26). The first real lines arrived at 16:24.
- **Time on the management network** (since 2026-11-26, user request): the host's
  chrony (synced to Ubuntu NTS, stratum 3) serves NTP to `192.168.100.0/24` only
  (`/etc/chrony/conf.d/noras-mgmt.conf`, copy in `docs/host/chrony-noras-mgmt.conf`,
  with `local stratum 10 orphan` so it keeps serving when the Internet is gone). ufw
  opens UDP 123 on eno49 for that network only. NTP is UDP by nature: this is an
  accepted exception to the TCP-only integration rule, like SNMP polling. The switch has
  `clock timezone ICT 7 0` and `ntp server 192.168.100.1 prefer`. This IOS does not
  expose CISCO-NTP-MIB, so check the sync with `show ntp status` on the switch.
  Verified 2026-11-26 16:30: "Clock is synchronized, stratum 4, reference is
  192.168.100.1", offset 2.6 ms.
- **Fault drill on SW-2960S-01** (2026-11-26, user request; everything restored):
  - A (thresholds): host macros `{$CPU.UTIL.CRIT}=5` and `{$TEMP_WARN}=20`
    (`simulate_switch_fault.py start|stop`, Admin). Two Warning problems at
    17:09/17:11 went through Discord + Core webhook. Hermes (hermes-tools → gpt-oss →
    Typhoon) answered in about 3 minutes each, with correct facts, and Core posted
    each analysis back to Zabbix, which forwarded it to Discord. The whole chain
    took about 5 minutes per problem.
  - B (SNMP cut): on the switch, ACL `NORAS-SNMP` was set to `deny any` (running
    config only; SSH ACL `NORAS-MGMT` untouched).
    - **Gap found:** the SNMPv3 engine probe still answers, so Zabbix kept the
      interface "available" and only marked 555/564 items unsupported. There was no
      problem for more than 15 minutes.
    - **Fix:** template "NORAS Neighbors by SNMP" got item `noras.snmp.alive` (sysUpTime
      every 30 s; every failure → 0, never unsupported) and trigger "No SNMP data from
      {HOST.NAME} for 3 minutes" (Average). Re-test: problem at exactly 3 minutes,
      Discord and Core OK. Hermes skipped it because it resolved before its turn.
    - Lesson: in Zabbix preprocessing, a "check for not supported" custom value still
      goes through the next steps; the JavaScript must pass the 0 on.
  - **Faster detection** (2026-11-26, user decision; AI part deliberately unchanged). Template
    "NORAS Neighbors by SNMP" adds these next to the Cisco template (which is unchanged):
    - The SNMP no-data trigger fires after 2 failed checks in a row (about 1 minute).
    - `noras.cpu.1min` (cpmCPUTotal1minRev, 30 s): "CPU over {$CPU.UTIL.CRIT}% for 2 minutes (fast)",
      Warning.
    - `noras.env.worst` (ENVMON temperature/fan/PSU states, 30 s): Environment WARNING (Warning)
      and Environment CRITICAL (High).
    - **Switch syslog → instant problem:** fluent-bit-mgmt posts Cisco severity 0–3 lines to
      Core `/integrations/syslog/alerts`. Core drops link-up lines and duplicates within 60 s,
      finds the switch (its name in the line, else the only switch), and pushes
      "SEVn %FAC-n-MNEMONIC: text" with the Zabbix sender to trapper item
      `noras.syslog.alert` (allowed host `core`).
      - Triggers: sev 0–2 → High, sev 3 → Average. One problem per message, closed by
        hand. Core's token cannot close problems.
      - Test: a simulated `%LINK-3-UPDOWN … down` became a problem in **1 second**.
      - The syslog source address is Docker Desktop's proxy (192.168.65.1). With more
        than one switch, set `logging origin-id hostname` on each switch.
  - Restore: ACL back to `permit 192.168.100.1`, drill macros deleted, all switch
    problems resolved, unsupported items back to the 18 StackSub ones, SSH reachable,
    and Oxidized re-backed up the restored config.
  - Limits: only devices that speak CDP or LLDP are seen (no MAC-table discovery
    yet). Devices on the front ports are not reachable from NORAS, because Fa0 is
    out-of-band. Setup: `setup_topology_monitoring.py` (Admin).
- **Oxidized is running** (since 2026-11-26). Its live config is
  `noras-database/oxidized/oxidized/config/`; that folder is bind-mounted, and
  the sibling `config/` folders are stale copies.
  - Settings: `model: ios` and `vars.ios_rbac: true`, which makes Oxidized use
    `show running-config view full`. Output goes to Git
    (`data/configs.git` in volume `noras-oxidized_oxidized_data`).
  - `router.db` has the columns `name:model:ip:username:password` and file
    mode 600. It lists `sw-2960s-01:ios:192.168.100.2:oxidized:<secret>`.
  - The first backup succeeded on 2026-11-26.
  - net-ssh negotiates the switch's legacy `diffie-hellman-group1-sha1`,
    `ssh-rsa` and `aes-cbc` by itself, so no `ssh_kex` vars are needed.
  - Host OpenSSH needs them enabled in `~/.ssh/config` (host `sw-2960s-01`).
  - **Backup on every config change** (since 2026-11-27, user decision). The switch
    logs `%SYS-5-CONFIG_I` when someone leaves configuration mode (PuTTY, console or
    a future web CLI). fluent-bit-mgmt forwards it to Core
    `/integrations/syslog/config-changes`.
    - Core waits 20 s for the edits to settle, then calls Oxidized `PUT
      /node/next/<node>` (`next_adds_job: true`), so a new Git version exists within
      about 30 s. The Oxidized node name equals the Zabbix host name.
    - Core also pushes "config changed by <user> via <line> (<address>)" to trapper
      `noras.config.change` (template "NORAS Neighbors by SNMP"). Trigger "Config of
      {HOST.NAME} changed" (Information) clears after 10 minutes.
    - The hourly backup still runs, as the fallback.
  - **Restore (like Windows System Restore)**:
    `noras-core/noras-monitoring/oxidized/restore_config.py list | diff <ver> | serve <ver>`.
    - `serve` hands one version to the switch over **HTTP (TCP)** on
      `192.168.100.1:8099`, under a random one-time path, only to 192.168.100.0/24,
      for at most 10 minutes. TFTP is not used (UDP; transport policy). ufw rule (the
      user adds it): `ufw allow in on eno49 from 192.168.100.0/24 to 192.168.100.1
      port 8099 proto tcp`.
    - The switch does the restore itself: `configure replace http://… list time 5`
      (answer Y), check, then `configure confirm` and `write memory`. Without a confirm
      it rolls back after 5 minutes. The 2960S (IOS 12.2(55)SE7) supports `copy http:`,
      `configure replace http:` with `list`/`time`/`revert`, and `configure terminal
      revert timer` (checked by the user 2026-11-27).
    - The administrator types the admin password in the CLI. NORAS never stores or
      uses a privileged device account; `oxidized` stays privilege 5, read-only.
  - **Web CLI: Apache Guacamole** (since 2026-11-27, user decision; `noras-access/`,
    included in SERVER UBUNTU 2). Containers `noras-guacd` and `noras-guacamole` (1.5.5),
    network `noras_access` plus `noras_database`. Web UI only on `127.0.0.1:8095/guacamole`.
    - Data lives in schema `guacamole` of database `noras`, role `guacamole` (same pattern
      as `zabbix`). `noras-access/guacamole-initdb.sql` has the built-in
      guacadmin/guacadmin removed. The administrator creates their own admin with
      `noras-access/set_admin.py` (types the password). Group `noras-admins` can open
      every device.
    - Core keeps one SSH connection per Zabbix host in `NORAS/Network devices` (every
      5 min, `app/access/guacamole.py`; grants in `noras-access/apply-db.sh`). It
      **never stores device credentials**: the terminal asks at each login.
    - Every session is recorded (typescript + screen, no key presses, so passwords are
      not kept) in volume `noras-access_recordings`, and can be replayed in Guacamole's
      history.
    - Zabbix host menu (also from the map) `NORAS → Open CLI` opens Core `/cli/<host>`,
      which redirects to the device in Guacamole. `NORAS → Config history (Oxidized)` is
      next to it. Zabbix checks Guacamole (host `Access · Guacamole`, group
      `NORAS/Device access`). Setup: `noras-access/setup_zabbix.py` (Admin).
    - **Hermes reads device config only from Oxidized** (since 2026-11-27, user decision). It
      has no Guacamole account and no device password.
      - hermes-tools has `get_device_config` and `get_config_changes` (`OXIDIZED_URL`,
        network observability, redact()), and `collect_context` carries `last_config_change`.
      - Core offers both tools to Typhoon only through `sanitize.py`: no `!` comment lines
        (Oxidized's header holds serial numbers), no credential/SNMP/AAA lines, IP/MAC
        masked, at most 150 config / 60 diff lines.
      - Skill `noras-data` tells Hermes how to read them.
      - Hermes and Guacamole (checked 2026-11-27; **closed 2026-12-01: Hermes has no access to
        schema guacamole any more**, see "Hermes least privilege"): Hermes was SUPERUSER on the primary
        `noras-postgres` (service `noras`), not only on its cache, so it can read **and
        write** schema `guacamole` (users, permissions, connections). This follows the
        "Hermes full access" decision. The device boundary is the switch password: it is
        never stored in Guacamole, NORAS or the DB, so even a Guacamole login gives only a
        device login prompt. Session recordings live in a volume Hermes cannot mount.
        2FA in Guacamole would not stop a superuser, so it is not the fix for this. The
        options are a separate DB for Guacamole, or narrower Hermes rights; neither is
        decided.
    - Link with Oxidized: a change made in the CLI logs `%SYS-5-CONFIG_I`, so Oxidized
      backs the device up within about 30 s (above). guacd's libssh2 1.11 supports the
      2960S's legacy `diffie-hellman-group1-sha1`, `ssh-rsa` and `aes-cbc`.
  - **Safety timer for everyday edits**: `configure terminal revert timer <min>` …
    `configure confirm` (like Windows' "keep these display settings?"). It needs
    `archive`; the user set `archive / path flash:noras-arch / maximum 5` and saved it
    on 2026-11-27 07:32. That change was the first real end-to-end test: CONFIG_I at
    07:32:12, Zabbix "config changed by admin via vty0" at 07:32:19, Oxidized commit
    a7ad5ca at 07:32:45 with the diff.
- Transport policy: SNMPv3 `authPriv` polling is allowed (it replaces the
  earlier TCP-only rule). Other integrations stay TCP. SNMP traps and ICMP stay
  disabled. Details are in
  `docs/architecture/phase6-monitoring-integration.md`.
- The related research (`งานวิจัยที่เกี่ยวข้อง/`) is the basis for the Zabbix
  design: Zabbix with SNMP polling of switches, templates and triggers, Docker
  deployment, Grafana through the Zabbix plugin, and webhook/LINE
  notification.
