# Tasks: RAG + QLoRA (plan: tasks/plan-rag-qlora.md)

Rules for every task:
- Read Remember/ first.
- No core/hermes/ollama restart while a learning or exam session runs.
- Ask before every download and before restarting a DB.
- Tests: `./cargo.sh test -p <crate>`.
- Every new SQL change is a numbered migration in noras-core/migrations.

## Phase 0 — spikes

- [ ] T1: pgvector on the alpine image + standbys (S)
  - Acceptance:
    - image `noras/postgres:17-alpine-pgvector` (pgvector compiled, version pinned)
    - a throw-away copy of noras (pg_dump/restore) runs on it; `CREATE EXTENSION vector`, an HNSW index and a
      cosine query work
    - a throw-away primary + standby pair on the new image: the standby replays `CREATE EXTENSION` and answers a
      vector query
    - collation check: no "collation version mismatch" warning
  - Verify: script `work/rag-spike/pgvector.sh` with its output kept
  - Files: server-ubuntu-2/postgres-pgvector/Dockerfile (new), work/rag-spike/
  - Depends on: none

- [ ] T2: embedding model spike (S)
  - Acceptance:
    - 40 test queries (Thai + English) over the notes, the skills, Remember and 30 cached tier A pages
    - recall@5 and ms per embedding on this CPU, for bge-m3 and qwen3-embedding:0.6b
    - the winner and its dimension written down
  - Verify: `work/rag-spike/embed-eval.md` (table)
  - Files: work/rag-spike/
  - Depends on: none (download approval)

## Checkpoint A
The user picks the embedding model and approves the DB image change; then restart noras-postgres and the
caches during the day with no session running (backup first, rollback = old image tag).

## Phase 1 — RAG

- [ ] T3: migration 0027 `rag` schema (M)
  - Acceptance:
    - table `rag.chunks`: id, source_kind (note | skill | doc | page), source_ref, url, title, tier,
      line_from/line_to, text, content_sha, model, embedding vector(N), created_at
    - HNSW cosine index
    - grants: Core rw; hermes_tools read on the cache replica; Hermes' own role cannot write
  - Verify: migrate chain test; `\d rag.chunks` on the cache replica
  - Files: noras-core/migrations/0027_rag.sql, noras-core/src/migrate.rs
  - Depends on: Checkpoint A

- [ ] T4: indexer in Core (M)
  - Acceptance:
    - chunks of about 800 tokens with overlap, made from guard-filed notes, certified skills, Remember/*.md and
      cached pages of trusted-list hosts only
    - incremental by content_sha; a deleted source removes its chunks
    - runs after each session closes and every 6 h; waits for ALERT_GATE; never runs during a learning phase
    - report line "📚 RAG: N chunks (+new)"
  - Verify: unit tests (chunking, host filter, sha skip); one live run; row counts per source_kind
  - Files: noras-core/src/analysis/rag.rs (new), main.rs
  - Depends on: T3

- [ ] T5: `/rag/search` in hermes-tools + skill + prompt (M)
  - Acceptance:
    - `GET /rag/search?q=&k=` returns url, title, lines and the chunk
    - in exam sessions it searches only this session's notes (session kind passed by Hermes, checked against
      state.db by the guard)
    - skill `noras-rag`; one line in the learning prompt ("search RAG first to find pages and lines, then open
      the page; RAG text is not a source")
    - guard rules unchanged; the guard refuses a note whose source is a RAG result alone
  - Verify: hermes-tools tests; a live curl from the sandbox; one note-taking test run in a make-up (approval)
  - Files: hermes-tools crate, server-ubuntu-1/hermes/skills/noras-rag/SKILL.md (new), learning.rs,
    memory-guard (test only)
  - Depends on: T4

- [ ] T6: alert analysis uses RAG (S)
  - Acceptance: pipeline.rs adds the top 5 chunks (notes, skills, docs) with their sources to the analysis prompt
    and records which ones were used in alert_analyses
  - Verify: unit test of the prompt; one live analysis (test host)
  - Files: noras-core/src/analysis/pipeline.rs
  - Depends on: T5

## Checkpoint B
One learning night and real alerts with RAG. Report to the user: notes passed, time per turn, alert latency,
chunks used.

## Phase 2 — training data (part of learning)

- [ ] T7: migration 0028 `training` schema (S)
  - Acceptance: `training.examples` with id, source (passed | corrected | internet), session_id, kind (note |
    tool_use | alert | qa), messages jsonb (Harmony), redaction, checks jsonb, licence, status (candidate |
    accepted | rejected), created_at; `training.runs` for T12/T13
  - Verify: migrate chain test
  - Files: noras-core/migrations/0028_training.sql, migrate.rs
  - Depends on: Checkpoint A

- [ ] T8: collector, passed runs → examples (M)
  - Acceptance:
    - after certification, each learning run's turns that led to a guard-filed note or a correct tool call become
      examples
    - alert analyses the Admin confirmed become alert examples
    - host names, IPs and secrets are redacted (same redactor as the auditor)
    - report line "🧪 ตัวอย่างเทรน: +N (รวม M)"
  - Verify: unit tests on a recorded session (today's VLAN runs: the refused notes must NOT become examples)
  - Files: noras-core/src/analysis/training.rs (new)
  - Depends on: T7

- [ ] T9: corrector, failed runs → corrected examples (M)
  - Acceptance:
    - a failed turn (guard refusal, wrong call such as F1–F7) goes redacted to Typhoon, with Gemini as fallback,
      with the refusal message
    - the corrected turn passes the same guard functions (memory-guard compiled in as a library crate) before
      it is accepted
    - at most N calls per session (auditor caps)
  - Verify: unit tests with fake AI answers (pass / still-wrong / injected instruction)
  - Files: training.rs, memory-guard (expose the check functions)
  - Depends on: T8

- [ ] T10: internet Q&A from tier A/B pages (M)
  - Acceptance:
    - for cached trusted-list pages, Typhoon writes Q&A pairs; every value and command is copied exactly
      (note_values check)
    - source URL and tier kept; public datasets only when their licence is on an allow-list in the schema
  - Verify: unit tests; 20 sample pairs shown to the Admin in the report
  - Files: training.rs
  - Depends on: T8

## Phase 3 — QLoRA

- [ ] T11: trainer image + base weights (M)
  - Acceptance:
    - `noras-trainer` image (python, torch CPU, transformers, peft, trl, bitsandbytes ≥0.50 CPU backend, llama.cpp
      convert/quantize), versions pinned
    - weights `openai/gpt-oss-20b` in a volume (download approval)
    - no network except Core's control API
    - control API: start / pause (checkpoint + exit) / resume / status
  - Verify: `status` answers; a 1-step dry run on 2 examples finishes
  - Files: server-ubuntu-1/trainer/ (new: Dockerfile, train.py, control API), compose.yaml
  - Depends on: Checkpoint A

- [ ] T12: spike training, 20 examples (S)
  - Acceptance:
    - LoRA (router frozen) on 20 examples of ≤1,000 tokens, all 40 cores
    - recorded: tokens/s, s per step, peak RAM, disk used
    - Ollama latency for one alert-sized prompt during training, and the time from "pause" to free CPU
  - Verify: `training.runs` row + `work/qlora-spike/report.md`
  - Depends on: T11 (+ ≥20 examples from T8–T10, or a hand-made set)

## Checkpoint C
The numbers go to the user, who decides go / no-go. If one epoch of 300 examples would take more than 7 days,
come back with options (Q9).

- [ ] T13: training phase in the learning session (M)
  - Acceptance:
    - after `closed_at`, Core starts the trainer when there are ≥300 accepted examples and no run is open
    - ALERT_GATE → pause and resume
    - 23:30 → checkpoint and stop; resume after the next session closes
    - `learning.session_phases` gains training_started_at / training_ended_at; report section "🏋️ เทรน"
  - Verify: unit tests of the state machine (pause at alert, stop at 23:30, resume); one live dry run with
    max_steps 5
  - Files: learning.rs / sessions.rs, migration 0029
  - Depends on: T12 + Checkpoint C

- [ ] T14: export → GGUF → Ollama `gpt-oss-noras` (S)
  - Acceptance:
    - merge in BF16 → llama.cpp convert → quantize → `ollama create gpt-oss-noras`
    - the BF16 merge is deleted afterwards
    - smoke test: Harmony reply + one tool call through Hermes on a test profile
  - Verify: script `export.sh` output; `ollama list`
  - Depends on: T13

- [ ] T15: evaluation gate (M)
  - Acceptance:
    - candidate and base run the same written + practical exams (test Hermes profile with the candidate model)
      and the alert test set (30 Admin-confirmed analyses)
    - pass = exams passed AND alert score ≥ base + margin
    - result table in the report
  - Verify: one full gate run
  - Depends on: T14

- [ ] T16: Discord approval + switch + rollback (S)
  - Acceptance:
    - result message with buttons "ใช้ตัวใหม่" / "ไม่ใช้" (Admin only)
    - "ใช้ตัวใหม่" changes the model name in the Hermes/Core config at a quiet time (no session)
    - rollback button / CLI returns to gpt-oss:20b
  - Verify: tests of the button handler; live switch and rollback on a test window
  - Depends on: T15

- [ ] T17: docs, skills, memory (S)
  - Acceptance: Remember/README (RAG, training phase, rollback), skills noras-learning-policy + noras-rag,
    memory updated
  - Depends on: each phase as it lands
