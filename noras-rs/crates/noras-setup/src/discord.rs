//! Send Zabbix alerts of every severity to Discord as the bot "N.O.R.A.S. AI" (idempotent).
//! User decision 2026-11-25: Discord is the only administrator channel. Zabbix posts directly
//! through the Discord REST API as the bot (Core is not involved, so alerts arrive when Core is
//! down). Thai LINE-like messages, a "ดูใน Zabbix" link and a "💬 คุยกับ AI" button. The bot token
//! is the secret global macro {$NORAS.DISCORD.TOKEN}. Reads noras-core/.env (DISCORD_BOT_TOKEN,
//! DISCORD_CHANNEL_ID). Creates/updates the media type, user "noras-discord" and the actions.
use noras_common::severity as sev;
use crate::zbx::{env, id0, merge, text, without, Api};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;

const MEDIATYPE: &str = "N.O.R.A.S. Discord Bot";
const USER: &str = "noras-discord";
const ACTION: &str = "N.O.R.A.S. Discord";
const URGENT_ACTION: &str = "N.O.R.A.S. Discord URGENT (ระบุไม่ได้ + ภัยพิบัติ)";
const OLD_URGENT_ACTIONS: [&str; 2] = ["N.O.R.A.S. Discord URGENT (not classified)", "N.O.R.A.S. Discord URGENT (ระบุไม่ได้ + Disaster)"];
const URGENT_REPEAT: &str = "5m"; // repeat until somebody acknowledges the problem in Zabbix

const TH_TEMPLATES: [(i64, &str, &str); 3] = [
    (0, "เกิดปัญหา: {EVENT.NAME}",
     "เกิดปัญหาเมื่อ {EVENT.TIME} วันที่ {EVENT.DATE}\nปัญหา: {EVENT.NAME}\nอุปกรณ์: {HOST.NAME}\nระดับความรุนแรง: %SEV_TH%\nข้อมูลขณะเกิดปัญหา: {EVENT.OPDATA}\nรหัสปัญหา: {EVENT.ID}"),
    (1, "ปัญหาหายแล้ว (ใช้เวลา [[{EVENT.DURATION}]]): {EVENT.NAME}",
     "ปัญหาหายเมื่อ {EVENT.RECOVERY.TIME} วันที่ {EVENT.RECOVERY.DATE}\nปัญหา: {EVENT.NAME}\nอุปกรณ์: {HOST.NAME}\nระดับความรุนแรง: %SEV_TH%\nรหัสปัญหา: {EVENT.ID}"),
    (2, "อัปเดตปัญหา (เกิดมาแล้ว [[{EVENT.AGE}]]): {EVENT.NAME}",
     "มีการอัปเดตปัญหาเมื่อ {EVENT.UPDATE.TIME} วันที่ {EVENT.UPDATE.DATE}\n{EVENT.UPDATE.MESSAGE}\n\nอุปกรณ์: {HOST.NAME}\nระดับความรุนแรง: %SEV_TH%\nรหัสปัญหา: {EVENT.ID}"),
];

/// The media type script with the shared severity names and colours filled in.
pub fn script() -> String {
    let list = |v: Vec<String>| format!("[{}]", v.join(", "));
    SCRIPT
        .replace("%TH_SEV%", &list((0..6).map(|i| format!("'{}'", sev::label(i))).collect()))
        .replace("%EMO%", &list(sev::EMOJI.iter().map(|e| format!("'{e}'")).collect()))
        .replace("%COLOR%", &list((0..6).map(|i| format!("0x{:06X}", sev::discord_color(i))).collect()))
        .replace("%INFO%", &sev::INFO.to_string())
}

pub const SCRIPT: &str = r#"// N.O.R.A.S. Discord Bot: post a LINE-like Thai message to a Discord channel as the bot.
var p = JSON.parse(value);
// Names and colours come from noras_common::severity (user decision 2026-11-30).
var TH_SEV = %TH_SEV%;
var EMO = %EMO%;
var COLOR = %COLOR%;
var sev = parseInt(p.event_nseverity) || 0;
function thDur(d) {
	return d.replace(/(\d+)d/g, '$1 วัน').replace(/(\d+)h/g, '$1 ชั่วโมง')
		.replace(/(\d+)m/g, '$1 นาที').replace(/(\d+)s/g, '$1 วินาที');
}
// Information is not a problem (user decision 2026-12-01): its messages say แจ้งเตือนข้อมูล.
// Longest phrases first; the chat bot reads both รหัสปัญหา and รหัสแจ้งเตือน.
var INFO_WORDS = [
	[/มีการอัปเดตปัญหาเมื่อ/g, 'มีการอัปเดตเมื่อ'], [/อัปเดตปัญหา/g, 'อัปเดตแจ้งเตือนข้อมูล'],
	[/ปัญหาหายแล้ว/g, 'แจ้งเตือนข้อมูลสิ้นสุดแล้ว'], [/ปัญหาหายเมื่อ/g, 'สิ้นสุดเมื่อ'],
	[/ข้อมูลขณะเกิดปัญหา/g, 'ข้อมูลขณะแจ้งเตือน'], [/เกิดปัญหาเมื่อ/g, 'แจ้งเตือนเมื่อ'],
	[/เกิดปัญหา/g, 'แจ้งเตือนข้อมูล'], [/รหัสปัญหา/g, 'รหัสแจ้งเตือน'], [/^ปัญหา:/gm, 'เรื่อง:']
];
function th(t) {
	var s = String(t).replace(/%SEV_TH%/g, TH_SEV[sev] || '')
		.replace(/\[\[([^\]]*)\]\]/g, function (m, d) { return thDur(d); });
	if (sev === %INFO% && p.event_source === '0') {
		for (var i = 0; i < INFO_WORDS.length; i++) { s = s.replace(INFO_WORDS[i][0], INFO_WORDS[i][1]); }
	}
	return s;
}
// Escape Discord markdown so names like hermes_tools render as written.
function esc(t) {
	return String(t).replace(/([\\*_~`|])/g, '\\$1')
		.replace(/^(\s*)([>#\-])/gm, '$1\\$2').replace(/^(\s*\d+)\.(\s)/gm, '$1\\.$2');
}
// Information (user decision 2026-12-02): ONE Discord message per event. It says how the event ends;
// updates send nothing, and the end edits that message (✅) instead of posting a new one. The
// message ID is kept as the event tag __noras_discord_msg (media type "Process tags").
var info = sev === %INFO% && p.event_source === '0';
function tagsOf() {
	try { return JSON.parse(p.event_tags || '[]'); } catch (e) { return []; }
}
function api(method, path, data) {
	var req = new HttpRequest();
	req.addHeader('Content-Type: application/json');
	req.addHeader('User-Agent: DiscordBot (https://example.invalid/noras, 1.0)');
	req.addHeader('Authorization: Bot ' + p.bot_token);
	var url = 'https://discord.com/api/v10/channels/' + p.channel_id + path;
	var resp = method === 'GET' ? req.get(url) : (method === 'PATCH' ? req.patch(url, JSON.stringify(data)) : req.post(url, JSON.stringify(data)));
	var code = req.getStatus();
	if (code < 200 || code >= 300) { throw method + ' HTTP ' + code + ': ' + String(resp).substring(0, 300); }
	return JSON.parse(resp);
}
try {
	if (!/^[0-9]+$/.test(p.channel_id)) { throw 'channel_id (Send to) must be a Discord channel ID'; }
	var resolved = p.event_value === '0', updated = p.event_update_status === '1';
	if (info && updated && !resolved) { return JSON.stringify({ tags: {} }); }
	var msgid = String(p.discord_msg || '');
	if (info && resolved && /^[0-9]+$/.test(msgid)) {
		var done = th(p.alert_message).split('\n')[0];
		var embed;
		try { embed = api('GET', '/messages/' + msgid).embeds[0]; } catch (e) { embed = null; }
		if (!embed) { embed = { description: '' }; }
		embed.title = ('✅ ' + EMO[sev] + ' ' + esc(th(p.alert_subject))).substring(0, 256);
		embed.color = 0x43A047;
		embed.description = (String(embed.description || '').replace(/\n⏳ [^\n]*/g, '') + '\n✅ ' + esc(done)).replace(/^\n/, '').substring(0, 4096);
		api('PATCH', '/messages/' + msgid, { embeds: [embed] });
		return JSON.stringify({ tags: {} });
	}
	var icon = resolved ? '✅' : (updated ? '✳️ ' + EMO[sev] : EMO[sev]);
	var color = resolved ? 0x43A047 : (updated ? 0x7E57C2 : COLOR[sev]);
	// Urgent (user decisions 2026-11-26): severity 0 "ระบุไม่ได้" (we do not know how bad it is)
	// and severity 5 Disaster. Both ping the channel and repeat until acknowledged.
	var urgent = (sev === 0 || sev === 5) && !resolved && p.event_source === '0';
	var subject = th(p.alert_subject);
	if (urgent) {
		icon = updated ? '🚨 ✳️ ' + EMO[sev] : '🚨 ' + EMO[sev]; // the level colour stays (white / black)
		if (!updated) { subject = 'ด่วน! ' + subject; }
	}
	var desc = esc(th(p.alert_message));
	if (info && !resolved) {
		var end = '';
		var it = tagsOf();
		for (var j = 0; j < it.length; j++) { if (it[j].tag === 'noras_end') { end = it[j].value; } }
		desc += '\nจะสิ้นสุดเมื่อ: ' + esc(end || 'เงื่อนไขของการแจ้งเตือนนี้กลับเป็นปกติ') +
			'\n⏳ ข้อความนี้จะเปลี่ยนเป็น ✅ เมื่อสิ้นสุด (ไม่มีข้อความแจ้งซ้ำ)';
	}
	if (p.event_source === '0') {
		desc += '\n[ดูใน Zabbix](' + p.zabbix_url + '/tr_events.php?triggerid=' + p.trigger_id +
			'&eventid=' + p.event_id + ')';
	}
	if (desc.length > 4096) { desc = desc.substring(0, 4095) + '…'; }
	var body = { embeds: [{ title: (icon + ' ' + esc(subject)).substring(0, 256),
		description: desc, color: color, timestamp: new Date().toISOString() }],
		allowed_mentions: { parse: [] } };
	var mention = String(p.urgent_mention || '');
	if (urgent && !updated && mention && mention.indexOf('{$') !== 0) {
		body.content = mention + (sev === 5 ? ' 🚨 ปัญหาระดับภัยพิบัติ ต้องตรวจสอบทันที'
			: ' 🚨 ปัญหาที่ยังไม่ทราบระดับความรุนแรง ต้องตรวจสอบทันที');
		body.allowed_mentions = { parse: ['everyone', 'roles', 'users'] };
	}
	if (p.event_source === '0') {
		// The chat bot (app.chat.discord_bot) opens a thread in the chat channel for this alert.
		var buttons = [{ type: 2, style: 1, label: '💬 คุยกับ AI', custom_id: 'noras_chat:' + p.event_id }];
		// 2026-12-01: eno52 is off because of the university login page -> the login button
		// (the bot checks the administrator and asks for confirmation; noras-uplink login-mode).
		// 2026-12-02 (user rules): the login button is sent once, on the first portal message only;
		// updates of that problem and later uplink alerts (tag noras_uplink=login) carry no login
		// button and say where to ask again: the "คุยกับ AI" thread.
		var tags = tagsOf(), hasLogin = false, uplinkChat = false;
		for (var k = 0; k < tags.length; k++) {
			if (tags[k].tag === 'noras_button' && tags[k].value === 'uplink_login') { hasLogin = true; }
			if (tags[k].tag === 'noras_uplink' && tags[k].value === 'login') { uplinkChat = true; }
		}
		var loginButton = hasLogin && !resolved && !updated;
		if (loginButton) {
			buttons.push({ type: 2, style: 3, label: '🔓 เปิด eno52 เพื่อ login', custom_id: 'noras_uplink:' + p.event_id });
		}
		if (uplinkChat && !loginButton && !resolved) {
			body.embeds[0].description = (body.embeds[0].description +
				'\n🔓 ขอเปิด eno52 อีกครั้ง: กด 💬 คุยกับ AI แล้วกด "ขอเปิด eno52 อีกครั้ง" ในห้องคุย (เฉพาะผู้ดูแล, เว้นคำขอ 10 นาที)').substring(0, 4096);
		}
		body.components = [{ type: 1, components: buttons }];
	}
	var sent = api('POST', '/messages', body);
	// Process tags (Zabbix 8.0 manual, config/notifications/media/webhook): the script returns
	// {tags: {...}}; the tags are added to the problem event, and the end reads it back.
	return JSON.stringify({ tags: info && !resolved && sent.id ? { __noras_discord_msg: String(sent.id) } : {} });
} catch (error) {
	Zabbix.log(3, '[N.O.R.A.S. Discord Bot] failed: ' + error);
	throw 'Sending failed: ' + error;
}
"#;

const PARAMS: [(&str, &str); 14] = [
    ("alert_subject", "{ALERT.SUBJECT}"), ("alert_message", "{ALERT.MESSAGE}"), ("event_id", "{EVENT.ID}"),
    ("event_nseverity", "{EVENT.NSEVERITY}"), ("event_source", "{EVENT.SOURCE}"), ("event_value", "{EVENT.VALUE}"),
    ("event_update_status", "{EVENT.UPDATE.STATUS}"), ("trigger_id", "{TRIGGER.ID}"), ("zabbix_url", "{$ZABBIX.URL}"),
    ("channel_id", "{ALERT.SENDTO}"), ("bot_token", "{$NORAS.DISCORD.TOKEN}"), ("urgent_mention", "{$NORAS.DISCORD.URGENT_MENTION}"),
    ("event_tags", "{EVENT.TAGSJSON}"), ("discord_msg", "{EVENT.TAGS.__noras_discord_msg}"),
];

pub fn read_env(path: &str) -> Result<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("{path} (run from the NORAS directory)"))?;
    Ok(text.lines().filter(|l| l.contains('=') && !l.trim_start().starts_with('#'))
        .map(|l| { let (k, v) = l.split_once('=').unwrap(); (k.trim().to_string(), v.trim().to_string()) }).collect())
}

pub fn set_macro(api: &Api, macro_: &str, value: &str, secret: bool, description: &str) -> Result<()> {
    let found = api.call("usermacro.get", json!({"output": ["globalmacroid"], "globalmacro": true, "filter": {"macro": macro_}}))?;
    let body = json!({"value": value, "type": if secret { 1 } else { 0 }, "description": description});
    match found.get(0) {
        Some(m) => api.call("usermacro.updateglobal", merge(&body, &json!({"globalmacroid": m["globalmacroid"]})))?,
        None => api.call("usermacro.createglobal", merge(&body, &json!({"macro": macro_})))?,
    };
    Ok(())
}

pub fn run() -> Result<()> {
    let envs = read_env("noras-core/.env")?;
    let token = envs.get("DISCORD_BOT_TOKEN").cloned().unwrap_or_default();
    let channel = envs.get("DISCORD_CHANNEL_ID").cloned().unwrap_or_default();
    if token.is_empty() || channel.is_empty() || !channel.chars().all(|c| c.is_ascii_digit()) {
        bail!("DISCORD_BOT_TOKEN / DISCORD_CHANNEL_ID missing in noras-core/.env");
    }
    let api = Api::login()?;
    set_macro(&api, "{$NORAS.DISCORD.TOKEN}", &token, true, "N.O.R.A.S. AI Discord bot token (noras-setup zabbix-discord)")?;
    set_macro(&api, "{$ZABBIX.URL}", &env("NORAS_ZABBIX_URL", "http://127.0.0.1:8080"), false, "Zabbix frontend URL used in alert links")?;
    // Severity 0 is shown as "ระบุไม่ได้" in the Zabbix frontend too (2026-11-26).
    // 2026-11-30: every level "ไทย (English)" with the agreed colours (noras_common::severity).
    let mut names = serde_json::Map::new();
    for i in 0..6i64 {
        names.insert(format!("severity_name_{i}"), json!(sev::label(i)));
        names.insert(format!("severity_color_{i}"), json!(sev::COLOR_HEX[i as usize]));
    }
    api.call("settings.update", Value::Object(names))?;
    // Who is pinged for severity 0/5; an administrator's own value is kept.
    let has_mention = api.call("usermacro.get", json!({"output": ["globalmacroid"], "globalmacro": true, "filter": {"macro": "{$NORAS.DISCORD.URGENT_MENTION}"}}))?;
    if has_mention.as_array().map(|a| a.is_empty()).unwrap_or(true) {
        set_macro(&api, "{$NORAS.DISCORD.URGENT_MENTION}", "@here", false, "Discord ping for severity 0 (Not classified) problems; user decision 2026-11-26")?;
    }
    let body = json!({"name": MEDIATYPE, "type": 4, "status": 0, "script": script(), "timeout": "30s", "maxattempts": 5, "attempt_interval": "10s",
        "process_tags": 1, "show_event_menu": 0, "parameters": PARAMS.iter().map(|(n, v)| json!({"name": n, "value": v})).collect::<Vec<_>>(),
        "description": "Posts to a Discord channel as the N.O.R.A.S. AI bot (REST API, outbound HTTPS).",
        "message_templates": TH_TEMPLATES.iter().map(|(r, s, m)| json!({"eventsource": 0, "recovery": r, "subject": s, "message": m})).collect::<Vec<_>>()});
    let mtid = match api.one("mediatype.get", json!({"filter": {"name": MEDIATYPE}}), "mediatypeid")? {
        Some(m) => {
            api.call("mediatype.update", merge(&without(&body, &["type"]), &json!({"mediatypeid": m})))?;
            m
        }
        None => id0(&api.call("mediatype.create", body)?, "mediatypeids"),
    };
    let ugid = api.one("usergroup.get", json!({"filter": {"name": "NORAS read-only"}}), "usrgrpid")?.context("user group 'NORAS read-only' not found")?;
    let roleid = api.one("role.get", json!({"filter": {"name": "User role"}}), "roleid")?.context("role 'User role' not found")?;
    let media = json!([{"mediatypeid": mtid, "sendto": channel, "active": 0, "severity": 63, "period": "1-7,00:00-24:00"}]);
    let userid = match api.one("user.get", json!({"filter": {"username": USER}}), "userid")? {
        Some(u) => {
            api.call("user.update", json!({"userid": u, "medias": media, "usrgrps": [{"usrgrpid": ugid}]}))?;
            u
        }
        None => id0(&api.call("user.create", json!({"username": USER, "name": "N.O.R.A.S.", "surname": "Discord", "roleid": roleid,
            "passwd": noras_common::token_urlsafe(32), "usrgrps": [{"usrgrpid": ugid}], "medias": media}))?, "userids"),
    };
    let op = json!({"opmessage": {"default_msg": 1, "mediatypeid": mtid}, "opmessage_usr": [{"userid": userid}]});
    let action = json!({"name": ACTION, "eventsource": 0, "status": 0, "esc_period": "1h", "filter": {"evaltype": 0, "conditions": []},
        "operations": [merge(&op, &json!({"operationtype": 0, "esc_step_from": 1, "esc_step_to": 1}))],
        "recovery_operations": [merge(&op, &json!({"operationtype": 0}))], "update_operations": [merge(&op, &json!({"operationtype": 0}))],
        "pause_suppressed": 1, "notify_if_canceled": 1});
    match api.one("action.get", json!({"filter": {"name": ACTION}}), "actionid")? {
        Some(a) => api.call("action.update", merge(&without(&action, &["eventsource"]), &json!({"actionid": a})))?,
        None => api.call("action.create", action)?,
    };
    // Severity 0 and 5: repeat every URGENT_REPEAT from step 2 on, only while not acknowledged.
    let urgent = json!({"name": URGENT_ACTION, "eventsource": 0, "status": 0, "esc_period": URGENT_REPEAT,
        "filter": {"evaltype": 2, "conditions": [{"conditiontype": 4, "operator": 0, "value": "0"}, {"conditiontype": 4, "operator": 0, "value": "5"}]},
        "operations": [merge(&op, &json!({"operationtype": 0, "esc_step_from": 2, "esc_step_to": 0, "opconditions": [{"conditiontype": 14, "operator": 0, "value": "0"}]}))],
        "pause_suppressed": 1});
    let mut names = vec![URGENT_ACTION];
    names.extend(OLD_URGENT_ACTIONS);
    let act = api.call("action.get", json!({"output": ["actionid"], "filter": {"name": names}}))?;
    match act.get(0) {
        Some(a) => api.call("action.update", merge(&without(&urgent, &["eventsource"]), &json!({"actionid": text(a, "actionid")})))?,
        None => api.call("action.create", urgent)?,
    };
    println!("Discord ready: media type '{MEDIATYPE}', user '{USER}', action '{ACTION}'");
    let _: Value = Value::Null;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_placeholders_are_filled() {
        let s = script();
        for p in ["%TH_SEV%", "%EMO%", "%COLOR%", "%INFO%"] {
            assert!(!s.contains(p), "{p} left in the media type script");
        }
        assert!(s.contains("if (sev === 1 && p.event_source === '0')"));
        // 2026-12-02: the eno52 login button only on the first portal message, never on updates.
        assert!(s.contains("var loginButton = hasLogin && !resolved && !updated;"));
    }

    /// Writes the script with the alert templates for an outside JS check (NORAS_DUMP_DISCORD=dir).
    #[test]
    fn dump_for_js_check() {
        if let Ok(dir) = std::env::var("NORAS_DUMP_DISCORD") {
            std::fs::write(format!("{dir}/script.js"), script()).unwrap();
            let t: Vec<Value> = TH_TEMPLATES.iter().map(|(k, s, m)| json!([k, s, m])).collect();
            std::fs::write(format!("{dir}/templates.json"), serde_json::to_string(&t).unwrap()).unwrap();
        }
    }
}
