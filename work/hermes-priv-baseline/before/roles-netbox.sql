--
-- PostgreSQL database cluster dump
--

\restrict foHxgXwAwGCFOcAUlk2xwB07BlNB3bC93Y7NffIHIy9fl2kdQn70W51cBf3scLl

SET default_transaction_read_only = off;

SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;

--
-- Roles
--

CREATE ROLE hermes;
ALTER ROLE hermes WITH SUPERUSER INHERIT NOCREATEROLE NOCREATEDB LOGIN REPLICATION NOBYPASSRLS;
CREATE ROLE netbox;
ALTER ROLE netbox WITH SUPERUSER INHERIT CREATEROLE CREATEDB LOGIN REPLICATION BYPASSRLS;
CREATE ROLE zbx_monitor;
ALTER ROLE zbx_monitor WITH SUPERUSER INHERIT NOCREATEROLE NOCREATEDB LOGIN NOREPLICATION NOBYPASSRLS;

--
-- User Configurations
--


--
-- Role memberships
--

GRANT pg_monitor TO zbx_monitor WITH INHERIT TRUE GRANTED BY netbox;




\unrestrict foHxgXwAwGCFOcAUlk2xwB07BlNB3bC93Y7NffIHIy9fl2kdQn70W51cBf3scLl

--
-- PostgreSQL database cluster dump complete
--

