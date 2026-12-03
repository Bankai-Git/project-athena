//! Restore a device config from an Oxidized version, like Windows System Restore (2026-11-27).
//!   list  [node]              versions, newest first
//!   diff  <version> [node]    what changed from that version to the newest backup
//!   serve <version> [node] [--minutes N]   serve that version once to the switch, print the CLI steps
//! HTTP over TCP on 192.168.100.1:8099, random one-time path, management network only, at most
//! 10 minutes. The switch does the restore itself (`configure replace`), started by the admin.
use anyhow::{bail, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::process::Command;
use std::time::{Duration, Instant};

const REPO: &str = "/home/oxidized/.config/oxidized/data/configs.git";
const BIND: &str = "192.168.100.1";
const PORT: u16 = 8099;
const DEFAULT_NODE: &str = "sw-2960s-01";

fn oxidized_container() -> Result<String> {
    let out = Command::new("docker").args(["ps", "--format", "{{.Names}}"]).output()?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().find(|n| n.contains("oxidized")).map(String::from)
        .context("Oxidized container is not running")
}

fn git(args: &[&str]) -> Result<String> {
    let c = oxidized_container()?;
    let out = Command::new("docker").args(["exec", "-e", "TZ=Asia/Bangkok", "-u", "oxidized", &c, "git", "-C", REPO]).args(args).output()?;
    if !out.status.success() {
        bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The config itself: drop Oxidized's '!' header, end at 'end'.
pub fn clean(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| !l.trim().is_empty() && !l.starts_with('!')).unwrap_or(0);
    let end = lines.iter().rposition(|l| l.trim() == "end").unwrap_or(lines.len().saturating_sub(1));
    let slice: &[&str] = if lines.is_empty() || start > end { &[] } else { &lines[start..=end] };
    format!("{}\n", slice.join("\n"))
}

fn in_mgmt(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v) if v.octets()[..3] == [192, 168, 100])
}

fn serve(node: &str, version: &str, minutes: u64) -> Result<()> {
    let body = clean(&git(&["show", &format!("{version}:{node}")])?);
    let path = format!("/{}/{node}.cfg", noras_common::token_urlsafe(16));
    let listener = TcpListener::bind((BIND.parse::<Ipv4Addr>()?, PORT))?;
    listener.set_nonblocking(true)?;
    let url = format!("http://{BIND}:{PORT}{path}");
    println!("\nServing {node} version {version} ({} bytes) for {minutes} min, once.
In the switch CLI (logged in as admin; the 2960S supports all of this, checked 2026-11-27), type:
  configure replace {url} list time 5
     -> answer Y; the switch fetches the file, shows each line it changes and starts a
        5-minute safety timer (needs \"archive\", set on 2026-11-27: path flash:noras-arch)
  then check that everything works (and that you can still reach the switch), and:
     configure confirm
     write memory
  If you lose access, do nothing: after 5 minutes the switch rolls back by itself.
Everyday edits get the same safety net:  configure terminal revert timer 5  ...  configure confirm\n", body.len());
    let end = Instant::now() + Duration::from_secs(minutes * 60);
    while Instant::now() < end {
        match listener.accept() {
            Ok((mut s, addr)) => {
                s.set_nonblocking(false)?;
                s.set_read_timeout(Some(Duration::from_secs(10)))?;
                let mut first = String::new();
                let mut reader = BufReader::new(s.try_clone()?);
                reader.read_line(&mut first)?;
                loop {
                    let mut l = String::new();
                    if reader.read_line(&mut l)? == 0 || l.trim().is_empty() {
                        break;
                    }
                }
                let target = first.split_whitespace().nth(1).unwrap_or("");
                if !in_mgmt(addr.ip()) || target != path {
                    let _ = s.write_all(b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }
                write!(s, "HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}", body.len())?;
                println!("  -> sent to {} ({} bytes)", addr.ip(), body.len());
                println!("Served; stopped.");
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(e.into()),
        }
    }
    println!("Not requested in time; stopped.");
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let mut minutes = 10;
    let mut rest: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--minutes" {
            minutes = it.next().and_then(|m| m.parse().ok()).unwrap_or(10);
        } else {
            rest.push(a);
        }
    }
    let Some(action) = rest.first().copied() else { bail!("usage: noras-setup oxidized-restore list|diff|serve ...") };
    match action {
        "list" => {
            let node = rest.get(1).copied().unwrap_or(DEFAULT_NODE);
            for l in git(&["log", "--date=format-local:%Y-%m-%d %H:%M:%S", "--format=%h|%cd|%s", "--", node])?.lines().filter(|l| !l.is_empty()) {
                let p: Vec<&str> = l.splitn(3, '|').collect();
                println!("{}  {}  {}", p.first().unwrap_or(&""), p.get(1).unwrap_or(&""), p.get(2).unwrap_or(&""));
            }
            Ok(())
        }
        "diff" | "serve" => {
            let Some(version) = rest.get(1).copied() else { bail!("{action} needs a version (see: list)") };
            let node = rest.get(2).copied().unwrap_or(DEFAULT_NODE);
            if action == "diff" {
                let d = git(&["diff", version, "HEAD", "--", node])?;
                println!("{}", if d.is_empty() { "No difference from the newest backup.".to_string() } else { d });
                Ok(())
            } else {
                serve(node, version, minutes)
            }
        }
        other => bail!("unknown action {other} (list, diff, serve)"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clean_header() {
        assert_eq!(super::clean("! header\n!\nhostname SW\nend\n! trailer"), "hostname SW\nend\n");
        assert!(super::in_mgmt("192.168.100.2".parse().unwrap()) && !super::in_mgmt("10.0.0.1".parse().unwrap()));
    }
}
