-- Hermes least privilege, database netbox (spec/SPEC-hermes-least-privilege.md, approved 2026-12-01).
-- Run as the superuser on netbox-db:  psql -d netbox -v ON_ERROR_STOP=1 -1 -f hermes-least-privilege.netbox.sql
-- Re-runnable; run it again after a NetBox upgrade.
-- Rule: hermes reads the inventory, never secrets, never writes (changes go through the NetBox API).
--   tables that hold secrets as a whole: nothing (API tokens, sessions, social-auth, webhooks with
--   headers, data sources with credentials); tables with secret columns: only the other columns
--   (users_user.password, wireless_*.auth_psk, …).
DO $$
DECLARE
    secret constant text := '(pass|psk|secret|token|private|sessionid|session_key|session_data|totp|plaintext|hmac|pepper|credential)';
    deny constant text[] := ARRAY[
        'users_token', 'django_session', 'social_auth_association', 'social_auth_code', 'social_auth_nonce',
        'social_auth_partial', 'social_auth_usersocialauth', 'extras_webhook', 'core_datasource'];
    r record;
    ok_cols text;
    bad_cols text;
BEGIN
    EXECUTE 'REVOKE ALL ON ALL TABLES IN SCHEMA public FROM hermes';
    EXECUTE 'REVOKE ALL ON ALL SEQUENCES IN SCHEMA public FROM hermes';
    EXECUTE 'REVOKE CREATE ON SCHEMA public FROM hermes';
    EXECUTE 'GRANT USAGE ON SCHEMA public TO hermes';
    FOR r IN
        SELECT c.oid, c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm')
    LOOP
        SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) INTO bad_cols
          FROM pg_attribute WHERE attrelid = r.oid AND attnum > 0 AND NOT attisdropped;
        EXECUTE format('REVOKE ALL (%s) ON public.%I FROM hermes', bad_cols, r.relname);
        CONTINUE WHEN r.relname = ANY (deny);
        SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) FILTER (WHERE attname !~* secret),
               string_agg(attname, ', ' ORDER BY attnum) FILTER (WHERE attname ~* secret)
          INTO ok_cols, bad_cols
          FROM pg_attribute WHERE attrelid = r.oid AND attnum > 0 AND NOT attisdropped;
        IF bad_cols IS NULL THEN
            EXECUTE format('GRANT SELECT ON public.%I TO hermes', r.relname);
        ELSIF ok_cols IS NOT NULL THEN
            EXECUTE format('GRANT SELECT (%s) ON public.%I TO hermes', ok_cols, r.relname);
            RAISE NOTICE 'public.% : columns hidden: %', r.relname, bad_cols;
        END IF;
    END LOOP;
    RAISE NOTICE 'netbox tables with no access: %', array_to_string(deny, ', ');
END $$;
