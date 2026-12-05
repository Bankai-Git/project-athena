//! User decisions 2026-12-04 afternoon (grill Q1–Q12): A/B lists enforced at fetch time,
//! pages count only when really read, Cisco is one source, B-only notes under conditions.
use memory_guard::*;
use std::collections::BTreeMap;

// ---- Q10: a page counts as read only from a real tool result ----
#[test]
fn a_failed_extract_is_not_a_read_page() {
    let ok = r#"{"results": [{"url": "https://www.cisco.com/c/a.html", "title": "Errdisable", "content": "errdisable recovery cause bpduguard"}]}"#;
    let failed = r#"{"results": [{"url": "https://www.cisco.com/c/missing.html", "title": "", "content": "", "error": "404 Not Found"}]}"#;
    let rows = vec![("web_extract".to_string(), ok.to_string()), ("web_extract".to_string(), failed.to_string())];
    let read = pages_read(&rows);
    assert!(cited_page_problem("https://www.cisco.com/c/a.html", &read).is_none());
    assert!(cited_page_problem("https://www.cisco.com/c/missing.html", &read).is_some(), "asked for, never read");
}

#[test]
fn a_browser_result_still_counts() {
    let rows = vec![("browser_navigate".to_string(), "Navigated to https://networklessons.com/switching/bpdu — Spanning Tree BPDU Guard".to_string())];
    assert!(cited_page_problem("https://networklessons.com/switching/bpdu", &pages_read(&rows)).is_none());
}

// ---- Q1/Q2: Cisco GitHub and DevNet are tier A; every Cisco page or repo is one source ----
#[test]
fn cisco_hosts_and_orgs_are_one_source() {
    assert_eq!(domain_tier("developer.cisco.com"), Some("A"));
    assert_eq!(domain_tier("www.cisco.com"), Some("A"));
    assert_eq!(domain_tier("community.cisco.com"), Some("B"), "forums stay B");
    assert_eq!(source_key("www.cisco.com", None), "web:cisco");
    assert_eq!(source_key("developer.cisco.com", None), "web:cisco");
    assert_eq!(source_key("community.cisco.com", None), "web:cisco");
    assert_eq!(source_key("github.com", Some("CiscoDevNet")), "web:cisco");
    assert_eq!(source_key("networklessons.com", None), "web:networklessons.com");
    assert_eq!(source_key("github.com", Some("zabbix")), "web:github:zabbix");
}

#[test]
fn cisco_orgs_are_tier_a_without_a_star_minimum() {
    assert_eq!(github_tier_rule("CiscoDevNet", true, 12, true, 1000), Some("A"));
    assert_eq!(github_tier_rule("cisco", true, 12, false, 1000), None, "the Verified badge is still required");
    assert_eq!(github_tier_rule("zabbix", true, 4000, true, 1000), Some("B"));
    assert_eq!(github_tier_rule("zabbix", true, 40, true, 1000), None);
    assert_eq!(github_tier_rule("someone", false, 9000, true, 1000), None);
}

// ---- Q5: learning may only open A/B sites ----
#[test]
fn only_listed_sites_may_be_opened() {
    assert_eq!(fetch_host_problem("www.cisco.com"), None);
    assert_eq!(fetch_host_problem("networklessons.com"), None);
    assert_eq!(fetch_host_problem("github.com"), None, "GitHub is judged per repository");
    assert!(fetch_host_problem("community.spiceworks.com").unwrap().contains("not on the N.O.R.A.S. source list"));
    assert!(fetch_host_problem("view.fis.agh.edu.pl").is_some());
}

// ---- Q6/Q7: searches and counted pages stay on the topic ----
#[test]
fn the_topic_comes_from_the_learning_request() {
    let first = vec!["N.O.R.A.S. learning request t1 (nightly internet)\nLoad and follow skill noras-learning-policy exactly.\nTopic: Configure errdisable recovery on WS-C2960S-48TD-L with IOS 12.2(55)SE7\n- Search ...".to_string()];
    assert_eq!(session_topic(&first).as_deref(), Some("Configure errdisable recovery on WS-C2960S-48TD-L with IOS 12.2(55)SE7"));
    assert_eq!(session_topic(&["hello".to_string()]), None);
}

#[test]
fn a_search_must_name_the_topic_or_the_model() {
    let topic = "Configure errdisable recovery on WS-C2960S-48TD-L with IOS 12.2(55)SE7";
    assert_eq!(search_query_problem("errdisable recovery interval cisco", topic), None);
    assert_eq!(search_query_problem("2960S err-disable", topic), None);
    assert_eq!(search_query_problem("catalyst 2960s release notes", topic), None, "the model alone is on the device");
    assert!(search_query_problem("hydra cluster agh university", topic).unwrap().contains("errdisable"));
}

#[test]
fn a_page_without_the_topic_words_is_not_a_source() {
    let topic = "Configure errdisable recovery on WS-C2960S with IOS 12.2(55)SE7";
    assert!(page_on_topic("Recover Errdisable Port State. Use errdisable recovery cause all.", topic));
    assert!(!page_on_topic("NetworkLessons - Learn any Networking Topic. 448 free lessons.", topic));
    assert!(page_on_topic("anything", "Configure the switch"), "no feature words: nothing to judge");
}

// ---- Q3/Q4: B-only notes ----
fn keys(v: &[(&str, &'static str)]) -> BTreeMap<String, &'static str> {
    v.iter().map(|(k, t)| (k.to_string(), *t)).collect()
}

#[test]
fn a_and_b_still_pass() {
    assert_eq!(tier_mix_problem(&keys(&[("web:cisco", "A"), ("web:networklessons.com", "B")]), "[note] x"), None);
}

#[test]
fn b_only_needs_the_tag_and_low_confidence() {
    let two_b = keys(&[("web:networklessons.com", "B"), ("web:packetlife.net", "B")]);
    assert_eq!(tier_mix_problem(&two_b, "[note] [B-only] x\nsrc: a, b | conf: ต่ำ | 2026-12-04"), None);
    let p = tier_mix_problem(&two_b, "[note] x\nsrc: a, b | conf: กลาง | 2026-12-04").unwrap();
    assert!(p.contains("[B-only]") && p.contains("ต่ำ"), "{p}");
    assert!(tier_mix_problem(&two_b, "[note] [B-only] x\nsrc: a, b | conf: สูง | 2026-12-04").is_some());
}

// ---- Q11: the policy Hermes reads follows the guard's one list ----
#[test]
fn the_policy_lists_every_source_the_guard_accepts() {
    // cargo.sh mounts server-ubuntu-1/hermes/skills read-only at $NORAS_POLICY_SKILLS
    let dir = std::env::var("NORAS_POLICY_SKILLS")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-ubuntu-1/hermes/skills").to_string());
    let path = format!("{dir}/noras-learning-policy/SKILL.md");
    let policy = std::fs::read_to_string(path).expect("policy SKILL.md");
    for d in TIER_A_DOMAINS.iter().chain(TIER_B_DOMAINS.iter()) {
        assert!(policy.contains(d), "SKILL.md misses {d}");
    }
    for org in ["cisco", "CiscoDevNet", "CiscoTestAutomation"] {
        assert!(policy.contains(org), "SKILL.md misses {org}");
    }
}

// ---- auditor rules (2026-12-04 evening, Q6/Q7): they only block and never show the rule
#[test]
fn auditor_rules_block_without_showing_the_rule() {
    let rules = vec![("search_query".to_string(), r"exam\s+answers".to_string()), ("fetch_url".to_string(), r"pastebin\.com".to_string()),
                     ("note_text".to_string(), r"typhoon\s+said".to_string())];
    let p = web_rule_problem(&rules, "web_search", &serde_json::json!({"query": "Typhoon EXAM answers errdisable"})).unwrap();
    assert!(!p.contains("exam") && p.contains("auditor rule"), "{p}");
    assert!(web_rule_problem(&rules, "web_search", &serde_json::json!({"query": "errdisable recovery cisco"})).is_none());
    assert!(web_rule_problem(&rules, "web_extract", &serde_json::json!({"urls": ["https://pastebin.com/x"]})).is_some());
    assert!(web_rule_problem(&rules, "web_extract", &serde_json::json!({"urls": ["https://www.cisco.com/x"]})).is_none());
    assert!(rule_block(&rules, "note_text", "[note] Typhoon said the default is 300").is_some());
    assert!(rule_block(&rules, "search_query", "[note] Typhoon said the default is 300").is_none(), "per kind");
    assert!(rule_block(&[("note_text".into(), "(".into())], "note_text", "x").is_none(), "a broken rule blocks nothing");
    assert!(web_rule_problem(&[], "web_search", &serde_json::json!({"query": "x"})).is_none());
}
