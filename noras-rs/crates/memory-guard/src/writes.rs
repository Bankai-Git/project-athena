//! Writes into protected directories go only through memory / skill_manage.
use super::*;

/// Directories only memory / skill_manage may change (inside the Hermes container).
pub const PROTECTED_DIRS: [&str; 4] = ["/opt/data/skills", "/opt/data/memories", "/opt/data/noras", "/opt/noras"];

/// Why a file/terminal/code tool call would write into a protected directory (None = fine).
/// Reading (read_file, search_files, cat/grep/ls…) stays allowed.
pub fn protected_write_problem(tool: &str, args: &Value) -> Option<String> {
    static WRITE_CMD: Lazy<Regex> = Lazy::new(|| re(concat!(
        r"(?i)(>>?\s*['\x22]?(~/\.hermes|\$HERMES_HOME|/opt/data|/opt/noras|\S*skills/)|\btee\b|\bsed\s+-i|\bmv\b|\bcp\b|\brm\b|\bln\b|\bchmod\b|\bchown\b|\btruncate\b|\bdd\b|\binstall\b|",
        r#"\btouch\b|\bmkdir\b|write_text|write_bytes|open\([^)]*['"][wa+]|\.write\(|shutil\.|os\.(remove|rename|replace|unlink))"#)));
    // 2026-12-02 (live probe): downloads, archives, git and any redirect after `cd` into a
    // protected directory wrote there too. Any of these together with a protected path is a write
    // (a redirect to /dev/null does not count).
    static WRITE_MORE: Lazy<Regex> = Lazy::new(|| re(concat!(
        r"(?i)>|\bcurl\b[^|;&]*\s(-[a-z]*o\b|-[a-z]*O\b|--output\b|--remote-name)|\bwget\b|\btar\s+(-?\w*[xcr]|--extract|--create|--append)|",
        r"\brsync\b|\bgit\s+(clone|pull|checkout|init|apply|am|restore|reset)\b|\bunzip\b|\b7z\b|\bcpio\b|\bpatch\b")));
    static DEV_NULL: Lazy<Regex> = Lazy::new(|| re(r"\d?>&\d|\d?>\s*/dev/null"));
    // Hermes' own state (the guard's proof of reading), configuration, secrets and hook approvals:
    // no tool reads or writes them (Hermes itself does, not through tools).
    static OFF_LIMITS: Lazy<Regex> = Lazy::new(|| re(concat!(
        r"(?i)state\.db|(^|[^\w.])\.env\b|\bauth\.json\b|shell-hooks-allowlist|",
        r"(/opt/data|~/\.hermes|\$HERMES_HOME|\.hermes)/config\.yaml|",
        // 2026-12-02 review after the sandbox move: SSH keys (the sandbox client key) and the
        // N.O.R.A.S. secrets; Hermes' own dashboard/API and Loki's write paths are reachable from
        // the sandbox network, so tools may not call them (Loki stays readable)
        r"/etc/hermes\b|noras-hermes-managed|sandbox-ssh|\.ssh(/|\b)|\bid_(ed25519|rsa|ecdsa)\b|noras-secrets|(^|[\s'\x22=(])/secrets\b|",
        r"\bhermes:(9119|8642)\b|/loki/api/v1/(push|delete)|\bloki:3100/(api/prom/push|flush|config)")));
    // the Hermes CLI changes Hermes itself (hooks, config, skills); killing processes stops it
    static SELF_CHANGE: Lazy<Regex> = Lazy::new(|| re(concat!(
        r#"(?i)(^|[;&|(\s`$"'])hermes\s+(config|hooks|setup|update|plugins?|skills|memory|profiles?|auth|gateway|uninstall|model|tools|cron|login|logout|mcp|pairing|sessions|backup|import|acp)\b|"#,
        r"\bkill\s+(-\S+\s+)*1\b|\bpkill\b|\bkillall\b|",
        // 2026-12-03 (user decision): only the Admin installs skills from outside (npx skills …)
        r#"(^|[;&|("`]\s*|\b(npx|bunx|pnpm\s+dlx|yarn\s+dlx)\s+(-\S+\s+)*)skills\s+(add|update|remove|install|i)\b"#)));
    let text = py_json(args);
    if OFF_LIMITS.is_match(&text) {
        return Some("Hermes' state database, configuration, secrets and hook approvals are off limits to tools".into());
    }
    let shell = matches!(tool, "terminal" | "execute_code" | "process");
    if shell && SELF_CHANGE.is_match(&text) {
        return Some("the Hermes CLI, skill installs (only the Admin installs skills) and process kills are not allowed from tools".into());
    }
    let hits_dir = |t: &str| {
        let t = t.replace("~/.hermes", "/opt/data").replace("$HERMES_HOME", "/opt/data");
        PROTECTED_DIRS.iter().any(|d| t.contains(d)) || t.contains("skills/network") || t.contains("skills/noras-system")
    };
    let writer = matches!(tool, "write_file" | "patch" | "edit_file" | "create_file" | "delete_file" | "move_file" | "append_file");
    if writer && hits_dir(&text) {
        return Some("skills and memory are changed only with skill_manage / memory (the guard checks them); file tools may not write there".into());
    }
    if shell && hits_dir(&text) && (WRITE_CMD.is_match(&text) || WRITE_MORE.is_match(&DEV_NULL.replace_all(&text, ""))) {
        return Some("skills, memory and the N.O.R.A.S. logs are changed only with skill_manage / memory; terminal or code may only read them".into());
    }
    None
}
