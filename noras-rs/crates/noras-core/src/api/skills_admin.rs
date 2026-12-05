//! Skill admin page (user decision 2026-11-27): list, update (re-learn) and delete skills.
//!
//! GET  /skills          every skill as a card (same data as the Zabbix skill board), by class
//! POST /skills/action   update one skill / every skill of a category / delete one skill
//!
//! Every action needs a Zabbix **Super admin** user name and password, checked with the Zabbix
//! API (user.login + user.checkAuthentication, then logout) and never stored. Update = the skill
//! goes first in the learning queue (next session, or now with a 2-hour make-up). Delete =
//! hermes-tools moves the skill and its memory entries to the trash (recoverable).
use crate::analysis::skills::{self as catalog, SkillRow, UpdateRequest, SKILL_COLS};
use crate::db::Pool;
use crate::integrations::zabbix_api::ZabbixApiClient;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;

pub const SUPER_ADMIN: i64 = 3;
pub const MAKEUP_HOURS: i64 = 2;
pub const CATEGORY_FIELDS: [(&str, &str); 4] = [("device_class", "Class"), ("device", "อุปกรณ์"), ("layers", "Layer"), ("kind", "ประเภท")];

pub fn router() -> Router<AppState> {
    Router::new().route("/skills", get(skills_page)).route("/skills/action", post(skills_action))
}

/// html.escape(s, quote=True)
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

pub enum AdminCheck {
    Denied(String),
    Unreachable,
}

/// The Zabbix user name if these are a Super admin's credentials.
pub async fn verify_super_admin(username: &str, password: &str) -> Result<String, AdminCheck> {
    if username.is_empty() || password.is_empty() {
        return Err(AdminCheck::Denied("ต้องใส่ชื่อผู้ใช้และรหัสผ่าน Zabbix Admin".into()));
    }
    let z = ZabbixApiClient::from_env();
    let api_err = |e: crate::integrations::zabbix_api::ZabbixApiError| {
        if e.0.starts_with("Zabbix API request failed") { AdminCheck::Unreachable } else { AdminCheck::Denied(String::new()) }
    };
    let token = z.call_with("user.login", json!({"username": username, "password": password}), None).await.map_err(api_err)?;
    let token = noras_common::pyjson::as_text(Some(&token));
    let me = z.call_with("user.checkAuthentication", json!({"token": token}), None).await;
    let _ = z.call_with("user.logout", json!({}), Some(&token)).await;
    let me = me.map_err(api_err)?;
    let kind = noras_common::pyjson::int_arg(me.get("type"), 0).unwrap_or(0);
    if kind != SUPER_ADMIN {
        return Err(AdminCheck::Denied("ผู้ใช้นี้ไม่ใช่ Zabbix Super admin".into()));
    }
    let name = noras_common::pyjson::text_or_empty(&me, "username");
    Ok(if name.is_empty() { username.to_string() } else { name })
}

async fn delete_in_hermes(name: &str, by: &str) -> anyhow::Result<Value> {
    let tools = crate::integrations::hermes_tools::HermesToolsClient::from_env(30.0);
    Ok(tools.admin("/admin/delete_skill", &crate::config::env("HERMES_TOOLS_ADMIN_TOKEN", ""), &json!({"name": name, "by": by}), 30.0).await?)
}

pub async fn request_update(pool: &Pool, names: &[String], by: &str, start_now: bool, now: DateTime<Utc>) -> sqlx::Result<usize> {
    let mut queued = 0;
    let mut tx = pool.begin().await?;
    for name in names {
        let busy: Option<Uuid> = sqlx::query_scalar("SELECT request_id FROM learning.update_requests WHERE skill = $1 AND status IN ('queued','learning') LIMIT 1")
            .bind(name).fetch_optional(&mut *tx).await?;
        if busy.is_some() {
            continue;
        }
        sqlx::query("INSERT INTO learning.update_requests (request_id, skill, requested_by, requested_at, status) VALUES ($1,$2,$3,$4,'queued')")
            .bind(Uuid::new_v4()).bind(name).bind(by).bind(now).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO learning.skill_events (event_id, skill, at, event, actor, detail) VALUES ($1,$2,$3,'update_requested',$4,$5)")
            .bind(Uuid::new_v4()).bind(name).bind(now).bind(by).bind(json!({"start_now": start_now})).execute(&mut *tx).await?;
        queued += 1;
    }
    if queued > 0 && start_now {
        let active: Option<Uuid> = sqlx::query_scalar("SELECT makeup_id FROM learning_makeup_windows WHERE start_at <= $1 AND end_at > $1 LIMIT 1")
            .bind(now).fetch_optional(&mut *tx).await?;
        if active.is_none() {
            sqlx::query("INSERT INTO learning_makeup_windows (makeup_id, for_session, start_at, end_at, approved_by) VALUES ($1, NULL, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(now).bind(now + Duration::hours(MAKEUP_HOURS)).bind(format!("{by} (skills page)"))
                .execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    Ok(queued)
}

pub async fn delete_skill(pool: &Pool, name: &str, by: &str, now: DateTime<Utc>) -> anyhow::Result<Value> {
    let result = delete_in_hermes(name, by).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE learning.skills SET deleted_at = $2, deleted_by = $3 WHERE name = $1").bind(name).bind(now).bind(by).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO learning.skill_events (event_id, skill, at, event, actor, detail) VALUES ($1,$2,$3,'deleted',$4,$5)")
        .bind(Uuid::new_v4()).bind(name).bind(now).bind(by)
        .bind(json!({"trash": result.get("trash"), "memory_entries_removed": result.get("memory_entries_removed")}))
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(result)
}

const CSS: &str = r#"
:root{--bg:#f6f7f9;--card:#fff;--fg:#1d2330;--mut:#5b6475;--bd:#d9dee7;--acc:#d6312b}
@media (prefers-color-scheme:dark){:root{--bg:#14171c;--card:#1d2128;--fg:#e6e9ef;--mut:#9aa3b2;--bd:#323946}}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,sans-serif}
main{max-width:1100px;margin:0 auto;padding:16px}
h1{font-size:22px}h2{font-size:17px;margin-top:28px;border-bottom:1px solid var(--bd)}
.card{background:var(--card);border:1px solid var(--bd);border-radius:8px;padding:12px;margin:10px 0}
.card pre{white-space:pre-wrap;font:13px/1.45 ui-monospace,monospace;margin:0}
details summary{cursor:pointer;font-weight:600}
form{background:var(--card);border:1px solid var(--bd);border-radius:8px;padding:12px;display:grid;gap:8px}
label{display:grid;gap:2px}input,select{font:inherit;padding:6px;border:1px solid var(--bd);border-radius:6px;
background:var(--bg);color:var(--fg)}button{font:inherit;padding:8px;border-radius:6px;border:0;
background:var(--acc);color:#fff;cursor:pointer}.mut{color:var(--mut)}.msg{padding:10px;border-radius:6px;
border:1px solid var(--bd);background:var(--card)}
"#;

fn page(body: &str) -> Response {
    let mut r = Html(format!("<!doctype html><html lang=th><head><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
        <title>N.O.R.A.S. Skills</title><style>{CSS}</style></head><body><main>{body}</main></body></html>")).into_response();
    r.headers_mut().insert("Cache-Control", "no-store".parse().unwrap());
    r
}

fn head_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// "<exam id>/<note>" of a refused note waiting for the Admin (user decision 2026-12-02, Q6).
pub fn parse_appeal_ref(v: &str) -> Option<(Uuid, String)> {
    let (id, note) = v.split_once('/')?;
    let ok = !note.is_empty() && note.len() <= 64 && note.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    Some((Uuid::parse_str(id).ok()?, note.to_string())).filter(|_| ok)
}

/// The Admin's final word on a refused note after three failed appeals with a weakness found.
pub async fn decide_appeal(pool: &Pool, exam_id: Uuid, note: &str, certify: bool, by: &str) -> sqlx::Result<bool> {
    let status = if certify { "admin_certified" } else { "admin_rejected" };
    let n = sqlx::query("UPDATE learning.cert_appeals SET status = $3, decided_by = $4, decided_at = now(), updated_at = now() \
                         WHERE exam_id = $1 AND note = $2 AND status = 'admin'")
        .bind(exam_id).bind(note).bind(status).bind(by).execute(pool).await?.rows_affected();
    Ok(n > 0)
}

/// 2026-12-04 (user decision Q3): the Admin's word on a topic Typhoon did not pass. Allow: it is
/// learned (whole; split later if it runs out of time). Drop: it is never planned again.
pub async fn decide_topic(pool: &Pool, parent_key: &str, allow: bool, by: &str) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE learning.topic_plans SET status = $2, decided_by = $3, updated_at = now() WHERE parent_key = $1 AND status = 'admin'")
        .bind(parent_key).bind(if allow { "whole" } else { "dropped" }).bind(by).execute(pool).await?.rows_affected();
    Ok(n > 0)
}

/// 2026-12-04 (auditor Q5/Q6): notes the auditor held and the guard rules it added or proposed.
async fn auditor_section(pool: &Pool) -> sqlx::Result<Vec<String>> {
    let e = escape;
    let mut out = Vec::new();
    let holds: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT exam_id, note, reason_th, text FROM auditor.holds WHERE status = 'held' ORDER BY at").fetch_all(pool).await?;
    if !holds.is_empty() {
        out.push("<h2>🛡️ โน้ตที่ผู้ตรวจการระงับใบรับรอง (รอ Admin)</h2>".to_string());
        for (id, n, why, text) in &holds {
            out.push(format!("<div class=card><details><summary>{} · สอบ {} · {}</summary><pre>{}</pre></details></div>",
                e(n), e(&id.to_string()[..8]), e(&head_chars(why, 200)), e(text)));
        }
        let opts: String = holds.iter().map(|(id, n, _, _)| format!("<option value='{id}/{}'>{} ({})</option>", e(n), e(n), &id.to_string()[..8])).collect();
        out.push(format!("<form method=post action=/skills/action><b>คำตัดสินของ Admin</b>
<label>โน้ต<select name=hold required>{opts}</select></label>
<label>คำตัดสิน<select name=op required><option value=hold_release>ปล่อย (ใช้เขียน skill รอบถัดไป)</option><option value=hold_reject>ไม่รับรอง</option></select></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>"));
    }
    let rules: Vec<(Uuid, String, String, String, String, String)> = sqlx::query_as(
        "SELECT rule_id, kind, pattern, reason_th, example, status FROM auditor.guard_rules WHERE status IN ('proposed', 'active') ORDER BY at").fetch_all(pool).await?;
    if !rules.is_empty() {
        out.push("<h2>🧱 กฎ Guard จากผู้ตรวจการ (เข้มขึ้นอย่างเดียว)</h2>".to_string());
        for (_, k, pat, why, ex, st) in &rules {
            out.push(format!("<div class=card><details><summary>{} · {} · <code>{}</code></summary><p>{}</p><pre>{}</pre></details></div>",
                if st == "active" { "✅ ใช้งาน" } else { "💡 เสนอ" }, e(k), e(pat), e(why), e(ex)));
        }
        let opts: String = rules.iter().map(|(id, k, pat, _, _, st)| format!("<option value='{id}'>[{}] {}: {}</option>", e(st), e(k), e(&head_chars(pat, 80)))).collect();
        out.push(format!("<form method=post action=/skills/action><b>กฎ Guard</b>
<label>กฎ<select name=rule required>{opts}</select></label>
<label>การทำงาน<select name=op required><option value=rule_activate>เปิดใช้ (กฎที่เสนอ)</option><option value=rule_revoke>ยกเลิก</option></select></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>"));
    }
    Ok(out)
}

async fn render(state: &AppState, msg: &str) -> Response {
    let Some(pool) = state.pool.clone() else { return page("<p class=msg>Database is not configured.</p>") };
    match render_inner(&pool, msg).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Skills page: {e}");
            crate::api::ApiError::Db(e).into_response()
        }
    }
}

async fn render_inner(pool: &Pool, msg: &str) -> sqlx::Result<Response> {
    let now = Utc::now();
    let rows: Vec<SkillRow> = sqlx::query_as(&format!("SELECT {SKILL_COLS} FROM learning.skills WHERE deleted_at IS NULL ORDER BY device_class, name")).fetch_all(pool).await?;
    let reqs: HashMap<String, UpdateRequest> = sqlx::query_as::<_, UpdateRequest>("SELECT skill, requested_by, requested_at, status FROM learning.update_requests ORDER BY requested_at")
        .fetch_all(pool).await?.into_iter().map(|r| (r.skill.clone(), r)).collect();
    let deleted: Vec<SkillRow> = sqlx::query_as(&format!("SELECT {SKILL_COLS} FROM learning.skills WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 10")).fetch_all(pool).await?;
    let e = escape;
    let names: String = rows.iter().map(|r| format!("<option value='{}'>{}</option>", e(&r.name), e(&r.name))).collect();
    let mut cats = String::new();
    for (field, label) in CATEGORY_FIELDS {
        let values: BTreeSet<&str> = rows.iter().map(|r| r.category(field)).collect();
        for v in values {
            cats += &format!("<option value='{field}={}'>{}: {}</option>", e(v), e(label), e(v));
        }
    }
    let mut out = vec![format!("<h1>📘 N.O.R.A.S. Skills</h1><p class=mut>{} skill · ข้อมูลชุดเดียวกับ Zabbix host “Hermes Skills” · อัปเดตทุก 5 นาที</p>", rows.len())];
    if !msg.is_empty() {
        out.push(format!("<p class=msg>{}</p>", e(msg)));
    }
    out.push(format!("<form method=post action=/skills/action>
<b>จัดการ skill (ต้องใช้รหัส Zabbix Super admin)</b>
<label>การทำงาน<select name=op required>
<option value=update>อัปเดต skill เดียว</option><option value=update_category>อัปเดตทั้งหมวด</option>
<option value=delete>ลบ skill เดียว (ย้ายไปถังขยะ กู้คืนได้)</option></select></label>
<label>Skill (สำหรับงาน skill เดียว)<select name=skill><option value=''>-</option>{names}</select></label>
<label>หมวด (สำหรับอัปเดตทั้งหมวด)<select name=category><option value=''>-</option>{cats}</select></label>
<label><span><input type=checkbox name=start_now value=1> เริ่มเรียนทันที (เปิดรอบชดเชย {MAKEUP_HOURS} ชม.)
ถ้าไม่ติ๊ก จะเรียนในรอบ {}</span></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>", catalog::window_text()));
    let waiting: Vec<(Uuid, String, Value)> = sqlx::query_as("SELECT exam_id, note, record FROM learning.cert_appeals WHERE status = 'admin' ORDER BY updated_at")
        .fetch_all(pool).await?;
    if !waiting.is_empty() {
        let opts: String = waiting.iter().map(|(id, n, _)| format!("<option value='{id}/{}'>{} ({})</option>", e(n), e(n), &id.to_string()[..8])).collect();
        out.push("<h2>⚖️ โน้ตที่รอ Admin ตัดสิน (อุทธรณ์ครบ 3 ครั้ง แต่พบจุดอ่อนในคำตัดสิน)</h2>".to_string());
        for (id, n, rec) in &waiting {
            let weak: Vec<String> = rec.get("weaknesses").and_then(Value::as_array).into_iter().flatten().map(|w| noras_common::pyjson::as_text(Some(w))).collect();
            out.push(format!("<div class=card><details><summary>{} · สอบ {} · จุดอ่อน: {}</summary><pre>{}</pre></details></div>",
                e(n), e(&id.to_string()[..8]), e(&weak.join("; ")), e(&serde_json::to_string_pretty(rec).unwrap_or_default())));
        }
        out.push(format!("<form method=post action=/skills/action><b>คำตัดสินของ Admin (เป็นที่สุด)</b>
<label>โน้ต<select name=appeal required>{opts}</select></label>
<label>คำตัดสิน<select name=op required><option value=appeal_certify>รับรอง</option><option value=appeal_reject>ไม่รับรอง</option></select></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>"));
    }
    // 2026-12-04 (user decision Q3): topics Typhoon did not pass wait for the Admin
    let topics: Vec<(String, String, Value)> = sqlx::query_as(
        "SELECT parent_key, parent_topic, verdict FROM learning.topic_plans WHERE status = 'admin' ORDER BY updated_at").fetch_all(pool).await?;
    if !topics.is_empty() {
        let opts: String = topics.iter().map(|(k, _, _)| format!("<option value='{}'>{}</option>", e(k), e(&head_chars(k, 90)))).collect();
        out.push("<h2>🧭 หัวข้อเรียนที่ Typhoon ไม่ผ่าน (รอ Admin)</h2>".to_string());
        for (k, t, v) in &topics {
            let failed: Vec<String> = v.get("failed").and_then(Value::as_array).into_iter().flatten().map(|x| noras_common::pyjson::as_text(Some(x))).collect();
            out.push(format!("<div class=card><details><summary>{} · ไม่ผ่าน: {} · {}</summary><pre>{}</pre></details></div>",
                e(&head_chars(k, 90)), e(&failed.join(", ")), e(&head_chars(&noras_common::pyjson::text_or_empty(v, "reason_th"), 200)), e(t)));
        }
        out.push(format!("<form method=post action=/skills/action><b>คำตัดสินของ Admin</b>
<label>หัวข้อ<select name=topic required>{opts}</select></label>
<label>คำตัดสิน<select name=op required><option value=topic_allow>ให้เรียน</option><option value=topic_drop>ไม่เรียน (ตัดออก)</option></select></label>
<label>ชื่อผู้ใช้ Zabbix<input name=username autocomplete=username required></label>
<label>รหัสผ่าน Zabbix<input name=password type=password autocomplete=current-password required></label>
<button type=submit>ยืนยัน</button></form>"));
    }
    out.extend(auditor_section(pool).await?);
    let mut group: Option<&str> = None;
    for r in &rows {
        if group != Some(r.device_class.as_str()) {
            group = Some(&r.device_class);
            out.push(format!("<h2>{}</h2>", e(&r.device_class)));
        }
        let req = reqs.get(&r.name);
        let code = catalog::status_code(r, req.map(|x| x.status.as_str()));
        out.push(format!("<div class=card id='{}'><details><summary>{} · {} <span class=mut>· {} · {} · {}</span></summary><pre>{}</pre></details></div>",
            e(&r.name), e(catalog::status_th(code)), e(&r.name), e(&r.device), e(&r.layers), e(&r.kind), e(&catalog::card(r, code, req, now))));
    }
    // 2026-12-03 (user decision Q5): skills the Admin installed from outside, apart from learned ones
    let external: Vec<(String, String, String, Value)> = sqlx::query_as(
        "SELECT name, source, installed_at, findings FROM learning.external_skills WHERE removed_at IS NULL ORDER BY name").fetch_all(pool).await?;
    if !external.is_empty() {
        out.push(format!("<h2>🔌 สกิลภายนอก (Admin ติดตั้ง · ไม่ต้องสอบ/รับรอง · ไม่นับเป็นสกิลที่เรียน)</h2>{}",
            external.iter().map(|(n, src, at, f)| {
                let flags = f.as_array().map(|a| a.len()).unwrap_or(0);
                format!("<div class=card>{} <span class=mut>· {} · ติดตั้ง {}{}</span></div>", e(n), e(src), e(&head_chars(at, 10)),
                        if flags > 0 { format!(" · ⚠️ ผลสแกน {flags} รายการ") } else { String::new() })
            }).collect::<String>()));
    }
    if !deleted.is_empty() {
        out.push(format!("<h2>ลบล่าสุด</h2>{}", deleted.iter().map(|d| format!("<div class=card>🗑 {} <span class=mut>· ลบโดย {} เมื่อ {}</span></div>",
            e(&d.name), e(d.deleted_by.as_deref().unwrap_or("-")), e(&catalog::fmt(d.deleted_at, true)))).collect::<String>()));
    }
    Ok(page(&out.concat()))
}

async fn skills_page(State(state): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    render(&state, q.get("msg").map(String::as_str).unwrap_or("")).await
}

async fn skills_action(State(state): State<AppState>, body: Bytes) -> Response {
    let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().fold(HashMap::new(), |mut m, (k, v)| {
        m.entry(k).or_insert(v);
        m
    });
    let get = |k: &str| form.get(k).cloned().unwrap_or_default();
    let Some(pool) = state.pool.clone() else { return render(&state, "❌ Database is not configured.").await };
    let now = Utc::now();
    let (op, skill, category) = (get("op"), get("skill"), get("category"));
    let user = match verify_super_admin(&get("username"), &get("password")).await {
        Ok(u) => u,
        Err(AdminCheck::Denied(reason)) => {
            tracing::warn!("Skills page: admin check failed ({reason})");
            let shown = if reason.is_empty() { "ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".to_string() } else { reason };
            return render(&state, &format!("❌ ไม่อนุญาต: {shown}")).await;
        }
        Err(AdminCheck::Unreachable) => return render(&state, "❌ ตรวจรหัสกับ Zabbix ไม่ได้ (Zabbix ไม่ตอบ)").await,
    };
    let live: Vec<SkillRow> = match sqlx::query_as(&format!("SELECT {SKILL_COLS} FROM learning.skills WHERE deleted_at IS NULL")).fetch_all(&pool).await {
        Ok(r) => r,
        Err(e) => return crate::api::ApiError::Db(e).into_response(),
    };
    let start_now = get("start_now") == "1";
    if (op == "update" || op == "delete") && !live.iter().any(|r| r.name == skill) {
        return render(&state, "❌ เลือก skill ก่อน").await;
    }
    let mut msg = match op.as_str() {
        "update" => match request_update(&pool, &[skill.clone()], &user, start_now, now).await {
            Ok(n) if n > 0 => format!("✅ {user}: สั่งอัปเดต {skill} แล้ว"),
            Ok(_) => format!("ℹ️ {skill} อยู่ในคิวอัปเดตอยู่แล้ว"),
            Err(e) => return crate::api::ApiError::Db(e).into_response(),
        },
        "update_category" => {
            let (field, value) = category.split_once('=').unwrap_or((&category, ""));
            let Some((_, label)) = CATEGORY_FIELDS.iter().find(|(f, _)| *f == field) else {
                return render(&state, "❌ เลือกหมวดก่อน").await;
            };
            let names: Vec<String> = live.iter().filter(|r| r.category(field) == value).map(|r| r.name.clone()).collect();
            match request_update(&pool, &names, &user, start_now, now).await {
                Ok(n) => format!("✅ {user}: สั่งอัปเดต {n}/{} skill ในหมวด {label}: {value}", names.len()),
                Err(e) => return crate::api::ApiError::Db(e).into_response(),
            }
        }
        "delete" => match delete_skill(&pool, &skill, &user, now).await {
            Ok(result) => format!("🗑 {user}: ลบ {skill} แล้ว (ย้ายไปถังขยะ, memory {} รายการ) กู้คืนได้จาก {}",
                                  result.get("memory_entries_removed").map(|v| v.to_string()).unwrap_or_else(|| "0".into()),
                                  noras_common::pyjson::py_str(result.get("trash"))),
            Err(e) => {
                tracing::warn!("Skill delete failed: {e}");
                return render(&state, "❌ ลบไม่สำเร็จ: HTTPError").await;
            }
        },
        "appeal_certify" | "appeal_reject" => {
            let Some((exam_id, note)) = parse_appeal_ref(&get("appeal")) else { return render(&state, "❌ เลือกโน้ตก่อน").await };
            let certify = op == "appeal_certify";
            match decide_appeal(&pool, exam_id, &note, certify, &user).await {
                Ok(true) => {
                    let text = format!("⚖️ Admin {user} ตัดสินโน้ต {note} (สอบ {}): {} · คำตัดสินเป็นที่สุด",
                                       &exam_id.to_string()[..8], if certify { "✅ รับรอง (จะเขียนเป็นสกิลในรอบสอบปฏิบัติถัดไป)" } else { "❌ ไม่รับรอง" });
                    if let Err(e) = crate::integrations::discord::DiscordNotifier::from_env().send(&text, None).await {
                        tracing::warn!("Discord notice failed: {e}");
                    }
                    text
                }
                Ok(false) => format!("ℹ️ {note} ไม่ได้รอ Admin ตัดสินแล้ว"),
                Err(e) => return crate::api::ApiError::Db(e).into_response(),
            }
        }
        "topic_allow" | "topic_drop" => {
            let topic = get("topic");
            let allow = op == "topic_allow";
            match decide_topic(&pool, &topic, allow, &user).await {
                Ok(true) => {
                    let text = format!("🧭 Admin {user} ตัดสินหัวข้อ `{}`: {}", head_chars(&topic, 120), if allow { "✅ ให้เรียน" } else { "❌ ไม่เรียน" });
                    if let Err(e) = crate::integrations::discord::DiscordNotifier::from_env().send(&text, None).await {
                        tracing::warn!("Discord notice failed: {e}");
                    }
                    text
                }
                Ok(false) => "ℹ️ หัวข้อนี้ไม่ได้รอ Admin ตัดสินแล้ว".to_string(),
                Err(e) => return crate::api::ApiError::Db(e).into_response(),
            }
        }
        "hold_release" | "hold_reject" => {
            let Some((exam_id, note)) = parse_appeal_ref(&get("hold")) else { return render(&state, "❌ เลือกโน้ตก่อน").await };
            let release = op == "hold_release";
            match crate::analysis::auditor::decide_hold(&pool, exam_id, &note, release, &user).await {
                Ok(true) => {
                    let text = format!("🛡️ Admin {user} ตัดสินโน้ตที่ผู้ตรวจการระงับ {note} (สอบ {}): {}", &exam_id.to_string()[..8],
                                       if release { "✅ ปล่อย (จะเขียนเป็น skill ในรอบสอบปฏิบัติถัดไป)" } else { "❌ ไม่รับรอง" });
                    crate::analysis::auditor::notify(&text).await;
                    text
                }
                Ok(false) => format!("ℹ️ {note} ไม่ได้รอ Admin ตัดสินแล้ว"),
                Err(e) => return crate::api::ApiError::Db(e).into_response(),
            }
        }
        "rule_activate" | "rule_revoke" => {
            let Ok(rule) = Uuid::parse_str(&get("rule")) else { return render(&state, "❌ เลือกกฎก่อน").await };
            let activate = op == "rule_activate";
            match crate::analysis::auditor::decide_rule(&pool, rule, activate, &user).await {
                Ok(true) => {
                    let text = format!("🧱 Admin {user} {} กฎ Guard {}", if activate { "เปิดใช้" } else { "ยกเลิก" }, &rule.to_string()[..8]);
                    crate::analysis::auditor::notify(&text).await;
                    text
                }
                Ok(false) => "ℹ️ กฎนี้เปลี่ยนสถานะไปแล้ว".to_string(),
                Err(e) => return crate::api::ApiError::Db(e).into_response(),
            }
        }
        _ => return render(&state, "❌ ไม่รู้จักการทำงานนี้").await,
    };
    if start_now && op != "delete" {
        msg += &format!(" — เปิดรอบชดเชย {MAKEUP_HOURS} ชม. เริ่มเรียนทันที");
    }
    tracing::info!("Skills page: {msg}");
    if let Some(n) = &state.skills_refresh {
        n.notify_one(); // re-sync the catalogue and Zabbix right after an action
    }
    render(&state, &msg).await
}

#[cfg(test)]
mod tests {
    // 2026-12-02 (user decision Q6): the Admin picks a refused note as "<exam id>/<note>"
    #[test]
    fn appeal_refs() {
        let id = "0ed1eb4f-4d9b-4090-859d-f49d10ee9549";
        assert_eq!(super::parse_appeal_ref(&format!("{id}/note-3")).map(|(e, n)| (e.to_string(), n)), Some((id.to_string(), "note-3".to_string())));
        assert!(super::parse_appeal_ref("note-3").is_none());
        assert!(super::parse_appeal_ref(&format!("{id}/note-3'; drop")).is_none());
    }

    #[test]
    fn escapes_like_python() {
        assert_eq!(super::escape("<a href='x'>\"&\"</a>"), "&lt;a href=&#x27;x&#x27;&gt;&quot;&amp;&quot;&lt;/a&gt;");
    }
}
