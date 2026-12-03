//! Shared helpers for the N.O.R.A.S. Rust services (port of the Python helpers, 2026-11-29).
pub mod diff;
pub mod pyjson;
pub mod redact;
pub mod severity;
pub mod time;

/// Constant-time string compare (Python's hmac.compare_digest).
pub fn compare_digest(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0 && a.len() == b.len()
}

/// Python's secrets.token_urlsafe(n): n random bytes, base64url without padding.
pub fn token_urlsafe(n: usize) -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut buf = vec![0u8; n];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

/// First n characters (Python's s[:n]).
pub fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Last n characters (Python's s[-n:]).
pub fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

/// Character count (Python's len(str)).
pub fn clen(s: &str) -> usize {
    s.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn digest_and_slices() {
        assert!(compare_digest("Bearer x", "Bearer x"));
        assert!(!compare_digest("Bearer x", "Bearer y"));
        assert!(!compare_digest("Bearer", "Bearer x"));
        assert_eq!(token_urlsafe(24).len(), 32);
        assert_eq!(head("สวัสดี", 2), "สว");
        assert_eq!(tail("สวัสดี", 2), "ดี");
    }
}
