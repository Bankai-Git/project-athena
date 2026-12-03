# NORAS Python → Rust port (user decision 2026-11-29: "ย้ายจาก Python ทั้งหมด ไป Rust", all at once)

The live system keeps running the Python code until everything below is ported and checked;
the switch happens once, at the end.

## Build
- `./cargo.sh <args>` runs cargo in `noras-rs-builder:1.91` (rust 1.91 + musl). Registry and
  target dir are Docker volumes (`noras-rs-cargo`, `noras-rs-target`), never in Dropbox.
- `./build.sh -p <crate>` builds static musl binaries into `dist/` (Dockerfiles copy from there).
- Release build is fully optimised (2026-11-30): fat LTO, codegen-units 1, `target-cpu=x86-64-v3`
  (`./.cargo/config.toml`: this host has AVX2; delete that file before running on an older CPU),
  and mimalloc as allocator in the servers (core, hermes-tools, n8n-inventory; musl malloc is slow
  under tokio). Measured on Core: `/skills` 8.6→4.8 ms, analyses list 24→13.6 ms (16 parallel).

## Crates
| crate | replaces | status |
|---|---|---|
| noras-common | shared redact / py-json / iso time / difflib | done |
| memory-guard | server-ubuntu-1/hermes/hooks/memory_guard.py | done; parity 33/33 decisions, 24/24 evidence, link checks |
| hermes-tools | server-ubuntu-1/hermes-tools/server.py (+ askpass) | done; parity 32/35 (rest = live item values); exam CLI tested read-only on the switch |
| noras-core | noras-core/app (API, workers, Discord bot, migrations) | done; parity on test DBs: schema identical (348 lines), API 31/34 + DB rows identical, 8/8 exam reports identical, daily report identical (4 days), skills sync identical (only the window text fixed) |
| noras-setup | Zabbix/Oxidized/Guacamole setup scripts, set_exam_account | todo |
| n8n tools | n8n/inventory/server.py, n8n/workflows/*.py | todo |

## Decisions
- memory-guard: same stdin/stdout protocol; hook command becomes `/opt/noras-hooks/memory-guard`.
  Diagnostics: `--evidence <url> [focus]`, `--link <url>`. HTTP needs `Accept-Encoding: identity`
  and `Connection: close` or Akamai (cisco.com) answers 403.
- hermes-tools: still uses psql (service file) for the caches and OpenSSH for the exam; askpass
  is the binary itself (`NORAS_ASKPASS=1`). Healthcheck: `hermes-tools --health`.
  Image `noras/hermes-tools:rust` (debian:13-slim + postgresql-client + openssh-client).
- noras-core: blocking style like the Python (SQLAlchemy sync in threads): `postgres` + r2d2 pool,
  `ureq` HTTP, workers on std threads, axum handlers via spawn_blocking; Discord bot with serenity.
  Subcommands: `serve` (default), `discord-bot`, `migrate`. Alembic history kept: `migrate` reads
  `alembic_version` and applies the remaining revisions as SQL.

## Lessons
- Take expected test values from the Python code (docker exec core python -c ...), never guess.
- Migrations = Alembic offline SQL per revision (crates/noras-core/migrations), applied by `noras-core migrate`; alembic_version kept.

## Parity harness (test DBs, never the live one)
- postgres `noras-rs-testdb` (network `noras-rs-test`), DBs `noras` (Rust) and `noras_py` (Python), created by `noras-core migrate`
  plus schemas learning/noras_zabbix; real data copied with pg_dump --data-only.
- `core-py-test` (image noras-server-ubuntu-2-core) and `core-rs-test` (dist/noras-core) side by side.
- `noras-core diag skills|daily-report|exam-reports` computes without sending.

## Switch plan (not done yet; the 2026-11-30 00:00 session runs on Python as promised)
1. images: noras-core (core + discord-bot), hermes-tools; memory-guard binary into server-ubuntu-1/hermes/hooks/.
2. compose: core `noras-core migrate && noras-core serve`, discord-bot `noras-core discord-bot`, hermes-tools new image,
   Hermes config.yaml hook command `/opt/noras-hooks/memory-guard`.
3. verify live, then archive the Python files and update Remember/README.md.

## Status 2026-11-29 ~22:00
- noras-setup: all Zabbix/Oxidized/Guacamole/exam-account scripts ported (16 subcommands), 4 tests pass;
  SNMPv3 client verified against RFC 3414 key vector only (not yet against a live agent).
- Todo: test snmp.rs against a net-snmp container; n8n/inventory/server.py and n8n/workflows/*.py;
  images + compose switch (after the night session, with the user's go-ahead); archive Python;
  update Remember/README.md. Test containers still running: noras-rs-testdb, core-py-test,
  core-rs-test, hermes-tools-rs-test (remove with docker rm -f).

## Switched 2026-11-30 ~04:25 (after the night session had finished)
- core + discord-bot (noras/core:rust), hermes-tools (noras/hermes-tools:rust), n8n-inventory
  (noras/n8n-inventory:rust), Hermes hook -> /opt/noras-hooks/memory-guard. Checked live: /health,
  /skills, /cli redirect, analyses list, skill board pushed to Zabbix, Discord bot connected and
  slash commands synced, a real Hermes run blocked by the Rust guard, n8n page 30/30 OK.
- Old compose files and the Hermes config: work/python-archive/compose-before-rust/ (rollback:
  copy them back, restore the archived Python files, `docker compose up -d --build`).
- Python code moved to work/python-archive/ (same paths).
