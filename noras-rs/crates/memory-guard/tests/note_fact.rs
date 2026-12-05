use memory_guard::*;

#[test]
fn test_note_is_refused() {
    let src = "\nsrc: https://www.cisco.com/a, https://networklessons.com/b | conf: กลาง | 2026-12-01";
    assert!(note_fact_problem(&format!("[note] test{src}")).is_some());
    assert!(note_fact_problem(&format!("[note] test | src: https://www.cisco.com/a | conf: สูง | 2026-12-01")).is_some());
    assert!(note_fact_problem(&format!("[note] This is a temporary demo of syslog on an interface{src}")).is_some());
}

#[test]
fn real_note_passes() {
    let n = "[note] show logging lists the syslog buffer; %LINK-3-UPDOWN means an interface changed state.\nsrc: https://www.cisco.com/test-page, https://networklessons.com/b | conf: สูง | 2026-12-01";
    assert_eq!(note_fact_problem(n), None, "a URL with 'test' in it is not test data");
    assert!(note_fact(n).starts_with("show logging"));
}

#[test]
fn notes_from_memory_are_refused() {
    let page = "Catalyst 2960-S switches log %LINK-3-UPDOWN when an interface changes state. Use show logging to read the buffer.";
    assert!(note_grounding_problem("PoE power starvation on WS-C2960S-48TD-L can cause powered devices to disconnect.", page).unwrap().contains("no PoE"));
    assert!(note_grounding_problem("PoE budget on WS-C2960S-48LPD-L is shared.", "poe budget shared between ports").is_none());
    assert!(note_grounding_problem("Interface flapping indicates faulty transceivers, duplex mismatch or damaged cabling.", page).is_some());
    assert!(note_grounding_problem("The switch logs LINK UPDOWN when an interface changes state; show logging reads the buffer.", page).is_none());
}

#[test]
fn noras_system_knowledge() {
    // 2026-12-01: N.O.R.A.S. knowledge counts (the Zabbix 8.0.0 note is part of the system)
    assert_eq!(note_fact_problem("[note] Zabbix server was upgraded to 8.0.0; the webhook to Core kept working.\nsrc: admin:ack:3544, zabbix:event:3544 | conf: กลาง | 2026-11-30"), None);
    assert!(note_fact_problem("[note] The cafeteria serves lunch from noon until two o'clock.\nsrc: a | conf: ต่ำ | 2026-12-01").is_some());
    let srcs: Vec<&str> = INTERNAL_SRC.find_iter("src: noras:doc:Remember/README.md, noras:code:noras-core/src/main.rs, noras:live:outbox_records | conf: สูง").map(|m| m.as_str()).collect();
    assert_eq!(srcs, ["noras:doc:Remember/README.md", "noras:code:noras-core/src/main.rs", "noras:live:outbox_records"]);
    assert_eq!(noras_path("noras:doc:Remember/README.md").unwrap(), std::path::Path::new("/opt/noras/docs/Remember/README.md"));
    assert!(noras_path("noras:doc:../etc/passwd").is_none());
    assert!(noras_path("noras:code:/etc/passwd").is_none());
    assert!(noras_path("noras:secret:x").is_none());
    assert_eq!(kind_of_first_message("N.O.R.A.S. resolution learning 42\nLoad"), Some("resolution"));
    assert!(learned_place("noras-system/noras-alert-flow") && learned_place("network/x") && !learned_place("noras/noras-learning-policy"));
}

#[test]
fn notes_kept_90_days() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00+00:00").unwrap().with_timezone(&chrono::Utc);
    assert!(keep_note_line(r#"{"at":"2026-09-10T00:00:00+00:00","kind":"note"}"#, now));
    assert!(!keep_note_line(r#"{"at":"2026-08-01T00:00:00+00:00","kind":"note"}"#, now));
    assert!(keep_note_line("not json", now));
}

#[test]
fn duplicate_notes_and_unrelated_memory() {
    let dir = std::env::temp_dir().join(format!("mg-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let nb = dir.join("note.jsonl");
    std::fs::write(&nb, r#"{"at":"2026-12-01T08:13:53+00:00","session_id":"s1","operations":[{"action":"add","content":"[note] Zabbix 8.0 provides  SNMP templates for Cisco switches.\nsrc: a, b | conf: กลาง | 2026-12-01"}],"evidence":{"https://www.zabbix.com/x":"Zabbix templates for Cisco SNMP switches"}}"#).unwrap();
    let s1 = vec!["s1".to_string()];
    assert!(note_already_filed("zabbix 8.0 provides SNMP templates for cisco switches.", &nb, &s1));
    assert!(!note_already_filed("Zabbix LLD discovers interfaces.", &nb, &s1));
    // a later session learning the topic again files its own note (2026-12-02 review)
    assert!(!note_already_filed("zabbix 8.0 provides SNMP templates for cisco switches.", &nb, &["s2".to_string()]));
    assert!(!note_already_filed("zabbix 8.0 provides SNMP templates for cisco switches.", &nb, &[]));
    let ev = notebook_evidence(&nb);
    assert!(ev.contains("Cisco SNMP"));
    assert!(note_grounding_problem("skill_manage requires content to start with YAML frontmatter name description", &ev).is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn no_skill_writes_around_the_guard() {
    use serde_json::json;
    assert!(protected_write_problem("write_file", &json!({"path": "/opt/data/skills/network/x/SKILL.md", "content": "---"})).is_some());
    assert!(protected_write_problem("patch", &json!({"path": "~/.hermes/memories/MEMORY.md"})).is_some());
    assert!(protected_write_problem("terminal", &json!({"command": "printf '...' > /opt/data/skills/network/x/SKILL.md"})).is_some());
    assert!(protected_write_problem("execute_code", &json!({"code": "open('/opt/data/noras/learning/note.jsonl','a').write('x')"})).is_some());
    assert!(protected_write_problem("terminal", &json!({"command": "cat /opt/data/skills/network/x/SKILL.md"})).is_none());
    assert!(protected_write_problem("read_file", &json!({"path": "/opt/noras/docs/Remember/README.md"})).is_none());
    assert!(protected_write_problem("write_file", &json!({"path": "/tmp/scratch.txt"})).is_none());
    let op = json!({"action": "create", "name": "x", "category": "network"});
    assert!(create_shape_problem(&op, "---\\nname: x\\ndescription: d\\n---\\nbody").unwrap().contains("real line breaks"));
}

#[test]
fn reading_with_redirects_is_fine() {
    use serde_json::json;
    assert!(protected_write_problem("terminal", &json!({"command": "grep -rn zabbix /opt/noras/docs/Remember 2>/dev/null | head"})).is_none());
    assert!(protected_write_problem("terminal", &json!({"command": "echo x >> /opt/data/memories/MEMORY.md"})).is_some());
}

#[test]
fn grounding_threshold_is_forty_percent() {
    // ten meaningful words; at most 4 of them (40 %) may be missing from what was read
    let fact = "alpha bravo charlie delta echoes foxtrot golfer hotel indigo julietta";
    let page_missing = |n: usize| fact.split(' ').skip(n).collect::<Vec<_>>().join(" ");
    assert!(note_grounding_problem(fact, &page_missing(3)).is_none(), "3 of 10 missing passes");
    assert!(note_grounding_problem(fact, &page_missing(4)).is_none(), "4 of 10 missing passes");
    assert!(note_grounding_problem(fact, &page_missing(5)).unwrap().contains("5 of 10"), "5 of 10 missing is blocked");
}

#[test]
fn noras_notes_carry_file_evidence() {
    // a path outside the read-only roots gives nothing; live without a session gives nothing
    assert_eq!(noras_evidence("noras:doc:../etc/passwd", "", "x").unwrap(), "");
    assert_eq!(noras_evidence("noras:live:zabbix-hosts", "", "x").unwrap(), "");
    assert!(pick_passages("noras:doc:Remember/README.md", "Core acknowledges the Zabbix event after the analysis is stored.\nUnrelated text about grafana panels.", 4000,
        "Core acknowledges the Zabbix event").contains("acknowledges"));
}

#[test]
fn evidence_never_follows_a_link_out_of_its_root() {
    let root = std::env::temp_dir().join(format!("mg-root-{}", std::process::id()));
    let outside = std::env::temp_dir().join(format!("mg-secret-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&outside, "API_KEY=abc").unwrap();
    std::fs::write(root.join("ok.md"), "fine").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link.md")).unwrap();
    assert!(inside_root(&root.join("ok.md"), &root));
    assert!(!inside_root(&root.join("link.md"), &root), "a symlink to a file outside the root");
    assert!(!inside_root(&root.join("missing.md"), &root));
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_file(&outside).ok();
}

// 2026-12-03 make-up note-2 (user decision: "ทำเลย"): Hermes wrote "VLAN 1 has IP 10.0.0.1 with subnet
// 255.255.255.0", which neither cited page says; 60 % of the words matched, so it passed. Specific
// values (IP addresses, numbers, `commands`) must appear in the pages as they are.
#[test]
fn specific_values_must_be_in_the_pages() {
    let page = "To configure the management interface, enter interface vlan 1 and use ip address with the address and mask, \
                then ip default-gateway. By default the switch management interface has no ip address. The default gateway is \
                required to reach the switch from other subnets. Errdisable recovery interval is 300 seconds by default. \
                Use spanning-tree portfast on access ports.";
    let invented = "By default, the switch's management interface (VLAN 1) has IP 10.0.0.1 with subnet 255.255.255.0. The default gateway is required for external reachability.";
    let p = note_values_problem(invented, page).expect("refused");
    assert!(p.contains("10.0.0.1"), "{p}");
    assert!(note_values_problem("Errdisable recovery interval is 300 seconds by default on the switch interface.", page).is_none());
    assert!(note_values_problem("Errdisable recovery interval is 30 seconds by default on the switch interface.", page)
        .unwrap().contains("30"), "a number the pages do not give");
    assert!(note_values_problem("Enable the feature with `spanning-tree portfast` on access ports of the switch.", page).is_none());
    assert!(note_values_problem("Enable the feature with `spanning-tree portfast trunk` on access ports of the switch.", page)
        .unwrap().contains("spanning-tree portfast trunk"));
}

// 2026-12-03 11:08–11:18: after its skill pointers were saved, Hermes resent them reworded ("hostname
// command sets system name") and was refused four times as "not network knowledge"
#[test]
fn a_skill_pointer_saved_already_is_acknowledged() {
    let dir = std::env::temp_dir().join(format!("mg-ptr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("saved.jsonl");
    std::fs::write(&saved, r#"{"tool":"memory","session_id":"run_a","operations":[{"action":"add","content":"[network] Hostname command: hostname <name> sets the switch system name. | src: x | skill: cisco-3750x-hostname"}]}"#).unwrap();
    let again = "[network] hostname command sets system name. | src: https://cisco.com | conf: สูง | 2026-12-03 | skill: cisco-3750x-hostname";
    assert!(skill_pointer_saved(again, &saved, &["run_a".to_string()]));
    assert!(!skill_pointer_saved(again, &saved, &["run_b".to_string()]), "another session");
    assert!(!skill_pointer_saved("[network] x | skill: cisco-3750x-svi-creation", &saved, &["run_a".to_string()]));
    std::fs::remove_dir_all(&dir).ok();
}
