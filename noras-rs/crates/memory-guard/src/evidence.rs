//! Evidence: what Hermes actually read.
use super::*;

pub const EVIDENCE_CHARS: usize = 4000; // per URL; the exam sends up to this much per page to Typhoon

/// (title, text) of this URL inside one web tool result (web_extract returns JSON
/// {"results": [{url, title, content}]}, wrapped in an untrusted-data notice).
pub fn page_of(content: &str, url: &str) -> Option<(String, String)> {
    let start = content.find('{')?;
    let end = content.rfind('}').map(|e| e + 1).unwrap_or(0);
    if end <= start {
        return None;
    }
    let data: Value = serde_json::from_str(&content[start..end]).ok()?;
    let want = url.trim_end_matches('/');
    for r in data.get("results")?.as_array()? {
        if r.is_object() && field(r, "url").trim_end_matches('/') == want {
            return Some((field(r, "title"), field(r, "content")));
        }
    }
    None
}

/// Split like Python `re.split(r"\n+|(?<=[.!?])\s+", text)` (the sentence mark stays left).
pub fn split_passages(text: &str) -> Vec<String> {
    static SPLIT: Lazy<Regex> = Lazy::new(|| re(r"\n+|[.!?]\s+"));
    let mut out = Vec::new();
    let mut last = 0;
    for m in SPLIT.find_iter(text) {
        let first = m.as_str().chars().next().unwrap_or('\n');
        let cut = if matches!(first, '.' | '!' | '?') { m.start() + 1 } else { m.start() };
        out.push(text[last..cut].to_string());
        last = m.end();
    }
    out.push(text[last..].to_string());
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// The passages of a page that share the most rare words with `focus` (IDF), in page order.
pub fn pick_passages(title: &str, text: &str, limit: usize, focus: &str) -> String {
    // ~500-character windows on sentence/line boundaries, so one long section cannot fill the
    // budget; each window is scored by how many distinct words of `focus` it contains.
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for part in split_passages(text) {
        if !cur.is_empty() && clen(&cur) + clen(&part) > 500 {
            chunks.push(std::mem::take(&mut cur));
        }
        cur = format!("{cur} {part}").trim().to_string();
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    let want = if focus.is_empty() { HashSet::new() } else { tokens(&URL.replace_all(focus, " ")) };
    if want.is_empty() {
        return take_chars(&format!("{title}\n{text}"), limit);
    }
    // rare words (error mnemonics, commands) count more than words found all over the page
    let toks: Vec<HashSet<String>> = chunks.iter().map(|c| tokens(c).intersection(&want).cloned().collect()).collect();
    let mut df: HashMap<&str, usize> = HashMap::new();
    for t in &toks {
        for w in t {
            *df.entry(w.as_str()).or_default() += 1;
        }
    }
    let n = chunks.len() as f64;
    // 2026-12-03 (user decision Q3): passages that hold the note's IPs/numbers/commands go first,
    // so the examiner sees where a value came from
    let values = note_values(focus);
    let score: Vec<f64> = toks.iter().zip(&chunks).map(|(t, c)| {
        let low = c.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        let held = values.iter().filter(|v| has_value(&low, v)).count() as f64;
        held * 1000.0 + t.iter().map(|w| (1.0 + n / df[w.as_str()] as f64).ln()).sum::<f64>()
    }).collect();
    let mut order: Vec<usize> = (0..chunks.len()).collect();
    order.sort_by(|a, b| score[*b].partial_cmp(&score[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep = BTreeSet::new();
    let mut used = clen(title) + 1;
    for i in order {
        let len = clen(&chunks[i]);
        if (toks[i].len() < 2 && score[i] < 1000.0) || used + len + 5 > limit {
            continue;
        }
        keep.insert(i);
        used += len + 5;
    }
    let body: Vec<String> = keep.iter().map(|i| take_chars(&chunks[*i], 600)).collect();
    format!("{title}\n{}", body.join("\n...\n"))
}

/// The page text Hermes actually read for this URL (any session), for certification.
///
/// 2026-11-27: the first version kept the first 1500 characters of the tool message, which
/// is only the untrusted-data notice and the page header, so Typhoon never found support for
/// any claim and no skill could be certified. Now: the result for exactly this URL, and the
/// passages that share the most words with what Hermes saved (`focus`), in page order.
pub fn evidence_for(url: &str, limit: usize, focus: &str) -> R<String> {
    let con = state()?;
    let mut st = con.prepare(
        "SELECT content FROM messages WHERE role = 'tool' AND (tool_name LIKE 'web_extract%' \
         OR tool_name LIKE 'browser_%') AND content LIKE ? ORDER BY id DESC LIMIT 20",
    )?;
    let pattern = format!("%{}%", url.trim_end_matches('/'));
    let rows: Vec<String> = st.query_map([pattern], |r| sql_text(r, 0))?.collect::<Result<_, _>>()?;
    match rows.iter().find_map(|c| page_of(c, url)) {
        Some((title, text)) => Ok(pick_passages(&title, &text, limit, focus)),
        None => Ok(rows.first().map(|c| take_chars(c, limit)).unwrap_or_default()),
    }
}

/// What Hermes read for a N.O.R.A.S. source, for certification: the passages of the doc/code
/// file that share the most words with what it saved; for noras:live the same from this
/// session's tool output. Stays on the host; Core masks it before it goes to Typhoon.
pub fn noras_evidence(source: &str, session_id: &str, focus: &str) -> R<String> {
    let text = match noras_path(source) {
        Some(path) if [NORAS_DOCS, NORAS_CODE].iter().any(|r| inside_root(&path, Path::new(r))) => fs::read_to_string(&path).unwrap_or_default(),
        Some(_) => String::new(),
        None if source.starts_with("noras:live:") => session_read_text(session_id)?,
        None => String::new(),
    };
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    Ok(pick_passages(source, &text, EVIDENCE_CHARS, focus))
}

pub(crate) fn any_session_fetched(url: &str) -> R<bool> {
    Ok(!evidence_for(url, 10, "")?.is_empty())
}

/// The file really lies under `root` once links are resolved (a symlink cannot lead out).
pub fn inside_root(path: &Path, root: &Path) -> bool {
    match (fs::canonicalize(path), fs::canonicalize(root)) {
        (Ok(p), Ok(r)) => p.starts_with(r),
        _ => false,
    }
}

/// 2026-12-03 (user decision Q4): a page counts as read only from a tool that opened it
/// (web_extract, browser_*); a search result listing it does not.
pub fn is_page_read_result(tool_name: &str, _content: &str) -> bool {
    tool_name.starts_with("web_extract") || tool_name.starts_with("browser_")
}

/// The text and (title, url) of the web pages a note cites, as opened in this session (family);
/// for noras: sources, what the session read locally. Used for the value and model checks.
pub fn cited_pages(content: &str, session_id: &str) -> R<(String, Vec<(String, String)>)> {
    let mut text = Vec::new();
    let mut pages = Vec::new();
    let con = state()?;
    let ids = with_family(&con, session_id)?;
    let marks = vec!["?"; ids.len()].join(",");
    for m in URL.find_iter(content) {
        let url = m.as_str().trim_end_matches(['.', ',', ')']);
        let sql = format!("SELECT tool_name, coalesce(content,'') FROM messages WHERE session_id IN ({marks}) AND role = 'tool' \
                           AND (tool_name LIKE 'web_extract%' OR tool_name LIKE 'browser_%') AND content LIKE ?");
        let mut st = con.prepare(&sql)?;
        let mut params: Vec<String> = ids.clone();
        params.push(format!("%{}%", url.trim_end_matches('/')));
        let rows: Vec<(String, String)> = st.query_map(rusqlite::params_from_iter(params.iter()), |r| Ok((sql_text(r, 0)?, sql_text(r, 1)?)))?
            .collect::<Result<_, _>>()?;
        for (tool, c) in rows.iter().filter(|(t, c)| is_page_read_result(t, c)) {
            match page_of(c, url) {
                Some((title, body)) => { pages.push((title.clone(), url.to_string())); text.push(format!("{title}\n{body}")); }
                None if tool.starts_with("browser_") => text.push(c.clone()),
                None => {}
            }
        }
        if !pages.iter().any(|(_, u)| u == url) {
            pages.push((String::new(), url.to_string()));
        }
    }
    if content.contains("noras:") {
        text.push(session_read_text(session_id)?);
    }
    Ok((text.join("\n"), pages))
}
