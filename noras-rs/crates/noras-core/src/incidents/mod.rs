//! Incidents: create (with severity classification), transitions, correlation, evidence.
use crate::api::validate::{self, Errors};
use crate::api::ApiError;
use crate::db::Pool;
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};
use uuid::Uuid;

pub fn transitions(from: &str) -> &'static [&'static str] {
    match from {
        "open" => &["acknowledged", "investigating", "resolved"],
        "acknowledged" => &["investigating", "resolved"],
        "investigating" => &["resolved"],
        "resolved" => &["investigating", "closed"],
        _ => &[],
    }
}

#[derive(Debug, Clone)]
pub struct Assessment {
    pub service_impact: String,
    pub scope: String,
    pub redundancy_lost: bool,
    pub security_or_data_risk: bool,
    pub workaround_available: bool,
    pub confidence: String,
}

impl Default for Assessment {
    fn default() -> Self {
        Self { service_impact: "unknown".into(), scope: "unknown".into(), redundancy_lost: false, security_or_data_risk: false,
               workaround_available: false, confidence: "low".into() }
    }
}

impl Assessment {
    pub fn to_json(&self) -> Value {
        json!({"service_impact": self.service_impact, "scope": self.scope, "redundancy_lost": self.redundancy_lost,
               "security_or_data_risk": self.security_or_data_risk, "workaround_available": self.workaround_available,
               "confidence": self.confidence})
    }
}

pub fn classify_severity(a: &Assessment, has_usable_evidence: bool) -> (String, Value) {
    let facts = a.to_json();
    if !has_usable_evidence {
        return ("unclassified".into(), json!({"rule_id": "evidence_required",
            "rationale": "No available or archived evidence supports an impact classification.", "assessment": facts}));
    }
    let (impact, scope) = (a.service_impact.as_str(), a.scope.as_str());
    let hit = matches!(impact, "unavailable" | "degraded");
    let (severity, rule) = if a.security_or_data_risk || (scope == "global" && impact == "unavailable") {
        ("critical", "critical_risk_or_global_outage")
    } else if (matches!(scope, "multiple_sites" | "global") && hit) || (a.redundancy_lost && hit) {
        ("high", "multi_site_or_redundancy_impact")
    } else if scope == "localized" && hit {
        ("medium", "localized_service_impact")
    } else if impact == "none" {
        ("low", "evidence_without_current_service_impact")
    } else {
        ("unclassified", "insufficient_impact_facts")
    };
    (severity.into(), json!({"rule_id": rule,
        "rationale": format!("Classified as {severity} from the recorded impact assessment and evidence references."), "assessment": facts}))
}

#[derive(Debug, Clone)]
pub struct EvidenceInput {
    pub evidence_type: String,
    pub reference: String,
    pub availability: String,
    pub description: Option<String>,
}

const EVIDENCE_TYPES: [&str; 6] = ["event", "log", "metric", "topology", "configuration", "external"];
const AVAILABILITY: [&str; 3] = ["available", "archived", "expired_deleted"];

fn parse_evidence(o: &Map<String, Value>, loc: &str, errs: &mut Errors) -> Option<EvidenceInput> {
    let mut e = Errors::default();
    let _ = validate::object(&Value::Object(o.clone()), &["evidence_type", "reference", "availability", "description", "actor"], false, &mut e);
    let t = validate::literal(o, "evidence_type", &EVIDENCE_TYPES, None, &mut e);
    let r = validate::string(o, "reference", true, validate::rule(1, 2048), &mut e);
    let a = validate::literal(o, "availability", &AVAILABILITY, None, &mut e);
    let d = validate::string(o, "description", false, validate::rule(0, 2000), &mut e);
    for mut d in e.0 {
        if let Some(l) = d["location"].as_array_mut() {
            l.insert(1, json!(loc));
        }
        errs.0.push(d);
    }
    Some(EvidenceInput { evidence_type: t?, reference: r?, availability: a?, description: d })
}

#[derive(Debug, sqlx::FromRow)]
pub struct Incident {
    pub incident_id: Uuid,
    pub title: String,
    pub summary: Option<String>,
    pub status: String,
    pub severity: String,
    pub confidence: String,
    pub classification: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

impl Incident {
    pub fn view(&self) -> Value {
        let t = crate::events::pydantic_time;
        json!({"incident_id": self.incident_id.to_string(), "title": self.title, "summary": self.summary, "status": self.status,
               "severity": self.severity, "confidence": self.confidence, "classification": self.classification,
               "created_at": t(&self.created_at), "updated_at": t(&self.updated_at), "resolved_at": self.resolved_at.as_ref().map(t)})
    }
}

const ICOLS: &str = "incident_id, title, summary, status, severity, confidence, classification, created_at, updated_at, resolved_at";

async fn audit<'e, E: sqlx::PgExecutor<'e>>(ex: E, actor: &str, action: &str, incident_id: Uuid, details: Value) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO audit_records (audit_id, actor, action, entity_type, entity_id, details) VALUES ($1, $2, $3, 'incident', $4, $5)")
        .bind(Uuid::new_v4()).bind(actor).bind(action).bind(incident_id).bind(details).execute(ex).await?;
    Ok(())
}

async fn add_evidence_rows(tx: &mut sqlx::PgConnection, incident_id: Uuid, items: &[EvidenceInput], actor: &str) -> sqlx::Result<Vec<Uuid>> {
    let mut ids = Vec::new();
    for item in items {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO incident_evidence (evidence_id, incident_id, evidence_type, reference, availability, description, added_by) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(incident_id).bind(&item.evidence_type).bind(&item.reference).bind(&item.availability).bind(&item.description).bind(actor)
            .execute(&mut *tx).await?;
        ids.push(id);
    }
    Ok(ids)
}

fn actor(o: &Map<String, Value>, errs: &mut Errors) -> Option<String> {
    validate::string(o, "actor", true, validate::rule(1, 128), errs)
}

fn note(o: &Map<String, Value>, errs: &mut Errors) -> Option<String> {
    validate::string(o, "note", false, validate::rule(0, 2000), errs)
}

pub async fn create(pool: &Pool, body: &Value) -> Result<Incident, ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["title", "summary", "actor", "event_ids", "evidence", "assessment"], true, &mut e) else {
        return Err(ApiError::Validation(e));
    };
    let title = validate::string(o, "title", true, validate::rule(1, 250), &mut e);
    let summary = validate::string(o, "summary", false, validate::rule(0, 10000), &mut e);
    let who = actor(o, &mut e);
    let mut event_ids = Vec::new();
    for (i, v) in o.get("event_ids").and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate().take(101) {
        match v.as_str().and_then(|s| Uuid::parse_str(s).ok()) {
            Some(id) => event_ids.push(id),
            None => e.add(&["event_ids", &i.to_string()], "Input should be a valid UUID", "uuid_parsing"),
        }
    }
    let mut evidence = Vec::new();
    for (i, v) in o.get("evidence").and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate() {
        match v.as_object() {
            Some(ev) => {
                if let Some(x) = parse_evidence(ev, &format!("evidence.{i}"), &mut e) {
                    evidence.push(x);
                }
            }
            None => e.add(&["evidence", &i.to_string()], "Input should be a valid dictionary", "model_type"),
        }
    }
    if event_ids.len() > 100 || evidence.len() > 100 {
        e.add(&[], "List should have at most 100 items after validation", "too_long");
    }
    let mut a = Assessment::default();
    if let Some(ao) = o.get("assessment").and_then(Value::as_object) {
        let _ = validate::object(&Value::Object(ao.clone()), &["service_impact", "scope", "redundancy_lost", "security_or_data_risk", "workaround_available", "confidence"], true, &mut e);
        a.service_impact = validate::literal(ao, "service_impact", &["unavailable", "degraded", "none", "unknown"], Some("unknown"), &mut e).unwrap_or_default();
        a.scope = validate::literal(ao, "scope", &["localized", "multiple_sites", "global", "unknown"], Some("unknown"), &mut e).unwrap_or_default();
        a.redundancy_lost = validate::boolean(ao, "redundancy_lost", false, &mut e);
        a.security_or_data_risk = validate::boolean(ao, "security_or_data_risk", false, &mut e);
        a.workaround_available = validate::boolean(ao, "workaround_available", false, &mut e);
        a.confidence = validate::literal(ao, "confidence", &["high", "medium", "low"], Some("low"), &mut e).unwrap_or_default();
    }
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    let (title, who) = (title.unwrap(), who.unwrap());
    let mut tx = pool.begin().await?;
    let found: Vec<Uuid> = if event_ids.is_empty() { vec![] } else {
        sqlx::query_scalar("SELECT event_id FROM events WHERE event_id = ANY($1)").bind(&event_ids).fetch_all(&mut *tx).await?
    };
    let unique: std::collections::HashSet<_> = event_ids.iter().collect();
    if found.len() != unique.len() {
        return Err(ApiError::http(404, "One or more events were not found."));
    }
    let usable = !found.is_empty() || evidence.iter().any(|x| x.availability == "available" || x.availability == "archived");
    let (severity, classification) = classify_severity(&a, usable);
    let incident_id = Uuid::new_v4();
    let primary = found.first().copied();
    sqlx::query("INSERT INTO incidents (incident_id, title, summary, status, severity, confidence, classification, primary_event_id) VALUES ($1,$2,$3,'open',$4,$5,$6,$7)")
        .bind(incident_id).bind(&title).bind(&summary).bind(&severity).bind(&a.confidence).bind(&classification).bind(primary)
        .execute(&mut *tx).await?;
    for ev in &found {
        sqlx::query("INSERT INTO incident_events (incident_id, event_id, relationship_type, reason, linked_by) VALUES ($1,$2,'related','Attached as initial incident evidence.',$3)")
            .bind(incident_id).bind(ev).bind(&who).execute(&mut *tx).await?;
    }
    add_evidence_rows(&mut tx, incident_id, &evidence, &who).await?;
    audit(&mut *tx, &who, "incident.created", incident_id,
          json!({"severity": severity, "confidence": a.confidence, "evidence_count": found.len() + evidence.len()})).await?;
    let inc: Incident = sqlx::query_as(&format!("SELECT {ICOLS} FROM incidents WHERE incident_id = $1")).bind(incident_id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(inc)
}

pub async fn get(pool: &Pool, id: Uuid) -> sqlx::Result<Option<Incident>> {
    sqlx::query_as(&format!("SELECT {ICOLS} FROM incidents WHERE incident_id = $1")).bind(id).fetch_optional(pool).await
}

pub async fn transition(pool: &Pool, id: Uuid, body: &Value) -> Result<Incident, ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["status", "actor", "note"], true, &mut e) else { return Err(ApiError::Validation(e)) };
    let status = validate::literal(o, "status", &["acknowledged", "investigating", "resolved", "closed"], None, &mut e);
    let who = actor(o, &mut e);
    let n = note(o, &mut e);
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    let (status, who) = (status.unwrap(), who.unwrap());
    let mut tx = pool.begin().await?;
    let current: Option<String> = sqlx::query_scalar("SELECT status FROM incidents WHERE incident_id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let Some(previous) = current else { return Err(ApiError::http(404, "Incident not found.")) };
    if !transitions(&previous).contains(&status.as_str()) {
        return Err(ApiError::http(409, &format!("Invalid transition: {previous} -> {status}.")));
    }
    let resolved = match status.as_str() {
        "resolved" => "now()",
        "investigating" => "NULL", // reopening clears the previous resolution time
        _ => "resolved_at",
    };
    sqlx::query(&format!("UPDATE incidents SET status = $2, updated_at = now(), resolved_at = {resolved} WHERE incident_id = $1"))
        .bind(id).bind(&status).execute(&mut *tx).await?;
    audit(&mut *tx, &who, "incident.status_changed", id, json!({"from": previous, "to": status, "note": n})).await?;
    let inc: Incident = sqlx::query_as(&format!("SELECT {ICOLS} FROM incidents WHERE incident_id = $1")).bind(id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(inc)
}

pub async fn correlate(pool: &Pool, id: Uuid, body: &Value) -> Result<(), ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["event_id", "relationship_type", "reason", "actor"], true, &mut e) else { return Err(ApiError::Validation(e)) };
    let event_id = match o.get("event_id").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s.trim()).ok()) {
        Some(x) => Some(x),
        None => {
            e.add(&["event_id"], "Input should be a valid UUID", "uuid_parsing");
            None
        }
    };
    let rel = validate::literal(o, "relationship_type", &["trigger", "related", "impact", "recovery"], None, &mut e);
    let reason = validate::string(o, "reason", true, validate::rule(1, 2000), &mut e);
    let who = actor(o, &mut e);
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    let (event_id, rel, reason, who) = (event_id.unwrap(), rel.unwrap(), reason.unwrap(), who.unwrap());
    let mut tx = pool.begin().await?;
    let primary: Option<Option<Uuid>> = sqlx::query_scalar("SELECT primary_event_id FROM incidents WHERE incident_id = $1").bind(id).fetch_optional(&mut *tx).await?;
    let Some(primary) = primary else { return Err(ApiError::http(404, "Incident not found.")) };
    let has_event: Option<Uuid> = sqlx::query_scalar("SELECT event_id FROM events WHERE event_id = $1").bind(event_id).fetch_optional(&mut *tx).await?;
    if has_event.is_none() {
        return Err(ApiError::http(404, "Event not found."));
    }
    let existing: Option<Uuid> = sqlx::query_scalar("SELECT event_id FROM incident_events WHERE incident_id = $1 AND event_id = $2").bind(id).bind(event_id).fetch_optional(&mut *tx).await?;
    if existing.is_some() {
        return Err(ApiError::http(409, "Event is already correlated with this incident."));
    }
    sqlx::query("INSERT INTO incident_events (incident_id, event_id, relationship_type, reason, linked_by) VALUES ($1,$2,$3,$4,$5)")
        .bind(id).bind(event_id).bind(&rel).bind(&reason).bind(&who).execute(&mut *tx).await?;
    if primary.is_none() {
        sqlx::query("UPDATE incidents SET primary_event_id = $2 WHERE incident_id = $1").bind(id).bind(event_id).execute(&mut *tx).await?;
    }
    audit(&mut *tx, &who, "incident.event_correlated", id, json!({"event_id": event_id.to_string(), "relationship_type": rel, "reason": reason})).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn add_evidence(pool: &Pool, id: Uuid, body: &Value) -> Result<Uuid, ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["evidence_type", "reference", "availability", "description", "actor"], true, &mut e) else {
        return Err(ApiError::Validation(e));
    };
    let ev = parse_evidence(o, "", &mut Errors::default());
    let mut e2 = Errors::default();
    let ev2 = {
        let t = validate::literal(o, "evidence_type", &EVIDENCE_TYPES, None, &mut e2);
        let r = validate::string(o, "reference", true, validate::rule(1, 2048), &mut e2);
        let a = validate::literal(o, "availability", &AVAILABILITY, None, &mut e2);
        let d = validate::string(o, "description", false, validate::rule(0, 2000), &mut e2);
        (t, r, a, d)
    };
    e.0.extend(e2.0);
    let who = actor(o, &mut e);
    if !e.is_empty() || ev.is_none() {
        return Err(ApiError::Validation(e));
    }
    let ev = EvidenceInput { evidence_type: ev2.0.unwrap(), reference: ev2.1.unwrap(), availability: ev2.2.unwrap(), description: ev2.3 };
    let who = who.unwrap();
    let mut tx = pool.begin().await?;
    let exists: Option<Uuid> = sqlx::query_scalar("SELECT incident_id FROM incidents WHERE incident_id = $1").bind(id).fetch_optional(&mut *tx).await?;
    if exists.is_none() {
        return Err(ApiError::http(404, "Incident not found."));
    }
    let evidence_id = add_evidence_rows(&mut tx, id, std::slice::from_ref(&ev), &who).await?[0];
    audit(&mut *tx, &who, "incident.evidence_added", id, json!({"evidence_id": evidence_id.to_string(),
        "availability": ev.availability, "evidence_type": ev.evidence_type})).await?;
    tx.commit().await?;
    Ok(evidence_id)
}

pub async fn update_evidence_availability(pool: &Pool, id: Uuid, evidence_id: Uuid, body: &Value) -> Result<String, ApiError> {
    let mut e = Errors::default();
    let Some(o) = validate::object(body, &["availability", "actor", "note"], true, &mut e) else { return Err(ApiError::Validation(e)) };
    let availability = validate::literal(o, "availability", &AVAILABILITY, None, &mut e);
    let who = actor(o, &mut e);
    let n = note(o, &mut e);
    if !e.is_empty() {
        return Err(ApiError::Validation(e));
    }
    let (availability, who) = (availability.unwrap(), who.unwrap());
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, String)> = sqlx::query_as("SELECT incident_id, availability FROM incident_evidence WHERE evidence_id = $1")
        .bind(evidence_id).fetch_optional(&mut *tx).await?;
    let Some((owner, previous)) = row.filter(|(owner, _)| *owner == id) else {
        return Err(ApiError::http(404, "Evidence reference not found."));
    };
    sqlx::query("UPDATE incident_evidence SET availability = $2 WHERE evidence_id = $1").bind(evidence_id).bind(&availability).execute(&mut *tx).await?;
    audit(&mut *tx, &who, "incident.evidence_availability_changed", owner,
          json!({"evidence_id": evidence_id.to_string(), "from": previous, "to": availability, "note": n})).await?;
    tx.commit().await?;
    Ok(availability)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn severity_classes() {
        let mut a = Assessment::default();
        assert_eq!(classify_severity(&a, false).0, "unclassified");
        a.service_impact = "unavailable".into();
        a.scope = "global".into();
        assert_eq!(classify_severity(&a, true).0, "critical");
        a.scope = "multiple_sites".into();
        assert_eq!(classify_severity(&a, true).0, "high");
        a.scope = "localized".into();
        assert_eq!(classify_severity(&a, true).0, "medium");
        a.redundancy_lost = true;
        assert_eq!(classify_severity(&a, true).0, "high");
        let b = Assessment { service_impact: "none".into(), ..Default::default() };
        assert_eq!(classify_severity(&b, true).0, "low");
        assert_eq!(classify_severity(&Assessment::default(), true).1["rule_id"], "insufficient_impact_facts");
    }
}
