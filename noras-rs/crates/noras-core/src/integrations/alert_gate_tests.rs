//! User decisions 2026-12-03 06:29 (grill-me): an alert pauses learning; learning resumes where it
//! stopped once every queued alert is done, with the time it lost added back.
use super::*;

#[test]
fn which_runs_an_alert_pauses() {
    assert_eq!(pause_kind("N.O.R.A.S. learning request t1 (nightly internet)\nLoad"), PauseKind::Resume);
    assert_eq!(pause_kind("N.O.R.A.S. exam 5b4e part 1/1"), PauseKind::Resume);
    assert_eq!(pause_kind("N.O.R.A.S. exam review e1"), PauseKind::Resume);
    assert_eq!(pause_kind("N.O.R.A.S. exam appeal e1 — note-1, appeal 1 of 3"), PauseKind::Resume);
    assert_eq!(pause_kind("N.O.R.A.S. skill writing x1"), PauseKind::Resume);
    assert_eq!(pause_kind("N.O.R.A.S. resolution learning r1"), PauseKind::Resume);
    // the switch may be half configured: stop, restore, and start the practical again
    assert_eq!(pause_kind("N.O.R.A.S. practical exam p1"), PauseKind::Restart);
    // the alert itself and admin chat never pause
    assert_eq!(pause_kind("N.O.R.A.S. alert analysis request a1"), PauseKind::Never);
    assert_eq!(pause_kind("hello"), PauseKind::Never);
}

#[test]
fn the_gate_counts_the_time_learning_waited() {
    let g = AlertGate::new();
    assert!(!g.held());
    g.hold();
    g.hold(); // a second alert while the first runs: still one pause
    assert!(g.held());
    g.release();
    assert!(!g.held());
}

#[tokio::test]
async fn a_waiting_run_resumes_when_the_gate_opens() {
    let g = std::sync::Arc::new(AlertGate::new());
    g.hold();
    let g2 = g.clone();
    let waiter = tokio::spawn(async move { g2.wait_open().await });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(!waiter.is_finished(), "learning waits while an alert is analysed");
    g.release();
    let waited = waiter.await.unwrap();
    assert!(waited >= std::time::Duration::from_millis(40), "{waited:?}");
}

#[test]
fn the_resume_request_continues_the_same_session() {
    let body = resume_body("sess_42");
    assert_eq!(body["session_id"], "sess_42");
    assert!(body["input"].as_str().unwrap().contains("continue"));
}

// 2026-12-03 (user decision Q2): Hermes only suggests skills; the Admin installs them
#[test]
fn skill_suggestions_are_read_from_a_reply() {
    let text = "3 notes recorded.\nSKILL-SUGGEST: vercel-labs/agent-skills@web-design-guidelines — checks UI pages\nSKILL-SUGGEST: not a package — x\nskill-suggest: anthropics/skills@pdf - read PDF manuals";
    let s = skill_suggestions(text);
    assert_eq!(s, vec![("vercel-labs/agent-skills@web-design-guidelines".to_string(), "checks UI pages".to_string()),
                       ("anthropics/skills@pdf".to_string(), "read PDF manuals".to_string())]);
    assert!(skill_suggestions("no suggestion here").is_empty());
}
