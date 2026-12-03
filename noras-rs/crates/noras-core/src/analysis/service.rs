//! Zabbix alert -> Hermes AI analysis -> Core database -> Zabbix Alerting.
//!
//! 1. Zabbix posts a problem to Core (webhook). Core stores the Event.
//! 2. For a new `zabbix.problem` with severity >= HERMES_MIN_SEVERITY (or severity 0, urgent),
//!    Core records an `alert_analyses` row and queues Outbox message `hermes.analyze_alert`.
//! 3. The worker analyzes the alert (pipeline), stores the answer, queues `zabbix.post_analysis`.
//! 4. The worker adds the answer to the Zabbix problem as a message; Zabbix Alerting notifies.
//!
//! Crash / power-loss safety (2026-11-26): settle time, boot grace, "resolved first" skip, a
//! fresh Hermes session per run, and interrupted runs are queued again.
use crate::analysis::pipeline::Analyzer;
use crate::db::{cut, Pool};
use crate::integrations::zabbix_api::ZabbixApiClient;
use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

pub const MSG_ANALYZE: &str = "hermes.analyze_alert";
pub const MSG_POST: &str = "zabbix.post_analysis";
/// Retry delays after attempt 1, 2, ...; after the last one the message fails.
pub const RETRY_DELAYS_MIN: [i64; 3] = [1, 5, 15];
pub const URGENT_SEVERITY: i64 = 0; // Zabbix "Not classified" (user decision 2026-11-26)

#[derive(Debug, Clone, Copy)]
pub struct AnalysisSettings {
    pub enabled: bool,
    pub min_severity: i64, // Zabbix: 2 Warning, 3 Average, 4 High, 5 Disaster
    pub settle_seconds: f64,
    pub boot_grace_seconds: f64,
}

impl Default for AnalysisSettings {
    fn default() -> Self {
        Self { enabled: false, min_severity: 2, settle_seconds: 120.0, boot_grace_seconds: 900.0 }
    }
}

impl AnalysisSettings {
    pub fn from_env() -> Self {
        use crate::config::*;
        Self { enabled: truthy("HERMES_ENABLED"), min_severity: env_i64("HERMES_MIN_SEVERITY", 2),
               settle_seconds: env_f64("ANALYSIS_SETTLE_SECONDS", 120.0), boot_grace_seconds: env_f64("ANALYSIS_BOOT_GRACE_SECONDS", 900.0) }
    }
}

/// Uptime of the host kernel Core runs on (the Docker Desktop VM), or None.
pub fn host_uptime_seconds() -> Option<f64> {
    std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()
}

/// When a newly received problem may be analyzed (settle + boot grace).
pub fn analysis_start_at(now: DateTime<Utc>, settings: &AnalysisSettings, uptime: Option<f64>) -> DateTime<Utc> {
    let ms = |s: f64| Duration::milliseconds((s * 1000.0) as i64);
    let mut start = now + ms(settings.settle_seconds);
    if let Some(up) = uptime {
        if up < settings.boot_grace_seconds {
            start = start.max(now + ms(settings.boot_grace_seconds - up));
        }
    }
    start
}

/// Python int(payload.get("severity_level", -1)), or None when it is not a number.
fn severity_level(payload: &Value) -> Option<i64> {
    match payload.get("severity_level") {
        None => Some(-1),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(Value::Bool(b)) => Some(*b as i64),
        _ => None,
    }
}

/// Severity 0 (Not classified): not knowing how bad it is, is the danger itself, so it is
/// analyzed at once and before everything else (user decision 2026-11-26).
pub fn is_urgent(payload: &Value) -> bool {
    severity_level(payload) == Some(URGENT_SEVERITY)
}

/// Trigger tag `noras_ai=skip`: the admin already knows this event (e.g. the uplink login page,
/// which the admin handles with the button), so Hermes does not analyze it (user decision 2026-12-02).
pub fn ai_skipped(payload: &Value) -> bool {
    payload.get("tags").and_then(Value::as_array).map_or(false, |tags| tags.iter().any(|t|
        t.get("tag").and_then(Value::as_str) == Some("noras_ai") && t.get("value").and_then(Value::as_str) == Some("skip")))
}

pub fn should_analyze(event_type: &str, payload: &Value, settings: &AnalysisSettings) -> bool {
    if !settings.enabled || event_type != "zabbix.problem" || ai_skipped(payload) {
        return false;
    }
    if is_urgent(payload) {
        return true;
    }
    severity_level(payload).map(|s| s >= settings.min_severity).unwrap_or(false)
}

/// Record one analysis per Event and queue it; a repeated request is ignored. The Outbox
/// message becomes due only after the settle time / boot grace.
pub async fn request_analysis(pool: &Pool, event_id: Uuid, zabbix_event_id: &str, settings: &AnalysisSettings, urgent: bool) -> sqlx::Result<Option<Uuid>> {
    let mut available_at = analysis_start_at(Utc::now(), settings, host_uptime_seconds());
    if urgent {
        // No settle wait, and an earlier due time than anything queued: it is taken next.
        available_at = Utc::now() - Duration::days(1);
    }
    let analysis_id = Uuid::new_v4();
    let mut tx = pool.begin().await?;
    let inserted: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO alert_analyses (analysis_id, event_id, zabbix_event_id, status) VALUES ($1, $2, $3, 'pending') \
         ON CONFLICT ON CONSTRAINT uq_alert_analyses_event DO NOTHING RETURNING analysis_id")
        .bind(analysis_id).bind(event_id).bind(zabbix_event_id).fetch_optional(&mut *tx).await?;
    if inserted.is_none() {
        return Ok(None);
    }
    sqlx::query("INSERT INTO outbox_records (outbox_id, message_type, payload, status, attempts, available_at) VALUES ($1, $2, $3, 'pending', 0, $4)")
        .bind(Uuid::new_v4()).bind(MSG_ANALYZE).bind(json!({"analysis_id": analysis_id.to_string()})).bind(available_at)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Some(analysis_id))
}

/// When Zabbix reported the problem resolved, or None while it is still open.
pub async fn recovered_at<'e, E: sqlx::PgExecutor<'e>>(ex: E, zabbix_event_id: &str) -> sqlx::Result<Option<DateTime<Utc>>> {
    sqlx::query_scalar("SELECT occurred_at FROM events WHERE event_type = 'zabbix.recovery' AND payload->>'zabbix_event_id' = $1 ORDER BY occurred_at LIMIT 1")
        .bind(zabbix_event_id).fetch_optional(ex).await
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OutboxRecord {
    pub outbox_id: Uuid,
    pub message_type: String,
    pub payload: Value,
    pub status: String,
    pub attempts: i32,
}

/// Claim due messages (FOR UPDATE SKIP LOCKED) and mark them processing.
pub async fn claim_due(pool: &Pool, limit: i64, types: &[&str]) -> sqlx::Result<Vec<OutboxRecord>> {
    let mut tx = pool.begin().await?;
    let types: Vec<String> = types.iter().map(|s| s.to_string()).collect();
    let rows: Vec<OutboxRecord> = sqlx::query_as(
        "SELECT outbox_id, message_type, payload, status, attempts FROM outbox_records \
         WHERE status = 'pending' AND available_at <= now() AND message_type = ANY($1) \
         ORDER BY available_at LIMIT $2 FOR UPDATE SKIP LOCKED")
        .bind(&types).bind(limit).fetch_all(&mut *tx).await?;
    let mut out = Vec::new();
    for mut r in rows {
        sqlx::query("UPDATE outbox_records SET status = 'processing', attempts = attempts + 1 WHERE outbox_id = $1")
            .bind(r.outbox_id).execute(&mut *tx).await?;
        r.status = "processing".into();
        r.attempts += 1;
        out.push(r);
    }
    tx.commit().await?;
    Ok(out)
}

pub async fn mark_delivered(pool: &Pool, outbox_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox_records SET status = 'delivered', delivered_at = now() WHERE outbox_id = $1").bind(outbox_id).execute(pool).await?;
    Ok(())
}

pub async fn mark_failed(pool: &Pool, outbox_id: Uuid, error: &str, retry_at: Option<DateTime<Utc>>) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox_records SET status = $2, available_at = coalesce($3, available_at), last_error = $4 WHERE outbox_id = $1")
        .bind(outbox_id).bind(if retry_at.is_some() { "pending" } else { "failed" }).bind(retry_at).bind(cut(error, 4000))
        .execute(pool).await?;
    Ok(())
}

#[derive(Clone)]
pub struct AnalysisWorker {
    pub pool: Pool,
    pub analyzer: Analyzer,
    pub zabbix: ZabbixApiClient,
}

enum Failure {
    Timeout(String),
    Retry(String),
    Unexpected(String),
}

impl AnalysisWorker {
    /// Return messages left 'processing' by a Core restart to the queue.
    pub async fn recover_interrupted(&self) -> sqlx::Result<u64> {
        let mut tx = self.pool.begin().await?;
        let n = sqlx::query("UPDATE outbox_records SET status = 'pending', available_at = now() WHERE status = 'processing' AND message_type = ANY($1)")
            .bind(vec![MSG_ANALYZE.to_string(), MSG_POST.to_string()]).execute(&mut *tx).await?.rows_affected();
        sqlx::query("UPDATE alert_analyses SET status = 'pending' WHERE status = 'analyzing'").execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Handle due messages: every finished result first, then `limit` analyses (posting takes
    /// under a second, an analysis minutes; seen 2026-11-25: a result waited 39 minutes).
    pub async fn process_due(&self, limit: i64) -> sqlx::Result<usize> {
        use crate::integrations::hermes::ALERT_GATE;
        let posts = claim_due(&self.pool, 20, &[MSG_POST]).await?;
        let mut handled = self.handle(posts).await?;
        let analyses = claim_due(&self.pool, limit, &[MSG_ANALYZE]).await?;
        if !analyses.is_empty() {
            // 2026-12-03 (user decision): an alert pauses learning until every queued alert is done
            ALERT_GATE.hold();
        }
        handled += self.handle(analyses).await?;
        if ALERT_GATE.held() && self.alerts_waiting().await? == 0 {
            ALERT_GATE.release();
        }
        Ok(handled)
    }

    /// Alerts still to analyse or to post now (pending and due, or being handled).
    async fn alerts_waiting(&self) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT count(*) FROM outbox_records WHERE message_type = ANY($1) \
                            AND (status = 'processing' OR (status = 'pending' AND available_at <= now()))")
            .bind(vec![MSG_ANALYZE.to_string(), MSG_POST.to_string()]).fetch_one(&self.pool).await
    }

    async fn handle(&self, records: Vec<OutboxRecord>) -> sqlx::Result<usize> {
        let n = records.len();
        for record in records {
            let id = record.payload.get("analysis_id").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok());
            let result = match id {
                None => Err(Failure::Unexpected("unexpected: KeyError".into())),
                Some(id) if record.message_type == MSG_ANALYZE => self.analyze(id).await,
                Some(id) => self.post(id).await,
            };
            match result {
                Ok(()) => mark_delivered(&self.pool, record.outbox_id).await?,
                // Hermes is still running this analysis; a resend would queue behind it.
                Err(Failure::Timeout(e)) => self.retry_or_fail(&record, &e, false).await?,
                Err(Failure::Retry(e)) => self.retry_or_fail(&record, &e, true).await?,
                Err(Failure::Unexpected(e)) => {
                    tracing::error!("Outbox message {} failed: {e}", record.outbox_id);
                    self.retry_or_fail(&record, &e, true).await?
                }
            }
        }
        Ok(n)
    }

    async fn retry_or_fail(&self, record: &OutboxRecord, error: &str, retry: bool) -> sqlx::Result<()> {
        let delay = if retry && record.attempts >= 1 && (record.attempts as usize) <= RETRY_DELAYS_MIN.len() {
            Some(Duration::minutes(RETRY_DELAYS_MIN[record.attempts as usize - 1]))
        } else {
            None
        };
        let retry_at = delay.map(|d| Utc::now() + d);
        mark_failed(&self.pool, record.outbox_id, error, retry_at).await?;
        let Some(analysis_id) = record.payload.get("analysis_id").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok()) else {
            return Ok(());
        };
        if record.message_type == MSG_ANALYZE {
            sqlx::query("UPDATE alert_analyses SET error = $2, status = $3 WHERE analysis_id = $1")
                .bind(analysis_id).bind(cut(error, 4000)).bind(if retry_at.is_some() { "pending" } else { "failed" })
                .execute(&self.pool).await?;
        } else {
            sqlx::query("UPDATE alert_analyses SET zabbix_delivery_error = $2 WHERE analysis_id = $1")
                .bind(analysis_id).bind(cut(error, 4000)).execute(&self.pool).await?;
        }
        tracing::warn!("{} for analysis {analysis_id} failed (attempt {}): {error}", record.message_type, record.attempts);
        Ok(())
    }

    async fn analyze(&self, analysis_id: Uuid) -> Result<(), Failure> {
        let db = |e: sqlx::Error| Failure::Unexpected(format!("unexpected: {}", db_kind(&e)));
        let mut tx = self.pool.begin().await.map_err(db)?;
        let row: Option<(String, String, Uuid)> = sqlx::query_as("SELECT status, zabbix_event_id, event_id FROM alert_analyses WHERE analysis_id = $1 FOR UPDATE")
            .bind(analysis_id).fetch_optional(&mut *tx).await.map_err(db)?;
        let Some((status, zabbix_event_id, event_id)) = row else { return Ok(()) };
        if status == "completed" || status == "skipped" {
            return Ok(());
        }
        if let Some(resolved) = recovered_at(&mut *tx, &zabbix_event_id).await.map_err(db)? {
            // The problem ended before Hermes got to it (boot noise, a flap): nothing to analyze.
            sqlx::query("UPDATE alert_analyses SET status = 'skipped', error = $2, completed_at = now() WHERE analysis_id = $1")
                .bind(analysis_id).bind(format!("resolved at {} UTC before the analysis started", resolved.format("%Y-%m-%d %H:%M:%S")))
                .execute(&mut *tx).await.map_err(db)?;
            tx.commit().await.map_err(db)?;
            tracing::info!("Analysis {analysis_id} skipped: Zabbix event {zabbix_event_id} already resolved");
            return Ok(());
        }
        let payload: Value = sqlx::query_scalar("SELECT payload FROM events WHERE event_id = $1").bind(event_id).fetch_one(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE alert_analyses SET status = 'analyzing' WHERE analysis_id = $1").bind(analysis_id).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        // A run tag gives every run its own Hermes session (no resumed half-finished history).
        let run_tag = format!("{analysis_id} run-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let result = self.analyzer.analyze_alert(&run_tag, &payload).await.map_err(|e| {
            if e.is_timeout() { Failure::Timeout(e.to_string()) } else { Failure::Retry(e.to_string()) }
        })?;
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query("UPDATE alert_analyses SET status = 'completed', result = $2, model = $3, error = NULL, completed_at = now() WHERE analysis_id = $1")
            .bind(analysis_id).bind(&result.text).bind(&result.model).execute(&mut *tx).await.map_err(db)?;
        if let Some(t) = &result.trace {
            // masked fine-tuning trace (2026-11-30): GPT's tool calls + the external AI's answer
            sqlx::query("INSERT INTO analysis_traces (analysis_id, tool_model, answer_model, tool_calls, messages) VALUES ($1,$2,$3,$4,$5) \
                         ON CONFLICT (analysis_id) DO UPDATE SET created_at = now(), tool_model = $2, answer_model = $3, tool_calls = $4, messages = $5")
                .bind(analysis_id).bind(t["tool_model"].as_str().unwrap_or("")).bind(t["answer_model"].as_str().unwrap_or(""))
                .bind(t["tool_calls"].as_i64().unwrap_or(0) as i32).bind(&t["messages"])
                .execute(&mut *tx).await.map_err(db)?;
        }
        sqlx::query("INSERT INTO outbox_records (outbox_id, message_type, payload, status, attempts) VALUES ($1, $2, $3, 'pending', 0)")
            .bind(Uuid::new_v4()).bind(MSG_POST).bind(json!({"analysis_id": analysis_id.to_string()})).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        tracing::info!("Analysis {analysis_id} completed with {}", result.model);
        Ok(())
    }

    async fn post(&self, analysis_id: Uuid) -> Result<(), Failure> {
        let db = |e: sqlx::Error| Failure::Unexpected(format!("unexpected: {}", db_kind(&e)));
        let row: Option<(String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT zabbix_event_id, result, zabbix_delivered_at FROM alert_analyses WHERE analysis_id = $1")
            .bind(analysis_id).fetch_optional(&self.pool).await.map_err(db)?;
        let Some((zabbix_event_id, Some(text), None)) = row else { return Ok(()) };
        if text.is_empty() {
            return Ok(());
        }
        self.zabbix.add_problem_message(&zabbix_event_id, &text).await.map_err(|e| Failure::Retry(e.0))?;
        sqlx::query("UPDATE alert_analyses SET zabbix_delivered_at = now(), zabbix_delivery_error = NULL WHERE analysis_id = $1")
            .bind(analysis_id).execute(&self.pool).await.map_err(db)?;
        tracing::info!("Analysis {analysis_id} posted to Zabbix event {zabbix_event_id}");
        Ok(())
    }
}

pub fn db_kind(e: &sqlx::Error) -> &'static str {
    match e {
        sqlx::Error::Database(_) => "IntegrityError",
        sqlx::Error::PoolTimedOut | sqlx::Error::Io(_) | sqlx::Error::PoolClosed => "OperationalError",
        _ => "SQLAlchemyError",
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct AnalysisRow {
    pub analysis_id: Uuid,
    pub event_id: Uuid,
    pub zabbix_event_id: String,
    pub status: String,
    pub model: Option<String>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub requested_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub zabbix_delivered_at: Option<DateTime<Utc>>,
    pub zabbix_delivery_error: Option<String>,
}

pub async fn latest_analyses(pool: &Pool, limit: i64) -> sqlx::Result<Vec<AnalysisRow>> {
    sqlx::query_as("SELECT analysis_id, event_id, zabbix_event_id, status, model, result, error, requested_at, completed_at, \
                    zabbix_delivered_at, zabbix_delivery_error FROM alert_analyses ORDER BY requested_at DESC LIMIT $1")
        .bind(limit).fetch_all(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn severity_rules() {
        let s = AnalysisSettings { enabled: true, ..Default::default() };
        assert!(should_analyze("zabbix.problem", &json!({"severity_level": 2}), &s));
        assert!(!should_analyze("zabbix.problem", &json!({"severity_level": 1}), &s));
        assert!(should_analyze("zabbix.problem", &json!({"severity_level": 0}), &s), "not classified is urgent");
        assert!(!should_analyze("zabbix.recovery", &json!({"severity_level": 5}), &s));
        assert!(!should_analyze("zabbix.problem", &json!({"severity_level": "x"}), &s));
        let skip = json!({"severity_level": 2, "tags": [{"tag": "noras_ai", "value": "skip"}]});
        assert!(!should_analyze("zabbix.problem", &skip, &s), "noras_ai=skip is not analyzed");
        let other = json!({"severity_level": 2, "tags": [{"tag": "noras_ai", "value": "yes"}, {"tag": "x", "value": "skip"}]});
        assert!(should_analyze("zabbix.problem", &other, &s));
        assert!(should_analyze("zabbix.problem", &json!({"severity_level": "4"}), &s));
        assert!(!should_analyze("zabbix.problem", &json!({}), &s));
        assert!(!should_analyze("zabbix.problem", &json!({"severity_level": 5}), &AnalysisSettings::default()));
    }
    #[test]
    fn settle_and_boot_grace() {
        let now = Utc::now();
        let s = AnalysisSettings::default();
        assert_eq!(analysis_start_at(now, &s, Some(5000.0)), now + Duration::seconds(120));
        assert_eq!(analysis_start_at(now, &s, Some(100.0)), now + Duration::seconds(800));
        assert_eq!(analysis_start_at(now, &s, None), now + Duration::seconds(120));
    }
}
