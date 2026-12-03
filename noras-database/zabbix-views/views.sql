-- Curated, secret-free views over Zabbix's tables for N.O.R.A.S. Core and Grafana.
-- Zabbix's tables live in schema `zabbix` of database `noras` (owned by role zabbix).
-- These views are owned by postgres; Core and Grafana get SELECT on the views only,
-- never on raw Zabbix tables (items.password, hosts.ipmi_*, alerts.sendto stay hidden).
-- Run as postgres in database noras. Idempotent (drops and recreates the views).
\getenv app_user NORAS_DB_USER
\getenv reader_user GRAFANA_DB_USER
DROP SCHEMA IF EXISTS noras_zabbix CASCADE;
CREATE SCHEMA noras_zabbix;

CREATE VIEW noras_zabbix.hosts AS
SELECT h.hostid,
       h.host                                   AS technical_name,
       h.name                                   AS visible_name,
       (h.status = 0)                           AS monitored,
       (h.maintenance_status = 1)               AS in_maintenance,
       h.description,
       inv.os_short, inv.hardware, inv.serialno_a AS serial, inv.location,
       ARRAY(SELECT g.name FROM zabbix.hosts_groups hg
             JOIN zabbix.hstgrp g ON g.groupid = hg.groupid
             WHERE hg.hostid = h.hostid ORDER BY g.name) AS host_groups
FROM zabbix.hosts h
LEFT JOIN zabbix.host_inventory inv ON inv.hostid = h.hostid
WHERE h.status IN (0, 1) AND h.flags IN (0, 4);

CREATE VIEW noras_zabbix.interfaces AS
SELECT i.interfaceid, i.hostid, h.host AS technical_name,
       (ARRAY['agent','snmp','ipmi','jmx'])[i.type] AS interface_type,
       (i.main = 1) AS is_default,
       CASE WHEN i.useip = 1 THEN i.ip ELSE i.dns END AS address,
       i.port,
       (ARRAY['unknown','available','unavailable'])[i.available + 1] AS availability,
       NULLIF(i.error, '') AS error
FROM zabbix.interface i
JOIN zabbix.hosts h ON h.hostid = i.hostid
-- Real hosts only (no templates or host prototypes with {#MACRO} placeholders).
WHERE h.status IN (0, 1) AND h.flags IN (0, 4);

CREATE VIEW noras_zabbix.items AS
SELECT it.itemid, it.hostid, h.host AS technical_name, it.name, it.key_, it.units,
       (ARRAY['float','character','log','unsigned','text','binary'])[it.value_type + 1] AS value_type,
       (it.status = 0) AS enabled,
       (ARRAY['normal','not_supported'])[rt.state + 1] AS state,
       NULLIF(rt.error, '') AS error,
       it.delay
FROM zabbix.items it
JOIN zabbix.hosts h ON h.hostid = it.hostid AND h.status IN (0, 1)
LEFT JOIN zabbix.item_rtdata rt ON rt.itemid = it.itemid
WHERE it.flags IN (0, 4);

CREATE VIEW noras_zabbix.problems_open AS
SELECT p.eventid,
       to_timestamp(p.clock) AS started_at,
       p.name,
       p.severity,
       (ARRAY['not_classified','information','warning','average','high','disaster'])[p.severity + 1] AS severity_name,
       (p.acknowledged = 1) AS acknowledged,
       th.technical_name,
       ARRAY(SELECT pt.tag || CASE WHEN pt.value <> '' THEN ':' || pt.value ELSE '' END
             FROM zabbix.problem_tag pt WHERE pt.eventid = p.eventid ORDER BY 1) AS tags
FROM zabbix.problem p
LEFT JOIN LATERAL (
  SELECT min(h.host) AS technical_name
  FROM zabbix.functions f
  JOIN zabbix.items it ON it.itemid = f.itemid
  JOIN zabbix.hosts h ON h.hostid = it.hostid
  WHERE f.triggerid = p.objectid) th ON true
WHERE p.source = 0 AND p.object = 0 AND p.r_eventid IS NULL;

CREATE VIEW noras_zabbix.trigger_events AS
SELECT e.eventid,
       to_timestamp(e.clock) AS occurred_at,
       CASE e.value WHEN 1 THEN 'problem' ELSE 'ok' END AS status,
       e.name,
       e.severity,
       (e.acknowledged = 1) AS acknowledged,
       th.technical_name
FROM zabbix.events e
LEFT JOIN LATERAL (
  SELECT min(h.host) AS technical_name
  FROM zabbix.functions f
  JOIN zabbix.items it ON it.itemid = f.itemid
  JOIN zabbix.hosts h ON h.hostid = it.hostid
  WHERE f.triggerid = e.objectid) th ON true
WHERE e.source = 0 AND e.object = 0;

-- Latest numeric value per item from the last 24 hours of raw history.
CREATE VIEW noras_zabbix.item_latest AS
SELECT DISTINCT ON (v.itemid)
       v.itemid, it.technical_name, it.name, it.key_, it.units,
       to_timestamp(v.clock) AS collected_at, v.value
FROM (
  SELECT itemid, clock, value FROM zabbix.history
  WHERE clock >= extract(epoch FROM now() - interval '24 hours')::int
  UNION ALL
  SELECT itemid, clock, value::double precision FROM zabbix.history_uint
  WHERE clock >= extract(epoch FROM now() - interval '24 hours')::int
) v
JOIN noras_zabbix.items it ON it.itemid = v.itemid
ORDER BY v.itemid, v.clock DESC;

-- Hourly metric summaries (Zabbix trends).
CREATE VIEW noras_zabbix.trends_hourly AS
SELECT t.itemid, it.technical_name, it.name, it.key_, it.units,
       to_timestamp(t.clock) AS hour, t.num AS samples,
       t.value_min, t.value_avg, t.value_max
FROM (
  SELECT itemid, clock, num, value_min, value_avg, value_max FROM zabbix.trends
  UNION ALL
  SELECT itemid, clock, num, value_min::double precision, value_avg::double precision,
         value_max::double precision FROM zabbix.trends_uint
) t
JOIN noras_zabbix.items it ON it.itemid = t.itemid;

-- Configuration changes and logins of the last 30 days (daily report, 2026-11-25).
-- No `details` (old/new values may hold secrets) and no client IP.
CREATE VIEW noras_zabbix.audit_recent AS
SELECT to_timestamp(a.clock) AS at, a.username,
       CASE a.action WHEN 0 THEN 'add' WHEN 1 THEN 'update' WHEN 2 THEN 'delete'
            WHEN 4 THEN 'logout' WHEN 7 THEN 'execute' WHEN 8 THEN 'login'
            WHEN 9 THEN 'failed_login' WHEN 10 THEN 'history_clear'
            WHEN 11 THEN 'config_refresh' WHEN 12 THEN 'push' ELSE a.action::text END AS action,
       CASE a.resourcetype WHEN 0 THEN 'user' WHEN 3 THEN 'media type' WHEN 4 THEN 'host'
            WHEN 5 THEN 'action' WHEN 6 THEN 'graph' WHEN 11 THEN 'user group'
            WHEN 13 THEN 'trigger' WHEN 14 THEN 'host group' WHEN 15 THEN 'item'
            WHEN 17 THEN 'value map' WHEN 25 THEN 'script' WHEN 27 THEN 'maintenance'
            WHEN 29 THEN 'macro' WHEN 30 THEN 'template' WHEN 31 THEN 'trigger prototype'
            WHEN 33 THEN 'dashboard' WHEN 36 THEN 'item prototype' WHEN 40 THEN 'settings'
            WHEN 42 THEN 'authentication' WHEN 44 THEN 'user role' WHEN 45 THEN 'API token'
            WHEN 52 THEN 'LLD rule' WHEN 53 THEN 'history' ELSE a.resourcetype::text END AS resource,
       a.resourcename
FROM zabbix.auditlog a
WHERE a.clock > extract(epoch FROM now() - interval '30 days');

-- Problem updates (acknowledge / message / close) with who did them (daily report).
CREATE VIEW noras_zabbix.problem_updates AS
SELECT k.eventid, to_timestamp(k.clock) AS at, u.username, k.message,
       (k.action & 1) <> 0 AS closed, (k.action & 2) <> 0 AS acknowledged
FROM zabbix.acknowledges k
JOIN zabbix.users u ON u.userid = k.userid;

GRANT USAGE ON SCHEMA noras_zabbix TO :"app_user", :"reader_user";
GRANT SELECT ON ALL TABLES IN SCHEMA noras_zabbix TO :"app_user", :"reader_user";
