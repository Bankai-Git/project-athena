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
    let score: Vec<f64> = toks.iter().map(|t| t.iter().map(|w| (1.0 + n / df[w.as_str()] as f64).ln()).sum()).collect();
    let mut order: Vec<usize> = (0..chunks.len()).collect();
    order.sort_by(|a, b| score[*b].partial_cmp(&score[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep = BTreeSet::new();
    let mut used = clen(title) + 1;
    for i in order {
        let len = clen(&chunks[i]);
        if toks[i].len() < 2 || used + len + 5 > limit {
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
        "SELECT content FROM messages WHERE role = 'tool' AND (tool_name LIKE 'web_%' \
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
