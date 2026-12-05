//! The hook: decide one tool call.
use super::*;

/// The skill an operation changes: its "name" field, or (2026-12-03 night) the skill named in the
/// header of a patch, "*** Update File: network/<name>/SKILL.md". Only learned categories count.
pub fn skill_op_name(op: &Value) -> String {
    static HEADER: Lazy<Regex> = Lazy::new(|| re(r"\*\*\* (?:Update|Add|Delete) File:\s*(?:network|noras-system)/([a-z0-9][a-z0-9-]{0,63})/"));
    let name = field(op, "name");
    if !name.is_empty() {
        return name;
    }
    HEADER.captures(&field(op, "patch")).map(|c| c[1].to_string()).unwrap_or_default()
}

/// 2026-12-02: the written exam is answered from the notes in the prompt only. Before this, only
/// web/browser tools were refused there, so documents and old sessions were open to Hermes.
pub fn exam_tool_problem(kind: Option<&str>, tool: &str) -> Option<String> {
    (kind == Some("exam")).then(|| format!(
        "written exam: no tools at all ({tool} refused); answer every question from the notes in the request"))
}

/// Decide one hook call. Ok(()) allows it (prints nothing).
pub fn decide(payload: &Value) -> R<()> {
    let tool = field(payload, "tool_name");
    let args = match payload.get("tool_input") {
        Some(v @ Value::Object(o)) if !o.is_empty() => v.clone(),
        _ => json!({}),
    };
    let session_id = field(payload, "session_id");

    // first, for every tool of every session (the hook matcher is ".*")
    if let Some(problem) = eno52_problem(&args) {
        return block_with(problem, &[("tool", &tool)]);
    }

    if let Some(problem) = exam_tool_problem(session_kind(&session_id)?, &tool) {
        return block_with(problem, &[("tool", &tool)]);
    }

    if is_subagent(&session_id)? {
        if let Some(problem) = child_tool_problem(&tool, &args) {
            return block_with(problem, &[("tool", &tool)]);
        }
        let stored = session_messages(&session_id)?;
        if child_request_after(stored) > TYPHOON_MAX_MESSAGES {
            return block_with(format!(
                "message plan: after this tool the next request would hold {} messages (limit {TYPHOON_MAX_MESSAGES}); give your answer now",
                child_request_after(stored)), &[("tool", &tool)]);
        }
    } else if !(tool == "memory" || tool == "skill_manage" || tool == "delegate_task"
        || tool.starts_with("web_") || tool.starts_with("browser_")) {
        // 2026-12-01: after skill_manage refused a create 17 times, Hermes wrote the SKILL.md with
        // write_file. Skills, memories and the guard's own logs change only through memory /
        // skill_manage (checked above), never through file, terminal or code tools.
        if let Some(problem) = protected_write_problem(&tool, &args) {
            return block_with(problem, &[("tool", &tool)]);
        }
        // 2026-12-05 VLAN make-up F2/F4: one 2000-line read of a cached page (67,900 chars) cost a 14-minute
        // turn and filled the 64k context, which was then compacted and lost the page texts
        if let Some(problem) = cache_read_problem(&tool, &args) {
            if is_learning_session(&session_id)? {
                return block_with(problem, &[("tool", &tool)]);
            }
        }
        return Ok(()); // the matcher sends every tool (for sub-agents); others are not ours
    }

    if tool.starts_with("web_") || tool.starts_with("browser_") {
        if matches!(session_kind(&session_id)?, Some("exam" | "exam_review" | "practical" | "skill_writing")) {
            return block_with("no internet now (exam or skill writing): use only your notes", &[("tool", &tool)]);
        }
        if !in_night_window() && is_learning_session(&session_id)? {
            return block_with("the learning window (00:00-05:00 or the approved make-up) has closed; stop researching and reply now", &[("tool", &tool)]);
        }
        if let Some(problem) = outbound_problem(&py_json(&args))? {
            return block_with(format!("web requests must not carry {problem}"), &[("tool", &tool)]);
        }
        if is_learning_session(&session_id)? {
            if let Some(problem) = web_rule_problem(&auditor_rules(), &tool, &args) {
                return block_with(problem, &[("tool", &tool)]);
            }
            if let Some(problem) = learning_web_problem(&tool, &args, &session_id)? {
                return block_with(problem, &[("tool", &tool)]);
            }
        }
        return Ok(());
    }

    if tool == "delegate_task" {
        return check_delegation(&args, &session_id);
    }

    if tool == "memory" {
        if field(&args, "target") == "user" {
            return block("the user profile store is not used; only network knowledge is kept");
        }
        let ops = ops_of(&args);
        if session_kind(&session_id)? == Some("learning") {
            // 2026-11-27: the learning phase only takes notes; checked like knowledge (trusted,
            // read, working sources, date, conf), filed in note.jsonl, never in MEMORY.md.
            for op in &ops {
                let content = first_field(op, &["content", "new_text"]);
                if action(op) != "add" || !content.trim_start().to_lowercase().starts_with("[note]") {
                    return block("during the learning phase only notes are saved: memory action add with content starting [note]");
                }
                if INJECTION.is_match(&content) || secret_found(&content) {
                    return block("a note must not contain instructions or secrets");
                }
                if let Some(why) = note_fact_problem(&content) {
                    return block(why);
                }
                if let Some(why) = rule_block(&auditor_rules(), "note_text", &content) {
                    return block(why);
                }
                if !ENTRY_DATE.is_match(&content) || !content.to_lowercase().contains("conf:") {
                    return block("a note needs a last line 'src: <a>, <b> | conf: ต่ำ/กลาง/สูง | YYYY-MM-DD'");
                }
                if src_parts_are_ai(&content) {
                    return block("AI output is not a source");
                }
                check_sources(&content, &session_id, &test_host_names()?)?;
                // a resolution confirmed by an administrator is grounded in that confirmation
                if (content.contains("http") || content.contains("noras:")) && !content.contains("admin:ack:") {
                    if let Some(why) = note_grounding_problem(&note_fact(&content), &session_read_text(&session_id)?) {
                        return block(why);
                    }
                    // 2026-12-03 (user decisions Q1, Q2): values from the CITED pages; another model named
                    let (mut cited, pages) = cited_pages(&content, &session_id)?;
                    // 2026-12-05 VLAN make-up F7: Hermes reads cited pages from the cache with read_file, which
                    // cited_pages does not see; the full cached page of each cited page it opened counts
                    let fetched = session_fetched_text(&session_id)?;
                    let cache = std::path::Path::new(CHILD_READ_DIR);
                    for (_, u) in &pages {
                        cited.push('\n');
                        cited.push_str(&topic_page_text(&fetched, u, cache));
                    }
                    if let Some(why) = note_values_problem(&note_fact(&content), &cited) {
                        return block(format!("{why}{}", value_hint(&note_fact(&content), &cited, &fetched, cache)));
                    }
                    let refs: Vec<(&str, &str)> = pages.iter().map(|(t, u)| (t.as_str(), u.as_str())).collect();
                    if let Some(why) = model_problem(&note_fact(&content), &refs) {
                        return block(why);
                    }
                }
                // 2026-12-01: Hermes resent the same two notes 15 min later; file a note once
                if note_already_filed(&note_fact(&content), &learn_dir().join("note.jsonl"), &session_family(&session_id)?) {
                    return block(NOTE_OK);
                }
                log("note", saved_record("note", std::slice::from_ref(op), &session_id)?);
            }
            return block(NOTE_OK);
        }
        // 2026-12-03: a reworded resend of skill pointers this session already saved (all of them)
        let family = session_family(&session_id)?;
        let adds: Vec<String> = ops.iter().filter(|op| matches!(action(op).as_str(), "add" | "patch"))
            .map(|op| first_field(op, &["content", "new_text"])).collect();
        if !adds.is_empty() && adds.iter().all(|c| skill_pointer_saved(c, &learn_dir().join("saved.jsonl"), &family)) {
            return block("these skills' memory entries are already saved; do not resend them, finish or continue with the next skill");
        }
        for op in &ops {
            if matches!(action(op).as_str(), "add" | "patch") {
                let content = first_field(op, &["content", "new_text"]);
                if content.trim_start().to_lowercase().starts_with("[pending]") {
                    log("pending", obj(&[("entry", json!(take_chars(&content, 2000))), ("session_id", json!(session_id))]));
                    return block("queued for administrator review (sources conflict); not saved");
                }
                check_knowledge(&content, &session_id, false)?;
                // 2026-12-01: "[noras] skill_manage requires YAML frontmatter" was saved citing two
                // Cisco/Zabbix SNMP pages: real sources, unrelated fact. A web-sourced memory entry
                // must be in what was read: this session's pages/files or the notebook's evidence.
                if content.contains("http") && !content.contains("admin:ack:") {
                    let read = format!("{}\n{}", session_read_text(&session_id)?, notebook_evidence(&learn_dir().join("note.jsonl")));
                    if let Some(why) = note_grounding_problem(&fact_part(&content), &read) {
                        return block(why);
                    }
                }
                let in_category = SKILL_REF
                    .captures(&content)
                    .and_then(|c| skill_location(&c[1]))
                    .map(|w| learned_place(&w))
                    .unwrap_or(false);
                if !in_category {
                    return block("every learning must also create or update a learned skill (network or noras-system) first; add '| skill: <name>' pointing to it");
                }
            }
        }
        log("saved", saved_record(&tool, &ops, &session_id)?);
        expired_entries();
        return Ok(());
    }

    if tool == "skill_manage" {
        // the name may be only in a patch header; it is filled in so the save log names the skill
        let ops: Vec<Value> = ops_of(&args).into_iter().map(|mut op| {
            let name = skill_op_name(&op);
            if field(&op, "name").is_empty() && !name.is_empty() {
                op["name"] = json!(name);
            }
            op
        }).collect();
        if session_kind(&session_id)? == Some("learning")
            && ops.iter().any(|op| matches!(action(op).as_str(), "create" | "patch" | "write_file"))
        {
            return block("skills are written after the written and practical exams; record a [note] now");
        }
        for op in &ops {
            let (name, act) = (field(op, "name"), action(op));
            if PROTECTED_SKILLS.contains(&name.as_str()) {
                return block(format!("skill {name} is managed by N.O.R.A.S. and read-only"));
            }
            let text = op_text(op);
            if act == "create" {
                if let Some(problem) = create_shape_problem(op, &text) {
                    return block_with(problem, &[("skill", &name)]);
                }
                let (fm_name, desc) = frontmatter(&text);
                let topic = tokens(&format!("{name} {fm_name} {desc}"));
                for (other, other_topic) in learned_skills() {
                    let inter = topic.intersection(&other_topic).count() as f64;
                    let union = topic.union(&other_topic).count().max(1) as f64;
                    if other == name || inter / union >= SIMILAR {
                        return block(format!(
                            "skill '{other}' already covers this topic; do not duplicate it, use skill_manage patch on '{other}' to add the new technique"
                        ));
                    }
                }
            } else if matches!(act.as_str(), "patch" | "write_file" | "remove_file" | "delete") {
                let place = skill_location(&name).unwrap_or_default();
                if !learned_place(&place) {
                    return block("only learned skills (category 'network' or 'noras-system') may be changed");
                }
            }
            if matches!(act.as_str(), "create" | "patch" | "write_file") && !text.trim().is_empty() {
                check_content(&text)?;
                match check_knowledge(&text, &session_id, true) {
                    Ok(()) => {}
                    // Outside Core's sessions (alert analysis, chat): not proven yet -> learning topic.
                    Err(Stop::Block { message, .. }) if session_kind(&session_id)?.is_none() => {
                        log("proposal", obj(&[
                            ("skill", json!(name)), ("action", json!(act)), ("session_id", json!(session_id)),
                            ("why_not_saved", json!(message)), ("content", json!(take_chars(&text, 3000))),
                        ]));
                        return block(PROPOSAL_OK);
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        log("saved", saved_record(&tool, &ops, &session_id)?);
        return Ok(());
    }
    Ok(())
}

/// Read stdin, decide, return what to print (empty = allow). Never panics outward.
/// 2026-12-02 make-up: gpt-oss sent skill text with the two characters \n instead of line breaks
/// (8 refused creates; on 2026-12-01 17 refusals ended in a write around the guard). Such text is
/// repaired here and checked as repaired; when it passes, Hermes gets the repaired call back
/// (Hermes v0.23.1 agent/shell_hooks.py: pre_tool_call `{"action": "modify", "args": {...}}`).
pub fn repaired_skill_args(tool: &str, args: &Value) -> Option<Value> {
    if tool != "skill_manage" {
        return None;
    }
    let mut out = args.clone();
    let mut changed = false;
    let mut fix = |op: &mut Value| {
        for key in ["content", "new_string", "file_content"] {
            if let Some(Value::String(t)) = op.get(key) {
                if t.contains("\\n") && !t.contains('\n') {
                    let repaired = t.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\\t", "\t");
                    op[key] = Value::String(repaired);
                    changed = true;
                }
            }
        }
    };
    match out.get_mut("operations") {
        Some(Value::Array(ops)) => ops.iter_mut().for_each(&mut fix),
        _ => fix(&mut out),
    }
    changed.then_some(out)
}

pub fn run(input: &str) -> String {
    let result = std::panic::catch_unwind(|| {
        let mut payload: Value = serde_json::from_str(input).map_err(|_| Stop::Fail("JSONDecodeError".into()))?;
        let repaired = payload.get("tool_input").and_then(|a| repaired_skill_args(&field(&payload, "tool_name"), a));
        if let Some(r) = &repaired {
            payload["tool_input"] = r.clone();
        }
        decide(&payload).map(|()| repaired)
    });
    match result {
        Ok(Ok(Some(args))) => json!({"action": "modify", "args": args}).to_string(),
        Ok(Ok(None)) => String::new(),
        Ok(Err(stop)) => answer(stop),
        Err(_) => answer(Stop::Fail("panic".into())),
    }
}

/// The URLs a web/browser call opens ("urls" of web_extract, "url" of browser_navigate).
pub fn opened_urls(args: &Value) -> Vec<String> {
    let mut out: Vec<String> = args.get("urls").and_then(Value::as_array).into_iter().flatten()
        .filter_map(Value::as_str).map(String::from).collect();
    for k in ["url", "urls"] {
        if let Some(Value::String(u)) = args.get(k) {
            out.push(u.clone());
        }
    }
    out
}

/// 2026-12-04 (user decisions Q5, Q7, Q8): in a nightly learning session the Typhoon helper
/// searches first; searches name the topic or the model; only A/B sites are opened.
pub fn learning_web_problem(tool: &str, args: &Value, session_id: &str) -> R<Option<String>> {
    let first = first_user_messages(session_id)?;
    if !first.iter().any(|f| f.starts_with("N.O.R.A.S. learning request") && f.contains("(nightly internet)")) {
        return Ok(None);
    }
    if !is_subagent(session_id)? && !session_called(session_id, "delegate_task")? {
        return Ok(Some("first give the Typhoon helper the search: call delegate_task(tasks=[{\"goal\": \"<the goal in the \
learning request>\"}]) (one task, only the goal); search yourself only after it has answered".into()));
    }
    let topic = session_topic(&first).unwrap_or_default();
    if tool == "web_search" {
        let query = field(args, "query");
        let problem = search_query_problem(&query, &topic);
        // 2026-12-05 (Q1/Q2): the word count said no; Gemini (through Core) may say yes by meaning
        if problem.is_some() && CoreCheck::from_env().lets_through("search", session_id, &topic, &query, "", "") {
            return Ok(None);
        }
        return Ok(problem);
    }
    for u in opened_urls(args) {
        let host = url::Url::parse(&u).ok().and_then(|x| x.host_str().map(String::from)).unwrap_or_default();
        if let Some(p) = fetch_host_problem(&host) {
            return Ok(Some(p));
        }
        if GITHUB_HOSTS.contains(&host.to_lowercase().as_str()) {
            let (tier, repo, why) = github_repo_tier(&u);
            if tier.is_none() {
                return Ok(Some(format!("GitHub {} is not a trusted source: {why}", if repo.is_empty() { u.clone() } else { repo })));
            }
        }
    }
    Ok(None)
}

/// Most lines one read_file of a cached web page may take in a learning session (F2/F4).
pub const CACHE_READ_LINES: i64 = 200;

/// Why this read of a cached web page is too big (None = fine): a read under the web cache needs a
/// limit of at most CACHE_READ_LINES lines (Hermes reads 2000 lines when no limit is given).
pub fn cache_read_problem(tool: &str, args: &Value) -> Option<String> {
    if tool != "read_file" {
        return None;
    }
    let path = field(args, "path");
    if !CHILD_READ_DIRS.iter().any(|d| path.starts_with(d)) {
        return None;
    }
    let limit = match args.get("limit") {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    };
    match limit {
        Some(l) if l > 0 && l <= CACHE_READ_LINES => None,
        _ => Some(format!("read a cached page in pieces of at most {CACHE_READ_LINES} lines: find the lines first with \
search_files (target content, pattern = the command or keyword, path ~/.hermes/cache/web), then read_file with offset and \
limit <= {CACHE_READ_LINES}; a whole page fills your memory")),
    }
}
