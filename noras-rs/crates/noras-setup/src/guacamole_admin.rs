//! Create or reset a Guacamole administrator (idempotent, 2026-11-27). The administrator types a
//! user name and a password (twice, never shown or stored outside Guacamole's own salted SHA-256
//! hash) and gets full Guacamole rights plus membership of group "noras-admins".
use anyhow::{bail, Result};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};

const SQL: &str = r#"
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
"#;

/// Guacamole's scheme: sha256(password + UPPERCASE hex(salt)).
pub fn guacamole_hash(password: &str, salt: &[u8]) -> String {
    hex::encode(Sha256::digest(format!("{password}{}", hex::encode_upper(salt)).as_bytes()))
}

pub fn run() -> Result<()> {
    print!("Guacamole admin user name [admin]: ");
    std::io::stdout().flush()?;
    let mut name = String::new();
    std::io::stdin().read_line(&mut name)?;
    let name = match name.trim() { "" => "admin".to_string(), n => n.to_string() };
    if !name.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
        bail!("Use letters, digits, '-', '_' or '.' only");
    }
    let pw = rpassword::prompt_password("Password (at least 12 characters): ")?;
    if pw.chars().count() < 12 {
        bail!("Too short");
    }
    if rpassword::prompt_password("Password again: ")? != pw {
        bail!("The two passwords differ");
    }
    let salt: [u8; 32] = rand::random();
    let digest = guacamole_hash(&pw, &salt);
    // Values go in as psql variables (quoted by psql), never pasted into the SQL text.
    let mut child = Command::new("docker").args(["exec", "-i", "noras-postgres", "psql", "-U", "postgres", "-d", "noras", "-v", "ON_ERROR_STOP=1", "-q",
        "-v", &format!("name={name}"), "-v", &format!("hash={digest}"), "-v", &format!("salt={}", hex::encode(salt))])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(SQL.as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    println!("Guacamole admin '{name}' is ready: http://127.0.0.1:8095/guacamole/");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn hash_like_python() {
        // python: hashlib.sha256(("pw" + bytes(range(4)).hex().upper()).encode()).hexdigest()
        assert_eq!(super::guacamole_hash("pw", &[0, 1, 2, 3]), "e51db033114899229fdacb6e25513d50c98ed7c56d52d2b6637094b399f7db0b");
    }
}
