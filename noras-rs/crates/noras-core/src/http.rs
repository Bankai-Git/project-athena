//! One shared HTTP client; each call sets its own timeout.
use once_cell::sync::Lazy;
use std::time::Duration;

static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .expect("http client")
});

pub fn client() -> reqwest::Client {
    CLIENT.clone()
}

/// A short name for a transport error, like Python's exception class names in messages.
pub fn kind(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "TimeoutError"
    } else if e.is_connect() {
        "URLError"
    } else if e.is_decode() {
        "JSONDecodeError"
    } else if e.is_status() {
        "HTTPError"
    } else {
        "URLError"
    }
}

pub fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s.max(0.001))
}
