# Todo: Hermes tools in a separate sandbox

Plan `tasks/plan-hermes-sandbox.md` · approved 2026-12-02 (caches only, wiped at restart, no internet)

- [x] Task 1: Spike — ssh backend in a throw-away Hermes home (S)
  - Acceptance: with a copy of the config (`HERMES_HOME=/tmp/hh`, backend ssh) against a temporary sshd
    container: `terminal`, `read_file`, `write_file`, `search_files`, `patch`, `process` and `execute_code`
    (incl. one RPC `read_file`) run on the remote side; memory-guard logs a pre_tool_call for each;
    the live Hermes config and gateway are untouched
  - Verify: one `hermes chat -q` run per tool; `/tmp/mgtest` guard log; `hooks doctor` healthy; note
    ssh latency per command
  - Files: work/hermes-sandbox-spike/* (throw-away), no project files
  - Depends on: none

- [x] Task 2: Sandbox image and compose service (M)
  - Acceptance: `noras-rs/docker/hermes-sandbox.Dockerfile` (openssh-server, bash, curl, psql client,
    python3; user `sandbox`); service `hermes-sandbox` in `server-ubuntu-1/compose.yaml` on a new
    `hermes_sandbox` network (`internal: true`) with read-only mounts (docs, code, noras-data skill,
    pg_service.conf), `/workspace` volume, cap_drop ALL, no-new-privileges, read_only root + tmpfs,
    cpu/mem limits; caches, hermes-tools, hermes and Loki join `hermes_sandbox`
  - Verify (from inside the sandbox): `ls /opt/data` fails; `curl -m5 https://www.cisco.com` fails;
    `psql service=noras_cache -c 'select 1'` works; `curl hermes-tools:8650` and `loki:3100/ready` answer;
    `touch /opt/noras/docs/x` fails; `id` is not root/hermes
  - Files: noras-rs/docker/hermes-sandbox.Dockerfile, server-ubuntu-1/compose.yaml,
    server-ubuntu-2/compose.yaml (Loki joins the network)
  - Depends on: Task 1

- [x] Task 3: `noras-setup sandbox-keys` (S)
  - Acceptance: makes an ed25519 key pair (private key 0600 in `~/.hermes/sandbox-ssh/`, never mounted
    into the sandbox), writes the sandbox's authorized_keys and Hermes' pinned known_hosts; idempotent
  - Verify: `cargo test -p noras-setup`; ssh from the hermes container to `sandbox@hermes-sandbox` works,
    a wrong host key is refused
  - Files: noras-rs/crates/noras-setup/src/sandbox.rs, src/main.rs
  - Depends on: Task 2

## Checkpoint A — review with the user before touching live Hermes (reached 2026-12-02 15:20)
  - Found in the spike (Hermes v0.23.1 source): the ssh backend always syncs ~/.hermes (skills, cache)
    into the sandbox and `sync_back()` writes changed files back on cleanup, outside the guard →
    Task 4 sets `terminal.sync_back_max_bytes: 0` (verified: "skipping extraction", host file unchanged).
  - The Hermes image sets HERMES_WRITE_SAFE_ROOT=/opt/data → Task 4 sets it to /workspace for hermes.
  - check_cache.sh needs the primaries → Task 5 replaces it with a cache-only freshness check.

- [x] Task 4: Switch live Hermes to the ssh backend (S) — done 2026-12-02 15:40
  - Result: real runs: terminal as sandbox (uid 10001) on the sandbox host, /opt/data holds only the
    read-only noras-data skill, write_file lands in /workspace, NO_INTERNET, noras_cache answers (9 hosts),
    guard still blocks (CLI, off-limits names). Rollback tested: restore
    `~/.hermes/config.yaml.bak-before-sandbox-20261202` (backend AND cwd: /workspace does not exist locally)
    + remove `HERMES_WRITE_SAFE_ROOT` from the hermes service + `compose up -d hermes`; current sandbox
    config also saved as `config.yaml.sandbox-20261202`.
  - Acceptance: config backup; `terminal: {backend: ssh, ssh_host: hermes-sandbox, ssh_user: sandbox,
    ssh_key: …, cwd: /workspace}`; Hermes restarted in daytime with no learning running; rollback tested
    once (back to local and again to ssh)
  - Verify: real runs: read `/opt/noras/docs/Remember/README.md`, a `noras-data` cache query + check_cache,
    a guard-blocked command still blocked, `ls /opt/data` from terminal fails, `curl` to the internet fails;
    `hooks doctor` healthy
  - Files: ~/.hermes/config.yaml (+ backup)
  - Depends on: Tasks 2, 3

- [x] Task 5: Learning and practical paths on the sandbox (S) — done 2026-12-02 16:00
  - Result: `check_cache.sh` rewritten cache-only (standby, replay not paused, WAL stream present,
    replay >= receive within 30 s; Zabbix replication items of the primary read from noras_cache:
    >= 1 standby, lag <= 16 MB, data <= 5 min old); old version kept in work/check_cache.with-primaries.sh.
    Tested: OK on both; FAIL with the netbox cache stopped; OK again after restart (first version
    compared receive = replay and failed after a restart — fixed). Skill noras-data 1.1.0: caches only,
    on FAIL tell the admin. Practical path: admin open → `show clock` on SW-2960S-01 from the sandbox
    via hermes-tools /exam/cli → close (wrong token refused). Real run: Hermes loaded noras-data, ran
    the script (OK) and the query (9 hosts) in the sandbox.
  - Observed: Hermes itself now denies execute_code in unattended API runs (tools/approval.py
    check_execute_code_guard: ssh is not an "isolated container" backend); Hermes used terminal instead.
    Kept (it also closes the exam "A"-guess route).
  - The full make-up run is left to tonight's 00:00 session (Checkpoint B).
  - Acceptance: practical exam reaches `hermes-tools:8650/exam/cli` from the sandbox (one `show version`
    through an admin-opened exam token); NORAS learning prompt paths unchanged and readable; prompts or the
    `noras-data` skill adjusted for open question 1
  - Verify: practical open/close by Core admin call; a short make-up (with the user's OK) reaches skill writing
  - Files: server-ubuntu-1/hermes/skills/noras-data/SKILL.md (if caches only),
    noras-rs/crates/noras-core/src/analysis/practical.rs (only if the path changes)
  - Depends on: Task 4

## Checkpoint B — one full session on the sandbox; bypass probe repeated through real Hermes runs

- [x] Task 6: Docs and guard follow-up (S) — done 2026-12-02 22:00 with the review fixes
  - Result: guard OFF_LIMITS covers sandbox-ssh/.ssh/keys/noras-secrets/Hermes endpoints/Loki writes;
    Remember updated; extra: hermes-sandbox-gate (Hermes no longer on the sandbox network)
  - Acceptance: Remember, `noras-learning-policy`, memory say tools run in `hermes-sandbox`; guard rules
    kept (second layer); guard OFF_LIMITS also covers `sandbox-ssh/`
  - Verify: `cargo test -p memory-guard`; grep docs
  - Files: Remember/README.md, server-ubuntu-1/hermes/skills/noras-learning-policy/SKILL.md,
    memory-guard/src/writes.rs, memory
  - Depends on: Task 5

- [ ] Task 7: Morning-after check (XS)
  - Acceptance: the first night on the sandbox completed; no tool errors from missing paths/network
  - Verify: Core logs, learning tables, guard blocked.jsonl
  - Files: none
  - Depends on: Task 6
