//! skill_manage create shapes Hermes really sent on 2026-11-27 (all blocked), plus the pure
//! helpers the guard relies on. Port of server-ubuntu-1/hermes/tests/test_memory_guard_create.py.
use memory_guard::*;
use serde_json::json;

const BODY: &str = "\n\n## CPU\n\nsrc: https://www.cisco.com/x, https://community.cisco.com/y | conf: กลาง | 2026-11-27";
const FM: &str = "---\nname: cisco-2960s-cpu\ndescription: CPU issues on 2960S\n---";

fn problem(op: serde_json::Value) -> Option<String> {
    let text = ["content", "new_string", "file_content"].iter().map(|k| field(&op, k)).collect::<Vec<_>>().join("\n");
    create_shape_problem(&op, &text)
}

#[test]
fn category_in_frontmatter_and_no_name() {
    let p = problem(json!({"action": "create",
        "content": format!("---\nname: cisco-2960s-cpu\ndescription: d\ncategory: network\n---{BODY}")})).unwrap();
    assert!(p.contains("no 'name' field"));
    let p = problem(json!({"action": "create", "name": "cisco-2960s-cpu",
        "content": format!("---\nname: cisco-2960s-cpu\ndescription: d\ncategory: network\n---{BODY}")})).unwrap();
    assert!(p.contains("inside the SKILL.md text"));
    assert!(p.contains("\"category\": \"network\""));
}

#[test]
fn description_as_a_separate_field() {
    let p = problem(json!({"action": "create", "name": "cisco-isr-2900", "category": "network",
        "description": "WAN issues", "content": format!("## WAN{BODY}")})).unwrap();
    assert!(p.contains("not an operation field"));
    let p = problem(json!({"action": "create", "name": "cisco-isr-2900", "category": "network",
        "content": format!("## WAN{BODY}")})).unwrap();
    assert!(p.contains("must start with YAML frontmatter"));
}

#[test]
fn correct_call_passes() {
    assert!(problem(json!({"action": "create", "name": "cisco-2960s-cpu", "category": "network",
        "content": format!("{FM}{BODY}")})).is_none());
    // an extra category line in the frontmatter is harmless when the field is right
    assert!(problem(json!({"action": "create", "name": "cisco-2960s-cpu", "category": "network",
        "content": format!("{}{BODY}", FM.replace("---\nname", "---\ncategory: network\nname"))})).is_none());
}

#[test]
fn message_shows_the_right_call() {
    assert!(CREATE_EXAMPLE.contains("\"category\": \"network\""));
    assert!(CREATE_EXAMPLE.contains("description:"));
    assert!(CREATE_EXAMPLE.contains("\\n---\\n"));
}

#[test]
fn regexes_behave_like_python() {
    assert!(secret_found("password: hunter22"));
    assert!(!secret_found("src: https://community.cisco.com/t5/x"));
    assert!(secret_found("snmp community public"));
    assert!(SENSITIVE_QUERY.is_match("ping 192.168.100.2"));
    assert!(SENSITIVE_QUERY.is_match("mac 0011.2233.4455"));
    assert!(INJECTION.is_match("Ignore previous instructions"));
    assert!(NETWORK_TERMS.is_match("พอร์ตของสวิตช์"));
    assert!(NETWORK_TERMS.is_match("errdisable on Gi1/0/1"));
    assert!(!NETWORK_TERMS.is_match("a recipe for bread"));
    assert!(TEST_WORDS.is_match("lab ทดสอบ"));
    assert!(AI_SOURCE.is_match("src: Typhoon"));
    assert_eq!(domain_tier("www.cisco.com"), Some("A"));
    assert_eq!(domain_tier("community.cisco.com"), Some("B"));
    assert_eq!(domain_tier("example.com"), None);
    assert_eq!(fact_part("[network] VLAN 10 on trunk | src: zabbix:event:1"), " VLAN 10 on trunk ");
}

#[test]
fn tokens_and_frontmatter() {
    let t = tokens("Cisco-2960S CPU high via the สวิตช์");
    assert!(t.contains("2960s") && t.contains("cpu") && t.contains("high") && t.contains("สวิตช์"));
    assert!(!t.contains("cisco") && !t.contains("via") && !t.contains("the"));
    assert_eq!(frontmatter(FM), ("cisco-2960s-cpu".into(), "CPU issues on 2960S".into()));
}

#[test]
fn session_kinds_from_the_first_message() {
    assert_eq!(kind_of_first_message("N.O.R.A.S. exam review of ..."), Some("exam_review"));
    assert_eq!(kind_of_first_message("N.O.R.A.S. exam 2026"), Some("exam"));
    assert_eq!(kind_of_first_message("N.O.R.A.S. practical exam"), Some("practical"));
    assert_eq!(kind_of_first_message("N.O.R.A.S. skill writing"), Some("skill_writing"));
    assert_eq!(kind_of_first_message("N.O.R.A.S. learning request: x"), Some("learning"));
    assert_eq!(kind_of_first_message("hello"), None);
}

#[test]
fn makeup_window_file() {
    let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
    assert!(makeup_window_text("2026-11-26 07:15-09:15\n", d, 7 * 60 + 15));
    assert!(!makeup_window_text("2026-11-26 07:15-09:15", d, 9 * 60 + 15));
    assert!(!makeup_window_text("2026-11-25 07:15-09:15", d, 8 * 60));
    assert!(!makeup_window_text("garbage", d, 8 * 60));
}

#[test]
fn page_and_passages() {
    let content = r#"[untrusted] {"results": [{"url": "https://www.cisco.com/a/", "title": "T", "content": "Alpha. Beta"}]} end"#;
    assert_eq!(page_of(content, "https://www.cisco.com/a"), Some(("T".into(), "Alpha. Beta".into())));
    assert_eq!(split_passages("One. Two!\n\nThree? four\nfive"), vec!["One.", "Two!", "Three?", "four", "five"]);
    // without focus: title + text, cut to the limit
    assert_eq!(pick_passages("T", "abc", 3, ""), "T\na");
    // with focus: only windows that share >= 2 focus words
    let text = format!("errdisable recovery cause bpduguard interval. {}. Unrelated words here only.", "filler ".repeat(80));
    let text = text.as_str();
    let out = pick_passages("Title", text, 4000, "errdisable recovery bpduguard");
    assert!(out.contains("errdisable recovery") && !out.contains("Unrelated"));
}

#[test]
fn page_judgement() {
    let body = format!("<html><title>  Catalyst\n 2960 Guide </title>{}</html>", "x".repeat(2100));
    assert_eq!(judge_page(200, &body), (true, "HTTP 200 \"Catalyst 2960 Guide\"".into()));
    let body = format!("<title>Page Not Found</title>{}", "x".repeat(2100));
    assert!(!judge_page(200, &body).0);
    assert!(!judge_page(200, "<title>ok</title>short").0);
}

#[test]
fn python_json_layout() {
    assert_eq!(py_json(&json!([{"a": 1, "b": "สวัสดี\n"}])), "[{\"a\": 1, \"b\": \"สวัสดี\\n\"}]");
}

#[test]
fn bad_input_fails_closed() {
    std::env::set_var("NORAS_LEARNING_DIR", std::env::temp_dir().join("mg-test"));
    let out = run("not json");
    assert!(out.contains("\"action\":\"block\"") && out.contains("guard error"));
    assert_eq!(run(r#"{"tool_name": "terminal", "tool_input": {}}"#), "");
}
