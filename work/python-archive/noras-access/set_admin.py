"""Create or reset a Guacamole administrator (idempotent, 2026-11-27).

The built-in guacadmin/guacadmin account was never created. The administrator runs this once,
types a user name and a password (asked twice, never shown or stored outside Guacamole's own
salted SHA-256 hash), and gets full Guacamole rights plus membership of group "noras-admins",
which can open every device connection Core creates.

Usage (from the NORAS directory):
  python3 noras-access/set_admin.py
"""
import getpass
import hashlib
import secrets
import subprocess
import sys

name = input("Guacamole admin user name [admin]: ").strip() or "admin"
if not name.replace("-", "").replace("_", "").replace(".", "").isalnum():
    sys.exit("Use letters, digits, '-', '_' or '.' only")
pw = getpass.getpass("Password (at least 12 characters): ")
if len(pw) < 12:
    sys.exit("Too short")
if getpass.getpass("Password again: ") != pw:
    sys.exit("The two passwords differ")

salt = secrets.token_bytes(32)
digest = hashlib.sha256((pw + salt.hex().upper()).encode()).hexdigest()   # Guacamole's scheme

SQL = r"""
SET search_path = guacamole;
INSERT INTO guacamole_entity (name, type) VALUES (:'name', 'USER') ON CONFLICT DO NOTHING;
INSERT INTO guacamole_user (entity_id, password_hash, password_salt, password_date)
  SELECT entity_id, decode(:'hash', 'hex'), decode(:'salt', 'hex'), now()
  FROM guacamole_entity WHERE name = :'name' AND type = 'USER'
  ON CONFLICT (entity_id) DO UPDATE SET password_hash = EXCLUDED.password_hash,
      password_salt = EXCLUDED.password_salt, password_date = now(), disabled = false;
INSERT INTO guacamole_system_permission (entity_id, permission)
  SELECT e.entity_id, p::guacamole_system_permission_type
  FROM guacamole_entity e, unnest(ARRAY['CREATE_CONNECTION', 'CREATE_CONNECTION_GROUP',
       'CREATE_SHARING_PROFILE', 'CREATE_USER', 'CREATE_USER_GROUP', 'ADMINISTER']) p
  WHERE e.name = :'name' AND e.type = 'USER' ON CONFLICT DO NOTHING;
INSERT INTO guacamole_user_permission (entity_id, affected_user_id, permission)
  SELECT e.entity_id, u.user_id, p::guacamole_object_permission_type
  FROM guacamole_entity e JOIN guacamole_user u ON u.entity_id = e.entity_id,
       unnest(ARRAY['READ', 'UPDATE', 'ADMINISTER']) p
  WHERE e.name = :'name' AND e.type = 'USER' ON CONFLICT DO NOTHING;
INSERT INTO guacamole_user_group_member (user_group_id, member_entity_id)
  SELECT g.user_group_id, e.entity_id
  FROM guacamole_user_group g JOIN guacamole_entity ge ON ge.entity_id = g.entity_id
       AND ge.name = 'noras-admins', guacamole_entity e
  WHERE e.name = :'name' AND e.type = 'USER' ON CONFLICT DO NOTHING;
"""
# Values go in as psql variables (quoted by psql), never pasted into the SQL text.
r = subprocess.run(["docker", "exec", "-i", "noras-postgres", "psql", "-U", "postgres", "-d", "noras",
                    "-v", "ON_ERROR_STOP=1", "-q", "-v", f"name={name}", "-v", f"hash={digest}",
                    "-v", f"salt={salt.hex()}"], input=SQL, text=True, capture_output=True)
if r.returncode:
    sys.exit(r.stderr.strip())
print(f"Guacamole admin '{name}' is ready: http://127.0.0.1:8095/guacamole/")
