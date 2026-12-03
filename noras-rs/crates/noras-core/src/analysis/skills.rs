//! Skill catalogue: what Hermes learned, in schema learning and on the Zabbix skill board.
//!
//! User decisions 2026-11-27: every network skill is listed with its status (certified /
//! waiting for the exam / not certified / learning now / update queued), its category (device,
//! device class, OSI layers, kind) and a full card (created when/by, who taught it, certifier,
//! topic origin, days learned, next update, whole text). The board lives in Zabbix (host
//! "Hermes Skills"); update and delete need a Zabbix Super admin password (api/skills_admin.rs).
//! Plain code, no AI: the category comes from keyword rules.
use crate::db::Pool;
use crate::integrations::zabbix_sender::send_many;
use chrono::{DateTime, Duration, Utc};
use noras_common::{head, pyjson, time::parse_iso};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use uuid::Uuid;

pub const RELEARN_DAYS: i64 = 90; // knowledge expires after 90 days
pub const CREATOR: &str = "Hermes (gpt-oss:20b, local)";
pub const ZBX_HOST: &str = "hermes-skills";

pub fn status_num(s: &str) -> i64 {
    match s {
        "certified" => 1,
        "pending" => 2,
        "failed" => 3,
        "learning" => 4,
        "queued" => 5,
        _ => 2,
    }
}

pub fn status_th(code: i64) -> &'static str {
    match code {
        1 => "✅ รับรองแล้ว",
        3 => "❌ Typhoon ไม่รับรอง",
        4 => "🔄 กำลังเรียน/อัปเดต",
        5 => "⏳ รออัปเดต (admin สั่ง)",
        _ => "⚠️ รอสอบ/รอรับรอง",
    }
}

pub fn origin_th(origin: &str) -> String {
    match origin {
        "seed" => "N.O.R.A.S. (อุปกรณ์ในเอกสารโครงการ)",
        "inventory" => "Zabbix (รุ่นอุปกรณ์ใน inventory)",
        "recurring" => "Zabbix (ปัญหาที่เกิดซ้ำ)",
        "resolution" => "Admin (ปัญหาที่ปิดพร้อมคำอธิบาย)",
        "admin" => "Admin สั่งอัปเดต",
        "agent" => "Hermes เสนอเอง (ระหว่างวิเคราะห์งาน)",
        "noras" => "N.O.R.A.S. (เรียนรู้ระบบของตัวเอง)",
        other => other,
    }
    .to_string()
}

const TIER_A: [&str; 16] = ["cisco.com", "juniper.net", "arista.com", "arubanetworks.com", "hpe.com", "fortinet.com",
    "paloaltonetworks.com", "mikrotik.com", "ui.com", "zabbix.com", "netbox.dev", "netboxlabs.com", "ietf.org",
    "rfc-editor.org", "ieee.org", "iana.org"];
const TIER_B: [&str; 7] = ["community.cisco.com", "learningnetwork.cisco.com", "packetlife.net", "networklessons.com",
    "ipspace.net", "networkengineering.stackexchange.com", "github.com"];

static MODELS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    [(r"ws-?c2960s?[-\w]*", "Switch L2 (Access)"), (r"ws-?c2960x?[-\w]*", "Switch L2 (Access)"),
     (r"ws-?c3560[-\w]*", "Switch L3 (Access/Distribution)"), (r"ws-?c3750[-\w]*", "Switch L3 (Distribution)"),
     (r"catalyst\s*9\d{3}[-\w]*", "Switch L3"), (r"isr\s*\d{4}|c(?:isco)?\s*29\d\d\b|isr4\d{3}", "Router"),
     (r"aironet\s*\d{4}|air-cap\w*", "Access Point"), (r"\basa\s*\d{4}|firepower", "Firewall")]
        .iter().map(|(p, c)| (Regex::new(p).unwrap(), *c)).collect()
});
static LAYERS: Lazy<Vec<(&'static str, Regex)>> = Lazy::new(|| {
    [("L1", r"cable|tdr|sfp|transceiver|duplex|speed|crc|input error|optic|power inline|\bpoe\b|link-?flap"),
     ("L2", r"vlan|spanning|\bstp\b|\bmac\b|trunk|err-?disable|etherchannel|\bcdp\b|\blldp\b|port-security|broadcast storm"),
     ("L3", r"routing|ospf|eigrp|\bbgp\b|ip route|\bacl\b|access-list|\bnat\b|hsrp|\bsvi\b|wan"),
     ("L4", r"\btcp\b|\budp\b|port number"),
     ("L7/Mgmt", r"syslog|logging|snmp|\bntp\b|\bssh\b|netflow|config_i|\baaa\b")]
        .iter().map(|(l, p)| (*l, Regex::new(p).unwrap())).collect()
});
static KINDS: Lazy<Vec<(&'static str, Regex)>> = Lazy::new(|| {
    [("Troubleshooting", r"troubleshoot|flap|problem|error|fail|diagnos|symptom"), ("Configuration", r"configur|conf t|command to enable"),
     ("Monitoring", r"monitor|syslog|snmp|logging|netflow"), ("Security", r"security|acl|aaa|port-security|password")]
        .iter().map(|(k, p)| (*k, Regex::new(p).unwrap())).collect()
});

#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    pub device: String,
    pub device_class: String,
    pub layers: String,
    pub kind: String,
}

pub fn classify(texts: &[&str]) -> Category {
    let blob = texts.iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ").to_lowercase();
    let (mut device, mut class) = ("ทั่วไป".to_string(), "ทั่วไป".to_string());
    for (re, cls) in MODELS.iter() {
        if let Some(m) = re.find(&blob) {
            device = format!("Cisco {}", m.as_str().to_uppercase().replace(' ', ""));
            class = cls.to_string();
            break;
        }
    }
    let layers: Vec<&str> = LAYERS.iter().filter(|(_, r)| r.is_match(&blob)).map(|(l, _)| *l).collect();
    let kinds: Vec<&str> = KINDS.iter().filter(|(_, r)| r.is_match(&blob)).map(|(k, _)| *k).collect();
    Category { device, device_class: class, layers: if layers.is_empty() { "-".into() } else { layers.join(", ") },
               kind: kinds.first().map(|k| k.to_string()).unwrap_or_else(|| "ทั่วไป".into()) }
}

pub struct SkillMeta {
    pub description: String,
    pub sources: Value,
    pub confidence: String,
}

pub fn parse_skill(content: &str) -> SkillMeta {
    static DESC: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^description:\s*(.+)$").unwrap());
    static URLS: Lazy<Regex> = Lazy::new(|| Regex::new(r"https?://[^\s,|)]+").unwrap());
    static CONF: Lazy<Regex> = Lazy::new(|| Regex::new(r"conf:\s*(ต่ำ|กลาง|สูง)").unwrap());
    let mut urls: Vec<String> = URLS.find_iter(content).map(|m| m.as_str().trim_end_matches(['.', ',', ')']).to_string()).collect();
    urls.sort();
    urls.dedup();
    let sources: Vec<Value> = urls.iter().map(|u| {
        let host = url::Url::parse(u).ok().and_then(|x| x.host_str().map(|h| h.to_lowercase())).unwrap_or_default();
        let hit = |list: &[&str]| list.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")));
        let tier = if hit(&TIER_B) { "B" } else if hit(&TIER_A) { "A" } else { "-" };
        json!({"url": u, "domain": host, "tier": tier})
    }).collect();
    let confs: Vec<String> = CONF.captures_iter(content).map(|c| c[1].to_string()).collect();
    SkillMeta { description: DESC.captures(content).map(|c| c[1].trim().to_string()).unwrap_or_default(),
                sources: Value::Array(sources), confidence: confs.last().cloned().unwrap_or_default() }
}

fn ts(v: Option<&Value>) -> Option<DateTime<Utc>> {
    let s = pyjson::text_or_empty(&json!({"v": v.cloned().unwrap_or(Value::Null)}), "v");
    if s.is_empty() { None } else { parse_iso(&s).map(|d| d.with_timezone(&Utc)) }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TopicRow {
    pub topic: String,
    pub origin: String,
    pub completed_at: Option<DateTime<Utc>>,
}

/// The learning topic whose run produced a save at `at` (Hermes may finish after Core stopped
/// waiting, so allow two hours after completion).
async fn topic_for(tx: &mut sqlx::PgConnection, at: DateTime<Utc>) -> sqlx::Result<Option<TopicRow>> {
    let rows: Vec<TopicRow> = sqlx::query_as("SELECT topic, origin, completed_at FROM learning_topics \
         WHERE requested_at <= $1 AND requested_at > $2 ORDER BY requested_at DESC")
        .bind(at).bind(at - Duration::hours(6)).fetch_all(&mut *tx).await?;
    if let Some(r) = rows.iter().find(|r| r.completed_at.map(|c| at <= c + Duration::hours(2)).unwrap_or(true)) {
        return Ok(Some(r.clone()));
    }
    Ok(rows.into_iter().next())
}

/// (status, reason, when, examiner) from the newest exam that judged this skill.
/// Certified when every source note was certified in this certificate (None: not judged here).
pub fn cert_from_notes(cert: &Value, notes: &[String]) -> Option<(bool, String)> {
    let checks = cert.get("skill_checks").and_then(Value::as_array)?;
    let mut reasons = Vec::new();
    let mut ok = !notes.is_empty();
    for n in notes {
        let c = checks.iter().find(|c| c.get("name").and_then(Value::as_str) == Some(n.as_str()))?;
        ok &= c.get("certified") == Some(&Value::Bool(true));
        reasons.push(format!("{n}: {}", pyjson::text_or_empty(c, "reason_th")));
    }
    Some((ok, format!("เขียนจากโน้ตที่ Typhoon ตรวจแล้ว · {}", reasons.join(" · "))))
}

async fn certification(tx: &mut sqlx::PgConnection, name: &str) -> sqlx::Result<(String, String, Option<DateTime<Utc>>, String)> {
    let exams: Vec<(Value, Option<DateTime<Utc>>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT certificate, finished_at, started_at FROM learning_exams WHERE certificate IS NOT NULL ORDER BY started_at DESC LIMIT 30")
        .fetch_all(&mut *tx).await?;
    for (cert, finished, started) in exams {
        let list = match cert.get("skill_checks") {
            Some(v) if crate::analysis::sanitize::truthy(v) => v.clone(),
            _ => cert.get("skills").cloned().unwrap_or(json!([])),
        };
        for entry in list.as_array().into_iter().flatten() {
            if entry.is_object() && entry.get("name").and_then(Value::as_str) == Some(name) {
                let ok = entry.get("certified") == Some(&Value::Bool(true))
                    || ["practical", "current", "reliable"].iter().all(|k| entry.get(*k) == Some(&Value::Bool(true)));
                let reason = match entry.get("reason_th") { None => String::new(), v => pyjson::py_str(v) };
                return Ok((if ok { "certified" } else { "failed" }.into(), head(&reason, 300), Some(finished.unwrap_or(started)),
                           match cert.get("examiner") { None => String::new(), v => pyjson::py_str(v) }));
            }
        }
    }
    // 2026-12-03: a skill written from notes is judged through its notes (note-1..n of the
    // session, numbered in time order, as learning_record numbers them)
    let src: Vec<(DateTime<Utc>,)> = sqlx::query_as("SELECT at FROM learning.notes WHERE skills ? $1 ORDER BY at")
        .bind(name).fetch_all(&mut *tx).await?;
    if let Some(last) = src.iter().map(|r| r.0).max() {
        for (cert, finished, started) in sqlx::query_as::<_, (Value, Option<DateTime<Utc>>, DateTime<Utc>)>(
            "SELECT certificate, finished_at, started_at FROM learning_exams WHERE certificate IS NOT NULL \
             AND started_at >= $1 AND started_at < $1 + interval '6 hours' ORDER BY started_at").bind(last).fetch_all(&mut *tx).await? {
            let session: Vec<(DateTime<Utc>,)> = sqlx::query_as("SELECT at FROM learning.notes WHERE at > $1 - interval '6 hours' AND at <= $1 ORDER BY at")
                .bind(started).fetch_all(&mut *tx).await?;
            let names: Vec<String> = src.iter().filter_map(|(a,)| session.iter().position(|(b,)| b == a).map(|i| format!("note-{}", i + 1))).collect();
            if names.len() == src.len() {
                if let Some((ok, reason)) = cert_from_notes(&cert, &names) {
                    return Ok((if ok { "certified" } else { "failed" }.into(), head(&reason, 300), Some(finished.unwrap_or(started)),
                               match cert.get("examiner") { None => String::new(), v => pyjson::py_str(v) }));
                }
            }
        }
    }
    Ok(("pending".into(), String::new(), None, String::new()))
}

/// Fill schema learning from hermes-tools' skill_catalog. Returns the number of live skills.
/// Skills whose SKILL.md was changed without a guard-approved skill_manage call (hermes-tools
/// sets "guarded"; 2026-12-02 review). Core moves them to the trash and tells the admins.
pub fn unguarded(catalog: &Value) -> Vec<String> {
    catalog.get("skills").and_then(Value::as_object).into_iter().flatten()
        .filter(|(_, info)| info.get("guarded") == Some(&Value::Bool(false)))
        .map(|(name, _)| name.clone()).collect()
}

pub async fn sync(pool: &Pool, catalog: &Value, now: Option<DateTime<Utc>>) -> sqlx::Result<usize> {
    let now = now.unwrap_or_else(Utc::now);
    let files = catalog.get("skills").and_then(Value::as_object).cloned().unwrap_or_default();
    let events: Vec<Value> = catalog.get("events").and_then(Value::as_array).cloned().unwrap_or_default()
        .into_iter().filter(|e| crate::analysis::sanitize::truthy(e.get("name").unwrap_or(&Value::Null))).collect();
    let mut tx = pool.begin().await?;
    for (name, info) in &files {
        let content = pyjson::as_text(info.get("content"));
        let mut mine: Vec<&Value> = events.iter().filter(|e| e.get("name").and_then(Value::as_str) == Some(name)).collect();
        mine.sort_by_key(|e| pyjson::text_or_empty(e, "at"));
        let creates: Vec<&&Value> = mine.iter().filter(|e| e.get("action").and_then(Value::as_str) == Some("create")).collect();
        let created_at = match creates.last() { Some(c) => ts(c.get("at")), None => ts(info.get("modified")) };
        let floor = created_at.unwrap_or(now - Duration::days(9999));
        let patches: Vec<&&Value> = mine.iter().filter(|e| e.get("action").and_then(Value::as_str) == Some("patch")
            && ts(e.get("at")).unwrap_or(now) > floor).collect();
        let updated_at = match patches.last() { Some(p) => ts(p.get("at")), None => created_at };
        let topic = match created_at { Some(c) => topic_for(&mut tx, c).await?, None => None };
        let req: Option<(String,)> = sqlx::query_as("SELECT requested_by FROM learning.update_requests WHERE skill = $1 ORDER BY requested_at DESC LIMIT 1")
            .bind(name).fetch_optional(&mut *tx).await?;
        let meta = parse_skill(&content);
        let topic_text = topic.as_ref().map(|t| t.topic.clone()).unwrap_or_default();
        let cat = classify(&[name, &meta.description, &topic_text, &head(&content, 3000)]);
        let (mut cert, mut reason, cert_at, examiner) = certification(&mut tx, name).await?;
        if let (Some(c), Some(u)) = (cert_at, updated_at) {
            if c < u {
                cert = "pending".into();
                reason = "แก้ไขหลังสอบครั้งล่าสุด รอสอบใหม่".into();
            }
        }
        let origin = topic.as_ref().map(|t| t.origin.clone()).unwrap_or_default();
        let topic_by = match (&req, origin.as_str()) {
            (Some((by,)), "admin") => by.clone(),
            _ => origin_th(&origin),
        };
        let session_kind = creates.last().map(|c| pyjson::text_or_empty(c, "session_kind")).unwrap_or_default();
        sqlx::query("INSERT INTO learning.skills (name, description, content, device, device_class, layers, kind, sources, confidence, \
            created_at, created_by, session_kind, topic, topic_origin, topic_by, updated_at, patch_count, cert_status, cert_reason, cert_at, \
            certifier, next_update, deleted_at, deleted_by, synced_at) \
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,NULL,NULL,$23) \
            ON CONFLICT (name) DO UPDATE SET description=$2, content=$3, device=$4, device_class=$5, layers=$6, kind=$7, sources=$8, \
            confidence=$9, created_at=$10, created_by=$11, session_kind=$12, topic=$13, topic_origin=$14, topic_by=$15, updated_at=$16, \
            patch_count=$17, cert_status=$18, cert_reason=$19, cert_at=$20, certifier=$21, next_update=$22, deleted_at=NULL, deleted_by=NULL, synced_at=$23")
            .bind(name).bind(&meta.description).bind(&content).bind(&cat.device).bind(&cat.device_class).bind(&cat.layers).bind(&cat.kind)
            .bind(&meta.sources).bind(&meta.confidence).bind(created_at).bind(CREATOR).bind(&session_kind).bind(&topic_text).bind(&origin)
            .bind(&topic_by).bind(updated_at).bind(patches.len() as i32).bind(&cert).bind(&reason).bind(cert_at).bind(&examiner)
            .bind(updated_at.unwrap_or(now) + Duration::days(RELEARN_DAYS)).bind(now)
            .execute(&mut *tx).await?;
        for e in &mine {
            if let Some(at) = ts(e.get("at")) {
                let ev = match pyjson::text_or_empty(e, "action") { a if a.is_empty() => "save".to_string(), a => a };
                sqlx::query("INSERT INTO learning.skill_events (event_id, skill, at, event, actor, detail) VALUES ($1,$2,$3,$4,$5,$6) \
                             ON CONFLICT ON CONSTRAINT uq_skill_events DO NOTHING")
                    .bind(Uuid::new_v4()).bind(name).bind(at).bind(ev).bind(CREATOR)
                    .bind(json!({"sources": e.get("sources").cloned().unwrap_or(json!([])), "session_kind": e.get("session_kind").cloned().unwrap_or(Value::Null)}))
                    .execute(&mut *tx).await?;
            }
        }
        if let Some(at) = cert_at {
            sqlx::query("INSERT INTO learning.skill_events (event_id, skill, at, event, actor, detail) VALUES ($1,$2,$3,$4,$5,$6) \
                         ON CONFLICT ON CONSTRAINT uq_skill_events DO NOTHING")
                .bind(Uuid::new_v4()).bind(name).bind(at).bind(format!("exam:{cert}")).bind(&examiner).bind(json!({"reason": reason}))
                .execute(&mut *tx).await?;
        }
    }
    // skills whose files are gone (deleted outside the admin page) are marked, not dropped
    let names: Vec<String> = files.keys().cloned().collect();
    sqlx::query("UPDATE learning.skills SET deleted_at = $1, deleted_by = coalesce(deleted_by, '(file removed)') \
                 WHERE deleted_at IS NULL AND NOT (name = ANY($2))").bind(now).bind(&names).execute(&mut *tx).await?;
    // 2026-11-30: Hermes' skill proposals (outside the learning flow) wait here as learning topics
    for p in catalog.get("proposals").and_then(Value::as_array).cloned().unwrap_or_default() {
        let Some(at) = ts(p.get("at")) else { continue };
        sqlx::query("INSERT INTO learning.skill_proposals (proposal_id, at, skill, action, content, why_not_saved) \
                     VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT ON CONSTRAINT uq_skill_proposals DO NOTHING")
            .bind(Uuid::new_v4()).bind(at).bind(head(&pyjson::text_or_empty(&p, "skill"), 64))
            .bind(head(&pyjson::text_or_empty(&p, "action"), 16)).bind(pyjson::text_or_empty(&p, "content"))
            .bind(pyjson::text_or_empty(&p, "why_not_saved"))
            .execute(&mut *tx).await?;
    }
    // Proposals and update requests follow their learning topic. 'done' rows are checked too: a
    // topic is 'completed' when its notes are taken, and only after the exams does a topic without
    // a certified skill become 'failed' (requeue). Before 2026-11-30 a request synced in between
    // stayed 'done' and was never learned again.
    let props: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT proposal_id, status, topic_id FROM learning.skill_proposals WHERE status IN ('learning','done') AND topic_id IS NOT NULL")
        .fetch_all(&mut *tx).await?;
    for (pid, cur, tid) in props {
        let st: Option<String> = sqlx::query_scalar("SELECT status FROM learning_topics WHERE topic_id = $1").bind(tid).fetch_optional(&mut *tx).await?;
        if let Some(n) = follow_topic(&cur, st.as_deref()) {
            sqlx::query("UPDATE learning.skill_proposals SET status = $2 WHERE proposal_id = $1").bind(pid).bind(n).execute(&mut *tx).await?;
        }
    }
    let reqs: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT request_id, skill, status, topic_id FROM learning.update_requests WHERE status IN ('queued','scheduled','learning','done')")
        .fetch_all(&mut *tx).await?;
    for (rid, skill, cur, tid) in reqs {
        let Some(tid) = tid else { continue };
        let st: Option<String> = sqlx::query_scalar("SELECT status FROM learning_topics WHERE topic_id = $1").bind(tid).fetch_optional(&mut *tx).await?;
        let Some(n) = follow_topic(&cur, st.as_deref()) else { continue };
        if n == "queued" && cur == "done" {
            // a newer open request for the same skill already covers it
            let open: Option<Uuid> = sqlx::query_scalar(
                "SELECT request_id FROM learning.update_requests WHERE skill = $1 AND request_id <> $2 \
                 AND status IN ('queued','scheduled','learning') LIMIT 1")
                .bind(&skill).bind(rid).fetch_optional(&mut *tx).await?;
            if open.is_some() {
                sqlx::query("UPDATE learning.update_requests SET status = 'superseded' WHERE request_id = $1").bind(rid).execute(&mut *tx).await?;
                continue;
            }
        }
        sqlx::query("UPDATE learning.update_requests SET status = $2 WHERE request_id = $1").bind(rid).bind(n).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(files.len())
}

/// New status of a proposal/update request whose learning topic has status `topic`, or None to
/// keep it. A failed topic sends it back to the queue for a later session (user decision 2026-11-26).
pub fn follow_topic(cur: &str, topic: Option<&str>) -> Option<&'static str> {
    let new = match topic? {
        "completed" => "done",
        "failed" => "queued",
        "learning" => "learning",
        _ => return None,
    };
    (new != cur).then_some(new)
}

/// 2026-12-01 (user decision): keep Hermes' notes 90 days as the reference of the skills written
/// from them. `notebook` is hermes-tools' notebook result; skill-writing saves (catalog events)
/// link the notes of the 6 hours before them, i.e. the same session. Returns notes kept.
pub async fn sync_notes(pool: &Pool, notebook: &Value, catalog: &Value) -> sqlx::Result<i64> {
    let mut tx = pool.begin().await?;
    for n in notebook.get("notes").and_then(Value::as_array).into_iter().flatten() {
        let Some(at) = ts(n.get("at")) else { continue };
        sqlx::query("INSERT INTO learning.notes (at, session_id, content, sources, expires_at) VALUES ($1,$2,$3,$4,$5) \
                     ON CONFLICT (at, session_id) DO UPDATE SET content = $3, sources = $4")
            .bind(at).bind(head(&pyjson::text_or_empty(n, "session_id"), 128)).bind(pyjson::text_or_empty(n, "content"))
            .bind(n.get("sources").cloned().unwrap_or(json!([]))).bind(at + chrono::Duration::days(RELEARN_DAYS))
            .execute(&mut *tx).await?;
    }
    for e in catalog.get("events").and_then(Value::as_array).into_iter().flatten() {
        if e.get("session_kind").and_then(Value::as_str) != Some("skill_writing") {
            continue;
        }
        let (Some(at), Some(name)) = (ts(e.get("at")), e.get("name").and_then(Value::as_str)) else { continue };
        sqlx::query("UPDATE learning.notes SET skills = skills || to_jsonb($1::text) \
                     WHERE at > $2 - interval '6 hours' AND at <= $2 AND NOT skills ? $1")
            .bind(name).bind(at).execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM learning.notes WHERE expires_at < now()").execute(&mut *tx).await?;
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM learning.notes").fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(kept)
}

// --------------------------------------------------------------------------- the board

pub fn fmt(dt: Option<DateTime<Utc>>, with_time: bool) -> String {
    match dt {
        None => "-".into(),
        Some(d) => d.with_timezone(&chrono_tz::Asia::Bangkok).format(if with_time { "%d/%m/%Y %H:%M" } else { "%d/%m/%Y" }).to_string(),
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SkillRow {
    pub name: String,
    pub description: String,
    pub content: String,
    pub device: String,
    pub device_class: String,
    pub layers: String,
    pub kind: String,
    pub sources: Value,
    pub confidence: String,
    pub created_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub session_kind: String,
    pub topic: String,
    pub topic_by: String,
    pub updated_at: Option<DateTime<Utc>>,
    pub patch_count: i32,
    pub cert_status: String,
    pub cert_reason: String,
    pub cert_at: Option<DateTime<Utc>>,
    pub certifier: String,
    pub next_update: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub deleted_by: Option<String>,
}

pub const SKILL_COLS: &str = "name, description, content, device, device_class, layers, kind, sources, confidence, created_at, created_by, \
    session_kind, topic, topic_by, updated_at, patch_count, cert_status, cert_reason, cert_at, certifier, next_update, deleted_at, deleted_by";

impl SkillRow {
    pub fn category(&self, field: &str) -> &str {
        match field {
            "device_class" => &self.device_class,
            "device" => &self.device,
            "layers" => &self.layers,
            "kind" => &self.kind,
            _ => "",
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UpdateRequest {
    pub skill: String,
    pub requested_by: String,
    pub requested_at: DateTime<Utc>,
    pub status: String,
}

pub fn status_code(row: &SkillRow, request_status: Option<&str>) -> i64 {
    match request_status {
        Some("learning") => 4,
        Some("queued" | "scheduled") => 5,
        _ => status_num(&row.cert_status),
    }
}

fn days(now: DateTime<Utc>, t: Option<DateTime<Utc>>) -> i64 {
    t.map(|c| (now - c).num_seconds().div_euclid(86400)).unwrap_or(0)
}

pub fn card(row: &SkillRow, code: i64, request: Option<&UpdateRequest>, now: DateTime<Utc>) -> String {
    let sources: Vec<String> = row.sources.as_array().into_iter().flatten()
        .map(|s| format!("  - {} (tier {}): {}", pyjson::as_text(s.get("domain")), pyjson::as_text(s.get("tier")), pyjson::as_text(s.get("url")))).collect();
    let sources = if sources.is_empty() { "  -".to_string() } else { sources.join("\n") };
    let nxt = match request {
        Some(r) if matches!(r.status.as_str(), "queued" | "scheduled" | "learning") =>
            format!("รออัปเดตตามที่ {} สั่งเมื่อ {}", r.requested_by, fmt(Some(r.requested_at), true)),
        _ => format!("{} (ทบทวนทุก {RELEARN_DAYS} วัน)", fmt(row.next_update, false)),
    };
    let mut cert = status_th(code).to_string();
    if row.cert_at.is_some() {
        cert += &format!(" — สอบเมื่อ {}", fmt(row.cert_at, true));
    }
    if !row.cert_reason.is_empty() {
        cert += &format!(": {}", row.cert_reason);
    }
    let text = format!(
        "📘 {}\n{}\n\nสถานะ: {cert}\nหมวดหมู่: อุปกรณ์ {} | Class: {} | Layer: {} | ประเภท: {}\n\
         สร้างเมื่อ: {} (เรียนมาแล้ว {} วัน) | แก้ล่าสุด: {} (patch {} ครั้ง)\n\
         ผู้สร้าง: {}{}\nผู้สอน (แหล่งที่เรียนมา):\n{sources}\nผู้ตรวจรับรอง: Typhoon ({})\n\
         หัวข้อมาจาก: {}{}\nความมั่นใจ: {}\nอัปเดตครั้งถัดไป: {nxt}\n\n----- เนื้อหาเต็ม -----\n{}",
        row.name, row.description, row.device, row.device_class, row.layers, row.kind,
        fmt(row.created_at, true), days(now, row.created_at), fmt(row.updated_at, true), row.patch_count,
        row.created_by, if row.session_kind.is_empty() { String::new() } else { format!(" ในรอบเรียน {}", row.session_kind) },
        if row.certifier.is_empty() { "ยังไม่ได้สอบ" } else { &row.certifier },
        if row.topic_by.is_empty() { "-" } else { &row.topic_by },
        if row.topic.is_empty() { String::new() } else { format!(" — \"{}\"", row.topic) },
        if row.confidence.is_empty() { "-" } else { &row.confidence }, row.content);
    head(&text, 60000)
}

pub fn window_text() -> String {
    crate::config::env("HERMES_LEARNING_WINDOW", "00:00-05:00").replace('-', "–")
}

/// (LLD rows, [(key, value)]) for host hermes-skills.
pub async fn zabbix_values(pool: &Pool, now: Option<DateTime<Utc>>) -> sqlx::Result<(Vec<Value>, Vec<(String, String)>)> {
    let now = now.unwrap_or_else(Utc::now);
    let (mut lld, mut values, mut board) = (Vec::new(), Vec::new(), Vec::new());
    let rows: Vec<SkillRow> = sqlx::query_as(&format!("SELECT {SKILL_COLS} FROM learning.skills WHERE deleted_at IS NULL ORDER BY device_class, name"))
        .fetch_all(pool).await?;
    for row in &rows {
        let req: Option<UpdateRequest> = sqlx::query_as("SELECT skill, requested_by, requested_at, status FROM learning.update_requests WHERE skill = $1 ORDER BY requested_at DESC LIMIT 1")
            .bind(&row.name).fetch_optional(pool).await?;
        let code = status_code(row, req.as_ref().map(|r| r.status.as_str()));
        lld.push(json!({"{#SKILL}": row.name, "{#DEVICE}": row.device, "{#DEVCLASS}": row.device_class, "{#LAYER}": row.layers, "{#KIND}": row.kind}));
        values.push((format!("noras.skill.status[{}]", row.name), code.to_string()));
        values.push((format!("noras.skill.age[{}]", row.name), days(now, row.created_at).to_string()));
        let notes: (i64, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT count(*), max(expires_at) FROM learning.notes WHERE skills ? $1").bind(&row.name).fetch_one(pool).await.unwrap_or((0, None));
        let mut info = card(row, code, req.as_ref(), now);
        if notes.0 > 0 {
            info = info.replacen("\n\n----- เนื้อหาเต็ม -----", &format!("\nโน้ตอ้างอิง: {} โน้ต (เก็บถึง {})\n\n----- เนื้อหาเต็ม -----", notes.0, fmt(notes.1, false)), 1);
        }
        values.push((format!("noras.skill.info[{}]", row.name), info));
        board.push(format!("{} {} | {} | {} | {} | สร้าง {}", head(status_th(code), 2), row.name, row.device, row.device_class, row.layers, fmt(row.created_at, false)));
    }
    let learning: Option<(String, DateTime<Utc>, String)> = sqlx::query_as("SELECT topic, requested_at, origin FROM learning_topics WHERE status = 'learning' ORDER BY requested_at DESC LIMIT 1")
        .fetch_optional(pool).await?;
    let current = match learning {
        Some((topic, at, origin)) => format!("🔄 กำลังเรียน: {topic} (เริ่ม {}, หัวข้อจาก {})", fmt(Some(at), true), origin_th(&origin)),
        None => format!("ไม่ได้เรียนอยู่ (รอบปกติ {})", window_text()),
    };
    let exam: Option<(String, Option<i32>, Option<i32>, Option<bool>, Option<Value>, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT status, questions, correct, certified, certificate, started_at, finished_at FROM learning_exams ORDER BY started_at DESC LIMIT 1")
        .fetch_optional(pool).await?;
    let last_exam = match exam {
        None => "-".to_string(),
        Some((status, q, c, certified, cert, started, finished)) => {
            let cert = cert.unwrap_or(json!({}));
            let py = |v: Option<i32>| v.map(|x| x.to_string()).unwrap_or_else(|| "None".into());
            let score = match cert.get("score") { Some(s) => pyjson::py_str(Some(s)), None => format!("{}/{}", py(c), py(q)) };
            let certified_n = cert.get("certified_skills").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            let min = match cert.get("min_skills") { Some(m) => pyjson::py_str(Some(m)), None => "3".into() };
            format!("{}: {status}, คะแนน {score}, รับรอง {certified_n}/{min} skill, {}", fmt(Some(finished.unwrap_or(started)), true),
                    if certified == Some(true) { "ผ่าน" } else { "ไม่ผ่าน" })
        }
    };
    let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM learning.update_requests WHERE status = 'queued'").fetch_one(pool).await?;
    values.push(("noras.skills.total".into(), rows.len().to_string()));
    values.push(("noras.skills.certified".into(), rows.iter().filter(|r| r.cert_status == "certified").count().to_string()));
    values.push(("noras.skills.queued".into(), queued.to_string()));
    values.push(("noras.learning.current".into(), current));
    values.push(("noras.learning.last_exam".into(), last_exam));
    values.push(("noras.skills.board".into(), if board.is_empty() { "ยังไม่มี skill".into() } else { board.join("\n") }));
    Ok((lld, values))
}

pub async fn push(pool: &Pool, server: &str, port: u16, now: Option<DateTime<Utc>>) -> anyhow::Result<String> {
    let (lld, values) = zabbix_values(pool, now).await?;
    let mut info = send_many(server, port, &[(ZBX_HOST.into(), "noras.skills.discovery".into(), pyjson::dumps(&Value::Array(lld)))]).await?;
    let rows: Vec<(String, String, String)> = values.into_iter().map(|(k, v)| (ZBX_HOST.to_string(), k, v)).collect();
    info += &format!(" | {}", send_many(server, port, &rows).await?);
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skills_written_around_the_guard() {
        let c = json!({"skills": {"a": {"guarded": true}, "b": {"guarded": false}, "c": {}}});
        assert_eq!(unguarded(&c), vec!["b".to_string()]);
    }
    #[test]
    fn categories() {
        let c = classify(&["cisco-2960s-logging-troubleshooting", "Syslog&troubleshooting for WS-C2960S-48TD-L", "", "link flap errors"]);
        assert_eq!(c, Category { device: "Cisco WS-C2960S-48TD-L".into(), device_class: "Switch L2 (Access)".into(),
                                 layers: "L7/Mgmt".into(), kind: "Troubleshooting".into() });
        assert_eq!(classify(&["ospf area config"]).device_class, "ทั่วไป");
        assert_eq!(classify(&["Cisco ISR 2900 WAN"]).device, "Cisco ISR2900");
    }
    #[test]
    fn requests_follow_their_topic() {
        assert_eq!(follow_topic("learning", Some("completed")), Some("done"));
        // notes taken, then the exams certified nothing: back to the queue (bug before 2026-11-30)
        assert_eq!(follow_topic("done", Some("failed")), Some("queued"));
        assert_eq!(follow_topic("learning", Some("failed")), Some("queued"));
        assert_eq!(follow_topic("queued", Some("learning")), Some("learning"));
        assert_eq!(follow_topic("done", Some("completed")), None);
        assert_eq!(follow_topic("queued", Some("failed")), None);
        assert_eq!(follow_topic("queued", Some("pending")), None);
        assert_eq!(follow_topic("queued", None), None);
    }
    #[test]
    fn sources_and_confidence() {
        let m = parse_skill("---\ndescription: d\n---\nsrc: https://www.cisco.com/a., https://community.cisco.com/b | conf: กลาง\nconf: สูง");
        assert_eq!(m.description, "d");
        assert_eq!(m.sources, json!([{"url": "https://community.cisco.com/b", "domain": "community.cisco.com", "tier": "B"},
                                     {"url": "https://www.cisco.com/a", "domain": "www.cisco.com", "tier": "A"}]));
        assert_eq!(m.confidence, "สูง");
    }

    // 2026-12-03: skills written from certified notes showed "waiting for the exam": the
    // certificate names the notes (note-1..n), never the skills written from them
    #[test]
    fn a_skill_written_from_certified_notes_is_certified() {
        let cert = json!({"examiner": "typhoon", "skill_checks": [
            {"name": "note-1", "certified": true, "reason_th": "ตรงกับเอกสาร Cisco"},
            {"name": "note-2", "certified": false, "reason_th": "ไม่มีหลักฐาน"}]});
        let (ok, reason) = cert_from_notes(&cert, &["note-1".to_string()]).unwrap();
        assert!(ok && reason.contains("note-1") && reason.contains("ตรงกับเอกสาร Cisco"), "{reason}");
        let (ok, _) = cert_from_notes(&cert, &["note-1".to_string(), "note-2".to_string()]).unwrap();
        assert!(!ok, "one uncertified source note");
        assert!(cert_from_notes(&cert, &["note-9".to_string()]).is_none(), "not judged in this exam");
    }
}
