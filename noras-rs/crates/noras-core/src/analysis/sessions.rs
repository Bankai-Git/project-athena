//! Learning sessions that survive Internet loss (user decisions 2026-11-26). Plain code, no AI.
//!
//! A learning SESSION is the regular night window or a make-up window the administrator
//! approved. Core checks the Internet (HTTPS with certificate checks) before each topic and
//! cross-checks with Zabbix (`noras.internet.up` from the host OS): it is an outage only when
//! BOTH say down. Without the Internet learning PAUSES and resumes by itself in the same
//! session; each loss is recorded (learning_outages) and raised in Zabbix
//! (`noras.learning.internet`). A night that lost >= 15 minutes gets a make-up offer on Discord.
use crate::db::Pool;
use crate::integrations::discord::DiscordNotifier;
use crate::integrations::zabbix_api::ZabbixApiClient;
use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use noras_common::{head, pyjson};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Instant;
use uuid::Uuid;

pub const NET_CHECK_SECONDS: f64 = 120.0; // how often the Internet is checked while paused
pub const EXAM_MIN_SECONDS: f64 = 25.0 * 60.0; // the exam waits for the external AI until this much is left
pub const MAKEUP_MIN_LOST: i64 = 15; // minutes lost before the administrator is asked
pub const ZABBIX_INTERNET_KEY: &str = "noras.internet.up";
pub const ZABBIX_FRESH_SECONDS: i64 = 120;

pub fn makeup_hours() -> i64 {
    crate::config::env_i64("HERMES_MAKEUP_HOURS", 2)
}

pub fn tz_of(name: &str) -> Tz {
    name.parse().unwrap_or(chrono_tz::Asia::Bangkok)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LearningSession {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub makeup_id: Option<Uuid>,
}

impl LearningSession {
    pub fn new(start: DateTime<Utc>, end: DateTime<Utc>) -> Self {
        Self { start, end, makeup_id: None }
    }
}

/// "HH:MM-HH:MM" -> ((h, m), (h, m))
pub fn parse_window(window: &str) -> ((u32, u32), (u32, u32)) {
    let part = |p: &str| {
        let mut it = p.trim().split(':').map(|x| x.trim().parse::<u32>().unwrap_or(0));
        (it.next().unwrap_or(0), it.next().unwrap_or(0))
    };
    let (a, b) = window.split_once('-').unwrap_or((window, window));
    (part(a), part(b))
}

fn at(local: DateTime<Tz>, h: u32, m: u32) -> DateTime<Tz> {
    let tz = local.timezone();
    let naive = local.date_naive().and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default());
    tz.from_local_datetime(&naive).earliest().unwrap_or(local)
}

/// The night window that contains `now`, or None.
pub fn regular_session(now: DateTime<Utc>, window: &str, tz: &str) -> Option<LearningSession> {
    let zone = tz_of(tz);
    let ((sh, sm), (eh, em)) = parse_window(window);
    let local = now.with_timezone(&zone);
    let mut start = at(local, sh, sm);
    let mut end = at(local, eh, em);
    if end <= start {
        // a window over midnight
        if local < end {
            start -= Duration::days(1);
        } else {
            end += Duration::days(1);
        }
    }
    (start <= local && local < end).then(|| LearningSession::new(start.with_timezone(&Utc), end.with_timezone(&Utc)))
}

/// The most recent night window that has already ended (today's or yesterday's).
pub fn last_regular_session(now: DateTime<Utc>, window: &str, tz: &str) -> Option<LearningSession> {
    let zone = tz_of(tz);
    let ((sh, sm), _) = parse_window(window);
    let mut ended = Vec::new();
    for days in 0..3 {
        let day = now.with_timezone(&zone) - Duration::days(days);
        let start = at(day, sh, sm);
        if let Some(s) = regular_session((start + Duration::minutes(1)).with_timezone(&Utc), window, tz) {
            if s.end <= now {
                ended.push(s);
            }
        }
    }
    ended.into_iter().max_by_key(|s| s.end)
}

pub async fn active_makeup(pool: &Pool, now: DateTime<Utc>) -> sqlx::Result<Option<LearningSession>> {
    let row: Option<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT makeup_id, start_at, end_at FROM learning_makeup_windows WHERE start_at <= $1 AND end_at > $1 ORDER BY start_at DESC LIMIT 1")
        .bind(now).fetch_optional(pool).await?;
    Ok(row.map(|(id, s, e)| LearningSession { start: s, end: e, makeup_id: Some(id) }))
}

/// The session with the time it was paused for alerts added to its end (user decision 2026-12-03 Q4).
pub fn extend_end(mut s: LearningSession, paused_seconds: f64) -> LearningSession {
    s.end += Duration::milliseconds((paused_seconds.max(0.0) * 1000.0) as i64);
    s
}

async fn with_pauses(pool: &Pool, s: LearningSession) -> sqlx::Result<LearningSession> {
    let secs: f64 = sqlx::query_scalar("SELECT coalesce(sum(extract(epoch FROM ended_at - started_at)), 0)::float8 FROM learning_pauses \
                                        WHERE started_at >= $1 AND started_at < $2 + interval '12 hours'")
        .bind(s.start).bind(s.end).fetch_one(pool).await?;
    Ok(extend_end(s, secs))
}

pub async fn current_session(pool: &Pool, now: DateTime<Utc>, window: &str, tz: &str) -> sqlx::Result<Option<LearningSession>> {
    if let Some(s) = regular_session(now, window, tz) {
        return Ok(Some(with_pauses(pool, s).await?));
    }
    if let Some(s) = active_makeup(pool, now).await? {
        return Ok(Some(with_pauses(pool, s).await?));
    }
    // past its own end, but still inside the time given back for alerts
    let last_makeup: Option<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT makeup_id, start_at, end_at FROM learning_makeup_windows WHERE end_at <= $1 AND end_at > $1 - interval '12 hours' ORDER BY end_at DESC LIMIT 1")
        .bind(now).fetch_optional(pool).await?;
    let ended = [last_regular_session(now, window, tz),
                 last_makeup.map(|(id, s, e)| LearningSession { start: s, end: e, makeup_id: Some(id) })];
    for s in ended.into_iter().flatten() {
        let s = with_pauses(pool, s).await?;
        if s.end > now {
            return Ok(Some(s));
        }
    }
    Ok(None)
}

// ------------------------------------------------------------------------------- Internet

/// Zabbix's view from the host OS: (Some(up), detail), or (None, why) when unknown.
pub fn zabbix_internet_from(items: Result<Value, String>, now: i64) -> (Option<bool>, String) {
    let items = match items {
        Ok(v) => v.as_array().cloned().unwrap_or_default(),
        Err(kind) => return (None, format!("Zabbix unreachable ({kind})")),
    };
    let Some(item) = items.first() else { return (None, "Zabbix has no Internet item".into()) };
    let clock: i64 = pyjson::as_text(item.get("lastclock")).parse().unwrap_or(0);
    let age = now - clock;
    if age > ZABBIX_FRESH_SECONDS {
        return (None, format!("Zabbix value is {age} s old"));
    }
    let up = pyjson::as_text(item.get("lastvalue")) == "1";
    (Some(up), if up { "Zabbix(OS) up".into() } else { "Zabbix(OS) down".into() })
}

pub async fn zabbix_internet(client: &ZabbixApiClient) -> (Option<bool>, String) {
    let host = crate::config::env("ZABBIX_INTERNET_HOST", "Zabbix server");
    let items = client.call("item.get", json!({"output": ["lastvalue", "lastclock"], "host": host, "filter": {"key_": ZABBIX_INTERNET_KEY}})).await
        .map_err(|_| "ZabbixApiError".to_string());
    zabbix_internet_from(items, Utc::now().timestamp())
}

/// Internet down = Core's probe AND Zabbix (host OS) both down.
pub fn agree(local_ok: bool, detail: &str, zbx: Option<(Option<bool>, String)>) -> (bool, String) {
    let Some((zbx_ok, zbx_detail)) = zbx else { return (local_ok, detail.to_string()) };
    let detail = format!("{detail}, {zbx_detail}");
    match zbx_ok {
        None => (local_ok, detail),
        Some(z) if z == local_ok => (local_ok, detail),
        Some(_) => {
            tracing::warn!("Internet checks disagree ({detail}): a NORAS-side fault, not an Internet outage");
            (true, format!("{detail} (disagree: not an Internet outage)"))
        }
    }
}

/// HTTPS with certificate verification; an intercepting portal therefore counts as down.
pub struct NetCheck {
    web: String,
    ai: String,
    timeout: f64,
    zabbix: Option<ZabbixApiClient>,
    cache: Mutex<Option<(Instant, (bool, bool, String))>>,
}

impl NetCheck {
    pub fn new(ai_base_url: &str, zabbix: Option<ZabbixApiClient>) -> Self {
        Self { web: crate::config::env("LEARNING_WEB_PROBE", "https://www.cisco.com/"),
               ai: if ai_base_url.is_empty() { String::new() } else { format!("{}/models", ai_base_url.trim_end_matches('/')) },
               timeout: 8.0, zabbix, cache: Mutex::new(None) }
    }

    async fn probe(&self, url: &str) -> (bool, String) {
        match crate::http::client().get(url).timeout(crate::http::secs(self.timeout)).header("User-Agent", "noras-core-netcheck").send().await {
            // the TLS session worked; any answer below 500 means the site is there
            Ok(r) => (r.status().as_u16() < 500, format!("HTTP {}", r.status().as_u16())),
            Err(e) => (false, format!("{}: {}", crate::http::kind(&e), head(&e.to_string(), 120))),
        }
    }

    /// (web_ok, ai_ok, detail), cached for `max_age` seconds.
    pub async fn status(&self, max_age: f64) -> (bool, bool, String) {
        if let Some((t, r)) = self.cache.lock().unwrap().as_ref() {
            if t.elapsed().as_secs_f64() < max_age {
                return r.clone();
            }
        }
        let (local_ok, web_detail) = self.probe(&self.web).await;
        let zbx = match &self.zabbix {
            Some(z) => Some(zabbix_internet(z).await),
            None => None,
        };
        let (web_ok, web_detail) = agree(local_ok, &format!("Core {web_detail}"), zbx);
        let (ai_ok, ai_detail) = if self.ai.is_empty() { (true, "no external AI".to_string()) } else { self.probe(&self.ai).await };
        let result = (web_ok, ai_ok, format!("web {web_detail}; AI {ai_detail}"));
        *self.cache.lock().unwrap() = Some((Instant::now(), result.clone()));
        result
    }
}

// ------------------------------------------------------------------------------- outages
pub struct OutageTracker {
    pool: Pool,
    /// Zabbix host for trapper noras.learning.internet (None: do not signal)
    zabbix_host: Option<String>,
    last_sent: Mutex<Option<i64>>,
}

impl OutageTracker {
    pub fn new(pool: Pool, zabbix_host: Option<String>) -> Self {
        Self { pool, zabbix_host, last_sent: Mutex::new(None) }
    }

    async fn signal(&self, value: i64) {
        let Some(host) = &self.zabbix_host else { return };
        if *self.last_sent.lock().unwrap() == Some(value) {
            return;
        }
        match crate::integrations::zabbix_sender::send_env(host, "noras.learning.internet", &value.to_string()).await {
            Ok(_) => *self.last_sent.lock().unwrap() = Some(value),
            Err(e) => tracing::warn!("Could not tell Zabbix the learning Internet state: {e}"),
        }
    }

    pub async fn down(&self, session_start: DateTime<Utc>, now: DateTime<Utc>, detail: &str) -> sqlx::Result<()> {
        let open: Option<Uuid> = sqlx::query_scalar("SELECT outage_id FROM learning_outages WHERE session_start = $1 AND ended_at IS NULL LIMIT 1")
            .bind(session_start).fetch_optional(&self.pool).await?;
        if open.is_none() {
            sqlx::query("INSERT INTO learning_outages (outage_id, session_start, started_at, detail) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4()).bind(session_start).bind(now).bind(head(detail, 500)).execute(&self.pool).await?;
            tracing::warn!("Learning paused: no Internet ({detail})");
        }
        self.signal(0).await;
        Ok(())
    }

    pub async fn up(&self, now: DateTime<Utc>) -> sqlx::Result<()> {
        let rows: Vec<(Uuid, DateTime<Utc>)> = sqlx::query_as("UPDATE learning_outages SET ended_at = $1 WHERE ended_at IS NULL RETURNING outage_id, started_at")
            .bind(now).fetch_all(&self.pool).await?;
        for (_, started) in rows {
            tracing::info!("Learning Internet back after {}s", (now - started).num_seconds());
        }
        self.signal(1).await;
        Ok(())
    }

    pub async fn lost_minutes(&self, session: &LearningSession, now: DateTime<Utc>) -> sqlx::Result<i64> {
        let rows: Vec<(DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT started_at, ended_at FROM learning_outages WHERE session_start = $1")
            .bind(session.start).fetch_all(&self.pool).await?;
        Ok(lost(&rows, session, now))
    }
}

pub fn lost(rows: &[(DateTime<Utc>, Option<DateTime<Utc>>)], session: &LearningSession, now: DateTime<Utc>) -> i64 {
    let mut total = Duration::zero();
    for (s, e) in rows {
        let a = (*s).max(session.start);
        let b = e.unwrap_or(now).min(session.end);
        if b > a {
            total += b - a;
        }
    }
    total.num_seconds().div_euclid(60)
}

// ------------------------------------------------------------------------------- make-up
pub fn offer_text(lost: i64, session: &LearningSession, tz: &str, expires: DateTime<Utc>) -> String {
    let z = tz_of(tz);
    format!("🌐 N.O.R.A.S. การเรียนรู้ของ Hermes เสียเวลาเพราะเน็ตหลุด\n\
             รอบเรียน {}–{} เสียไป {lost} นาที (Hermes หยุดรอ ไม่ได้เรียนหัวข้อใหม่ในช่วงนั้น)\n\
             ต้องการเปิดรอบเรียนชดเชย {} ชั่วโมง เริ่มทันทีที่กดหรือไม่?\n\
             ถ้าไม่ตอบภายใน {} น. จะไม่ชดเชย และหัวข้อที่ค้างจะเรียนในคืนถัดไป",
            session.start.with_timezone(&z).format("%d/%m %H:%M"), session.end.with_timezone(&z).format("%H:%M"),
            makeup_hours(), expires.with_timezone(&z).format("%H:%M"))
}

/// Create the offer for the last ended night if it lost enough time (once per night).
pub async fn plan_offer(pool: &Pool, tracker: &OutageTracker, now: DateTime<Utc>, window: &str, tz: &str) -> sqlx::Result<Option<Uuid>> {
    let Some(session) = last_regular_session(now, window, tz) else { return Ok(None) };
    let lost = tracker.lost_minutes(&session, now).await?;
    if lost < MAKEUP_MIN_LOST {
        return Ok(None);
    }
    let z = tz_of(tz);
    let day = session.end.with_timezone(&z).date_naive();
    let expires = z.from_local_datetime(&day.and_hms_opt(22, 0, 0).unwrap()).earliest().map(|d| d.with_timezone(&Utc)).unwrap_or(now);
    if now >= expires {
        return Ok(None);
    }
    let mut tx = pool.begin().await?;
    let exists: Option<Uuid> = sqlx::query_scalar("SELECT offer_id FROM learning_makeup_offers WHERE session_start = $1").bind(session.start).fetch_optional(&mut *tx).await?;
    if exists.is_some() {
        return Ok(None);
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO learning_makeup_offers (offer_id, session_start, lost_minutes, expires_at) VALUES ($1,$2,$3,$4)")
        .bind(id).bind(session.start).bind(lost as i32).bind(expires).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Some(id))
}

/// Post unsent offers (needs Discord) and expire the unanswered ones.
pub async fn send_due_offers(pool: &Pool, notifier: &DiscordNotifier, now: DateTime<Utc>, tz: &str) -> sqlx::Result<usize> {
    let mut sent = 0;
    let rows: Vec<(Uuid, DateTime<Utc>, i32, Option<DateTime<Utc>>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT offer_id, session_start, lost_minutes, offered_at, expires_at FROM learning_makeup_offers WHERE decision IS NULL")
        .fetch_all(pool).await?;
    for (id, start, lost, offered, expires) in rows {
        if now >= expires {
            sqlx::query("UPDATE learning_makeup_offers SET decision = 'expired', decided_at = $2 WHERE offer_id = $1").bind(id).bind(now).execute(pool).await?;
            continue;
        }
        if offered.is_some() {
            continue;
        }
        let session = LearningSession::new(start, start + Duration::hours(4));
        let h = makeup_hours();
        let buttons = json!([{"type": 1, "components": [
            {"type": 2, "style": 3, "label": format!("✅ ชดเชย {h} ชั่วโมง (เริ่มทันที)"), "custom_id": format!("noras_makeup:{id}:{h}")},
            {"type": 2, "style": 4, "label": "❌ ไม่ชดเชย", "custom_id": format!("noras_makeup:{id}:0")}]}]);
        if let Err(e) = notifier.send_components(&offer_text(lost as i64, &session, tz, expires), buttons).await {
            tracing::warn!("Make-up offer not sent yet: {e}");
            continue;
        }
        sqlx::query("UPDATE learning_makeup_offers SET offered_at = $2 WHERE offer_id = $1").bind(id).bind(now).execute(pool).await?;
        sent += 1;
    }
    Ok(sent)
}

/// The administrator's click (discord-bot). Returns the Thai answer to show.
pub async fn decide_offer(pool: &Pool, offer_id: &str, hours: i64, who: &str, now: Option<DateTime<Utc>>, tz: &str) -> sqlx::Result<String> {
    let now = now.unwrap_or_else(Utc::now);
    let z = tz_of(tz);
    let Ok(id) = Uuid::parse_str(offer_id) else { return Ok("ไม่พบข้อเสนอนี้".into()) };
    let mut tx = pool.begin().await?;
    let row: Option<(Option<String>, Option<String>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT decision, decided_by, expires_at, session_start FROM learning_makeup_offers WHERE offer_id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut *tx).await?;
    let Some((decision, decided_by, expires, session_start)) = row else { return Ok("ไม่พบข้อเสนอนี้".into()) };
    if let Some(d) = decision {
        return Ok(format!("ข้อเสนอนี้ตัดสินแล้ว ({d} โดย {})", decided_by.filter(|x| !x.is_empty()).unwrap_or_else(|| "-".into())));
    }
    if now >= expires {
        sqlx::query("UPDATE learning_makeup_offers SET decision = 'expired', decided_at = $2 WHERE offer_id = $1").bind(id).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok("ข้อเสนอนี้หมดเวลาแล้ว หัวข้อที่ค้างจะเรียนในคืนถัดไป".into());
    }
    let who64 = head(who, 64);
    if hours <= 0 {
        sqlx::query("UPDATE learning_makeup_offers SET decision = 'declined', decided_by = $2, decided_at = $3 WHERE offer_id = $1")
            .bind(id).bind(&who64).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(format!("❌ {who} เลือกไม่ชดเชย หัวข้อที่ค้างจะเรียนในคืนถัดไป"));
    }
    let end = now + Duration::hours(hours.min(4));
    sqlx::query("UPDATE learning_makeup_offers SET decision = 'approved', decided_by = $2, decided_at = $3 WHERE offer_id = $1")
        .bind(id).bind(&who64).bind(now).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO learning_makeup_windows (makeup_id, for_session, start_at, end_at, approved_by) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4()).bind(session_start).bind(now).bind(end).bind(&who64).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(format!("✅ {who} อนุมัติรอบเรียนชดเชย {}–{} น. Hermes จะเริ่มเรียนภายใน 1 นาที (สอบช่วงท้ายรอบ) และรายงานผลใน Discord",
               now.with_timezone(&z).format("%H:%M"), end.with_timezone(&z).format("%H:%M")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bkk(h: u32, m: u32, day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, h, m, 0).unwrap() - Duration::hours(7)
    }
    #[test]
    fn regular_window() {
        let s = regular_session(bkk(2, 0, 27), "01:00-05:00", "Asia/Bangkok").unwrap();
        assert_eq!((s.start, s.end), (bkk(1, 0, 27), bkk(5, 0, 27)));
        assert!(regular_session(bkk(6, 0, 27), "01:00-05:00", "Asia/Bangkok").is_none());
        assert!(regular_session(bkk(0, 59, 27), "01:00-05:00", "Asia/Bangkok").is_none());
        let s = regular_session(bkk(23, 30, 27), "22:00-02:00", "Asia/Bangkok").unwrap();
        assert_eq!((s.start, s.end), (bkk(22, 0, 27), bkk(2, 0, 28)));
    }
    #[test]
    fn last_ended_session() {
        assert_eq!(last_regular_session(bkk(9, 0, 27), "01:00-05:00", "Asia/Bangkok").unwrap().end, bkk(5, 0, 27));
        // at 03:00 tonight's window is still open: the last ended one is yesterday's
        assert_eq!(last_regular_session(bkk(3, 0, 27), "01:00-05:00", "Asia/Bangkok").unwrap().end, bkk(5, 0, 26));
    }
    #[test]
    fn offer() {
        let t = offer_text(95, &LearningSession::new(bkk(1, 0, 27), bkk(5, 0, 27)), "Asia/Bangkok", bkk(22, 0, 27));
        for must in ["95 นาที", "01:00–05:00", "22:00", "ชดเชย 2 ชั่วโมง"] {
            assert!(t.contains(must), "{must}");
        }
    }
    #[test]
    fn down_only_when_core_and_zabbix_agree() {
        let z = |v: Option<bool>| Some((v, "z".to_string()));
        assert!(!agree(false, "c", z(Some(false))).0);
        assert!(agree(true, "c", z(Some(true))).0);
        assert!(agree(false, "c", z(Some(true))).0); // NORAS-side fault
        assert!(agree(true, "c", z(Some(false))).0);
        assert!(!agree(false, "c", z(None)).0); // Core decides alone
    }
    #[test]
    fn zabbix_reader() {
        let items = || Ok(json!([{"lastvalue": "0", "lastclock": "1000"}]));
        assert_eq!(zabbix_internet_from(items(), 1030).0, Some(false));
        assert_eq!(zabbix_internet_from(items(), 2000).0, None); // stale
        assert_eq!(zabbix_internet_from(Ok(json!([])), 1).0, None);
    }
    #[test]
    fn lost_minutes_inside_the_session() {
        let s = LearningSession::new(bkk(1, 0, 27), bkk(5, 0, 27));
        let rows = vec![(bkk(0, 30, 27), Some(bkk(1, 20, 27))), (bkk(4, 50, 27), None)];
        assert_eq!(lost(&rows, &s, bkk(6, 0, 27)), 30);
    }

    #[test]
    fn a_paused_session_ends_later_by_the_time_lost() {
        let start = Utc.with_ymd_and_hms(2026, 12, 2, 17, 0, 0).unwrap();
        let s = extend_end(LearningSession::new(start, start + Duration::hours(5)), 1500.0);
        assert_eq!(s.end, start + Duration::hours(5) + Duration::minutes(25));
        assert_eq!(extend_end(LearningSession::new(start, start), -5.0).end, start);
    }
}
