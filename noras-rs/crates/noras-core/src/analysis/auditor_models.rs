//! The auditor's Gemini models (user decisions 2026-12-04, grill-me Q1–Q6):
//! * Q1: a chain of free-tier text models, tried in order (NORAS_AUDITOR_MODELS).
//! * Q2: overload / 500 / 504 / per-minute limit -> the next model now, this one rests 2 minutes;
//!   daily quota -> this one is skipped until Google's day ends (midnight Pacific); a refusal
//!   (400/404) -> skipped 24 h.
//! * Q3/Q4: the API shows no limits, so Core counts every request and token per model and skips a
//!   model BEFORE sending when the request would go over its limit. Limits: NORAS_AUDITOR_LIMITS
//!   ("3.8-flash=10/250000/250" = RPM/TPM(input)/RPD, from the AI Studio page) or learned from a
//!   429 (90 % of what was used). Input tokens are estimated from characters; the ratio is
//!   corrected by every answer.
//! * Q6: every attempt is kept in auditor.model_calls for the report.
//!
//! 2026-12-05 (user, grill Q1-Q9): two orders. Light jobs (guard topic check, steer, topic plan,
//! exam leak) try lite first: NORAS_AUDITOR_MODELS_LIGHT; heavy jobs (certificate, night audit)
//! try the strongest first: NORAS_AUDITOR_MODELS_HEAVY, then the light-only models as a last
//! resort, marked small (`_small_model`). 3.7-flash and 3.5-flash are dropped (never answered).
//! At most MAX_TRIES models per question (resting models are not tried and do not count). A 429
//! rests the model for Google's Retry-After or 60 s; per-minute limits are no longer guessed from
//! 429s (they came out as TPM 1000 / RPM 1 and hid working models); NORAS_AUDITOR_LIMITS and the
//! daily quota learned from quota errors still apply. NORAS_AUDITOR_MODELS is no longer read.
use crate::config::env;
use crate::db::Pool;
use crate::integrations::gemini::{Answer, GeminiClient, GeminiError, Outcome};
use chrono::{DateTime, Duration, TimeZone, Utc};
use noras_common::head;
use serde_json::Value;
use std::collections::HashMap;

pub const DEFAULT_LIGHT: &str = "gemini-3.5-flash-lite,gemini-3.1-flash-lite,gemini-3.6-flash,gemini-3.8-flash,gemini-4-hydrogen";
pub const DEFAULT_HEAVY: &str = "gemini-4-hydrogen,gemini-3.8-flash,gemini-3.6-flash";
/// Models tried for one question (grill Q6).
pub const MAX_TRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Light,
    Heavy,
}

/// How long a model rests after a 429: Google's Retry-After, else 60 s, at most an hour (Q4).
pub fn rate_rest_secs(retry_after: Option<i64>) -> i64 {
    match retry_after {
        Some(n) if n > 0 => n.min(3600),
        _ => 60,
    }
}

/// Per-job caps in questions (grill Q7/Q9): NORAS_AUDITOR_CAPS "guard=15,steer=6,plan=3,night_parts=6,night_total=150".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caps {
    pub guard: i64,
    pub steer: i64,
    pub plan: i64,
    pub night_parts: i64,
    pub night_total: i64,
}

pub fn parse_caps(s: &str) -> Caps {
    let mut c = Caps { guard: 15, steer: 6, plan: 3, night_parts: 6, night_total: 150 };
    for item in s.split(',') {
        let Some((k, v)) = item.split_once('=') else { continue };
        let Some(n) = v.trim().parse::<i64>().ok().filter(|n| *n > 0) else { continue };
        match k.trim() {
            "guard" => c.guard = n,
            "steer" => c.steer = n,
            "plan" => c.plan = n,
            "night_parts" => c.night_parts = n,
            "night_total" => c.night_total = n,
            _ => {}
        }
    }
    c
}

pub fn caps() -> Caps {
    parse_caps(&env("NORAS_AUDITOR_CAPS", ""))
}
pub const REST_MINUTES: i64 = 2;
pub const REFUSED_HOURS: i64 = 24;
/// How long one request may take: 45 s plus 3 s per thousand input tokens (2026-12-04 17:13: a
/// hung 3.8-flash and 3.7-flash each held a 44-token request for the whole 180 s).
pub fn request_timeout(est_tokens: i64) -> f64 {
    (45.0 + est_tokens as f64 / 1000.0 * 3.0).min(180.0)
}

/// After the whole chain failed once (all busy), one more round after this pause.
pub const SECOND_ROUND_SECS: u64 = 20;

/// "gemini-" may be left out in the settings.
pub fn full_name(m: &str) -> String {
    let m = m.trim().to_lowercase();
    if m.starts_with("gemini-") || m.starts_with("gemma-") { m } else { format!("gemini-{m}") }
}

fn model_list(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in s.split(',').filter(|m| !m.trim().is_empty()).map(full_name) {
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// (model, small) in the order to try: small = a light-only model answering a heavy job (Q2).
pub fn chain(tier: Tier) -> Vec<(String, bool)> {
    let light = model_list(&env("NORAS_AUDITOR_MODELS_LIGHT", DEFAULT_LIGHT));
    match tier {
        Tier::Light => light.into_iter().map(|m| (m, false)).collect(),
        Tier::Heavy => {
            let heavy = model_list(&env("NORAS_AUDITOR_MODELS_HEAVY", DEFAULT_HEAVY));
            let rest: Vec<(String, bool)> = light.into_iter().filter(|m| !heavy.contains(m)).map(|m| (m, true)).collect();
            heavy.into_iter().map(|m| (m, false)).chain(rest).collect()
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limits {
    pub rpm: Option<i64>,
    pub tpm: Option<i64>,
    pub rpd: Option<i64>,
}

/// "3.8-flash=10/250000/250, 4-hydrogen=5/-/100" ("-" = unknown).
pub fn parse_limits(s: &str) -> HashMap<String, Limits> {
    let mut out = HashMap::new();
    for item in s.split(',') {
        let Some((m, v)) = item.split_once('=') else { continue };
        let n: Vec<Option<i64>> = v.split('/').map(|x| x.trim().replace('_', "").parse::<i64>().ok().filter(|n| *n > 0)).collect();
        if n.len() == 3 {
            out.insert(full_name(m), Limits { rpm: n[0], tpm: n[1], rpd: n[2] });
        }
    }
    out
}

/// What a model already used: requests and input tokens in the last minute, requests today
/// (Google's day: since midnight Pacific).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Used {
    pub minute_requests: i64,
    pub minute_tokens: i64,
    pub day_requests: i64,
}

/// Why a model is skipped before sending (None = send).
pub fn over_limit(l: &Limits, u: &Used, est_tokens: i64) -> Option<&'static str> {
    if l.rpd.map(|r| u.day_requests + 1 > r).unwrap_or(false) {
        return Some("rpd");
    }
    if l.rpm.map(|r| u.minute_requests + 1 > r).unwrap_or(false) {
        return Some("rpm");
    }
    if l.tpm.map(|t| u.minute_tokens > 0 && u.minute_tokens + est_tokens > t).unwrap_or(false) {
        return Some("tpm");
    }
    None
}

/// The next midnight in Google's time zone (America/Los_Angeles), when the daily quota resets.
pub fn next_pacific_midnight(now: DateTime<Utc>) -> DateTime<Utc> {
    let la = chrono_tz::America::Los_Angeles;
    let day = now.with_timezone(&la).date_naive() + Duration::days(1);
    la.from_local_datetime(&day.and_hms_opt(0, 0, 0).unwrap()).earliest().map(|t| t.with_timezone(&Utc)).unwrap_or(now + Duration::hours(24))
}

pub fn pacific_midnight_before(now: DateTime<Utc>) -> DateTime<Utc> {
    next_pacific_midnight(now) - Duration::hours(24)
}

/// Characters per input token, corrected by a real answer (moving average).
pub fn corrected_ratio(old: f64, chars: usize, tokens: i64) -> f64 {
    if tokens <= 0 || chars == 0 {
        return old;
    }
    let seen = chars as f64 / tokens as f64;
    (old * 0.7 + seen * 0.3).clamp(0.5, 8.0)
}

pub fn estimate(chars: usize, ratio: f64) -> i64 {
    (chars as f64 / ratio.max(0.5)).ceil() as i64
}

struct State {
    pause_until: Option<DateTime<Utc>>,
    learned: Limits,
    ratio: f64,
}

async fn state(pool: &Pool, model: &str) -> State {
    let row: Option<(Option<DateTime<Utc>>, Option<i32>, Option<i64>, Option<i32>, f64)> = sqlx::query_as(
        "SELECT pause_until, learned_rpm, learned_tpm, learned_rpd, chars_per_token FROM auditor.model_state WHERE model = $1")
        .bind(model).fetch_optional(pool).await.ok().flatten();
    match row {
        Some((p, rpm, tpm, rpd, r)) => State { pause_until: p, learned: Limits { rpm: rpm.map(i64::from), tpm, rpd: rpd.map(i64::from) }, ratio: r },
        None => State { pause_until: None, learned: Limits::default(), ratio: 3.0 },
    }
}

async fn used(pool: &Pool, model: &str, now: DateTime<Utc>) -> Used {
    let (minute_requests, minute_tokens): (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(greatest(input_tokens, est_input_tokens)), 0)::bigint FROM auditor.model_calls \
         WHERE model = $1 AND at > $2 - interval '60 seconds'")
        .bind(model).bind(now).fetch_one(pool).await.unwrap_or((0, 0));
    let day_requests: i64 = sqlx::query_scalar("SELECT count(*) FROM auditor.model_calls WHERE model = $1 AND at >= $2")
        .bind(model).bind(pacific_midnight_before(now)).fetch_one(pool).await.unwrap_or(0);
    Used { minute_requests, minute_tokens, day_requests }
}

async fn log_call(pool: &Pool, model: &str, outcome: Outcome, a: Option<&Answer>, est: i64, error: &str) {
    let _ = sqlx::query("INSERT INTO auditor.model_calls (model, outcome, input_tokens, output_tokens, thought_tokens, est_input_tokens, error) VALUES ($1,$2,$3,$4,$5,$6,$7)")
        .bind(model).bind(outcome.as_str()).bind(a.map(|a| a.input_tokens).unwrap_or(0)).bind(a.map(|a| a.output_tokens).unwrap_or(0))
        .bind(a.map(|a| a.thought_tokens).unwrap_or(0)).bind(est).bind(head(error, 300)).execute(pool).await;
}

async fn set_state(pool: &Pool, model: &str, pause_until: Option<DateTime<Utc>>, reason: &str, learned: Option<Limits>, ratio: Option<f64>) {
    let l = learned.unwrap_or_default();
    let _ = sqlx::query("INSERT INTO auditor.model_state (model, pause_until, reason, learned_rpm, learned_tpm, learned_rpd, chars_per_token) \
                         VALUES ($1,$2,$3,$4,$5,$6,coalesce($7, 3.0)) ON CONFLICT (model) DO UPDATE SET \
                         pause_until = CASE WHEN $8 THEN $2 ELSE auditor.model_state.pause_until END, \
                         reason = CASE WHEN $8 THEN $3 ELSE auditor.model_state.reason END, \
                         learned_rpm = coalesce(least($4, auditor.model_state.learned_rpm), $4, auditor.model_state.learned_rpm), \
                         learned_tpm = coalesce(least($5, auditor.model_state.learned_tpm), $5, auditor.model_state.learned_tpm), \
                         learned_rpd = coalesce(least($6, auditor.model_state.learned_rpd), $6, auditor.model_state.learned_rpd), \
                         chars_per_token = coalesce($7, auditor.model_state.chars_per_token), updated_at = now()")
        .bind(model).bind(pause_until).bind(reason).bind(l.rpm.map(|v| v as i32)).bind(l.tpm).bind(l.rpd.map(|v| v as i32)).bind(ratio)
        .bind(!reason.is_empty()).execute(pool).await;
}

static ALL_DOWN_NOTICE: once_cell::sync::Lazy<tokio::sync::Mutex<Option<DateTime<Utc>>>> = once_cell::sync::Lazy::new(Default::default);

/// One answer from the first model in the chain that can take the request (two rounds).
/// `quick` = seconds per model (the guard's topic check, 2026-12-05): one round, a slow model is
/// left after that many seconds for the next one (live: gemini-4-hydrogen took 34 s, 3.6-flash 5 s),
/// and no "all models down" notice (nothing is checked again later).
/// Answer = (value, model, small).
pub async fn ask_chain_with(pool: &Pool, g: &GeminiClient, system: &str, input: &str, schema: &Value, max_tokens: i64,
                            tier: Tier, quick: Option<f64>) -> Result<(Value, String, bool), GeminiError> {
    let configured = parse_limits(&env("NORAS_AUDITOR_LIMITS", ""));
    let chars = system.chars().count() + input.chars().count();
    let mut notes: Vec<String> = Vec::new();
    let mut only_limits = true;
    let mut tries = 0usize;
    'rounds: for round in 0..(if quick.is_some() { 1 } else { 2 }) {
        if round == 1 {
            tokio::time::sleep(std::time::Duration::from_secs(SECOND_ROUND_SECS)).await;
        }
        for (model, small) in chain(tier) {
            if tries >= MAX_TRIES {
                notes.push(format!("{MAX_TRIES} models tried"));
                break 'rounds;
            }
            let now = Utc::now();
            let st = state(pool, &model).await;
            if st.pause_until.map(|p| p > now).unwrap_or(false) {
                notes.push(format!("{model}: rests"));
                continue;
            }
            let est = estimate(chars, st.ratio);
            let limits = configured.get(&model).copied().unwrap_or(st.learned);
            let u = used(pool, &model, now).await;
            if let Some(why) = over_limit(&limits, &u, est) {
                notes.push(format!("{model}: would pass its {why}"));
                continue;
            }
            tries += 1;
            let res = g.ask_once(&model, system, input, schema, max_tokens, quick.unwrap_or(request_timeout(est))).await;
            let now = Utc::now(); // rests count from the failure, not from the start of the request
            match res {
                Ok(a) => {
                    log_call(pool, &model, Outcome::Ok, Some(&a), est, "").await;
                    set_state(pool, &model, None, "", None, Some(corrected_ratio(st.ratio, chars, a.input_tokens))).await;
                    return Ok((a.value, model, small));
                }
                Err(e) => {
                    log_call(pool, &model, e.outcome, None, est, &e.message).await;
                    notes.push(format!("{model}: {}", e.outcome.as_str()));
                    match e.outcome {
                        // a quick check's own short wait is no reason to rest the model for the night audit
                        Outcome::Overloaded if quick.is_some() && e.message.contains("imeout") => only_limits = false,
                        Outcome::Overloaded | Outcome::BadAnswer => {
                            only_limits = false;
                            set_state(pool, &model, Some(now + Duration::minutes(REST_MINUTES)), e.outcome.as_str(), None, None).await;
                        }
                        // Q4: rest for Google's Retry-After (or 60 s); nothing is guessed about the limit
                        Outcome::RateLimit => {
                            set_state(pool, &model, Some(now + Duration::seconds(rate_rest_secs(e.retry_after))), "rate_limit", None, None).await;
                        }
                        Outcome::Quota => {
                            let learned = configured.get(&model).is_none().then_some(Limits { rpm: None, tpm: None, rpd: Some((u.day_requests * 9 / 10).max(1)) });
                            set_state(pool, &model, Some(next_pacific_midnight(now)), "quota", learned, None).await;
                        }
                        Outcome::Refused => {
                            only_limits = false;
                            set_state(pool, &model, Some(now + Duration::hours(REFUSED_HOURS)), "refused", None, None).await;
                        }
                        Outcome::Ok => {}
                    }
                }
            }
        }
    }
    let mut last = ALL_DOWN_NOTICE.lock().await;
    if quick.is_none() && last.map(|t| Utc::now() - t > Duration::hours(6)).unwrap_or(true) {
        *last = Some(Utc::now());
        crate::analysis::auditor::notify(&format!("⚠️ ผู้ตรวจการเรียก Gemini ไม่ได้ทุกรุ่น ({}) · ส่วนที่ไม่ได้ตรวจจะตรวจย้อนหลังภายใน 12 ชม.", head(&notes.join("; "), 600))).await;
    }
    Err(GeminiError { message: format!("no Gemini model could answer: {}", head(&notes.join("; "), 400)), limited: only_limits })
}

/// One Thai line per model used since `since` (auditor Q6): answers, failures by kind, tokens,
/// and today's requests against the known daily limit.
pub async fn usage_lines(pool: &Pool, since: DateTime<Utc>) -> Vec<String> {
    let rows: Vec<(String, String, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT model, outcome, count(*), coalesce(sum(input_tokens), 0)::bigint, coalesce(sum(output_tokens), 0)::bigint, \
                coalesce(sum(thought_tokens), 0)::bigint FROM auditor.model_calls WHERE at >= $1 GROUP BY 1, 2 ORDER BY 1, 2")
        .bind(since).fetch_all(pool).await.unwrap_or_default();
    let configured = parse_limits(&env("NORAS_AUDITOR_LIMITS", ""));
    let mut models: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    models.dedup();
    let mut out = Vec::new();
    for model in models {
        let mine: Vec<&(String, String, i64, i64, i64, i64)> = rows.iter().filter(|r| r.0 == model).collect();
        let ok = mine.iter().filter(|r| r.1 == "ok").map(|r| r.2).sum::<i64>();
        let fails: Vec<String> = mine.iter().filter(|r| r.1 != "ok").map(|r| format!("{}×{}", r.1, r.2)).collect();
        let (i, o, t) = mine.iter().fold((0, 0, 0), |a, r| (a.0 + r.3, a.1 + r.4, a.2 + r.5));
        let st = state(pool, &model).await;
        let l = configured.get(&model).copied().unwrap_or(st.learned);
        let day = used(pool, &model, Utc::now()).await.day_requests;
        let pct = l.rpd.map(|r| format!(" · วันนี้ {day}/{r} ครั้ง ({}%)", day * 100 / r.max(1))).unwrap_or_else(|| format!(" · วันนี้ {day} ครั้ง (ยังไม่รู้ลิมิต)"));
        out.push(format!("• {model}: สำเร็จ {ok}{} · token เข้า {i} / ออก {o} / คิด {t}{pct}",
                         if fails.is_empty() { String::new() } else { format!(" · ไม่สำเร็จ {}", fails.join(", ")) }));
    }
    out
}

#[cfg(test)]
#[path = "auditor_models_tests.rs"]
mod tests;
