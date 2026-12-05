//! Source list and topic rules (user decisions 2026-12-04 afternoon, grill Q1–Q12): the A/B list
//! is enforced when a page is opened, a page counts only when it was really read and is about
//! the topic, every Cisco page or repository is one source, and B-only notes have conditions.
use super::*;

/// Cisco's own GitHub organizations: tier A with the Verified badge, no star minimum (Q1).
pub const CISCO_GITHUB_ORGS: [&str; 3] = ["cisco", "ciscodevnet", "ciscotestautomation"];

fn is_cisco_host(host: &str) -> bool {
    let h = host.to_lowercase();
    h == "cisco.com" || h.ends_with(".cisco.com")
}

/// The independent-source key of a web source: all Cisco pages and repositories are one source
/// ("web:cisco", Q2); a GitHub organization is one source; any other site is its host.
pub fn source_key(host: &str, github_org: Option<&str>) -> String {
    let host = host.to_lowercase();
    match github_org.map(str::to_lowercase) {
        Some(org) if CISCO_GITHUB_ORGS.contains(&org.as_str()) => "web:cisco".into(),
        Some(org) => format!("web:github:{org}"),
        None if is_cisco_host(&host) => "web:cisco".into(),
        None => format!("web:{host}"),
    }
}

/// GitHub repository tier: Cisco's organizations A (verified, any stars); other verified
/// organizations B with at least `min_stars`; personal accounts never.
pub fn github_tier_rule(org: &str, is_org: bool, stars: i64, verified: bool, min_stars: i64) -> Option<&'static str> {
    if !is_org || !verified {
        return None;
    }
    if CISCO_GITHUB_ORGS.contains(&org.to_lowercase().as_str()) {
        Some("A")
    } else if stars >= min_stars {
        Some("B")
    } else {
        None
    }
}

/// Q5: during learning only sites on the source list may be opened (GitHub is judged per
/// repository by `github_repo_tier`).
pub fn fetch_host_problem(host: &str) -> Option<String> {
    let host = host.to_lowercase();
    if domain_tier(&host).is_some() || GITHUB_HOSTS.contains(&host.as_str()) {
        return None;
    }
    Some(format!("{host} is not on the N.O.R.A.S. source list, so it cannot be a source: open a tier A page \
(vendor or standard: {}) or a tier B page ({}) instead", TIER_A_DOMAINS.join(", "), TIER_B_DOMAINS.join(", ")))
}

/// Q10: the text of what was really read: web_extract results that came back with content (a
/// failed or empty result is left out, so asking for a URL is not reading it) and browser results.
pub fn pages_read(rows: &[(String, String)]) -> String {
    let mut out = Vec::new();
    for (tool, content) in rows {
        if tool.starts_with("browser_") {
            out.push(content.clone());
            continue;
        }
        let (Some(start), Some(end)) = (content.find('{'), content.rfind('}')) else { continue };
        if end <= start {
            continue;
        }
        let Ok(data) = serde_json::from_str::<Value>(&content[start..=end]) else { continue };
        for r in data.get("results").and_then(Value::as_array).into_iter().flatten() {
            let text = field(r, "content");
            if field(r, "error").trim().is_empty() && !text.trim().is_empty() {
                out.push(format!("<<<PAGE {}\n{}\n{text}\nPAGE>>>", field(r, "url"), field(r, "title")));
            }
        }
    }
    out.join("\n")
}

/// The text the on-topic check reads for a cited page: every read of it in this session plus the
/// full page Hermes cached when it fetched it (`extract-index.json` in `cache_dir` maps URL -> file).
/// 2026-12-05 loose case: an extract is often the first 2-4 KB; "transparent" sits 6-26 KB into the
/// VTP chapter. Nothing when the session never read the page (a cached page is no reading).
pub fn topic_page_text(read: &str, url: &str, cache_dir: &std::path::Path) -> String {
    let page = read_page_text(read, url);
    if page.is_empty() {
        return page;
    }
    let want = url_key(url);
    let index: Value = std::fs::read_to_string(cache_dir.join("extract-index.json")).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let mut out = page;
    for e in index.as_object().into_iter().flat_map(|m| m.values()) {
        if url_key(&field(e, "url")) != want {
            continue;
        }
        // only files inside the cache folder, at most 512 KB
        let file = std::path::PathBuf::from(field(e, "file"));
        let name = file.file_name().map(|n| cache_dir.join(n));
        if let Some(text) = name.and_then(|f| std::fs::read(&f).ok()) {
            out.push('\n');
            out.push_str(&String::from_utf8_lossy(&text[..text.len().min(512 * 1024)]));
        }
    }
    out
}

/// The text of one page inside `pages_read` output (empty when it was not read). Every read of the
/// page counts: 2026-12-05 the helper's short read came first and hid the parent's full read.
pub fn read_page_text(read: &str, url: &str) -> String {
    let want = url_key(url);
    read.split("<<<PAGE ").skip(1).filter(|p| url_key(p.lines().next().unwrap_or("")) == want)
        .map(|p| p.trim_end().trim_end_matches("PAGE>>>").to_string()).collect::<Vec<_>>().join("\n")
}

/// The topic of a learning session: the "Topic:" line of Core's learning request.
pub fn session_topic(first_messages: &[String]) -> Option<String> {
    first_messages.iter().filter(|f| f.starts_with("N.O.R.A.S. learning request"))
        .find_map(|f| f.lines().find_map(|l| l.strip_prefix("Topic:")).map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
}

/// Letters and digits only, lower case: "err-disable Recovery" and "errdisable recovery" compare equal.
pub fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The words that name the topic's feature: no model or OS tokens (they hold digits), no
/// generic words, at least 4 letters; a hyphenated word counts as one ("err-disable").
pub fn topic_terms(topic: &str) -> Vec<String> {
    const GENERIC: &[&str] = &["apply", "applying", "assign", "assigning", "check", "checking", "change", "review",
        "understand", "learn", "explain", "describe", "each", "every", "their", "which", "front", "panel", "configure",
        "configuring", "configuration", "config", "setup", "verify", "verification",
        "show", "commands", "command", "using", "with", "from", "that", "this", "into", "cisco", "catalyst", "switch",
        "switches", "interface", "interfaces", "port", "ports", "enable", "enabling", "settings", "setting", "about",
        "series", "software", "guide", "basic", "device",
        // 2026-12-05 simulation: filler words that held pages back ("running IOS", "including", "capture ... events")
        "running", "including", "include", "capture", "event", "adding", "both", "between",
        // loose case: "mode" is in every feature ("switchport mode", "VTP mode"), so VTP pages passed on "vtp" + "mode"
        "mode"];
    let mut out: Vec<String> = Vec::new();
    // 2026-12-05 (open item 9): protocol names with a digit are feature words ("IPv6", "OSPFv3",
    // "802.1X"); model and OS tokens stay out
    static VERSIONED: Lazy<Regex> = Lazy::new(|| re(r"(?i)\b([a-z]{2,6}v\d)\b|\b(802\.1[a-z]{1,2})\b"));
    for c in VERSIONED.captures_iter(topic) {
        let t = squash(c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or(""));
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    for w in topic.split(|c: char| c.is_whitespace() || "/(),;:.".contains(c)) {
        if w.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        // 2026-12-04 VLAN make-up: "VTP" was dropped (3 letters), so the VTP chapter was "not about
        // VTP transparent mode". Known 3-letter network words count (any case; "PoE+" is PoE).
        let mut t = squash(w.trim_end_matches('+'));
        // "ACLs" is the word ACL (second review 20:55)
        if t.chars().count() == 4 && t.ends_with('s') && NETWORK_ACRONYMS.contains(&&t[..3]) {
            t.truncate(3);
        }
        // 2026-12-05 simulation: a plural topic word missed the singular ("vlans", "descriptions")
        t = singular(&t);
        let n = t.chars().count();
        if ((n >= 4 && !GENERIC.contains(&t.as_str())) || (n == 3 && NETWORK_ACRONYMS.contains(&t.as_str()))) && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// "vlans" -> "vlan", "policies" -> "policy"; "status", "access", "basis" stay (5+ letters only).
fn singular(t: &str) -> String {
    if t.chars().count() < 5 || !t.ends_with('s') || t.ends_with("ss") || t.ends_with("us") || t.ends_with("is") {
        return t.to_string();
    }
    match t.strip_suffix("ies") {
        Some(stem) => format!("{stem}y"),
        None => t[..t.len() - 1].to_string(),
    }
}

/// Device model numbers named in the topic ("2960s" from WS-C2960S-48TD-L).
pub fn topic_models(topic: &str) -> Vec<String> {
    static MODEL: Lazy<Regex> = Lazy::new(|| re(r"\d{3,5}[a-z]{0,2}"));
    let low = topic.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for w in low.split(|c: char| c.is_whitespace() || "/(),;:".contains(c)) {
        if w.contains('.') {
            continue; // an OS version such as 12.2(55)se7
        }
        for m in MODEL.find_iter(w) {
            if !out.contains(&m.as_str().to_string()) {
                out.push(m.as_str().to_string());
            }
        }
    }
    out
}

/// 3-letter network words a topic may name (review 2026-12-04 20:40: a list, not "any capitals",
/// so "THE"/"FOR" in an all-caps topic are no topic words).
pub const NETWORK_ACRONYMS: [&str; 30] = ["vtp", "stp", "dtp", "cdp", "poe", "acl", "svi", "qos", "arp", "nat", "vrf", "mst",
    "aaa", "ssh", "ntp", "udp", "tcp", "dns", "bgp", "vpn", "mac", "lag", "rip", "sfp", "tls", "ssl", "ike", "gre", "pim", "mtu"];

/// A topic word in a text: words of 4+ letters anywhere in the squashed text ("err-disable" =
/// "errdisable"); a 3-letter word only as a whole word, its plural or a version ("ACLs", "VTPv2",
/// "STP802"), never inside another word ("oracle", "bestpractices").
pub fn term_in(text: &str, term: &str) -> bool {
    if term.chars().count() >= 5 {
        // 2026-12-05 simulation: "create" missed "Creating"; a 5+ letter word ending in e matches its forms
        let stem = term.strip_suffix('e').unwrap_or(term);
        return squash(text).contains(stem);
    }
    // 2026-12-05 loose case: a 4-letter word inside another word counted ("mode" in "model",
    // "name" in "hostname"); now as a word, its plural or with a number ("VLAN10"); "bpduguard" and
    // "vlanid" count for bpdu/vlan (a known word part)
    const JOINED: &[&str] = &["guard", "filter", "id", "name", "database"];
    let short = term.chars().count() == 3;
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| {
        let Some(rest) = w.strip_prefix(term) else { return false };
        rest.is_empty() || rest == "s" || rest == "es" || rest.starts_with(|c: char| c.is_ascii_digit())
            || (short && rest.len() > 1 && rest.starts_with('v') && rest[1..].chars().all(|c| c.is_ascii_digit()))
            || (!short && JOINED.contains(&rest))
    })
}

/// How many topic words a page must hold: all of them up to two, otherwise 60% (at least two).
/// 2026-12-05 (user: "fix all"): "all but one" grew stricter with longer topics (7 words, 6 needed);
/// "half" let a VLAN chapter pass a 4-word logging topic on two stray words, so 60%.
pub fn topic_words_needed(n: usize) -> usize {
    if n <= 2 { n } else { 2.max((n * 3).div_ceil(5)) }
}

/// The topic words the text lacks (for the refusal, so Hermes knows what to look for).
pub fn missing_topic_terms(text: &str, topic: &str) -> Vec<String> {
    topic_terms(topic).into_iter().filter(|t| !term_in(text, t)).collect()
}

pub fn page_on_topic(text: &str, topic: &str) -> bool {
    let terms = topic_terms(topic);
    if terms.is_empty() {
        return true;
    }
    let found = terms.iter().filter(|t| term_in(text, t)).count();
    found >= topic_words_needed(terms.len())
}

/// Q7: a learning search names a feature word of the topic or the device model.
pub fn search_query_problem(query: &str, topic: &str) -> Option<String> {
    let terms = topic_terms(topic);
    let models = topic_models(topic);
    if terms.is_empty() && models.is_empty() {
        return None;
    }
    let q = squash(query);
    // 2026-12-05 simulation: "catalyst 2960" missed the model "2960s"; the number alone counts
    let number = |t: &String| t.trim_end_matches(|c: char| c.is_ascii_alphabetic()).to_string();
    if terms.iter().any(|t| term_in(query, t)) {
        return None;
    }
    // loose case: "portfast bpduguard 2960" passed for VLAN creation on the model alone; the model
    // carries a search only with generic words ("WS-C2960S configuration guide")
    if models.iter().any(|t| q.contains(t.as_str()) || q.contains(&number(t))) && feature_words(query).is_empty() {
        return None;
    }
    Some(format!("search off the topic: a search must name the topic ({}) or the device model ({}); \
search for the topic itself", terms.join(", "), models.join(", ")))
}

/// Words of a search that name some feature: not a site, model, version, generic or plain word.
pub fn feature_words(query: &str) -> Vec<String> {
    const PLAIN: &[&str] = &["how", "the", "and", "for", "what", "does", "datasheet", "data", "sheet", "release",
        "notes", "documentation", "docs", "manual", "reference", "ios", "best", "practice", "practices", "example",
        "examples", "tutorial", "official", "support", "page", "model", "models", "version", "the", "pdf", "html"];
    let low = crate::delegation::strip_trusted_sites(&query.to_lowercase());
    low.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3 && !w.chars().any(|c| c.is_ascii_digit()))
        .filter(|w| !PLAIN.contains(w) && topic_terms(w).iter().any(|t| !t.is_empty()))
        .map(String::from).collect()
}

/// Q3/Q4: at least two independent sources; at least one tier A, or (no A exists) two or more
/// tier B sites with the note tagged [B-only] and conf ต่ำ (Typhoon checks the rest at certification).
pub fn tier_mix_problem(sources: &BTreeMap<String, &str>, text: &str) -> Option<String> {
    if sources.values().any(|t| *t == "A") {
        return None;
    }
    let low_conf = text.lines().rev().find(|l| l.contains("conf:")).map(|l| l.contains("conf: ต่ำ")).unwrap_or(false);
    if text.contains("[B-only]") && low_conf {
        return None;
    }
    Some("at least one source must be tier A (vendor/standard/our own data/admin). Only when NO tier A page \
covers this: two tier B sites that agree, the note tagged [B-only] after [note], and conf: ต่ำ \
(the examiner then checks that no tier A page exists, the community feedback and the safety of every command)".into())
}
