# Spec Delta: Hermes least privilege (no more SUPERUSER)

Status: implemented 2026-12-01 21:10 (criteria 1–6 and 8 verified; 7 = next learning night)

## Objective

Hermes (and every tool that runs with its PostgreSQL role) must no longer be able to read
secrets that other parts of N.O.R.A.S. keep in the databases. Today the role `hermes` is
SUPERUSER, so Hermes can read, for example:

- `zabbix.globalmacro`: `{$NORAS.DISCORD.TOKEN}` (the Discord bot token: anyone holding it can
  post as the N.O.R.A.S. bot), `{$NORAS.DEVICE.TOKEN}` (Link/Unlink), `{$NORAS.UPLINK.TOKEN}`
  (opens eno52 in login mode, which breaks the "no AI touches eno52" rule).
- Other Zabbix secrets: user password hashes and API tokens, SNMPv3 passphrases, host PSKs,
  item/web-check passwords.
- schema `guacamole`: CLI users, permissions and connections (read **and write**).
- NetBox (`netbox-db`): API tokens and user password hashes (`hermes` is SUPERUSER there too).

What Hermes needs (its analysis, learning, cache check and the hermes-tools data tools) must
keep working. This narrows the 2026-11-25 decision "Hermes full access": full **read** access to
operational data stays, while secrets and admin rights go.

## Current Behavior

- Role `hermes`: SUPERUSER + REPLICATION on `noras-postgres` and on `netbox-db`.
- The same role serves four purposes, all through `/etc/postgresql-common/pg_service.conf`
  (made by `server-ubuntu-1/hermes/make-pg-service.sh`), which is shared by the `hermes` and
  `hermes-tools` containers:
  1. Hermes' own `psql` (skill `noras-data`): services `noras_cache`, `netbox_cache` (read),
     `noras`, `netbox` (the skill allows writes to the primaries).
  2. hermes-tools' data tools: `noras_zabbix.*` views, `zabbix.users`, `zabbix.acknowledges`.
  3. memory-guard (hook in the hermes container): `noras_zabbix.hosts` through `noras_cache`.
  4. **Streaming replication** of both cache standbys (`primary_conninfo user=hermes`).
- `check_cache.sh` counts every table in every schema and reads `pg_stat_replication`.
- Table owners: `public`, `learning` = `noras_core`; `zabbix` = `zabbix`; `guacamole` =
  `guacamole`; the `noras_zabbix` views = `postgres` (so they read Zabbix with the owner's rights).

## New Behavior

1. **Replication gets its own role.** New role `hermes_replicator` (LOGIN, REPLICATION, nothing
   else) on both primaries; both standbys' `primary_conninfo` use it. `hermes` loses REPLICATION.
2. **`hermes` becomes NOSUPERUSER, NOCREATEROLE, NOCREATEDB, NOREPLICATION** on `noras-postgres` and
   `netbox-db`. As a physical copy, the standbys get the same roles and grants automatically.
3. **Read grants on `noras` (allowlist):**
   - `public`, `learning`: SELECT on all tables + default privileges for future tables made by
     `noras_core` (Core migrations).
   - `noras_zabbix`: SELECT on all views (they are the secret-free path and stay owner-rights).
   - `zabbix`: SELECT only on an **allowlist** of non-secret tables (events, problem,
     acknowledges, triggers, functions, history*, trends*, hosts_groups, hstgrp, alerts, …), and
     column-level SELECT where a table mixes data and secrets: `users (userid, username, name,
     surname)`, `hosts` without `tls_psk*` / `ipmi_password`, `items` without `password` /
     `ssl_key_password`. Never: `globalmacro`, `hostmacro`, `interface_snmp`, `token`, `sessions`,
     `config_autoreg_tls`, `userdirectory_*`, `mfa_*`, `media_type`, `connector`, `proxy`,
     `httptest*`, `dchecks`.
   - `guacamole`: no access.
4. **Writes on `noras`:** only what Open Question 1 settles. The default proposal is none:
   Hermes' results already go through Core.
5. **NetBox (`netbox-db`):** SELECT on all tables except `users_token`, `auth_user` (columns
   other than id/username), `django_session`; writes through the NetBox API only (as the skill
   already says).
6. **`check_cache.sh`:** it compares only the tables `hermes` can read, and gets the
   replication state without `pg_stat_replication` details (LSNs only). If that is not enough,
   `hermes` gets `pg_read_all_stats`. That role shows other users' query texts, so it is
   Open Question 4.
7. **Skill `noras-data` and Remember** say "read access to operational data, no secrets"
   instead of "SUPERUSER / full access"; memory `hermes-full-access-cache` is updated.
8. **The change is one SQL file per database**, re-runnable, with a matching rollback file:
   `noras-database/roles/hermes-least-privilege.sql`,
   `noras-database/roles/hermes-least-privilege.netbox.sql`, `…rollback.sql`.

## Success Criteria

All checks run as role `hermes` through the hermes container's own `psql service=…`:

1. On both primaries, `SELECT rolsuper, rolreplication FROM pg_roles WHERE rolname='hermes'`
   gives `f|f`.
2. Each of these gives `permission denied` on `noras` **and** `noras_cache`:
   `zabbix.globalmacro`, `zabbix.hostmacro`, `zabbix.interface_snmp`, `zabbix.token`,
   `SELECT passwd FROM zabbix.users`, `SELECT tls_psk FROM zabbix.hosts`,
   `SELECT password FROM zabbix.items`, any `guacamole.*` table. On `netbox`/`netbox_cache`:
   `users_token`, `auth_user.password`.
3. `ALTER ROLE hermes SUPERUSER` as `hermes` fails (it cannot give the rights back to itself).
4. Still works, with the same output as before the change (captured beforehand):
   - every hermes-tools data tool (`get_host`, `get_interfaces`, `get_host_items`,
     `get_open_problems`, `get_recent_events`, `get_netbox_device`, `skill_catalog`, `notebook`, …),
   - memory-guard: a `web_search` call whose arguments name an internal host is still blocked
     ("internal host names"), so its `noras_zabbix.hosts` read works,
   - `bash …/noras-data/scripts/check_cache.sh` prints `OK` for `noras` and `netbox`,
   - the examples in skill `noras-data` (problems_open, `\dv noras_zabbix.*`, `dcim_device`).
5. Both standbys stream as `hermes_replicator` (`pg_stat_replication` on each primary:
   `state=streaming`), with replay lag < 5 s.
6. A table created later by a Core migration in `public`/`learning` can be read by `hermes`
   without a manual grant.
7. One full Hermes learning night (01:00–05:00) after the change: no `permission denied` in
   Hermes' tool results or Core's learning log, and the session ends normally.
8. Rollback (`…rollback.sql` + the old `primary_conninfo`) restores the old state in < 5 min.
   It is written and dry-run before the change.

## Boundaries (deltas only)

- **Always:** capture before/after output of the checks above; run the change outside
  01:00–05:00 and only when no Hermes learning/exam session or `hermes_runs` row is active; back up
  `pg_roles`/grants (`pg_dumpall --roles-only` + `\dp` output) first.
- **Ask first:** restarting the two cache standbys (needed for `primary_conninfo`); any write
  grant for `hermes`; adding `pg_read_all_stats`; anything on `zbx_monitor` (also SUPERUSER).
- **Never:** print or store any password or token value while testing (check lengths or
  `permission denied`, never values); change Core's (`noras_core`), Zabbix's (`zabbix`) or
  Guacamole's roles; touch eno52.

## Out of Scope (Deferred)

- `zbx_monitor` is SUPERUSER in both databases (the Zabbix agent2 sidecar, not an AI). Same
  kind of risk, separate decision.
- Moving secrets out of the database (e.g. Zabbix's Vault, Core-held Discord token): the strongest
  fix, but bigger.
- Map script "เปิด eno52 เพื่อ login" via Core with a source-network check, instead of
  the token macro (a second layer for eno52 only).
- Rotating the Discord bot, device and uplink tokens after the change (they were readable).
  Recommended right after, but as its own step.
- A separate database for Guacamole.

## Decisions (2026-12-01, all as proposed)

1. Hermes is **read-only** on every database (no write grants).
2. Guacamole: **no access**.
3. NetBox is changed **in the same change**.
4. `check_cache.sh` is **rewritten** to need LSNs only (no `pg_read_all_stats`).
5. Token rotation: **its own step right after** this change (stays under Deferred).
6. New rule: Hermes has **full read access to operational data, no secrets, no writes**
   (replaces "Hermes full access" of 2026-11-25).

## Open Questions (answered above, kept for the record)

1. **Does Hermes need to write to the primaries at all?** The skill allows it, but Hermes' results
   reach the DB through Core. Proposal: read-only. If yes, which tables?
2. **Guacamole:** no access at all (proposed), or read-only on connection names for answers
   about "who has CLI access"?
3. **NetBox in the same change** (proposed), or `noras` first and NetBox later?
4. **`check_cache.sh` replication detail:** rewrite it to need only LSNs (proposed), or grant
   `pg_read_all_stats` (simpler, but shows other users' query texts)?
5. **Token rotation** right after the change: yes or no? (Hermes could read all three until now.)
6. This narrows the 2026-11-25 decision "Hermes full access" to "full read access to
   operational data, no secrets". Is that the intended new rule?
