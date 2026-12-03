#!/bin/sh
# Idempotent DB setup for Guacamole in schema guacamole of database noras (2026-11-27).
#  * user group "noras-admins": every connection Core creates is readable by it
#  * Core (NORAS_DB_USER) may read Guacamole and keep the device connections in sync,
#    nothing else (no users, passwords or history)
# Usage (from the NORAS directory): sh noras-access/apply-db.sh
set -e
CORE=$(grep ^NORAS_DB_USER= noras-database/.env | cut -d= -f2)
docker exec -i noras-postgres psql -U postgres -d noras -v ON_ERROR_STOP=1 -q -v core="$CORE" <<'SQL'
SET search_path = guacamole;
INSERT INTO guacamole_entity (name, type) VALUES ('noras-admins', 'USER_GROUP') ON CONFLICT DO NOTHING;
INSERT INTO guacamole_user_group (entity_id)
  SELECT entity_id FROM guacamole_entity WHERE name = 'noras-admins' AND type = 'USER_GROUP'
  ON CONFLICT DO NOTHING;
GRANT USAGE ON SCHEMA guacamole TO :"core";
GRANT SELECT ON guacamole_entity, guacamole_connection, guacamole_connection_parameter,
                guacamole_connection_permission TO :"core";
GRANT INSERT, UPDATE ON guacamole_connection, guacamole_connection_parameter TO :"core";
GRANT INSERT ON guacamole_connection_permission TO :"core";
GRANT USAGE ON SEQUENCE guacamole_connection_connection_id_seq TO :"core";
SQL
echo "guacamole schema: group noras-admins and Core grants applied"
