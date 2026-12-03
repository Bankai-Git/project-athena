#!/usr/bin/env python3
"""Build the n8n workflow "N.O.R.A.S. · โครงสร้างโปรเจค" (noras-structure.json).

The page http://localhost:5678/webhook/noras-structure is a canvas (in Thai) that is
built from the **live** system on every request, so it always matches the project
exactly (user request 2026-11-26):

  * n8n-inventory (n8n/inventory/server.py) reads the Docker Engine read-only:
    every N.O.R.A.S. container with its compose project, state, health, restarts,
    networks and ports, plus reachability of Typhoon, Discord and the host Zabbix agent.
  * HTTP probes add a deeper check where n8n can reach the service.
  * Every container becomes a node in the frame of its compose project. A container
    that is not described below still appears ("container ใหม่"), so nothing is missed.

What cannot be read from Docker is curated here: the Thai role of each service,
its preferred place on the canvas, and the lines between services (EDGES).
Re-import after editing:  bash n8n/workflows/import.sh
"""
import json
import pathlib
import sys
import uuid

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import flowchart  # noqa: E402  (the end-to-end flowchart, ?view=flow)

HERE = pathlib.Path(__file__).resolve().parent
WORKFLOW_ID = "norasStructure01"
WEBHOOK_PATH = "noras-structure"
INVENTORY_URL = "http://n8n-inventory:8080/inventory"

# Compose projects -> canvas frames (Thai title, colour). Order = drawing order.
PROJECTS = {
    "noras-server-ubuntu-2": {"title": "กลุ่ม SERVER UBUNTU 2 — Core และแพลตฟอร์มข้อมูล", "color": "#2f6fdb"},
    "noras-server-ubuntu-1": {"title": "กลุ่ม SERVER UBUNTU 1 — AI และการวิเคราะห์", "color": "#8a4fd8"},
    "noras-n8n": {"title": "n8n — workflow อัตโนมัติ", "color": "#e8618c"},
}

# Thai role of each compose service.
SERVICES = {
    "zabbix-server": "Zabbix Server: ดึงข้อมูล SNMPv3, trigger และแจ้งเตือน",
    "zabbix-web": "หน้าเว็บ Zabbix คอนโซลจัดการหลัก",
    "zabbix-agent2": "Zabbix agent ตรวจฐานข้อมูล PostgreSQL และ Redis",
    "grafana": "แดชบอร์ด Grafana ใช้คู่กับ Zabbix",
    "prometheus": "เก็บ metric ของบริการ",
    "loki": "คลังเก็บ log ดิบ",
    "fluent-bit": "รับ Syslog แล้วส่งเข้า Loki",
    "fluent-bit-mgmt": "รับ Syslog จากสวิตช์วงจัดการ ส่งเข้า Loki และแจ้ง Core",
    "core": "N.O.R.A.S. Core: API, รับ webhook, คิววิเคราะห์, สรุปรายวัน",
    "discord-bot": "บอท Discord “N.O.R.A.S. AI” คุยกับ AI ใน #noras-chat",
    "postgres": "ฐานข้อมูลหลัก N.O.R.A.S. (Core + schema zabbix)",
    "adminer": "หน้าเว็บจัดการฐานข้อมูล",
    "oxidized": "สำรองค่าคอนฟิกอุปกรณ์เครือข่าย",
    "netbox": "NetBox ทะเบียนอุปกรณ์ (หน้าเว็บ)",
    "netbox-worker": "ตัวประมวลผลงานเบื้องหลังของ NetBox",
    "netbox-db": "ฐานข้อมูล PostgreSQL ของ NetBox",
    "redis": "คิวงานของ NetBox (Valkey)",
    "redis-cache": "แคชของ NetBox (Valkey)",
    "guacamole": "Apache Guacamole: Web CLI เข้าอุปกรณ์ผ่าน SSH บันทึกทุก session (ไม่เก็บรหัสผ่าน)",
    "guacd": "guacd ตัวกลางเชื่อมต่อ SSH ไปยังอุปกรณ์เครือข่าย",
    "hermes": "Hermes Agent วิเคราะห์ alert และเรียนรู้ช่วงกลางคืน",
    "ollama": "รันโมเดล AI ในเครื่อง gpt-oss:20b (CPU 20 threads)",
    "hermes-tools": "เครื่องมืออ่านข้อมูลแบบอ่านอย่างเดียว + ปิดบังข้อมูลลับ",
    "hermes-cache-noras": "สำเนาอ่านอย่างเดียวของ noras-postgres",
    "hermes-cache-netbox": "สำเนาอ่านอย่างเดียวของ netbox-db",
    "n8n": "n8n ระบบ workflow อัตโนมัติ (สร้างหน้านี้)",
    "n8n-inventory": "อ่านโครงสร้างจริงจาก Docker แบบอ่านอย่างเดียว",
}

# Outside Docker: keys match n8n-inventory's "outside" checks -> [name, Thai role].
OUTSIDE = {
    "typhoon": ["Typhoon API", "AI ภายนอก เขียนผลวิเคราะห์ภาษาไทย (ส่งเฉพาะข้อมูลที่ปิดบังแล้ว)"],
    "discord": ["Discord", "ช่องแจ้งผู้ดูแล #noras-notification และ #noras-chat"],
    "host-agent": ["Zabbix agent 2 (บนเครื่อง)", "ตรวจเครื่องจริง ผ่าน host.docker.internal:10050"],
}

# Categories (หมวดหมู่): each is a labelled box inside its project frame; "col" is the
# box column in that frame. A service that is in no category goes to
# "อื่น ๆ (ยังไม่จัดหมวด)" in the last column of its project.
CATEGORIES = [
    {"key": "ext-svc", "project": "__ext", "col": 0, "title": "บริการภายนอก (อินเทอร์เน็ต)", "items": ["ext:typhoon", "ext:discord"]},
    {"key": "ext-host", "project": "__ext", "col": 0, "title": "บนเครื่อง host", "items": ["ext:host-agent"]},
    {"key": "alert", "project": "noras-server-ubuntu-2", "col": 0, "title": "รับเหตุการณ์และแจ้งเตือน", "items": ["core", "discord-bot"]},
    {"key": "zabbix", "project": "noras-server-ubuntu-2", "col": 0, "title": "Zabbix (เฝ้าระวังหลัก)", "items": ["zabbix-server", "zabbix-web", "zabbix-agent2"]},
    {"key": "db", "project": "noras-server-ubuntu-2", "col": 1, "title": "ฐานข้อมูล N.O.R.A.S.", "items": ["postgres", "adminer"]},
    {"key": "metrics", "project": "noras-server-ubuntu-2", "col": 1, "title": "Metric และแดชบอร์ด", "items": ["prometheus", "grafana"]},
    {"key": "backup", "project": "noras-server-ubuntu-2", "col": 1, "title": "สำรองคอนฟิกอุปกรณ์", "items": ["oxidized"]},
    {"key": "netbox", "project": "noras-server-ubuntu-2", "col": 2, "title": "NetBox ทะเบียนอุปกรณ์", "items": ["netbox", "netbox-worker", "netbox-db", "redis", "redis-cache"]},
    {"key": "logs", "project": "noras-server-ubuntu-2", "col": 3, "title": "Log", "items": ["fluent-bit", "fluent-bit-mgmt", "loki"]},
    {"key": "access", "project": "noras-server-ubuntu-2", "col": 3, "title": "เข้าถึงอุปกรณ์ (Web CLI)", "items": ["guacamole", "guacd"]},
    {"key": "ai", "project": "noras-server-ubuntu-1", "col": 0, "title": "AI วิเคราะห์", "items": ["hermes", "hermes-tools", "ollama"]},
    {"key": "cache", "project": "noras-server-ubuntu-1", "col": 1, "title": "แคชฐานข้อมูลของ Hermes", "items": ["hermes-cache-noras", "hermes-cache-netbox"]},
    {"key": "n8n", "project": "noras-n8n", "col": 0, "title": "ผังโครงสร้าง", "items": ["n8n", "n8n-inventory"]},
]

# Lines: [from, to, Thai label, kind]. Outside nodes are "ext:<key>".
# kind: flow (ลำดับ alert), data, repl (replication), mon (การตรวจ), probe (n8n ตรวจ)
EDGES = [
    ["zabbix-server", "core", "1 webhook", "flow"],
    ["core", "hermes-tools", "2 เก็บ+ปิดบังข้อมูล", "flow"],
    ["core", "hermes", "2 ตรวจทาน", "flow"],
    ["core", "ext:typhoon", "3 เขียนผลภาษาไทย", "flow"],
    ["core", "zabbix-web", "4 บันทึกผลใน Zabbix", "flow"],
    ["zabbix-server", "ext:discord", "5 แจ้งผู้ดูแล", "flow"],
    ["core", "postgres", "", "data"],
    ["zabbix-server", "postgres", "schema zabbix", "data"],
    ["zabbix-web", "postgres", "", "data"],
    ["grafana", "postgres", "อ่านอย่างเดียว", "data"],
    ["discord-bot", "postgres", "", "data"],
    ["discord-bot", "ext:discord", "แชต", "data"],
    ["discord-bot", "ext:typhoon", "AI แชต", "data"],
    ["adminer", "postgres", "", "data"],
    ["adminer", "netbox-db", "", "data"],
    ["netbox", "netbox-db", "", "data"],
    ["netbox", "redis", "", "data"],
    ["netbox", "redis-cache", "", "data"],
    ["netbox-worker", "netbox-db", "", "data"],
    ["netbox-worker", "redis", "", "data"],
    ["fluent-bit", "loki", "log", "data"],
    ["fluent-bit-mgmt", "loki", "log สวิตช์", "data"],
    ["fluent-bit-mgmt", "core", "เหตุการณ์ลิงก์/syslog", "data"],
    ["grafana", "loki", "", "data"],
    ["grafana", "prometheus", "", "data"],
    ["hermes", "ollama", "gpt-oss", "data"],
    ["hermes", "hermes-cache-noras", "อ่าน", "data"],
    ["hermes", "hermes-cache-netbox", "อ่าน", "data"],
    ["hermes", "postgres", "เขียน", "data"],
    ["hermes-tools", "hermes-cache-noras", "", "data"],
    ["hermes-tools", "hermes-cache-netbox", "", "data"],
    ["hermes-tools", "loki", "", "data"],
    ["n8n", "n8n-inventory", "อ่านโครงสร้าง", "data"],
    ["guacamole", "guacd", "SSH", "data"],
    ["guacamole", "postgres", "schema guacamole", "data"],
    ["postgres", "hermes-cache-noras", "replication", "repl"],
    ["netbox-db", "hermes-cache-netbox", "replication", "repl"],
    ["zabbix-server", "zabbix-agent2", "", "mon"],
    ["zabbix-agent2", "postgres", "", "mon"],
    ["zabbix-agent2", "netbox-db", "", "mon"],
    ["zabbix-agent2", "redis", "", "mon"],
    ["zabbix-server", "ext:host-agent", "agent", "mon"],
    ["zabbix-server", "hermes", "ตรวจ HTTP", "mon"],
    ["zabbix-server", "guacamole", "ตรวจ HTTP", "mon"],
    ["prometheus", "loki", "scrape", "mon"],
    ["prometheus", "fluent-bit", "scrape", "mon"],
    ["n8n", "core", "ตรวจ", "probe"],
    ["n8n", "hermes", "ตรวจ", "probe"],
    ["n8n", "hermes-tools", "ตรวจ", "probe"],
]

FLOW = [
    "Zabbix พบปัญหาแล้วส่ง webhook ถึง Core",
    "ระดับ Warning ขึ้นไป: hermes-tools เก็บและปิดบังข้อมูล แล้ว Hermes ตรวจทาน",
    "AI ภายนอก (Typhoon) เขียนผลวิเคราะห์ภาษาไทย ถ้าล้มเหลว Hermes วิเคราะห์เองในเครื่อง",
    "Core เก็บผลใน alert_analyses และบันทึกลงปัญหาใน Zabbix",
    "Zabbix แจ้งผู้ดูแลทาง Discord",
]

# Deeper HTTP checks, by compose service (n8n reaches these over noras_link /
# noras_observability). Everything else is read from Docker state + healthcheck.
PROBES = [
    ("hermes", "ตรวจ · Hermes", "http://hermes:8642/health"),
    ("hermes-tools", "ตรวจ · hermes-tools", "http://hermes-tools:8650/health"),
    ("core", "ตรวจ · Core", "http://core:8000/health"),
    ("zabbix-web", "ตรวจ · Zabbix web", "http://zabbix-web:8080/"),
    ("netbox", "ตรวจ · NetBox", "http://netbox:8080/login/"),
    ("loki", "ตรวจ · Loki", "http://loki:3100/ready"),
    ("fluent-bit", "ตรวจ · Fluent Bit", "http://fluent-bit:2020/"),
    ("prometheus", "ตรวจ · Prometheus", "http://prometheus:9090/-/healthy"),
    ("grafana", "ตรวจ · Grafana", "http://grafana:3000/api/health"),
    ("oxidized", "ตรวจ · Oxidized", "http://oxidized:8888/"),
]

INVENTORY_NODE = "อ่านโครงสร้างจาก Docker"
WEBHOOK_NODE = "เปิดหน้าโครงสร้าง"

BUILD_PAGE_JS = r"""
const PROJECTS = __PROJECTS__;
const SERVICES = __SERVICES__;
const CATEGORIES = __CATEGORIES__;
const OUTSIDE = __OUTSIDE__;
const EDGES = __EDGES__;
const FLOW = __FLOW__;
const PROBES = __PROBES__;
const INVENTORY_NODE = __INVENTORY_NODE__;
const WEBHOOK_NODE = __WEBHOOK_NODE__;
const FLOWCHART = __FLOWCHART__;
// Card and box sizes (canvas units). Large on purpose: readable at 100 %.
const W = 320, H = 112, GAP = 72, CAT_PAD = 24, CAT_HEAD = 46, FRAME_HEAD = 62, FRAME_PAD = 30, COL_GAP = 200;

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const cut = (s, n) => (String(s).length > n ? String(s).slice(0, n - 1) + '…' : String(s));
const now = new Date();
const nowText = now.toLocaleString('th-TH', { timeZone: 'Asia/Bangkok' });

let view = 'canvas';
try { view = ($(WEBHOOK_NODE).first().json.query || {}).view || 'canvas'; } catch (e) {}

// ?view=flow: the end-to-end flowchart (static, drawn by n8n/workflows/flowchart.py).
if (view === 'flow') {
  const css = `:root{--bg:#f4f5f8;--card:#fff;--fg:#1d2330;--mute:#5d6676;--line:#c9ced6;--t:#e6f4ea;--tb:#1a7f37;--p:#fff;--pb:#2f6fdb;--d:#fdf3e1;--db:#b7791f;--io:#eef2ff;--iob:#6a5acd;--s:#e8f6f4;--sb:#0e9384;--doc:#fdecef;--docb:#e8618c;--fl:#3d4655}
@media (prefers-color-scheme:dark){:root{--bg:#121519;--card:#1d2129;--fg:#e6e9ef;--mute:#9aa3b2;--line:#2e3440;--t:#15301d;--tb:#4cc46a;--p:#1d2129;--pb:#5b8def;--d:#33270f;--db:#e0a84a;--io:#23234a;--iob:#9b8cff;--s:#0f2d2a;--sb:#3cc9b5;--doc:#3a1724;--docb:#ff7aa5;--fl:#aeb6c4}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,"Noto Sans Thai",sans-serif}
header{position:sticky;top:0;z-index:2;display:flex;flex-wrap:wrap;gap:10px;align-items:center;padding:10px 16px;background:var(--card);border-bottom:1px solid var(--line)}
header h1{font-size:17px;margin:0}header a{margin-left:auto;font-size:14px;border:1px solid var(--line);border-radius:8px;padding:4px 12px;color:var(--fg);text-decoration:none}
.rules{max-width:1780px;margin:12px auto 0;padding:0 16px;color:var(--mute);font-size:14px}
.wrap{max-width:1780px;margin:0 auto;padding:8px 16px 40px;overflow-x:auto}svg{width:100%;min-width:1100px;height:auto;display:block}
.s{stroke-width:2.2}.s-t{fill:var(--t);stroke:var(--tb)}.s-p{fill:var(--p);stroke:var(--pb)}.s-d{fill:var(--d);stroke:var(--db)}.s-io{fill:var(--io);stroke:var(--iob)}
.s-db{fill:var(--s);stroke:var(--sb)}.s-db2{fill:none;stroke:var(--sb);stroke-width:2.2}.s-doc{fill:var(--doc);stroke:var(--docb)}.s-c{fill:var(--card);stroke:var(--fl)}
.tx{fill:var(--fg);font-size:16px}.td{font-weight:700;font-size:15.5px}.tc{fill:var(--fg);font-size:20px;font-weight:800}
.f path{fill:none;stroke:var(--fl);stroke-width:2.2}.fa{fill:var(--fl)}.j{fill:var(--fl)}
.yl{fill:var(--fg);font-size:14.5px;font-weight:700}.h1{fill:var(--fg);font-size:26px;font-weight:800}.lg{fill:var(--fg);font-size:15px}.lgb{fill:var(--card);stroke:var(--line)}`;
  const html = `<!doctype html><html lang="th"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>NORAS Flowchart</title><style>${css}</style></head><body>
<header><h1>N.O.R.A.S. · ผังขั้นตอนการทำงาน (Flowchart)</h1><a href="?view=canvas">กลับไปหน้าผังโครงสร้าง</a></header>
<p class="rules">อ่านจากบนลงล่าง · มีจุดเริ่มจุดเดียว · ทุกการตัดสินใจ (รูปข้าวหลามตัด) มีทางออก 2 ทาง “ใช่ / ไม่ใช่” · เส้นไม่ตัดกัน ใช้จุดเชื่อม A และ B แทน · จุดกลมทึบคือจุดที่เส้นมารวมกัน</p>
<div class="wrap">${FLOWCHART}</div></body></html>`;
  return [{ json: { html, ctype: 'text/html; charset=utf-8' } }];
}

// ---- live inventory from Docker ----
let inv = null, invError = '';
try {
  const r = $(INVENTORY_NODE).first().json;
  const raw = r.data ?? r.body ?? '';
  const d = typeof raw === 'string' ? JSON.parse(raw) : raw;
  if (r.statusCode !== 200 || !d || d.error) throw new Error(d && d.error ? d.error : `HTTP ${r.statusCode}`);
  inv = d;
} catch (e) { invError = String(e.message || e); }
const containers = inv ? inv.containers : [];
const outside = Object.fromEntries((inv ? inv.outside : []).map((o) => [o.key, o]));

// ---- HTTP probes ----
const probe = {};
for (const [svc, node] of PROBES) {
  let r;
  try { r = $(node).first().json; } catch (e) { r = {}; }
  const code = r.statusCode;
  const ok = typeof code === 'number' && code >= 200 && code < 400;
  let extra = '';
  if (svc === 'core' && ok) {
    try { const b = JSON.parse(r.data ?? r.body ?? '{}'); extra = b.database === 'ok' ? ' · ฐานข้อมูล ok' : ' · ฐานข้อมูลผิดปกติ'; if (b.database !== 'ok') probe.core_db_bad = true; } catch (e) {}
  }
  probe[svc] = { ok, text: ok ? `HTTP ${code}${extra}` : (code ? `HTTP ${code} ผิดปกติ` : 'ติดต่อทาง HTTP ไม่ได้') };
}

function since(iso) {
  const t = Date.parse(iso || '');
  if (!t || t < 0) return '';
  let m = Math.max(0, Math.round((now - t) / 60000));
  const d = Math.floor(m / 1440); m -= d * 1440; const h = Math.floor(m / 60); m -= h * 60;
  return 'เปิดมา ' + (d ? `${d} วัน ` : '') + (h ? `${h} ชม. ` : '') + `${m} นาที`;
}
const STATE_TH = { running: 'กำลังทำงาน', exited: 'หยุดทำงาน', restarting: 'กำลังรีสตาร์ต', paused: 'หยุดชั่วคราว', created: 'สร้างแล้วแต่ยังไม่เริ่ม', dead: 'ตาย', removing: 'กำลังลบ' };
const HEALTH_TH = { healthy: 'ตรวจสุขภาพผ่าน', unhealthy: 'ตรวจสุขภาพไม่ผ่าน', starting: 'กำลังตรวจสุขภาพ' };

// Status of one container from Docker + probe. k: ok | warn | bad
function containerStatus(c) {
  const parts = [STATE_TH[c.state] || c.state];
  let k = c.state === 'running' ? 'ok' : 'bad';
  if (c.state === 'restarting') k = 'warn';
  if (c.health) { parts.push(HEALTH_TH[c.health] || c.health); if (c.health === 'unhealthy') k = 'bad'; else if (c.health === 'starting' && k === 'ok') k = 'warn'; }
  else if (c.state === 'running') parts.push('ไม่มี healthcheck');
  const p = probe[c.service];
  if (p && c.state === 'running') { parts.push(p.text); if (!p.ok) k = 'bad'; }
  if (c.service === 'postgres' && probe.core && probe.core.ok) parts.push(probe.core_db_bad ? 'Core ใช้ฐานข้อมูลไม่ได้' : 'Core ใช้ฐานข้อมูลได้');
  if (c.service === 'postgres' && probe.core_db_bad) k = 'bad';
  if (c.state === 'running') parts.push(since(c.started_at));
  else if (c.exit_code !== null && c.exit_code !== undefined) parts.push(`exit ${c.exit_code}`);
  if (c.restarts) { parts.push(`รีสตาร์ต ${c.restarts} ครั้ง`); if (c.restarts > 3 && k === 'ok') k = 'warn'; }
  if (c.oom_killed) { parts.push('หน่วยความจำไม่พอ (OOM)'); k = 'bad'; }
  return { k, text: parts.filter(Boolean).join(' · ') };
}

// ---- nodes ----
const nodes = {};
for (const c of containers) {
  nodes[c.service] = {
    id: c.service, name: c.service, container: c.name, project: c.project,
    role: SERVICES[c.service] || 'container ใหม่ ยังไม่มีคำอธิบาย (เพิ่มใน build_noras_structure.py)',
    image: c.image, nets: c.networks.join(', '),
    ports: c.ports.length ? c.ports.join(', ') : 'ไม่มี', st: containerStatus(c),
  };
}
for (const [key, [name, role]] of Object.entries(OUTSIDE)) {
  const o = outside[key];
  nodes['ext:' + key] = {
    id: 'ext:' + key, name, container: '—', project: '__ext', role, image: '—',
    nets: key === 'host-agent' ? 'เครื่อง host (loopback)' : 'อินเทอร์เน็ต (HTTPS)', ports: key === 'host-agent' ? '127.0.0.1:10050' : '—',
    st: o ? { k: o.ok ? 'ok' : 'bad', text: o.detail + (o.ms != null ? ` · ${o.ms} ms` : '') } : { k: 'bad', text: 'อ่านค่าไม่ได้' },
  };
}
const all = Object.values(nodes);
const cnt = { ok: 0, warn: 0, bad: 0 };
for (const n of all) cnt[n.st.k]++;

// ?view=status: JSON for the auto-refresh (recolour without reload).
if (view === 'status') {
  const out = { time: nowText, cnt, total: all.length, ids: all.map((n) => n.id).sort().join(','), error: invError, nodes: {} };
  for (const n of all) out.nodes[n.id] = n.st;
  return [{ json: { html: JSON.stringify(out), ctype: 'application/json; charset=utf-8' } }];
}

// ---- categories (หมวดหมู่): every node lands in exactly one ----
const cats = [];
const taken = new Set();
for (const c of CATEGORIES) {
  const items = c.items.filter((id) => nodes[id] && !taken.has(id) && nodes[id].project === c.project);
  items.forEach((id) => taken.add(id));
  if (items.length) cats.push({ ...c, items });
}
const projectKeys = ['__ext', ...Object.keys(PROJECTS)];
for (const n of all) if (!projectKeys.includes(n.project)) projectKeys.push(n.project);
for (const p of projectKeys) {
  const rest = all.filter((n) => n.project === p && !taken.has(n.id)).map((n) => n.id);
  if (!rest.length) continue;
  const lastCol = Math.max(0, ...cats.filter((c) => c.project === p).map((c) => c.col));
  const hasAny = cats.some((c) => c.project === p);
  cats.push({ key: 'other-' + p, project: p, col: hasAny ? lastCol + 1 : 0, title: 'อื่น ๆ (ยังไม่จัดหมวด)', items: rest });
  rest.forEach((id) => taken.add(id));
}

// ---- layout: project frame -> columns of category boxes -> cards ----
const CAT_W = W + CAT_PAD * 2;
const frames = [];
function layoutFrame(p, title, color, x, y, dashed) {
  const list = cats.filter((c) => c.project === p);
  if (!list.length) return null;
  const cols = Math.max(...list.map((c) => c.col)) + 1;
  let bottom = y + FRAME_HEAD;
  for (let col = 0; col < cols; col++) {
    let cy = y + FRAME_HEAD;
    const cx = x + FRAME_PAD + col * (CAT_W + COL_GAP);
    for (const c of list.filter((c) => c.col === col)) {
      c.x = cx; c.y = cy; c.w = CAT_W; c.h = CAT_HEAD + c.items.length * (H + GAP) - GAP + CAT_PAD;
      c.color = color; c.frame = title;
      c.items.forEach((id, i) => { const n = nodes[id]; n.x = cx + CAT_PAD; n.y = cy + CAT_HEAD + i * (H + GAP); n.color = color; n.group = title; n.cat = c.title; });
      cy += c.h + COL_GAP;
    }
    bottom = Math.max(bottom, cy - COL_GAP);
  }
  const f = { key: p, title, color, x, y, w: FRAME_PAD * 2 + cols * CAT_W + (cols - 1) * COL_GAP, h: bottom - y + FRAME_PAD, dashed,
              count: list.reduce((a, c) => a + c.items.length, 0) };
  frames.push(f); return f;
}
const ext = layoutFrame('__ext', 'นอก Docker / อินเทอร์เน็ต', '#8b95a5', 20, 90, true);
const extRight = ext ? ext.x + ext.w : 20;
const dockerKeys = projectKeys.filter((p) => p !== '__ext');
const big = layoutFrame(dockerKeys[0], (PROJECTS[dockerKeys[0]] || {}).title || dockerKeys[0], (PROJECTS[dockerKeys[0]] || {}).color || '#5b8a3c', extRight + 140, 90, false);
let rx = big ? big.x + big.w + 140 : extRight + 140, ry = 90;
for (const p of dockerKeys.slice(1)) {
  const cfg = PROJECTS[p] || { title: `${p} (กลุ่มใหม่)`, color: '#5b8a3c' };
  const f = layoutFrame(p, cfg.title, cfg.color, rx, ry, false);
  if (f) ry = f.y + f.h + 110;
}
const docker = frames.filter((f) => !f.dashed);
const hx = Math.min(...docker.map((f) => f.x)) - 18, hy = 30;
const hw = Math.max(...docker.map((f) => f.x + f.w)) + 18 - hx, hh = Math.max(...docker.map((f) => f.y + f.h)) + 18 - hy;
const CANVAS_W = hx + hw + 30, CANVAS_H = Math.max(hy + hh, ext ? ext.y + ext.h : 0) + 30;

// ---- networks (live) ----
const nets = {};
for (const c of containers) for (const net of c.networks) (nets[net] = nets[net] || []).push(c.service);

const CSS = `
:root{--bg:#f4f5f8;--dot:#d3d7de;--card:#fff;--fg:#1d2330;--mute:#5d6676;--line:#e2e5ea;--edge:#9aa3b2;
--ok:#1a7f37;--okbg:#e6f4ea;--bad:#d92d20;--badbg:#fdecea;--warn:#b7791f;--warnbg:#fdf3e1;--flow:#e8618c;--repl:#0e9384;--mon:#7a8394;--probe:#e8618c}
@media (prefers-color-scheme:dark){:root{--bg:#121519;--dot:#2a2f38;--card:#1d2129;--fg:#e6e9ef;--mute:#9aa3b2;--line:#2e3440;--edge:#5d6676;
--ok:#4cc46a;--okbg:#15301d;--bad:#f07167;--badbg:#3a1714;--warn:#e0a84a;--warnbg:#33270f;--flow:#ff7aa5;--repl:#3cc9b5;--mon:#8b95a5;--probe:#ff7aa5}}
*{box-sizing:border-box}html,body{margin:0;height:100%}body{background:var(--bg);color:var(--fg);font:14px/1.45 system-ui,"Noto Sans Thai",sans-serif}
code{font-size:12.5px}`;
const head = (title) => `<!doctype html><html lang="th"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>${title}</title>`;
const errBanner = invError ? `<div class="err">อ่านโครงสร้างจาก Docker ไม่ได้: ${esc(invError)}</div>` : '';

// ---- orthogonal edge routing, like a workflow editor ----
// A* on a grid: lines turn at right angles, keep MARGIN away from every card and text
// label, never run along a line that is already there (they may only cross it at a right
// angle), and labels are placed where no card, label or earlier line is.
const G = 12, MARGIN = 20, STUB = 40, LANE_PEN = 4000, CROSS_PEN = 6, BEND_PEN = 8;
const gx0 = -240, gy0 = -120;
const GW = Math.ceil((CANVAS_W + 480) / G), GH = Math.ceil((CANVAS_H + 360) / G);
const blocked = new Uint8Array(GW * GH), useH = new Uint8Array(GW * GH), useV = new Uint8Array(GW * GH), labelMask = new Uint8Array(GW * GH);
const LABEL_PEN = 300;  // a line may pass a label only if there is no other way
const ci = (x) => Math.round((x - gx0) / G), cj = (y) => Math.round((y - gy0) / G);
const cx = (i) => gx0 + i * G, cy = (j) => gy0 + j * G;
function blockRect(x, y, w, h, m, arr = blocked) {
  for (let j = Math.max(0, cj(y - m)); j <= Math.min(GH - 1, cj(y + h + m)); j++)
    for (let i = Math.max(0, ci(x - m)); i <= Math.min(GW - 1, ci(x + w + m)); i++) arr[j * GW + i] = 1;
}
function rectFree(x, y, w, h) {
  for (let j = Math.max(0, cj(y)); j <= Math.min(GH - 1, cj(y + h)); j++)
    for (let i = Math.max(0, ci(x)); i <= Math.min(GW - 1, ci(x + w)); i++) {
      const k = j * GW + i; if (blocked[k] || useH[k] || useV[k] || labelMask[k]) return false;
    }
  return true;
}
for (const n of all) blockRect(n.x, n.y, W, H, MARGIN);
for (const c of cats) blockRect(c.x + 8, c.y + 6, Math.min(c.w - 16, [...c.title].length * 11 + 150), CAT_HEAD - 14, 2);
for (const f of frames) blockRect(f.x + 10, f.y + 8, Math.min(f.w - 20, [...f.title].length * 14 + 120), FRAME_HEAD - 22, 2);
blockRect(hx + 10, hy + 8, 760, 40, 2);

// Ports: each line gets its own row on the card side it uses.
function sides(a, b) {
  const A = nodes[a], B = nodes[b];
  if (Math.abs(A.x - B.x) < W) return ['R', 'R'];
  return B.x > A.x ? ['R', 'L'] : ['L', 'R'];
}
const ORDER = { flow: 0, repl: 1, data: 2, mon: 3, probe: 4 };
const edgeList = EDGES.filter(([a, b]) => nodes[a] && nodes[b]).map(([a, b, label, kind], idx) => ({ a, b, label, kind, idx, sd: sides(a, b) }))
  .sort((p, q) => ORDER[p.kind] - ORDER[q.kind] || p.idx - q.idx);
const portUse = {};
for (const e of edgeList) {
  for (const [end, id, side, other] of [['s', e.a, e.sd[0], e.b], ['t', e.b, e.sd[1], e.a]]) {
    (portUse[id + side] = portUse[id + side] || []).push({ e, end, oy: nodes[other].y });
  }
}
const ROWS = Math.floor((H - 24) / G) + 1;
for (const list of Object.values(portUse)) {
  list.sort((p, q) => p.oy - q.oy);
  list.forEach((u, k) => {
    const n = nodes[u.end === 's' ? u.e.a : u.e.b];
    const rowsAvail = Math.min(ROWS, Math.max(list.length, 1));
    const step = list.length > 1 ? Math.max(1, Math.floor((ROWS - 1) / (list.length - 1))) : 0;
    let row = list.length > 1 ? Math.min(ROWS - 1, k * step) : Math.floor((ROWS - 1) / 2);
    if (list.length > ROWS) row = k % ROWS;  // more lines than rows: rows are reused
    u.e[u.end + 'y'] = cy(cj(n.y + 12) + row);
    // ports nearer the middle exit further out, so the exits nest instead of crossing
    u.e[u.end + 'stub'] = STUB + Math.floor((list.length - 1 - Math.abs(2 * k - (list.length - 1))) / 2) * G * 2;
  });
}
// Reserve every stub (card side -> first turn) so no other line runs along or across it.
const stubCells = [];
function stubOf(e, end) {
  const n = nodes[end === 's' ? e.a : e.b], side = e.sd[end === 's' ? 0 : 1];
  const x0 = side === 'R' ? n.x + W : n.x, dir = side === 'R' ? 1 : -1, y = e[end + 'y'];
  return { x0, x1: x0 + dir * e[end + 'stub'], y };
}


// Binary heap for A*.
function Heap() { this.a = []; }
Heap.prototype.push = function (p, v) { const a = this.a; a.push([p, v]); let i = a.length - 1; while (i) { const j = (i - 1) >> 1; if (a[j][0] <= a[i][0]) break; [a[i], a[j]] = [a[j], a[i]]; i = j; } };
Heap.prototype.pop = function () { const a = this.a, top = a[0], last = a.pop(); if (a.length) { a[0] = last; let i = 0; for (;;) { let l = 2 * i + 1, r = l + 1, m = i; if (l < a.length && a[l][0] < a[m][0]) m = l; if (r < a.length && a[r][0] < a[m][0]) m = r; if (m === i) break; [a[i], a[m]] = [a[m], a[i]]; i = m; } } return top[1]; };
const DX = [1, 0, -1, 0], DY = [0, 1, 0, -1];
const HW = 1.6;  // weighted A*: a little less optimal, much faster
function astar(si, sj, ti, tj, sdir, tdir) {
  const N = GW * GH, best = new Float64Array(N * 4).fill(Infinity), prev = new Int32Array(N * 4).fill(-1);
  const h = new Heap();
  const start = (sj * GW + si) * 4 + sdir;
  best[start] = 0; h.push(HW * (Math.abs(ti - si) + Math.abs(tj - sj)), start);
  let pops = 0;
  while (h.a.length) {
    const st = h.pop(), cell = st >> 2, d = st & 3, i = cell % GW, j = (cell / GW) | 0, g = best[st];
    if (i === ti && j === tj && d === tdir) {
      const pts = []; let x = st;
      while (x !== -1) { const c = x >> 2; pts.push([c % GW, (c / GW) | 0]); x = prev[x]; }
      return pts.reverse();
    }
    if (++pops > 3000000) break;
    for (let nd = 0; nd < 4; nd++) {
      if (nd === ((d + 2) & 3)) continue;
      const ni = i + DX[nd], nj = j + DY[nd];
      if (ni < 0 || nj < 0 || ni >= GW || nj >= GH) continue;
      const nc = nj * GW + ni;
      if (blocked[nc] && !(ni === ti && nj === tj)) continue;
      let cost = 1 + (nd !== d ? BEND_PEN : 0) + (labelMask[nc] ? LABEL_PEN : 0);
      const horiz = nd === 0 || nd === 2;
      if (horiz ? useH[nc] : useV[nc]) cost += LANE_PEN;      // would run on top of a line
      else if (horiz ? useV[nc] : useH[nc]) cost += CROSS_PEN; // crossing at a right angle
      const ns = nc * 4 + nd, ng = g + cost;
      if (ng < best[ns]) { best[ns] = ng; prev[ns] = st; h.push(ng + HW * (Math.abs(ti - ni) + Math.abs(tj - nj)), ns); }
    }
  }
  return null;
}
// Collapse grid cells to corner points.
function corners(cells) {
  const pts = cells.map(([i, j]) => [cx(i), cy(j)]);
  const out = [pts[0]];
  for (let k = 1; k < pts.length - 1; k++) {
    const [a, b, c] = [out[out.length - 1], pts[k], pts[k + 1]];
    if (!((a[0] === b[0] && b[0] === c[0]) || (a[1] === b[1] && b[1] === c[1]))) out.push(b);
  }
  out.push(pts[pts.length - 1]);
  return out;
}
function rounded(pts, r = 10) {
  let d = `M${pts[0][0]},${pts[0][1]}`;
  for (let k = 1; k < pts.length - 1; k++) {
    const [p, q, n] = [pts[k - 1], pts[k], pts[k + 1]];
    const l1 = Math.hypot(q[0] - p[0], q[1] - p[1]), l2 = Math.hypot(n[0] - q[0], n[1] - q[1]);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    const a = [q[0] - (q[0] - p[0]) / l1 * rr, q[1] - (q[1] - p[1]) / l1 * rr];
    const b = [q[0] + (n[0] - q[0]) / l2 * rr, q[1] + (n[1] - q[1]) / l2 * rr];
    d += ` L${a[0]},${a[1]} Q${q[0]},${q[1]} ${b[0]},${b[1]}`;
  }
  const z = pts[pts.length - 1];
  return d + ` L${z[0]},${z[1]}`;
}
function markLine(pts) {
  for (let k = 0; k < pts.length - 1; k++) {
    const [x1, y1] = pts[k], [x2, y2] = pts[k + 1];
    if (y1 === y2) for (let i = Math.min(ci(x1), ci(x2)); i <= Math.max(ci(x1), ci(x2)); i++) useH[cj(y1) * GW + i] = 1;
    else for (let j = Math.min(cj(y1), cj(y2)); j <= Math.max(cj(y1), cj(y2)); j++) useV[j * GW + ci(x1)] = 1;
  }
}
const labelW = (e) => e.kind === 'flow' ? [...e.label].length * 8.2 + 18 : [...e.label].length * 7.4 + 12;
function placeLabel(e, pts) {
  if (!e.label) return null;
  const w = labelW(e), h = 26, segs = [];
  for (let k = 0; k < pts.length - 1; k++) {
    const [x1, y1] = pts[k], [x2, y2] = pts[k + 1];
    segs.push({ x1, y1, x2, y2, len: Math.abs(x2 - x1) + Math.abs(y2 - y1), hz: y1 === y2 });
  }
  segs.sort((p, q) => (q.hz - p.hz) || (q.len - p.len));
  for (const sg of segs) {
    const steps = Math.max(1, Math.floor(sg.len / G));
    for (let t = 0; t <= steps; t++) {
      const f = 0.5 + (t % 2 ? 1 : -1) * Math.ceil(t / 2) / (steps + 1);
      if (f < 0.1 || f > 0.9) continue;
      const mx = sg.x1 + (sg.x2 - sg.x1) * f, my = sg.y1 + (sg.y2 - sg.y1) * f;
      // the label sits on its own line; the rest of the box must be free
      const cands = sg.hz ? [[mx - w / 2, my - h - 9], [mx - w / 2, my + 9]] : [[mx + 10, my - h / 2], [mx - w - 10, my - h / 2]];
      for (const [x, y] of cands) if (rectFree(x, y, w, h)) { blockRect(x, y, w, h, 6, labelMask); return { x, y, w, h }; }
    }
  }
  if (e.kind !== 'flow') return null;
  // a flow step number must always show: longest horizontal segment, clear of cards
  const sg = segs.find((q) => q.hz) || segs[0];
  const x = (sg.x1 + sg.x2) / 2 - w / 2, y = sg.y1 - h - 9;
  blockRect(x, y, w, h, 6, labelMask);
  return { x, y, w, h };
}
for (const e of edgeList) for (const end of ['s', 't']) {
  const st = stubOf(e, end);
  // other lines may cross a stub at a right angle but never run along it
  for (let i = Math.min(ci(st.x0), ci(st.x1)); i <= Math.max(ci(st.x0), ci(st.x1)); i++) useH[cj(st.y) * GW + i] = 1;
}
// Routes depend only on the structure (which nodes, where, which lines), not on status,
// so they are cached in the workflow's static data and recomputed only when it changes.
let ROUTES = [];
let routeCache = null;
try { routeCache = $getWorkflowStaticData('global'); } catch (e) {}
const routeKey = JSON.stringify([all.map((n) => [n.id, n.x, n.y]), EDGES, CANVAS_W, CANVAS_H, 'r4']);
if (view === 'table') {
  // the table view does not draw lines
} else if (routeCache && routeCache.routeKey === routeKey && Array.isArray(routeCache.routes)) {
  ROUTES = routeCache.routes;
} else for (const e of edgeList) {
  const A = nodes[e.a], B = nodes[e.b];
  const sx = e.sd[0] === 'R' ? A.x + W : A.x, tx = e.sd[1] === 'R' ? B.x + W : B.x;
  const sOut = (e.sd[0] === 'R' ? 1 : -1) * e.sstub, tOut = (e.sd[1] === 'R' ? 1 : -1) * e.tstub;
  const si = ci(sx + sOut), sj = cj(e.sy), ti = ci(tx + tOut), tj = cj(e.ty);
  const sdir = e.sd[0] === 'R' ? 0 : 2, tdir = e.sd[1] === 'R' ? 2 : 0;  // arrive moving toward the card
  const cells = astar(si, sj, ti, tj, sdir, tdir);
  let pts;
  if (cells) pts = [[sx, e.sy], ...corners(cells), [tx, e.ty]];
  else pts = [[sx, e.sy], [cx(si), e.sy], [cx(ti), e.ty], [tx, e.ty]];
  pts = pts.filter((p, k) => k === 0 || p[0] !== pts[k - 1][0] || p[1] !== pts[k - 1][1]);
  markLine(pts);
  const lab = placeLabel(e, pts);
  ROUTES.push({ a: e.a, b: e.b, label: e.label, kind: e.kind, d: rounded(pts), lab, ok: !!cells });
}
if (routeCache && view !== 'table' && routeCache.routeKey !== routeKey) { routeCache.routeKey = routeKey; routeCache.routes = ROUTES; }

// Wrap text into at most `lines` lines of about `n` characters (Thai has few spaces).
function wrap(text, n, lines) {
  const words = String(text).split(' '), out = [];
  let cur = '';
  for (const w of words) {
    if ((cur + ' ' + w).trim().length <= n) { cur = (cur + ' ' + w).trim(); continue; }
    if (cur) out.push(cur);
    cur = w;
    while (cur.length > n) { out.push(cur.slice(0, n)); cur = cur.slice(n); }
  }
  if (cur) out.push(cur);
  if (out.length > lines) { out.length = lines; out[lines - 1] = cut(out[lines - 1], n - 1) + '…'; }
  return out;
}
function catSummary(ks) {
  const bad = ks.filter((k) => k === 'bad').length, warn = ks.filter((k) => k === 'warn').length;
  return bad ? `● ผิดปกติ ${bad}/${ks.length}` : warn ? `● เฝ้าระวัง ${warn}/${ks.length}` : `● ปกติ ${ks.length}/${ks.length}`;
}

function canvasPage() {
  const frameSvg = [{ x: hx, y: hy, w: hw, h: hh, color: '#8b95a5', dashed: true, title: 'เครื่อง N.O.R.A.S. · VM ของ Docker Desktop (desktop-linux)', host: true }, ...frames].map((f) => `
    <g class="frame${f.dashed ? ' dashed' : ''}">
      <rect x="${f.x}" y="${f.y}" width="${f.w}" height="${f.h}" rx="14" style="--fc:${f.color}"/>
      <text x="${f.x + 20}" y="${f.y + 38}" style="fill:${f.color}">${esc(f.title)}${f.host ? '' : ` · ${f.count} รายการ`}</text>
    </g>`).join('') + cats.map((c) => {
      const ks = c.items.map((id) => nodes[id].st.k);
      return `
    <g class="cat" data-items="${esc(c.items.join(','))}">
      <rect x="${c.x}" y="${c.y}" width="${c.w}" height="${c.h}" rx="12" style="--fc:${c.color}"/>
      <text class="ct" x="${c.x + 16}" y="${c.y + 30}">${esc(c.title)}</text>
      <text class="cs" x="${c.x + c.w - 16}" y="${c.y + 30}" text-anchor="end">${catSummary(ks)}</text>
    </g>`; }).join('');
  const edges = ROUTES.map((r) => {
    const l = r.lab;
    const lab = l ? (r.kind === 'flow'
      ? `<g class="lab"><rect x="${l.x}" y="${l.y}" width="${l.w}" height="${l.h}" rx="13"/><text x="${l.x + l.w / 2}" y="${l.y + 18}" text-anchor="middle">${esc(r.label)}</text></g>`
      : `<g class="lab2"><rect x="${l.x}" y="${l.y}" width="${l.w}" height="${l.h}" rx="6"/><text x="${l.x + l.w / 2}" y="${l.y + 18}" text-anchor="middle">${esc(r.label)}</text></g>`) : '';
    return `<g class="e e-${r.kind}" data-a="${esc(r.a)}" data-b="${esc(r.b)}" data-routed="${r.ok ? 1 : 0}"><path d="${r.d}" marker-end="url(#a-${r.kind})"/>${lab}</g>`;
  }).join('');
  const cards = all.map((n) => `
    <g class="node st-${n.st.k}" transform="translate(${n.x},${n.y})" tabindex="0" data-id="${esc(n.id)}"
       data-name="${esc(n.name)}" data-cat="${esc(n.cat)}" data-container="${esc(n.container)}" data-group="${esc(n.group)}" data-role="${esc(n.role)}" data-image="${esc(n.image)}" data-nets="${esc(n.nets)}" data-ports="${esc(n.ports)}" data-status="${esc(n.st.text)}">
      <title>${esc(n.name)} — ${esc(n.st.text)}</title>
      <rect class="card" width="${W}" height="${H}" rx="12"/>
      <rect class="stripe" width="7" height="${H}" rx="3" style="fill:${n.color}"/>
      <circle class="dot" cx="${W - 22}" cy="24" r="8"/>
      <text class="nm" x="22" y="32">${esc(cut(n.name, 24))}</text>
      ${wrap(n.role, 36, 2).map((t, i) => `<text class="rl" x="22" y="${56 + i * 19}">${esc(t)}</text>`).join('')}
      <text class="sl" x="22" y="${H - 12}">${esc(cut(n.st.text, 40))}</text>
    </g>`).join('');
  const marker = (k) => `<marker id="a-${k}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" class="m-${k}"/></marker>`;
  const kinds = [['flow', 'ลำดับ alert', 'var(--flow)'], ['data', 'ข้อมูล', 'var(--edge)'], ['repl', 'replication', 'var(--repl)'], ['mon', 'การตรวจ', 'var(--mon)'], ['probe', 'n8n ตรวจ', 'var(--probe)']];
  const toggles = kinds.map(([k, l, c]) => `<label><input type="checkbox" data-kind="${k}"${k === 'mon' || k === 'probe' ? '' : ' checked'}><span class="sw" style="background:${c}"></span>${l}</label>`).join('');
  const navHtml = frames.map((f) => `<div class="nf"><button class="nfb" data-bb="${f.x},${f.y},${f.w},${f.h}" style="color:${f.color}">${esc(f.title)}</button>${
    cats.filter((c) => c.frame === f.title).map((c) => `<button class="nc" data-bb="${c.x},${c.y},${c.w},${c.h}" data-items="${esc(c.items.join(','))}"><span class="nd"></span>${esc(c.title)} <em>${c.items.length}</em></button>`).join('')}</div>`).join('');
  const netList = Object.keys(nets).sort().map((n) => `<li><code>${esc(n)}</code> <span>(${nets[n].length})</span> — ${esc(nets[n].join(', '))}</li>`).join('');

  const css = CSS + `
header{position:fixed;inset:0 0 auto 0;z-index:3;display:flex;flex-wrap:wrap;gap:8px 14px;align-items:center;padding:10px 16px;background:var(--card);border-bottom:1px solid var(--line)}
header h1{font-size:17px;margin:0}header .sub{color:var(--mute);font-size:12px}
.chip{border-radius:999px;padding:2px 10px;font-size:12px;font-weight:600}.c-ok{color:var(--ok);background:var(--okbg)}.c-bad{color:var(--bad);background:var(--badbg)}.c-warn{color:var(--warn);background:var(--warnbg)}
.tg{display:flex;flex-wrap:wrap;gap:4px 10px;font-size:12px;color:var(--mute)}.tg label{display:flex;gap:4px;align-items:center;cursor:pointer}
.sw{display:inline-block;width:16px;height:3px;border-radius:2px}
.tools{margin-left:auto;display:flex;gap:6px;flex-wrap:wrap}.tools button,.tools a,.tools select{font:inherit;font-size:13px;border:1px solid var(--line);background:var(--bg);color:var(--fg);border-radius:8px;padding:3px 10px;cursor:pointer;text-decoration:none}
.err{position:fixed;top:70px;left:16px;right:16px;z-index:5;background:var(--badbg);color:var(--bad);border:1px solid var(--bad);border-radius:10px;padding:10px 14px;font-weight:600}
#cv{position:fixed;inset:0;width:100%;height:100%;cursor:grab;touch-action:none}#cv.grab{cursor:grabbing}
.frame rect{fill:var(--fc);fill-opacity:.05;stroke:var(--fc);stroke-opacity:.55;stroke-width:2}.frame.dashed rect{fill-opacity:.02;stroke-dasharray:10 7}.frame text{font-size:22px;font-weight:800}
.cat rect{fill:var(--card);fill-opacity:.55;stroke:var(--fc);stroke-opacity:.35;stroke-width:1.5}.ct{font-size:17px;font-weight:700;fill:var(--fg)}.cs{font-size:14px;font-weight:600;fill:var(--ok)}.cat.c-bad .cs{fill:var(--bad)}.cat.c-warn .cs{fill:var(--warn)}
.e path{fill:none;stroke:var(--edge);stroke-width:2;stroke-opacity:.8}.e-flow path{stroke:var(--flow);stroke-width:3.2;stroke-opacity:1}.e-repl path{stroke:var(--repl);stroke-dasharray:6 4;stroke-width:2}
.e-mon path{stroke:var(--mon);stroke-dasharray:2 4}.e-probe path{stroke:var(--probe);stroke-dasharray:4 4;stroke-opacity:.7}
.m-flow{fill:var(--flow)}.m-data{fill:var(--edge)}.m-repl{fill:var(--repl)}.m-mon{fill:var(--mon)}.m-probe{fill:var(--probe)}
.lab rect{fill:var(--flow)}.lab text{fill:#fff;font-size:13.5px;font-weight:700}.lab2 rect{fill:var(--card);stroke:var(--line)}.lab2 text{fill:var(--mute);font-size:12.5px}
svg.focus .e{opacity:.12}svg.focus .e.hi{opacity:1}svg.focus .e.hi path{stroke-width:3.6}
svg.hide-flow .e-flow,svg.hide-data .e-data,svg.hide-repl .e-repl,svg.hide-mon .e-mon,svg.hide-probe .e-probe{display:none}
.node{cursor:pointer}.node .card{fill:var(--card);stroke:var(--line);stroke-width:1.5;filter:drop-shadow(0 1px 2px rgba(0,0,0,.12))}
.node:hover .card,.node.sel .card{stroke:var(--fg)}
.st-ok .card{stroke:var(--ok)}.st-bad .card{stroke:var(--bad);stroke-width:2.5}.st-warn .card{stroke:var(--warn);stroke-dasharray:5 4}
.dot{fill:var(--mute)}.st-ok .dot{fill:var(--ok)}.st-bad .dot{fill:var(--bad)}.st-warn .dot{fill:var(--warn)}
.nm{font-size:19px;font-weight:700;fill:var(--fg)}.rl{font-size:14.5px;fill:var(--mute)}.sl{font-size:13.5px;font-weight:600;fill:var(--mute)}.st-ok .sl{fill:var(--ok)}.st-bad .sl{fill:var(--bad)}.st-warn .sl{fill:var(--warn)}
#info{position:fixed;right:16px;bottom:16px;z-index:4;width:min(400px,calc(100% - 32px));background:var(--card);border:1px solid var(--line);border-radius:12px;padding:14px 16px;box-shadow:0 6px 24px rgba(0,0,0,.18)}
#info[hidden]{display:none}#info h3{margin:0 0 2px;font-size:16px}#info .g{color:var(--mute);font-size:12px;margin-bottom:8px}#info dl{margin:0;display:grid;grid-template-columns:82px 1fr;gap:4px 8px;font-size:13px}#info dt{color:var(--mute)}#info dd{margin:0;word-break:break-word}
#info button{position:absolute;top:8px;right:10px;border:0;background:none;color:var(--mute);font-size:18px;cursor:pointer}
.box{position:fixed;left:16px;bottom:16px;z-index:2;max-width:min(520px,calc(100% - 32px));max-height:45vh;overflow:auto;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:10px 14px;font-size:12.5px}
.box summary{cursor:pointer;font-weight:700;font-size:13px}.box ol,.box ul{margin:4px 0 6px;padding-left:18px}.box li span{color:var(--mute)}
#nav{position:fixed;left:12px;top:var(--top,84px);z-index:2;width:260px;max-height:calc(100% - var(--top,84px) - 70px);overflow:auto;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:8px}
#nav h2{font-size:13px;margin:4px 8px 6px;color:var(--mute)}#nav button{display:flex;align-items:center;gap:8px;width:100%;text-align:left;font:inherit;border:0;background:none;color:var(--fg);border-radius:8px;padding:6px 8px;cursor:pointer}
#nav button:hover{background:var(--bg)}.nfb{font-weight:800 !important;font-size:13.5px}.nc{font-size:14px;padding-left:18px !important}.nc em{margin-left:auto;color:var(--mute);font-style:normal;font-size:12px}
.nd{width:10px;height:10px;border-radius:50%;background:var(--ok);flex:none}.nc.c-bad .nd{background:var(--bad)}.nc.c-warn .nd{background:var(--warn)}
#navt{display:none}
.ph{display:flex;align-items:center;gap:8px}.ph h2{flex:1}
.pmin{flex:none;width:28px;height:28px;border:1px solid var(--line) !important;border-radius:8px !important;background:var(--bg) !important;color:var(--fg);font:700 16px/1 system-ui;cursor:pointer;padding:0 !important;display:inline-flex !important;justify-content:center;align-items:center}
.panel.collapsed .pbody{display:none}.panel.collapsed{width:auto !important;max-width:calc(100% - 24px);padding:6px 8px 6px 12px !important}.panel.collapsed h2{margin:2px 0 !important}
#nav .pmin{width:28px;padding:0}#nav .ph h2{margin:4px 8px 6px}
#probs.collapsed.has-bad{background:var(--badbg)}#probs.collapsed.has-bad h2{color:var(--bad)}
#probs{position:fixed;right:12px;top:var(--top,84px);z-index:3;width:min(380px,calc(100% - 24px));max-height:calc(55% - 40px);overflow:auto;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:10px 14px;box-shadow:0 4px 16px rgba(0,0,0,.12)}
#probs h2{font-size:14px;margin:6px 0}#probs small{font-weight:400;color:var(--mute)}#probs ul{list-style:none;margin:0 0 8px;padding:0}
#probs li{display:flex;gap:8px;align-items:flex-start;padding:6px 4px;border-top:1px solid var(--line);font-size:13.5px;cursor:pointer}#probs li:first-child{border-top:0}
#probs li b{white-space:nowrap}#probs li .t{color:var(--mute);font-size:12px;white-space:nowrap;margin-right:6px}#probs .none{color:var(--ok);cursor:default}
#probs .pd{width:10px;height:10px;border-radius:50%;margin-top:5px;flex:none;background:var(--bad)}#probs .pd.warn{background:var(--warn)}#probs .pd.ok{background:var(--ok)}
#probs.has-bad{border-color:var(--bad);box-shadow:0 0 0 2px var(--badbg)}
@media (max-width:900px){#nav{display:none}#nav.open{display:block}#navt{display:inline-block}}
@media (max-width:700px){.box{display:none}}`;

  const script = `
(function(){
var svg=document.getElementById('cv'),hdr=document.querySelector('header');
var full=[0,0,${CANVAS_W},${CANVAS_H}],vb,IDS=${JSON.stringify(all.map((n) => n.id).sort().join(','))};
function set(){svg.setAttribute('viewBox',vb.join(' '));}
var nav=document.getElementById('nav');
function leftPad(){return nav&&getComputedStyle(nav).display!=='none'&&window.innerWidth>900&&!nav.classList.contains('collapsed')?nav.offsetWidth+24:0;}
// Show a canvas box [x,y,w,h] in the free area (below the header, right of the side list).
function zoomTo(b,maxScale){var hh=hdr.offsetHeight,lp=leftPad(),r=svg.getBoundingClientRect(),aw=r.width-lp,ah=r.height-hh;
 var s=Math.max(b[2]/aw,b[3]/ah)*1.06;if(maxScale)s=Math.max(s,1/maxScale);
 vb=[b[0]-(aw*s-b[2])/2-lp*s,b[1]-(ah*s-b[3])/2-hh*s,r.width*s,r.height*s];set();}
function fit(){zoomTo(full);}
// Start readable: if the whole canvas would be too small to read, start at about 85 % from the top left.
function readable(){var hh=hdr.offsetHeight,lp=leftPad(),r=svg.getBoundingClientRect(),aw=r.width-lp,ah=r.height-hh;
 var s=Math.max(full[2]/aw,full[3]/ah)*1.06;if(1/s>=0.62){fit();return;}s=1/0.85;vb=[-lp*s,-hh*s+10,r.width*s,r.height*s];set();}
document.documentElement.style.setProperty('--top',(hdr.offsetHeight+10)+'px');
document.querySelectorAll('#nav button[data-bb]').forEach(function(b){b.onclick=function(){zoomTo(b.dataset.bb.split(',').map(Number),1.1);if(window.innerWidth<=900)nav.classList.remove('open');};});
var navt=document.getElementById('navt');if(navt)navt.onclick=function(){nav.classList.toggle('open');};
function catStatus(){document.querySelectorAll('[data-items]').forEach(function(el){var ids=el.dataset.items.split(','),bad=0,warn=0;
 ids.forEach(function(id){var n=document.querySelector('.node[data-id="'+id+'"]');if(!n)return;if(n.classList.contains('st-bad'))bad++;else if(n.classList.contains('st-warn'))warn++;});
 el.classList.toggle('c-bad',bad>0);el.classList.toggle('c-warn',!bad&&warn>0);
 var cs=el.querySelector('.cs');if(cs)cs.textContent=bad?'● ผิดปกติ '+bad+'/'+ids.length:warn?'● เฝ้าระวัง '+warn+'/'+ids.length:'● ปกติ '+ids.length+'/'+ids.length;});}
catStatus();
// ---- minimize / restore the side panels (state kept in the URL hash) ----
var collapsed={};
function setCollapsed(id,on){var el=document.getElementById(id);if(!el)return;collapsed[id]=on;el.classList.toggle('collapsed',on);
 var b=el.querySelector('.pmin');if(b){b.textContent=on?'+':'−';b.setAttribute('aria-expanded',on?'false':'true');b.title=on?'ขยาย':'ย่อ';}}
document.querySelectorAll('.pmin').forEach(function(b){b.onclick=function(ev){ev.stopPropagation();setCollapsed(b.dataset.panel,!collapsed[b.dataset.panel]);};});
// ---- problems panel + change history (kept in the URL hash across reloads) ----
var hist=[],KTH={ok:'ปกติ',warn:'เฝ้าระวัง',bad:'ผิดปกติ'};
function nodeK(n){return n.classList.contains('st-bad')?'bad':n.classList.contains('st-warn')?'warn':'ok';}
function snapshot(){var m={};document.querySelectorAll('.node').forEach(function(n){m[n.dataset.id]=nodeK(n);});return m;}
function li(dotK,parts,id){var e=document.createElement('li');var d=document.createElement('span');d.className='pd '+dotK;e.appendChild(d);var t=document.createElement('div');
 parts.forEach(function(p){var x=document.createElement(p[0]);x.textContent=p[1];if(p[2])x.className=p[2];t.appendChild(x);t.appendChild(document.createTextNode(' '));});e.appendChild(t);
 if(id)e.onclick=function(){var n=document.querySelector('.node[data-id="'+id+'"]');if(n){var m=n.getAttribute('transform').match(/translate[(]([-0-9.]+),([-0-9.]+)[)]/);zoomTo([+m[1]-80,+m[2]-80,480,272],1.2);show(n);}};return e;}
function renderProblems(){var pl=document.getElementById('plist');pl.textContent='';var c=0;
 document.querySelectorAll('.node.st-bad,.node.st-warn').forEach(function(n){c++;pl.appendChild(li(nodeK(n),[['b',n.dataset.name],['span',n.dataset.cat+' · '+n.dataset.status]],n.dataset.id));});
 if(!c){var e=document.createElement('li');e.className='none';e.textContent='✓ ทุกระบบปกติ';pl.appendChild(e);}
 document.getElementById('pcount').textContent=c?'('+c+')':'';document.getElementById('probs').classList.toggle('has-bad',c>0);}
function renderHist(){var hl=document.getElementById('hlist');hl.textContent='';
 if(!hist.length){var e=document.createElement('li');e.className='none';e.textContent='ยังไม่มีการเปลี่ยนแปลง';hl.appendChild(e);return;}
 hist.slice().reverse().forEach(function(h){hl.appendChild(li(h[3],[['span',h[0],'t'],['b',h[1]],['span',KTH[h[2]]+' → '+KTH[h[3]]]],h[1]));});}
function diff(before,after){var t=new Date().toLocaleTimeString('th-TH',{timeZone:'Asia/Bangkok',hour12:false});
 Object.keys(after).forEach(function(id){if(before[id]&&before[id]!==after[id])hist.push([t,id,before[id],after[id]]);});if(hist.length>12)hist=hist.slice(-12);renderHist();}
function pt(e){var p=svg.createSVGPoint();p.x=e.clientX;p.y=e.clientY;return p.matrixTransform(svg.getScreenCTM().inverse());}
function zoom(f,cx,cy){vb[0]=cx-(cx-vb[0])*f;vb[1]=cy-(cy-vb[1])*f;vb[2]*=f;vb[3]*=f;set();}
var drag=null;
svg.addEventListener('pointerdown',function(e){if(e.target.closest('.node'))return;drag={x:e.clientX,y:e.clientY,v:vb.slice(),k:1/svg.getScreenCTM().a};svg.classList.add('grab');svg.setPointerCapture(e.pointerId);});
svg.addEventListener('pointermove',function(e){if(!drag)return;vb[0]=drag.v[0]-(e.clientX-drag.x)*drag.k;vb[1]=drag.v[1]-(e.clientY-drag.y)*drag.k;set();});
function end(){drag=null;svg.classList.remove('grab');}
svg.addEventListener('pointerup',end);svg.addEventListener('pointercancel',end);
svg.addEventListener('wheel',function(e){e.preventDefault();var p=pt(e);zoom(e.deltaY>0?1.12:1/1.12,p.x,p.y);},{passive:false});
document.getElementById('zin').onclick=function(){zoom(1/1.25,vb[0]+vb[2]/2,vb[1]+vb[3]/2);};
document.getElementById('zout').onclick=function(){zoom(1.25,vb[0]+vb[2]/2,vb[1]+vb[3]/2);};
document.getElementById('zfit').onclick=fit;
document.getElementById('zread').onclick=readable;
document.querySelectorAll('input[data-kind]').forEach(function(cb){function apply(){svg.classList.toggle('hide-'+cb.dataset.kind,!cb.checked);}apply();cb.addEventListener('change',apply);});
var info=document.getElementById('info'),sel=null;
function show(n){if(sel)sel.classList.remove('sel');sel=n;n.classList.add('sel');var d=n.dataset;svg.classList.add('focus');
 document.querySelectorAll('.e').forEach(function(e){e.classList.toggle('hi',e.dataset.a===d.id||e.dataset.b===d.id);});
 ['name','cat','container','group','role','image','nets','ports','status'].forEach(function(k){document.getElementById('i-'+k).textContent=d[k];});info.hidden=false;}
document.querySelectorAll('.node').forEach(function(n){n.addEventListener('click',function(){show(n);});n.addEventListener('keydown',function(e){if(e.key==='Enter')show(n);});});
document.getElementById('iclose').onclick=function(){info.hidden=true;if(sel)sel.classList.remove('sel');svg.classList.remove('focus');};
var rf=document.getElementById('rf'),tst=document.getElementById('t-st'),timer=null,left=0,busy=false,mode='fetch';
function stamp(t){tst.textContent=t;}
function saveView(){var k=[];document.querySelectorAll('input[data-kind]').forEach(function(cb){if(cb.checked)k.push(cb.dataset.kind);});
 var h='v='+vb.map(function(n){return Math.round(n);}).join(',')+'&rf='+rf.value+'&k='+k.join(',')+(sel&&!info.hidden?'&sel='+encodeURIComponent(sel.dataset.id):'')+'&m='+mode
  +'&c='+Object.keys(collapsed).filter(function(k){return collapsed[k];}).join(',')
  +'&ps='+encodeURIComponent(Object.entries(snapshot()).filter(function(e){return e[1]!=='ok';}).map(function(e){return e[0]+':'+e[1];}).join(','))
  +'&h='+encodeURIComponent(hist.map(function(h){return h.join('~');}).join('|'));
 try{history.replaceState(null,'','#'+h);}catch(e){location.hash=h;}}
function reloadPage(){saveView();location.reload();}
function setChips(c){document.getElementById('c-ok').textContent='ปกติ '+c.ok;document.getElementById('c-warn').textContent='เฝ้าระวัง '+c.warn;document.getElementById('c-bad').textContent='ผิดปกติ '+c.bad;}
function refresh(){if(mode==='reload'){reloadPage();return;}if(busy)return;busy=true;stamp('· กำลังตรวจ…');
 fetch('?view=status',{cache:'no-store'}).then(function(r){if(!r.ok)throw new Error('HTTP '+r.status);return r.json();}).then(function(j){
  if(j.ids!==IDS){reloadPage();return;}  // a container was added/removed: redraw the structure
  var before=snapshot();document.getElementById('t-now').textContent=j.time;setChips(j.cnt);
  document.querySelectorAll('.node').forEach(function(n){var s=j.nodes[n.dataset.id];if(!s)return;
   n.classList.remove('st-ok','st-bad','st-warn');n.classList.add('st-'+s.k);n.dataset.status=s.text;
   n.querySelector('title').textContent=n.dataset.name+' — '+s.text;var sl=n.querySelector('.sl');sl.textContent=s.text.length>40?s.text.slice(0,39)+'…':s.text;});
  catStatus();renderProblems();diff(before,snapshot());
  if(sel&&!info.hidden)document.getElementById('i-status').textContent=sel.dataset.status;
  stamp('');busy=false;left=+rf.value;}).catch(function(){busy=false;mode='reload';reloadPage();});}
function tick(){var iv=+rf.value;if(!iv){stamp('');return;}left--;if(left<=0)refresh();else if(!busy)stamp('· รีเฟรชใน '+left+' วิ');}
function arm(){clearInterval(timer);left=+rf.value;stamp('');if(left)timer=setInterval(tick,1000);}
rf.addEventListener('change',arm);document.getElementById('rnow').onclick=refresh;
document.addEventListener('visibilitychange',function(){if(!document.hidden&&+rf.value)refresh();});
readable();
(function(){var p={};location.hash.slice(1).split('&').forEach(function(kv){var i=kv.indexOf('=');if(i>0)p[kv.slice(0,i)]=decodeURIComponent(kv.slice(i+1));});
 if(p.v){var a=p.v.split(',').map(Number);if(a.length===4&&a.every(isFinite)&&a[2]>0&&a[3]>0){vb=a;set();}}
 if(p.rf&&rf.querySelector('option[value="'+p.rf+'"]'))rf.value=p.rf;
 if(p.k!==undefined){var on=p.k.split(',');document.querySelectorAll('input[data-kind]').forEach(function(cb){cb.checked=on.indexOf(cb.dataset.kind)>=0;cb.dispatchEvent(new Event('change'));});}
 if(p.sel){var n=document.querySelector('.node[data-id="'+p.sel.replace(/"/g,'')+'"]');if(n)show(n);}
 if(p.m==='reload')mode='reload';
 if(p.c)p.c.split(',').forEach(function(id){if(id)setCollapsed(id,true);});
 if(p.h)hist=p.h.split('|').map(function(x){return x.split('~');}).filter(function(x){return x.length===4;});
 if(p.ps!==undefined){var prev={},cur=snapshot();Object.keys(cur).forEach(function(id){prev[id]='ok';});p.ps.split(',').forEach(function(x){var i=x.lastIndexOf(':');if(i>0)prev[x.slice(0,i)]=x.slice(i+1);});diff(prev,cur);}
 else renderHist();})();
renderProblems();
arm();
})();`;

  return head('NORAS โครงสร้าง') + `<style>${css}</style></head><body>
<svg id="cv" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="ผังโครงสร้าง N.O.R.A.S.">
  <defs><pattern id="dots" width="22" height="22" patternUnits="userSpaceOnUse"><circle cx="1.5" cy="1.5" r="1.3" style="fill:var(--dot)"/></pattern>
    ${['flow', 'data', 'repl', 'mon', 'probe'].map(marker).join('')}</defs>
  <rect x="-5000" y="-5000" width="12000" height="12000" fill="url(#dots)"/>
  ${frameSvg}<g class="edges">${edges}</g><g class="nodes">${cards}</g>
</svg>
<header>
  <div><h1>N.O.R.A.S. · ผังโครงสร้างโปรเจค</h1><div class="sub">อ่านจากระบบจริงเมื่อ <span id="t-now">${esc(nowText)}</span> <span id="t-st"></span> · ${containers.length} container · ลากเพื่อเลื่อน · scroll เพื่อซูม · คลิกเพื่อดูรายละเอียด</div></div>
  <span class="chip c-ok" id="c-ok">ปกติ ${cnt.ok}</span><span class="chip c-warn" id="c-warn">เฝ้าระวัง ${cnt.warn}</span><span class="chip c-bad" id="c-bad">ผิดปกติ ${cnt.bad}</span>
  <div class="tg">${toggles}</div>
  <div class="tools"><select id="rf" title="รีเฟรชสถานะอัตโนมัติ"><option value="0">รีเฟรช: ปิด</option><option value="10">ทุก 10 วิ</option><option value="30" selected>ทุก 30 วิ</option><option value="60">ทุก 1 นาที</option><option value="300">ทุก 5 นาที</option></select><button id="rnow" title="รีเฟรชตอนนี้">⟳</button><button id="zin" title="ขยาย">＋</button><button id="zout" title="ย่อ">－</button><button id="zread">ขนาดอ่านง่าย</button><button id="zfit">ดูทั้งหมด</button><button id="navt">หมวดหมู่</button><a href="?view=table">ตาราง</a><a href="?view=flow">ผังขั้นตอน</a></div>
</header>
${errBanner}
<nav id="nav" class="panel"><div class="ph"><h2>หมวดหมู่ (คลิกเพื่อไปดู)</h2><button class="pmin" data-panel="nav" title="ย่อ / ขยาย" aria-expanded="true">−</button></div><div class="pbody">${navHtml}</div></nav>
<section id="probs" class="panel"><div class="ph"><h2>ระบบที่มีปัญหาตอนนี้ <span id="pcount"></span></h2><button class="pmin" data-panel="probs" title="ย่อ / ขยาย" aria-expanded="true">−</button></div>
<div class="pbody"><ul id="plist"></ul>
<h2>ความเปลี่ยนแปลงล่าสุด <small>(ตั้งแต่เปิดหน้านี้)</small></h2><ul id="hlist"><li class="none">ยังไม่มีการเปลี่ยนแปลง</li></ul></div></section>
<details class="box"><summary>ลำดับการวิเคราะห์ alert และเครือข่าย</summary><ol>${FLOW.map((s) => `<li>${esc(s)}</li>`).join('')}</ol><b>เครือข่าย Docker (อ่านจากระบบจริง)</b><ul>${netList}</ul></details>
<aside id="info" hidden><button id="iclose" aria-label="ปิด">×</button><h3 id="i-name"></h3><div class="g" id="i-group"></div>
<dl><dt>หมวด</dt><dd id="i-cat"></dd><dt>หน้าที่</dt><dd id="i-role"></dd><dt>สถานะ</dt><dd id="i-status"></dd><dt>container</dt><dd id="i-container"></dd><dt>image</dt><dd id="i-image"></dd><dt>เครือข่าย</dt><dd id="i-nets"></dd><dt>พอร์ต</dt><dd id="i-ports"></dd></dl></aside>
<script>${script}</script>
</body></html>`;
}

function tablePage() {
  const badge = (s) => `<span class="st ${s.k}">${esc(s.text)}</span>`;
  const groups = [...frames].sort((a, b) => (a.key === '__ext') - (b.key === '__ext')).map((f) => {
    const fc = cats.filter((c) => c.frame === f.title);
    return `<section class="group"><h2 style="color:${f.color}">${esc(f.title)}</h2><p class="proj">${f.key === '__ext' ? 'ไม่ได้อยู่ใน Docker' : `Compose project: <code>${esc(f.key)}</code>`} · ${f.count} รายการ · ${fc.length} หมวด</p>
    <table><thead><tr><th>ชื่อ</th><th>หน้าที่</th><th>สถานะ</th><th>เครือข่าย</th><th>พอร์ต</th></tr></thead><tbody>${fc.map((c) => `
      <tr class="cr"><td colspan="5">${esc(c.title)} <span>· ${c.items.length} รายการ · ${catSummary(c.items.map((id) => nodes[id].st.k))}</span></td></tr>${c.items.map((id) => nodes[id]).map((n) => `
      <tr><td><code>${esc(n.name)}</code><div class="small">${esc(n.container)}</div></td><td>${esc(n.role)}<div class="small">${esc(n.image)}</div></td><td>${badge(n.st)}</td><td class="small">${esc(n.nets)}</td><td class="small">${esc(n.ports)}</td></tr>`).join('')}`).join('')}
    </tbody></table></section>`;
  }).join('');
  const css = CSS + `
main{max-width:1240px;margin:0 auto;padding:24px 16px 48px}h1{margin:0 0 4px;font-size:24px}h2{margin:0;font-size:17px}.sub{color:var(--mute);margin:0 0 18px}
.group{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:16px;margin-bottom:16px;overflow-x:auto}.proj{color:var(--mute);margin:4px 0 10px;font-size:13px}
table{width:100%;border-collapse:collapse;min-width:900px}th,td{text-align:left;padding:7px 8px;border-top:1px solid var(--line);vertical-align:top}th{font-size:12px;color:var(--mute);border-top:0}
.small{font-size:12px;color:var(--mute)}.st{display:inline-block;border-radius:10px;padding:2px 10px;font-size:12px}
.st.ok{color:var(--ok);background:var(--okbg)}.st.bad{color:var(--bad);background:var(--badbg)}.st.warn{color:var(--warn);background:var(--warnbg)}
.err{background:var(--badbg);color:var(--bad);border-radius:10px;padding:10px 14px;margin-bottom:16px}a{color:inherit}ul,ol{padding-left:20px}
.cr td{background:var(--bg);font-weight:700;font-size:15px;padding-top:12px}.cr span{font-weight:500;font-size:13px;color:var(--mute)}
body{font-size:15px}code{font-size:14px}`;
  return head('NORAS โครงสร้าง (ตาราง)') + `<style>${css}</style></head><body><main>
<h1>N.O.R.A.S. · โครงสร้างโปรเจค</h1>
<p class="sub">อ่านจากระบบจริงเมื่อ ${esc(nowText)} · ${containers.length} container · ปกติ ${cnt.ok} · เฝ้าระวัง ${cnt.warn} · ผิดปกติ ${cnt.bad} · <a href="?view=canvas">กลับไปหน้าผัง</a></p>
${invError ? `<div class="err">อ่านโครงสร้างจาก Docker ไม่ได้: ${esc(invError)}</div>` : ''}
${groups}
<section class="group"><h2>เครือข่าย Docker</h2><ul>${Object.keys(nets).sort().map((n) => `<li><code>${esc(n)}</code> — ${esc(nets[n].join(', '))}</li>`).join('')}</ul></section>
<section class="group"><h2>ลำดับการวิเคราะห์ alert</h2><ol>${FLOW.map((s) => `<li>${esc(s)}</li>`).join('')}</ol></section>
</main></body></html>`;
}

return [{ json: { html: view === 'table' ? tablePage() : canvasPage(), ctype: 'text/html; charset=utf-8', containers: containers.length, ok: cnt.ok, warn: cnt.warn, bad: cnt.bad } }];
"""


def node_id():
    return str(uuid.uuid4())


def http_node(name, url, x, y):
    return {
        "id": node_id(), "name": name, "type": "n8n-nodes-base.httpRequest", "typeVersion": 4.2,
        "position": [x, y], "executeOnce": True, "alwaysOutputData": True, "onError": "continueRegularOutput",
        "parameters": {"url": url, "options": {"timeout": 8000, "response": {"response": {
            "fullResponse": True, "neverError": True, "responseFormat": "text"}}}},
    }


def build():
    js = BUILD_PAGE_JS
    for key, value in {
        "__PROJECTS__": PROJECTS, "__SERVICES__": SERVICES, "__CATEGORIES__": CATEGORIES, "__OUTSIDE__": OUTSIDE, "__EDGES__": EDGES,
        "__FLOW__": FLOW, "__PROBES__": [[s, n] for s, n, _u in PROBES],
        "__INVENTORY_NODE__": INVENTORY_NODE, "__WEBHOOK_NODE__": WEBHOOK_NODE, "__FLOWCHART__": flowchart.svg(),
    }.items():
        js = js.replace(key, json.dumps(value, ensure_ascii=False))

    nodes, connections = [], {}

    def link(src, dst):
        connections.setdefault(src, {"main": [[]]})["main"][0].append({"node": dst, "type": "main", "index": 0})

    group_of = {"hermes": 0, "hermes-tools": 0}
    nodes += [
        {"id": node_id(), "name": "กลุ่ม · อ่านโครงสร้างจริง", "type": "n8n-nodes-base.stickyNote", "typeVersion": 1,
         "position": [-60, 80], "parameters": {"color": 7, "width": 520, "height": 420,
         "content": "## อ่านโครงสร้างจริง\nเปิดหน้า → อ่านทุก container ของ N.O.R.A.S. จาก Docker ผ่าน `n8n-inventory` (อ่านอย่างเดียว: สถานะ, health, เครือข่าย, พอร์ต) และตรวจ Typhoon, Discord, Zabbix agent บนเครื่อง\n\ncontainer ใหม่จะขึ้นในผังเองอัตโนมัติ"}},
        {"id": node_id(), "name": "กลุ่ม · SERVER UBUNTU 1", "type": "n8n-nodes-base.stickyNote", "typeVersion": 1,
         "position": [500, 80], "parameters": {"color": 6, "width": 520, "height": 420,
         "content": "## กลุ่ม SERVER UBUNTU 1\n**AI และการวิเคราะห์** · `noras-server-ubuntu-1`\n\nollama · hermes · hermes-tools · hermes-cache-noras · hermes-cache-netbox\n\nn8n ตรวจ Hermes และ hermes-tools ทาง HTTP ส่วนตัวอื่นอ่านสถานะจาก Docker"}},
        {"id": node_id(), "name": "กลุ่ม · SERVER UBUNTU 2", "type": "n8n-nodes-base.stickyNote", "typeVersion": 1,
         "position": [1060, 80], "parameters": {"color": 4, "width": 1800, "height": 420,
         "content": "## กลุ่ม SERVER UBUNTU 2\n**Core และแพลตฟอร์มข้อมูล** · `noras-server-ubuntu-2`\n\ncore · discord-bot · zabbix-server/web/agent2 · postgres · adminer · netbox (+worker, db, redis, redis-cache) · loki · fluent-bit · fluent-bit-mgmt · oxidized · prometheus · grafana"}},
        {"id": node_id(), "name": "กลุ่ม · สร้างหน้าผัง", "type": "n8n-nodes-base.stickyNote", "typeVersion": 1,
         "position": [2900, 80], "parameters": {"color": 5, "width": 520, "height": 420,
         "content": "## สร้างหน้าผัง (ภาษาไทย)\nรวมข้อมูลจริงกับคำอธิบาย แล้วตอบกลับเป็นหน้าเว็บ\n\nเปิด: http://localhost:5678/webhook/noras-structure\n(ตาราง: `?view=table` · JSON สถานะ: `?view=status`)\n\nแก้ได้ที่ `n8n/workflows/build_noras_structure.py`"}},
    ]
    webhook = {"id": node_id(), "name": WEBHOOK_NODE, "type": "n8n-nodes-base.webhook", "typeVersion": 2,
               "position": [-20, 300], "webhookId": "5d1f6c1e-6f43-4f1b-9a51-6e6f72617301",
               "parameters": {"httpMethod": "GET", "path": WEBHOOK_PATH, "responseMode": "responseNode", "options": {}}}
    nodes.append(webhook)
    inv = http_node(INVENTORY_NODE, INVENTORY_URL, 220, 300)
    nodes.append(inv)
    link(webhook["name"], inv["name"])
    prev = inv["name"]
    xs = {0: 540, 1: 1100}
    count = {0: 0, 1: 0}
    for svc, name, url in PROBES:
        g = group_of.get(svc, 1)
        nodes.append(http_node(name, url, xs[g] + count[g] * 220, 300))
        count[g] += 1
        link(prev, name)
        prev = name
    build_node = {"id": node_id(), "name": "สร้างหน้าผัง", "type": "n8n-nodes-base.code", "typeVersion": 2,
                  "position": [2960, 300], "parameters": {"mode": "runOnceForAllItems", "jsCode": js}}
    respond = {"id": node_id(), "name": "ส่งหน้าเว็บกลับ", "type": "n8n-nodes-base.respondToWebhook", "typeVersion": 1.1,
               "position": [3200, 300], "parameters": {"respondWith": "text", "responseBody": "={{ $json.html }}",
               "options": {"responseHeaders": {"entries": [
                   {"name": "Content-Type", "value": "={{ $json.ctype }}"},
                   {"name": "Cache-Control", "value": "no-store"}]}}}}
    nodes += [build_node, respond]
    link(prev, build_node["name"])
    link(build_node["name"], respond["name"])
    return {
        "id": WORKFLOW_ID,
        "name": "N.O.R.A.S. · โครงสร้างโปรเจค",
        "nodes": nodes,
        "connections": connections,
        "settings": {"executionOrder": "v1", "saveDataSuccessExecution": "none"},
        "active": False,
        "pinData": {},
    }


if __name__ == "__main__":
    out = HERE / "noras-structure.json"
    out.write_text(json.dumps(build(), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(out)
