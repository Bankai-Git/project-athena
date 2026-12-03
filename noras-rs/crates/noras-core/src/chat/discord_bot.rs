//! N.O.R.A.S. AI chat bot on Discord (user decision 2026-11-25). Its own container (service
//! `discord-bot`), one outbound WebSocket to the Discord gateway, nothing listens inbound.
//!
//! A conversation about an alert starts with the "💬 คุยกับ AI" button (custom_id
//! "noras_chat:<eventid>"), by forwarding an alert into the chat channel, or by writing
//! "#<eventid>" there. Each opens a thread that starts with the alert and a first AI summary.
//! Slash commands (/help /clear /ask /alert /problems /status) work only in the chat channel and
//! its threads; the notification channel (DISCORD_CHANNEL_ID) is for alerts only.
use crate::chat::engine::ChatEngine;
use crate::integrations::discord::{build_messages, escape_markdown, COLOR};
use noras_common::{head, pyjson};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use serenity::all::*;
use std::sync::RwLock;

static EVENT_REF: Lazy<Regex> = Lazy::new(|| Regex::new(r"#(\d{1,20})\b").unwrap());
static EVENT_IN_LINK: Lazy<Regex> = Lazy::new(|| Regex::new(r"eventid=(\d{1,20})").unwrap());
static EVENT_CODE: Lazy<Regex> = Lazy::new(|| Regex::new(r"รหัส(?:ปัญหา|แจ้งเตือน):\s*(\d{1,20})").unwrap());
pub const FIRST_QUESTION: &str = "สรุปปัญหานี้ให้หน่อย: เกิดอะไรขึ้น สาเหตุที่เป็นไปได้ และควรตรวจหรือแก้อะไรก่อน";
pub const HELP: &str = "**N.O.R.A.S. AI: คำสั่งที่ใช้ได้**\n\
`/ask คำถาม`: ถาม AI (ใน thread ของ alert จะตอบตามบริบทของ alert นั้น)\n\
`/alert รหัสปัญหา`: เปิด thread คุยเรื่องปัญหานั้น (เหมือนกดปุ่ม 💬 คุยกับ AI)\n\
`/problems`: ปัญหาที่ยังค้างอยู่ตอนนี้\n\
`/status`: สถานะระบบ (alert, การวิเคราะห์, Hermes, AI ภายนอก)\n\
`/clear`: ล้างประวัติการคุยของ thread/ห้องนี้ ลบข้อความใน Discord และ AI จะลืมสิ่งที่คุยไว้\n\
`/help`: แสดงคำสั่งทั้งหมด\n\
นอกจากนี้: กดปุ่ม **💬 คุยกับ AI** ที่ alert, Forward alert มาที่ห้องนี้ หรือพิมพ์ `#รหัสปัญหา`";
const EXTERNAL_DOWN: &str = "⚠️ ตอนนี้ AI ภายนอกยังตอบไม่ได้ ลองใหม่อีกครั้งในอีกสักครู่";

/// An alert's Zabbix event id from message texts (content, embeds, forwarded snapshots).
pub fn event_id_from_texts(texts: &[String]) -> Option<String> {
    let blob = texts.join("\n");
    for re in [&*EVENT_IN_LINK, &*EVENT_CODE, &*EVENT_REF] {
        if let Some(c) = re.captures(&blob) {
            return Some(c[1].to_string());
        }
    }
    None
}

/// Texts of a raw Discord message JSON, including forwarded message snapshots.
pub fn raw_texts(msg: &Value) -> Vec<String> {
    let mut out = vec![pyjson::text_or_empty(msg, "content")];
    let embeds = |m: &Value, out: &mut Vec<String>| {
        for e in m.get("embeds").and_then(Value::as_array).into_iter().flatten() {
            out.push(pyjson::text_or_empty(e, "title"));
            out.push(pyjson::text_or_empty(e, "description"));
        }
    };
    for snap in msg.get("message_snapshots").and_then(Value::as_array).into_iter().flatten() {
        let m = snap.get("message").unwrap_or(snap);
        out.push(pyjson::text_or_empty(m, "content"));
        embeds(m, &mut out);
    }
    embeds(msg, &mut out);
    out
}

/// 2026-12-02: the university FortiGate shows eno52's login page only while the host's Wi-Fi is off.
pub const UPLINK_CONFIRM: &str = "เปิด eno52 ให้ login หน้ามหาวิทยาลัย?\n\
• eno52 เปิดทันที แล้ว **Wi-Fi จะปิดใน 60 วินาที** (FortiGate ไม่ยอมให้ login ขณะ Wi-Fi ต่ออยู่)\n\
• ระหว่างนั้น Discord, Typhoon และ Tailscale จะหลุดจนกว่าจะ login เสร็จ: ใช้ RDP ไปที่ 172.18.144.59 (LAN) หรือหน้าเครื่อง\n\
• เปิด https://example.com ใน browser บนเครื่อง NORAS แล้ว FortiGate จะพาไปหน้า login\n\
• login เสร็จ Wi-Fi กลับมาเอง; ถ้าไม่ login ภายใน 10 นาที Wi-Fi กลับมาและ eno52 ปิดอีกครั้ง";

/// 2026-12-02 (user rules): the alert's "🔓 เปิด eno52 เพื่อ login" button works once per alert (an
/// accepted request disables it); asking again is done only from the "💬 คุยกับ AI" thread of the
/// uplink alert (button below, unlimited), and noras-uplink keeps 10 minutes between accepted requests.
pub const UPLINK_USED_MARK: &str = "[N.O.R.A.S.] ปุ่มเปิด eno52 ของ alert นี้ถูกใช้แล้ว";
pub const UPLINK_USED_TEXT: &str = "ปุ่มนี้ใช้ไปแล้ว (กดได้ครั้งเดียว): ขอเปิด eno52 อีกครั้งได้ที่ปุ่ม 💬 คุยกับ AI แล้วกด 🔓 ในห้องคุย (เว้นคำขอ 10 นาที)";
pub const UPLINK_RETRY_TEXT: &str = "🔓 **ขอเปิด eno52 เพื่อ login อีกครั้ง** (เฉพาะผู้ดูแล, ขอได้ไม่จำกัดครั้ง แต่ต้องเว้นอย่างน้อย 10 นาทีระหว่างคำขอ)";
static UPLINK_BUSY: Lazy<std::sync::Mutex<std::collections::HashSet<String>>> = Lazy::new(Default::default);

/// A tag of a Core alert payload ("tags": [{"tag", "value"}]).
pub fn payload_has_tag(payload: &Value, tag: &str, value: &str) -> bool {
    payload.get("tags").and_then(Value::as_array).map_or(false, |t| t.iter().any(|x|
        x.get("tag").and_then(Value::as_str) == Some(tag) && x.get("value").and_then(Value::as_str) == Some(value)))
}

/// noras-uplink accepted the request (it answers "OK: ..."; refusals and "already open" do not count).
pub fn uplink_accepted(result: &Result<String, String>) -> bool {
    matches!(result, Ok(out) if out.starts_with("OK"))
}

/// Administrator = Discord "Administrator" or "Manage Server" in this server.
pub fn is_admin(perms: Option<Permissions>) -> bool {
    perms.map(|p| p.administrator() || p.manage_guild()).unwrap_or(false)
}

/// `/problems` title: only real problems count (Information is แจ้งเตือนข้อมูล, user 2026-12-01).
pub fn problems_title(problems: usize) -> String {
    if problems == 0 { "✅ ตอนนี้ไม่มีปัญหาค้างอยู่".into() } else { format!("⏳ ปัญหาที่ยังค้างอยู่ ({problems})") }
}

/// `/problems` body: the problems, then the open แจ้งเตือนข้อมูล in their own section.
pub fn problems_text(problems: &[Value], infos: &[Value]) -> String {
    let line = |r: &Value| {
        let sev = r.get("severity").and_then(Value::as_i64).unwrap_or(0).clamp(0, 5);
        format!("{} `#{}` {}: {}", noras_common::severity::emoji(sev), pyjson::as_text(r.get("eventid")), escape_markdown(&pyjson::as_text(r.get("technical_name"))),
                head(&escape_markdown(&pyjson::as_text(r.get("name"))), 90))
    };
    let mut parts: Vec<String> = Vec::new();
    if !problems.is_empty() {
        parts.push(problems.iter().map(line).collect::<Vec<_>>().join("\n"));
    }
    if !infos.is_empty() {
        parts.push(format!("**แจ้งเตือนข้อมูล ({})**\n{}", infos.len(), infos.iter().map(line).collect::<Vec<_>>().join("\n")));
    }
    parts.push("ใช้ `/alert รหัส` เพื่อคุยกับ AI เรื่องนั้น".into());
    parts.join("\n\n")
}

fn deletable(m: &Message) -> bool {
    let kind_ok = matches!(m.kind, MessageType::Regular | MessageType::InlineReply | MessageType::ChatInputCommand
        | MessageType::ContextMenuCommand | MessageType::ThreadCreated);
    let has_thread = m.flags.map(|f| f.contains(MessageFlags::HAS_THREAD)).unwrap_or(false);
    kind_ok && !m.pinned && !has_thread
}

fn embeds_of(payload: &Value) -> Vec<CreateEmbed> {
    payload["embeds"].as_array().into_iter().flatten().map(|e| {
        let mut b = CreateEmbed::new().description(pyjson::text_or_empty(e, "description")).colour(e["color"].as_u64().unwrap_or(COLOR as u64) as u32);
        let title = pyjson::text_or_empty(e, "title");
        if !title.is_empty() {
            b = b.title(title);
        }
        if let Ok(t) = Timestamp::parse(&pyjson::text_or_empty(e, "timestamp")) {
            b = b.timestamp(t);
        }
        b
    }).collect()
}

pub struct Bot {
    pub chat: ChatEngine,
    chat_channel: RwLock<Option<ChannelId>>,
}

impl Bot {
    pub fn new(chat: ChatEngine) -> Self {
        Self { chat, chat_channel: RwLock::new(None) }
    }

    fn chat_id(&self) -> Option<ChannelId> {
        *self.chat_channel.read().unwrap()
    }

    fn mention(&self) -> String {
        self.chat_id().map(|c| format!("<#{c}>")).unwrap_or_else(|| "#noras-chat".into())
    }

    /// (channel id, parent id when it is a thread)
    async fn where_is(&self, ctx: &Context, channel: ChannelId) -> (ChannelId, Option<ChannelId>) {
        match channel.to_channel(ctx).await {
            Ok(Channel::Guild(gc)) if gc.thread_metadata.is_some() => (channel, gc.parent_id),
            _ => (channel, None),
        }
    }

    fn in_chat(&self, place: (ChannelId, Option<ChannelId>)) -> bool {
        self.chat_id().map(|c| place.0 == c || place.1 == Some(c)).unwrap_or(false)
    }

    fn in_notification(place: (ChannelId, Option<ChannelId>)) -> bool {
        let notify = crate::config::env_trim("DISCORD_CHANNEL_ID");
        !notify.is_empty() && (place.0.to_string() == notify || place.1.map(|p| p.to_string()) == Some(notify))
    }

    async fn send(&self, ctx: &Context, target: ChannelId, text: &str) {
        for payload in build_messages(text, None, COLOR, None) {
            let m = CreateMessage::new().embeds(embeds_of(&payload)).allowed_mentions(CreateAllowedMentions::new());
            if let Err(e) = target.send_message(&ctx.http, m).await {
                tracing::warn!("chat: Discord send failed: {e}");
            }
        }
    }

    async fn reply(&self, ctx: &Context, target: ChannelId, author: &str, question: &str) {
        let answer = match self.chat.answer(&target.to_string(), author, question).await {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!("chat: external AI failed: {e}");
                EXTERNAL_DOWN.to_string()
            }
        };
        self.send(ctx, target, &format!("🤖 N.O.R.A.S. AI\n{answer}")).await;
    }

    pub async fn open_alert_thread(&self, ctx: &Context, event_id: &str, author: &str) -> Option<ChannelId> {
        let chat = self.chat_id()?;
        let payload = self.chat.alert(event_id).await?;
        let (title, body) = self.chat.alert_card(&payload);
        let starter = chat.send_message(&ctx.http, CreateMessage::new().embed(CreateEmbed::new()
            .title(head(&escape_markdown(&title), 256)).description(escape_markdown(&body)).colour(COLOR as u32))
            .allowed_mentions(CreateAllowedMentions::new())).await.ok()?;
        let name = head(&format!("#{event_id} {}", payload.get("name").map(|v| pyjson::as_text(Some(v))).unwrap_or_else(|| "alert".into())), 95);
        let thread = chat.create_thread_from_message(&ctx.http, starter.id, CreateThread::new(name).auto_archive_duration(AutoArchiveDuration::OneDay)).await.ok()?;
        self.chat.open_thread(&thread.id.to_string(), Some(event_id), author).await;
        let typing = thread.id.start_typing(&ctx.http);
        self.reply(ctx, thread.id, author, FIRST_QUESTION).await;
        drop(typing);
        if payload_has_tag(&payload, "noras_uplink", "login") {
            let m = CreateMessage::new().content(UPLINK_RETRY_TEXT).components(vec![CreateActionRow::Buttons(vec![
                CreateButton::new(format!("noras_uplink_retry:{event_id}")).label("🔓 ขอเปิด eno52 อีกครั้ง").style(ButtonStyle::Success)])]);
            if let Err(e) = thread.id.send_message(&ctx.http, m).await {
                tracing::warn!("uplink: retry button in thread {} failed: {e}", thread.id);
            }
        }
        Some(thread.id)
    }

    async fn purge(&self, ctx: &Context, channel: ChannelId, by: &str) -> Result<usize, String> {
        let mut removed = 0;
        let mut before: Option<MessageId> = None;
        let recent = Timestamp::from_unix_timestamp(Timestamp::now().unix_timestamp() - 13 * 86400).unwrap_or_else(|_| Timestamp::now());
        loop {
            let mut q = GetMessages::new().limit(100);
            if let Some(b) = before {
                q = q.before(b);
            }
            let batch = channel.messages(&ctx.http, q).await.map_err(|e| e.to_string())?;
            if batch.is_empty() {
                break;
            }
            before = batch.last().map(|m| m.id);
            let (young, old): (Vec<&Message>, Vec<&Message>) = batch.iter().filter(|m| deletable(m)).partition(|m| m.timestamp > recent);
            for chunk in young.chunks(100) {
                let ids: Vec<MessageId> = chunk.iter().map(|m| m.id).collect();
                let r = if ids.len() == 1 { channel.delete_message(&ctx.http, ids[0]).await } else { channel.delete_messages(&ctx.http, &ids).await };
                r.map_err(|e| e.to_string())?;
                removed += ids.len();
            }
            for m in old {
                channel.delete_message(&ctx.http, m.id).await.map_err(|e| e.to_string())?;
                removed += 1;
            }
            if batch.len() < 100 {
                break;
            }
        }
        tracing::info!("/clear by {by}: {removed} message(s) deleted");
        Ok(removed)
    }

    async fn ephemeral(ctx: &Context, cmd: &CommandInteraction, text: &str) {
        let _ = cmd.create_response(&ctx.http, CreateInteractionResponse::Message(CreateInteractionResponseMessage::new().content(text).ephemeral(true))).await;
    }

    async fn command(&self, ctx: &Context, cmd: CommandInteraction) {
        let place = self.where_is(ctx, cmd.channel_id).await;
        if !self.in_chat(place) || Self::in_notification(place) {
            let text = if Self::in_notification(place) {
                format!("🚫 ห้องนี้ใช้สำหรับแจ้งเตือนเท่านั้น ไม่รับคำสั่งใด ๆ ใช้คำสั่งได้ที่ {}", self.mention())
            } else {
                format!("ใช้คำสั่งนี้ได้ในห้อง {} และ thread ของห้องนั้น", self.mention())
            };
            Self::ephemeral(ctx, &cmd, &text).await;
            return;
        }
        let user = cmd.user.tag();
        let opt = |name: &str| cmd.data.options.iter().find(|o| o.name == name).and_then(|o| o.value.as_str()).unwrap_or("").to_string();
        match cmd.data.name.as_str() {
            "help" => Self::ephemeral(ctx, &cmd, HELP).await,
            "clear" => {
                let _ = cmd.defer_ephemeral(&ctx.http).await;
                let n = self.chat.clear(&cmd.channel_id.to_string(), &user).await.unwrap_or(0);
                let line = match self.purge(ctx, cmd.channel_id, &user).await {
                    Ok(removed) => format!("ลบข้อความในห้องนี้แล้ว {removed} ข้อความ"),
                    Err(e) if e.contains("403") || e.to_lowercase().contains("missing permissions") => {
                        tracing::warn!("/clear: missing Manage Messages in {}", cmd.channel_id);
                        "⚠️ ลบข้อความใน Discord ไม่ได้: บอทยังไม่มีสิทธิ์ Manage Messages ในห้องนี้".into()
                    }
                    Err(e) => {
                        tracing::warn!("/clear: delete failed in {}: {e}", cmd.channel_id);
                        "⚠️ ลบข้อความใน Discord ได้ไม่ครบ ลองสั่ง /clear อีกครั้ง".into()
                    }
                };
                let _ = cmd.create_followup(&ctx.http, CreateInteractionResponseFollowup::new().ephemeral(true).content(format!(
                    "🧹 ล้างประวัติการคุยแล้ว (AI จะไม่นำ {n} ข้อความก่อนหน้ามาใช้อีก)\n{line}\nบริบทของ alert ยังอยู่ และบันทึกเดิมยังเก็บไว้ใน N.O.R.A.S. เพื่อการตรวจสอบย้อนหลัง"))).await;
            }
            "ask" => {
                let question = opt("question");
                let _ = cmd.defer(&ctx.http).await;
                let answer = self.chat.answer(&cmd.channel_id.to_string(), &user, &question).await.unwrap_or_else(|_| EXTERNAL_DOWN.to_string());
                let text = format!("🤖 {}\n{answer}", head(&escape_markdown(&question), 200));
                for (i, payload) in build_messages(&text, None, COLOR, None).iter().enumerate() {
                    if i == 0 {
                        let _ = cmd.create_followup(&ctx.http, CreateInteractionResponseFollowup::new().embeds(embeds_of(payload))).await;
                    } else {
                        let _ = cmd.channel_id.send_message(&ctx.http, CreateMessage::new().embeds(embeds_of(payload)).allowed_mentions(CreateAllowedMentions::new())).await;
                    }
                }
            }
            "alert" => {
                let event_id = opt("event_id").trim().trim_start_matches('#').to_string();
                if event_id.is_empty() || !event_id.chars().all(|c| c.is_ascii_digit()) {
                    Self::ephemeral(ctx, &cmd, "รหัสปัญหาต้องเป็นตัวเลข เช่น 1252").await;
                    return;
                }
                let _ = cmd.defer_ephemeral(&ctx.http).await;
                let text = match self.open_alert_thread(ctx, &event_id, &user).await {
                    Some(t) => format!("เปิดห้องคุยเรื่องปัญหา #{event_id} แล้ว → <#{t}>"),
                    None => format!("ไม่พบปัญหา #{event_id} ใน N.O.R.A.S. Core"),
                };
                let _ = cmd.create_followup(&ctx.http, CreateInteractionResponseFollowup::new().ephemeral(true).content(text)).await;
            }
            "problems" => {
                let (problems, infos) = self.chat.open_problems(15).await;
                if problems.is_empty() && infos.is_empty() {
                    let _ = cmd.create_response(&ctx.http, CreateInteractionResponse::Message(CreateInteractionResponseMessage::new().content("✅ ตอนนี้ไม่มีปัญหาค้างอยู่"))).await;
                    return;
                }
                let embed = CreateEmbed::new().title(problems_title(problems.len()))
                    .description(problems_text(&problems, &infos)).colour(if problems.is_empty() { 0x43A047 } else { 0xFB8C00 });
                let _ = cmd.create_response(&ctx.http, CreateInteractionResponse::Message(CreateInteractionResponseMessage::new().embed(embed))).await;
            }
            "status" => {
                let _ = cmd.defer(&ctx.http).await;
                let st = self.chat.status().await;
                let mut probs: Vec<(usize, String)> = st["problems"].as_object().into_iter().flatten()
                    .map(|(k, v)| (k.parse::<usize>().unwrap_or(0).min(5), pyjson::as_text(Some(v)))).collect();
                probs.sort_by(|a, b| b.cmp(a));
                // Information is not a problem (user decision 2026-12-01): its own line
                let (infos, probs): (Vec<_>, Vec<_>) = probs.into_iter().partition(|(s, _)| noras_common::severity::is_info(*s as i64));
                let mut prob_line = if probs.is_empty() { "✅ ไม่มี".to_string() } else {
                    probs.iter().map(|(s, n)| format!("{} {} {n}", noras_common::severity::emoji(*s as i64), noras_common::severity::label(*s as i64))).collect::<Vec<_>>().join(", ") };
                if let Some((_, n)) = infos.first() {
                    prob_line.push_str(&format!("\nแจ้งเตือนข้อมูล: {} {n}", noras_common::severity::emoji(noras_common::severity::INFO)));
                }
                let a = st["analyses"].clone();
                let num = |k: &str| a.get(k).map(|v| pyjson::as_text(Some(v))).unwrap_or_else(|| "0".into());
                let hermes = match st["hermes"].as_str().and_then(|v| v.parse::<f64>().ok()).or_else(|| st["hermes"].as_f64()).map(|f| f as i64) {
                    Some(2) => "✅ ปกติ", Some(1) => "⚠️ มีปัญหา", Some(0) => "❌ ติดต่อไม่ได้", _ => "❔ ไม่ทราบ" };
                let text = format!("ปัญหาค้าง: {prob_line}\nAI วิเคราะห์ 24 ชม.: สำเร็จ {} · รอคิว {} · ล้มเหลว {}\nHermes: {hermes}\nAI ภายนอก (Typhoon): {}",
                    num("done"), num("queued"), num("failed"), if st["external"] == true { "✅ ตอบได้" } else { "❌ ติดต่อไม่ได้" });
                let _ = cmd.create_followup(&ctx.http, CreateInteractionResponseFollowup::new().embed(CreateEmbed::new().title("💚 สถานะ N.O.R.A.S.").description(text).colour(0x43A047))).await;
            }
            _ => {}
        }
    }

    async fn component(&self, ctx: &Context, comp: ComponentInteraction) {
        let custom_id = comp.data.custom_id.clone();
        let user = comp.user.tag();
        if let Some(rest) = custom_id.strip_prefix("noras_makeup:") {
            // "Make up the lost learning?": the administrator decides.
            let mut parts = rest.splitn(2, ':');
            let (offer, hours) = (parts.next().unwrap_or(""), parts.next().and_then(|h| h.parse().ok()).unwrap_or(0));
            let answer = crate::analysis::sessions::decide_offer(&self.chat.pool, offer, hours, &user, None, &crate::config::tz_name()).await
                .unwrap_or_else(|e| format!("⚠️ บันทึกไม่ได้ ({e})"));
            let _ = comp.create_response(&ctx.http, CreateInteractionResponse::Message(CreateInteractionResponseMessage::new().content(answer))).await;
            return;
        }
        if custom_id.starts_with("noras_uplink") {
            self.uplink_button(ctx, &comp, &custom_id, &user).await;
            return;
        }
        let Some(event_id) = custom_id.strip_prefix("noras_chat:") else { return };
        let _ = comp.defer_ephemeral(&ctx.http).await;
        let text = match self.open_alert_thread(ctx, event_id, &user).await {
            Some(t) => format!("เปิดห้องคุยเรื่องปัญหา #{event_id} แล้ว → <#{t}>"),
            None => "ไม่พบข้อมูล alert นี้ใน N.O.R.A.S. Core หรือยังไม่ได้ตั้งห้อง noras-chat".into(),
        };
        let _ = comp.create_followup(&ctx.http, CreateInteractionResponseFollowup::new().ephemeral(true).content(text)).await;
    }

    /// 2026-12-01 "🔓 เปิด eno52 เพื่อ login" (alert of the uplink portal trigger): administrators
    /// only, asked to confirm, then the host agent runs `noras-uplink login-mode` (the same key as
    /// the Zabbix map script). The press is written on the Zabbix event.
    async fn uplink_button(&self, ctx: &Context, comp: &ComponentInteraction, custom_id: &str, user: &str) {
        let say = |text: String| CreateInteractionResponse::Message(CreateInteractionResponseMessage::new().ephemeral(true).content(text));
        if !is_admin(comp.member.as_ref().and_then(|m| m.permissions)) {
            let _ = comp.create_response(&ctx.http, say("เฉพาะผู้ดูแล (Administrator / Manage Server) เท่านั้นที่เปิด eno52 ได้".into())).await;
            return;
        }
        if custom_id == "noras_uplink_no" {
            let _ = comp.create_response(&ctx.http, CreateInteractionResponse::UpdateMessage(
                CreateInteractionResponseMessage::new().content("ยกเลิกแล้ว eno52 ยังปิดอยู่").components(vec![]))).await;
            return;
        }
        // first press: "noras_uplink:<event>" on the alert; retry: "noras_uplink_retry:<event>" in the
        // chat thread. The confirm button carries the alert message ID (or "chat") for the OK step.
        let (event_id, origin) = if let Some(e) = custom_id.strip_prefix("noras_uplink_retry:") {
            (e.to_string(), "chat".to_string())
        } else if let Some(e) = custom_id.strip_prefix("noras_uplink:") {
            (e.to_string(), comp.message.id.to_string())
        } else {
            let Some(rest) = custom_id.strip_prefix("noras_uplink_ok:") else { return };
            let (e, o) = rest.split_once(':').unwrap_or((rest, "chat"));
            return self.uplink_run(ctx, comp, e, o, user).await;
        };
        if origin != "chat" && uplink_button_used(&event_id).await {
            let _ = comp.create_response(&ctx.http, say(UPLINK_USED_TEXT.into())).await;
            return;
        }
        let confirm = CreateInteractionResponseMessage::new().ephemeral(true).content(UPLINK_CONFIRM).components(vec![CreateActionRow::Buttons(vec![
            CreateButton::new(format!("noras_uplink_ok:{event_id}:{origin}")).label("✅ ยืนยัน เปิด eno52").style(ButtonStyle::Success),
            CreateButton::new("noras_uplink_no").label("ยกเลิก").style(ButtonStyle::Secondary)])]);
        let _ = comp.create_response(&ctx.http, CreateInteractionResponse::Message(confirm)).await;
    }

    /// The confirmed request: the alert button once per alert, the thread button any number of
    /// times (noras-uplink refuses requests closer than 10 minutes on every path).
    async fn uplink_run(&self, ctx: &Context, comp: &ComponentInteraction, event_id: &str, origin: &str, user: &str) {
        let numeric = !event_id.is_empty() && event_id.chars().all(|c| c.is_ascii_digit());
        let first = origin != "chat";
        if !UPLINK_BUSY.lock().map(|mut b| b.insert(event_id.to_string())).unwrap_or(false) {
            let _ = comp.create_response(&ctx.http, CreateInteractionResponse::UpdateMessage(
                CreateInteractionResponseMessage::new().content("⏳ มีคำขอของ alert นี้กำลังทำงานอยู่").components(vec![]))).await;
            return;
        }
        let used = first && uplink_button_used(event_id).await;
        let _ = comp.create_response(&ctx.http, CreateInteractionResponse::UpdateMessage(CreateInteractionResponseMessage::new()
            .content(if used { UPLINK_USED_TEXT } else { "⏳ กำลังสั่งเปิด eno52 …" }).components(vec![]))).await;
        if used {
            if let Ok(mut b) = UPLINK_BUSY.lock() { b.remove(event_id); }
            return;
        }
        let result = crate::integrations::host_agent::uplink_login_mode().await;
        let accepted = uplink_accepted(&result);
        let text = match &result {
            Ok(out) => format!("🔓 {out}"),
            Err(e) => format!("⚠️ สั่งไม่สำเร็จ: {e}\nใช้ Script \"เปิด eno52 เพื่อ login มหาวิทยาลัย\" ใน Zabbix (Map → เครื่อง NORAS) แทนได้"),
        };
        tracing::info!("uplink login-mode by {user} (event {event_id}, {}): {result:?}", if first { "alert button" } else { "chat thread" });
        if numeric {
            let how = if first { "กด 'เปิด eno52 เพื่อ login' ใน Discord" } else { "ขอเปิด eno52 อีกครั้งในห้องคุยกับ AI" };
            let mark = if first && accepted { format!("\n{UPLINK_USED_MARK}") } else { String::new() };
            let note = format!("[N.O.R.A.S.] {user} {how}: {}{mark}", head(&text, 400));
            if let Err(e) = crate::integrations::zabbix_api::ZabbixApiClient::from_env().call("event.acknowledge",
                serde_json::json!({"eventids": [event_id], "action": crate::integrations::zabbix_api::ACTION_ADD_MESSAGE, "message": note})).await {
                tracing::warn!("uplink: note on event {event_id} failed: {e}");
            }
        }
        if first && accepted {
            if let Ok(mid) = origin.parse::<u64>() {
                // the alert keeps "คุยกับ AI"; the login button stays visible but cannot be pressed again
                let row = CreateActionRow::Buttons(vec![
                    CreateButton::new(format!("noras_chat:{event_id}")).label("💬 คุยกับ AI").style(ButtonStyle::Primary),
                    CreateButton::new(format!("noras_uplink:{event_id}")).label("🔒 ใช้แล้ว: ขอซ้ำที่ 💬 คุยกับ AI").style(ButtonStyle::Secondary).disabled(true)]);
                if let Err(e) = comp.channel_id.edit_message(&ctx.http, MessageId::new(mid), EditMessage::new().components(vec![row])).await {
                    tracing::warn!("uplink: disabling the button on message {mid} failed: {e}");
                }
            }
        }
        if let Ok(mut b) = UPLINK_BUSY.lock() { b.remove(event_id); }
        let _ = comp.edit_response(&ctx.http, EditInteractionResponse::new().content(text)).await;
    }

    /// The raw message (forwarded messages carry their text in message_snapshots).
    async fn raw_message(&self, channel: ChannelId, id: MessageId) -> Option<Value> {
        let token = crate::config::env("DISCORD_BOT_TOKEN", "");
        let r = crate::http::client().get(format!("{}/channels/{channel}/messages/{id}", crate::integrations::discord::API))
            .header("Authorization", format!("Bot {}", token.trim())).header("User-Agent", crate::integrations::discord::USER_AGENT)
            .timeout(crate::http::secs(15.0)).send().await.ok()?;
        r.json().await.ok()
    }
}

/// The alert button was already used: its accepted press is noted on the Zabbix event
/// (event.get "selectAcknowledges": checked against this Zabbix 8.0 on 2026-12-02).
async fn uplink_button_used(event_id: &str) -> bool {
    if event_id.is_empty() || !event_id.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    match crate::integrations::zabbix_api::ZabbixApiClient::from_env().call("event.get",
        serde_json::json!({"eventids": [event_id], "output": ["eventid"], "selectAcknowledges": ["message"]})).await {
        Ok(v) => v.as_array().into_iter().flatten().flat_map(|e| e["acknowledges"].as_array().cloned().unwrap_or_default())
            .any(|a| a["message"].as_str().map_or(false, |m| m.contains(UPLINK_USED_MARK))),
        Err(e) => {
            tracing::warn!("uplink: reading the notes of event {event_id} failed: {e}");
            false
        }
    }
}

#[async_trait]
impl EventHandler for Bot {
    async fn ready(&self, ctx: Context, ready: Ready) {
        let guild_id = crate::config::env_trim("DISCORD_GUILD_ID");
        if let Ok(gid) = guild_id.parse::<u64>() {
            let commands = vec![
                CreateCommand::new("help").description("คำสั่งทั้งหมดของ N.O.R.A.S. AI"),
                CreateCommand::new("clear").description("ล้างประวัติการคุยของ thread/ห้องนี้ และลบข้อความใน Discord"),
                CreateCommand::new("ask").description("ถาม AI (ใน thread ของ alert จะตอบตามบริบทของ alert นั้น)")
                    .add_option(CreateCommandOption::new(CommandOptionType::String, "question", "คำถาม").required(true)),
                CreateCommand::new("alert").description("เปิด thread คุยเรื่องปัญหานี้กับ AI")
                    .add_option(CreateCommandOption::new(CommandOptionType::String, "event_id", "รหัสปัญหา (Zabbix event ID) เช่น 1252").required(true)),
                CreateCommand::new("problems").description("ปัญหาที่ยังค้างอยู่ตอนนี้"),
                CreateCommand::new("status").description("สถานะระบบ N.O.R.A.S. โดยย่อ"),
            ];
            match GuildId::new(gid).set_commands(&ctx.http, commands).await {
                Ok(c) => tracing::info!("Slash commands synced to the server: {}", c.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ")),
                Err(e) => tracing::warn!("Slash commands not synced: {e}"),
            }
        }
        tracing::info!("Connected as {}", ready.user.name);
    }

    async fn guild_create(&self, _ctx: Context, guild: Guild, _is_new: Option<bool>) {
        let wanted = crate::config::env_trim("DISCORD_CHAT_CHANNEL_ID");
        let name = crate::config::env("DISCORD_CHAT_CHANNEL_NAME", "noras-chat");
        for (id, ch) in &guild.channels {
            if ch.kind == ChannelType::Text && ((!wanted.is_empty() && id.to_string() == wanted) || (wanted.is_empty() && ch.name == name)) {
                *self.chat_channel.write().unwrap() = Some(*id);
                tracing::info!("Chat channel: {}", ch.name);
            }
        }
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        match interaction {
            Interaction::Command(cmd) => self.command(&ctx, cmd).await,
            Interaction::Component(comp) => self.component(&ctx, comp).await,
            _ => {}
        }
    }

    async fn message(&self, ctx: Context, msg: Message) {
        let Some(chat) = self.chat_id() else { return };
        if msg.author.bot {
            return;
        }
        let author = msg.author.tag();
        let place = self.where_is(&ctx, msg.channel_id).await;
        // A thread under the chat channel: continue that conversation.
        if place.1 == Some(chat) {
            if self.chat.is_thread(&msg.channel_id.to_string()).await {
                let typing = msg.channel_id.start_typing(&ctx.http);
                self.reply(&ctx, msg.channel_id, &author, &msg.content).await;
                drop(typing);
            }
            return;
        }
        if msg.channel_id != chat {
            return;
        }
        // In the chat channel itself: an alert reference opens a thread, else a general answer.
        let mut texts = vec![msg.content.clone()];
        for e in &msg.embeds {
            texts.push(e.title.clone().unwrap_or_default());
            texts.push(e.description.clone().unwrap_or_default());
        }
        let mut event_id = event_id_from_texts(&texts);
        if event_id.is_none() && msg.message_reference.is_some() {
            if let Some(raw) = self.raw_message(msg.channel_id, msg.id).await {
                event_id = event_id_from_texts(&raw_texts(&raw));
            }
        }
        if let Some(eid) = event_id {
            if self.open_alert_thread(&ctx, &eid, &author).await.is_none() {
                let _ = msg.channel_id.send_message(&ctx.http, CreateMessage::new().content(format!("ไม่พบปัญหา #{eid} ใน N.O.R.A.S. Core"))
                    .reference_message(&msg).allowed_mentions(CreateAllowedMentions::new().replied_user(false))).await;
            }
            return;
        }
        if !msg.content.trim().is_empty() {
            let typing = msg.channel_id.start_typing(&ctx.http);
            self.reply(&ctx, msg.channel_id, &author, &msg.content).await;
            drop(typing);
        }
    }
}

/// Run the bot until the gateway connection ends.
pub async fn run(chat: ChatEngine) -> anyhow::Result<()> {
    let token = crate::config::env("DISCORD_BOT_TOKEN", "");
    let intents = GatewayIntents::GUILDS | GatewayIntents::GUILD_MESSAGES | GatewayIntents::MESSAGE_CONTENT;
    let mut client = Client::builder(token.trim(), intents).event_handler(Bot::new(chat)).await?;
    client.start().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn uplink_rules() {
        let p = json!({"tags": [{"tag": "noras_uplink", "value": "login"}, {"tag": "noras_ai", "value": "skip"}]});
        assert!(payload_has_tag(&p, "noras_uplink", "login"));
        assert!(!payload_has_tag(&p, "noras_uplink", "x"));
        assert!(!payload_has_tag(&json!({}), "noras_uplink", "login"));
        assert!(uplink_accepted(&Ok("OK: eno52 เปิดภายในไม่กี่วินาที".into())));
        assert!(!uplink_accepted(&Ok("ยังขอไม่ได้: ต้องเว้นอย่างน้อย 10 นาที".into())), "a refused request does not use up the button");
        assert!(!uplink_accepted(&Ok("eno52 เปิดรอ login อยู่แล้ว".into())));
        assert!(!uplink_accepted(&Err("timeout".into())));
        for id in ["noras_uplink_ok:18446744073709551615:18446744073709551615", "noras_uplink_retry:18446744073709551615"] {
            assert!(id.len() <= 100, "Discord custom_id is 1-100 characters");
        }
    }
    #[test]
    fn event_ids() {
        assert_eq!(event_id_from_texts(&["ดู #1252 หน่อย".into()]), Some("1252".into()));
        assert_eq!(event_id_from_texts(&["x".into(), "http://z/tr_events.php?triggerid=1&eventid=777".into()]), Some("777".into()));
        assert_eq!(event_id_from_texts(&["รหัสปัญหา: 99 และ #5".into()]), Some("99".into()));
        assert_eq!(event_id_from_texts(&["hello".into()]), None);
        let raw = json!({"content": "", "message_snapshots": [{"message": {"content": "", "embeds": [{"title": "Problem", "description": "รหัสปัญหา: 1309"}]}}]});
        assert_eq!(event_id_from_texts(&raw_texts(&raw)), Some("1309".into()));
        assert_eq!(event_id_from_texts(&["รหัสแจ้งเตือน: 3585".into()]), Some("3585".into()));
    }

    #[test]
    fn only_administrators_open_eno52() {
        assert!(is_admin(Some(Permissions::ADMINISTRATOR)));
        assert!(is_admin(Some(Permissions::MANAGE_GUILD | Permissions::SEND_MESSAGES)));
        assert!(!is_admin(Some(Permissions::SEND_MESSAGES | Permissions::MANAGE_MESSAGES)));
        assert!(!is_admin(None));
    }

    #[test]
    fn information_is_listed_apart_from_problems() {
        let info = json!({"eventid": 3585, "technical_name": "sw-2960s-01", "name": "Config changed", "severity": 1});
        let high = json!({"eventid": 7, "technical_name": "sw", "name": "Link down", "severity": 4});
        assert_eq!(problems_title(0), "✅ ตอนนี้ไม่มีปัญหาค้างอยู่");
        let only_info = problems_text(&[], std::slice::from_ref(&info));
        assert!(only_info.starts_with("**แจ้งเตือนข้อมูล (1)**\n🔵 `#3585`"), "{only_info}");
        let both = problems_text(std::slice::from_ref(&high), &[info]);
        assert!(both.starts_with("🔴 `#7`") && both.contains("\n\n**แจ้งเตือนข้อมูล (1)**\n🔵 `#3585`"), "{both}");
        assert_eq!(problems_title(1), "⏳ ปัญหาที่ยังค้างอยู่ (1)");
    }
}
