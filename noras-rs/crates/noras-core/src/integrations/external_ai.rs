//! Any OpenAI-compatible chat API used as the external AI (user decision 2026-11-25).
//! Base URL, model and key come from EXTERNAL_AI_* settings, so the external AI can always be
//! swapped or removed (EXTERNAL_AI_ENABLED=false keeps the whole analysis on the host).
use crate::http;
use noras_common::head;
use serde_json::{json, Value};
use std::time::Duration;

/// Pauses before retrying a transient failure (network error, 429, 5xx); then fall back.
pub const RETRY_PAUSES: [f64; 2] = [2.0, 5.0];

/// 2026-11-30 (user decision): one request to the external AI at a time, at most 50 messages each
/// (Typhoon answers HTTP 422 "too_long" above 50).
pub const MAX_MESSAGES: usize = 50;
/// How long a request waits for the one before it to finish.
pub const GATE_WAIT_SECONDS: u64 = 900;
static GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static GATE_POOL: once_cell::sync::OnceCell<crate::db::Pool> = once_cell::sync::OnceCell::new();
/// pg_advisory_lock key shared by Core and the Discord bot (both reach the same database).
const GATE_LOCK: i64 = 0x4E4F_5241_5354_5950; // "NORASTYP"

/// Let the gate also wait for the other N.O.R.A.S. process (Core <-> discord-bot) via the database.
pub fn set_gate_pool(pool: crate::db::Pool) {
    let _ = GATE_POOL.set(pool);
}

/// How many messages a request may still grow by, planned BEFORE it is sent (user rule 2026-11-30:
/// plan to stay within MAX_MESSAGES, never cut at the limit). `fixed` = messages that are always
/// there, `reserve` = messages kept free for what follows (e.g. a closing instruction).
pub const fn room(fixed: usize, reserve: usize) -> usize {
    MAX_MESSAGES.saturating_sub(fixed + reserve)
}

/// Fold a conversation history into at most `room` messages: the newest turns stay as they are,
/// older ones become ONE summary message at the front (nothing is silently dropped; very old text
/// is shortened). History alternates user/assistant and never holds tool messages.
pub fn fold_history(history: &[Value], room: usize, summary_chars: usize) -> Vec<Value> {
    if history.len() <= room {
        return history.to_vec();
    }
    // keep an even number of the newest (whole question/answer pairs), one slot for the summary
    let mut keep = room.saturating_sub(1);
    keep -= keep % 2;
    let (old, new) = history.split_at(history.len() - keep);
    let mut lines = Vec::new();
    for m in old {
        let who = if m["role"] == "assistant" { "AI" } else { "ผู้ใช้" };
        lines.push(format!("{who}: {}", m["content"].as_str().unwrap_or("").replace('\n', " ")));
    }
    let mut text = lines.join("\n");
    if text.chars().count() > summary_chars {
        // keep the most recent part of the old text
        let skip = text.chars().count() - summary_chars;
        text = format!("…{}", text.chars().skip(skip).collect::<String>());
    }
    let mut out = vec![json!({"role": "user", "content": format!("<<<EARLIER CONVERSATION ({} messages, condensed)\n{text}\nEARLIER CONVERSATION>>>", old.len())}),
                       json!({"role": "assistant", "content": "รับทราบบทสนทนาก่อนหน้าแล้ว"})];
    // the summary pair takes 2 slots: drop one more old pair from `new` if needed
    let mut new = new.to_vec();
    while out.len() + new.len() > room && new.len() >= 2 {
        new.drain(..2);
    }
    out.extend(new);
    out
}

#[derive(Debug, Clone)]
pub struct ExternalAIError(pub String);
impl std::fmt::Display for ExternalAIError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ExternalAIError {}

#[derive(Clone)]
pub struct ExternalAIClient {
    /// Data may only leave the host encrypted (user requirement 2026-11-25).
    pub encrypted: bool,
    /// The model runs on this host (Ollama): nothing leaves it, so plain http is fine (2026-11-30).
    pub on_host: bool,
    /// gpt-oss: "low" (2026-11-30: at "medium" it spent all 2000 tokens thinking, 215 s, no call).
    pub reasoning_effort: Option<String>,
    url: String,
    key: String,
    pub model: String,
    timeout: f64,
    /// 2026-12-04 (auditor Q7): learning and exam calls are kept (masked) for the auditor AI.
    pub record_as: Option<&'static str>,
}

impl ExternalAIClient {
    pub fn new(base_url: &str, api_key: &str, model: &str, timeout: f64) -> Self {
        Self { encrypted: base_url.trim().to_lowercase().starts_with("https://"), on_host: false, reasoning_effort: None,
               url: format!("{}/chat/completions", base_url.trim_end_matches('/')), key: api_key.to_string(),
               model: model.to_string(), timeout, record_as: None }
    }

    /// Keep every call of this client in auditor.ai_calls under `purpose`.
    pub fn recorded(mut self, purpose: &'static str) -> Self {
        self.record_as = Some(purpose);
        self
    }

    /// Tests only: a plain-http mock that counts as encrypted.
    #[cfg(test)]
    pub fn for_test(base_url: &str, model: &str) -> Self {
        Self { encrypted: true, ..Self::new(base_url, "k", model, 30.0) }
    }

    /// The local model that chooses the tools (gpt-oss on Ollama, user decision 2026-11-30).
    pub fn on_host(base_url: &str, model: &str, timeout: f64, reasoning_effort: &str) -> Self {
        let effort = (!reasoning_effort.is_empty()).then(|| reasoning_effort.to_string());
        Self { on_host: true, reasoning_effort: effort, ..Self::new(base_url, "", model, timeout) }
    }

    pub fn from_env(timeout: f64) -> Self {
        use crate::config::env_trim;
        Self::new(&env_trim("EXTERNAL_AI_BASE_URL"), &env_trim("EXTERNAL_AI_API_KEY"), &env_trim("EXTERNAL_AI_MODEL"), timeout)
    }

    /// The assistant message (may hold `tool_calls`).
    pub async fn chat(&self, messages: &Value, tools: Option<&Value>, tool_choice: &str, max_tokens: i64, temperature: f64) -> Result<Value, ExternalAIError> {
        if !self.encrypted && !self.on_host {
            return Err(ExternalAIError("refusing to send: EXTERNAL_AI_BASE_URL is not https://".into()));
        }
        // The local model is not gated: nothing leaves the host and it has no message limit.
        let _gate = if self.on_host { None } else { Some(gate().await?) };
        if !self.on_host {
            let n = messages.as_array().map(Vec::len).unwrap_or(0);
            if n > MAX_MESSAGES {
                // The callers plan their size (room / fold_history); reaching here is a planning bug.
                tracing::error!("external AI request planned badly: {n} messages > {MAX_MESSAGES}; not sent");
                return Err(ExternalAIError(format!("request has {n} messages; the limit is {MAX_MESSAGES}")));
            }
        }
        let mut body = json!({"model": self.model, "messages": messages, "temperature": temperature, "max_tokens": max_tokens});
        if let Some(e) = &self.reasoning_effort {
            body["reasoning_effort"] = json!(e);
        }
        if let Some(t) = tools.filter(|t| t.as_array().map(|a| !a.is_empty()).unwrap_or(false)) {
            body["tools"] = t.clone();
            body["tool_choice"] = json!(tool_choice);
        }
        let payload = body.to_string();
        let mut data: Option<Value> = None;
        let pauses: Vec<Option<f64>> = RETRY_PAUSES.iter().map(|p| Some(*p)).chain(std::iter::once(None)).collect();
        for pause in pauses {
            let res = http::client().post(&self.url).timeout(http::secs(self.timeout))
                .header("Content-Type", "application/json").header("Authorization", format!("Bearer {}", self.key))
                .body(payload.clone()).send().await;
            let (error, retry) = match res {
                Ok(r) if r.status().is_success() => match r.json::<Value>().await {
                    Ok(v) => {
                        data = Some(v);
                        break;
                    }
                    Err(_) => return Err(ExternalAIError("external AI sent invalid JSON".into())),
                },
                Ok(r) => {
                    let code = r.status().as_u16();
                    (format!("external AI HTTP {code}"), code == 429 || code >= 500)
                }
                // Seen 2026-11-25: one transient URLError mid-analysis; the next call worked.
                Err(e) => (head(&format!("external AI request failed: {} ({e})", http::kind(&e)), 200), true),
            };
            match pause {
                Some(p) if retry => tokio::time::sleep(Duration::from_secs_f64(p)).await,
                _ => return Err(ExternalAIError(error)),
            }
        }
        let message = data.and_then(|d| d.pointer("/choices/0/message").cloned()).filter(Value::is_object)
            .ok_or_else(|| ExternalAIError("external AI response has no message".into()))?;
        if let (Some(purpose), Some(pool)) = (self.record_as, GATE_POOL.get()) {
            let prompt = crate::analysis::sanitize::mask(&messages_text(messages));
            let answer = crate::analysis::sanitize::mask(&noras_common::pyjson::text_or_empty(&message, "content"));
            let (pool, model) = (pool.clone(), self.model.clone());
            tokio::spawn(async move {
                if let Err(e) = sqlx::query("INSERT INTO auditor.ai_calls (purpose, model, prompt, answer) VALUES ($1,$2,$3,$4)")
                    .bind(purpose).bind(model).bind(prompt).bind(answer).execute(&pool).await {
                    tracing::warn!("Could not keep the {purpose} call for the auditor: {e}");
                }
            });
        }
        Ok(message)
    }
}

/// The text of a chat request, one "role: content" block per message.
pub fn messages_text(messages: &Value) -> String {
    messages.as_array().into_iter().flatten()
        .map(|m| format!("{}: {}", m["role"].as_str().unwrap_or(""), noras_common::pyjson::text_or_empty(m, "content")))
        .collect::<Vec<_>>().join("\n")
}

/// Held while one request to the external AI runs: the in-process permit, plus the database
/// advisory lock on its own connection (released when the connection goes back or drops).
pub struct GateGuard {
    _permit: tokio::sync::SemaphorePermit<'static>,
    conn: Option<sqlx::pool::PoolConnection<sqlx::Postgres>>,
}

impl Drop for GateGuard {
    fn drop(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            tokio::spawn(async move {
                let _ = sqlx::query("SELECT pg_advisory_unlock($1)").bind(GATE_LOCK).execute(&mut *conn).await;
            });
        }
    }
}

/// `noras-core diag gate-test <ms>`: take the gate like a real request, hold it, print the times.
pub async fn gate_test(hold_ms: u64) -> Result<String, ExternalAIError> {
    let asked = chrono::Utc::now();
    let g = gate().await?;
    let got = chrono::Utc::now();
    tokio::time::sleep(Duration::from_millis(hold_ms)).await;
    let db = g.conn.is_some();
    drop(g);
    tokio::time::sleep(Duration::from_millis(200)).await; // let the unlock run
    Ok(json!({"asked": asked.to_rfc3339(), "got": got.to_rfc3339(), "released": chrono::Utc::now().to_rfc3339(), "db_lock": db}).to_string())
}

async fn gate() -> Result<GateGuard, ExternalAIError> {
    let wait = Duration::from_secs(GATE_WAIT_SECONDS);
    let busy = || ExternalAIError(format!("external AI busy: waited {GATE_WAIT_SECONDS} s for the previous request"));
    let permit = tokio::time::timeout(wait, GATE.acquire()).await.map_err(|_| busy())?
        .map_err(|_| ExternalAIError("external AI gate closed".into()))?;
    let conn = match GATE_POOL.get() {
        Some(pool) => {
            let locked = tokio::time::timeout(wait, async {
                let mut conn = pool.acquire().await.ok()?;
                sqlx::query("SELECT pg_advisory_lock($1)").bind(GATE_LOCK).execute(&mut *conn).await.ok()?;
                Some(conn)
            }).await.map_err(|_| busy())?;
            if locked.is_none() {
                tracing::warn!("external AI gate: database lock unavailable; serialized in this process only");
            }
            locked
        }
        None => None,
    };
    Ok(GateGuard { _permit: permit, conn })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_keeps_newest_pairs_and_summarises_the_rest() {
        let h: Vec<Value> = (0..60).map(|i| json!({"role": if i % 2 == 0 {"user"} else {"assistant"}, "content": format!("m{i}")})).collect();
        let out = fold_history(&h, 39, 3000);
        assert!(out.len() <= 39);
        assert!(out[0]["content"].as_str().unwrap().contains("EARLIER CONVERSATION"));
        assert!(out[0]["content"].as_str().unwrap().contains("m0"));
        assert_eq!(out.last().unwrap()["content"], "m59");
        assert_eq!(out[2]["role"], "user");
        let short: Vec<Value> = h[..10].to_vec();
        assert_eq!(fold_history(&short, 39, 3000), short);
        assert_eq!(room(4, 7), 39);
    }
}
