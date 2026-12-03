//! Cited links must work (user decision 2026-11-27).
use super::*;

pub(crate) const LINK_CACHE_HOURS: i64 = 24;
pub(crate) const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0 Safari/537.36";
pub static SOFT_404: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"(?i)page not found|404 not found|document not found|this page (?:does not|doesn't) ",
        r"exist|no longer available|content (?:is )?unavailable"
    ))
});

/// (works, why) from a fetched page: a real title and a real body.
pub fn judge_page(status: u16, body: &str) -> (bool, String) {
    static TITLE: Lazy<Regex> = Lazy::new(|| re(r"(?is)<title>(.*?)</title>"));
    static WS: Lazy<Regex> = Lazy::new(|| re(r"\s+"));
    let title = TITLE
        .captures(body)
        .map(|c| take_chars(WS.replace_all(&c[1], " ").trim(), 120))
        .unwrap_or_default();
    let ok = !SOFT_404.is_match(&title) && clen(body) > 2000;
    let why = if ok { format!("HTTP {status} \"{title}\"") } else { format!("soft 404 (\"{title}\")") };
    (ok, why)
}

/// (works, why). A cited page must load now: 2xx with a real title. Sites that refuse bots
/// (403/429, e.g. community.cisco.com) count only if Hermes actually read real content from
/// that exact page. 404/410/5xx, DNS errors and soft-404 pages are broken. Cached 24 h.
pub fn link_status(url: &str) -> R<(bool, String)> {
    let path = learn_dir().join("link_check.json");
    let mut cache = read_json(&path);
    if let Some(hit) = cache.get(url) {
        let at = hit.get("at").and_then(Value::as_str).and_then(|s| DateTime::parse_from_rfc3339(s).ok());
        if let Some(at) = at {
            if (Utc::now() - at.with_timezone(&Utc)).num_seconds() < LINK_CACHE_HOURS * 3600 {
                return Ok((hit.get("ok").and_then(Value::as_bool).unwrap_or(false),
                           hit.get("why").and_then(Value::as_str).unwrap_or("").to_string()));
            }
        }
    }
    let resp = http_agent(15)
        .get(url)
        .set("User-Agent", BROWSER_UA)
        .set("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .set("Accept-Language", "en-US,en;q=0.9")
        // what Python's urllib sends; Akamai (cisco.com) answers 403 to a request without both
        .set("Accept-Encoding", "identity")
        .set("Connection", "close")
        .call();
    let (ok, why) = match resp {
        Ok(r) => {
            let status = r.status();
            let mut buf = Vec::new();
            match r.into_reader().take(300_000).read_to_end(&mut buf) {
                Ok(_) => judge_page(status, &String::from_utf8_lossy(&buf)),
                Err(_) => (false, "IncompleteRead".into()),
            }
        }
        Err(ureq::Error::Status(code, _)) if matches!(code, 401 | 403 | 429) => {
            let text = evidence_for(url, EVIDENCE_CHARS, "")?;
            let ok = clen(&text) > 1000 && !SOFT_404.is_match(&take_chars(&text, 600));
            let why = if ok {
                format!("HTTP {code} to bots, but Hermes read {} characters of it", clen(&text))
            } else {
                format!("HTTP {code} and no readable content from it")
            };
            (ok, why)
        }
        Err(ureq::Error::Status(code, _)) => (false, format!("HTTP {code}")),
        Err(ureq::Error::Transport(t)) => (false, transport_name(&t)),
    };
    cache.insert(url.to_string(), json!({"ok": ok, "why": why, "at": now_iso()}));
    write_json(&path, &cache);
    Ok((ok, why))
}

pub(crate) fn transport_name(t: &ureq::Transport) -> String {
    use ureq::ErrorKind::*;
    match t.kind() {
        Dns => "DNSError",
        ConnectionFailed => "ConnectionError",
        TooManyRedirects => "TooManyRedirects",
        InvalidUrl | UnknownScheme => "InvalidURL",
        Io => "TimeoutOrIOError",
        _ => "URLError",
    }
    .into()
}

// ------------------------------------------------------------------------------------------
// the checks
// ------------------------------------------------------------------------------------------
