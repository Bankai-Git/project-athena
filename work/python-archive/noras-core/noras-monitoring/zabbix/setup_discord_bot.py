"""Send Zabbix alerts of every severity to Discord as the bot "N.O.R.A.S. AI" (idempotent).

User decision 2026-11-25: Discord is the only administrator channel.
- LINE was dropped: its free plan counts 300 messages a month per member.
- Teams was dropped: the university tenant does not allow us to register a bot.

Zabbix posts directly through the Discord REST API as the bot (outbound HTTPS). Core is
not involved, so alerts still arrive when Core is down. Messages are in Thai and use the
same plain LINE-like layout: an emoji by severity, the lines as they are, and a "ดูใน
Zabbix" link, plus a "💬 คุยกับ AI" button that opens a chat thread about the alert
(app.chat.discord_bot). The bot token is a *secret* global macro {$NORAS.DISCORD.TOKEN}, so the
frontend never shows it.

Reads noras-core/.env: DISCORD_BOT_TOKEN, DISCORD_CHANNEL_ID.

The script:
  * creates or updates webhook media type "N.O.R.A.S. Discord Bot" (5 attempts, 10 s
    apart, which covers Discord's 429 rate limit);
  * creates user "noras-discord" (no frontend login, group "NORAS read-only") whose media
    posts to the channel for every severity;
  * creates action "N.O.R.A.S. Discord" with no conditions: problem, recovery and update
    (the update carries the Hermes analysis).

Usage (from the NORAS directory):
  ZABBIX_API_PASSWORD=... .venv/bin/python noras-core/noras-monitoring/zabbix/setup_discord_bot.py
"""
import getpass
import json
import os
import pathlib
import secrets
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
ENV = pathlib.Path(__file__).resolve().parents[2] / ".env"   # noras-core/.env
ZABBIX_FRONTEND = os.getenv("NORAS_ZABBIX_URL", "http://127.0.0.1:8080")
MEDIATYPE, USER, ACTION = "N.O.R.A.S. Discord Bot", "noras-discord", "N.O.R.A.S. Discord"

TH_TEMPLATES = {
    0: ("เกิดปัญหา: {EVENT.NAME}",
        "เกิดปัญหาเมื่อ {EVENT.TIME} วันที่ {EVENT.DATE}\n"
        "ปัญหา: {EVENT.NAME}\n"
        "อุปกรณ์: {HOST.NAME}\n"
        "ระดับความรุนแรง: %SEV_TH%\n"
        "ข้อมูลขณะเกิดปัญหา: {EVENT.OPDATA}\n"
        "รหัสปัญหา: {EVENT.ID}"),
    1: ("ปัญหาหายแล้ว (ใช้เวลา [[{EVENT.DURATION}]]): {EVENT.NAME}",
        "ปัญหาหายเมื่อ {EVENT.RECOVERY.TIME} วันที่ {EVENT.RECOVERY.DATE}\n"
        "ปัญหา: {EVENT.NAME}\n"
        "อุปกรณ์: {HOST.NAME}\n"
        "ระดับความรุนแรง: %SEV_TH%\n"
        "รหัสปัญหา: {EVENT.ID}"),
    2: ("อัปเดตปัญหา (เกิดมาแล้ว [[{EVENT.AGE}]]): {EVENT.NAME}",
        "มีการอัปเดตปัญหาเมื่อ {EVENT.UPDATE.TIME} วันที่ {EVENT.UPDATE.DATE}\n"
        "{EVENT.UPDATE.MESSAGE}\n\n"
        "อุปกรณ์: {HOST.NAME}\n"
        "ระดับความรุนแรง: %SEV_TH%\n"
        "รหัสปัญหา: {EVENT.ID}"),
}

SCRIPT = r"""// N.O.R.A.S. Discord Bot: post a LINE-like Thai message to a Discord channel as the bot.
var p = JSON.parse(value);
var TH_SEV = ['ระบุไม่ได้', 'การแจ้งเตือนข้อมูล', 'คำเตือน', 'ปานกลาง', 'สูง', 'ร้ายแรงมาก'];
var EMO = ['⚪', '🔵', '🟤', '🟡', '🟠', '🔴'];
var COLOR = [0x9E9E9E, 0x2196F3, 0x8D6E63, 0xFDD835, 0xFB8C00, 0xE53935];
var sev = parseInt(p.event_nseverity) || 0;
function thDur(d) {
	return d.replace(/(\d+)d/g, '$1 วัน').replace(/(\d+)h/g, '$1 ชั่วโมง')
		.replace(/(\d+)m/g, '$1 นาที').replace(/(\d+)s/g, '$1 วินาที');
}
function th(t) {
	return String(t).replace(/%SEV_TH%/g, TH_SEV[sev] || '')
		.replace(/\[\[([^\]]*)\]\]/g, function (m, d) { return thDur(d); });
}
// Escape Discord markdown so names like hermes_tools render as written.
function esc(t) {
	return String(t).replace(/([\\*_~`|])/g, '\\$1')
		.replace(/^(\s*)([>#\-])/gm, '$1\\$2').replace(/^(\s*\d+)\.(\s)/gm, '$1\\.$2');
}
try {
	if (!/^[0-9]+$/.test(p.channel_id)) { throw 'channel_id (Send to) must be a Discord channel ID'; }
	var resolved = p.event_value === '0', updated = p.event_update_status === '1';
	var icon = resolved ? '✅' : (updated ? '✳️ ' + EMO[sev] : EMO[sev]);
	var color = resolved ? 0x43A047 : (updated ? 0x7E57C2 : COLOR[sev]);
	// Urgent (user decisions 2026-11-26): severity 0 "ระบุไม่ได้" (we do not know how bad it is)
	// and severity 5 Disaster. Both ping the channel and repeat until acknowledged.
	var urgent = (sev === 0 || sev === 5) && !resolved && p.event_source === '0';
	var subject = th(p.alert_subject);
	if (urgent) {
		icon = updated ? '🚨 ✳️' : '🚨';
		color = 0xD50000;
		if (!updated) { subject = 'ด่วน! ' + subject; }
	}
	var desc = esc(th(p.alert_message));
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
		body.content = mention + (sev === 5 ? ' 🚨 ปัญหาร้ายแรงมาก ต้องตรวจสอบทันที'
			: ' 🚨 ปัญหาที่ยังไม่ทราบระดับความรุนแรง ต้องตรวจสอบทันที');
		body.allowed_mentions = { parse: ['everyone', 'roles', 'users'] };
	}
	if (p.event_source === '0') {
		// The chat bot (app.chat.discord_bot) opens a thread in the chat channel for this alert.
		body.components = [{ type: 1, components: [{ type: 2, style: 1, label: '💬 คุยกับ AI',
			custom_id: 'noras_chat:' + p.event_id }] }];
	}
	var req = new HttpRequest();
	req.addHeader('Content-Type: application/json');
	req.addHeader('User-Agent: DiscordBot (https://example.invalid/noras, 1.0)');
	req.addHeader('Authorization: Bot ' + p.bot_token);
	var resp = req.post('https://discord.com/api/v10/channels/' + p.channel_id + '/messages',
		JSON.stringify(body));
	var code = req.getStatus();
	if (code < 200 || code >= 300) { throw 'HTTP ' + code + ': ' + String(resp).substring(0, 300); }
	return 'OK';
} catch (error) {
	Zabbix.log(3, '[N.O.R.A.S. Discord Bot] failed: ' + error);
	throw 'Sending failed: ' + error;
}
"""

PARAMS = [
    ("alert_subject", "{ALERT.SUBJECT}"), ("alert_message", "{ALERT.MESSAGE}"),
    ("event_id", "{EVENT.ID}"), ("event_nseverity", "{EVENT.NSEVERITY}"),
    ("event_source", "{EVENT.SOURCE}"), ("event_value", "{EVENT.VALUE}"),
    ("event_update_status", "{EVENT.UPDATE.STATUS}"), ("trigger_id", "{TRIGGER.ID}"),
    ("zabbix_url", "{$ZABBIX.URL}"), ("channel_id", "{ALERT.SENDTO}"),
    ("bot_token", "{$NORAS.DISCORD.TOKEN}"),
    ("urgent_mention", "{$NORAS.DISCORD.URGENT_MENTION}"),
]
URGENT_ACTION = "N.O.R.A.S. Discord URGENT (ระบุไม่ได้ + Disaster)"
OLD_URGENT_ACTIONS = ("N.O.R.A.S. Discord URGENT (not classified)",)
URGENT_REPEAT = "5m"   # repeat until somebody acknowledges the problem in Zabbix


def read_env(path: pathlib.Path) -> dict:
    values = {}
    for line in path.read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            k, v = line.split("=", 1)
            values[k.strip()] = v.strip()
    return values


class Api:
    token = None

    def __call__(self, method, params):
        req = urllib.request.Request(URL, json.dumps(
            {"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).encode(),
            headers={"Content-Type": "application/json-rpc"})
        if self.token:
            req.add_header("Authorization", f"Bearer {self.token}")
        with urllib.request.urlopen(req, timeout=30) as r:
            body = json.load(r)
        if "error" in body:
            raise RuntimeError(f"{method}: {body['error']}")
        return body["result"]


def set_macro(api: Api, macro: str, value: str, *, secret: bool, description: str) -> None:
    found = api("usermacro.get", {"output": ["globalmacroid"], "globalmacro": True,
                                  "filter": {"macro": macro}})
    body = {"value": value, "type": 1 if secret else 0, "description": description}
    if found:
        api("usermacro.updateglobal", dict(body, globalmacroid=found[0]["globalmacroid"]))
    else:
        api("usermacro.createglobal", dict(body, macro=macro))


def main() -> None:
    env = read_env(ENV)
    token, channel = env.get("DISCORD_BOT_TOKEN", ""), env.get("DISCORD_CHANNEL_ID", "")
    if not token or not channel.isdigit():
        raise SystemExit("DISCORD_BOT_TOKEN / DISCORD_CHANNEL_ID missing in noras-core/.env")

    api = Api()
    api.token = api("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                                   "password": os.getenv("ZABBIX_API_PASSWORD") or getpass.getpass("Zabbix Admin password: ")})
    set_macro(api, "{$NORAS.DISCORD.TOKEN}", token, secret=True,
              description="N.O.R.A.S. AI Discord bot token (setup_discord_bot.py)")
    set_macro(api, "{$ZABBIX.URL}", ZABBIX_FRONTEND, secret=False,
              description="Zabbix frontend URL used in alert links")
    # Severity 0 is shown as "ระบุไม่ได้" in the Zabbix frontend too (user request 2026-11-26).
    api("settings.update", {"severity_name_0": "ระบุไม่ได้"})
    # Who is pinged for severity 0 (Not classified): "@here", "<@&ROLE_ID>" or "<@USER_ID>".
    # An administrator's own value is kept; empty means no ping.
    if not api("usermacro.get", {"output": ["globalmacroid"], "globalmacro": True,
                                 "filter": {"macro": "{$NORAS.DISCORD.URGENT_MENTION}"}}):
        set_macro(api, "{$NORAS.DISCORD.URGENT_MENTION}", "@here", secret=False,
                  description="Discord ping for severity 0 (Not classified) problems; user decision 2026-11-26")

    body = {
        "name": MEDIATYPE, "type": 4, "status": 0, "script": SCRIPT, "timeout": "30s",
        "maxattempts": 5, "attempt_interval": "10s", "process_tags": 0, "show_event_menu": 0,
        "parameters": [{"name": n, "value": v} for n, v in PARAMS],
        "description": "Posts to a Discord channel as the N.O.R.A.S. AI bot (REST API, outbound HTTPS).",
        "message_templates": [{"eventsource": 0, "recovery": r, "subject": s, "message": m}
                              for r, (s, m) in TH_TEMPLATES.items()],
    }
    found = api("mediatype.get", {"output": ["mediatypeid"], "filter": {"name": MEDIATYPE}})
    if found:
        mtid = found[0]["mediatypeid"]
        api("mediatype.update", dict({k: v for k, v in body.items() if k != "type"}, mediatypeid=mtid))
    else:
        mtid = api("mediatype.create", body)["mediatypeids"][0]

    ugid = api("usergroup.get", {"output": ["usrgrpid"], "filter": {"name": "NORAS read-only"}})[0]["usrgrpid"]
    roleid = api("role.get", {"output": ["roleid"], "filter": {"name": "User role"}})[0]["roleid"]
    media = [{"mediatypeid": mtid, "sendto": channel, "active": 0, "severity": 63,
              "period": "1-7,00:00-24:00"}]
    existing = api("user.get", {"output": ["userid"], "filter": {"username": USER}})
    if existing:
        userid = existing[0]["userid"]
        api("user.update", {"userid": userid, "medias": media, "usrgrps": [{"usrgrpid": ugid}]})
    else:
        userid = api("user.create", {
            "username": USER, "name": "N.O.R.A.S.", "surname": "Discord", "roleid": roleid,
            "passwd": secrets.token_urlsafe(32), "usrgrps": [{"usrgrpid": ugid}], "medias": media,
        })["userids"][0]

    op = {"opmessage": {"default_msg": 1, "mediatypeid": mtid}, "opmessage_usr": [{"userid": userid}]}
    action = {
        "name": ACTION, "eventsource": 0, "status": 0, "esc_period": "1h",
        "filter": {"evaltype": 0, "conditions": []},
        "operations": [dict(op, operationtype=0, esc_step_from=1, esc_step_to=1)],
        "recovery_operations": [dict(op, operationtype=0)],
        "update_operations": [dict(op, operationtype=0)],
        "pause_suppressed": 1, "notify_if_canceled": 1,
    }
    act = api("action.get", {"output": ["actionid"], "filter": {"name": ACTION}})
    if act:
        api("action.update", dict({k: v for k, v in action.items() if k != "eventsource"},
                                  actionid=act[0]["actionid"]))
    else:
        api("action.create", action)

    # Severity 0 and 5: the first message comes from the action above; this one repeats it every
    # URGENT_REPEAT from step 2 on, only while nobody has acknowledged the problem.
    urgent = {
        "name": URGENT_ACTION, "eventsource": 0, "status": 0, "esc_period": URGENT_REPEAT,
        # severity = 0 OR severity = 5 (evaltype 2 = "or")
        "filter": {"evaltype": 2, "conditions": [{"conditiontype": 4, "operator": 0, "value": "0"},
                                                 {"conditiontype": 4, "operator": 0, "value": "5"}]},
        "operations": [dict(op, operationtype=0, esc_step_from=2, esc_step_to=0,
                            opconditions=[{"conditiontype": 14, "operator": 0, "value": "0"}])],
        "pause_suppressed": 1,
    }
    act = api("action.get", {"output": ["actionid"], "filter": {"name": [URGENT_ACTION, *OLD_URGENT_ACTIONS]}})
    if act:
        api("action.update", dict({k: v for k, v in urgent.items() if k != "eventsource"},
                                  actionid=act[0]["actionid"]))
    else:
        api("action.create", urgent)
    print(f"Discord ready: media type '{MEDIATYPE}', user '{USER}', action '{ACTION}'")


if __name__ == "__main__":
    main()
