//! Sources of knowledge: N.O.R.A.S. paths and the two-source rule.
use super::*;

/// Path of a noras:doc / noras:code source under its read-only root, refusing anything outside.
pub fn noras_path(source: &str) -> Option<PathBuf> {
    let mut parts = source.splitn(3, ':');
    let (_, kind, rel) = (parts.next()?, parts.next()?, parts.next()?);
    let root = match kind { "doc" => NORAS_DOCS, "code" => NORAS_CODE, _ => return None };
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|c| c == ".." || c.is_empty()) {
        return None;
    }
    Some(Path::new(root).join(rel))
}

/// Why a N.O.R.A.S. source does not count (None = it does): the file must exist and Hermes must
/// have opened it in this session; a live source must name something a tool call in this
/// session actually queried.
pub fn noras_source_problem(source: &str, session_id: &str) -> R<Option<String>> {
    let wanted = if source.starts_with("noras:live:") {
        source.trim_start_matches("noras:live:").to_string()
    } else {
        let Some(path) = noras_path(source) else {
            return Ok(Some(format!("{source}: give a path relative to the N.O.R.A.S. docs (noras:doc:Remember/README.md) or code (noras:code:noras-core/src/main.rs)")));
        };
        if !path.is_file() {
            return Ok(Some(format!("{source}: no such file under {}", path.parent().map(|p| p.display().to_string()).unwrap_or_default())));
        }
        source.splitn(3, ':').nth(2).unwrap_or("").to_string()
    };
    if session_id.is_empty() || wanted.len() < 3 {
        return Ok(Some(format!("{source} was not read in this session")));
    }
    let con = state()?;
    let ids = with_family(&con, session_id)?;
    let marks = vec!["?"; ids.len()].join(",");
    let sql = format!("SELECT count(*) FROM messages WHERE session_id IN ({marks}) AND coalesce(tool_calls,'') LIKE ?");
    let mut params: Vec<String> = ids.clone();
    params.push(format!("%{}%", wanted.replace('%', "")));
    let n: i64 = con.query_row(&sql, rusqlite::params_from_iter(params.iter()), |r| r.get(0))?;
    Ok((n == 0).then(|| format!("{source} was not read in this session (open it with read_file / search_files, or query it, first)")))
}

pub fn check_sources(text: &str, session_id: &str, test_hosts: &HashSet<String>) -> R<()> {
    let mut sources: BTreeMap<String, &str> = BTreeMap::new(); // independent source key -> tier
    let mut fetched: Option<String> = None;
    // 2026-12-01 (user decision): only the nightly learning sessions are tied to the window; a
    // resolution learning or an alert/chat run may cite pages it really read at any time.
    if URL.is_match(text) && !in_night_window() && is_learning_session(session_id)? {
        return block("learning from the internet runs only 00:00-05:00 (Asia/Bangkok) or in an approved make-up");
    }
    for m in URL.find_iter(text) {
        let url = m.as_str();
        let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        let mut tier: Option<String> = domain_tier(&host).map(String::from);
        let mut key = format!("web:{host}");
        if tier.is_none() && GITHUB_HOSTS.contains(&host.to_lowercase().as_str()) {
            let (t, repo, why) = github_repo_tier(url);
            if t.is_none() {
                let shown = if repo.is_empty() { url.to_string() } else { repo.clone() };
                return block_with(format!("GitHub source {shown} is not trusted: {why}"), &[("url", url)]);
            }
            tier = t;
            key = format!("web:github:{}", repo.split('/').next().unwrap_or(""));
        }
        let Some(tier) = tier else {
            return block_with(format!("source {host} is not on the trusted list"), &[("url", url)]);
        };
        let (works, why) = link_status(url)?;
        if !works {
            return block_with(format!("source {url} does not work now ({why}); cite a page that loads"), &[("url", url)]);
        }
        if fetched.is_none() {
            fetched = Some(session_fetched_text(session_id)?);
        }
        let f = fetched.as_deref().unwrap_or("");
        if !f.contains(url.trim_end_matches('/')) && !f.contains(host.as_str()) {
            // An exam review may only re-cite a page that an earlier learning session read.
            let kind = session_kind(session_id)?;
            if !(matches!(kind, Some("exam_review") | Some("skill_writing")) && any_session_fetched(url)?) {
                return block_with(format!("source {url} was not actually read in this session"), &[("url", url)]);
            }
        }
        sources.insert(key, if tier == "A" { "A" } else { "B" });
    }
    for c in INTERNAL_SRC.find_iter(text) {
        let r = c.as_str();
        let (kind, value) = r.split_once(':').unwrap_or((r, ""));
        let tail = value.split(':').nth(1).unwrap_or("");
        match kind {
            "zabbix" => {
                let rows = psql("noras_cache",
                    "SELECT technical_name FROM noras_zabbix.trigger_events WHERE eventid = :'e'::bigint", &[("e", tail)])?;
                if rows.is_empty() {
                    return block(format!("{r} does not exist in Zabbix"));
                }
                if test_hosts.contains(&rows[0].to_lowercase()) {
                    return block(format!("{r} belongs to a test/temporary host"));
                }
            }
            "netbox" => {
                if psql("netbox_cache", "SELECT 1 FROM dcim_device WHERE lower(name) = lower(:'n')", &[("n", tail)])?.is_empty() {
                    return block(format!("{r} does not exist in NetBox"));
                }
                if test_hosts.contains(&tail.to_lowercase()) {
                    return block(format!("{r} is a test/temporary device"));
                }
            }
            "admin" => {
                let rows = psql("noras_cache", concat!(
                    "SELECT u.username FROM zabbix.acknowledges a JOIN zabbix.users u USING (userid) ",
                    "WHERE a.eventid = :'e'::bigint AND coalesce(a.message,'') <> '' AND u.username NOT IN ",
                    "('noras-core','noras-webhook','noras-discord','noras-teams','noras-line','noras-grafana')"),
                    &[("e", tail)])?;
                if rows.is_empty() {
                    return block(format!("{r}: no administrator confirmation found on that event"));
                }
            }
            "noras" => {
                if let Some(problem) = noras_source_problem(r, session_id)? {
                    return block(problem);
                }
            }
            _ => {}
        }
        // noras:doc / noras:code / noras:live are three independent kinds; two documents are one
        let key = if kind == "zabbix" || kind == "noras" {
            let mut parts = r.splitn(3, ':');
            format!("{}:{}", parts.next().unwrap_or(""), parts.next().unwrap_or(""))
        } else {
            r.to_string()
        };
        sources.insert(key, "A");
    }
    if sources.len() < 2 {
        // 2026-12-01: Hermes retried 6 times (15 min) with two pages of the same site.
        let found: Vec<&str> = sources.keys().map(|k| k.as_str()).collect();
        return block(format!("knowledge needs at least 2 independent sources from DIFFERENT sites (two pages of one site count once); \
found: {}. Example last line: src: https://www.cisco.com/<page>, https://networklessons.com/<page> | conf: กลาง | YYYY-MM-DD",
            if found.is_empty() { "none".to_string() } else { found.join(", ") }));
    }
    if !sources.values().any(|t| *t == "A") {
        return block("at least one source must be tier A (vendor/standard/our own data/admin)");
    }
    Ok(())
}

pub(crate) fn src_parts_are_ai(text: &str) -> bool {
    let without_urls = URL.replace_all(text, " ");
    let parts: Vec<&str> = SRC_PART.find_iter(&without_urls).map(|m| m.as_str()).collect();
    AI_SOURCE.is_match(&parts.join(" "))
}
