//! Gemini, the independent auditor AI (user decisions 2026-12-04: free tier, everything redacted by
//! Core before it leaves the host; one request goes to one model once, the model chain and the
//! token counters live in analysis/auditor_models.rs).
//!
//! Interactions API, which Google recommends for new code ("generateContent ... is considered a
//! legacy API", https://aistudio.google.com/llms.txt):
//!   POST https://generativelanguage.googleapis.com/v1beta/interactions
//!   headers x-goog-api-key, Api-Revision: 2026-05-20 (https://aistudio.google.com/docs/api-key)
//!   body {model, system_instruction, input, response_format: {type: "text", mime_type:
//!   "application/json", schema}, generation_config: {thinking_level, max_output_tokens}}
//!   (https://aistudio.google.com/docs/structured-output, https://aistudio.google.com/docs/thinking)
//! Response confirmed live 2026-12-04 17:57 (gemini-3.5-flash-lite; 3.8-flash answered 503 "high
//! demand"): {status: "completed", steps: [{type: "thought"}, {type: "model_output", content:
//! [{type: "text", text: "<JSON>"}]}], usage: {total_input_tokens, total_output_tokens,
//! total_thought_tokens, total_tokens}}. Other shapes are accepted as fallbacks.
//! Errors (https://aistudio.google.com/docs/api-errors.md): {"error": {"code": "<snake_case>",
//! "message"}}; 429 rate_limit_exceeded (per minute) / quota_exceeded (daily) / too_many_requests,
//! 503 service_unavailable (seen live). No rate-limit headers and no quota endpoint exist for an
//! API key (checked live 2026-12-04; limits are only on the AI Studio page behind a login).
use crate::http;
use noras_common::head;
use serde_json::{json, Value};

pub const ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
pub const API_REVISION: &str = "2026-05-20";

/// What one request to one model came to (decides the switch, auditor Q2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// 503 / 500 / 504 / network: busy for a moment
    Overloaded,
    /// 429 per-minute limit
    RateLimit,
    /// 429 daily quota
    Quota,
    /// 400 / 404 / 403: this model cannot take the request
    Refused,
    /// the answer came back but was unusable (no text, not JSON, cut short)
    BadAnswer,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Ok => "ok",
            Outcome::Overloaded => "overloaded",
            Outcome::RateLimit => "rate_limit",
            Outcome::Quota => "quota",
            Outcome::Refused => "refused",
            Outcome::BadAnswer => "bad_answer",
        }
    }
}

/// HTTP status + the error body's code/status -> outcome.
pub fn classify(http: u16, code: &str) -> Outcome {
    let c = code.to_lowercase();
    match http {
        429 if c.contains("quota") => Outcome::Quota,
        429 => Outcome::RateLimit,
        402 => Outcome::Quota,
        400 | 403 | 404 => Outcome::Refused,
        _ => Outcome::Overloaded,
    }
}

#[derive(Debug, Clone)]
pub struct GeminiError {
    pub message: String,
    /// rate limit or quota on every model: recorded as "not checked" (Q12)
    pub limited: bool,
}
impl std::fmt::Display for GeminiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for GeminiError {}

#[derive(Debug, Clone)]
pub struct CallError {
    pub outcome: Outcome,
    pub message: String,
    /// seconds Google asked us to wait (429), when it said
    pub retry_after: Option<i64>,
}

/// 2026-12-05 (grill Q4): the wait Google asks for after a 429: the Retry-After header (seconds),
/// else google.rpc.RetryInfo `retryDelay` ("37s") in the error body. Not seen live yet on this API.
pub fn retry_after_secs(header: Option<&str>, body: &Value) -> Option<i64> {
    if let Some(n) = header.and_then(|h| h.trim().parse::<i64>().ok()) {
        return Some(n);
    }
    body.pointer("/error/details").and_then(Value::as_array).into_iter().flatten()
        .filter_map(|d| d.get("retryDelay").and_then(Value::as_str))
        .filter_map(|t| t.trim().trim_end_matches('s').parse::<f64>().ok())
        .map(|f| f.ceil() as i64).next()
}

#[derive(Debug)]
pub struct Answer {
    pub value: Value,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub thought_tokens: i64,
}

#[derive(Clone)]
pub struct GeminiClient {
    url: String,
    key: String,
    timeout: f64,
}

impl GeminiClient {
    pub fn new(url: &str, key: &str, timeout: f64) -> Self {
        Self { url: url.into(), key: key.into(), timeout }
    }

    /// GEMINI_API_KEY (from ~/.config/noras-secrets/gemini.env).
    pub fn from_env() -> Option<Self> {
        use crate::config::{env, env_f64, env_trim};
        let key = env_trim("GEMINI_API_KEY");
        (!key.is_empty() && key.is_ascii()).then(|| Self::new(&env("GEMINI_URL", ENDPOINT), &key, env_f64("NORAS_AUDITOR_TIMEOUT_SECONDS", 180.0)))
    }

    pub fn body(model: &str, system: &str, input: &str, schema: &Value, max_tokens: i64) -> Value {
        json!({
            "model": model,
            "system_instruction": system,
            "input": input,
            "response_format": {"type": "text", "mime_type": "application/json", "schema": schema},
            "generation_config": {"thinking_level": "medium", "max_output_tokens": max_tokens},
        })
    }

    /// One request to one model (no retry: the chain decides what comes next).
    pub async fn ask_once(&self, model: &str, system: &str, input: &str, schema: &Value, max_tokens: i64, timeout: f64) -> Result<Answer, CallError> {
        if !self.url.starts_with("https://") {
            return Err(CallError { outcome: Outcome::Refused, message: "refusing to send: the Gemini URL is not https://".into(), retry_after: None });
        }
        let payload = Self::body(model, system, input, schema, max_tokens).to_string();
        let res = http::client().post(&self.url).timeout(http::secs(timeout.min(self.timeout)))
            .header("Content-Type", "application/json").header("x-goog-api-key", &self.key).header("Api-Revision", API_REVISION)
            .body(payload).send().await;
        match res {
            Ok(r) if r.status().is_success() => {
                let data: Value = r.json().await.map_err(|_| CallError { outcome: Outcome::BadAnswer, message: "Gemini sent invalid JSON".into(), retry_after: None })?;
                parse_answer(&data).map_err(|m| CallError { outcome: Outcome::BadAnswer, message: m, retry_after: None })
            }
            Ok(r) => {
                let status = r.status().as_u16();
                let header = r.headers().get("retry-after").and_then(|h| h.to_str().ok()).map(str::to_string);
                let body: Value = r.json().await.unwrap_or(Value::Null);
                let retry_after = retry_after_secs(header.as_deref(), &body);
                let code = body.pointer("/error/code").and_then(Value::as_str)
                    .or_else(|| body.pointer("/error/status").and_then(Value::as_str)).unwrap_or("").to_string();
                let msg = body.pointer("/error/message").and_then(Value::as_str).unwrap_or("");
                Err(CallError { outcome: classify(status, &code), message: head(&format!("HTTP {status} {code}: {msg}"), 200), retry_after })
            }
            Err(e) => Err(CallError { outcome: Outcome::Overloaded, message: head(&format!("request failed: {} ({e})", http::kind(&e)), 200), retry_after: None }),
        }
    }
}

/// The JSON answer and the tokens used, from an Interaction (or a generateContent-style) response.
pub fn parse_answer(data: &Value) -> Result<Answer, String> {
    if data.get("status").and_then(Value::as_str) == Some("incomplete") {
        return Err("Gemini stopped early (incomplete: output limit)".into());
    }
    let mut text = String::new();
    if let Some(t) = data.get("output_text").and_then(Value::as_str) {
        text = t.to_string();
    }
    if text.is_empty() {
        for step in data.get("steps").and_then(Value::as_array).into_iter().flatten() {
            if step.get("type").and_then(Value::as_str) == Some("model_output") {
                for block in step.get("content").and_then(Value::as_array).into_iter().flatten() {
                    if block.get("type").and_then(Value::as_str) == Some("text") {
                        text += block.get("text").and_then(Value::as_str).unwrap_or("");
                    }
                }
            }
        }
    }
    if text.is_empty() {
        for out in data.get("outputs").and_then(Value::as_array).into_iter().flatten() {
            if out.get("type").and_then(Value::as_str).unwrap_or("text") == "text" {
                text += out.get("text").and_then(Value::as_str).unwrap_or("");
            }
        }
    }
    if text.is_empty() {
        for part in data.pointer("/candidates/0/content/parts").and_then(Value::as_array).into_iter().flatten() {
            if !part.get("thought").and_then(Value::as_bool).unwrap_or(false) {
                text += part.get("text").and_then(Value::as_str).unwrap_or("");
            }
        }
    }
    if text.trim().is_empty() {
        return Err(format!("Gemini answer has no text: {}", head(&data.to_string(), 300)));
    }
    let value = crate::analysis::exam::parse_json(&text).map_err(|e| format!("Gemini answer is not JSON: {e}"))?;
    let n = |a: &str, b: &str| data.pointer(a).and_then(Value::as_i64).or_else(|| data.pointer(b).and_then(Value::as_i64)).unwrap_or(0);
    Ok(Answer {
        value,
        input_tokens: n("/usage/total_input_tokens", "/usageMetadata/promptTokenCount"),
        output_tokens: n("/usage/total_output_tokens", "/usageMetadata/candidatesTokenCount"),
        thought_tokens: n("/usage/total_thought_tokens", "/usageMetadata/thoughtsTokenCount"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-05 (grill Q4): how long Google asks us to wait after a 429: the Retry-After header,
    // else google.rpc.RetryInfo "retryDelay" in the error body
    #[test]
    fn retry_after_is_read_from_the_header_or_the_body() {
        assert_eq!(retry_after_secs(Some("30"), &Value::Null), Some(30));
        let body = json!({"error": {"code": 429, "details": [{"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "37s"}]}});
        assert_eq!(retry_after_secs(None, &body), Some(37));
        assert_eq!(retry_after_secs(None, &json!({"error": {"details": [{"retryDelay": "1.5s"}]}})), Some(2));
        assert_eq!(retry_after_secs(Some("Wed, 21 Oct 2015 07:28:00 GMT"), &Value::Null), None, "a date is not used");
        assert_eq!(retry_after_secs(None, &json!({"error": {}})), None);
    }

    #[test]
    fn the_request_follows_the_interactions_docs() {
        let b = GeminiClient::body("gemini-3.8-flash", "sys", "in", &json!({"type": "object"}), 500);
        assert_eq!(b["model"], "gemini-3.8-flash");
        assert_eq!(b["response_format"]["mime_type"], "application/json");
        assert_eq!(b["response_format"]["type"], "text");
        assert_eq!(b["generation_config"]["thinking_level"], "medium");
        assert!(b.get("temperature").is_none(), "Gemini 3.6+ ignores sampling settings");
    }

    #[test]
    fn the_live_answer_shape_is_read() {
        // trimmed from the real 2026-12-04 17:57 answer (gemini-3.5-flash-lite)
        let d = json!({"status": "completed", "object": "interaction", "model": "gemini-3.5-flash-lite",
            "steps": [{"type": "thought", "signature": "x"},
                      {"type": "model_output", "content": [{"type": "text", "text": "{\"is_command\": true, \"reason_th\": \"ใช่\"}"}]}],
            "usage": {"total_tokens": 324, "total_input_tokens": 35, "total_output_tokens": 53, "total_thought_tokens": 236}});
        let a = parse_answer(&d).unwrap();
        assert_eq!(a.value["is_command"], true);
        assert_eq!((a.input_tokens, a.output_tokens, a.thought_tokens), (35, 53, 236));
        let g = json!({"candidates": [{"content": {"parts": [{"text": "{\"ok\": 1}"}]}}], "usageMetadata": {"promptTokenCount": 7}});
        assert_eq!(parse_answer(&g).unwrap().input_tokens, 7);
        assert!(parse_answer(&json!({"status": "incomplete"})).is_err());
        assert!(parse_answer(&json!({"steps": []})).is_err());
    }

    #[test]
    fn errors_decide_the_switch() {
        assert_eq!(classify(503, "service_unavailable"), Outcome::Overloaded);
        assert_eq!(classify(429, "rate_limit_exceeded"), Outcome::RateLimit);
        assert_eq!(classify(429, "too_many_requests"), Outcome::RateLimit);
        assert_eq!(classify(429, "quota_exceeded"), Outcome::Quota);
        assert_eq!(classify(429, "RESOURCE_EXHAUSTED"), Outcome::RateLimit);
        assert_eq!(classify(404, "not_found"), Outcome::Refused);
        assert_eq!(classify(400, "invalid_argument"), Outcome::Refused);
        assert_eq!(classify(500, ""), Outcome::Overloaded);
    }

    #[tokio::test]
    async fn plain_http_is_refused() {
        let c = GeminiClient::new("http://example.invalid", "k", 5.0);
        assert!(c.ask_once("m", "s", "i", &json!({}), 10, 5.0).await.unwrap_err().message.contains("https"));
    }
}
