//! 2026-12-02 (watch before the night session): in the written exam the guard blocked only web and
//! browser tools, so Hermes could open N.O.R.A.S. documents (terminal, read_file, search_files) or
//! the web pages of earlier sessions (session_search) instead of answering from its notes.
use memory_guard::exam_tool_problem;

#[test]
fn the_written_exam_allows_no_tool_at_all() {
    for t in ["terminal", "read_file", "search_files", "session_search", "execute_code", "process",
              "memory", "skill_manage", "skills_list", "skill_view", "delegate_task", "web_search", "browser_navigate"] {
        assert!(exam_tool_problem(Some("exam"), t).is_some(), "{t}");
    }
}

#[test]
fn other_sessions_keep_their_tools() {
    // the practical exam needs the terminal (device CLI through hermes-tools /exam/cli)
    assert!(exam_tool_problem(Some("practical"), "terminal").is_none());
    assert!(exam_tool_problem(Some("learning"), "read_file").is_none());
    assert!(exam_tool_problem(Some("skill_writing"), "skill_manage").is_none());
    assert!(exam_tool_problem(None, "terminal").is_none());
}
