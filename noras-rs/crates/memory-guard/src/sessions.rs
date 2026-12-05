//! Sessions: kinds, family, what was read.
use super::*;

pub const SESSION_KINDS: [(&str, &str); 6] = [
    // 2026-12-01: admin-confirmed resolutions are learned between the sessions (not "learning")
    ("N.O.R.A.S. resolution learning", "resolution"),
    ("N.O.R.A.S. exam review", "exam_review"),
    ("N.O.R.A.S. practical exam", "practical"),
    ("N.O.R.A.S. exam", "exam"),
    ("N.O.R.A.S. skill writing", "skill_writing"),
    ("N.O.R.A.S. learning request", "learning"),
];
/// 2026-11-30 (user decision): delegate_task children run on the external AI (Typhoon), so they
/// may only use public web tools; nothing from the host is given to them.
pub const DELEGATE_TOOLSETS: [&str; 1] = ["web"];
/// Hermes still hands a child read_file, browser and execute_code (seen 2026-11-30), so the guard
/// checks EVERY tool a sub-agent calls: public web only, and read_file only for Hermes' own cache
/// of fetched pages. Anything else could read host data and send it to the external AI.
pub const CHILD_TOOLS: [&str; 2] = ["web_search", "web_extract"];
pub const CHILD_READ_DIR: &str = "/opt/data/cache/web/";
/// Where fetched pages are for file tools that run in hermes-sandbox (terminal backend ssh;
/// found 2026-12-04 20:50: the helper's reads under CHILD_READ_DIR were all "File not found").
pub const CHILD_READ_DIRS: [&str; 3] = [CHILD_READ_DIR, "~/.hermes/cache/web/", "/home/sandbox/.hermes/cache/web/"];
/// Message plan of a sub-agent's requests to Typhoon (user rule 2026-11-30: plan to stay within 50,
/// do not cut at 50). Config makes it hold by construction: one tool per turn
/// (`delegation.request_overrides.parallel_tool_calls: false`) and `delegation.max_iterations: 15`,
/// so the largest request is 1 system + 1 task + 2 x 15 + 1 = 33 messages. Measured 2026-11-30 and
/// read in Hermes' source: a turn whose stream breaks adds assistant placeholder + user correction
/// (2, and it uses a turn), the iteration-budget notice goes inside a tool result (0), and at the
/// end Hermes adds one "maximum iterations, answer now" user message (1). verify-on-stop is off,
/// there is no pre_verify hook and children have no kanban, so no stop-gate nudges. The guard
/// checks the PREDICTED next request before each tool runs: system + stored + this turn
/// (assistant + result) + that final notice must stay within the limit.
pub const TYPHOON_MAX_MESSAGES: i64 = 50;
pub const CHILD_PLAN_TURNS: i64 = 15;
pub const fn child_planned_messages(turns: i64) -> i64 {
    3 + 2 * turns
}
const _: () = assert!(child_planned_messages(CHILD_PLAN_TURNS) <= TYPHOON_MAX_MESSAGES);
pub fn child_request_after(stored: i64) -> i64 {
    1 + stored + 2 + 1
}

pub(crate) fn session_messages(session_id: &str) -> R<i64> {
    let con = state()?;
    Ok(con.query_row("SELECT count(*) FROM messages WHERE session_id = ?", [session_id], |r| r.get(0))?)
}
/// 2026-11-30 (user decision): outside the learning flow a skill backed by an administrator-confirmed
/// resolution is saved at once; anything else Hermes wants to write becomes a proposal that Core
/// queues as a learning topic (notes -> exams -> Typhoon certification -> skill writing).
pub const PROPOSAL_OK: &str = "skill proposal recorded: N.O.R.A.S. queues it as a learning topic for the next \
learning session, where it is verified and written. This is success: do not resend it; continue your task.";
pub const NOTE_OK: &str = "note recorded in the N.O.R.A.S. notebook (not in memory). This is success: do not \
resend it; continue with the next note or finish.";

pub fn kind_of_first_message(first: &str) -> Option<&'static str> {
    SESSION_KINDS.iter().find(|(prefix, _)| first.starts_with(prefix)).map(|(_, k)| *k)
}

pub(crate) fn first_user_messages(session_id: &str) -> R<Vec<String>> {
    let con = state()?;
    let mut out = Vec::new();
    for sid in with_parent(&con, session_id)? {
        let first = con
            .query_row(
                "SELECT content FROM messages WHERE session_id = ? AND role = 'user' ORDER BY id LIMIT 1",
                [&sid],
                |r| sql_text(r, 0),
            )
            .map(Some)
            .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e) })?;
        if let Some(f) = first {
            out.push(f);
        }
    }
    Ok(out)
}

/// learning / exam / exam_review / practical / skill_writing, from the first user message Core sent.
pub fn session_kind(session_id: &str) -> R<Option<&'static str>> {
    if session_id.is_empty() {
        return Ok(None);
    }
    Ok(first_user_messages(session_id)?.iter().find_map(|f| kind_of_first_message(f)))
}

/// Sessions started by Core's learning jobs begin with "N.O.R.A.S. learning request".
pub fn is_learning_session(session_id: &str) -> R<bool> {
    if session_id.is_empty() {
        return Ok(false);
    }
    Ok(first_user_messages(session_id)?.iter().any(|f| f.starts_with("N.O.R.A.S. learning request")))
}
