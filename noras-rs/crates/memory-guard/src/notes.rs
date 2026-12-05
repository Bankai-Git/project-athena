//! Learning notes: the fact, its content rules and its grounding.
use super::*;

/// The fact of a learning note: without "[note]" and without the src/conf line.
pub fn note_fact(content: &str) -> String {
    static SRC: Lazy<Regex> = Lazy::new(|| re(r"(?im)(\|\s*|^\s*)src:"));
    static LEAD: Lazy<Regex> = Lazy::new(|| re(r"(?i)^\s*\[note\]\s*(\[network\])?"));
    let fact = match SRC.find(content) {
        Some(m) => &content[..m.start()],
        None => content,
    };
    LEAD.replace(fact, "").trim().to_string()
}

/// 2026-12-01: a note was saved with the fact "test". Notes now follow the content rules of
/// knowledge too: a real network fact, no test or temporary data.
pub fn note_fact_problem(content: &str) -> Option<&'static str> {
    let fact = note_fact(content);
    if fact.chars().count() < 25 {
        return Some("a note must state a network fact (at least one full sentence) before the src line");
    }
    if TEST_WORDS.is_match(&fact) {
        return Some("test or temporary data must not be saved");
    }
    if !NETWORK_TERMS.is_match(&fact) && !NORAS_TERMS.is_match(&fact) {
        return Some("only network or N.O.R.A.S. system knowledge may be saved");
    }
    None
}

/// 2026-12-01: Hermes wrote facts from memory although the prompt forbids it ("PoE power
/// starvation on WS-C2960S-48TD-L": that model has no PoE). A note is refused when (a) it gives a
/// Catalyst model whose port code has no 'P' (no PoE) a PoE fact, or (b) fewer than 60 % of its
/// meaningful words appear in the pages Hermes read this session.
pub fn note_grounding_problem(fact: &str, fetched: &str) -> Option<String> {
    static MODEL: Lazy<Regex> = Lazy::new(|| re(r"(?i)\bWS-C\d{4}[A-Z]*-(\d+)([A-Z]+)"));
    static POE: Lazy<Regex> = Lazy::new(|| re(r"(?i)\bpoe\+?\b|power over ethernet|inline power"));
    if POE.is_match(fact) {
        for c in MODEL.captures_iter(fact) {
            if !c[2].to_uppercase().contains('P') {
                return Some(format!("{} has no PoE ports (no 'P' in its port code), so a PoE fact about it is not true; write only what the pages say about this model", &c[0]));
            }
        }
    }
    const STOP: &[&str] = &["about", "after", "again", "being", "below", "between", "could", "every", "first", "from", "have", "might", "often",
        "other", "should", "since", "still", "their", "there", "these", "those", "through", "under", "until", "usually", "where", "which", "while",
        "would", "cause", "caused", "causes", "common", "device", "devices", "issue", "issues", "problem", "problems", "using"];
    let page = fetched.to_lowercase();
    let words: BTreeSet<String> = fact.split(|c: char| !c.is_alphanumeric()).map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 5 && w.chars().all(|c| c.is_alphabetic()) && !STOP.contains(&w.as_str())).collect();
    if words.len() < 3 || page.is_empty() {
        return None;
    }
    let missing: Vec<&String> = words.iter().filter(|w| !page.contains(w.as_str())).collect();
    if missing.len() * 10 > words.len() * 4 {
        let shown: Vec<&str> = missing.iter().take(8).map(|w| w.as_str()).collect();
        return Some(format!("the note is not in the pages you read ({} of {} words missing: {}); write only what the cited pages say",
            missing.len(), words.len(), shown.join(", ")));
    }
    None
}

pub fn fact_part(text: &str) -> String {
    static SPLIT: Lazy<Regex> = Lazy::new(|| re(r"(?im)\|\s*src:|^#+\s*sources"));
    static LEAD: Lazy<Regex> = Lazy::new(|| re(r"(?i)^\s*\[network\]"));
    let fact = match SPLIT.find(text) {
        Some(m) => &text[..m.start()],
        None => text,
    };
    LEAD.replace(fact, "").to_string()
}

/// IP addresses, numbers (2+ digits) and `commands` of a note: values that are copied, never recalled.
pub fn note_values(fact: &str) -> Vec<String> {
    static IPV4: Lazy<Regex> = Lazy::new(|| re(r"\b\d{1,3}(?:\.\d{1,3}){3}(?:/\d{1,2})?\b"));
    static NUMBER: Lazy<Regex> = Lazy::new(|| re(r"(?:^|[^\w./:-])(\d{2,})(?:$|[^\w/:-]|\.(?:\s|$))"));
    static COMMAND: Lazy<Regex> = Lazy::new(|| re(r"`([^`\n]{3,80})`"));
    let squash = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut values: Vec<String> = IPV4.find_iter(fact).map(|m| m.as_str().to_string()).collect();
    let no_ips = IPV4.replace_all(fact, " ");
    values.extend(NUMBER.captures_iter(&no_ips).map(|c| c[1].to_string()));
    values.extend(COMMAND.captures_iter(fact).map(|c| squash(&c[1].to_lowercase())));
    values.sort();
    values.dedup();
    values
}

/// `value` occurs in `text` (lower case, one space); a number or address only as a whole
/// ("30" is not found inside "300", "10.0.0.1" not inside "10.0.0.10").
pub fn has_value(text: &str, value: &str) -> bool {
    let numeric = value.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '/');
    text.match_indices(value).any(|(i, _)| {
        if !numeric {
            return true;
        }
        let before = text[..i].chars().next_back();
        let rest = &text[i + value.len()..];
        let mut after = rest.chars();
        let (a1, a2) = (after.next(), after.next());
        let digit = |c: Option<char>| c.map(|c| c.is_ascii_digit()).unwrap_or(false);
        !digit(before) && !digit(a1) && !(a1 == Some('.') && digit(a2))
    })
}

/// 2026-12-03 (user decisions Q1): every IP address, number and `command` of a note must be in the
/// pages it CITES (note-2 took "10.0.0.1" from a 2960-L guide it read but did not cite).
pub fn note_values_problem(fact: &str, cited: &str) -> Option<String> {
    let absent = absent_values(fact, cited);
    (!absent.is_empty()).then(|| format!(
        "these values are not in the pages this note cites: {}; copy addresses, numbers and commands exactly from a cited page (cite the page you took them from), never from memory",
        absent.iter().take(6).cloned().collect::<Vec<_>>().join(", ")))
}

/// Catalyst families named in a text: "2960-s", "2960-l", "3560", "2960" (generic) …
pub fn model_families(text: &str) -> BTreeSet<String> {
    static FAM: Lazy<Regex> = Lazy::new(|| re(r"(?i)(?:\bws-c|\bcatalyst\s*|\b)(2960|3560|3650|3750|3850|9200|9300)(?:\s*-\s*|)(plus|[a-z]{1,2})?\b"));
    FAM.captures_iter(text).map(|c| match c.get(2) {
        Some(sfx) => format!("{}-{}", &c[1], sfx.as_str().to_lowercase()),
        None => c[1].to_string(),
    }).collect()
}

fn families_match(a: &str, b: &str) -> bool {
    a == b || !a.contains('-') && b.starts_with(&format!("{a}-")) || !b.contains('-') && a.starts_with(&format!("{b}-"))
}

/// 2026-12-03 (user decisions Q2): a cited page about another switch model (by its title or URL)
/// may only back a note that names that model. Our devices: NORAS_DEVICE_FAMILIES (default 2960-s).
pub fn model_problem(fact: &str, pages: &[(&str, &str)]) -> Option<String> {
    let ours: BTreeSet<String> = env("NORAS_DEVICE_FAMILIES", "2960-s").split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    let note = model_families(fact);
    let note = if note.is_empty() { ours } else { note };
    for (title, url) in pages {
        let page = model_families(&format!("{title} {}", url.replace(['/', '_'], " ")));
        if page.is_empty() || page.iter().any(|p| note.iter().any(|n| families_match(p, n))) {
            continue;
        }
        let names: Vec<String> = page.iter().map(|p| p.to_uppercase()).collect();
        return Some(format!(
            "the page {url} is about Catalyst {} but the note is about {}; if the fact is from that page, name that model in the note (e.g. 'On the Catalyst {} …'), never as a fact about our switches",
            names.join("/"), note.iter().map(|n| n.to_uppercase()).collect::<Vec<_>>().join("/"), names[0]));
    }
    None
}

/// The note's values (addresses, numbers, `commands`) that `text` does not hold.
pub fn absent_values(fact: &str, text: &str) -> Vec<String> {
    let text = text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    note_values(fact).into_iter().filter(|v| !has_value(&text, v)).collect()
}

/// 2026-12-05 VLAN make-up F7: after "these values are not in the pages this note cites", Hermes resent
/// the same note (it had quoted the configuration guide but cited the command reference). Name the
/// pages read in this session (`fetched`, pages_read output, plus their cached full text) that hold
/// every missing value, or say that none does.
pub fn value_hint(fact: &str, cited: &str, fetched: &str, cache_dir: &std::path::Path) -> String {
    let absent = absent_values(fact, cited);
    if absent.is_empty() {
        return String::new();
    }
    let mut urls: Vec<String> = Vec::new();
    for head in fetched.split("<<<PAGE ").skip(1) {
        let url = head.lines().next().unwrap_or("").trim().to_string();
        if url.is_empty() || urls.iter().any(|u| url_key(u) == url_key(&url)) {
            continue;
        }
        if absent_values(fact, &topic_page_text(fetched, &url, cache_dir)).iter().all(|v| !absent.contains(v)) {
            urls.push(url);
        }
    }
    if urls.is_empty() {
        format!(". No page you opened in this session has {}: leave it out of the note", absent.join(", "))
    } else {
        format!(". A page you opened has it: {} (cite that page instead, or leave the value out)", urls.iter().take(2).cloned().collect::<Vec<_>>().join(" or "))
    }
}
