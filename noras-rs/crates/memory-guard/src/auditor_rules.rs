//! Rules the auditor AI added (user decisions 2026-12-04, auditor Q6/Q7): they only block, the
//! guard reads them with its own database role (service noras_guard, not Hermes' role), and the
//! block message never shows the rule, so Hermes cannot learn how to get around it.
use super::*;

pub const RULE_BLOCK: &str = "this request is not allowed during learning (N.O.R.A.S. auditor rule); \
search the topic itself on the official sources of the source list instead";

/// (kind, pattern) of the active rules; an unreachable database means no extra rules (the
/// guard's own checks still apply).
pub fn auditor_rules() -> Vec<(String, String)> {
    match db::psql("noras_guard", "SELECT kind || chr(9) || pattern FROM auditor.guard_rules WHERE status = 'active'", &[]) {
        Ok(rows) => rows.iter().filter_map(|r| r.split_once('\t').map(|(k, p)| (k.to_string(), p.to_string()))).collect(),
        Err(e) => {
            eprintln!("memory-guard: auditor rules not read: {e}");
            vec![]
        }
    }
}

/// The block message when a rule of `kind` matches `text` (case-insensitive).
pub fn rule_block(rules: &[(String, String)], kind: &str, text: &str) -> Option<String> {
    rules.iter().filter(|(k, _)| k == kind).find(|(_, p)| {
        regex::RegexBuilder::new(p).case_insensitive(true).size_limit(1 << 20).build().map(|re| re.is_match(text)).unwrap_or(false)
    }).map(|_| RULE_BLOCK.to_string())
}

/// The request a web tool makes, per rule kind.
pub fn web_rule_problem(rules: &[(String, String)], tool: &str, args: &Value) -> Option<String> {
    if rules.is_empty() {
        return None;
    }
    if tool == "web_search" {
        return rule_block(rules, "search_query", &field(args, "query"));
    }
    opened_urls(args).iter().find_map(|u| rule_block(rules, "fetch_url", u))
}
