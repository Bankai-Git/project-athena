//! Time helpers: Python's datetime.fromisoformat and isoformat.
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};

/// Parse like Python 3.11+ datetime.fromisoformat. A time without an offset is taken as UTC
/// when `naive_utc` is true (what every caller in N.O.R.A.S. does next).
pub fn parse_iso(s: &str) -> Option<DateTime<FixedOffset>> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d);
    }
    let t = s.replacen(' ', "T", 1);
    if let Ok(d) = DateTime::parse_from_rfc3339(&t) {
        return Some(d);
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%dT%H:%M%:z", "%Y-%m-%dT%H%:z"] {
        if let Ok(d) = DateTime::parse_from_str(&t, f) {
            return Some(d);
        }
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%dT%H"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(&t, f) {
            return Some(Utc.from_utc_datetime(&n).fixed_offset());
        }
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).fixed_offset())
}

/// Python's datetime.isoformat() of an aware time: microseconds only when not zero.
pub fn isoformat<Tz: TimeZone>(t: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use chrono::Timelike;
    let fmt = if t.nanosecond() / 1000 == 0 { SecondsFormat::Secs } else { SecondsFormat::Micros };
    t.to_rfc3339_opts(fmt, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso() {
        assert_eq!(parse_iso("2026-11-27T08:22:10+00:00").unwrap().timestamp(), 1795767730);
        assert_eq!(parse_iso("2026-11-27 08:22:10").unwrap().timestamp(), 1795767730);
        assert_eq!(parse_iso("2026-11-27T15:22:10.5+07:00").unwrap().timestamp(), 1795767730);
        assert_eq!(parse_iso("2026-11-27T08:22:10Z").unwrap().timestamp(), 1795767730);
        assert!(parse_iso("nope").is_none());
        let t = parse_iso("2026-11-27T08:22:10.000123+00:00").unwrap();
        assert_eq!(isoformat(&t), "2026-11-27T08:22:10.000123+00:00");
        assert_eq!(isoformat(&parse_iso("2026-11-27T08:22:10+07:00").unwrap()), "2026-11-27T08:22:10+07:00");
    }
}
