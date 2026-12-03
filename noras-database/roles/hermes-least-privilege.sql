-- Hermes least privilege, database noras (spec/SPEC-hermes-least-privilege.md, approved 2026-12-01).
-- Run as the superuser on noras-postgres:  psql -d noras -v ON_ERROR_STOP=1 -1 -f hermes-least-privilege.sql
-- Re-runnable; run it again after a Zabbix upgrade (new tables/columns).
--
-- Rule: role hermes READS operational data, never secrets, never writes.
--   public, learning (Core, owner noras_core) : SELECT on every table (+ future tables)
--   noras_zabbix (secret-free views, owner postgres): SELECT on every view (+ future views)
--   zabbix (owner zabbix): SELECT on every table, but
--       * tables that hold secrets as a whole: nothing (DENY list)
--       * tables with secret columns (name matches SECRET): only the other columns
--   guacamole: nothing (CLI users/permissions/connections)
-- The role flags (NOSUPERUSER …) are set in a separate step (tasks/todo.md task 5), after the
-- replication moved to hermes_replicator.
DO $$
DECLARE
    secret constant text := '(pass|psk|secret|token|private|key_string|sessionid|totp|cert|plaintext|hmac|pepper|credential|community|securityname)';
    deny constant text[] := ARRAY[
        'globalmacro', 'hostmacro', 'interface_snmp', 'sessions', 'token', 'token_device', 'mfa', 'mfa_totp_secret',
        'media_type_oauth', 'media_type_param', 'connector', 'config_autoreg_tls', 'userdirectory_ldap',
        'userdirectory_saml', 'task_remote_command', 'item_parameter', 'httptest_field', 'httpstep_field',
        'script_param', 'device_enrollment_token'];
    r record;
    ok_cols text;
    bad_cols text;
BEGIN
    -- start clean: no table, column or schema right left over from earlier runs
    EXECUTE 'REVOKE ALL ON ALL TABLES IN SCHEMA public, learning, noras_zabbix, zabbix, guacamole FROM hermes';
    EXECUTE 'REVOKE ALL ON ALL SEQUENCES IN SCHEMA public, learning, zabbix, guacamole FROM hermes';
    EXECUTE 'REVOKE ALL ON SCHEMA guacamole FROM hermes';
    EXECUTE 'REVOKE CREATE ON SCHEMA public, learning, noras_zabbix, zabbix FROM hermes';
    EXECUTE 'GRANT USAGE ON SCHEMA public, learning, noras_zabbix, zabbix TO hermes';

    -- Core's data and the secret-free Zabbix views: everything, now and later
    EXECUTE 'GRANT SELECT ON ALL TABLES IN SCHEMA public, learning, noras_zabbix TO hermes';
    EXECUTE 'ALTER DEFAULT PRIVILEGES FOR ROLE noras_core IN SCHEMA public, learning GRANT SELECT ON TABLES TO hermes';
    EXECUTE 'ALTER DEFAULT PRIVILEGES FOR ROLE postgres IN SCHEMA noras_zabbix GRANT SELECT ON TABLES TO hermes';

    -- Zabbix's own tables: computed per table / column
    FOR r IN
        SELECT c.oid, c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = 'zabbix' AND c.relkind IN ('r', 'p', 'v')
    LOOP
        -- column privileges are not touched by "REVOKE ALL ON ALL TABLES": clear them per table
        SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) INTO bad_cols
          FROM pg_attribute WHERE attrelid = r.oid AND attnum > 0 AND NOT attisdropped;
        EXECUTE format('REVOKE ALL (%s) ON zabbix.%I FROM hermes', bad_cols, r.relname);
        CONTINUE WHEN r.relname = ANY (deny);
        SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) FILTER (WHERE attname !~* secret),
               string_agg(attname, ', ' ORDER BY attnum) FILTER (WHERE attname ~* secret)
          INTO ok_cols, bad_cols
          FROM pg_attribute WHERE attrelid = r.oid AND attnum > 0 AND NOT attisdropped;
        IF bad_cols IS NULL THEN
            EXECUTE format('GRANT SELECT ON zabbix.%I TO hermes', r.relname);
        ELSIF ok_cols IS NOT NULL THEN
            EXECUTE format('GRANT SELECT (%s) ON zabbix.%I TO hermes', ok_cols, r.relname);
            RAISE NOTICE 'zabbix.% : columns hidden: %', r.relname, bad_cols;
        END IF;
    END LOOP;
    RAISE NOTICE 'zabbix tables with no access: %', array_to_string(deny, ', ');
END $$;
