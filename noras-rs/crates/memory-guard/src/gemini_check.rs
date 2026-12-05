//! The guard's second opinion (user decisions 2026-12-05 Q1-Q5, Core: analysis/guard_check.rs):
//! when the word count says a cited page or a learning search is off the topic, ask Core, which
//! asks Gemini by meaning. Only Core's `applied: true` lets it through (shadow mode answers
//! `applied: false`); no token, no Core, a timeout or any odd answer is still a block (Q3).
use super::*;

pub const GUARD_TOKEN_FILE: &str = "/opt/data/noras/guard-core.token";

pub struct CoreCheck {
    pub url: String,
    pub token_file: PathBuf,
    pub timeout_secs: u64,
}

impl CoreCheck {
    pub fn from_env() -> Self {
        CoreCheck {
            url: env("NORAS_CORE_URL", "http://core:8000"),
            token_file: PathBuf::from(GUARD_TOKEN_FILE),
            timeout_secs: 30, // under the hook's 45 s (config.yaml, fail_closed: true)
        }
    }

    /// True only when Core answers `applied: true` for this page or search.
    pub fn lets_through(&self, kind: &str, session_id: &str, topic: &str, subject: &str, title: &str, excerpt: &str) -> bool {
        let Ok(token) = fs::read_to_string(&self.token_file) else { return false };
        let token = token.trim();
        if token.is_empty() {
            return false;
        }
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(self.timeout_secs)).build();
        let body = json!({"kind": kind, "session_id": session_id, "topic": topic, "subject": subject,
            "title": take_chars(title, 300), "excerpt": take_chars(excerpt, 3000)});
        let answer = agent.post(&format!("{}/internal/guard/topic-check", self.url.trim_end_matches('/')))
            .set("authorization", &format!("Bearer {token}")).send_json(body);
        match answer.ok().and_then(|r| r.into_json::<Value>().ok()) {
            Some(v) => v.get("applied").and_then(Value::as_bool).unwrap_or(false),
            None => {
                eprintln!("memory-guard: Gemini topic check did not answer ({kind})");
                false
            }
        }
    }
}

/// (title, text) of one page as `read_page_text` returns it ("url\ntitle\ntext...").
pub fn page_title_and_text(page: &str) -> (String, String) {
    let mut it = page.splitn(3, '\n');
    let _url = it.next();
    let title = it.next().unwrap_or("").trim().to_string();
    (title, it.next().unwrap_or("").trim().to_string())
}
