//! Tests for Typhoon's supervision of the learning (user decisions 2026-12-04, grill-me Q1–Q9).
use super::*;
use serde_json::json;

fn crit(all: bool) -> Value {
    json!({"scope": true, "device": true, "not_duplicate": all, "official_docs": true})
}

// ---- Q1/Q2: verify and split ----
#[test]
fn a_big_topic_is_split_into_ordered_subtopics() {
    let v = json!({"criteria": crit(true), "reason_th": "", "split": true, "subtopics": [
        {"slug": "PortFast + BPDU guard", "topic": "spanning-tree portfast and bpduguard on a Catalyst 2960S (IOS 12.2(55)SE7)"},
        {"slug": "errdisable-recovery", "topic": "errdisable recovery for bpduguard on a Catalyst 2960S (IOS 12.2(55)SE7)"},
        {"slug": "verify", "topic": "show commands that verify PortFast, BPDU guard and err-disabled ports on a 2960S"}]});
    let vet = parse_vet(&v, "config:edge-protection#retry", false).unwrap();
    assert!(vet.valid);
    let keys: Vec<&str> = vet.subtopics.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, vec!["config:edge-protection/portfast-bpdu-guard", "config:edge-protection/errdisable-recovery", "config:edge-protection/verify"]);
}

#[test]
fn a_small_topic_is_learned_whole() {
    let vet = parse_vet(&json!({"criteria": crit(true), "split": false}), "config:hostname", false).unwrap();
    assert!(vet.valid && vet.subtopics.is_empty());
}

#[test]
fn a_topic_that_timed_out_must_be_split() {
    // Typhoon says "small", but it ran out of time before: no usable sub-topics -> not accepted
    assert!(parse_vet(&json!({"criteria": crit(true), "split": false}), "config:edge-protection", true).is_err());
    let v = json!({"criteria": crit(true), "split": false, "subtopics": [
        {"slug": "a", "topic": "spanning-tree portfast on a Catalyst 2960S"}, {"slug": "b", "topic": "bpduguard and errdisable recovery on a 2960S"}]});
    assert_eq!(parse_vet(&v, "config:edge-protection", true).unwrap().subtopics.len(), 2);
}

#[test]
fn unusable_subtopics_are_dropped_and_too_few_is_an_error() {
    let v = json!({"criteria": crit(true), "split": true, "subtopics": [
        {"slug": "x", "topic": "short"}, {"slug": "a", "topic": "spanning-tree portfast on a Catalyst 2960S"},
        {"slug": "a", "topic": "duplicate slug on a Catalyst 2960S switch here"}]});
    assert!(parse_vet(&v, "k", false).is_err(), "only one usable sub-topic");
}

#[test]
fn a_refusal_needs_every_criterion_and_a_reason() {
    assert!(parse_vet(&json!({"criteria": {"scope": true}, "split": false}), "k", false).is_err(), "criteria missing");
    assert!(parse_vet(&json!({"criteria": crit(false), "split": false, "reason_th": ""}), "k", false).is_err(), "no reason");
    let vet = parse_vet(&json!({"criteria": crit(false), "split": false, "reason_th": "ซ้ำกับ skill cisco-2960s-hostname"}), "k", false).unwrap();
    assert!(!vet.valid);
    assert_eq!(vet.failed, vec!["not_duplicate".to_string()]);
}

#[test]
fn the_vet_prompt_forces_a_split_after_a_timeout_and_lists_our_models() {
    let p = vet_prompt("Edge-port protection", "admin", false, &["WS-C2960S-48TD-L 12.2(55)SE7".into()], &[], true);
    assert!(p.contains("MUST split") && p.contains("WS-C2960S-48TD-L"));
    assert!(!vet_prompt("x", "noras", true, &[], &[], false).contains("MUST split"));
}

fn plan(parent: &str, status: &str, subs: &[&str]) -> Plan {
    Plan { parent_key: parent.into(), status: status.into(), origin: "admin".into(),
           subtopics: subs.iter().map(|s| (format!("{parent}/{s}"), format!("topic {s}"))).collect() }
}

#[test]
fn subtopics_come_first_in_order_and_replace_their_parent() {
    let cands = vec![("model:x:stp".to_string(), "stp".to_string(), "inventory".to_string()),
                     ("config:edge".to_string(), "edge".to_string(), "admin".to_string())];
    let plans = vec![plan("config:edge", "split", &["a", "b"])];
    let got: Vec<String> = expand_candidates(&cands, &plans, &HashMap::new()).into_iter().map(|c| c.0).collect();
    assert_eq!(got, vec!["config:edge/a", "config:edge/b", "model:x:stp"]);
}

#[test]
fn subtopics_of_a_started_plan_stay_even_when_the_parent_is_no_candidate() {
    let plans = vec![plan("config:edge", "split", &["a", "b"])];
    let got = expand_candidates(&[], &plans, &HashMap::new());
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].2, "admin", "a sub-topic keeps its parent's origin");
}

#[test]
fn a_subtopic_that_failed_three_times_leaves_the_queue() {
    let plans = vec![plan("config:edge", "split", &["a", "b"])];
    let f = HashMap::from([("config:edge/a".to_string(), SUBTOPIC_TRIES)]);
    let cands = vec![("config:edge/a".to_string(), "retry".to_string(), "admin".to_string())]; // admin retry list
    let got: Vec<String> = expand_candidates(&cands, &plans, &f).into_iter().map(|c| c.0).collect();
    assert_eq!(got, vec!["config:edge/b"]);
}

#[test]
fn refused_topics_are_left_out_and_whole_ones_stay() {
    let cands = vec![("recurring:x".to_string(), "x".to_string(), "recurring".to_string()),
                     ("config:hostname#retry".to_string(), "h".to_string(), "admin".to_string())];
    let plans = vec![plan("recurring:x", "admin", &[]), plan("config:hostname", "whole", &[])];
    let got: Vec<String> = expand_candidates(&cands, &plans, &HashMap::new()).into_iter().map(|c| c.0).collect();
    assert_eq!(got, vec!["config:hostname#retry"]);
}

#[test]
fn slugs_are_short_and_safe() {
    assert_eq!(slugify("  PortFast / BPDU-guard!! "), "portfast-bpdu-guard");
    assert!(slugify(&"a".repeat(100)).len() <= 40);
    assert_eq!(slugify("หัวข้อ"), "");
}

// ---- Q5/Q6: reading list and checkpoints ----
#[test]
fn search_terms_carry_no_urls_or_addresses() {
    assert_eq!(clean_terms(&json!(["portfast 2960 https://x.y/z 10.0.0.1 192.168.1.0/24 00:1a:2b:3c:4d:5e 001a.2b3c.4d5e 12.2(55)SE7", "", 5])), vec!["portfast 2960 12.2(55)SE7".to_string()]);
}

#[test]
fn the_reading_block_gives_the_helper_the_search_terms() {
    let b = reading_block(&["portfast 2960".into(), "bpdu guard".into()]);
    assert!(b.contains("portfast 2960 | bpdu guard") && b.contains("Typhoon helper"), "{b}");
    assert_eq!(reading_block(&[]), "");
}

#[test]
fn event_lines_show_calls_errors_and_keep_the_newest() {
    let ev = vec![json!({"event": "tool.started", "tool": "web_search", "preview": "portfast 2960"}),
                  json!({"event": "tool.completed", "tool": "memory", "error": true, "preview": "{\"error\": \"N.O.R.A.S. learning policy: values not in the pages\"}"}),
                  json!({"event": "reasoning.available", "text": "thinking"}),
                  json!({"event": "tool.started", "tool": "web_extract", "preview": "https://www.cisco.com/c/a.html"})];
    let l = event_lines(&ev, 2);
    assert_eq!(l.len(), 2);
    assert!(l[0].starts_with("ERROR memory") && l[0].contains("values not in the pages"));
    assert!(l[1].starts_with("call web_extract"));
}

#[test]
fn hermes_is_steered_only_when_there_is_something_to_say() {
    assert_eq!(steer_text(1, &json!({"on_track": true, "advice": "keep going"}), &[], &[]), None);
    let s = steer_text(2, &json!({"on_track": false, "advice": "Stop searching;\nopen the STP guide."}), &["errdisable recovery 2960s".into()], &[]).unwrap();
    assert!(s.starts_with("N.O.R.A.S. examiner checkpoint 2") && s.contains("Advice: Stop searching; open the STP guide.") && s.contains("Search terms: errdisable recovery 2960s"));
    assert!(steer_text(3, &json!({"on_track": true}), &[], &["Policy check flagged your note".into()]).is_some(), "a flag is always passed on");
}

#[test]
fn the_checkpoint_prompt_carries_the_work_and_the_flags() {
    let p = checkpoint_prompt("STP", 2, 40, 50, &["call web_search: stp".into()], &[], &["note x: P4".into()]);
    assert!(p.contains("Checkpoint 2: 40 minutes used, about 50 left") && p.contains("call web_search: stp") && p.contains("note x: P4") && p.contains("Never write note content"));
}

#[test]
fn the_examiner_gives_search_terms_not_guessed_urls() {
    // 2026-12-04 (user decision Q9): Core's Typhoon guessed Cisco URLs that did not exist
    let r = reading_prompt("PortFast on WS-C2960S");
    assert!(r.contains("search_terms") && !r.contains("\"pages\"") && r.contains("never URLs"), "{r}");
    let c = checkpoint_prompt("STP", 1, 20, 70, &[], &[], &[]);
    assert!(!c.contains("\"pages\"") && c.contains("never URLs") && c.contains("source list"), "{c}");
}

#[test]
fn a_model_answer_without_json_is_reported_with_its_text() {
    let e = answer_json("I think the agent is doing fine, {\"on_track\": tr").unwrap_err();
    assert!(e.contains("no JSON found") && e.contains("doing fine"), "{e}");
    assert_eq!(answer_json("ok ```json\n{\"on_track\": true}\n```").unwrap()["on_track"], true);
}

// ---- Q8: policy check of each note ----
#[test]
fn the_note_check_lists_only_broken_rules() {
    // 2026-12-04 make-up: Typhoon listed every rule (met ones too) with the rule text as the claim
    let p = note_check_prompt("[note] x", "STP", &Map::new());
    assert!(p.contains("List ONLY rules the note breaks") && p.contains("never the rule's own words"), "{p}");
}
fn ev() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("https://www.cisco.com/a".into(), json!("Use the spanning-tree portfast bpduguard default global configuration command."));
    m
}
const NOTE: &str = "[note] Enable BPDU guard with `spanning-tree portfast bpduguard default`. Recovery interval default is 300 seconds.\nsrc: https://www.cisco.com/a, https://www.cisco.com/b | conf: กลาง | 2026-12-04";

#[test]
fn a_flag_with_a_rule_a_claim_and_decisive_proof_stands() {
    let verdict = json!({"complies": false, "violations": [
        {"rule": "P2", "claim": "src: https://www.cisco.com/a, https://www.cisco.com/b", "evidence_key": "note", "evidence_quote": "https://www.cisco.com/a, https://www.cisco.com/b", "checked": [], "reason_th": "สองแหล่งจากเว็บเดียวกัน"},
        {"rule": "P4", "claim": "Recovery interval default is 300 seconds", "evidence_key": "none", "evidence_quote": "", "checked": ["https://www.cisco.com/a"], "reason_th": "ไม่มี 300 ในหน้า"}]});
    let (ok, void) = valid_violations(&verdict, NOTE, &ev());
    assert_eq!(ok.len(), 2, "{void:?}");
    assert_eq!(ok[0]["criterion"], "policy");
    assert!(pyjson::text_or_empty(&ok[0], "standard").contains("P2 at least two trusted sources"));
}

#[test]
fn a_guessed_flag_is_void() {
    let verdict = json!({"violations": [
        {"rule": "P4", "claim": "Enable BPDU guard", "evidence_key": "https://www.cisco.com/a", "evidence_quote": "BPDU guard is never available", "checked": []},
        {"rule": "P9", "claim": "Enable BPDU guard", "evidence_key": "none", "evidence_quote": "", "checked": ["https://www.cisco.com/a"]},
        {"rule": "P6", "claim": "It also fixes loops", "evidence_key": "none", "evidence_quote": "", "checked": ["https://www.cisco.com/a"]}]});
    let (ok, void) = valid_violations(&verdict, NOTE, &ev());
    assert!(ok.is_empty());
    assert!(void.iter().any(|v| v.contains("not found")) && void.iter().any(|v| v.contains("unknown rule")) && void.iter().any(|v| v.contains("not in the note")), "{void:?}");
}

#[test]
fn note_hashes_ignore_layout() {
    assert_eq!(note_hash("[note] a\n b  c"), note_hash("[note] a b c"));
    assert_ne!(note_hash("a"), note_hash("b"));
}

#[test]
fn hermes_is_told_which_note_and_rule() {
    let (ok, _) = valid_violations(&json!({"violations": [{"rule": "P4", "claim": "Recovery interval default is 300 seconds", "evidence_key": "none", "evidence_quote": "", "checked": ["https://www.cisco.com/a"]}]}), NOTE, &ev());
    let l = flag_line(NOTE, &ok);
    assert!(l.contains("Enable BPDU guard") && l.contains("P4 every IP address") && l.contains("appeal"));
}

#[test]
fn the_note_check_prompt_holds_the_policy_note_and_evidence() {
    let p = note_check_prompt(NOTE, "BPDU guard", &ev());
    assert!(p.contains("P5 a page about another device model") && p.contains("[https://www.cisco.com/a]") && p.contains("never guess"));
}

// ---- Q7: each note is judged against its own topic ----
#[test]
fn a_note_belongs_to_the_topic_that_started_last_before_it() {
    let t = |s: &str| noras_common::time::parse_iso(s).unwrap().with_timezone(&chrono::Utc);
    let topics = vec![(t("2026-12-04T01:30:00+00:00"), "errdisable recovery".to_string()), (t("2026-12-04T00:00:00+00:00"), "portfast".to_string())];
    let learned = vec![json!({"at": "2026-12-04T00:40:00+00:00", "skills": ["note-1"]}),
                       json!({"at": "2026-12-04T01:45:00+00:00", "skills": "['note-2']"}),
                       json!({"at": "2026-12-03T23:00:00+00:00", "skills": ["note-0"]})];
    let m = note_topics(&learned, &topics);
    assert_eq!(m["note-1"], "portfast");
    assert_eq!(m["note-2"], "errdisable recovery");
    assert!(!m.contains_key("note-0"));
}

#[test]
fn flags_are_matched_to_notes_by_their_text() {
    let mut skills = Map::new();
    skills.insert("note-1".into(), json!("[note] a\nb"));
    skills.insert("note-2".into(), json!("[note] c"));
    let flags = HashMap::from([(note_hash("[note] a b"), vec![json!({"criterion": "policy"})])]);
    let got = flagged_notes(&skills, &flags);
    assert_eq!(got.keys().collect::<Vec<_>>(), vec!["note-1"]);
}

// ---- Q9: the report ----
#[test]
fn the_report_shows_splits_checkpoints_and_flag_outcomes() {
    let details = json!({"supervision": {
        "plans": [{"parent": "config:edge-protection", "subtopics": [
            {"topic": "portfast and bpduguard", "state": "done", "tonight": true},
            {"topic": "errdisable recovery", "state": "failed", "tonight": true},
            {"topic": "show commands", "state": "waiting", "tonight": false}]}],
        "refused": [{"key": "recurring:x", "reason_th": "นอกขอบเขต"}], "unverified": ["model:y:stp"],
        "checkpoints": 4, "steers": 2, "issues": ["ค้นซ้ำวนเดิม"], "reading_pages": 3, "note_checks": 5},
        "note_flags": {"note-2": [{"standard": "N.O.R.A.S. learning policy P4 every IP address, number and `command`"}]}});
    let checks = vec![json!({"name": "note-2", "certified": false})];
    let l = report_lines(&details, &checks).join("\n");
    assert!(l.contains("🧭 Typhoon คุมการเรียน"));
    assert!(l.contains("แตก `config:edge-protection` เป็น 3 หัวข้อย่อย · เรียนจบแล้ว 1/3"), "{l}");
    assert!(l.contains("✅ จบ (คืนนี้): portfast") && l.contains("⏭ รอคืนถัดไป: show commands"));
    assert!(l.contains("คิว Admin: `recurring:x` (นอกขอบเขต)") && l.contains("ไม่ได้ verify"));
    assert!(l.contains("ตรวจงาน GPT 4 รอบ · ส่งคำแนะนำ 2 ครั้ง") && l.contains("ค้นซ้ำวนเดิม"));
    assert!(l.contains("note-2: P4 every IP address") && l.contains("→ ไม่รับรอง"));
}

#[test]
fn no_supervision_no_section() {
    assert!(report_lines(&json!({}), &[]).is_empty());
}

#[test]
fn the_topic_terms_are_its_feature_words() {
    use memory_guard::topic_terms;
    assert_eq!(topic_terms("Configure err-disable recovery on WS-C2960S-48TD-L with IOS 12.2(55)SE7"), vec!["errdisable", "recovery"]);
    assert_eq!(topic_terms("Configure PortFast and BPDU Guard on Catalyst 2960S"), vec!["portfast", "bpdu", "guard"]);
    assert!(topic_terms("Configure the switch with IOS 12.2").is_empty());
    assert_eq!(topic_terms("Apply shutdown to unused front-panel ports"), vec!["shutdown", "unused", "frontpanel"]);
}

// ---- 2026-12-04 afternoon Q4: B-only notes at certification ----
#[test]
fn a_note_is_b_only_by_its_tag() {
    assert!(is_b_only("[note] [B-only] use errdisable recovery\nsrc: a, b | conf: ต่ำ | 2026-12-04"));
    assert!(!is_b_only("[note] use errdisable recovery"));
}

#[test]
fn b_only_needs_no_a_a_real_feedback_quote_and_safe_commands() {
    let mut ev = Map::new();
    ev.insert("https://community.cisco.com/t/x".into(), json!("Accepted Solution: errdisable recovery cause bpduguard worked for me"));
    let good = json!({"no_tier_a": true, "feedback_key": "https://community.cisco.com/t/x", "feedback_quote": "Accepted Solution: errdisable recovery cause bpduguard worked for me", "commands_safe": true});
    assert_eq!(b_only_verdict(&good, &ev), BOnly { ok: true, admin: false, reason_th: String::new() });

    let a_exists = json!({"no_tier_a": false, "feedback_key": "https://community.cisco.com/t/x", "feedback_quote": "worked for me", "commands_safe": true});
    assert!(!b_only_verdict(&a_exists, &ev).ok);

    let made_up = json!({"no_tier_a": true, "feedback_key": "https://community.cisco.com/t/x", "feedback_quote": "100 people confirmed", "commands_safe": true});
    let v = b_only_verdict(&made_up, &ev);
    assert!(!v.ok && v.reason_th.contains("ฟีดแบ็ค"), "a quote not in the evidence is no feedback: {v:?}");

    let risky = json!({"no_tier_a": true, "feedback_key": "https://community.cisco.com/t/x", "feedback_quote": "worked for me", "commands_safe": false, "risky_th": "write erase ลบคอนฟิกทั้งหมด"});
    let v = b_only_verdict(&risky, &ev);
    assert!(!v.ok && v.admin && v.reason_th.contains("write erase"), "{v:?}");

    assert!(!b_only_verdict(&Value::Null, &ev).ok, "no answer from the examiner: not certified");
}

// ---- 2026-12-05 (open item 11): Hermes streams only subagent.start/complete of the Typhoon helper
// (its own tool calls are dropped, api_server_runs.py `_make_run_event_callback`), and a steer reaches
// Hermes only after the helper call returns, so a checkpoint while the helper runs judged "no progress".
#[test]
fn the_helper_shows_in_the_event_lines() {
    let ev = vec![
        json!({"event": "tool.started", "tool": "delegate_task", "preview": "Find 3 to 5 pages"}),
        json!({"event": "subagent.start", "goal": "Find 3 to 5 pages about: VTP", "task_index": 0}),
        json!({"event": "subagent.complete", "status": "completed", "tool_count": 9, "summary": "Opened swvtp.html and networklessons VTP page"}),
    ];
    let l = event_lines(&ev, 10);
    assert!(l.iter().any(|x| x.starts_with("helper started") && x.contains("VTP")), "{l:?}");
    assert!(l.iter().any(|x| x.starts_with("helper done") && x.contains("9 tool calls") && x.contains("swvtp")), "{l:?}");
}

#[test]
fn a_running_helper_is_seen() {
    let start = json!({"event": "subagent.start"});
    let done = json!({"event": "subagent.complete"});
    assert!(helper_running(&[start.clone()]));
    assert!(!helper_running(&[start.clone(), done.clone()]));
    assert!(!helper_running(&[done.clone()]), "a start cut from the window is not a running helper");
    assert!(!helper_running(&[]));
}

// ---- 2026-12-05 VLAN make-up F3: under the API admission path Hermes sends no subagent.* events; the helper's
// result is only delegate_task's tool.completed preview (<= 500 chars). Cut at 160 Typhoon saw no pages and
// steered "search again" twice; Hermes delegated three times and wrote no note.
#[test]
fn the_helper_result_reaches_the_checkpoint_without_subagent_events() {
    let summary = format!("{{\"results\": [{{\"task_index\": 0, \"status\": \"completed\", \"summary\": \"{} Sources reviewed: cisco.com swvtp.html, networklessons.com VTP\"", "x".repeat(250));
    let ev = vec![
        json!({"event": "tool.started", "tool": "delegate_task", "preview": "Find 3 to 5 pages"}),
        json!({"event": "tool.completed", "tool": "delegate_task", "preview": summary}),
    ];
    let l = event_lines(&ev, 10);
    let done = l.iter().find(|x| x.starts_with("helper done")).expect("a helper line");
    assert!(done.contains("networklessons"), "the pages are in the line: {done}");
    assert!(helper_running(&ev[..1]), "delegate_task started, not done: the helper is running");
    assert!(!helper_running(&ev));
    let p = checkpoint_prompt("VTP", 1, 20, 160, &l, &[], &[]);
    assert!(p.contains("do NOT advise searching again"));
}
