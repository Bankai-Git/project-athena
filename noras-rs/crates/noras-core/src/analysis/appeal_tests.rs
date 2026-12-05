//! Tests for the certification appeal (user decisions 2026-12-02 22:40, grill-me Q1–Q9).
use super::*;
use serde_json::{json, Map, Value};

fn evidence() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("https://www.cisco.com/a".into(), json!("PortFast causes an access port to enter the forwarding state immediately. It should be used only on ports connected to a single end station."));
    m.insert("noras:doc:Remember/README.md".into(), json!("Zabbix severity 1 is information, never a problem."));
    m
}
const NOTE: &str = "[note] PortFast puts an access port into forwarding at once.\nIt also fixes all STP loops on trunks.\nsrc: https://www.cisco.com/a, https://networklessons.com/b | conf: กลาง | 2026-12-02";

fn rejection(claim: &str, key: &str, quote: &str) -> Value {
    json!({"criterion": "reliable", "claim": claim, "standard": "Cisco IOS 15.0 STP configuration guide", "evidence_key": key, "evidence_quote": quote, "checked": [key]})
}

// ---- Q2: a rejection must quote the note and decisive evidence that really exist ----
#[test]
fn a_rejection_quoting_the_note_and_the_evidence_is_valid() {
    let r = rejection("It also fixes all STP loops on trunks", "https://www.cisco.com/a", "It should be used only on ports connected to a single end station");
    assert!(rejection_problems(&r, NOTE, &evidence()).is_empty());
}

#[test]
fn a_rejection_with_an_invented_quote_is_a_guess() {
    let r = rejection("It also fixes all STP loops on trunks", "https://www.cisco.com/a", "PortFast must never be used on trunks");
    let p = rejection_problems(&r, NOTE, &evidence());
    assert!(p.iter().any(|x| x.contains("not found in the evidence")), "{p:?}");
}

#[test]
fn a_rejection_of_a_claim_the_note_does_not_make_is_a_guess() {
    let r = rejection("PortFast disables BPDU guard", "https://www.cisco.com/a", "It should be used only on ports connected to a single end station");
    assert!(rejection_problems(&r, NOTE, &evidence()).iter().any(|x| x.contains("not in the note")));
}

#[test]
fn missing_evidence_must_name_the_sources_that_were_checked() {
    let mut r = rejection("It also fixes all STP loops on trunks", "none", "");
    r["checked"] = json!([]);
    assert!(rejection_problems(&r, NOTE, &evidence()).iter().any(|x| x.contains("checked")));
    r["checked"] = json!(["https://www.cisco.com/a"]);
    assert!(rejection_problems(&r, NOTE, &evidence()).is_empty(), "no quote, but the checked source exists");
    r["checked"] = json!(["https://example.com/never-read"]);
    assert!(!rejection_problems(&r, NOTE, &evidence()).is_empty(), "a source the agent never read");
}

#[test]
fn a_rejection_needs_a_criterion_and_a_standard() {
    let mut r = rejection("It also fixes all STP loops on trunks", "https://www.cisco.com/a", "It should be used only on ports connected to a single end station");
    r["criterion"] = json!("feels wrong");
    r["standard"] = json!("");
    let p = rejection_problems(&r, NOTE, &evidence());
    assert!(p.iter().any(|x| x.contains("criterion")) && p.iter().any(|x| x.contains("standard")), "{p:?}");
}

#[test]
fn quotes_match_despite_spacing_case_and_typographic_quotes() {
    let r = rejection("it also FIXES all  STP loops on trunks", "https://www.cisco.com/a", "It should be used only on ports\nconnected to a single “end station”");
    assert!(rejection_problems(&r, NOTE, &evidence()).is_empty());
}

#[test]
fn a_verdict_that_refuses_without_a_rejection_or_passes_without_a_reason_is_invalid() {
    assert!(!verdict_problems(&json!({"certified": false, "rejections": []}), NOTE, &evidence()).is_empty());
    assert!(!verdict_problems(&json!({"certified": true, "pass_reason_th": ""}), NOTE, &evidence()).is_empty());
    assert!(verdict_problems(&json!({"certified": true, "pass_reason_th": "ตรงกับเอกสาร Cisco"}), NOTE, &evidence()).is_empty());
}

// ---- Q3/Q4: Hermes accepts or appeals with the evidence it already has ----
#[test]
fn hermes_silence_or_garbage_means_it_accepts() {
    assert_eq!(parse_hermes_reply("").decision, Decision::Accept);
    assert_eq!(parse_hermes_reply("I think it is fine").decision, Decision::Accept);
    let a = parse_hermes_reply("{\"decision\": \"APPEAL\", \"argument\": \"the page says so\", \"quotes\": [{\"evidence_key\": \"https://www.cisco.com/a\", \"quote\": \"forwarding state immediately\"}]}");
    assert_eq!(a.decision, Decision::Appeal);
    assert_eq!(a.quotes.len(), 1);
}

#[test]
fn appeal_quotes_are_checked_against_the_evidence() {
    let a = parse_hermes_reply(r#"{"decision":"APPEAL","argument":"x","quotes":[
        {"evidence_key":"https://www.cisco.com/a","quote":"enter the forwarding state immediately"},
        {"evidence_key":"https://www.cisco.com/a","quote":"PortFast fixes loops"}]}"#);
    let (ok, bad) = split_quotes(&a.quotes, &evidence());
    assert_eq!((ok.len(), bad.len()), (1, 1));
}

#[test]
fn a_revised_note_may_only_remove_text() {
    let narrowed = "[note] PortFast puts an access port into forwarding at once.\nsrc: https://www.cisco.com/a, https://networklessons.com/b | conf: กลาง | 2026-12-02";
    assert!(revision_ok(NOTE, narrowed));
    let added = format!("{narrowed}\nIt also enables BPDU guard.");
    assert!(!revision_ok(NOTE, &added));
    assert!(!revision_ok(NOTE, ""), "deleting everything is not a revision");
}

#[test]
fn a_revised_note_keeps_its_src_line() {
    // 2026-12-04 make-up: note-1 was revised to its fact alone; the appeal then judged a note without sources
    assert!(!revision_ok(NOTE, "[note] PortFast puts an access port into forwarding at once."));
    assert!(!revision_ok(NOTE, "PortFast puts an access port into forwarding at once.\nsrc: https://www.cisco.com/a | conf: กลาง | 2026-12-02"), "the src line may not lose a source");
}

// ---- Q5–Q7: rounds, outcome, Admin ----
#[test]
fn passing_on_an_appeal_records_the_round() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![rejection("It also fixes all STP loops on trunks", "https://www.cisco.com/a", "only on ports")], vec![]));
    rec.push(Round::appealed_and_rejected(1, "a", vec![]));
    rec.push(Round::appealed_and_passed(2, "b", "หลักฐานยืนยันหลังตัดประโยคที่เกินออก"));
    assert_eq!(rec.outcome(), Outcome::Certified { on_appeal: Some(2) });
    assert_eq!(rec.appeals(), 2);
}

#[test]
fn three_failed_appeals_end_it_unless_core_found_a_weakness() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![], vec![]));
    for n in 1..=MAX_APPEALS {
        rec.push(Round::appealed_and_rejected(n, "arg", vec![]));
    }
    assert_eq!(rec.outcome(), Outcome::Final);
    let mut weak = rec.clone();
    weak.rounds[2].problems = vec!["quote not found in the evidence".into()];
    assert_eq!(weak.outcome(), Outcome::Admin);
}

#[test]
fn accepting_the_rejection_ends_it_at_once() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![], vec![]));
    rec.push(Round::accepted(1));
    assert_eq!(rec.outcome(), Outcome::Accepted);
    assert_eq!(rec.appeals(), 0);
}

#[test]
fn rounds_left_when_time_ran_out_are_pending() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![], vec![]));
    rec.push(Round::appealed_and_rejected(1, "a", vec![]));
    assert_eq!(rec.outcome(), Outcome::Pending { next: 2 });
}

#[test]
fn contradicting_rounds_are_a_weakness() {
    // the note did not change, yet "practical" flipped between two rejections
    let r1 = Round { criteria: Some((true, true, false, true)), ..Round::appealed_and_rejected(1, "a", vec![]) };
    let r2 = Round { criteria: Some((false, true, false, true)), ..Round::appealed_and_rejected(2, "b", vec![]) };
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![], vec![]));
    rec.push(r1);
    rec.push(r2);
    rec.push(Round::appealed_and_rejected(3, "c", vec![]));
    assert!(rec.weaknesses().iter().any(|w| w.contains("changed")), "{:?}", rec.weaknesses());
    assert_eq!(rec.outcome(), Outcome::Admin);
}

// ---- Q8: the report says passed or not, how many appeals, which one passed ----
#[test]
fn report_lines_name_the_outcome_and_the_appeals() {
    let mut a = AppealRecord::new("note-1", NOTE);
    a.push(Round::rejected(0, vec![], vec![]));
    a.push(Round::appealed_and_rejected(1, "a", vec![]));
    a.push(Round::appealed_and_passed(2, "b", "ตัดประโยคที่เกินแล้ว"));
    let mut b = AppealRecord::new("note-2", NOTE);
    b.push(Round::rejected(0, vec![], vec![]));
    b.push(Round::accepted(1));
    let lines = report_lines(&[a, b]);
    assert!(lines[0].contains("note-1") && lines[0].contains("✅") && lines[0].contains("อุทธรณ์ 2 ครั้ง") && lines[0].contains("ครั้งที่ 2"), "{lines:?}");
    assert!(lines[1].contains("note-2") && lines[1].contains("❌") && lines[1].contains("ยอมรับ"), "{lines:?}");
}

#[test]
fn the_appeal_prompt_is_a_written_exam_session_without_tools() {
    let p = hermes_appeal_prompt("e1", 1, "note-1", NOTE, &json!([rejection("x", "y", "z")]), &evidence());
    assert!(p.starts_with("N.O.R.A.S. exam appeal e1"), "the guard treats it as the written exam: no tools");
    assert!(p.contains("ACCEPT") && p.contains("APPEAL") && p.contains("appeal 1 of 3"));
}

#[test]
fn each_note_is_judged_on_the_evidence_saved_with_it() {
    let learned = vec![
        json!({"skills": ["note-1"], "evidence": {"https://a": "page a"}}),
        json!({"skills": ["note-2"], "evidence": {"https://b": "page b", "https://c": ""}}),
        json!({"skills": "['note-2']", "evidence": {"https://d": "page d"}}), // older Python-style text
    ];
    let ev = note_evidence(&learned, "note-2", |t| t.to_string());
    assert_eq!(ev.keys().cloned().collect::<Vec<_>>(), vec!["https://b".to_string(), "https://d".to_string()], "empty pages are left out");
}

#[test]
fn a_saved_record_continues_where_it_stopped() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round { criteria: Some((true, true, false, true)), ..Round::rejected(0, vec![rejection("It also fixes all STP loops on trunks", "https://www.cisco.com/a", "only on ports")], vec![]) });
    rec.push(Round { note_changed: true, ..Round::appealed_and_rejected(1, "arg", vec![]) });
    let back = AppealRecord::from_json(&rec.to_json()).unwrap();
    assert_eq!(back, rec);
    assert_eq!(back.outcome(), Outcome::Pending { next: 2 });
}

// 2026-12-03 make-up, note-2: Hermes accepted a refusal whose quote was not in the evidence; a
// refusal Core still finds void goes to the Admin even when Hermes accepts it
#[test]
fn accepting_a_void_refusal_still_goes_to_the_admin() {
    let mut rec = AppealRecord::new("note-2", NOTE);
    rec.push(Round::rejected(0, vec![], vec!["quote not found in the evidence".into()]));
    rec.push(Round::accepted(1));
    assert_eq!(rec.outcome(), Outcome::Admin);
}
