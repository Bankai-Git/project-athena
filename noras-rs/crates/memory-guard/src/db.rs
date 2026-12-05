//! Databases: psql (service file, read-only) and Hermes' SQLite state.
use super::*;

pub fn psql(service: &str, query: &str, params: &[(&str, &str)]) -> anyhow::Result<Vec<String>> {
    use wait_timeout::ChildExt;
    let mut cmd = Command::new("psql");
    cmd.args(["-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", &format!("service={service}")]);
    for (k, v) in params {
        cmd.args(["-v", &format!("{k}={v}")]);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        .map_err(|e| anyhow::anyhow!("psql: {e}"))?;
    let input = format!("SET default_transaction_read_only = on;\n{query};\n");
    child.stdin.take().unwrap().write_all(input.as_bytes())?;
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let out_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = se.read_to_string(&mut s);
        s
    });
    let status = match child.wait_timeout(Duration::from_secs(10))? {
        Some(s) => s,
        None => {
            let _ = child.kill();
            anyhow::bail!("TimeoutExpired: psql");
        }
    };
    let out = out_t.join().unwrap_or_default();
    let err = err_t.join().unwrap_or_default();
    if !status.success() {
        anyhow::bail!("psql: {}", take_chars(err.trim(), 200));
    }
    Ok(out.lines().filter(|l| !l.is_empty()).map(String::from).collect())
}

pub(crate) fn state() -> R<rusqlite::Connection> {
    let con = rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro", state_db()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )?;
    con.busy_timeout(Duration::from_secs(5))?;
    Ok(con)
}

pub(crate) fn with_parent(con: &rusqlite::Connection, session_id: &str) -> R<Vec<String>> {
    let mut ids = vec![session_id.to_string()];
    let parent: Option<Option<String>> = con
        .query_row("SELECT parent_session_id FROM sessions WHERE id = ?", [session_id], |r| r.get(0))
        .map(Some)
        .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e) })?;
    if let Some(Some(p)) = parent {
        if !p.is_empty() {
            ids.push(p);
        }
    }
    Ok(ids)
}

pub(crate) fn sql_text(r: &rusqlite::Row, i: usize) -> rusqlite::Result<String> {
    use rusqlite::types::ValueRef;
    Ok(match r.get_ref(i)? {
        ValueRef::Null => "None".into(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(t) | ValueRef::Blob(t) => String::from_utf8_lossy(t).to_string(),
    })
}

/// Hosts marked as test/temporary in Zabbix: group name or host name says so.
pub fn test_host_names() -> R<HashSet<String>> {
    let rows = psql(
        "noras_cache",
        "SELECT technical_name || '|' || visible_name || '|' || array_to_string(host_groups, ',') FROM noras_zabbix.hosts",
        &[],
    )?;
    let mut names = HashSet::new();
    for row in rows {
        let mut parts: Vec<&str> = row.split('|').collect();
        parts.resize(3, "");
        let (tech, visible, groups) = (parts[0], parts[1], parts[2]);
        if TEST_WORDS.is_match(&format!("{tech} {visible} {groups}")) {
            names.insert(tech.to_lowercase());
            names.insert(visible.to_lowercase());
        }
    }
    names.retain(|n| !n.is_empty());
    Ok(names)
}

/// Tool output of web/browser tools in this session and its parent (proof of reading).
/// The session, its parent and its delegate_task children (2026-11-30: children read pages for it).
pub(crate) fn with_family(con: &rusqlite::Connection, session_id: &str) -> R<Vec<String>> {
    let mut ids = with_parent(con, session_id)?;
    let mut st = con.prepare("SELECT id FROM sessions WHERE parent_session_id = ?")?;
    let rows = st.query_map([session_id], |r| sql_text(r, 0))?;
    for r in rows {
        let id = r?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// This session, its parent and its children (empty without a session id).
pub fn session_family(session_id: &str) -> R<Vec<String>> {
    if session_id.is_empty() {
        return Ok(Vec::new());
    }
    with_family(&state()?, session_id)
}

/// 2026-12-03 (user decision Q4): only pages that were opened (web_extract, browser_*), never a
/// search result that merely lists a URL.
pub fn session_fetched_text(session_id: &str) -> R<String> {
    if session_id.is_empty() {
        return Ok(String::new());
    }
    let con = state()?;
    let ids = with_family(&con, session_id)?;
    let marks = vec!["?"; ids.len()].join(",");
    // 2026-12-04 (user decision Q10): the tool RESULTS only, and only pages that came back with
    // content; the call arguments used to count, so a URL that failed to load was "read"
    let sql = format!(
        "SELECT tool_name, coalesce(content,'') FROM messages \
         WHERE session_id IN ({marks}) AND (tool_name LIKE 'web_extract%' OR tool_name LIKE 'browser_%')"
    );
    let mut st = con.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(ids.iter()), |r| Ok((sql_text(r, 0)?, sql_text(r, 1)?)))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(pages_read(&out))
}

/// True when the notebook already holds a note with this fact (same words, case/space-insensitive)
/// from one of `sessions` (this session and its family). 2026-12-02 (review): the check ran over
/// the whole 90-day notebook, so a topic learned again in a later session lost its notes there.
pub fn note_already_filed(fact: &str, notebook: &Path, sessions: &[String]) -> bool {
    let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let want = norm(fact);
    if want.is_empty() {
        return false;
    }
    let Ok(text) = fs::read_to_string(notebook) else { return false };
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|r| {
        sessions.iter().any(|s| *s == field(&r, "session_id")) && r.get("operations").and_then(Value::as_array).into_iter().flatten()
            .any(|o| norm(&note_fact(&field(o, "content"))) == want)
    })
}

/// The page evidence stored with every note (what Hermes read when it took the notes).
pub fn notebook_evidence(notebook: &Path) -> String {
    let Ok(text) = fs::read_to_string(notebook) else { return String::new() };
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .flat_map(|r| r.get("evidence").and_then(Value::as_object).cloned().unwrap_or_default().into_iter().map(|(_, v)| v.as_str().unwrap_or("").to_string()))
        .collect::<Vec<_>>().join("\n")
}

/// What Hermes read this session from the web AND from local files/commands. Only for grounding
/// a note's words; whether a URL was really fetched is still decided by `session_fetched_text`
/// alone (a terminal could echo any URL).
pub fn session_read_text(session_id: &str) -> R<String> {
    if session_id.is_empty() {
        return Ok(String::new());
    }
    let con = state()?;
    let ids = with_family(&con, session_id)?;
    let marks = vec!["?"; ids.len()].join(",");
    let sql = format!("SELECT coalesce(content,'') FROM messages WHERE session_id IN ({marks}) \
         AND tool_name IN ('read_file','search_files','terminal','execute_code')");
    let mut st = con.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(ids.iter()), |r| sql_text(r, 0))?;
    let mut out = vec![session_fetched_text(session_id)?];
    for r in rows {
        out.push(r?);
    }
    Ok(out.join("\n"))
}

pub fn domain_tier(host: &str) -> Option<&'static str> {
    let host = host.to_lowercase();
    let hit = |list: &[&str]| list.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if hit(&TIER_B_DOMAINS) {
        Some("B")
    } else if hit(&TIER_A_DOMAINS) {
        Some("A")
    } else {
        None
    }
}

/// True when this session (family) already saved a memory entry pointing to the same skill
/// ("| skill: <name>"); a reworded resend is acknowledged instead of judged again (2026-12-03).
pub fn skill_pointer_saved(content: &str, saved: &Path, sessions: &[String]) -> bool {
    let Some(skill) = SKILL_REF.captures(content).map(|c| c[1].to_string()) else { return false };
    let Ok(text) = fs::read_to_string(saved) else { return false };
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|r| {
        field(&r, "tool") == "memory" && sessions.iter().any(|s| *s == field(&r, "session_id"))
            && r.get("operations").and_then(Value::as_array).into_iter().flatten()
                .any(|o| SKILL_REF.captures(&field(o, "content")).map(|c| c[1] == skill).unwrap_or(false))
    })
}

/// True when this session already called `tool` (its tool_calls name it).
pub fn session_called(session_id: &str, tool: &str) -> R<bool> {
    if session_id.is_empty() {
        return Ok(false);
    }
    let con = state()?;
    let n: i64 = con.query_row("SELECT count(*) FROM messages WHERE session_id = ? AND coalesce(tool_calls,'') LIKE ?",
        rusqlite::params![session_id, format!("%\"{tool}\"%")], |r| r.get(0))?;
    Ok(n > 0)
}
