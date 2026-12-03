//! The learning window.
use super::*;

/// A one-off make-up window the administrator approved, one line "YYYY-MM-DD HH:MM-HH:MM"
/// (2026-11-26). It applies only on that date; delete the file afterwards. It sits next to
/// the hook program (/opt/noras-hooks).
pub(crate) fn makeup_file() -> PathBuf {
    if let Ok(p) = std::env::var("NORAS_MAKEUP_FILE") {
        return PathBuf::from(p);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("learning_makeup_window")))
        .unwrap_or_else(|| PathBuf::from("/opt/noras-hooks/learning_makeup_window"))
}

pub fn makeup_window_text(text: &str, date: NaiveDate, minutes: u32) -> bool {
    let mut it = text.split_whitespace();
    let (Some(day), Some(span)) = (it.next(), it.next()) else { return false };
    let parse = |p: &str| -> Option<u32> {
        let mut hm = p.split(':');
        let h: u32 = hm.next()?.trim().parse().ok()?;
        let m: u32 = hm.next()?.trim().parse().ok()?;
        if hm.next().is_some() {
            return None;
        }
        Some(h * 60 + m)
    };
    let mut sp = span.split('-');
    let (Some(lo), Some(hi)) = (sp.next().and_then(parse), sp.next().and_then(parse)) else { return false };
    if sp.next().is_some() {
        return false;
    }
    day == date.format("%Y-%m-%d").to_string() && lo <= minutes && minutes < hi
}

pub(crate) fn tz() -> chrono_tz::Tz {
    env("NORAS_TZ", "Asia/Bangkok").parse().unwrap_or(chrono_tz::Asia::Bangkok)
}

/// Internet learning only in the night window (NORAS_LEARNING_HOURS, default 0-5,
/// Asia/Bangkok), plus a make-up window the administrator approved.
pub fn in_night_window() -> bool {
    let now = Utc::now().with_timezone(&tz());
    let hours = env("NORAS_LEARNING_HOURS", "0-5");
    let mut hs = hours.split('-').map(|h| h.trim().parse::<u32>().unwrap_or(0));
    let (start, end) = (hs.next().unwrap_or(0), hs.next().unwrap_or(5));
    if start <= now.hour() && now.hour() < end {
        return true;
    }
    if let Ok(text) = fs::read_to_string(makeup_file()) {
        if makeup_window_text(&text, now.date_naive(), now.hour() * 60 + now.minute()) {
            return true;
        }
    }
    approved_makeup() || extended_session()
}

/// 2026-12-03 (user decision): a session paused for alerts is extended by the time it lost
/// (Core table learning_pauses), so learning may go on after the night window or the make-up
/// ends. Read from the read-only cache; any error means no.
pub const EXTENDED_SESSION_SQL: &str = "WITH s AS ( \
  SELECT start_at, end_at FROM learning_makeup_windows WHERE end_at > now() - interval '12 hours' \
  UNION ALL \
  SELECT (date_trunc('day', now() AT TIME ZONE :'tz') - CASE WHEN extract(hour FROM now() AT TIME ZONE :'tz') < :'h0'::int THEN interval '1 day' ELSE interval '0' END \
          + make_interval(hours => :'h0'::int)) AT TIME ZONE :'tz', \
         (date_trunc('day', now() AT TIME ZONE :'tz') - CASE WHEN extract(hour FROM now() AT TIME ZONE :'tz') < :'h0'::int THEN interval '1 day' ELSE interval '0' END \
          + make_interval(hours => :'h1'::int)) AT TIME ZONE :'tz') \
SELECT 1 FROM s WHERE now() >= start_at AND now() < end_at + (SELECT coalesce(sum(ended_at - started_at), interval '0') \
  FROM learning_pauses p WHERE p.started_at >= s.start_at AND p.started_at < s.end_at + interval '12 hours') LIMIT 1";

pub(crate) fn extended_session() -> bool {
    let hours = env("NORAS_LEARNING_HOURS", "0-5");
    let (h0, h1) = hours.split_once('-').unwrap_or(("0", "5"));
    let tz = env("NORAS_TZ", "Asia/Bangkok");
    psql("noras_cache", EXTENDED_SESSION_SQL, &[("tz", tz.as_str()), ("h0", h0.trim()), ("h1", h1.trim())])
        .map(|r| !r.is_empty())
        .unwrap_or(false)
}

/// A make-up session the administrator approved on Discord (table learning_makeup_windows,
/// read from the read-only cache; 2026-11-26). Any error means no.
pub(crate) fn approved_makeup() -> bool {
    psql("noras_cache", "SELECT 1 FROM learning_makeup_windows WHERE now() >= start_at AND now() < end_at LIMIT 1", &[])
        .map(|r| !r.is_empty())
        .unwrap_or(false)
}
