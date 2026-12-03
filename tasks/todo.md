# Todo: Hermes least privilege

Spec `spec/SPEC-hermes-least-privilege.md` · Plan `tasks/plan.md`

- [x] Task 1: Baseline + rollback
  - Acceptance: "before" outputs saved in `work/hermes-priv-baseline/` (tools, guard, check_cache, skill examples, roles dump, `\dp`); `noras-database/roles/hermes-least-privilege.rollback.sql` (+ netbox) exists and passes a `BEGIN … ROLLBACK` dry run
  - Verify: files present; dry run exits 0
  - Files: work/hermes-priv-baseline/*, noras-database/roles/*.rollback.sql

- [x] Task 2: Replication role `hermes_replicator` (ask first: restarts the two caches)
  - Acceptance: role on both primaries; pg_hba line added + reloaded; standby entrypoint/compose use `REPLICATION_USER`/`REPLICATION_PASSWORD` from `server-ubuntu-1/.env`; both caches stream as `hermes_replicator`
  - Verify: `pg_stat_replication` (usename, state=streaming, lag < 5 s) on both primaries; old `check_cache.sh` OK
  - Files: server-ubuntu-1/hermes-cache/standby-entrypoint.sh, server-ubuntu-1/compose.yaml, server-ubuntu-1/.env, pg_hba.conf ×2

- [x] Task 3: Computed grants (while still superuser)
  - Acceptance: `noras-database/roles/hermes-least-privilege.sql` and `.netbox.sql` grant USAGE + SELECT (table or column level by the secret pattern), deny tables get nothing, guacamole revoked, default privileges for noras_core/postgres; second run changes nothing
  - Verify: run twice; `\dp` diff reviewed; list of column-limited and denied tables printed and checked by hand
  - Files: noras-database/roles/hermes-least-privilege.sql, …netbox.sql

- [x] Task 4: Rewrite `check_cache.sh`
  - Acceptance: compares only tables `hermes` may read (column-granted ones by a granted column), no `pg_stat_replication` details needed
  - Verify: prints OK for noras and netbox (before and after task 5)
  - Files: server-ubuntu-1/hermes/skills/noras-data/scripts/check_cache.sh

- [x] Task 5: Drop SUPERUSER/REPLICATION from `hermes`
  - Acceptance: spec success criteria 1–6 pass; tool outputs equal baseline
  - Verify: denied/allowed test script (`work/hermes-priv-baseline/check.sh`) as hermes on noras, noras_cache, netbox, netbox_cache; tools diff; guard sample; streaming check
  - Files: pg_hba.conf ×2 (remove old replication line); SQL run only

- [x] Task 6: Docs and memory
  - Acceptance: skill `noras-data`, `make-pg-service.sh` comment, Remember, memory `hermes-full-access-cache` say "read operational data, no secrets, no writes"; spec Status: implemented
  - Verify: grep for "SUPERUSER" / "full access" in those files shows only historical notes
  - Files: server-ubuntu-1/hermes/skills/noras-data/SKILL.md, server-ubuntu-1/hermes/make-pg-service.sh, Remember/README.md, memory

- [ ] Task 7: Learning-night check (morning after)
  - Acceptance: no `permission denied` in Hermes tool results / Core learning log for 01:00–05:00; session completed
  - Verify: Core logs + learning tables
  - Files: none
