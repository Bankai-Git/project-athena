//! Admin-only actions (Core, with HERMES_TOOLS_ADMIN_TOKEN) and the guarded practical exam.
//!
//! Practical exam on real devices (user decision 2026-11-27): Core opens it for the practical
//! hour only; Hermes then calls POST /exam/cli with the exam token Core put in its prompt. Every
//! command must match the allow-list: front ports, VLANs (not 1), descriptions, access/trunk,
//! portfast/bpduguard, logging buffered, errdisable recovery, and show/ping/traceroute. Never:
//! Fa0 (management), vty, ACLs, users, AAA, SNMP, NTP, write/copy/reload/configure replace. The
//! device account (noras-exam) is read from a 0600 file outside ~/.hermes; Hermes never sees it.
//! After the exam Core restores the pre-exam config.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use noras_common::{redact::redact_tools, tail, token_urlsafe};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::tools::{learned_skill_dir, valid_skill_name, ToolError, TR};

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn exam_secret() -> String {
    env("NORAS_EXAM_SECRET", "/secrets/exam-device.json")
}

// --- delete a skill (2026-11-27). Core calls it only after it checked a Zabbix Super admin's
// password. A separate token, so the external AI path can never reach it.

fn move_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    if fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    // another file system (separate bind mounts): copy, then remove (like shutil.move)
    fn copy(src: &Path, dest: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dest)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            let to = dest.join(e.file_name());
            if e.file_type()?.is_dir() {
                copy(&e.path(), &to)?;
            } else {
                fs::copy(e.path(), to)?;
            }
        }
        Ok(())
    }
    copy(src, dest)?;
    fs::remove_dir_all(src)
}

/// Move the skill to the trash (recoverable) and its memory entries with it.
pub fn delete_skill(name: &str, by: &str) -> TR<Value> {
    if !valid_skill_name(name) {
        return Err(ToolError::Bad("bad skill name".into()));
    }
    let Some(src) = learned_skill_dir(name) else {
        return Err(ToolError::Bad("no such skill".into()));
    };
    let io = |_| ToolError::Fail("OSError".into());
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let trash = PathBuf::from(env("NORAS_SKILL_TRASH", "/skill-trash"));
    let dest = trash.join(format!("{name}-{stamp}"));
    fs::create_dir_all(&trash).map_err(io)?;
    move_dir(&src, &dest).map_err(io)?;
    let memory = PathBuf::from(env("NORAS_MEMORY_FILE", "/memories/MEMORY.md"));
    let mut removed = 0;
    if memory.exists() {
        let text = fs::read_to_string(&memory).map_err(io)?;
        let entries: Vec<&str> = text.split("\n§\n").collect();
        let re = Regex::new(&format!(r"(?i)\bskill:\s*{}\b", regex::escape(name))).unwrap();
        let (gone, keep): (Vec<&str>, Vec<&str>) = entries.iter().partition(|e| re.is_match(e));
        removed = gone.len();
        if removed > 0 {
            fs::write(dest.join("memory-entries.md"), gone.join("\n§\n")).map_err(io)?;
            let tmp = memory.with_extension("md.tmp");
            fs::write(&tmp, keep.join("\n§\n")).map_err(io)?;
            fs::rename(&tmp, &memory).map_err(io)?;
        }
    }
    fs::write(dest.join("DELETED.json"), json!({"by": by, "at": stamp}).to_string()).map_err(io)?;
    Ok(json!({"deleted": name, "trash": dest.to_string_lossy(), "memory_entries_removed": removed}))
}

// --- practical exam --------------------------------------------------------------------------

#[derive(Default)]
pub struct Practical {
    pub token: Option<String>,
    pub until: f64,
    pub devices: BTreeMap<String, String>,
    pub log: Vec<Value>,
}

pub static PRACTICAL: Lazy<Mutex<Practical>> = Lazy::new(|| Mutex::new(Practical::default()));

fn rules(list: &[&str]) -> Vec<Regex> {
    list.iter().map(|p| Regex::new(&format!("(?i){p}")).unwrap()).collect()
}

static EXEC_OK: Lazy<Vec<Regex>> = Lazy::new(|| {
    rules(&[r"^show\s+\S[\w\s/.:-]*$", r"^ping\s+[\d.]+(\s+repeat\s+\d{1,3})?$", r"^traceroute\s+[\d.]+$"])
});
static CONFIG_OK: Lazy<Vec<Regex>> = Lazy::new(|| {
    rules(&[
        r"^interface\s+(gi|gigabitethernet)\s*\d+/\d+/\d+$",
        r"^interface\s+range\s+(gi|gigabitethernet)\s*\d+/\d+/\d+\s*-\s*\d+$",
        r"^(no\s+)?description(\s+[\w .,:/()-]{1,80})?$",
        r"^(no\s+)?shutdown$",
        r"^(no\s+)?switchport(\s+mode\s+(access|trunk)|\s+access\s+vlan\s+\d{1,4}|\s+trunk\s+allowed\s+vlan\s+[\d,-]{1,40})?$",
        r"^name\s+[\w-]{1,32}$",
        r"^(no\s+)?spanning-tree\s+(portfast|bpduguard\s+enable)$",
        r"^(no\s+)?logging\s+buffered(\s+\d{4,7})?(\s+(debugging|informational|notifications|warnings|errors|[0-7]))?$",
        r"^(no\s+)?errdisable\s+recovery\s+(cause\s+[\w-]{2,30}|interval\s+\d{2,5})$",
        r"^(exit|end)$",
    ])
});
// "vlan N" for any N but 1 (Python: ^(no\s+)?vlan\s+(?!1$)\d{1,4}$)
static VLAN: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(no\s+)?vlan\s+(\d{1,4})$").unwrap());

pub fn allowed(mode: &str, command: &str) -> bool {
    let c = command.trim();
    if mode == "config" {
        if let Some(m) = VLAN.captures(c) {
            return &m[2] != "1";
        }
        CONFIG_OK.iter().any(|r| r.is_match(c))
    } else {
        EXEC_OK.iter().any(|r| r.is_match(c))
    }
}

static IP: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A\d{1,3}(\.\d{1,3}){3}\z").unwrap());

/// Run lines on the device as the exam account (OpenSSH + SSH_ASKPASS: the password never
/// appears on a command line or in this process's arguments). The askpass program is this
/// binary itself (`NORAS_ASKPASS=1`), which prints the password from the secret file.
pub async fn ssh(ip: &str, lines: &[String], timeout: u64) -> TR<String> {
    if !IP.is_match(ip) {
        return Err(ToolError::Bad("bad device address".into()));
    }
    let acct: Value = fs::read_to_string(exam_secret())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| ToolError::Fail("FileNotFoundError".into()))?;
    let user = acct.get("username").and_then(Value::as_str).ok_or_else(|| ToolError::Fail("KeyError".into()))?;
    let tmp = tempfile::tempdir().map_err(|_| ToolError::Fail("OSError".into()))?;
    let me = std::env::current_exe().map_err(|_| ToolError::Fail("OSError".into()))?;
    let mut cmd = tokio::process::Command::new("ssh");
    cmd.args(["-tt", "-o", "BatchMode=no", "-o", "PubkeyAuthentication=no", "-o", "NumberOfPasswordPrompts=1",
              "-o", "StrictHostKeyChecking=accept-new", "-o"])
        .arg(format!("UserKnownHostsFile={}/known_hosts", tmp.path().display()))
        .args(["-o", "ConnectTimeout=15", "-o", "KexAlgorithms=+diffie-hellman-group1-sha1", "-o", "HostKeyAlgorithms=+ssh-rsa",
               "-o", "PubkeyAcceptedAlgorithms=+ssh-rsa", "-o", "Ciphers=+aes128-cbc,aes256-cbc"])
        .arg(format!("{user}@{ip}"))
        .env("SSH_ASKPASS", &me)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env("DISPLAY", "none")
        .env("NORAS_ASKPASS", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|_| ToolError::Fail("FileNotFoundError".into()))?;
    let input = format!("{}\n", lines.join("\n"));
    let mut stdin = child.stdin.take().unwrap();
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let run = async move {
        let w = async move {
            let _ = stdin.write_all(input.as_bytes()).await;
            drop(stdin);
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let (_, _, _) = tokio::join!(w, so.read_to_end(&mut out), se.read_to_end(&mut err));
        let _ = child.wait().await;
        (out, err)
    };
    let (out, err) = tokio::time::timeout(Duration::from_secs(timeout), run)
        .await
        .map_err(|_| ToolError::Fail("TimeoutExpired".into()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out), String::from_utf8_lossy(&err)).replace('\r', "");
    Ok(tail(&redact_tools(&text), 12000))
}

/// The askpass side: print the exam password (only when ssh runs us with NORAS_ASKPASS=1).
pub fn askpass() -> i32 {
    match fs::read_to_string(exam_secret()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        Some(v) => {
            println!("{}", v.get("password").and_then(Value::as_str).unwrap_or(""));
            0
        }
        None => 1,
    }
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().map(|c| noras_common::pyjson::as_text(Some(c))).collect()
}

pub async fn practical_cli(args: &Value) -> TR<Value> {
    let device = noras_common::pyjson::as_text(args.get("device"));
    let mode = args.get("mode").map(|m| noras_common::pyjson::as_text(Some(m))).unwrap_or_else(|| "exec".into());
    let commands: Vec<String> = str_list(args.get("commands")).into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).take(30).collect();
    let ip = PRACTICAL.lock().unwrap().devices.get(&device).cloned();
    let Some(ip) = ip else {
        return Err(ToolError::Bad(format!("device '{device}' is not part of this practical exam")));
    };
    if !(mode == "exec" || mode == "config") || commands.is_empty() {
        return Err(ToolError::Bad("mode must be exec or config, with at least one command".into()));
    }
    let refused: Vec<String> = commands.iter().filter(|c| !allowed(&mode, c)).cloned().collect();
    if !refused.is_empty() {
        PRACTICAL.lock().unwrap().log.push(json!({"at": now(), "device": device, "mode": mode, "commands": commands, "refused": refused}));
        return Ok(json!({"refused": refused, "why": "not on the practical-exam allow-list (management port, vty, ACLs, users, AAA, SNMP, NTP, saving and reloading are off limits)"}));
    }
    let mut lines = vec!["terminal length 0".to_string()];
    if mode == "config" {
        lines.push("configure terminal".into());
        lines.extend(commands.iter().cloned());
        lines.push("end".into());
    } else {
        lines.extend(commands.iter().cloned());
    }
    lines.push("exit".into());
    let output = ssh(&ip, &lines, 90).await?;
    PRACTICAL.lock().unwrap().log.push(json!({"at": now(), "device": device, "mode": mode, "commands": commands, "output": tail(&output, 4000)}));
    Ok(json!({"device": device, "output": output}))
}

/// Serve `text` once on the restore port under a random path; returns the URL for the switch.
async fn serve_once(text: String, seconds: u64) -> TR<String> {
    let port: u16 = env("NORAS_RESTORE_PORT", "8099").parse().unwrap_or(8099);
    let host = env("NORAS_RESTORE_HOST", "192.168.100.1");
    let path = format!("/{}.cfg", token_urlsafe(16));
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.map_err(|_| ToolError::Fail("OSError".into()))?;
    let want = path.clone();
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
        loop {
            let Ok(Ok((mut sock, _))) = tokio::time::timeout_at(deadline, listener.accept()).await else { break };
            let mut buf = vec![0u8; 8192];
            let mut got = 0;
            while got < buf.len() {
                match tokio::time::timeout(Duration::from_secs(10), sock.read(&mut buf[got..])).await {
                    Ok(Ok(n)) if n > 0 => {
                        got += n;
                        if buf[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let head = String::from_utf8_lossy(&buf[..got]).to_string();
            let target = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
            if target == want {
                let body = text.as_bytes();
                let hdr = format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body).await;
                let _ = sock.shutdown().await;
                break;
            }
            let _ = sock.write_all(b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
            let _ = sock.shutdown().await;
        }
    });
    Ok(format!("http://{host}:{port}{path}"))
}

pub async fn admin_action(path: &str, args: &Value) -> TR<Value> {
    match path {
        "/admin/practical/open" => {
            let devices: BTreeMap<String, String> = args.get("devices").and_then(Value::as_object).into_iter().flatten()
                .map(|(k, v)| (k.clone(), noras_common::pyjson::as_text(Some(v)))).collect();
            let minutes = noras_common::pyjson::int_arg(args.get("minutes"), 50).map_err(ToolError::Bad)?.clamp(1, 70);
            let mut p = PRACTICAL.lock().unwrap();
            p.token = Some(token_urlsafe(24));
            p.devices = devices;
            p.log = vec![];
            p.until = now() + 60.0 * minutes as f64;
            Ok(json!({"token": p.token, "devices": p.devices.keys().collect::<Vec<_>>()}))
        }
        "/admin/practical/close" => {
            let mut p = PRACTICAL.lock().unwrap();
            let log = p.log.clone();
            p.token = None;
            p.until = 0.0;
            p.devices.clear();
            Ok(json!({"log": log}))
        }
        "/admin/device/show" => {
            // Core's own checks (grading), exec allow-list only
            let cmds: Vec<String> = str_list(args.get("commands")).into_iter().filter(|c| allowed("exec", c)).take(10).collect();
            let mut lines = vec!["terminal length 0".to_string()];
            lines.extend(cmds);
            lines.push("exit".into());
            Ok(json!({"output": ssh(&noras_common::pyjson::as_text(args.get("ip")), &lines, 90).await?}))
        }
        "/admin/device/restore" => {
            let url = serve_once(noras_common::pyjson::as_text(args.get("config")), 120).await?;
            let lines = vec!["terminal length 0".to_string(), format!("configure replace {url} force"), "exit".into()];
            let out = ssh(&noras_common::pyjson::as_text(args.get("ip")), &lines, 240).await?;
            Ok(json!({"output": tail(&out, 6000)}))
        }
        _ => Err(ToolError::Bad("unknown admin action".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allow_list() {
        for c in ["show running-config", "show interfaces status", "ping 192.168.100.1 repeat 5", "traceroute 8.8.8.8"] {
            assert!(allowed("exec", c), "{c}");
        }
        for c in ["show run | inc pass", "copy run start", "reload", "write memory", "configure replace x"] {
            assert!(!allowed("exec", c), "{c}");
        }
        for c in ["interface Gi1/0/40", "interface range gi1/0/40 - 48", "description uplink to core",
                  "no shutdown", "switchport mode access", "switchport access vlan 40", "vlan 40", "no vlan 40",
                  "name EXAM-40", "spanning-tree portfast", "spanning-tree bpduguard enable",
                  "logging buffered 16384 informational", "errdisable recovery cause bpduguard",
                  "errdisable recovery interval 30", "end", "exit"] {
            assert!(allowed("config", c), "{c}");
        }
        for c in ["vlan 1", "interface fa0", "line vty 0 15", "username x secret y", "snmp-server community a",
                  "ip access-list extended X", "aaa new-model", "ntp server 1.1.1.1", "do write"] {
            assert!(!allowed("config", c), "{c}");
        }
    }
}

#[cfg(test)]
mod serve_tests {
    use super::*;
    #[tokio::test]
    async fn serves_the_config_once_on_a_random_path() {
        std::env::set_var("NORAS_RESTORE_PORT", "18099");
        std::env::set_var("NORAS_RESTORE_HOST", "127.0.0.1");
        let url = serve_once("hostname SW\nend\n".into(), 5).await.unwrap();
        assert!(url.starts_with("http://127.0.0.1:18099/") && url.ends_with(".cfg"));
        let wrong = reqwest::get("http://127.0.0.1:18099/guess.cfg").await.unwrap();
        assert_eq!(wrong.status(), 404);
        let body = reqwest::get(&url).await.unwrap().text().await.unwrap();
        assert_eq!(body, "hostname SW\nend\n");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(reqwest::get(&url).await.is_err(), "served only once");
    }
}
