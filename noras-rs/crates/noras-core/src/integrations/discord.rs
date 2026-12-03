//! Discord bot "N.O.R.A.S. AI": the administrator channel since 2026-11-25 (user decision).
//!
//! Posts to one channel through the Discord REST API, outbound HTTPS only (HTTP 429 with
//! `retry_after` is the only limit). Every text is masked before it leaves the host. Fitted to
//! Discord's limits: embed description 4,096, title 256, 10 embeds and 6,000 characters per
//! message (long reports are split at line breaks into embeds and messages); Discord markdown
//! is escaped; every embed has a timestamp; mentions are disabled.
use crate::analysis::sanitize::mask;
use crate::http;
use chrono::{DateTime, SecondsFormat, Utc};
use noras_common::{clen, head};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::time::Duration;

pub const API: &str = "https://discord.com/api/v10";
pub const TITLE_LIMIT: usize = 256;
pub const DESC_LIMIT: usize = 4096;
pub const EMBEDS_PER_MESSAGE: usize = 10;
pub const MESSAGE_LIMIT: usize = 6000;
pub const USER_AGENT: &str = "DiscordBot (https://example.invalid/noras, 1.0)";
pub const COLOR: i64 = 0x5865F2;

static INLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r"([\\*_~`|])").unwrap());
static LINE_START: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^(\s*)([>#\-])").unwrap());
static NUMBERED: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^(\s*\d+)\.(\s)").unwrap());

pub fn escape_markdown(text: &str) -> String {
    let t = INLINE.replace_all(text, r"\$1");
    let t = LINE_START.replace_all(&t, "$1\\$2");
    NUMBERED.replace_all(&t, "$1\\.$2").into_owned()
}

/// Join lines into blocks of at most `limit` characters, splitting only at line breaks (a
/// single over-long line is cut hard).
pub fn chunks(lines: &[String], limit: usize) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    for line in lines {
        let mut line = line.clone();
        while clen(&line) > limit {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
            blocks.push(head(&line, limit));
            line = line.chars().skip(limit).collect();
        }
        let candidate = if current.is_empty() { line.clone() } else { format!("{current}\n{line}") };
        if clen(&candidate) > limit {
            blocks.push(std::mem::replace(&mut current, line));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    if blocks.is_empty() { vec![" ".into()] } else { blocks }
}

/// Python str.splitlines() for the separators that occur in our texts.
pub fn splitlines(text: &str) -> Vec<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = t.split('\n').map(String::from).collect();
    if t.ends_with('\n') {
        lines.pop();
    }
    if t.is_empty() {
        lines.clear();
    }
    lines
}

/// The message payloads (in order) for one report.
pub fn build_messages(text: &str, title: Option<&str>, color: i64, now: Option<DateTime<Utc>>) -> Vec<Value> {
    let mut lines = splitlines(&mask(text));
    let mut title = title.map(String::from);
    if title.is_none() && !lines.is_empty() {
        title = Some(lines.remove(0));
    }
    let mut title = escape_markdown(title.as_deref().filter(|t| !t.is_empty()).unwrap_or("N.O.R.A.S."));
    if clen(&title) > TITLE_LIMIT {
        title = format!("{}…", head(&title, TITLE_LIMIT - 1));
    }
    let stamp = now.unwrap_or_else(Utc::now).to_rfc3339_opts(SecondsFormat::Secs, false);
    let escaped: Vec<String> = lines.iter().map(|l| escape_markdown(l)).collect();
    let blocks = chunks(&escaped, DESC_LIMIT);
    let mut messages: Vec<Vec<Value>> = Vec::new();
    let mut embeds: Vec<Value> = Vec::new();
    let mut size = 0;
    for (n, block) in blocks.iter().enumerate() {
        let mut embed = json!({"description": block, "color": color, "timestamp": stamp});
        let mut cost = clen(block);
        if n == 0 {
            embed["title"] = json!(title);
            cost += clen(&title);
        } else if embeds.is_empty() {
            // first embed of a follow-up message
            embed["title"] = json!("(ต่อ)");
            cost += 4;
        }
        if !embeds.is_empty() && (embeds.len() == EMBEDS_PER_MESSAGE || size + cost > MESSAGE_LIMIT) {
            messages.push(std::mem::take(&mut embeds));
            size = 0;
            if embed.get("title").is_none() {
                embed["title"] = json!("(ต่อ)");
            }
            cost = clen(block) + clen(embed["title"].as_str().unwrap_or(""));
        }
        embeds.push(embed);
        size += cost;
    }
    messages.push(embeds);
    messages.into_iter().map(|e| json!({"embeds": e, "allowed_mentions": {"parse": []}})).collect()
}

#[derive(Clone)]
pub struct DiscordNotifier {
    token: String,
    channel: String,
    timeout: f64,
}

impl DiscordNotifier {
    pub fn new(token: &str, channel_id: &str) -> Self {
        Self { token: token.trim().to_string(), channel: channel_id.trim().to_string(), timeout: 20.0 }
    }

    pub fn from_env() -> Self {
        Self::new(&crate::config::env("DISCORD_BOT_TOKEN", ""), &crate::config::env("DISCORD_CHANNEL_ID", ""))
    }

    fn ready(&self) -> anyhow::Result<()> {
        if self.token.is_empty() || self.channel.is_empty() || !self.channel.chars().all(|c| c.is_ascii_digit()) {
            anyhow::bail!("DISCORD_BOT_TOKEN / DISCORD_CHANNEL_ID are not set");
        }
        Ok(())
    }

    pub async fn send(&self, text: &str, title: Option<&str>) -> anyhow::Result<()> {
        self.ready()?;
        for payload in build_messages(text, title, COLOR, None) {
            self.post(&payload).await?;
        }
        Ok(())
    }

    /// One message with buttons (the make-up question, sessions).
    pub async fn send_components(&self, text: &str, components: Value) -> anyhow::Result<()> {
        self.ready()?;
        let mut payload = build_messages(text, None, COLOR, None).remove(0);
        payload["components"] = components;
        self.post(&payload).await
    }

    async fn post(&self, body: &Value) -> anyhow::Result<()> {
        for attempt in 0..4 {
            let r = http::client().post(format!("{API}/channels/{}/messages", self.channel)).timeout(http::secs(self.timeout))
                .header("Content-Type", "application/json").header("User-Agent", USER_AGENT)
                .header("Authorization", format!("Bot {}", self.token)).body(body.to_string()).send().await
                .map_err(|e| anyhow::anyhow!("Discord request failed: {}", http::kind(&e)))?;
            let code = r.status().as_u16();
            if code < 400 {
                return Ok(());
            }
            if code != 429 || attempt == 3 {
                anyhow::bail!("Discord HTTP {code}");
            }
            let wait = r.json::<Value>().await.ok().and_then(|v| v.get("retry_after").and_then(Value::as_f64)).unwrap_or(2.0);
            tokio::time::sleep(Duration::from_secs_f64(wait.min(30.0))).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes() {
        assert_eq!(escape_markdown("hermes_tools *x*"), r"hermes\_tools \*x\*");
        assert_eq!(escape_markdown("# head\n- item\n1. one"), "\\# head\n\\- item\n1\\. one");
    }
    #[test]
    fn splits_long_reports() {
        let text = format!("Title\n{}", (0..3000).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n"));
        let msgs = build_messages(&text, None, COLOR, Some(Utc::now()));
        assert!(msgs.len() >= 2);
        for m in &msgs {
            let embeds = m["embeds"].as_array().unwrap();
            assert!(embeds.len() <= EMBEDS_PER_MESSAGE);
            let total: usize = embeds.iter().map(|e| clen(e["description"].as_str().unwrap()) + clen(e["title"].as_str().unwrap_or(""))).sum();
            assert!(total <= MESSAGE_LIMIT);
        }
        assert_eq!(msgs[0]["embeds"][0]["title"], "Title");
        assert_eq!(msgs[1]["embeds"][0]["title"], "(ต่อ)");
        assert_eq!(msgs[0]["allowed_mentions"], json!({"parse": []}));
    }
}
