//! Knowledge content, skill shape and the saved record.
use super::*;

/// The content rules that no proposal may break either: no instructions, secrets, test data,
/// and network knowledge only.
pub fn check_content(text: &str) -> R<()> {
    if INJECTION.is_match(text) {
        return block("text looks like an instruction or command, not knowledge");
    }
    if secret_found(text) {
        return block("text contains a secret (password, key, token, community)");
    }
    let fact = fact_part(text);
    if !NETWORK_TERMS.is_match(&fact) && !NORAS_TERMS.is_match(&fact) {
        return block("only network or N.O.R.A.S. system knowledge may be saved");
    }
    let test_hosts = test_host_names()?;
    let lowered = text.to_lowercase();
    if TEST_WORDS.is_match(text) || test_hosts.iter().any(|h| !h.is_empty() && lowered.contains(h.as_str())) {
        return block("test or temporary data must not be saved");
    }
    Ok(())
}

pub fn check_knowledge(text: &str, session_id: &str, skill: bool) -> R<()> {
    check_content(text)?;
    let test_hosts = test_host_names()?;
    let lowered = text.to_lowercase();
    if !skill && !lowered.trim_start().starts_with("[network]") && !lowered.trim_start().starts_with("[noras]") {
        return block("memory entries must start with [network] or [noras] (see skill noras-learning-policy)");
    }
    if !ENTRY_DATE.is_match(text) || !lowered.contains("conf:") {
        return block("entries need a date (YYYY-MM-DD) and conf: ต่ำ/กลาง/สูง");
    }
    if src_parts_are_ai(text) {
        return block("AI output is not a source");
    }
    check_sources(text, session_id, &test_hosts)
}

pub const CREATE_EXAMPLE: &str = concat!(
    r#"skill_manage(operations=[{"action": "create", "name": "cisco-2960s-cpu-high", "#,
    r#""category": "network", "content": "---\nname: cisco-2960s-cpu-high\n"#,
    r#"description: One line on what the skill covers\n---\n\n## Section\n...\n"#,
    r#"src: <url 1>, <url 2> | conf: กลาง | YYYY-MM-DD"}])"#
);

/// Why a skill_manage create has the wrong SHAPE (None = shape is fine).
///
/// 2026-11-27: the night lost every skill because gpt-oss put `category: network` inside the
/// SKILL.md frontmatter, left out `name`, then moved `description` out of the frontmatter;
/// a bare "must have category" made it retry the same mistake 25 times. Say exactly what
/// is wrong and show the right call.
pub fn create_shape_problem(op: &Value, text: &str) -> Option<String> {
    if text.contains("\\n") && !text.contains('\n') {
        return Some("the content has the two characters \\n instead of real line breaks (the JSON was escaped twice); \
send the SKILL.md text with real newlines, starting with ---, then name:, description:, ---".into());
    }
    static CATEGORY_LINE: Lazy<Regex> = Lazy::new(|| re(r"(?mi)^category:\s*\S"));
    let fix = format!(" Correct call: {CREATE_EXAMPLE}");
    if field(op, "name").trim().is_empty() {
        return Some(format!(
            "the create operation has no 'name' field: set \"name\" to the skill slug (same as name: in the frontmatter).{fix}"
        ));
    }
    if !LEARNED_CATEGORIES.contains(&field(op, "category").as_str()) {
        if CATEGORY_LINE.is_match(text) {
            return Some(format!(
                "'category: {c}' is written inside the SKILL.md text; it must be the operation's own field \
                 \"category\": \"{c}\" (next to \"name\" and \"content\"), not a frontmatter line.{fix}",
                c = LEARNED_CATEGORY
            ));
        }
        return Some(format!(
            "learned skills must be created with the operation field \"category\": \"{LEARNED_CATEGORY}\".{fix}"
        ));
    }
    let (_, desc) = frontmatter(text);
    if !text.trim_start().starts_with("---") || desc.is_empty() {
        if !field(op, "description").is_empty() {
            return Some(format!(
                "\"description\" is not an operation field: put 'description: ...' inside the YAML frontmatter \
                 at the top of content (between the two --- lines).{fix}"
            ));
        }
        return Some(format!(
            "content must start with YAML frontmatter (---, name:, description:, ---) and the description must be in it.{fix}"
        ));
    }
    None
}

pub(crate) fn op_text(op: &Value) -> String {
    ["content", "new_string", "file_content"].iter().map(|k| field(op, k)).collect::<Vec<_>>().join("\n")
}

pub fn saved_record(tool: &str, ops: &[Value], session_id: &str) -> R<Map<String, Value>> {
    let text = py_json(&Value::Array(ops.to_vec()));
    let urls: BTreeSet<String> = URL.find_iter(&text).map(|m| m.as_str().trim_end_matches('/').to_string()).collect();
    let mut skills: BTreeSet<String> = ops.iter().map(|o| field(o, "name")).filter(|n| !n.is_empty()).collect();
    skills.extend(SKILL_REF.captures_iter(&text).map(|c| c[1].to_string()));
    let internal: BTreeSet<String> = INTERNAL_SRC.find_iter(&text).map(|m| m.as_str().to_string()).collect();
    let mut evidence = Map::new();
    for u in &urls {
        evidence.insert(u.clone(), Value::String(evidence_for(u, EVIDENCE_CHARS, &text)?));
    }
    // 2026-12-02 (review): N.O.R.A.S. notes had no evidence, so Typhoon could certify none
    for s in internal.iter().filter(|s| s.starts_with("noras:")) {
        let ev = noras_evidence(s, session_id, &text)?;
        if !ev.is_empty() {
            evidence.insert(s.clone(), Value::String(ev));
        }
    }
    let sources: Vec<Value> = urls.iter().chain(internal.iter()).map(|s| Value::String(s.clone())).collect();
    Ok(obj(&[
        ("tool", json!(tool)),
        ("operations", Value::Array(ops.to_vec())),
        ("session_id", json!(session_id)),
        ("session_kind", json!(session_kind(session_id)?)),
        ("skills", json!(skills.into_iter().collect::<Vec<_>>())),
        ("sources", Value::Array(sources)),
        ("evidence", Value::Object(evidence)),
    ]))
}

/// Report memory entries older than MAX_AGE_DAYS for re-verification (no auto-delete).
pub(crate) fn expired_entries() {
    let Ok(text) = fs::read_to_string(memory_file()) else { return };
    let today = Local::now().date_naive();
    for entry in text.split("\n§\n") {
        if let Some(c) = ENTRY_DATE.captures(entry) {
            if let Ok(d) = NaiveDate::parse_from_str(&c[1], "%Y-%m-%d") {
                if (today - d).num_days() > MAX_AGE_DAYS {
                    log("expired", obj(&[("entry", json!(take_chars(entry, 300)))]));
                }
            }
        }
    }
}

pub(crate) fn ops_of(args: &Value) -> Vec<Value> {
    match args.get("operations") {
        Some(Value::Array(a)) if !a.is_empty() => a.clone(),
        _ => vec![args.clone()],
    }
}
