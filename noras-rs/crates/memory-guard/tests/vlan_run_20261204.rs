//! Found live in the VLAN make-up 2026-12-04 18:15 (run_b4a859fe…, "VTP transparent" topic timed out):
//! 8 delegate_task calls refused because the site list Core gives ("netbox.dev, netboxlabs.com")
//! contains the Zabbix host name "netbox"; 3 notes refused as "not about the topic" because
//! "VTP" (3 letters) was dropped from the topic words.
use memory_guard::*;
use std::collections::HashSet;

fn hosts() -> HashSet<String> {
    ["netbox", "oxidized", "sw-2960s-01", "zabbix server", "noras-postgres"].iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_trusted_site_list_is_not_an_internal_host_name() {
    let task = "Find 3 to 5 pages about: VTP transparent mode. Open pages only on these sites: cisco.com, zabbix.com, \
netbox.dev, netboxlabs.com, ietf.org. Search with the topic words and the device model.";
    assert!(!host_name_found(task, &hosts()));
    assert!(!host_name_found("see https://docs.netbox.dev/en/stable/ and https://netboxlabs.com/docs", &hosts()));
}

#[test]
fn our_own_host_names_still_count() {
    assert!(host_name_found("check the VLANs on SW-2960S-01 first", &hosts()));
    // 2026-12-05 (open item 10): the product name alone is not our host; its address is
    assert!(!host_name_found("our netbox has the device list", &hosts()));
    assert!(host_name_found("open http://netbox:8080/api", &hosts()));
    assert!(host_name_found("query noras-postgres for it", &hosts()));
    assert!(!host_name_found("netbox.dev and also the local netbox", &hosts()), "item 10: the bare product name is free");
    assert!(host_name_found("netbox.dev and also netbox.noras.lan", &hosts()), "an internal address next to the site");
}

#[test]
fn short_feature_acronyms_are_topic_words() {
    let t = topic_terms("Configure VTP mode as transparent on WS-C2960S-48TD-L with IOS 12.2(55)SE7.");
    assert_eq!(t, vec!["vtp", "transparent"], "2026-12-05: mode is a generic word");
    assert_eq!(topic_terms("Power over Ethernet (PoE) budget on WS-C2960S-48LPD-L"), vec!["power", "over", "ethernet", "poe", "budget"]);
    assert!(!topic_terms("STP and ACL on IOS 15.0").contains(&"ios".to_string()), "the OS name is not a feature");
    assert!(topic_terms("STP and ACL on IOS 15.0").contains(&"stp".to_string()));
    assert!(!topic_terms("Set up the port as an access port").contains(&"the".to_string()), "lower-case short words stay out");
}

#[test]
fn the_vtp_chapter_is_about_vtp_transparent_mode() {
    let topic = "Configure VTP mode as transparent on WS-C2960S-48TD-L with IOS 12.2(55)SE7.";
    // head of the 2960 12.2(55)SE configuration guide chapter swvtp.html as web_extract returned it
    let head = "Configuring VTP. This chapter describes how to use the VLAN Trunking Protocol (VTP) and the VLAN \
database for managing VLANs with the Catalyst 2960 switch. Understanding VTP. VTP Domain. VTP Modes.";
    // 2026-12-05 loose case: "vtp" + "mode" no longer pass; the head lacks "transparent" (it is
    // 6-26 KB into the real chapter), so the guard reads the full cached page (topic_page_text)
    assert!(!page_on_topic(head, topic), "the head alone");
    let full = format!("{head} ... VTP transparent mode: a transparent switch does not take part in VTP.");
    assert!(page_on_topic(&full, topic), "the whole chapter");
    assert!(!page_on_topic("NetworkLessons - Learn any Networking Topic. 448 free lessons.", topic));
}

// ---- review of the fix (adversarial, 2026-12-04 20:40)
#[test]
fn a_host_name_glued_to_a_trusted_domain_is_still_found() {
    assert!(host_name_found("ssh to netbox.devlab.lan", &hosts()), "netbox.dev is only a prefix here");
    assert!(host_name_found("zabbix.company.lan", &["zabbix".to_string()].into_iter().collect()));
    assert!(!host_name_found("zabbixcisco.comserver", &hosts()), "a stripped site must not join words into a host name");
    assert!(!host_name_found("read https://docs.netbox.dev:443/models/ first", &hosts()));
}

#[test]
fn acronyms_are_known_network_words_matched_as_whole_words() {
    assert_eq!(topic_terms("SHOW VTP STATUS FOR THE VLAN"), vec!["vtp", "status", "vlan"]);
    assert_eq!(topic_terms("configure vtp mode"), vec!["vtp"]);
    assert_eq!(topic_terms("Enable PoE+ on ports"), vec!["poe"]);
    assert!(!page_on_topic("Oracle database best practices for PortFast", "ACL and STP PortFast"), "acl/stp inside other words");
    assert!(page_on_topic("Configure an ACL. STP PortFast best practices.", "ACL and STP PortFast"));
    assert!(page_on_topic("Cisco ACLs and VTPv2 notes", "ACL VTP"), "plural and version forms count");
    assert!(search_query_problem("best practice portfast", "STP on WS-C2960S").is_some());
    assert!(search_query_problem("stp root guard", "STP on WS-C2960S").is_none());
}

// ---- second review (2026-12-04 20:55)
#[test]
fn more_network_acronyms_and_their_plurals() {
    assert_eq!(topic_terms("Configure ACLs on SVI"), vec!["acl", "svi"]);
    assert!(page_on_topic("Configuring an ACL on an SVI", "Configure ACLs on SVI"));
    assert_eq!(topic_terms("DNS on IOS"), vec!["dns"]);
    assert_eq!(topic_terms("BGP and VPN"), vec!["bgp", "vpn"]);
}

// ---- 20:50: the Typhoon helper could never read a fetched page. File tools run in hermes-sandbox
// (terminal backend ssh) where pages are at ~/.hermes/cache/web/; /opt/data/cache/web/ (the only
// path allowed) does not exist there: "File not found: /opt/data/cache/web/www.cisco.com-aa67e44934.md".
#[test]
fn the_helper_may_read_fetched_pages_where_the_sandbox_keeps_them() {
    use serde_json::json;
    for p in ["~/.hermes/cache/web/www.cisco.com-aa67e44934.md", "/home/sandbox/.hermes/cache/web/www.cisco.com-aa67e44934.md",
              "/opt/data/cache/web/www.cisco.com-aa67e44934.md"] {
        assert!(child_tool_problem("read_file", &json!({"path": p})).is_none(), "{p}");
    }
    let told = child_tool_problem("read_file", &json!({"path": "/tmp/x.md"})).unwrap();
    assert!(told.contains("~/.hermes/cache/web/"), "the refusal names the path that exists in the sandbox: {told}");
    for p in ["~/.hermes/cache/web/../../.ssh/id_ed25519", "~/.hermes/.env", "/home/sandbox/.hermes/cache/webx/a.md", "~/.hermes/cache/web"] {
        assert!(child_tool_problem("read_file", &json!({"path": p})).is_some(), "{p}");
    }
}

// ---- 2026-12-05 (open items 9 and 10)
#[test]
fn host_names_written_differently_are_still_found() {
    let h = hosts();
    assert!(host_name_found("check SW_2960S_01 now", &h));
    assert!(host_name_found("noras  postgres", &h), "two spaces");
    assert!(host_name_found("noras\npostgres", &h));
    assert!(host_name_found("ＳＷ－２９６０Ｓ－０１", &h), "fullwidth");
    assert!(host_name_found("sw-2960s\u{200b}-01", &h), "zero-width space");
    assert!(!host_name_found("WS-C2960S-48TD-L release notes", &h), "the device model is not our host");
}

#[test]
fn short_host_names_count_as_whole_words_only() {
    let h: HashSet<String> = ["db1".to_string(), "nms".to_string()].into_iter().collect();
    assert!(host_name_found("ssh to db1 and read it", &h));
    assert!(host_name_found("the NMS box", &h));
    assert!(!host_name_found("db12 and kdb1x and nmsx", &h));
}

#[test]
fn public_product_names_alone_are_not_host_names() {
    let h = hosts();
    assert!(!host_name_found("how to tune Zabbix server cache", &h));
    assert!(!host_name_found("netbox api custom fields, see netbox.readthedocs.io", &h));
    assert!(!host_name_found("github.com/ytti/oxidized model list", &h));
    assert!(host_name_found("netbox and sw-2960s-01", &h), "a real host name still counts");
}

#[test]
fn a_topic_named_by_a_protocol_version_has_words() {
    assert_eq!(topic_terms("Enable IPv6 on WS-C2960S-48TD-L"), vec!["ipv6"]);
    assert_eq!(topic_terms("Configure 802.1X on the 2960S"), vec!["8021x"]);
    assert!(!page_on_topic("Catalyst release notes, licences and bug fixes", "Enable IPv6 on WS-C2960S-48TD-L"));
    assert!(page_on_topic("Configuring IPv6 host functions on the switch", "Enable IPv6 on WS-C2960S-48TD-L"));
}

#[test]
fn visible_names_give_only_host_like_words() {
    assert_eq!(host_like_words("SW-2960S-01 · Cisco WS-C2960S-48TD-L"), vec!["sw-2960s-01"]);
    assert!(host_like_words("DataBase · Netbox").is_empty(), "plain words would block ordinary searches");
    assert!(host_like_words("Zabbix server (NORAS host · ProLiant DL360 Gen9)").is_empty());
}

// ---- 2026-12-05 learning check: run_d8b64f63 (00:00 session, "Create and name VLANs ...") had 3 notes
// refused as "not about the topic" citing swvlan.html. The Typhoon helper first read that page short
// (3273 chars, only "VLANs" in it); the parent then read it in full (20399 chars, all topic words).
// read_page_text took the first read only, so the full read never counted.
#[test]
fn every_read_of_a_page_counts_not_only_the_first() {
    let url = "https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960/software/release/12-2_55_se/configuration/guide/scg_2960/swvlan.html";
    let short = format!(r#"{{"results":[{{"url":"{url}","title":"Configuring VLANs","content":"Understanding VLANs. Supported VLANs."}}]}}"#);
    let full = format!(r#"{{"results":[{{"url":"{url}","title":"Configuring VLANs","content":"Creating or Modifying an Ethernet VLAN. To create a VLAN enter vlan-id and name vlan-name. Save it to the running configuration."}}]}}"#);
    let read = pages_read(&[("web_extract".into(), short), ("web_extract".into(), full)]);
    let topic = "Create and name VLANs on WS-C2960S-48TD-L running IOS 12.2(55)SE7.";
    assert!(page_on_topic(&read_page_text(&read, url), topic), "the full read must count");
    assert!(read_page_text(&read, "https://www.cisco.com/other.html").is_empty(), "a page not read stays empty");
}

// run_d281cd9c (the #retry): Hermes cited swvlan.html#29686; only short reads had that exact URL,
// the full read was under swvlan.html. A #section is the same document.
#[test]
fn a_section_link_is_the_same_page() {
    let base = "https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960/software/release/12-2_55_se/configuration/guide/scg_2960/swvlan.html";
    let full = format!(r#"{{"results":[{{"url":"{base}","title":"Configuring VLANs","content":"To create a VLAN enter vlan-id and name vlan-name, then check the running configuration."}}]}}"#);
    let read = pages_read(&[("web_extract".into(), full)]);
    let topic = "Create and name VLANs on WS-C2960S-48TD-L running IOS 12.2(55)SE7.";
    assert!(page_on_topic(&read_page_text(&read, &format!("{base}#29686")), topic));
    assert_eq!(url_key(&format!("{base}#29686")), url_key(base));
}
