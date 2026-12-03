# Plan: Hermes least privilege

Spec: `spec/SPEC-hermes-least-privilege.md` (approved 2026-12-01).

## What the survey found (drives the plan)

- `hermes` is used by: Hermes' psql, hermes-tools, memory-guard (all via the shared
  `pg_service.conf`), **and** both cache standbys for streaming replication and
  pg_basebackup (`server-ubuntu-1/hermes-cache/standby-entrypoint.sh`, password
  `HERMES_DB_PASSWORD` in `server-ubuntu-1/.env`). pg_hba on both primaries:
  `host replication hermes samenet scram-sha-256`.
- A REPLICATION role can copy the whole database (pg_basebackup), secrets included. So the new
  `hermes_replicator` password must exist **only** in `server-ubuntu-1/.env` (the cache
  containers). It must never be in `pg_service.conf` or anywhere the `hermes`/`hermes-tools`
  containers can read. Hermes' own password does not change.
- Reads Hermes-side code really does: `noras_zabbix.{hosts,interfaces,items,item_latest,
  problems_open,trigger_events}`, `zabbix.acknowledges` + `zabbix.users(userid, username)`,
  `public.learning_makeup_windows`, NetBox `dcim_*` and `ipam_ipaddress`. Hermes' free-form psql
  reads anything in public/learning/zabbix.
- Secret columns found by name (pass|psk|secret|token|private|cert|…): Zabbix 26 tables (e.g.
  `users.passwd`, `hosts.tls_psk`, `interface_snmp.*passphrase`, `items.password`,
  `media_type_oauth.*token`, `sessions`, `token`); plus `globalmacro.value` / `hostmacro.value`
  (names don't say "secret"). NetBox: `users_user.password`, `users_token.*`, `django_session`,
  `social_auth_*`, `extras_webhook.secret`, `wireless_*.auth_psk`.
- Owners: public/learning = `noras_core`; zabbix = `zabbix`; noras_zabbix views = `postgres`;
  guacamole = `guacamole`. `hermes` owns no objects and is a member of no role.

## Approach

**Grants are computed, not hand-listed.** A re-runnable SQL file revokes everything from `hermes`.
For every table in the readable schemas it then grants: a table-level SELECT when no column
matches the secret pattern, a column-level SELECT on the other columns when some do, and nothing
for the deny tables (`globalmacro`, `hostmacro`, `media_type_param`, `sessions`, `token`,
`mfa_totp_secret`, `connector`, `media_type_oauth`, …). After a Zabbix/NetBox upgrade the file is
run again. New secret columns that match the pattern stay hidden. A new table without such names
becomes readable, as the spec intends.

**Order matters.** Replication moves to the new role first, while `hermes` is still SUPERUSER.
The grants come next, while `hermes` can still do everything. The rights are dropped last.
At no step does a cache or a Hermes tool lose access it still needs.

## Phases and checkpoints

1. **Baseline (read-only).** Capture "before" outputs: each hermes-tools data tool, memory-guard
   sample decisions, `check_cache.sh`, the skill examples, `pg_dumpall --roles-only`, and `\dp` of
   the schemas. Write the rollback SQL and dry-run it (inside `BEGIN … ROLLBACK`).
   *Checkpoint:* baseline files exist; rollback parses.
2. **Replication role.** Create `hermes_replicator` (LOGIN REPLICATION) on both primaries with a new
   password in `server-ubuntu-1/.env` only. Add pg_hba `host replication hermes_replicator samenet
   scram-sha-256` and reload. Change `standby-entrypoint.sh` (user from env `REPLICATION_USER`)
   and compose (pass `REPLICATION_USER`/`REPLICATION_PASSWORD`), then restart the two cache
   standbys (**ask first**, outside 01:00–05:00, no Hermes run active).
   *Checkpoint:* `pg_stat_replication` on both primaries shows `hermes_replicator` streaming,
   lag < 5 s; `check_cache.sh` (old version, still SUPERUSER) OK.
3. **Grants (still superuser, so nothing breaks yet).** Run `hermes-least-privilege.sql` on
   `noras` and `.netbox.sql` on `netbox`. They grant USAGE + computed SELECT and add default
   privileges for `noras_core` (public, learning) and `postgres` (noras_zabbix). They revoke
   everything on `guacamole`.
   *Checkpoint:* the SQL is re-runnable (second run = no change); `\dp` diff looks right.
4. **`check_cache.sh` rewrite.** It compares only tables `hermes` can SELECT (`has_table_privilege`),
   counts column-granted tables with `count(<granted column>)`, and gets replication state from
   LSN functions only. Test it while still superuser.
   *Checkpoint:* prints OK for noras and netbox.
5. **Drop the rights.** `ALTER ROLE hermes NOSUPERUSER NOCREATEROLE NOCREATEDB NOREPLICATION` on
   both primaries. Remove the `host replication hermes` pg_hba line and reload.
   *Checkpoint:* success criteria 1–5 of the spec (denied list, allowed list, tools equal to
   baseline, cache OK, streaming). On failure, run rollback at once.
6. **Docs.** Skill `noras-data` (no "SUPERUSER/full access", no "write to primaries"),
   `make-pg-service.sh` comment, Remember (new rule), memory `hermes-full-access-cache`, spec
   status → implemented.
7. **Next learning night.** Spec criterion 7 (no `permission denied` 01:00–05:00), checked the
   morning after.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| A cache stops streaming after the role switch | Phase 2 runs while the old role still works; slots are unchanged, so a restart resumes from the slot; rollback = old env + restart |
| Hermes needs a table that ends up denied | Baseline vs after diff of every tool; denied tables are only secret-holding ones; add a column grant if needed |
| Breaking a learning session | Run only when `hermes_runs` is empty and outside 01:00–05:00; no Hermes restart is needed (psql connects per call) |
| Zabbix upgrade adds tables | Re-run the SQL after upgrades (noted in Remember next to other "run again after upgrade" items) |
| Secret column with an unusual name | Pattern + explicit deny list; criterion 2 checks the known ones; reviewed once by hand in phase 3 |

## Parallel / sequential

All sequential: each phase depends on the previous one being green. Phases 1 and 4 (writing
code) can be prepared ahead, but they run in order.
