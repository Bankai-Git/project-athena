//! Keys and files for hermes-sandbox (2026-12-02, plan tasks/plan-hermes-sandbox.md, task 3).
//! Hermes runs its terminal, file tools and execute_code in the sandbox over ssh (Hermes v0.23.1
//! terminal backend "ssh"). This command, run from the NORAS directory, makes (idempotent):
//! * Hermes' client key `~/.hermes/sandbox-ssh/id_ed25519` (0600): only the Hermes container sees
//!   `~/.hermes`; the sandbox never does.
//! * `~/.config/noras-secrets/hermes-sandbox/authorized_keys` (the public key with `restrict`: no
//!   forwarding, no tunnels) and `pg_service.conf` with ONLY the two caches (user decision
//!   "ใช้แค่ Cache"), both mounted read-only into the sandbox.
//! * the sandbox host key pinned in `~/.hermes/.ssh/known_hosts` plus `~/.hermes/.ssh/config` with
//!   StrictHostKeyChecking yes for the sandbox (the gateway runs with HOME=/opt/data = ~/.hermes).
use anyhow::{bail, Context, Result};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const HOST: &str = "hermes-sandbox";
pub const PORT: u16 = 2222;
pub const IMAGE: &str = "noras/hermes-sandbox:latest";
pub const CACHE_SERVICES: [&str; 2] = ["noras_cache", "netbox_cache"];

/// The pg_service.conf sections the sandbox may have: the caches only.
pub fn cache_only_services(conf: &str) -> String {
    let mut out = String::new();
    let mut keep = false;
    for line in conf.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            keep = CACHE_SERVICES.contains(&t.trim_matches(|c| c == '[' || c == ']'));
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// One authorized_keys line: the client key with every forwarding turned off.
pub fn authorized_line(pubkey: &str) -> String {
    format!("restrict {}\n", pubkey.trim())
}

/// known_hosts line for the sandbox on its non-standard port.
pub fn known_hosts_line(host_pub: &str) -> Result<String> {
    let mut parts = host_pub.split_whitespace();
    let (Some(kind), Some(key)) = (parts.next(), parts.next()) else { bail!("not a public host key: {host_pub}") };
    if !kind.starts_with("ssh-") {
        bail!("not a public host key: {kind}");
    }
    Ok(format!("[{HOST}]:{PORT} {kind} {key}\n"))
}

pub fn ssh_config() -> String {
    format!("# hermes-sandbox (noras-setup sandbox-keys): only the pinned host key is accepted\n\
Host {HOST}\n  Port {PORT}\n  User sandbox\n  IdentityFile /opt/data/sandbox-ssh/id_ed25519\n  IdentitiesOnly yes\n  \
StrictHostKeyChecking yes\n  UserKnownHostsFile /opt/data/.ssh/known_hosts\n")
}

fn write(path: &Path, text: &str, mode: u32) -> Result<()> {
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    Ok(())
}

fn dir(path: &Path, mode: u32) -> Result<()> {
    std::fs::create_dir_all(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    Ok(())
}

pub fn run() -> Result<()> {
    let home = PathBuf::from(std::env::var("HOME")?);
    let hermes = home.join(".hermes");
    let keys = hermes.join("sandbox-ssh");
    let secrets = home.join(".config/noras-secrets/hermes-sandbox");
    dir(&keys, 0o700)?;
    dir(&secrets, 0o700)?;
    dir(&hermes.join(".ssh"), 0o700)?;

    let key = keys.join("id_ed25519");
    if !key.exists() {
        let ok = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", "hermes-gateway"]).arg("-f").arg(&key)
            .status().context("ssh-keygen")?.success();
        if !ok {
            bail!("ssh-keygen failed");
        }
        println!("New client key {}", key.display());
    }
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))?;
    let public = std::fs::read_to_string(keys.join("id_ed25519.pub"))?;
    write(&secrets.join("authorized_keys"), &authorized_line(&public), 0o644)?;

    let conf = std::fs::read_to_string(hermes.join("noras/pg_service.conf")).context("~/.hermes/noras/pg_service.conf")?;
    let caches = cache_only_services(&conf);
    if CACHE_SERVICES.iter().any(|s| !caches.contains(&format!("[{s}]"))) {
        bail!("pg_service.conf has no [noras_cache] / [netbox_cache] section");
    }
    write(&secrets.join("pg_service.conf"), &caches, 0o600)?;

    // the host key baked into the image (rebuilding the image makes a new one: run this again)
    let out = Command::new("docker").args(["--context", "desktop-linux", "run", "--rm", "--network", "none", "--entrypoint", "cat", IMAGE,
        "/etc/sandbox/ssh/ssh_host_ed25519_key.pub"]).output().context("docker run")?;
    if !out.status.success() {
        bail!("could not read the host key from {IMAGE}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    write(&hermes.join(".ssh/known_hosts"), &known_hosts_line(&String::from_utf8_lossy(&out.stdout))?, 0o600)?;
    write(&hermes.join(".ssh/config"), &ssh_config(), 0o600)?;
    println!("Sandbox keys ready: authorized_keys + cache-only pg_service.conf in {}, host key pinned in {}",
             secrets.display(), hermes.join(".ssh/known_hosts").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const CONF: &str = "[noras]\nhost=noras-postgres\npassword=p1\n[netbox]\nhost=netbox-db\n[noras_cache]\nhost=hermes-cache-noras\npassword=p3\n[netbox_cache]\nhost=hermes-cache-netbox\n";

    #[test]
    fn the_sandbox_gets_the_caches_only() {
        let c = cache_only_services(CONF);
        assert!(c.contains("[noras_cache]") && c.contains("[netbox_cache]") && c.contains("hermes-cache-noras"));
        assert!(!c.contains("noras-postgres") && !c.contains("netbox-db") && !c.contains("p1"), "no primaries");
    }
    #[test]
    fn keys_are_restricted_and_pinned() {
        assert_eq!(authorized_line("ssh-ed25519 AAAA hermes\n"), "restrict ssh-ed25519 AAAA hermes\n");
        assert_eq!(known_hosts_line("ssh-ed25519 AAAAhost root@x\n").unwrap(), "[hermes-sandbox]:2222 ssh-ed25519 AAAAhost\n");
        assert!(known_hosts_line("garbage").is_err());
        assert!(ssh_config().contains("StrictHostKeyChecking yes"));
    }
}
