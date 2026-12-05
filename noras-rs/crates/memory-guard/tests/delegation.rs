//! 2026-11-30: delegate_task children run on Typhoon, so every child must use toolsets ["web"] only.
use memory_guard::delegation_toolset_problem;
use serde_json::json;

#[test]
fn web_only_passes() {
    assert!(delegation_toolset_problem(&json!({"goal": "g", "toolsets": ["web"]})).is_none());
    assert!(delegation_toolset_problem(&json!({"tasks": [{"goal": "a", "toolsets": ["web"]}, {"goal": "b"}], "toolsets": ["web"]})).is_none());
}

#[test]
fn wider_toolsets_block() {
    // 2026-12-05 F1: no toolsets is fine (Hermes v0.23 has no toolsets argument; child_tool_problem keeps
    // every sub-agent to web tools)
    assert!(delegation_toolset_problem(&json!({"goal": "g"})).is_none());
    let p = delegation_toolset_problem(&json!({"goal": "g", "toolsets": ["web", "terminal"]})).unwrap();
    assert!(p.contains("terminal"));
    let p = delegation_toolset_problem(&json!({"tasks": [{"goal": "a", "toolsets": ["web"]}, {"goal": "b", "toolsets": ["file"]}]})).unwrap();
    assert!(p.starts_with("sub-agent 2"));
    assert!(delegation_toolset_problem(&json!({"tasks": [{"goal": "a"}]})).is_none());
}

#[test]
fn child_tools() {
    use memory_guard::child_tool_problem;
    assert!(child_tool_problem("web_search", &json!({})).is_none());
    assert!(child_tool_problem("browser_exec", &json!({})).is_none());
    assert!(child_tool_problem("read_file", &json!({"path": "/opt/data/cache/web/www.cisco.com-f514fe92c6.md"})).is_none());
    assert!(child_tool_problem("read_file", &json!({"path": "/opt/data/.env"})).is_some());
    assert!(child_tool_problem("read_file", &json!({"path": "/opt/data/cache/web/../../.env"})).is_some());
    for t in ["execute_code", "terminal", "write_file", "memory", "skill_manage", "tool_call", "delegate_task", "session_search"] {
        assert!(child_tool_problem(t, &json!({})).is_some(), "{t}");
    }
}

#[test]
fn child_message_plan() {
    use memory_guard::*;
    assert_eq!(child_planned_messages(CHILD_PLAN_TURNS), 33); // measured live 2026-11-30: 33
    assert!(child_request_after(2 * CHILD_PLAN_TURNS) <= TYPHOON_MAX_MESSAGES);
    assert!(child_request_after(47) > TYPHOON_MAX_MESSAGES);
}
