//! Store the switch account for the practical exam and the automatic restore (2026-11-27).
//! The user creates the account on the switch first (privilege 15), then types the same password
//! here (twice). It goes to ~/.config/noras-secrets/exam-device.json (mode 0600, folder 0700),
//! OUTSIDE Dropbox and ~/.hermes; only hermes-tools mounts that folder.
use anyhow::{bail, Result};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

pub fn run() -> Result<()> {
    let home = std::env::var("HOME")?;
    let dir = std::path::PathBuf::from(home).join(".config/noras-secrets");
    let path = dir.join("exam-device.json");
    print!("Switch exam account [noras-exam]: ");
    std::io::stdout().flush()?;
    let mut user = String::new();
    std::io::stdin().read_line(&mut user)?;
    let user = match user.trim() { "" => "noras-exam".to_string(), u => u.to_string() };
    let pw = rpassword::prompt_password("Its password (as set on the switch): ")?;
    if pw.is_empty() || rpassword::prompt_password("Again: ")? != pw {
        bail!("Passwords empty or different; nothing saved");
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
    f.write_all(serde_json::json!({"username": user, "password": pw}).to_string().as_bytes())?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    println!("Saved for user {user} in {} (0600). Hermes cannot read it.", path.display());
    Ok(())
}
