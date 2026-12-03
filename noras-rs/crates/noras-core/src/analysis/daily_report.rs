//! Morning summary of the previous 24 hours, sent to the administrator on Discord.
//!
//! User decision 2026-11-25: written **by code** (no AI), sent **every day** (also when nothing
//! happened: a morning without it means Core is down), **stored** in `daily_reports`. If Discord
//! cannot be reached, the stored report is retried every RETRY_MINUTES until noon.
use crate::db::Pool;
use crate::integrations::discord::DiscordNotifier;
use crate::integrations::external_ai::ExternalAIClient;
use crate::integrations::hermes_tools::HermesToolsClient;
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use noras_common::{head, pyjson};
use serde_json::{json, Map, Value};
use std::sync::Mutex;

pub const RETRY_MINUTES: i64 = 5;
pub const SERVICE_USERS: [&str; 6] = ["noras-core", "noras-webhook", "noras-discord", "noras-teams", "noras-line", "noras-grafana"];
pub const TOP: usize = 5;

async fn rows(pool: &Pool, sql: &str, s: DateTime<Utc>, e: DateTime<Utc>, svc: bool) -> Vec<Value> {
    let wrapped = format!("SELECT coalesce(json_agg(t), '[]'::json) FROM ({sql}) t");
    let mut q = sqlx::query_scalar::<_, Value>(&wrapped).bind(s).bind(e);
    if svc {
        q = q.bind(SERVICE_USERS.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    }
    match q.fetch_one(pool).await {
        Ok(Value::Array(a)) => a,
        Ok(_) => vec![],
        Err(err) => {
            tracing::warn!("Daily report query failed: {} ({err})", head(sql.trim(), 80));
            vec![]
        }
    }
}

/// Counter(...).most_common(n): by count, ties in first-seen order.
pub fn most_common(items: impl IntoIterator<Item = String>, n: usize) -> Vec<(String, i64)> {
    let mut order: Vec<String> = Vec::new();
    let mut counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for i in items {
        if !counts.contains_key(&i) {
            order.push(i.clone());
        }
        *counts.entry(i).or_default() += 1;
    }
    let mut v: Vec<(String, i64)> = order.into_iter().map(|k| { let c = counts[&k]; (k, c) }).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(n);
    v
}

fn s(v: &Value, k: &str) -> String {
    pyjson::as_text(v.get(k))
}

fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Python's float repr with one decimal (round(x, 1)).
pub fn py_float1(x: f64) -> String {
    let r = (x * 10.0).round_ties_even() / 10.0;
    if r.fract() == 0.0 { format!("{r:.1}") } else { format!("{r}") }
}

pub async fn collect(pool: &Pool, start: DateTime<Utc>, end: DateTime<Utc>) -> Value {
    let problems = rows(pool, "SELECT payload->>'name' AS name, coalesce(payload->'host'->>'visible_name','') AS host, (payload->>'severity_level')::int AS sev \
        FROM events WHERE source = 'zabbix' AND event_type = 'zabbix.problem' AND received_at >= $1 AND received_at < $2", start, end, false).await;
    let recoveries = rows(pool, "SELECT payload->>'name' AS name, coalesce(payload->'host'->>'visible_name','') AS host, \
        extract(epoch FROM occurred_at - (payload->>'problem_started_at')::timestamptz) AS secs \
        FROM events WHERE source = 'zabbix' AND event_type = 'zabbix.recovery' AND received_at >= $1 AND received_at < $2", start, end, false).await;
    let open_now = rows(pool, "SELECT technical_name, name, severity, started_at FROM noras_zabbix.problems_open WHERE $1::timestamptz IS NOT NULL AND $2::timestamptz IS NOT NULL ORDER BY severity DESC, started_at", start, end, false).await;
    let fixes = rows(pool, "SELECT u.at, u.username, u.message, u.closed, t.name FROM noras_zabbix.problem_updates u \
        LEFT JOIN noras_zabbix.trigger_events t ON t.eventid = u.eventid WHERE u.at >= $1 AND u.at < $2 AND u.username <> ALL($3) ORDER BY u.at", start, end, true).await;
    let audit = rows(pool, "SELECT username, action, resource, resourcename FROM noras_zabbix.audit_recent WHERE at >= $1 AND at < $2", start, end, false).await;
    let analyses = rows(pool, "SELECT status, coalesce(model,'') AS model, extract(epoch FROM completed_at - requested_at) AS secs \
        FROM alert_analyses WHERE requested_at >= $1 AND requested_at < $2", start, end, false).await;
    let exam = rows(pool, "SELECT status, questions, correct, certified, details->'skills' AS skills, details->'studied' AS studied, report IS NOT NULL AS has_report \
        FROM learning_exams WHERE started_at >= $1 AND $2::timestamptz IS NOT NULL ORDER BY started_at DESC LIMIT 1", start, end, false).await;

    let changes: Vec<&Value> = audit.iter().filter(|a| !["login", "logout", "failed_login", "push"].contains(&s(a, "action").as_str())).collect();
    let completed: Vec<&Value> = analyses.iter().filter(|a| s(a, "status") == "completed").collect();
    let mut by_sev = Map::new();
    for (k, n) in most_common(problems.iter().map(|p| p.get("sev").and_then(Value::as_i64).unwrap_or(0).to_string()), usize::MAX) {
        by_sev.insert(k, json!(n));
    }
    let pairs = |v: Vec<(String, i64)>| Value::Array(v.into_iter().map(|(a, b)| json!([a, b])).collect());
    json!({
        "problems": problems.len(),
        "by_severity": by_sev,
        "top_hosts": pairs(most_common(problems.iter().map(|p| s(p, "host")), TOP)),
        "resolved": recoveries.len(),
        "avg_resolve_min": if recoveries.is_empty() { Value::Null } else {
            json!(crate::analysis::exam::py_round(recoveries.iter().map(|r| f(r, "secs")).sum::<f64>() / recoveries.len() as f64 / 60.0)) },
        "open_now": open_now.iter().map(|o| json!({"host": o.get("technical_name"), "name": o.get("name"), "severity": o.get("severity")})).collect::<Vec<_>>(),
        "fixes": fixes.iter().map(|x| json!({"user": x.get("username"), "problem": s(x, "name"), "message": head(&s(x, "message"), 150), "closed": x.get("closed")})).collect::<Vec<_>>(),
        "changes": changes.len(),
        "changes_by": pairs(most_common(changes.iter().map(|c| format!("{}: {} {}", pyjson::py_str(c.get("username")), pyjson::py_str(c.get("action")), pyjson::py_str(c.get("resource")))), TOP)),
        "changed_names": most_common(changes.iter().map(|c| s(c, "resourcename")).filter(|n| !n.is_empty()), TOP).into_iter().map(|(n, _)| n).collect::<Vec<_>>(),
        "failed_logins": audit.iter().filter(|a| s(a, "action") == "failed_login").count(),
        "logins": pairs(most_common(audit.iter().filter(|a| s(a, "action") == "login").map(|a| s(a, "username")), TOP)),
        "analyses": analyses.len(),
        "analyses_completed": completed.len(),
        "analyses_failed": analyses.iter().filter(|a| s(a, "status") == "failed").count(),
        "analyses_skipped": analyses.iter().filter(|a| s(a, "status") == "skipped").count(),
        "analyses_external": completed.iter().filter(|a| s(a, "model").contains(" review")).count(),
        "analyses_fallback": completed.iter().filter(|a| s(a, "model").contains("fallback")).count(),
        "analysis_avg_min": if completed.is_empty() { Value::Null } else {
            json!(((completed.iter().map(|a| f(a, "secs")).sum::<f64>() / completed.len() as f64 / 60.0) * 10.0).round_ties_even() / 10.0) },
        "exam": exam.first().cloned().unwrap_or(Value::Null),
    })
}

fn sev_th(v: Option<&Value>) -> String {
    let i = v.and_then(|x| x.as_i64().or_else(|| noras_common::severity::level_of(&pyjson::as_text(Some(x))))).unwrap_or(0);
    noras_common::severity::label(i)
}

pub fn build(day: NaiveDate, data: &Value, extra: &Value) -> String {
    let n = |k: &str| data.get(k).and_then(Value::as_i64).unwrap_or(0);
    let arr = |k: &str| data.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut lines = vec![format!("🌅 N.O.R.A.S. สรุปประจำวัน {day} (24 ชม.ที่ผ่านมา)")];
    let quiet = n("problems") == 0 && arr("open_now").is_empty() && n("changes") == 0 && arr("fixes").is_empty() && n("failed_logins") == 0;
    if quiet {
        lines.push("✅ เมื่อวานปกติ ไม่มีปัญหา ไม่มีการเปลี่ยนแปลง".into());
    }
    let avg = data.get("avg_resolve_min").filter(|v| !v.is_null()).map(|v| format!(" (เฉลี่ย {} นาที)", pyjson::as_text(Some(v)))).unwrap_or_default();
    lines.push(format!("\n🚨 Alert: เกิดใหม่ {} · หายแล้ว {}{avg}", n("problems"), n("resolved")));
    if let Some(by) = data.get("by_severity").and_then(Value::as_object).filter(|o| !o.is_empty()) {
        let mut items: Vec<(i64, i64)> = by.iter().map(|(k, v)| (k.parse().unwrap_or(0), v.as_i64().unwrap_or(0))).collect();
        items.sort_by(|a, b| b.cmp(a));
        lines.push(format!("ตามระดับ: {}", items.iter().map(|(s, c)| format!("{} {c}", noras_common::severity::label(*s as i64))).collect::<Vec<_>>().join(", ")));
    }
    let top = arr("top_hosts");
    if !top.is_empty() {
        lines.push(format!("host ที่มีปัญหาบ่อย: {}", top.iter().map(|p| format!("{} ({})", pyjson::as_text(p.get(0)), pyjson::as_text(p.get(1)))).collect::<Vec<_>>().join(", ")));
    }
    let open = arr("open_now");
    if !open.is_empty() {
        lines.push(format!("⏳ ยังค้างอยู่ {}:", open.len()));
        for o in open.iter().take(TOP) {
            lines.push(format!("• [{}] {}: {}", sev_th(o.get("severity")), s(o, "host"), head(&s(o, "name"), 80)));
        }
    }
    let fixes = arr("fixes");
    lines.push(format!("\n🛠 การแก้ไขของ Admin: {}", fixes.len()));
    for x in fixes.iter().take(TOP) {
        let closed = x.get("closed").map(crate::analysis::sanitize::truthy).unwrap_or(false);
        lines.push(format!("• {}{}: {} — {}", s(x, "user"), if closed { " (ปิดปัญหา)" } else { "" }, head(&s(x, "problem"), 60), head(&s(x, "message"), 80)));
    }
    lines.push(format!("\n🔧 การเปลี่ยนแปลงใน Zabbix: {}", n("changes")));
    for p in arr("changes_by") {
        lines.push(format!("• {} ×{}", pyjson::as_text(p.get(0)), pyjson::as_text(p.get(1))));
    }
    let names = arr("changed_names");
    if !names.is_empty() {
        lines.push(format!("ที่เปลี่ยน: {}", names.iter().map(|x| head(&pyjson::as_text(Some(x)), 40)).collect::<Vec<_>>().join(", ")));
    }
    let skipped = n("analyses_skipped");
    let avg_min = data.get("analysis_avg_min").and_then(Value::as_f64).map(|x| format!(" · เฉลี่ย {} นาที", py_float1(x))).unwrap_or_default();
    lines.push(format!("\n🤖 AI วิเคราะห์ {} ครั้ง: สำเร็จ {} (Typhoon {} · ในเครื่อง {}) · ล้มเหลว {}{}{avg_min}",
        n("analyses"), n("analyses_completed"), n("analyses_external"), n("analyses_fallback"), n("analyses_failed"),
        if skipped > 0 { format!(" · ข้าม {skipped} (หายเองก่อนวิเคราะห์)") } else { String::new() }));
    match data.get("exam").filter(|e| e.is_object()) {
        Some(exam) => {
            let skills: Vec<String> = exam.get("skills").and_then(Value::as_array).into_iter().flatten().map(|x| pyjson::as_text(Some(x))).collect();
            let status = s(exam, "status");
            if status == "completed" {
                let certified = exam.get("certified").map(crate::analysis::sanitize::truthy).unwrap_or(false);
                lines.push(format!("\n📘 เรียนรู้เมื่อคืน: skill {} ({}) · สอบ {}/{} · {}", skills.len(), skills.iter().take(3).cloned().collect::<Vec<_>>().join(", "),
                    pyjson::py_str(exam.get("correct")), pyjson::py_str(exam.get("questions")), if certified { "✅ Typhoon รับรอง" } else { "❌ ไม่ผ่านการรับรอง" }));
            } else if status == "no_learning" {
                lines.push(format!("\n📘 เรียนรู้เมื่อคืน: {status} (ไม่ได้ skill ใหม่)"));
            } else {
                lines.push(format!("\n📘 เรียนรู้เมื่อคืน: {status}"));
            }
        }
        None => lines.push("\n📘 เรียนรู้เมื่อคืน: ไม่มีการเรียนหรือสอบ".into()),
    }
    let guard = extra.get("guard_blocked").filter(|v| !v.is_null()).map(|v| format!(" · guard ปฏิเสธการบันทึกความรู้ {} ครั้ง", pyjson::as_text(Some(v)))).unwrap_or_default();
    lines.push(format!("\n🔐 ความปลอดภัย: login Zabbix ไม่สำเร็จ {} ครั้ง{guard}", n("failed_logins")));
    let logins = arr("logins");
    if !logins.is_empty() {
        lines.push(format!("เข้าระบบ Zabbix: {}", logins.iter().map(|p| format!("{} ({})", pyjson::as_text(p.get(0)), pyjson::as_text(p.get(1)))).collect::<Vec<_>>().join(", ")));
    }
    let health = if open.is_empty() { "✅ ทุกบริการปกติ".to_string() } else { format!("⚠️ มีปัญหาค้าง {} รายการ", open.len()) };
    let typhoon = match extra.get("typhoon") {
        Some(Value::Bool(t)) => format!(" · Typhoon {}", if *t { "✅ ตอบได้" } else { "❌ ติดต่อไม่ได้" }),
        _ => String::new(),
    };
    lines.push(format!("\n💚 สุขภาพระบบ: {health}{typhoon}"));
    head(&lines.join("\n"), 20000) // Discord splits long text into embeds/messages
}

pub struct DailyReporter {
    pub pool: Pool,
    pub notifier: DiscordNotifier,
    pub tools: Option<HermesToolsClient>,
    pub external: Option<ExternalAIClient>,
    pub at: NaiveTime,
    pub tz: chrono_tz::Tz,
    next_try: Mutex<Option<DateTime<Utc>>>,
}

impl DailyReporter {
    pub fn new(pool: Pool, notifier: DiscordNotifier, tools: Option<HermesToolsClient>, external: Option<ExternalAIClient>, at: &str, tz: &str) -> Self {
        let mut it = at.split(':').map(|x| x.trim().parse::<u32>().unwrap_or(0));
        let at = NaiveTime::from_hms_opt(it.next().unwrap_or(5), it.next().unwrap_or(30), 0).unwrap_or_default();
        Self { pool, notifier, tools, external, at, tz: tz.parse().unwrap_or(chrono_tz::Asia::Bangkok), next_try: Mutex::new(None) }
    }

    pub async fn due(&self, now: DateTime<Utc>) -> sqlx::Result<Option<NaiveDate>> {
        let local = now.with_timezone(&self.tz);
        if local.time() < self.at || local.hour() >= 12 {
            return Ok(None);
        }
        let sent: Option<Option<DateTime<Utc>>> = sqlx::query_scalar("SELECT sent_at FROM daily_reports WHERE report_date = $1").bind(local.date_naive()).fetch_optional(&self.pool).await?;
        Ok(match sent {
            None | Some(None) => Some(local.date_naive()), // retried until noon
            Some(Some(_)) => None,
        })
    }

    pub async fn run(&self, now: Option<DateTime<Utc>>) -> sqlx::Result<bool> {
        let now = now.unwrap_or_else(Utc::now);
        if let Some(next) = *self.next_try.lock().unwrap() {
            if now < next {
                return Ok(false);
            }
        }
        let Some(day) = self.due(now).await? else { return Ok(false) };
        let stored: Option<String> = sqlx::query_scalar("SELECT report FROM daily_reports WHERE report_date = $1").bind(day).fetch_optional(&self.pool).await?;
        let report = match stored {
            Some(r) => r,
            None => {
                let (end, start) = (now, now - Duration::hours(24));
                let mut data = collect(&self.pool, start, end).await;
                let mut extra = Map::new();
                if let Some(t) = &self.tools {
                    let blocked = match t.call("learning_record", &json!({"since": noras_common::time::isoformat(&start)})).await {
                        Ok(text) => serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("blocked").cloned()).unwrap_or(Value::Null),
                        Err(_) => Value::Null,
                    };
                    extra.insert("guard_blocked".into(), blocked);
                }
                if let Some(x) = &self.external {
                    // one tiny request: is the external AI reachable?
                    let ok = x.chat(&json!([{"role": "user", "content": "ping"}]), None, "auto", 5, 0.3).await.is_ok();
                    extra.insert("typhoon".into(), json!(ok));
                }
                let extra = Value::Object(extra);
                let report = build(day, &data, &extra);
                data["extra"] = extra;
                sqlx::query("INSERT INTO daily_reports (report_date, period_from, period_to, data, report, attempts) VALUES ($1,$2,$3,$4,$5,0)")
                    .bind(day).bind(start).bind(end).bind(&data).bind(&report).execute(&self.pool).await?;
                report
            }
        };
        let error = match self.notifier.send(&report, None).await {
            Ok(()) => None,
            Err(e) => {
                let msg = head(&format!("RuntimeError: {e}"), 300);
                tracing::warn!("Daily report {day} not sent: {msg}");
                Some(msg)
            }
        };
        sqlx::query("UPDATE daily_reports SET attempts = attempts + 1, error = $2, sent_at = CASE WHEN $2 IS NULL THEN now() ELSE sent_at END WHERE report_date = $1")
            .bind(day).bind(&error).execute(&self.pool).await?;
        *self.next_try.lock().unwrap() = error.as_ref().map(|_| now + Duration::minutes(RETRY_MINUTES));
        Ok(error.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_day_and_busy_day() {
        let quiet = json!({"problems": 0, "by_severity": {}, "top_hosts": [], "resolved": 0, "avg_resolve_min": null, "open_now": [], "fixes": [],
            "changes": 0, "changes_by": [], "changed_names": [], "failed_logins": 0, "logins": [], "analyses": 0, "analyses_completed": 0,
            "analyses_failed": 0, "analyses_skipped": 0, "analyses_external": 0, "analyses_fallback": 0, "analysis_avg_min": null, "exam": null});
        let r = build(NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(), &quiet, &json!({"typhoon": true, "guard_blocked": 3}));
        for must in ["2026-11-29", "✅ เมื่อวานปกติ", "ไม่มีการเรียนหรือสอบ", "guard ปฏิเสธการบันทึกความรู้ 3 ครั้ง", "Typhoon ✅ ตอบได้", "✅ ทุกบริการปกติ"] {
            assert!(r.contains(must), "{must}\n{r}");
        }
        let mut busy = quiet.clone();
        busy["problems"] = json!(3);
        busy["by_severity"] = json!({"2": 2, "4": 1});
        busy["open_now"] = json!([{"host": "sw", "name": "Link down", "severity": 3}]);
        busy["analyses"] = json!(2);
        busy["analyses_completed"] = json!(2);
        busy["analysis_avg_min"] = json!(3.0);
        busy["exam"] = json!({"status": "completed", "questions": 10, "correct": 8, "certified": true, "skills": ["a", "b"]});
        let r = build(NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(), &busy, &json!({}));
        for must in ["ตามระดับ: รุนแรง (High) 1, คำเตือน (Warning) 2", "• [ปานกลาง (Average)] sw: Link down", "เฉลี่ย 3.0 นาที", "skill 2 (a, b) · สอบ 8/10 · ✅ Typhoon รับรอง", "⚠️ มีปัญหาค้าง 1 รายการ"] {
            assert!(r.contains(must), "{must}\n{r}");
        }
        assert_eq!(most_common(["a", "b", "b", "c", "a", "b"].iter().map(|s| s.to_string()), 2), vec![("b".into(), 3), ("a".into(), 2)]);
    }
}
