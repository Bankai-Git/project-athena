//! 2026-12-03 make-up note-2 (user decisions Q1–Q4, grill-me): "VLAN 1 has default IP 10.0.0.1" came
//! from a Catalyst 2960-L Easy Setup guide that Hermes read but did not cite; the cited 2960/2960-S
//! guide and a networklessons page (seen only in search results) do not say it.
use memory_guard::*;

const GUIDE_2960S: &str = "To configure the management interface, enter interface vlan 1 and use ip address with the address and mask. \
By default the switch has no IP address. Errdisable recovery interval is 300 seconds. Use `spanning-tree portfast`.";

// Q1: IP addresses, numbers and commands must be in the CITED pages, not just any page read
#[test]
fn values_must_be_in_the_cited_pages() {
    let fact = "By default, the switch management interface (VLAN 1) has IP 10.0.0.1 with subnet 255.255.255.0.";
    let p = note_values_problem(fact, GUIDE_2960S).expect("refused");
    assert!(p.contains("10.0.0.1") && p.contains("cited"), "{p}");
    assert!(note_values_problem("Errdisable recovery interval is 300 seconds; enable `spanning-tree portfast`.", GUIDE_2960S).is_none());
    assert!(note_values_problem("Errdisable recovery interval is 30 seconds.", GUIDE_2960S).is_some(), "30 is not 300");
}

// Q2: a page about another model may not be written as a fact about ours
#[test]
fn a_page_about_another_model_must_be_named() {
    let page = ("Cisco Catalyst 2960-L Series Easy Setup Guide", "https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960l/easy-setup.html");
    let p = model_problem("By default, the switch has IP 10.0.0.1.", &[page]).expect("refused");
    assert!(p.contains("2960-L"), "{p}");
    assert!(model_problem("On the Catalyst 2960-L the web setup uses IP 10.0.0.1.", &[page]).is_none(), "the note names the model");
    // a guide for 2960 and 2960-S covers our 2960S; a generic page names no model
    let both = ("Catalyst 2960 and 2960-S Software Configuration Guide, 12.2(55)SE", "https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960/x.html");
    assert!(model_problem("Configure the management VLAN on the WS-C2960S-48TD-L.", &[both]).is_none());
    assert!(model_problem("Configure the management VLAN.", &[("IPv4 address configuration on Cisco IOS", "https://networklessons.com/switching/ipv4")]).is_none());
}

// Q3: the passages holding the note's values go to the examiner first
#[test]
fn passages_with_the_values_are_kept_first() {
    let filler = "The switch supports many features for enterprise networks and campus access. ".repeat(60);
    let text = format!("{filler}\nThe switch has a default IP address 10.0.0.1 and a secondary IP address 10.0.0.3.\n{filler}");
    let ev = pick_passages("2960-L Easy Setup", &text, 800, "switch features enterprise networks default IP 10.0.0.1");
    assert!(ev.contains("10.0.0.1"), "{ev}");
}

// Q4: a page seen only in search results was not read
#[test]
fn search_results_are_not_a_read_page() {
    let search = "<untrusted_tool_result source=\"web_search\">{\"results\": [{\"url\": \"https://networklessons.com/x\", \"title\": \"X\", \"description\": \"...\"}]}";
    assert!(!is_page_read_result("web_search", search));
    assert!(is_page_read_result("web_extract", "{\"results\": [{\"url\": \"https://networklessons.com/x\", \"content\": \"page\"}]}"));
    assert!(is_page_read_result("browser_snapshot", "page text"));
}

// 11:05 make-up skill writing: a memory entry cited "https://cisco.com, https://networklessons.com"
// (site home pages) and passed because only the domain was compared
#[test]
fn a_site_home_page_is_not_a_source_and_urls_must_match_the_page() {
    assert!(cited_page_problem("https://cisco.com", "...").is_some());
    assert!(cited_page_problem("https://networklessons.com/", "...").is_some());
    let fetched = "web_extract {\"urls\": [\"https://www.cisco.com/c/en/us/td/docs/x/swadmin.html\"]}";
    assert!(cited_page_problem("https://cisco.com/c/en/us/td/docs/x/swadmin.html", fetched).is_none(), "www and scheme may differ");
    assert!(cited_page_problem("http://www.cisco.com/c/en/us/td/docs/x/swadmin.html/", fetched).is_none());
    assert!(cited_page_problem("https://www.cisco.com/c/en/us/td/docs/x/other.html", fetched).is_some(), "another page of the same site");
}
