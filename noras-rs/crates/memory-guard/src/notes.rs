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
