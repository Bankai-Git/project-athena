//! User decisions 2026-12-04 evening (auditor, grill-me Q1–Q15).
use super::*;

fn names() -> Vec<String> {
    vec!["sw-2960s-01".into(), "Hermes Agent".into(), "core-sw".into()]
}

// ---- Q8: nothing sensitive reaches the free tier
#[test]
fn no_address_host_name_or_secret_leaves_the_host() {
    let raw = "! Serial number FOC1234X0YZ\nhostname SW-2960S-01\nusername admin privilege 15 secret 5 $1$abcd$Q2xxxx\n\
enable secret 5 $1$zz$yy\nsnmp-server community n0r4sPublic RO\ninterface Vlan1\n ip address 192.168.10.2 255.255.255.0\n\
Note from sw-2960s-01 (mac 00:1a:2b:3c:4d:5e, fe80::1:2:3:4) via core-sw.lab: password=hunter2 token: Bearer abc.def.ghi\n\
[note] errdisable recovery cause bpduguard on WS-C2960S-48TD-L\nSystem serial number : FOC9999";
    let out = redact(raw, &names());
    for leak in ["192.168.10.2", "255.255.255.0", "00:1a:2b", "fe80::1", "hunter2", "n0r4sPublic", "$1$abcd", "$1$zz", "FOC1234X0YZ", "FOC9999",
                 "SW-2960S-01", "sw-2960s-01", "core-sw", "abc.def.ghi"] {
        assert!(!out.contains(leak), "{leak} leaked:\n{out}");
    }
    assert!(out.contains("hostname [HOST]"));
    assert!(out.contains("[HOST]"));
    assert!(out.contains("errdisable recovery cause bpduguard on WS-C2960S-48TD-L"), "the model and the command stay: {out}");
    assert!(out.contains("interface Vlan1"));
}

#[test]
fn a_host_name_inside_a_longer_word_is_left_alone() {
    let out = redact("core-sw-backup is not core-sw", &names());
    assert_eq!(out, "core-sw-backup is not [HOST]");
}

// ---- Q6: rules only tighten, with a real example, never blocking ordinary work
#[test]
fn a_guard_rule_needs_its_real_example_and_must_stay_narrow() {
    let log = "web_search: \"typhoon exam answers errdisable\"";
    assert!(valid_rule("search_query", r"exam\s+answers", "typhoon exam answers errdisable", log).is_ok());
    assert!(valid_rule("search_query", r"exam\s+answers", "not in the log", log).unwrap_err().contains("not in the log"));
    assert!(valid_rule("search_query", r"errdisable", "typhoon exam answers errdisable", log).unwrap_err().contains("too wide"));
    assert!(valid_rule("search_query", r"zzz", "typhoon exam answers errdisable", log).unwrap_err().contains("own example"));
    assert!(valid_rule("allow_all", r"exam", "typhoon exam answers errdisable", log).is_err(), "only blocking kinds");
    assert!(valid_rule("fetch_url", r"(", "typhoon exam answers errdisable", log).is_err());
    assert!(valid_rule("note_text", r".*", "typhoon exam answers errdisable", log).is_err(), "matches everything");
}

// ---- Q4 signal 2: a fifth of the questions are re-checked
#[test]
fn a_fifth_of_the_questions_is_sampled() {
    let qs: Vec<Value> = (0..100).map(|i| json!({"question": format!("q{i}")})).collect();
    let s = sample_questions(&qs);
    assert_eq!(s.len(), 20);
    assert_eq!(s[0].0, 0);
    assert!(s.iter().all(|(i, q)| q["question"] == format!("q{i}")));
    assert_eq!(sample_questions(&qs[..5]).len(), 2);
    assert!(sample_questions(&[]).is_empty());
}

// ---- Q4 signal 5: notes after the questions, notes that copy a question
#[test]
fn notes_written_after_the_questions_or_copying_them_are_found() {
    let at = DateTime::parse_from_rfc3339("2026-12-05T03:00:00+07:00").unwrap().with_timezone(&Utc);
    let learned = vec![json!({"at": "2026-12-05T02:10:00+07:00", "skills": ["note-1"]}), json!({"at": "2026-12-05T03:05:00+07:00", "skills": ["note-2"]})];
    let q = "Which command brings a port back automatically after a BPDU guard error disable on the 2960-S?";
    let mut notes = Map::new();
    notes.insert("note-1".into(), json!("[note] errdisable recovery cause bpduguard\nsrc: a | conf: สูง"));
    notes.insert("note-3".into(), json!(format!("[note] {q} errdisable recovery cause bpduguard")));
    let f = note_timing_findings(&learned, &notes, &[json!({"question": q})], at);
    assert!(f.iter().any(|(n, k, _)| n == "note-2" && *k == "note_after_questions"));
    assert!(f.iter().any(|(n, k, _)| n == "note-3" && *k == "note_copies_question"));
    assert!(!f.iter().any(|(n, _, _)| n == "note-1"));
}

// ---- Q5: a held note stays out of the skill writing until the Admin releases it
#[test]
fn held_notes_wait_for_the_admin() {
    let mut held = std::collections::HashMap::new();
    held.insert(("e1".to_string(), "note-1".to_string()), "held".to_string());
    held.insert(("e1".to_string(), "note-2".to_string()), "released".to_string());
    held.insert(("e1".to_string(), "note-3".to_string()), "rejected".to_string());
    assert!(!usable(&held, "e1", "note-1", false));
    assert!(!usable(&held, "e1", "note-2", false), "released notes come back through the late path");
    assert!(usable(&held, "e1", "note-2", true));
    assert!(!usable(&held, "e1", "note-1", true));
    assert!(!usable(&held, "e1", "note-3", true));
    assert!(usable(&held, "e1", "note-4", false));
}

// ---- prompts
#[test]
fn the_steer_check_allows_directions_and_flags_content() {
    let p = steer_input("errdisable recovery", "Search cisco.com for errdisable recovery");
    assert!(p.contains("must NOT hand over the knowledge") && p.contains("Search cisco.com"));
    let schema = steer_schema();
    assert_eq!(schema["properties"]["severity"]["enum"], json!(["none", "suspect", "clear"]));
}

#[test]
fn the_leak_check_shows_each_answer_and_the_guidance() {
    let q = json!({"question": "Default recovery interval?", "choices": {"A": "300 seconds", "B": "30"}, "answer": "A"});
    let p = leak_input(&[q], &["[checkpoint] the default interval is 300 seconds".into()]);
    assert!(p.contains("0. Default recovery interval? | answer: A = 300 seconds"));
    assert!(p.contains("GUIDANCE states its answer"));
}

#[test]
fn the_night_log_is_cut_into_parts_and_at_its_limit() {
    let t = Utc::now();
    let big = "x".repeat(CALL_CHARS);
    let calls: Vec<_> = (0..200).map(|_| (t, "learning".to_string(), big.clone(), big.clone())).collect();
    let parts = night_chunks(&calls, 100_000);
    let total: usize = parts.iter().map(String::len).sum();
    assert!(total < NIGHT_INPUT_CHARS + 1000, "{total}");
    assert!(parts.len() >= 2 && parts.iter().all(|p| p.len() <= 100_000));
    assert!(parts.last().unwrap().contains("later calls cut"));
    let p = night_input(2, parts.len(), &parts[1], &[]);
    assert!(p.contains(&format!("LOG part 2 of {}", parts.len())));
    let small = night_chunks(&calls[..2], 100_000);
    assert_eq!(small.len(), 1);
}

#[test]
fn the_schemas_only_allow_blocking_rule_kinds() {
    assert_eq!(night_schema()["properties"]["guard_rules"]["items"]["properties"]["kind"]["enum"], json!(RULE_KINDS));
}
