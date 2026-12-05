//! Outbound text and sub-agents (delegate_task).
use super::*;

/// What in text bound for the outside (web requests, Typhoon sub-agents) must not leave the host.
pub(crate) fn outbound_problem(blob: &str) -> R<Option<&'static str>> {
    if SENSITIVE_QUERY.is_match(blob) || secret_found(blob) {
        return Ok(Some("IP/MAC addresses or secrets"));
    }
    let mut hosts = test_host_names()?;
    hosts.extend(psql("noras_cache", "SELECT technical_name FROM noras_zabbix.hosts", &[])?.into_iter().map(|r| r.to_lowercase()));
    // 2026-12-05 (open item 9): host-like words of the visible names too ("SW-2960S-01 · Cisco …")
    for v in psql("noras_cache", "SELECT visible_name FROM noras_zabbix.hosts", &[])? {
        hosts.extend(host_like_words(&v));
    }
    if host_name_found(blob, &hosts) {
        return Ok(Some("internal host names"));
    }
    Ok(None)
}

/// One of our host names in outbound text. The public sites of the trusted lists are taken out
/// first (2026-12-04 VLAN make-up: "netbox.dev, netboxlabs.com" in the site list Core gives
/// matched the Zabbix host "netbox", so every Typhoon helper call was refused).
pub fn host_name_found(blob: &str, hosts: &std::collections::HashSet<String>) -> bool {
    // 2026-12-05 (open item 9): fullwidth letters, zero-width characters, '_' / '-' / '.' / spaces between
    // the parts ("SW_2960S_01", "noras  postgres") no longer hide a host name
    let low = strip_trusted_sites(&plain_width(blob).to_lowercase());
    let compact = squash_separators(&low);
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).collect();
    hosts.iter().any(|h| {
        let hc = squash_separators(&plain_width(h).to_lowercase());
        if hc.is_empty() {
            return false;
        }
        if PUBLIC_PRODUCT_NAMES.contains(&hc.as_str()) {
            // the product name is free; our host's address is not ("netbox.devlab.lan", "netbox:8080")
            let name = regex::escape(&plain_width(h).to_lowercase());
            return Regex::new(&format!(r"\b{name}(\.[a-z0-9-]+)+|\b{name}:\d")).map(|r| r.is_match(&low)).unwrap_or(true);
        }
        // short names ("db1") only as whole words, or they would be found inside any text
        if hc.chars().count() <= 3 { words.iter().any(|w| *w == hc) } else { compact.contains(hc.as_str()) }
    })
}

/// Public software whose name is also one of our host names (2026-12-05, open item 10): naming the
/// product ("Zabbix server cache", "netbox api") is not naming our host; other host names still count.
pub const PUBLIC_PRODUCT_NAMES: [&str; 5] = ["netbox", "oxidized", "guacamole", "zabbixserver", "hermesagent"];

/// Public documentation hosts that may be named in outbound text (not sources for notes):
/// "netbox.readthedocs.io", "github.com/ytti/oxidized", "guacamole.apache.org" (2026-12-05, item 10).
pub const PUBLIC_DOC_SITES: [&str; 3] = ["readthedocs.io", "github.com", "apache.org"];

/// Fullwidth ASCII as ASCII, zero-width characters dropped.
fn plain_width(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{00ad}'))
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        }).collect()
}

/// Name separators removed: "sw_2960s 01" and "sw-2960s-01" compare equal.
fn squash_separators(s: &str) -> String {
    s.chars().filter(|c| !(c.is_whitespace() || matches!(c, '-' | '_' | '.'))).collect()
}

/// Words of a Zabbix visible name that look like a host name: one word with a '-' or a digit, not a
/// device model ("SW-2960S-01" from "SW-2960S-01 · Cisco WS-C2960S-48TD-L"; not "DataBase").
pub fn host_like_words(visible: &str) -> Vec<String> {
    visible.split(|c: char| c.is_whitespace() || "·()|,".contains(c)).map(str::trim)
        .filter(|w| w.chars().count() > 3 && (w.contains('-') || w.chars().any(|c| c.is_ascii_digit())))
        .filter(|w| { let l = w.to_lowercase(); !(l.starts_with("ws-c") || l.starts_with("c9") || l.starts_with("dl3") || l.starts_with("gen")) })
        .map(str::to_lowercase).collect()
}

/// The text with every whole trusted site name (or a sub-domain of one) replaced by \u{1}, which no
/// host name holds. "netbox.devlab.lan" or "xnetbox.dev" are not the site and stay (review 20:40).
pub(crate) fn strip_trusted_sites(low: &str) -> String {
    let name = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let mut sites: Vec<&str> = TIER_A_DOMAINS.iter().chain(TIER_B_DOMAINS.iter()).chain(PUBLIC_DOC_SITES.iter()).copied().collect();
    sites.sort_by_key(|d| std::cmp::Reverse(d.len()));
    let mut out = low.to_string();
    for d in sites {
        let mut from = 0;
        while let Some(pos) = out[from..].find(d).map(|p| p + from) {
            let end = pos + d.len();
            let before_ok = out[..pos].chars().next_back().map(|c| !name(c)).unwrap_or(true);
            let mut rest = out[end..].chars();
            let after_ok = match rest.next() {
                None => true,
                Some('.') => !rest.next().map(name).unwrap_or(false),
                Some(c) => !name(c),
            };
            if before_ok && after_ok {
                out.replace_range(pos..end, "\u{1}");
                from = pos + 1;
            } else {
                from = end;
            }
        }
    }
    out
}

pub(crate) fn str_list(v: Option<&Value>) -> Option<Vec<String>> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
}

/// Which toolsets break the rule for each sub-agent of one delegate_task call (empty = fine).
pub fn delegation_toolset_problem(args: &Value) -> Option<String> {
    let top = str_list(args.get("toolsets"));
    let tasks: Vec<Value> = match args.get("tasks").and_then(Value::as_array) {
        Some(t) if !t.is_empty() => t.clone(),
        _ => vec![args.clone()],
    };
    for (n, task) in tasks.iter().enumerate() {
        // 2026-12-05 VLAN make-up F1: Hermes v0.23's delegate_task has no model-facing toolsets argument (the
        // handler ignores it, a child inherits the parent's toolsets); demanding it sent Hermes searching the web
        // for how to call the tool. No toolsets is fine: child_tool_problem keeps every sub-agent to web tools.
        // Naming any toolset other than web still shows the wrong intent and is refused.
        let ts = str_list(task.get("toolsets")).or_else(|| top.clone()).unwrap_or_default();
        let wrong: Vec<&String> = ts.iter().filter(|t| !DELEGATE_TOOLSETS.contains(&t.as_str())).collect();
        if !wrong.is_empty() {
            return Some(format!(
                "sub-agent {} asks for toolsets {wrong:?}; sub-agents run on the external AI and may only search and open \
public pages. Call delegate_task(tasks=[{{\"goal\": \"...\"}}]) and give them public facts only (no host data)", n + 1));
        }
    }
    None
}

pub fn check_delegation(args: &Value, session_id: &str) -> R<()> {
    let kind = session_kind(session_id)?;
    if matches!(kind, Some("exam" | "exam_review" | "practical" | "skill_writing")) {
        return block("no sub-agents now (exam or skill writing): use only your notes");
    }
    if kind == Some("learning") && !in_night_window() {
        return block("the learning window (00:00-05:00 or the approved make-up) has closed; stop researching and reply now");
    }
    if field(args, "role") == "orchestrator" {
        return block("sub-agents may not spawn their own sub-agents (role orchestrator is not allowed)");
    }
    if let Some(problem) = delegation_toolset_problem(args) {
        return block_with(problem, &[("tool", "delegate_task")]);
    }
    if let Some(problem) = outbound_problem(&py_json(args))? {
        return block_with(format!("sub-agent tasks go to the external AI and must not carry {problem}"), &[("tool", "delegate_task")]);
    }
    let count = args.get("tasks").and_then(Value::as_array).map(|t| t.len()).unwrap_or(1);
    log("delegated", obj(&[("session_id", json!(session_id)), ("session_kind", json!(kind)), ("tasks", json!(count))]));
    Ok(())
}

/// Sub-agent sessions (delegate_task children) run on the external AI.
pub fn is_subagent(session_id: &str) -> R<bool> {
    if session_id.is_empty() {
        return Ok(false);
    }
    let con = state()?;
    let source: Option<String> = con
        .query_row("SELECT coalesce(source,'') FROM sessions WHERE id = ?", [session_id], |r| sql_text(r, 0))
        .map(Some)
        .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e) })?;
    Ok(source.as_deref() == Some("subagent"))
}

/// Whether a sub-agent may call this tool with these arguments (None = allowed).
pub fn child_tool_problem(tool: &str, args: &Value) -> Option<String> {
    if CHILD_TOOLS.contains(&tool) || tool.starts_with("browser_") {
        return None;
    }
    if tool == "read_file" {
        let path = field(args, "path");
        let clean = !path.contains("..");
        if clean && CHILD_READ_DIRS.iter().any(|d| path.starts_with(d) && path.len() > d.len()) {
            return None;
        }
        return Some("a sub-agent may only read fetched web pages: the files web_extract saved under ~/.hermes/cache/web/".into());
    }
    Some(format!("sub-agents run on the external AI and may only use public web tools, not {tool}"))
}
