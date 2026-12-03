//! Event contracts, intake and storage (idempotent by source + source_event_id).
use crate::db::Pool;
use chrono::{DateTime, Utc};
use noras_common::pyjson;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct EventInput {
    pub source: String,
    pub source_event_id: String,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub payload: Value,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoredEvent {
    pub event_id: Uuid,
    pub source: String,
    pub source_event_id: String,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub received_at: DateTime<Utc>,
    pub payload: Value,
    pub fingerprint: String,
}

/// An idempotency key was reused with different event data.
#[derive(Debug)]
pub enum IngestError {
    Conflict,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for IngestError {
    fn from(e: sqlx::Error) -> Self {
        IngestError::Db(e)
    }
}

/// pydantic's JSON form of a UTC time: "2026-11-29T13:00:00Z", microseconds only when set.
pub fn pydantic_time(t: &DateTime<Utc>) -> String {
    use chrono::Timelike;
    let us = t.nanosecond() / 1000;
    if us == 0 {
        t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
    } else {
        format!("{}.{us:06}Z", t.format("%Y-%m-%dT%H:%M:%S"))
    }
}

/// sha256 of the canonical JSON (sorted keys, compact) of the input, as the Python code did.
pub fn fingerprint(e: &EventInput) -> String {
    let canonical = json!({"source": e.source, "source_event_id": e.source_event_id, "event_type": e.event_type,
                           "occurred_at": pydantic_time(&e.occurred_at), "payload": e.payload});
    let text = pyjson::dumps_opts(&canonical, true, None, Some((",", ":")));
    hex::encode(Sha256::digest(text.as_bytes()))
}

impl StoredEvent {
    pub fn record_json(&self) -> Value {
        json!({"source": self.source, "source_event_id": self.source_event_id, "event_type": self.event_type,
               "occurred_at": pydantic_time(&self.occurred_at), "payload": self.payload,
               "event_id": self.event_id.to_string(), "received_at": pydantic_time(&self.received_at)})
    }
}

const COLS: &str = "event_id, source, source_event_id, event_type, occurred_at, received_at, payload, fingerprint";

/// Store the event unless (source, source_event_id) exists: (event, created).
pub async fn ingest(pool: &Pool, e: &EventInput) -> Result<(StoredEvent, bool), IngestError> {
    let fp = fingerprint(e);
    let mut tx = pool.begin().await?;
    let inserted: Option<StoredEvent> = sqlx::query_as(&format!(
        "INSERT INTO events ({COLS}) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT ON CONSTRAINT uq_events_source_event DO NOTHING RETURNING {COLS}"))
        .bind(Uuid::new_v4()).bind(&e.source).bind(&e.source_event_id).bind(&e.event_type).bind(e.occurred_at)
        .bind(Utc::now()).bind(&e.payload).bind(&fp).fetch_optional(&mut *tx).await?;
    if let Some(ev) = inserted {
        tx.commit().await?;
        return Ok((ev, true));
    }
    let existing: StoredEvent = sqlx::query_as(&format!("SELECT {COLS} FROM events WHERE source = $1 AND source_event_id = $2"))
        .bind(&e.source).bind(&e.source_event_id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    if existing.fingerprint != fp {
        return Err(IngestError::Conflict);
    }
    Ok((existing, false))
}

/// The bounded durable log-event history used to rebuild a pattern baseline.
pub async fn list_selected_logs_since(pool: &Pool, since: DateTime<Utc>) -> sqlx::Result<Vec<StoredEvent>> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM events WHERE ((payload->>'_noras_selected_log')::boolean IS TRUE OR \
         (payload->>'evidence_reference' IS NOT NULL AND payload->>'timestamp_quality' IS NOT NULL AND payload->>'severity' IS NOT NULL)) \
         AND occurred_at >= $1 AND occurred_at <= now() ORDER BY occurred_at, event_id"))
        .bind(since).fetch_all(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fingerprint_matches_python() {
        let e = EventInput { source: "zabbix".into(), source_event_id: "1:problem".into(), event_type: "zabbix.problem".into(),
                             occurred_at: "2026-11-29T13:00:00Z".parse().unwrap(), payload: json!({"a": 1.0, "b": "ก", "c": " x "}) };
        assert_eq!(fingerprint(&e), "e56139532c268de2edb30144c552866c895496aeda4f07297f871aef03de793a");
        let t: DateTime<Utc> = "2026-11-29T13:00:00.123Z".parse().unwrap();
        assert_eq!(pydantic_time(&t), "2026-11-29T13:00:00.123000Z");
    }
}
