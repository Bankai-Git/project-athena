# N.O.R.A.S. security audit (2026-11-25)

The user asked for a security review and fixes against widely recognized standards, with
**database security first**. The checks below follow:

- ISO/IEC 27001:2022 Annex A: A.5.15 access control, A.8.2 privileged access, A.8.5
  authentication, A.8.12 data leakage prevention, A.8.15 logging, A.8.24 cryptography,
  A.8.13 backup.
- CIS Benchmarks for PostgreSQL and Docker.
- NIST SP 800-53 (AC-6 least privilege, AU-2/AU-12 audit, IA-5 authenticators, SC-8
  transmission confidentiality).
- OWASP Top 10 for LLM Applications 2025: LLM01 prompt injection, LLM02 sensitive
  information disclosure, LLM06 excessive agency.

Findings that contradict an earlier explicit user decision are **not** changed until the
user decides (see "Needs a decision").

## Fixed in this audit

| # | Finding | Standard | Fix |
|---|---|---|---|
| F1 | Every role could CONNECT and create TEMP objects in `noras`, `postgres` and `netbox` (implicit `PUBLIC` grant) | CIS PG, ISO A.5.15, NIST AC-6 | `REVOKE CONNECT, TEMPORARY … FROM PUBLIC`. Each role now has an explicit CONNECT: noras_core, zabbix, grafana_reader, zbx_monitor and hermes on `noras`; netbox, zbx_monitor and hermes on `netbox` |
| F2 | No database audit trail (connections, DDL) | ISO A.8.15, NIST AU-2/AU-12, CIS PG logging | `log_connections`, `log_disconnections`, `log_statement='ddl'`, `log_lock_waits` and a prefix with user@db and client address, on both PostgreSQL servers (`ALTER SYSTEM`, kept in the data volume) |
| F3 | NetBox env files (DB and Redis passwords) were mode 644 | ISO A.5.17, CIS | Changed to 600. Backups in `work/backups` holding secrets or DB data are also 600 |
| F4 | Analysis text posted to Zabbix, and therefore to the admin channel (LINE, then Teams, now Discord; an external service), was not redacted | ISO A.8.12, OWASP LLM02 | `format_problem_message` redacts credentials before posting |
| F5 | Secrets could leave in web searches made by the AI agent | ISO A.8.12, OWASP LLM02 | `memory-guard` blocks web requests that contain IP/MAC addresses, internal host names or secrets |
| F6 | The AI agent could store poisoned or test knowledge | OWASP LLM01/LLM04/LLM06 | Learning policy and `memory-guard`: network knowledge only, ≥2 trusted sources, no instructions, no test data. Built-in skills are read-only |
| F7 | Data to the external AI (Typhoon) | ISO A.8.12, A.8.24, OWASP LLM02 | Already in place: HTTPS enforced, field allow-list, redaction and IP/MAC masking, no raw data, no direct DB access. Verified by recording a live request |

Each fix was verified:
- Core `/health` returned ok.
- NetBox, Grafana and Zabbix web returned 200.
- Hermes cache replication is still `streaming`.
- hermes-tools still reads the cache.
- No authentication errors appeared in the PostgreSQL logs.

## Already compliant

- All passwords are stored as SCRAM-SHA-256. Remote access requires `scram-sha-256` in
  `pg_hba`.
- Every web UI and API is bound to `127.0.0.1` (Core, Zabbix, Grafana, NetBox, Adminer,
  Prometheus, Loki, Hermes, Ollama). Databases publish no port except
  `noras-postgres` on `127.0.0.1:54329`.
- No N.O.R.A.S. container is privileged or mounts the Docker socket.
- Redis requires a password.
- Grafana requires login.
- The Zabbix DB role owns only schema `zabbix`. Core and Grafana read Zabbix data through
  secret-free views. `grafana_reader` is read-only.
- The Hermes caches are hot standbys, so they cannot be written. hermes-tools sets every
  session read-only.
- All project `.env` files are mode 600.

## Needs a decision (conflicts with earlier choices, or outside the project)

| # | Risk | Severity | Standard | Recommendation |
|---|---|---|---|---|
| D1 | Database passwords are **5 characters**: `postgres` superuser, `noras_core`, NetBox DB and both Redis. `zbx_monitor` is 6. | **Critical** | ISO A.5.17, NIST IA-5, CIS | Rotate to ≥ 24 random characters. These are service passwords, so nobody types them. |
| D2 | Zabbix `Admin` still uses the **default password `zabbix`** (verified by login). Grafana admin password has 5 characters. | **Critical** | ISO A.5.17, CIS, OWASP A07 | The user sets new passwords themselves (≥ 14 characters), then updates scripts that use `ZABBIX_API_PASSWORD`. |
| D3 | `hermes` is **SUPERUSER + REPLICATION** on both databases (user decision 2026-11-25: full access). An AI agent with an unsandboxed terminal and superuser access is the largest blast radius in the system. | **High** | ISO A.8.2, NIST AC-6, OWASP LLM06 | Split the role: `hermes_replication` (REPLICATION only, for the caches) and `hermes` (non-superuser: read on all data, write only to what Hermes must write). |
| D4 | `zbx_monitor` is **SUPERUSER** on both databases (user decision 2026-11-24). | **High** | NIST AC-6, CIS | Use the built-in `pg_monitor` role, which is what the Zabbix PostgreSQL template needs. |
| D5 | The NetBox application role `netbox` is SUPERUSER (netbox-docker default). | Medium | NIST AC-6 | Make it NOSUPERUSER as the owner of database `netbox`. |
| D6 | **The project lives in a Dropbox-synced folder.** The `.env` secrets, `~/.hermes` excluded, and `work/backups/zabbix-db-before-merge-2026-11-24.dump` (Zabbix data) are copied to Dropbox's cloud. | **High** | ISO A.8.12, A.5.23 | Move secrets and DB dumps outside Dropbox, for example to `~/noras-secrets` with symlinks or Docker secrets, or exclude them with Dropbox selective sync. Delete the dump if it is no longer needed. |
| D7 | ~~Portainer published 0.0.0.0:9443 with the Docker socket~~ **Resolved 2026-11-25:** the user had Portainer removed (container and image, on both engines), because the Docker Desktop dashboard is used instead. Volume `portainer_data` was deleted at the user's request. | — | CIS Docker 5.31 | Done |
| D8 | Host SSH (22) and RDP (3389/3390) listen on all interfaces. | Medium | CIS | Restrict with a firewall (ufw) to the LAN or Tailscale only. This is host scope. |
| D9 | No TLS inside the Docker networks (`ssl=off` on PostgreSQL, including replication to the caches). | Medium | ISO A.8.24, NIST SC-8 | Enable PostgreSQL TLS with a local CA. Traffic stays on one host today, so the risk is lower. |
| D10 | `pg_hba` keeps `trust` for local socket and container loopback (docker-library default). | Low | CIS PG 3.1 | Change to `scram-sha-256`/`peer`. Only processes inside the DB container can use these paths today. |
| D11 | No backup or restore procedure for the PostgreSQL data volumes. | **High** (availability) | ISO A.8.13 | Nightly `pg_dump` (encrypted) to a location outside Dropbox, with a tested restore. |
| D12 | Hermes runs as root with an unsandboxed `local` terminal backend. | Medium | OWASP LLM06 | Use a Docker or sandbox backend for the agent terminal, or drop root. |
