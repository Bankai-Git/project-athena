//! User decisions 2026-12-04 evening (auditor models, grill-me Q1–Q6).
use super::*;

// 2026-12-05 (user, grill Q1-Q3): two orders; lite first for light jobs, the strongest first for
// heavy ones, lite models only as the heavy jobs' last resort (marked small); 3.7-flash and
// 3.5-flash are gone
#[test]
fn light_jobs_start_with_lite_and_heavy_jobs_with_the_strongest() {
    std::env::remove_var("NORAS_AUDITOR_MODELS_LIGHT");
    std::env::remove_var("NORAS_AUDITOR_MODELS_HEAVY");
    let light: Vec<String> = chain(Tier::Light).into_iter().map(|(m, _)| m).collect();
    assert_eq!(light, ["gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "gemini-3.6-flash", "gemini-3.8-flash", "gemini-4-hydrogen"]);
    let heavy = chain(Tier::Heavy);
    assert_eq!(heavy[0], ("gemini-4-hydrogen".to_string(), false));
    assert_eq!(heavy[1], ("gemini-3.8-flash".to_string(), false));
    assert_eq!(heavy[2], ("gemini-3.6-flash".to_string(), false));
    assert_eq!(&heavy[3..], &[("gemini-3.5-flash-lite".to_string(), true), ("gemini-3.1-flash-lite".to_string(), true)], "lite last, marked small");
    assert!(!chain(Tier::Light).iter().chain(heavy.iter()).any(|(m, _)| m == "gemini-3.7-flash" || m == "gemini-3.5-flash"));
    assert_eq!(full_name("3.5-flash-lite"), "gemini-3.5-flash-lite");
}

// Q4: a 429 rests the model for Google's Retry-After (or 60 s); no RPM/TPM is guessed any more
#[test]
fn a_429_rests_the_model_for_retry_after() {
    assert_eq!(rate_rest_secs(Some(37)), 37);
    assert_eq!(rate_rest_secs(None), 60);
    assert_eq!(rate_rest_secs(Some(0)), 60);
    assert_eq!(rate_rest_secs(Some(100_000)), 3600, "at most an hour");
}

// Q6/Q7/Q9: at most 3 models per question; per-job caps from NORAS_AUDITOR_CAPS
#[test]
fn caps_have_defaults_and_can_be_set() {
    assert_eq!(MAX_TRIES, 3);
    let d = parse_caps("");
    assert_eq!((d.guard, d.steer, d.plan, d.night_parts, d.night_total), (15, 6, 3, 6, 150));
    let c = parse_caps("guard=20, steer=4,night_total=80, bad, x=1");
    assert_eq!((c.guard, c.steer, c.plan, c.night_parts, c.night_total), (20, 4, 3, 6, 80));
    assert_eq!(parse_caps("guard=0").guard, 15, "0 or nonsense keeps the default");
}

#[test]
fn limits_are_read_from_the_settings() {
    let l = parse_limits("3.8-flash=10/250000/250, gemini-4-hydrogen=5/-/100, bad, x=1/2");
    assert_eq!(l["gemini-3.8-flash"], Limits { rpm: Some(10), tpm: Some(250_000), rpd: Some(250) });
    assert_eq!(l["gemini-4-hydrogen"], Limits { rpm: Some(5), tpm: None, rpd: Some(100) });
    assert_eq!(l.len(), 2);
}

#[test]
fn a_model_is_skipped_before_it_would_pass_a_limit() {
    let l = Limits { rpm: Some(10), tpm: Some(100_000), rpd: Some(250) };
    assert_eq!(over_limit(&l, &Used { minute_requests: 9, minute_tokens: 0, day_requests: 0 }, 1000), None);
    assert_eq!(over_limit(&l, &Used { minute_requests: 10, minute_tokens: 0, day_requests: 0 }, 1000), Some("rpm"));
    assert_eq!(over_limit(&l, &Used { minute_requests: 1, minute_tokens: 60_000, day_requests: 0 }, 50_000), Some("tpm"));
    assert_eq!(over_limit(&l, &Used { minute_requests: 0, minute_tokens: 0, day_requests: 0 }, 150_000), None, "a big first request is still tried");
    assert_eq!(over_limit(&l, &Used { minute_requests: 0, minute_tokens: 0, day_requests: 250 }, 10), Some("rpd"));
    assert_eq!(over_limit(&Limits::default(), &Used { minute_requests: 99, minute_tokens: 9_999_999, day_requests: 9999 }, 1), None, "unknown limits never block");
}

#[test]
fn the_daily_quota_ends_at_midnight_in_california() {
    // 2026-12-04 18:00 Bangkok = 03:00 PST the same day; quota resets 2026-12-05 00:00 PST = 15:00 Bangkok
    let now = DateTime::parse_from_rfc3339("2026-12-04T18:00:00+07:00").unwrap().with_timezone(&Utc);
    let next = next_pacific_midnight(now);
    assert_eq!(next.to_rfc3339(), "2026-12-05T08:00:00+00:00");
    assert_eq!(pacific_midnight_before(now).to_rfc3339(), "2026-12-04T08:00:00+00:00");
}

#[test]
fn the_token_estimate_follows_the_real_answers() {
    assert_eq!(estimate(3000, 3.0), 1000);
    let r = corrected_ratio(3.0, 1000, 1000); // Thai text: one char per token
    assert!((r - 2.4).abs() < 1e-9);
    assert_eq!(corrected_ratio(3.0, 1000, 0), 3.0);
    assert!(corrected_ratio(3.0, 10, 1000) >= 0.5);
}

#[test]
fn a_short_request_does_not_wait_three_minutes() {
    assert_eq!(request_timeout(44), 45.132);
    assert_eq!(request_timeout(40_000), 165.0);
    assert_eq!(request_timeout(500_000), 180.0);
}

// Q7: a long night gets at most night_parts parts (bigger ones), never more
#[test]
fn a_long_night_is_cut_into_at_most_the_capped_number_of_parts() {
    use crate::analysis::auditor::{night_chunks, night_chunks_capped};
    let t = DateTime::parse_from_rfc3339("2026-12-05T00:00:00+07:00").unwrap().with_timezone(&Utc);
    let calls: Vec<(DateTime<Utc>, String, String, String)> = (0..40).map(|i| (t, "learn".to_string(), format!("prompt {i} {}", "x".repeat(900)), "answer".to_string())).collect();
    assert!(night_chunks(&calls, 3000).len() > 6, "uncapped it is cut finer");
    let capped = night_chunks_capped(&calls, 3000, 6);
    assert!(capped.len() <= 6 && !capped.is_empty(), "{}", capped.len());
    assert_eq!(capped.concat().matches("=== ").count(), night_chunks(&calls, 3000).concat().matches("=== ").count(), "nothing is dropped");
}
