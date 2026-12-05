# Implementation Plan: RAG + QLoRA for Hermes (gpt-oss:20b)

Source: user decisions 2026-12-05 (grill Q1–Q15, memory `rag-qlora-decisions`), after the VLAN make-up
(work/vlan-run-20261205/). Tasks: `tasks/todo-rag-qlora.md`. This plan sits next to the open plans
`plan.md` and `plan-hermes-sandbox.md` (each has only its morning-after check left) and does not touch them.

## Overview

1. **RAG first.** A vector index of what Hermes may rely on, for learning and alert analysis. Exams search notes only.
2. **Training data next.** The learning system collects training examples every session, from three sources.
3. **QLoRA last.** It runs on this host (CPU) as the last phase of the learning session. The resulting model
   replaces gpt-oss:20b only after it passes the same exams, beats the base model on an alert test set, and the
   Admin approves it on Discord.

## Facts this plan rests on (checked 2026-12-05)

| Fact | Source / how checked |
|---|---|
| Host: no GPU (Matrox VGA), 40 cores, 123 GB RAM (≈58 GB available), 82 GB free disk | `nproc`, `free`, `lspci`, `df` |
| noras DB = `postgres:17-alpine` (musl); pgvector not installed; the two caches are physical standbys on the same image | `docker inspect`, `pg_available_extensions`, server-ubuntu-1/compose.yaml |
| Ollama 0.40.17 serves gpt-oss:20b (13 GB) on CPU; it also has qwen3.5:9b, deepseek-r1:32b, typhoon-ocr | `ollama list` |
| `analysis_traces` exists (16 rows: tool/answer model, messages jsonb); learning has 32 notes, 11 skills | psql |
| QLoRA gpt-oss-20b needs ≈14 GB (GPU figure, Unsloth); bitsandbytes ≥0.50 has a CPU backend with 4-bit QLoRA on x86-64 AVX2 (no 8-bit optimizers on CPU); **no published CPU speed** | docs.unsloth.ai, pypi bitsandbytes, HF Transformers docs |
| MoE: freeze the router; merging back to MXFP4 is reported broken → merge in BF16, convert to GGUF with llama.cpp | Unsloth docs, practitioner guide |
| Ollama imports GGUF (`FROM` / `ADAPTER`), does not quantize on import; gpt-oss adapter support and the Harmony template after conversion are **not confirmed** | docs.ollama.com/import, community threads |
| Thai-capable embeddings on Ollama: bge-m3 (567M, 8k ctx), qwen3-embedding 0.6B/4B/8B; no Thai head-to-head benchmark | ollama.com, Qwen3 Embedding paper |

## Architecture decisions

- **pgvector in the noras DB, built on the current alpine image.** We build our own `noras/postgres:17-alpine-pgvector`
  (compile pgvector) and do not switch to the Debian `pgvector/pgvector` image. A change from musl to glibc changes
  collations, and every text index would need a rebuild. The two cache standbys get the same image, because WAL
  replay of `CREATE EXTENSION vector` needs the library on the standby.
- **Embeddings run in the existing Ollama, on CPU.** The model is chosen by a spike on our own Thai and English
  data (bge-m3 vs qwen3-embedding:0.6b). Embedding calls wait for `ALERT_GATE` like learning runs do.
- **RAG helps find pages; it does not count as reading them.** A search returns the URL, title, chunk and line
  numbers. A note may cite a web page only if Hermes opened it in the session (`web_extract`, or `read_file` of
  the cache). Guard rules do not change. This keeps the two-site rule and the value check intact. During exams the
  search covers this session's notes only.
- **Retrieval is a read-only endpoint in hermes-tools** (`/rag/search`), which reads the cache replica. Hermes
  calls it from the sandbox like its other tools. For alert prompts Core calls the primary directly.
- **One learning state machine.** Training is a phase after `closed_at` (Q13/Q14). The same Core loop starts,
  pauses and resumes it, and the same nightly report and Discord channel show it.
- **Trainer = a separate container** `noras-trainer`: Python, torch CPU, transformers, peft, trl, bitsandbytes
  and llama.cpp tools. It has no internet; weights and data are mounted. Core controls it through a small HTTP
  control API (start / pause / resume / status). Pausing saves a checkpoint and stops cleanly; it is never killed.
  Full CPU (Q14, user decision).
- **Examples are stored in Harmony chat format** with their tool calls. Each example records its source, the
  redaction it went through, the checks it passed and its licence.
- **Candidate model = Ollama model `gpt-oss-noras`.** Switching and rollback change only the model name in the
  Hermes/Core config. gpt-oss:20b stays installed.

## Dependency graph

```
T1 pgvector spike ─┐
T2 embedding spike ┴─ Checkpoint A ─ T3 schema ─ T4 indexer ─ T5 /rag/search + skill ─ T6 alerts use RAG ─ Checkpoint B
T7 examples schema ─ T8 passed-run collector ─ T9 corrector ─ T10 internet Q&A ───────────────┐
T11 trainer image + base weights ─ T12 spike training (20 ex.) ─ Checkpoint C ─ T13 training phase in the session
T14 export to GGUF/Ollama ─ T15 evaluation gate ─ T16 Discord approval + switch ─ T17 docs
```
Phases 2 and 3 can start after Checkpoint A (they do not need RAG). Migrations run strictly in order.

## Task list (details in tasks/todo-rag-qlora.md)

### Phase 0 — spikes
- [ ] T1 pgvector on the alpine image + the standbys (S)
- [ ] T2 embedding model spike (S)

### Checkpoint A — the user picks the embedding model and approves the DB image change (restart of noras-postgres and the caches)

### Phase 1 — RAG
- [ ] T3 migration: `rag` schema (M)
- [ ] T4 indexer in Core (M)
- [ ] T5 `/rag/search` in hermes-tools + skill + prompt lines (M)
- [ ] T6 alert analysis uses RAG (S)

### Checkpoint B — one learning night + alerts with RAG; numbers to the user

### Phase 2 — training data (part of learning)
- [ ] T7 migration: `training` schema (S)
- [ ] T8 collector: passed runs → examples (M)
- [ ] T9 corrector: failed runs → corrected examples (M)
- [ ] T10 internet Q&A from tier A/B pages (M)

### Phase 3 — QLoRA
- [ ] T11 trainer image + base weights (M)
- [ ] T12 spike training, 20 examples (S)

### Checkpoint C — speed/RAM/Ollama numbers to the user; go / no-go (Q9: > 7 days per epoch → options, no automatic switch)

- [ ] T13 training phase in the learning session (M)
- [ ] T14 export: merge → GGUF → `gpt-oss-noras` (S)
- [ ] T15 evaluation gate (M)
- [ ] T16 Discord approval + switch + rollback (S)
- [ ] T17 docs, skills, memory (S)

## Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| CPU training is far too slow (no published numbers) | High | T12 measures first; Checkpoint C; Q9 options (smaller model for a narrow task, less data, GPU) |
| Full-CPU training slows alert analysis | High | `ALERT_GATE` pauses training before the analysis starts; T13 measures the pause latency (goal ≤ 30 s) |
| RAM: Ollama (≈24 GB loaded) + trainer (4-bit base ≈ 12 GB + activations) | Med | T12 measures; Ollama unloads its model while training runs and reloads it on an alert |
| Disk: base weights ≈13 GB + BF16 merge ≈40 GB + GGUF ≈13 GB + checkpoints, only 82 GB free | High | Delete the BF16 merge after the GGUF is made; keep at most 2 checkpoints; check free space before each step |
| pgvector image change breaks the DB or the standbys | High | T1 tests on throw-away copies first; backup + rollback image tag; restart during the day with no session running |
| MXFP4 merge / Harmony template broken after conversion | Med | Merge in BF16; T14 smoke-tests Harmony + tool calls before any evaluation |
| Internal data inside the weights | Med | The weights never leave the host; corrections sent to Typhoon/Gemini are redacted like every auditor call |
| Training teaches wrong behaviour (bad examples) | Med | Every example passes the guard rules; evaluation gate; the Admin approves; the base model stays |
| Licences of internet data | Low | Trusted-list pages → Q&A for internal use; public datasets only with a permissive licence recorded per example |

## Approvals needed during the work (asked at each step, not now)
- Downloads: pgvector source (T1), the embedding models (T2), python/torch packages and base weights
  `openai/gpt-oss-20b` ≈13 GB (T11), llama.cpp (T11).
- Restart of noras-postgres and the caches (after Checkpoint A).
- No core/hermes/ollama restart while a learning or exam session runs (rule check-learning-before-restart).

## Open questions
- How many alert examples the alert test set (Q11) needs, and who writes the expected answers.
  Proposal: 30 Admin-confirmed analyses.
- Whether `qwen3.5:9b` (already installed) is the fallback base model for Q9's "smaller model".
