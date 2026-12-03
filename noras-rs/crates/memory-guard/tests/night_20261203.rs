//! 2026-12-03 night session: two false refusals of the guard.
use memory_guard::{secret_found, skill_op_name};
use serde_json::json;

// 00:04 and 00:11: "Cisco Community" (the forum) was read as an SNMP community string
#[test]
fn the_cisco_community_forum_is_not_a_secret() {
    assert!(!secret_found("link updown messages cisco community 2960"));
    assert!(!secret_found("shutdown interface community.cisco.com"));
    // real community strings still count
    for s in ["snmp-server community s3cr3tRO RO", "community=public123", "community: private1", "snmpwalk -v2c -c n0rasRO 192.0.2.1"] {
        assert!(secret_found(s), "{s}");
    }
}

// 04:09: a patch named the skill only in its header "*** Update File: network/<name>/SKILL.md"
#[test]
fn a_patch_names_its_skill_in_the_header() {
    let op = json!({"action": "patch", "patch": "*** Begin Patch\n*** Update File: network/cisco-2960s-logging-troubleshooting/SKILL.md\n@@\n-a\n+b\n*** End Patch"});
    assert_eq!(skill_op_name(&op), "cisco-2960s-logging-troubleshooting");
    assert_eq!(skill_op_name(&json!({"action": "patch", "name": "x"})), "x");
    assert_eq!(skill_op_name(&json!({"action": "patch", "patch": "*** Update File: ../../etc/passwd"})), "");
}
