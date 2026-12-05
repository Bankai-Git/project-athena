//! 2026-12-05 VLAN make-up F6: a URL at the end of a sentence ("…/swvlan.html. NetworkLessons: …") was taken
//! with its full stop, so the guard said the page "was not actually read in this session".
use memory_guard::*;

#[test]
fn a_full_stop_after_a_url_is_not_part_of_it() {
    let text = "Cisco: https://www.cisco.com/c/en/us/td/a/swvlan.html. NetworkLessons: https://networklessons.com/switching/x.";
    let urls: Vec<&str> = URL.find_iter(text).map(|m| m.as_str()).collect();
    assert_eq!(urls, vec!["https://www.cisco.com/c/en/us/td/a/swvlan.html", "https://networklessons.com/switching/x"]);
    assert_eq!(URL.find("see https://a.org/x?y=1: ok").unwrap().as_str(), "https://a.org/x?y=1");
    assert_eq!(URL.find("https://a.org/v1.2/page").unwrap().as_str(), "https://a.org/v1.2/page", "dots inside stay");
    assert!(cited_page_problem("https://www.cisco.com/c/en/us/td/a/swvlan.html", "web_extract https://www.cisco.com/c/en/us/td/a/swvlan.html").is_none());
}

// F1: Hermes v0.23 delegate_task has no toolsets argument; demanding it sent Hermes searching for how to call it
#[test]
fn a_helper_call_without_toolsets_is_fine_but_other_toolsets_are_not() {
    use serde_json::json;
    assert!(delegation_toolset_problem(&json!({"tasks": [{"goal": "Find pages about VTP"}]})).is_none());
    assert!(delegation_toolset_problem(&json!({"tasks": [{"goal": "x", "toolsets": ["web"]}]})).is_none());
    let p = delegation_toolset_problem(&json!({"tasks": [{"goal": "x", "toolsets": ["web", "terminal"]}]})).unwrap();
    assert!(p.contains("terminal") && p.contains("delegate_task(tasks=["), "{p}");
}

// F2/F4: a 2000-line read of a cached page (67,900 chars) cost a 14-minute turn and filled the context
#[test]
fn a_cached_page_is_read_in_pieces() {
    use serde_json::json;
    let c = "~/.hermes/cache/web/www.cisco.com-12f7dd55d7.md";
    assert!(cache_read_problem("read_file", &json!({"path": c})).is_some(), "no limit = 2000 lines");
    assert!(cache_read_problem("read_file", &json!({"path": c, "limit": 2000, "offset": 1})).is_some());
    assert!(cache_read_problem("read_file", &json!({"path": c, "limit": 200, "offset": 430})).is_none());
    assert!(cache_read_problem("read_file", &json!({"path": "/opt/data/cache/web/x.md", "limit": "150"})).is_none());
    assert!(cache_read_problem("read_file", &json!({"path": "/opt/noras/docs/README.md"})).is_none(), "other files: not ours");
    assert!(cache_read_problem("search_files", &json!({"path": c})).is_none());
}

// F7: the note quoted the configuration guide but cited the command reference; the refusal now names the
// page that has the value, and the full cached text of a cited page counts
#[test]
fn a_refused_value_names_the_read_page_that_has_it() {
    let dir = std::env::temp_dir().join(format!("mg-f7-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let guide = "https://www.cisco.com/c/en/us/td/a/swvlan.html";
    let cref = "https://www.cisco.com/c/en/us/td/a/cli3.html";
    std::fs::write(dir.join("g.cache.md"), "Step 4 switchport access vlan vlan-id. Valid VLAN IDs are 1 to 4094.").unwrap();
    std::fs::write(dir.join("extract-index.json"), format!(r#"{{"g": {{"url": "{guide}", "file": "{}"}}}}"#, dir.join("g.cache.md").display())).unwrap();
    let fetched = format!("<<<PAGE {guide}\nConfiguring VLANs\nshort extract\nPAGE>>>\n<<<PAGE {cref}\nCommands\nswitchport access vlan\nPAGE>>>");
    let fact = "Valid VLAN IDs are 1 to 4094 (switchport access vlan).";
    let cited = read_page_text(&fetched, cref);
    assert!(note_values_problem(fact, &cited).is_some());
    let hint = value_hint(fact, &cited, &fetched, &dir);
    assert!(hint.contains(guide) && !hint.contains(cref), "{hint}");
    assert!(note_values_problem(fact, &topic_page_text(&fetched, guide, &dir)).is_none(), "the cached full page counts");
    assert!(value_hint("VLAN 3999 only", "", &fetched, &dir).contains("No page you opened"));
    std::fs::remove_dir_all(&dir).ok();
}
