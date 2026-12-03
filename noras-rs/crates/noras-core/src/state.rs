//! Shared application state (FastAPI's app.state).
use crate::analysis::service::AnalysisSettings;
use crate::db::Pool;
use crate::log_intelligence::PatternDetector;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Clone)]
pub struct AppState {
    pub pool: Option<Pool>,
    pub pattern_detector: Arc<Mutex<PatternDetector>>,
    pub zabbix_webhook_token: String,
    pub zabbix_timezone: chrono_tz::Tz,
    pub analysis_settings: AnalysisSettings,
    /// set when a switch reports a port up (syslog), so the topology job runs at once
    pub topology_wake: Arc<Notify>,
    /// run the skill catalogue job now (after an admin action)
    pub skills_refresh: Option<Arc<Notify>>,
}
