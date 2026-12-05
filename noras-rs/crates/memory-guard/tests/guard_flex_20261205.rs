//! 2026-12-05 guard-block simulation (12 subtopics x 5 real pages x 16 searches, deployed guard):
//! four false-block patterns. User: "fix all and test the guard".
use memory_guard::*;

const CREATE: &str = "Create and name VLANs on WS-C2960S-48TD-L running IOS 12.2(55)SE7.";
const DESCR: &str = "Add interface descriptions to front ports on WS-C2960S-48TD-L using IOS 12.2(55)SE7";
const TRUNK: &str = "Configure 802.1Q trunks including native VLAN and allowed VLANs on WS-C2960S-48TD-L IOS 12.2(55)SE7.";

// 1. plural topic words: a singular in the text did not count
#[test]
fn plural_topic_words_match_the_singular() {
    assert!(search_query_problem("interface description cisco", DESCR).is_none());
    assert!(page_on_topic("Configuring a description on an interface", DESCR));
    assert!(topic_terms(TRUNK).contains(&"trunk".to_string()));
    assert!(!topic_terms(TRUNK).contains(&"vlans".to_string()), "vlans is vlan");
    assert_eq!(topic_terms("Verify the status of ports"), vec!["status"], "status is not a plural");
    assert!(topic_terms("Configure port access").contains(&"access".to_string()), "-ss is not a plural");
}

// 2. the model had to be written "2960s"
#[test]
fn the_model_number_counts_without_its_letter() {
    assert!(search_query_problem("vlan configuration catalyst 2960", CREATE).is_none());
    assert!(search_query_problem("catalyst 3850 release notes", CREATE).is_some(), "another model is still off topic");
}

// 3. filler words and verb forms
#[test]
fn filler_words_are_not_topic_words_and_verbs_match_their_forms() {
    let t = topic_terms(CREATE);
    assert!(!t.contains(&"running".to_string()), "{t:?}");
    assert!(!topic_terms(TRUNK).contains(&"including".to_string()));
    let log = topic_terms("Configure logging buffered to capture BPDU Guard events on WS-C2960S-48TD-L with IOS 12.2(55)SE7");
    assert!(!log.contains(&"capture".to_string()) && !log.contains(&"events".to_string()), "{log:?}");
    assert!(term_in("Creating or Modifying an Ethernet VLAN", "create"));
    assert!(page_on_topic("Creating or Modifying an Ethernet VLAN: enter the VLAN name", CREATE));
}

// 4. "all words but one" got stricter as topics got longer (trunk: 7 words, 6 needed)
#[test]
fn a_long_topic_needs_half_of_its_words() {
    let page = "Configuring a trunk port: set the native VLAN and the allowed VLAN list (IEEE 802.1Q).";
    assert!(page_on_topic(page, TRUNK));
    assert!(!page_on_topic("Configuring VLAN membership on access ports", TRUNK), "one word is not enough");
    // a short topic stays strict
    assert!(!page_on_topic("VTP is a Cisco protocol", "Configure VTP mode as transparent on WS-C2960S"));
}

// the refusal names only the missing words, so Hermes knows what to look for
#[test]
fn the_refusal_names_the_missing_words() {
    let m = missing_topic_terms("Configuring VLAN membership", TRUNK);
    assert!(m.contains(&"trunk".to_string()) && !m.contains(&"vlan".to_string()), "{m:?}");
}

// review of the fix (simulation rerun): with "half" a VLAN chapter that says "logging" once and
// "root guard" once passed the 4-word logging topic; 60% keeps it out
#[test]
fn two_stray_words_do_not_make_a_four_word_topic() {
    let t = "Configure logging buffered to capture BPDU Guard events on WS-C2960S-48TD-L with IOS 12.2(55)SE7";
    assert!(!page_on_topic("Configuring VLANs. See also: system message logging, root guard.", t));
    assert!(page_on_topic("Use logging buffered to keep messages; BPDU guard errors are logged.", t));
    assert_eq!((topic_words_needed(3), topic_words_needed(4), topic_words_needed(5), topic_words_needed(7)), (2, 3, 3, 5));
}

// ---- loose cases (user: "fix what is still loose")
const VTP: &str = "Configure VTP mode as transparent on WS-C2960S-48TD-L with IOS 12.2(55)SE7.";

// the interface command reference (vtp x12, no "transparent") and a 3279-char VLAN extract (vtp x1,
// "mode" only inside another word) passed the VTP topic on "vtp" + "mode"
#[test]
fn a_page_without_transparent_is_not_about_vtp_transparent_mode() {
    assert!(!page_on_topic("switchport mode trunk ... VTP domain ... the switch model WS-C2960S", VTP));
    assert!(!page_on_topic("VLAN models: see VTP", VTP), "mode inside model");
    assert!(page_on_topic("To keep VLANs local set the VTP mode to transparent.", VTP));
}

#[test]
fn a_four_letter_word_is_a_word_not_part_of_another() {
    assert!(!term_in("the switch model and the hostname", "mode"));
    assert!(!term_in("set the hostname", "name"));
    assert!(term_in("VTP modes: server, client", "mode"));
    assert!(term_in("vlan-name and VLAN10", "name") && term_in("VLAN10", "vlan"));
}

// a search that names the model passed for any topic ("portfast bpduguard 2960" for VLAN creation)
#[test]
fn the_model_alone_does_not_carry_another_topic() {
    assert!(search_query_problem("portfast bpduguard 2960", CREATE).is_some());
    assert!(search_query_problem("networklessons.com logging buffered WS-C2960S", CREATE).is_some());
    assert!(search_query_problem("WS-C2960S configuration guide", CREATE).is_none(), "the model with generic words is fine");
    assert!(search_query_problem("catalyst 2960 software configuration guide 12.2(55)SE", CREATE).is_none());
    assert!(search_query_problem("cisco.com catalyst 2960s datasheet", CREATE).is_none());
    assert!(search_query_problem("vlan configuration catalyst 2960", CREATE).is_none());
}

// the on-topic check reads the full cached page Hermes fetched (extract-index.json maps the URL to
// it), not only the short extract; a page never read in the session stays unread
#[test]
fn the_topic_check_reads_the_whole_cached_page() {
    let dir = std::env::temp_dir().join(format!("mg-cache-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = "https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960/software/release/12-2_55_se/configuration/guide/scg_2960/swvtp.html";
    let file = dir.join("www.cisco.com-abc.cache.md");
    std::fs::write(&file, "Configuring VTP ... (6 KB later) VTP transparent mode: a transparent switch does not take part in VTP.").unwrap();
    std::fs::write(dir.join("extract-index.json"), format!(r#"{{"abc": {{"url": "{url}", "file": "{}"}}}}"#, file.display())).unwrap();
    let short = format!(r#"{{"results":[{{"url":"{url}","title":"Configuring VTP","content":"Configuring VTP. Understanding VTP."}}]}}"#);
    let read = pages_read(&[("web_extract".into(), short)]);
    assert!(page_on_topic(&topic_page_text(&read, &format!("{url}#1001"), &dir), VTP));
    assert!(topic_page_text("", url, &dir).is_empty(), "not read in this session: nothing");
    assert!(!page_on_topic(&topic_page_text(&read, url, &dir.join("missing")), VTP), "no cache: the extract alone");
    std::fs::remove_dir_all(&dir).ok();
}
