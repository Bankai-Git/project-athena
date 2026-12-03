//! Selected-log intake and count-spike detection (signals only, never incidents).
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct PatternSettings {
    pub window_seconds: i64,
    pub baseline_windows: i64,
    pub minimum_baseline_windows: usize,
    pub minimum_events: i64,
    pub sigma_multiplier: f64,
}

impl PatternSettings {
    pub fn from_env() -> Self {
        use crate::config::*;
        Self { window_seconds: env_i64("LOG_PATTERN_WINDOW_SECONDS", 300), baseline_windows: env_i64("LOG_PATTERN_BASELINE_WINDOWS", 24),
               minimum_baseline_windows: env_i64("LOG_PATTERN_MIN_BASELINE_WINDOWS", 6) as usize,
               minimum_events: env_i64("LOG_PATTERN_MIN_EVENTS", 10), sigma_multiplier: env_f64("LOG_PATTERN_SIGMA_MULTIPLIER", 3.0) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PatternSignal {
    pub source: String,
    pub event_type: String,
    pub window_start: i64,
    pub observed_count: usize,
    pub baseline_mean: f64,
    pub threshold: i64,
    pub evidence_event_ids: Vec<Uuid>,
}

#[derive(Default)]
pub struct PatternDetector {
    settings: Option<PatternSettings>,
    buckets: HashMap<(String, String), BTreeMap<i64, Vec<Uuid>>>,
    emitted: HashSet<(String, String, i64)>,
}

impl PatternDetector {
    pub fn new(settings: PatternSettings) -> Self {
        Self { settings: Some(settings), ..Default::default() }
    }

    pub fn observe(&mut self, source: &str, event_type: &str, event_id: Uuid, timestamp: i64) -> Option<PatternSignal> {
        let s = self.settings?;
        let window = timestamp.div_euclid(s.window_seconds);
        let buckets = self.buckets.entry((source.to_string(), event_type.to_string())).or_default();
        buckets.entry(window).or_default().push(event_id);
        let nonempty: Vec<f64> = ((window - s.baseline_windows)..window)
            .filter_map(|i| buckets.get(&i).filter(|v| !v.is_empty()).map(|v| v.len() as f64)).collect();
        let current = buckets[&window].clone();
        let key = (source.to_string(), event_type.to_string(), window);
        let prune = |b: &mut BTreeMap<i64, Vec<Uuid>>| b.retain(|w, _| *w >= window - s.baseline_windows);
        if nonempty.len() < s.minimum_baseline_windows || self.emitted.contains(&key) {
            prune(buckets);
            return None;
        }
        let mean = nonempty.iter().sum::<f64>() / nonempty.len() as f64;
        let variance = nonempty.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / nonempty.len() as f64;
        let threshold = s.minimum_events.max((mean + s.sigma_multiplier * variance.sqrt()).ceil() as i64);
        prune(buckets);
        if (current.len() as i64) < threshold {
            return None;
        }
        self.emitted.insert(key);
        Some(PatternSignal { source: source.into(), event_type: event_type.into(), window_start: window * s.window_seconds,
                             observed_count: current.len(), baseline_mean: mean, threshold, evidence_event_ids: current })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spike_after_a_baseline() {
        let s = PatternSettings { window_seconds: 60, baseline_windows: 4, minimum_baseline_windows: 2, minimum_events: 3, sigma_multiplier: 1.0 };
        let mut d = PatternDetector::new(s);
        for w in 0..3 {
            assert!(d.observe("sw", "link", Uuid::new_v4(), w * 60).is_none());
        }
        let mut sig = None;
        for _ in 0..3 {
            sig = d.observe("sw", "link", Uuid::new_v4(), 3 * 60 + 5).or(sig);
        }
        let sig = sig.expect("spike");
        assert_eq!((sig.window_start, sig.observed_count, sig.threshold), (180, 3, 3));
        assert!(d.observe("sw", "link", Uuid::new_v4(), 3 * 60 + 6).is_none(), "one signal per window");
    }
}
