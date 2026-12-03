# Implementation Plan: Hermes tools in a separate sandbox

Source: code review + live test of 2026-12-02 (Remember/README.md, "Live test of the review fixes");
user request "เตรียมแผนย้ายไป sandbox แยก". No spec yet; this plan is for the user's approval.
Tasks: `tasks/todo-hermes-sandbox.md` (separate from `tasks/plan.md` / `todo.md`, the open
"Hermes least privilege" plan, which is left untouched).

## Overview

Today Hermes' terminal, file tools and `execute_code` run with `terminal.backend: "local"`, i.e. as
the same user (`hermes`) in the same container as the Hermes gateway. Whatever Hermes may write,
the model's commands may write: `/opt/data` = `~/.hermes` (config.yaml, .env, state.db, skills,
memories, the guard's logs). memory-guard blocks known commands by text, but Python that builds a
path from pieces (`'sk'+'ills'`) still gets through, and `curl` in the terminal reaches the
internet (the guard's outbound and "no internet in exams" checks cover `web_*` tools only; all
five networks Hermes is on are `internal=false`).

Goal: run those tools on a separate, locked-down container that cannot see `/opt/data` and cannot
reach the internet, so these holes close by missing access, not by pattern matching.

## Facts this plan rests on (checked 2026-12-02 in Hermes v0.23.1)

- Backends: local, ssh, docker, singularity, modal, daytona (`~/.hermes/config.yaml` terminal section).
- Terminal, file tools and `execute_code` share one environment
  (`/opt/hermes/tools/code_execution_tool.py:406`); with ssh, paths resolve on the remote side
  (`tools/file_tools_paths.py` `_resolve_ssh_path`).
- `execute_code` scripts call back only `web_search, web_extract, read_file, write_file,
  search_files, patch, terminal` (`SANDBOX_ALLOWED_TOOLS`) through `handle_function_call` →
  `_pre_dispatch_guards` → pre_tool_call hook, so memory-guard still sees them; `memory` and
  `skill_manage` are not callable from scripts.
- The config notes "Remote terminal backends currently run per-call" for `execute_code`
  (no persistent kernel) — to be confirmed in Task 1.
- The gateway runs as user `hermes` (not root); PID 1 is s6 as root; the guard binary is mounted
  read-only (`/opt/noras-hooks`, root-owned).
- What needs the terminal today: skill `noras-data` (`psql service=…` via
  `/etc/postgresql-common/pg_service.conf`, `bash …/noras-data/scripts/check_cache.sh`, Loki with
  `curl http://loki:3100`), NORAS learning (`read_file`/`search_files` under
  `/opt/noras/{docs,code}`), the practical exam (`curl http://hermes-tools:8650/exam/cli`).

## Architecture decisions

1. **ssh backend to a dedicated container `hermes-sandbox`**, not the docker backend. The docker
   backend would need the Docker socket inside the Hermes container, which equals root on the host.
2. **The sandbox sees only what the tools need, read-only**: `/opt/noras/docs`, `/opt/noras/code`,
   the `noras-data` skill directory, `pg_service.conf` (read-only `hermes` DB role). A scratch
   `/workspace` volume is the only writable place. No `/opt/data`, no `.env`, no Docker socket.
3. **No internet**: the sandbox is only on a new `internal: true` network `hermes_sandbox`, which the
   services it must reach also join (hermes gateway for ssh, hermes-cache-noras, hermes-cache-netbox,
   hermes-tools, Loki; the primaries depend on open question 1).
4. **Hardening**: unprivileged user `sandbox` (uid differs from `hermes`), `cap_drop: [ALL]`,
   `no-new-privileges`, read-only root filesystem with tmpfs `/tmp`, CPU/memory limits (the host
   CPU is shared with Ollama), no host ports.
5. **ssh key**: ed25519 key pair made by `noras-setup` (Rust, like the other setup commands); the
   private key lives in the Hermes container only (the sandbox never sees it), the sandbox has the
   public key read-only; the host key is pinned in Hermes' known_hosts.
6. **memory-guard stays** as a second layer (it still runs in the gateway for every tool call).
7. **Rollback** at every step: `terminal.backend: "local"` (config backup) + Hermes restart.

## Task list

### Phase 1: Prove it works (fail fast, nothing live changes)
- [ ] Task 1: Spike — ssh backend in a throw-away Hermes home against a test sandbox
- [ ] Task 2: Sandbox image and compose service (internal network, hardening, read-only mounts)
- [ ] Task 3: `noras-setup sandbox-keys` (key pair, authorized_keys, known_hosts)

### Checkpoint A (review with the user)
- [ ] Spike report: every needed tool works over ssh, the hook fires, `execute_code` behaviour known
- [ ] Sandbox: no `/opt/data`, no internet, caches/hermes-tools/Loki reachable
- [ ] User approves switching the live Hermes

### Phase 2: Switch live Hermes (daytime, no learning session running)
- [ ] Task 4: Switch `terminal.backend` to ssh + restart; live runs (doc read, noras-data, guard)
- [ ] Task 5: Practical-exam path from the sandbox (hermes-tools CLI) and learning prompts/paths

### Checkpoint B
- [ ] One real make-up or night session completes notes → exams → practical → skills
- [ ] Bypass probe repeated through real Hermes runs: no write to `/opt/data`, no internet from terminal

### Phase 3: Clean-up
- [ ] Task 6: Guard and docs follow-up (Remember, skills, memory; guard rules kept as second layer)
- [ ] Task 7: Morning-after check of the first night on the sandbox

## Risks and mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| `execute_code` over ssh behaves differently (per-call, RPC back to the gateway) | High: exams/learning use it rarely, but the spike must show it works or is safely disabled | Task 1 tests it first; if it fails, disable `execute_code` for Hermes (terminal stays) |
| A learning step needs something the sandbox cannot see | Medium: a night without notes | Tasks 1/4 replay real learning prompts; rollback is one config line |
| ssh adds latency per command | Low: commands are few next to 1–3 min LLM steps | Measure in Task 1 |
| Primaries on non-internal networks give the sandbox internet if attached | High | Open question 1; default: caches only |
| Sandbox CPU use competes with Ollama | Medium | CPU/memory limits in compose |
| Restarting Hermes during a session | Medium | Only daytime, check `hermes_runs` / outbox first (Remember rule) |

## Decisions (user, 2026-12-02: "1.ใช้แค่ Cache 2.ล้างทุกครั้งที่ restart 3.sandbox ไม่ต้องออก internet
4.ทำตามลำดับงาน")
1. Caches only: the sandbox never reaches the primaries; on a cache mismatch Hermes tells the admin.
2. `/workspace` is wiped at every restart (tmpfs, not a volume).
3. No internet from the sandbox at all.
4. Tasks in the order below, stopping at both checkpoints for the user.

## Open questions (answered above)

1. **Primaries**: skill `noras-data` says "read the primary when the cache check fails". Attaching
   the sandbox to `noras_database`/`netbox` networks reopens the internet. Options: (a) caches only,
   on a mismatch Hermes tells the admin (recommended); (b) join the primaries to `hermes_sandbox` too.
2. **Workspace**: keep `/workspace` between runs (persistent volume) or wipe it each restart?
3. **Sandbox internet for anything else?** Recommended: none (web stays in the guarded `web_*` tools).
