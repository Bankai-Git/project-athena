//! Outbound text and sub-agents (delegate_task).
use super::*;

/// What in text bound for the outside (web requests, Typhoon sub-agents) must not leave the host.
pub(crate) fn outbound_problem(blob: &str) -> R<Option<&'static str>> {
    if SENSITIVE_QUERY.is_match(blob) || secret_found(blob) {
        return Ok(Some("IP/MAC addresses or secrets"));
    }
    let mut hosts = test_host_names()?;
    hosts.extend(psql("noras_cache", "SELECT technical_name FROM noras_zabbix.hosts", &[])?.into_iter().map(|r| r.to_lowercase()));
    let low = blob.to_lowercase();
    if hosts.iter().any(|h| !h.is_empty() && clen(h) > 3 && low.contains(h.as_str())) {
        return Ok(Some("internal host names"));
    }
    Ok(None)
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
        let ts = str_list(task.get("toolsets")).or_else(|| top.clone()).unwrap_or_default();
        let wrong: Vec<&String> = ts.iter().filter(|t| !DELEGATE_TOOLSETS.contains(&t.as_str())).collect();
        if ts.is_empty() || !wrong.is_empty() {
            let what = if ts.is_empty() { "no toolsets (it would inherit every tool)".to_string() } else { format!("toolsets {wrong:?}") };
            return Some(format!(
                "sub-agent {} has {what}; sub-agents run on the external AI and may use only toolsets [\"web\"]. \
Call delegate_task(goal=..., context=..., toolsets=[\"web\"]) and give them public facts only (no host data)", n + 1));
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
        return block("the learning window (01:00-05:00) has closed; stop researching and reply now");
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
        if clean && path.starts_with(CHILD_READ_DIR) {
            return None;
        }
        return Some(format!("a sub-agent may only read fetched web pages under {CHILD_READ_DIR}"));
    }
    Some(format!("sub-agents run on the external AI and may only use public web tools, not {tool}"))
}
