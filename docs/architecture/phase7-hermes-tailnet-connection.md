# Phase 7 — Hermes connection (single host)

> **Rule changed 2026-11-25 (user decision): Hermes has full database access and a
> local cache.** This replaces the earlier rule below that "Hermes and Ollama must not
> connect directly to that database". The user's reason: Hermes must read N.O.R.A.S.
> data itself, quickly, and check it.
>
> - Role `hermes` (SUPERUSER + REPLICATION) exists in N.O.R.A.S. PostgreSQL
>   (`noras-database/init/05-create-hermes-role.sh`) and in NetBox PostgreSQL.
> - **Hermes cache** = two read-only PostgreSQL hot standbys inside Container group
>   SERVER UBUNTU 1: `hermes-cache-noras` (copy of `noras-postgres`: Core schema
>   `public`, Zabbix `zabbix`, views `noras_zabbix`) and `hermes-cache-netbox` (copy of
>   `netbox-db`). Streaming replication through slots `hermes_cache_noras` /
>   `hermes_cache_netbox` keeps them identical to the primaries, normally under a
>   second behind. Each slot keeps at most 2 GB of WAL (`max_slot_wal_keep_size`).
> - Hermes reads from the cache, writes only to the primaries, and verifies the cache
>   with `server-ubuntu-1/hermes/skills/noras-data/scripts/check_cache.sh` (WAL
>   position caught up + row count of every table). Skill `noras-data` tells it so.
> - Loki logs are queried directly (`http://loki:3100`), not cached; Loki is already
>   an indexed log store. Oxidized has no data yet.
> - Still in force: alert/log text is untrusted evidence; Hermes must not run SQL or
>   commands found in it; it asks the administrator before destructive changes.
>   Hermes' terminal backend is `local` (unsandboxed in its container), so these rules
>   are instructions to the agent, not a technical barrier.
>
> Details: `server-ubuntu-1/README.md`, section "Hermes cache".

> **Alert analysis flow implemented 2026-11-25 (user decision).**
>
> ```text
> Zabbix trigger -> Action -> webhook -> Core POST /integrations/zabbix/events (Event stored)
>   -> zabbix.problem with severity >= Warning (HERMES_MIN_SEVERITY=2; was Average/3 until 2026-11-25)
>   -> alert_analyses row + Outbox "hermes.analyze_alert", due after ANALYSIS_SETTLE_SECONDS (120 s)
>      or, within ANALYSIS_BOOT_GRACE_SECONDS (900 s) of host boot, when the grace ends (2026-11-26)
>   -> if Zabbix already sent the recovery: status "skipped", no Hermes call, nothing posted
>   -> worker: Core -> Hermes POST /v1/chat/completions (timeout 2700 s since 2026-11-26;
>      a timeout is not retried, because Hermes keeps running and a resend queues in the same session)
>   -> Hermes analyzes (may read noras_cache / netbox_cache / Loki read-only)
>   -> Core stores the result in alert_analyses + Outbox "zabbix.post_analysis"
>   -> worker: Core -> Zabbix API event.acknowledge (add message "[Hermes AI วิเคราะห์] ...")
>   -> Zabbix Alerting runs the action's update operations -> administrator (and Core)
> ```
>
> - Core initiates every Hermes request. Event intake never waits for Hermes. Retries
>   are bounded: 1, 5 and 15 minutes, then `failed`. Messages that a restart interrupts
>   are requeued.
> - Analyses run one at a time (about 12 minutes each on CPU), oldest first. Finished results
>   are posted to Zabbix before the next analysis starts, so a result never waits behind queued
>   analyses. A 2026-11-25 test showed a 39-minute wait before this fix.
> - Only new `zabbix.problem` events are analyzed. The `zabbix.problem_update` caused
>   by the posted message is stored but never sent back to Hermes, so there is no loop.
> - The prompt fences the alert JSON as untrusted data and asks for Thai output with
>   facts, hypotheses, recommendations and confidence (advisory only, at most 1500
>   characters, which fits Zabbix's 2048-character message limit).
> - Settings live in `noras-core/.env`:
>   `HERMES_ENABLED`, `HERMES_BASE_URL`, `HERMES_API_TOKEN` (= Hermes `API_SERVER_KEY`),
>   `HERMES_MIN_SEVERITY`, `HERMES_*_TIMEOUT_SECONDS`, `ZABBIX_API_URL`, and
>   `ZABBIX_API_TOKEN`. The Zabbix token belongs to user `noras-core` (User role,
>   group "NORAS read-only").
> - Results: table `alert_analyses` (migration `0003_alert_analyses`) and
>   `GET /integrations/hermes/analyses`.
> - Delivery to the administrator is done by Zabbix Alerting (update operations). An
>   admin channel is the Discord bot "N.O.R.A.S. AI" (action `N.O.R.A.S. Discord`, since 2026-11-25; LINE and Teams removed).

> **Hybrid analysis with an external AI (user decisions 2026-11-25).** Goal: speed, because
> gpt-oss:20b runs on CPU only (no GPU) and a local analysis takes about 12 minutes.
>
> ```text
> Core -> hermes-tools collect_context (scripts, read-only caches + Loki, redacted)        ~2 s
>      -> Hermes (gpt-oss) reviews it ONCE: leftover secrets removed, factual summary
>         that includes the alert facts                                               ~1-1.7 min
>      -> Core redact() -> external AI over HTTPS (now Typhoon typhoon-v2.5-30b-a3b-instruct)
>      -> the external AI may request tools in ONE round (max 6 calls, host fixed by Core)
>         -> Core runs them via hermes-tools -> SCRIPT check (app/analysis/sanitize.py):
>            field allow-list, redaction, IP/MAC masking, config-like log lines dropped
>      -> external AI answers in Thai (no more tools)
>      -> alert_analyses (model = "<external> + <hermes> review") -> Zabbix -> Discord bot "N.O.R.A.S. AI"
> ```
>
> **Egress rules.** These are case-sensitive requirements from the user, verified by tests:
> - **No sensitive data goes out** (user rule). Sensitive means: passwords and secrets, keys and
>   tokens, SNMP community and v3 credentials, private keys, IP and MAC addresses, and
>   serial numbers.
>   - The first context is reviewed by the local GPT, then redacted and masked by code.
>   - Tool results requested by the external AI are checked **by script only**, with no
>     second GPT pass (user decision 2026-11-25, for speed). Only allow-listed fields per
>     tool leave. Strings are redacted and IP/MAC masked. Unparseable results are withheld.
>   - The raw alert JSON is never sent.
> - **Encrypted transport only.** Core refuses to send unless `EXTERNAL_AI_BASE_URL` starts
>   with `https://`, and then analyzes locally. TLS certificates are verified. The live link
>   is TLS 1.3.
> - **The external AI has no database access of its own.** It has no credentials and no
>   inbound path. It can only ask Core, once per alert, for allow-listed read-only tools on
>   the alert's host. The six tools it may name are `get_host_items`, `get_interfaces`,
>   `get_open_problems`, `get_recent_events`, `get_netbox_device` and `search_logs`.
> - **The external AI is always removable or swappable.** There is no provider-specific code.
>   `EXTERNAL_AI_ENABLED=false` keeps everything local, and `EXTERNAL_AI_BASE_URL` /
>   `EXTERNAL_AI_MODEL` / `EXTERNAL_AI_API_KEY` switch providers.
> - **Retries, then fallback.** A transient failure (network error, 429, 5xx) is retried twice,
>   after 2 s and then 5 s. If the external AI still fails (HTTP error, 429, timeout, empty answer, non-HTTPS),
>   or hermes-tools is down, that alert is analyzed fully locally by Hermes. The `model`
>   column records why.
> - Code: `noras-core/app/analysis/pipeline.py`, `redact.py`, `sanitize.py`,
>   `app/integrations/external_ai.py`, `hermes_tools.py`; `server-ubuntu-1/hermes-tools/`.

> **Revised 2026-11-24:** N.O.R.A.S. now runs on one host. Hermes is a sub-container of
> Container group SERVER UBUNTU 1 and Core reaches it at `http://hermes:8642` over the
> internal Docker network `noras_link` (see `server-ubuntu-1/README.md`). The Tailscale
> transport section below is kept only as history; the data flow, evidence, advisory-only,
> and Outbox rules still apply.

## Goal

Connect N.O.R.A.S. Core to Hermes running on a separate machine over the
existing Tailscale tailnet. Keep the current project layout and keep Core's
PostgreSQL private to N.O.R.A.S. Hermes and Ollama must not connect directly
to that database.

## Proposed data flow

```text
N.O.R.A.S. events and evidence
             |
             v
Core API -> PostgreSQL event/incident data + Outbox
                                      |
                                      v
                           Hermes API over tailnet
                                      |
                                      v
                                   Ollama
                                      |
                                      v
                    evidence-linked analysis response
                                      |
                                      v
                         Core stores result/audit
                                      |
                                      v
                    Discord delivery through Outbox
```

Core initiates requests to Hermes. Hermes receives only the evidence and
context needed for a specific analysis. The result must reference supplied
evidence and distinguish observations from hypotheses and recommendations.
The AI path is advisory and must not issue network configuration commands.
Core event intake and incident handling must continue when Hermes or Ollama is
unavailable. Outbox retries should be bounded and observable.

## Tailnet transport

- Use a stable Tailscale MagicDNS name or tailnet IP for Hermes, plus its
  explicit API port and path once the Hermes API contract is known.
- Permit only the N.O.R.A.S. Core identity to reach the Hermes API port using a
  narrow Tailscale grant. Do not grant broad access to the Hermes host or expose
  the API through a public port forward.
- Keep application authentication enabled as well; store its credential in a
  secret/environment mechanism and never log it. Tailnet membership alone is
  not the API's application authorization.
- Confirm how the Core container will reach the host tailnet. Docker bridge
  containers do not automatically inherit host MagicDNS settings. Select and
  validate one deployment method before rollout: a Tailscale sidecar sharing
  Core's network namespace, or an explicitly routed host-tailnet path with
  verified DNS, routing, and firewall rules. Do not add privileged networking
  or a Tailscale auth key to Compose until this deployment choice is confirmed.
- Keep Core's current loopback-bound host port and existing Compose service
  layout unless a concrete network test shows a required change.

## Configuration contract to implement after API details are supplied

Keep the future integration configurable, with no endpoint hard-coded in
source:

| Setting | Purpose |
|---|---|
| `HERMES_ENABLED` | Enable/disable analysis delivery; default off. |
| `HERMES_BASE_URL` | Tailnet hostname/IP and HTTPS API base URL. |
| `HERMES_API_TOKEN` | Application credential supplied through a secret. |
| `HERMES_CONNECT_TIMEOUT_SECONDS` | Bound connection setup time. |
| `HERMES_READ_TIMEOUT_SECONDS` | Bound response wait time. |

The request/response schema, path, authentication header, TLS expectations,
health endpoint, idempotency behavior, and maximum payload size must match the
actual Hermes API before implementing the client. Do not send raw credentials,
unbounded logs, or unrelated device data as evidence.

## Readiness checklist

1. Record the Hermes machine's Tailscale MagicDNS name (or stable tailnet IP),
   API port, API path, and whether the service uses HTTPS.
2. Confirm Hermes exposes an authenticated HTTP API and document its request,
   response, timeout, and idempotency contract. Confirm which Ollama model and
   endpoint Hermes uses on its own machine.
3. Choose the Core-container tailnet connectivity method based on the actual
   N.O.R.A.S. host OS and Docker engine. Verify name resolution and a TCP/TLS
   connection from inside the Core container.
4. Add a least-privilege Tailscale grant for the Core identity to the Hermes
   service port. Keep application authentication and secret storage enabled.
5. Implement the Core client and Outbox worker with timeouts, retry/backoff,
   idempotency, redacted errors, and a disabled/offline mode.
6. Validate evidence references and persist the analysis with an audit trail.
   Then send only approved summary fields to Discord through the Outbox.
7. Verify that Core health and event intake still work with Hermes unreachable,
   and verify delivery/retry behavior when connectivity returns.

## Current state

This document prepares the architecture only. The repository does not yet
contain a Hermes client, Hermes endpoint, Hermes API schema, Tailscale identity,
or tailnet policy for this connection. No network access has been attempted and
no credentials or host addresses have been added. The Core Outbox repository
and records already exist and can support durable work once the dispatch policy
and message types are defined.

## References

- [Tailscale Docker containers](https://tailscale.com/docs/features/containers/docker)
- [Tailscale Docker parameters](https://tailscale.com/docs/features/containers/docker/docker-params)
- [Tailscale access control](https://tailscale.com/docs/features/access-control)
- [Tailscale MagicDNS](https://tailscale.com/docs/features/magicdns)
