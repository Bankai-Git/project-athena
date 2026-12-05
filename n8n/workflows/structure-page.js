
const PROJECTS = __PROJECTS__;
const SERVICES = __SERVICES__;
const CATEGORIES = __CATEGORIES__;
const OUTSIDE = __OUTSIDE__;
const PSEUDO = __PSEUDO__;
const ROWS = __ROWS__;
const ORG = __ORG__;
const CANVAS_CLIENT = __EDITOR_JS__;  // n8n/workflows/canvas-client.js: line jumps + editor (2026-12-02)
const EDGES = __EDGES__;
const FLOW = __FLOW__;
const PROBES = __PROBES__;
const INVENTORY_NODE = __INVENTORY_NODE__;
const WEBHOOK_NODE = __WEBHOOK_NODE__;
const FLOWCHART = __FLOWCHART__;
// Card and box sizes (canvas units). Large on purpose: readable at 100 %.
// every size is a multiple of the routing grid G = 12, so lines run straight (2026-12-02)
const W = 324, H = 108, GAP = 132, CAT_PAD = 24, CAT_HEAD = 72, FRAME_HEAD = 96, FRAME_PAD = 36, COL_GAP = 228;

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const cut = (s, n) => (String(s).length > n ? String(s).slice(0, n - 1) + '…' : String(s));
const now = new Date();
// 24-hour clock (user decision 2026-11-30)
const nowText = now.toLocaleString('th-TH', { timeZone: 'Asia/Bangkok', hour12: false, year: 'numeric', month: '2-digit',
  day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit' });

let view = 'canvas';
try { view = ($(WEBHOOK_NODE).first().json.query || {}).view || 'canvas'; } catch (e) {}

// ?view=flow: the end-to-end flowchart (static, drawn by n8n/workflows/flowchart.py).
if (view === 'flow') {
  const css = `:root{color-scheme:light dark;--bg:#f5f5f7;--card:#fff;--glass:rgba(255,255,255,.72);--lg-fill:rgba(255,255,255,.24);--lg-fill-p:rgba(255,255,255,.144);--lg-sheen-p:linear-gradient(160deg,rgba(255,255,255,.22),rgba(255,255,255,.05) 46%,rgba(255,255,255,.11));--lg-sheen:linear-gradient(160deg,rgba(255,255,255,.37),rgba(255,255,255,.08) 46%,rgba(255,255,255,.18));--lg-rim:rgba(255,255,255,.95);--lg-rim2:rgba(255,255,255,.45);--lg-in:inset 0 1px 0 rgba(255,255,255,.9),inset 0 -1px 1px rgba(255,255,255,.35);--lg-blur:8px;--lg-shadow:0 1px 1px rgba(0,0,0,.14),0 6px 14px -4px rgba(0,0,0,.28),0 24px 56px -12px rgba(0,0,0,.42);--card-shadow:0 1px 1px rgba(0,0,0,.1),0 10px 28px -8px rgba(0,0,0,.32);--lg-bd:brightness(1.06);--lg-solid:#fbfbfd;--fg:#1d1d1f;--mute:#6e6e73;--line:rgba(0,0,0,.09);--blue:#0071e3;
--t:rgba(52,199,89,.12);--tb:#34c759;--p:#fff;--pb:#0071e3;--d:rgba(255,149,0,.12);--db:#ff9500;--io:rgba(88,86,214,.1);--iob:#5856d6;--s:rgba(48,176,199,.12);--sb:#30b0c7;--doc:rgba(255,45,85,.08);--docb:#ff2d55;--fl:#8e8e93}
@media (prefers-color-scheme:dark){:root{--bg:#000;--card:#1c1c1e;--glass:rgba(28,28,30,.72);--lg-fill:rgba(44,44,48,.22);--lg-fill-p:rgba(44,44,48,.132);--lg-sheen-p:linear-gradient(160deg,rgba(255,255,255,.06),rgba(255,255,255,.012) 46%,rgba(255,255,255,.03));--lg-sheen:linear-gradient(160deg,rgba(255,255,255,.1),rgba(255,255,255,.02) 46%,rgba(255,255,255,.05));--lg-rim:rgba(255,255,255,.42);--lg-rim2:rgba(255,255,255,.14);--lg-in:inset 0 1px 0 rgba(255,255,255,.22),inset 0 -1px 1px rgba(255,255,255,.06);--lg-blur:8px;--lg-shadow:0 1px 1px rgba(0,0,0,.7),0 8px 18px -4px rgba(0,0,0,.75),0 28px 64px -10px rgba(0,0,0,.9);--card-shadow:0 1px 1px rgba(0,0,0,.6),0 12px 30px -8px rgba(0,0,0,.85);--lg-bd:brightness(.92);--lg-solid:#1c1c1e;--fg:#f5f5f7;--mute:#98989d;--line:rgba(255,255,255,.12);--blue:#0a84ff;
--t:rgba(48,209,88,.16);--tb:#30d158;--p:#1c1c1e;--pb:#0a84ff;--d:rgba(255,159,10,.16);--db:#ff9f0a;--io:rgba(94,92,230,.2);--iob:#5e5ce6;--s:rgba(64,200,224,.16);--sb:#40c8e0;--doc:rgba(255,55,95,.14);--docb:#ff375f;--fl:#8e8e93}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.47 -apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,"Noto Sans Thai","Helvetica Neue",system-ui,sans-serif;-webkit-font-smoothing:antialiased;letter-spacing:-.005em}
header{position:sticky;top:12px;margin:12px 12px 0;z-index:2;display:flex;flex-wrap:wrap;gap:10px;align-items:center;padding:12px 20px;border-radius:26px}
/* Liquid glass: only the control layer (header, panels, buttons) is glass; content cards stay solid. */
header,#nav,#probs,.box,#info{isolation:isolate;background:var(--lg-sheen),var(--lg-fill);-webkit-backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);border:0;box-shadow:var(--lg-in),var(--lg-shadow)}
header::before,#nav::before,#probs::before,.box::before,#info::before{content:"";position:absolute;inset:0;border-radius:inherit;padding:1px;pointer-events:none;z-index:-1;background:linear-gradient(145deg,var(--lg-rim),transparent 38%,transparent 62%,var(--lg-rim2));-webkit-mask:linear-gradient(#000 0 0) content-box,linear-gradient(#000 0 0);-webkit-mask-composite:xor;mask-composite:exclude}
.tools button,.tools a,.tools select,.pmin,header>a{position:relative;background:var(--lg-sheen),var(--lg-fill);-webkit-backdrop-filter:blur(4px) saturate(150%);backdrop-filter:blur(4px) saturate(150%);box-shadow:var(--lg-in),0 1px 3px rgba(0,0,0,.08),inset 0 0 0 .5px var(--lg-rim2)}
@media (prefers-reduced-transparency:reduce){header,#nav,#probs,.box,#info,.tools button,.tools a,.tools select,.pmin,header>a{background:var(--lg-solid);-webkit-backdrop-filter:none;backdrop-filter:none}}
@media (prefers-reduced-motion:no-preference){.tools button,.tools a,.tools select,.pmin,header>a{transition:transform .18s cubic-bezier(.3,.7,.4,1.4),background .15s,color .15s}.tools button:active,.tools a:active,.tools select:active,.pmin:active,header>a:active{transform:scale(.96)}}
header h1{font-size:21px;font-weight:600;letter-spacing:-.022em;margin:0}
header a{margin-left:auto;font-size:13px;border-radius:980px;padding:6px 16px;color:var(--fg);text-decoration:none}header a:hover{background:var(--blue);color:#fff}
:focus-visible{outline:3px solid color-mix(in srgb,var(--blue) 55%,transparent);outline-offset:2px}
.rules{max-width:1780px;margin:16px auto 0;padding:0 20px;color:var(--mute);font-size:14px;line-height:1.6}
.wrap{max-width:1780px;margin:0 auto;padding:8px 20px 48px;overflow-x:auto}svg{width:100%;min-width:1100px;height:auto;display:block}
.s{stroke-width:2}.s-t{fill:var(--t);stroke:var(--tb)}.s-p{fill:var(--p);stroke:var(--pb);filter:drop-shadow(0 3px 10px rgba(0,0,0,.06))}.s-d{fill:var(--d);stroke:var(--db)}.s-io{fill:var(--io);stroke:var(--iob)}
.s-db{fill:var(--s);stroke:var(--sb)}.s-db2{fill:none;stroke:var(--sb);stroke-width:2}.s-doc{fill:var(--doc);stroke:var(--docb)}.s-c{fill:var(--card);stroke:var(--fl)}
.tx{fill:var(--fg);font-size:16px}.td{font-weight:600;font-size:15.5px}.tc{fill:var(--fg);font-size:20px;font-weight:600}
.f path{fill:none;stroke:var(--fl);stroke-width:2;stroke-linejoin:round}.fa{fill:var(--fl)}.j{fill:var(--fl)}
.yl{fill:var(--mute);font-size:14px;font-weight:600}.h1{fill:var(--fg);font-size:28px;font-weight:600;letter-spacing:-.02em}.lg{fill:var(--mute);font-size:14.5px}.lgb{fill:var(--card);stroke:var(--line)}`;
  const html = `<!doctype html><html lang="th"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><meta name="theme-color" content="#f5f5f7" media="(prefers-color-scheme: light)"><meta name="theme-color" content="#000000" media="(prefers-color-scheme: dark)"><title>NORAS Flowchart</title><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Noto+Sans+Thai:wght@400;500;600&display=swap"><style>${css}</style></head><body>
<header><h1>N.O.R.A.S. · ผังขั้นตอนการทำงาน (Flowchart)</h1><a href="?view=canvas">กลับไปหน้าผังโครงสร้าง</a><a href="?view=org">องค์กรและสิทธิ์</a></header>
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
  // Docker's RestartCount only resets when the container is recreated, so old restarts would keep
  // the card yellow forever. Watch only while the container has been up less than an hour (2026-12-04).
  if (c.restarts) {
    parts.push(`รีสตาร์ต ${c.restarts} ครั้ง`);
    const up = now - Date.parse(c.started_at || '');
    if (c.restarts > 3 && k === 'ok' && !(up >= 3600000)) k = 'warn';
  }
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
    id: 'ext:' + key, name, container: '—', project: '__src', role, image: '—', person: key === 'admin',
    nets: key === 'host-agent' ? 'เครื่อง host (loopback)' : key === 'switch' ? 'Downlink eno49 · 192.168.100.0/24 · VLAN 1' : 'อินเทอร์เน็ต (HTTPS)',
    ports: key === 'host-agent' ? '127.0.0.1:10050' : key === 'switch' ? '22/tcp SSH · 161/udp SNMPv3' : '—',
    st: key === 'admin' ? { k: 'ok', text: 'รับเรื่องทาง Discord · จัดการใน Zabbix' }
      : o ? { k: o.ok ? 'ok' : 'bad', text: o.detail + (o.ms != null ? ` · ${o.ms} ms` : '') } : { k: 'bad', text: 'อ่านค่าไม่ได้' },
  };
}
const all = Object.values(nodes);
const cnt = { ok: 0, warn: 0, bad: 0 };
for (const n of all) if (!n.person) cnt[n.st.k]++;

// ?view=status: JSON for the auto-refresh (recolour without reload).
if (view === 'status') {
  const out = { time: nowText, cnt, total: all.length, ids: all.map((n) => n.id).sort().join(','), error: invError, nodes: {} };
  for (const n of all) out.nodes[n.id] = n.st;
  return [{ json: { html: JSON.stringify(out), ctype: 'application/json; charset=utf-8' } }];
}

// ---- categories (หมวดหมู่): every node lands in exactly one ----
// Outside nodes take the pseudo group (__src top / __out bottom) of the category that lists them.
for (const c of CATEGORIES) if (String(c.project).startsWith('__')) for (const id of c.items) if (nodes[id]) nodes[id].project = c.project;
const cats = [];
const taken = new Set();
for (const c of CATEGORIES) {
  const items = c.items.filter((id) => nodes[id] && !taken.has(id) && nodes[id].project === c.project);
  items.forEach((id) => taken.add(id));
  if (items.length) cats.push({ ...c, items });
}
const GROUPS = { ...PSEUDO, ...PROJECTS };
const rowList = ROWS.map((r) => r.slice());
const projectKeys = rowList.flat();
for (const n of all) if (!projectKeys.includes(n.project)) { projectKeys.push(n.project); rowList[Math.min(2, rowList.length - 1)].push(n.project); }
for (const p of projectKeys) {
  const rest = all.filter((n) => n.project === p && !taken.has(n.id)).map((n) => n.id);
  if (!rest.length) continue;
  cats.push({ key: 'other-' + p, project: p, title: 'อื่น ๆ (ยังไม่จัดหมวด)', items: rest });
  rest.forEach((id) => taken.add(id));
}

// ---- layout (2026-12-02, compact): rows top -> bottom; inside a group the categories fill columns
// left -> right in workflow order, and short categories stack in one column (masonry) so the space
// under them is used. Rows keep their natural width (no stretching).
const CAT_W = W + CAT_PAD * 2, CAT_VGAP = 96, ROW_GAP = 144, FRAME_GAP = 144, HOST_PAD = 144, X0 = 60;
const frames = [];
const isDocker = (p) => !String(p).startsWith('__');
const catH = (c) => CAT_HEAD + c.items.length * (H + GAP) - GAP + CAT_PAD;
function pack(list) {  // -> columns of categories, no column taller than the tallest single category
  const target = Math.max(...list.map(catH)), cols = [];
  for (const c of list) {
    const col = cols[cols.length - 1];
    if (col && col.h + CAT_VGAP + catH(c) <= target) { col.items.push(c); col.h += CAT_VGAP + catH(c); }
    else cols.push({ items: [c], h: catH(c) });
  }
  return cols;
}
const rowsN = rowList.map((r) => r.map((p) => ({ p, list: cats.filter((c) => c.project === p) })).filter((f) => f.list.length)).filter((r) => r.length);
let yCur = 96, prevDocker = false;
for (const row of rowsN) {
  const docker = row.some((f) => isDocker(f.p));
  if (docker !== prevDocker) yCur += HOST_PAD;
  let x = X0, rowH = 0; const inRow = [];
  for (const f of row) {
    const cfg = GROUPS[f.p] || { title: `${f.p} (กลุ่มใหม่)`, color: '#8e8e93' };
    const cols = pack(f.list);
    cols.forEach((col, k) => {
      let cyy = yCur + FRAME_HEAD;
      for (const c of col.items) {
        c.x = x + FRAME_PAD + k * (CAT_W + COL_GAP); c.y = cyy; c.w = CAT_W; c.h = catH(c); c.color = cfg.color; c.frame = cfg.title;
        c.items.forEach((id, j) => { const n = nodes[id]; n.x = c.x + CAT_PAD; n.y = c.y + CAT_HEAD + j * (H + GAP); n.color = cfg.color; n.group = cfg.title; n.cat = c.title; });
        cyy += c.h + CAT_VGAP;
      }
    });
    const fw = FRAME_PAD * 2 + cols.length * CAT_W + (cols.length - 1) * COL_GAP;
    const fh = FRAME_HEAD + Math.max(...cols.map((c) => c.h)) + FRAME_PAD;
    const fr = { key: f.p, title: cfg.title, color: cfg.color, x, y: yCur, w: fw, h: fh, dashed: !isDocker(f.p), count: f.list.reduce((a, c) => a + c.items.length, 0) };
    frames.push(fr); inRow.push(fr); rowH = Math.max(rowH, fh); x += fw + FRAME_GAP;
  }
  for (const fr of inRow) fr.h = rowH;
  yCur += rowH + ROW_GAP; prevDocker = docker;
}
const docker = frames.filter((f) => !f.dashed);
const hx = Math.min(...docker.map((f) => f.x)) - 36, hy = Math.min(...docker.map((f) => f.y)) - 108;
const hw = Math.max(...docker.map((f) => f.x + f.w)) + 36 - hx, hh = Math.max(...docker.map((f) => f.y + f.h)) + 36 - hy;
const CANVAS_W = Math.max(...frames.map((f) => f.x + f.w), hx + hw) + 60, CANVAS_H = Math.max(...frames.map((f) => f.y + f.h)) + 60;

// ---- networks (live) ----
const nets = {};
for (const c of containers) for (const net of c.networks) (nets[net] = nets[net] || []).push(c.service);

const CSS = `
:root{color-scheme:light dark;--bg:#f5f5f7;--dot:#dcdce1;--card:#fff;--glass:rgba(255,255,255,.72);--lg-fill:rgba(255,255,255,.24);--lg-fill-p:rgba(255,255,255,.144);--lg-sheen-p:linear-gradient(160deg,rgba(255,255,255,.22),rgba(255,255,255,.05) 46%,rgba(255,255,255,.11));--lg-sheen:linear-gradient(160deg,rgba(255,255,255,.37),rgba(255,255,255,.08) 46%,rgba(255,255,255,.18));--lg-rim:rgba(255,255,255,.95);--lg-rim2:rgba(255,255,255,.45);--lg-in:inset 0 1px 0 rgba(255,255,255,.9),inset 0 -1px 1px rgba(255,255,255,.35);--lg-blur:8px;--lg-shadow:0 1px 1px rgba(0,0,0,.14),0 6px 14px -4px rgba(0,0,0,.28),0 24px 56px -12px rgba(0,0,0,.42);--card-shadow:0 1px 1px rgba(0,0,0,.1),0 10px 28px -8px rgba(0,0,0,.32);--lg-bd:brightness(1.06);--lg-solid:#fbfbfd;--fg:#1d1d1f;--mute:#6e6e73;--line:rgba(0,0,0,.09);--edge:#aeaeb2;--data:#0071e3;
--ok:#248a3d;--okdot:#34c759;--okbg:rgba(52,199,89,.12);--bad:#d70015;--baddot:#ff3b30;--badbg:rgba(255,59,48,.1);--warn:#a05a00;--warndot:#ffcc00;--warnbg:rgba(255,204,0,.16);
--flow:#ff2d55;--repl:#30b0c7;--mon:#ff9500;--probe:#af52de;--shadow:0 1px 2px rgba(0,0,0,.04),0 8px 28px rgba(0,0,0,.08)}
@media (prefers-color-scheme:dark){:root{--bg:#000;--dot:#2c2c2e;--card:#1c1c1e;--glass:rgba(28,28,30,.72);--lg-fill:rgba(44,44,48,.22);--lg-fill-p:rgba(44,44,48,.132);--lg-sheen-p:linear-gradient(160deg,rgba(255,255,255,.06),rgba(255,255,255,.012) 46%,rgba(255,255,255,.03));--lg-sheen:linear-gradient(160deg,rgba(255,255,255,.1),rgba(255,255,255,.02) 46%,rgba(255,255,255,.05));--lg-rim:rgba(255,255,255,.42);--lg-rim2:rgba(255,255,255,.14);--lg-in:inset 0 1px 0 rgba(255,255,255,.22),inset 0 -1px 1px rgba(255,255,255,.06);--lg-blur:8px;--lg-shadow:0 1px 1px rgba(0,0,0,.7),0 8px 18px -4px rgba(0,0,0,.75),0 28px 64px -10px rgba(0,0,0,.9);--card-shadow:0 1px 1px rgba(0,0,0,.6),0 12px 30px -8px rgba(0,0,0,.85);--lg-bd:brightness(.92);--lg-solid:#1c1c1e;--fg:#f5f5f7;--mute:#98989d;--line:rgba(255,255,255,.12);--edge:#636366;--data:#0a84ff;
--ok:#30d158;--okdot:#30d158;--okbg:rgba(48,209,88,.16);--bad:#ff453a;--baddot:#ff453a;--badbg:rgba(255,69,58,.18);--warn:#ffd60a;--warndot:#ffd60a;--warnbg:rgba(255,214,10,.16);
--flow:#ff375f;--repl:#40c8e0;--mon:#ff9f0a;--probe:#bf5af2;--shadow:0 1px 2px rgba(0,0,0,.4),0 10px 32px rgba(0,0,0,.5)}}
*{box-sizing:border-box}html,body{margin:0;height:100%}body{background:var(--bg);color:var(--fg);font:14px/1.47 -apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,"Noto Sans Thai","Helvetica Neue",system-ui,sans-serif;-webkit-font-smoothing:antialiased;letter-spacing:-.005em}
code{font-size:12.5px}`;
const head = (title) => `<!doctype html><html lang="th"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><meta name="theme-color" content="#f5f5f7" media="(prefers-color-scheme: light)"><meta name="theme-color" content="#000000" media="(prefers-color-scheme: dark)"><title>${title}</title><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Noto+Sans+Thai:wght@400;500;600&display=swap">`;
// ?view=org (2026-12-02): who holds which rights, from the curated ORG data (structure-data.json).
if (view === 'org') {
  const L = ORG.levels, SYS = ORG.systems;
  const badge = (lv, t) => `<span class="lv lv-${lv}" title="${esc(t || L[lv])}">${esc(L[lv])}</span>`;
  const card = (id) => { const a = ORG.actors[id]; if (!a) return '';
    const rows = SYS.filter(([k]) => a.perms[k]).map(([k, label]) => `<li><span class="sys">${esc(label)}</span>${badge(a.perms[k][0], a.perms[k][1])}<span class="det">${esc(a.perms[k][1])}</span></li>`).join('');
    const extra = (a.extra || []).map((x) => `<li class="ex">${esc(x)}</li>`).join('');
    return `<article class="actor${id === 'admin' ? ' top' : ''}"><h3>${esc(a.name)}</h3><p class="what">${esc(a.what)}</p><ul>${rows}${extra}</ul></article>`; };
  const tiers = ORG.tiers.map((t, i) => `<section class="tier"><div class="tl"><span class="tn">${i + 1}</span><div><h2>${esc(t.title)}</h2><p>${esc(t.note)}</p></div></div>
    <div class="cards">${t.actors.map(card).join('')}</div></section>`).join('<div class="spine" aria-hidden="true"><i></i><span>มอบหมายงานลงมา</span></div>');
  const ids = ORG.tiers.flatMap((t) => t.actors);
  const matrix = `<table><thead><tr><th scope="col">ใคร</th>${SYS.map(([, l]) => `<th scope="col">${esc(l)}</th>`).join('')}</tr></thead><tbody>${
    ids.map((id) => { const a = ORG.actors[id]; return `<tr><th scope="row">${esc(a.name)}</th>${SYS.map(([k]) => `<td>${a.perms[k] ? badge(a.perms[k][0], a.perms[k][1]) : '<span class="dash">—</span>'}</td>`).join('')}</tr>`; }).join('')}</tbody></table>`;
  const legend = Object.keys(L).map((k) => badge(k)).join(' ');
  const ocss = CSS + `
header{position:sticky;top:12px;z-index:3;margin:12px 12px 0;display:flex;flex-wrap:wrap;gap:8px 16px;align-items:center;padding:12px 20px;border-radius:26px;isolation:isolate;background:var(--lg-sheen),var(--lg-fill);-webkit-backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);box-shadow:var(--lg-in),var(--lg-shadow)}
header h1{font-size:21px;font-weight:600;letter-spacing:-.022em;margin:0}header nav{margin-left:auto;display:flex;gap:6px;flex-wrap:wrap}
header nav a{font-size:13px;border-radius:980px;padding:6px 15px;color:var(--fg);text-decoration:none;background:var(--lg-fill);box-shadow:var(--lg-in),0 1px 3px rgba(0,0,0,.12)}header nav a:hover{background:var(--data);color:#fff}
:focus-visible{outline:3px solid color-mix(in srgb,var(--data) 55%,transparent);outline-offset:2px}
main{max-width:1240px;margin:0 auto;padding:28px 20px 64px}
.lead{color:var(--mute);margin:0 0 28px;max-width:70ch}
.tier{display:grid;grid-template-columns:240px 1fr;gap:20px;align-items:start}
.tl{display:flex;gap:12px;position:sticky;top:96px}.tn{flex:none;width:30px;height:30px;border-radius:50%;display:grid;place-items:center;font-weight:600;background:var(--fg);color:var(--bg)}
.tl h2{font-size:19px;font-weight:600;letter-spacing:-.015em;margin:2px 0 4px}.tl p{margin:0;color:var(--mute);font-size:13.5px}
.cards{display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:14px}
.actor{background:var(--card);border-radius:18px;padding:16px 18px;box-shadow:var(--card-shadow)}
.actor.top{grid-column:1/-1;outline:2px solid var(--fg);outline-offset:-2px}
.actor h3{margin:0;font-size:17px;font-weight:600;letter-spacing:-.015em}.what{margin:2px 0 10px;color:var(--mute);font-size:13.5px}
.actor ul{list-style:none;margin:0;padding:0;display:grid;gap:8px}
.actor li{display:grid;grid-template-columns:auto auto 1fr;gap:4px 8px;align-items:baseline;font-size:13px}
.actor .sys{font-weight:600}.actor .det{grid-column:1/-1;color:var(--mute);font-size:12.5px}.actor .ex{display:block;color:var(--mute);font-size:12.5px;padding-left:12px;border-left:2px solid var(--line)}
.actor.top ul{grid-template-columns:repeat(auto-fill,minmax(320px,1fr))}
.lv{display:inline-block;border-radius:980px;padding:1px 9px;font-size:12px;font-weight:600;white-space:nowrap}
.lv-full{background:rgba(88,86,214,.14);color:#5856d6}.lv-write{background:rgba(0,113,227,.12);color:var(--data)}.lv-part{background:rgba(48,176,199,.15);color:#0f7f93}
.lv-read{background:var(--okbg);color:var(--ok)}.lv-none{background:var(--line);color:var(--mute)}.lv-over{background:var(--badbg);color:var(--bad)}
@media (prefers-color-scheme:dark){.lv-full{color:#a5a3ff}.lv-part{color:#64d2ff}}
.spine{display:flex;align-items:center;gap:10px;margin:10px 0 10px 14px;color:var(--mute);font-size:12.5px}
.spine i{display:block;width:2px;height:44px;background:var(--fg);opacity:.35;position:relative}
.spine i::after{content:"";position:absolute;left:-5px;bottom:-2px;border:6px solid transparent;border-top:8px solid var(--fg);border-bottom:0}
h2.sec{font-size:24px;font-weight:600;letter-spacing:-.02em;margin:56px 0 6px}
.tw{overflow-x:auto;border-radius:18px;box-shadow:var(--card-shadow);background:var(--card)}
table{border-collapse:collapse;width:100%;min-width:860px;font-size:13px}
th,td{padding:10px 12px;text-align:left;border-bottom:.5px solid var(--line)}thead th{font-weight:600;color:var(--mute);font-size:12.5px;position:sticky;top:0;background:var(--card)}
tbody th{font-weight:600;white-space:nowrap;position:sticky;left:0;background:var(--card)}.dash{color:var(--mute)}
.legend{margin:10px 0 14px;display:flex;flex-wrap:wrap;gap:6px}.foot{color:var(--mute);font-size:12.5px;margin-top:16px}
@media (max-width:760px){.tier{grid-template-columns:1fr}.tl{position:static}}`;
  const html = head('NORAS องค์กรและสิทธิ์') + `<style>${ocss}</style></head><body>
<header><h1>N.O.R.A.S. · ผังองค์กรและสิทธิ์</h1><nav aria-label="หน้าอื่น"><a href="?view=canvas">ผังโครงสร้าง</a><a href="?view=table">ตาราง</a><a href="?view=flow">ผังขั้นตอน</a></nav></header>
<main><p class="lead">ใครอยู่ลำดับไหน และแต่ละคนหรือแต่ละระบบทำอะไรกับส่วนไหนได้บ้าง สิทธิ์ไหลจากผู้ดูแลลงมา ระดับล่างได้สิทธิ์แคบกว่าระดับบนเสมอ</p>
${tiers}
<h2 class="sec">ใครทำอะไรได้บ้าง</h2><div class="legend">${legend}</div>
<div class="tw">${matrix}</div><p class="foot">${esc(ORG.checked)} · ชี้ที่ป้ายเพื่อดูรายละเอียด</p></main></body></html>`;
  return [{ json: { html, ctype: 'text/html; charset=utf-8' } }];
}
const errBanner = invError ? `<div class="err">อ่านโครงสร้างจาก Docker ไม่ได้: ${esc(invError)}</div>` : '';

// ---- orthogonal edge routing, like a workflow editor ----
// A* on a grid: lines turn at right angles, keep MARGIN away from every card and text
// label, never run along a line that is already there (they may only cross it at a right
// angle), and labels are placed where no card, label or earlier line is.
const G = 12, MARGIN = 20, STUB = 36, LANE_PEN = 4000, CROSS_PEN = 20, BEND_PEN = 24, BOX_PEN = 6, NEAR_PEN = 0;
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
// every title is a hard obstacle (CAT_HEAD leaves room for top ports under it); inside a category
// box a line pays BOX_PEN per cell, so it leaves the box the short way
const boxPen = new Uint8Array(GW * GH);
const catTitleW = (c) => Math.min(c.w - 24, [...c.title].length * 9.5 + 40);
for (const c of cats) { blockRect(c.x, c.y, c.w, c.h, 0, boxPen); blockRect(c.x + 8, c.y + 4, catTitleW(c), 30, 4);
  const first = nodes[c.items[0]]; first.tx0 = c.x + 8 + catTitleW(c) + 20; }
for (const f of frames) blockRect(f.x + 10, f.y + 8, Math.min(f.w - 20, [...`${f.title} · ${f.count} รายการ`].length * 12 + 40), FRAME_HEAD - 22, 2);  // the title shows the count too
blockRect(hx + 10, hy + 8, [...'เครื่อง N.O.R.A.S. · VM ของ Docker Desktop (desktop-linux)'].length * 12 + 40, 40, 2);

// Ports (2026-12-02): a line leaves from the card side that faces the other card: bottom -> top
// between rows, left/right inside a row. Each line gets its own slot on that side.
const DIRS = { R: 0, B: 1, L: 2, T: 3 };
function sides(a, b) {
  const A = nodes[a], B = nodes[b];
  if (B.y >= A.y + H + 40) return ['B', 'T'];
  if (A.y >= B.y + H + 40) return ['T', 'B'];
  return B.x >= A.x ? ['R', 'L'] : ['L', 'R'];
}
const ORDER = { flow: 0, repl: 1, data: 2, mon: 3, probe: 4 };
const edgeList = EDGES.filter(([a, b]) => nodes[a] && nodes[b]).map(([a, b, label, kind], idx) => ({ a, b, label, kind, idx, sd: sides(a, b) }))
  .sort((p, q) => ORDER[p.kind] - ORDER[q.kind] || p.idx - q.idx);
const portUse = {};
for (const e of edgeList) {
  for (const [end, id, side, other] of [['s', e.a, e.sd[0], e.b], ['t', e.b, e.sd[1], e.a]]) {
    const o = nodes[other], vert = side === 'T' || side === 'B';
    (portUse[id + side] = portUse[id + side] || []).push({ e, end, vert, ok: vert ? o.x : o.y });
  }
}
const SLOTS_H = Math.floor((H - 24) / G) + 1, SLOTS_W = Math.floor((W - 48) / G) + 1, STUB_V = 36;
for (const list of Object.values(portUse)) {
  list.sort((p, q) => p.ok - q.ok);
  list.forEach((u, k) => {
    const n = nodes[u.end === 's' ? u.e.a : u.e.b], side = u.e.sd[u.end === 's' ? 0 : 1];
    const x0 = side === 'T' && n.tx0 ? Math.max(n.x + 24, n.tx0) : n.x + 24;
    const SL = u.vert ? Math.max(1, Math.floor((n.x + W - 24 - x0) / G) + 1) : SLOTS_H;
    const step = list.length > 1 ? Math.max(1, Math.floor((SL - 1) / (list.length - 1))) : 0;
    let slot = list.length > 1 ? Math.min(SL - 1, k * step) : Math.floor((SL - 1) / 2);
    if (list.length > SL) slot = k % SL;
    u.e[u.end + 'p'] = u.vert ? cx(ci(x0) + slot) : cy(cj(n.y + 12) + slot);
    // ports nearer the middle exit further out, so the exits nest instead of crossing
    const nest = Math.floor((list.length - 1 - Math.abs(2 * k - (list.length - 1))) / 2);
    u.e[u.end + 'stub'] = u.vert ? STUB_V + Math.min(nest, 4) * G : STUB + nest * G * 2;
  });
}
// Reserve every stub (card side -> first turn) so no other line runs along or across it.
function stubOf(e, end) {
  const n = nodes[end === 's' ? e.a : e.b], side = e.sd[end === 's' ? 0 : 1], p = e[end + 'p'], L = e[end + 'stub'];
  if (side === 'R') return { side, x0: n.x + W, y0: p, x1: n.x + W + L, y1: p };
  if (side === 'L') return { side, x0: n.x, y0: p, x1: n.x - L, y1: p };
  if (side === 'B') return { side, x0: p, y0: n.y + H, x1: p, y1: n.y + H + L };
  return { side, x0: p, y0: n.y, x1: p, y1: n.y - L };
}

// Binary heap for A*.
function Heap() { this.a = []; }
Heap.prototype.push = function (p, v) { const a = this.a; a.push([p, v]); let i = a.length - 1; while (i) { const j = (i - 1) >> 1; if (a[j][0] <= a[i][0]) break; [a[i], a[j]] = [a[j], a[i]]; i = j; } };
Heap.prototype.pop = function () { const a = this.a, top = a[0], last = a.pop(); if (a.length) { a[0] = last; let i = 0; for (;;) { let l = 2 * i + 1, r = l + 1, m = i; if (l < a.length && a[l][0] < a[m][0]) m = l; if (r < a.length && a[r][0] < a[m][0]) m = r; if (m === i) break; [a[i], a[m]] = [a[m], a[i]]; i = m; } } return top[1]; };
const DX = [1, 0, -1, 0], DY = [0, 1, 0, -1];
const HW = 1.6;  // weighted A*: a little less optimal, much faster
const portEnd = new Int32Array(GW * GH);  // stub end cell -> owner edge index + 1 (others keep off it)
function astar(si, sj, ti, tj, sdir, tdir, box, own, hard) {
  // search only a box around both ends first (fast); the caller retries without it if needed
  const bi0 = box ? Math.min(si, ti) - box : 0, bi1 = box ? Math.max(si, ti) + box : GW - 1, bj0 = box ? Math.min(sj, tj) - box : 0, bj1 = box ? Math.max(sj, tj) + box : GH - 1;
  const N = GW * GH, best = new Float64Array(N * 4).fill(Infinity), prev = new Int32Array(N * 4).fill(-1);
  const h = new Heap();
  const start = (sj * GW + si) * 4 + sdir;
  best[start] = 0; h.push(HW * (Math.abs(ti - si) + Math.abs(tj - sj)), start);
  let pops = 0;
  while (h.a.length) {
    const st = h.pop(), cell = st >> 2, d = st & 3, i = cell % GW, j = (cell / GW) | 0, g = best[st];
    // the stub end may be reached from any side: cards stacked 72 px apart leave no room to line up first
    if (i === ti && j === tj) {
      const pts = []; let x = st;
      while (x !== -1) { const c = x >> 2; pts.push([c % GW, (c / GW) | 0]); x = prev[x]; }
      return pts.reverse();
    }
    if (++pops > 3000000) break;
    for (let nd = 0; nd < 4; nd++) {
      if (nd === ((d + 2) & 3)) continue;
      const ni = i + DX[nd], nj = j + DY[nd];
      if (ni < 0 || nj < 0 || ni >= GW || nj >= GH || ni < bi0 || ni > bi1 || nj < bj0 || nj > bj1) continue;
      const nc = nj * GW + ni;
      if (blocked[nc] && !(ni === ti && nj === tj)) continue;
      if (hard && labelMask[nc]) continue;  // first try: never through a line label
      let cost = 1 + (nd !== d ? BEND_PEN : 0) + (labelMask[nc] ? LABEL_PEN : 0) + (boxPen[nc] ? BOX_PEN : 0) + (portEnd[nc] && portEnd[nc] !== own ? (hard ? Infinity : LANE_PEN) : 0);
      const horiz = nd === 0 || nd === 2;
      if (horiz ? useH[nc] : useV[nc]) { if (hard) continue; cost += LANE_PEN; }  // would run on top of a line
      else if (horiz ? (useH[nc - GW] || useH[nc + GW]) : (useV[nc - 1] || useV[nc + 1])) cost += NEAR_PEN;  // right next to a parallel line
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
      const cands = sg.hz ? [[mx - w / 2, my - h - 9], [mx - w / 2, my + 9], [mx - w / 2, my - h - 33], [mx - w / 2, my + 33]]
                          : [[mx + 10, my - h / 2], [mx - w - 10, my - h / 2], [mx + 34, my - h / 2], [mx - w - 34, my - h / 2]];
      for (const [x, y] of cands) if (rectFree(x, y, w, h)) { blockRect(x, y, w, h, 6, labelMask); return { x, y, w, h }; }
    }
  }
  if (e.kind !== 'flow') return null;
  // a step number must show: look a little further from the line for a free spot first
  for (const sg of segs) for (let t = 1; t < 8; t++) for (const oy of [-48, 24, -72, 48, -96, 72]) for (const ox of [0, -60, 60, -120, 120]) {
    const mx = sg.x1 + (sg.x2 - sg.x1) * t / 8, my = sg.y1 + (sg.y2 - sg.y1) * t / 8, x = mx - w / 2 + ox, y = my + oy;
    if (rectFree(x, y, w, h)) { blockRect(x, y, w, h, 6, labelMask); return { x, y, w, h }; }
  }
  // a flow step number must always show: longest horizontal segment, clear of cards
  const sg = segs.find((q) => q.hz) || segs[0];
  const x = (sg.x1 + sg.x2) / 2 - w / 2, y = sg.y1 - h - 9;
  blockRect(x, y, w, h, 6, labelMask);
  return { x, y, w, h };
}
for (const e of edgeList) for (const end of ['s', 't']) {
  const st = stubOf(e, end);
  // other lines may cross a stub at a right angle but never run along it
  if (st.y0 === st.y1) for (let i = Math.min(ci(st.x0), ci(st.x1)); i <= Math.max(ci(st.x0), ci(st.x1)); i++) useH[cj(st.y0) * GW + i] = 1;
  else for (let j = Math.min(cj(st.y0), cj(st.y1)); j <= Math.max(cj(st.y0), cj(st.y1)); j++) useV[j * GW + ci(st.x0)] = 1;
  portEnd[cj(st.y1) * GW + ci(st.x1)] = e.idx + 1;
}
// Routes depend only on the structure (which nodes, where, which lines), not on status,
// so they are cached in the workflow's static data and recomputed only when it changes.
let ROUTES = [];
let routeCache = null;
try { routeCache = $getWorkflowStaticData('global'); } catch (e) {}
const routeKey = JSON.stringify([all.map((n) => [n.id, n.x, n.y]), EDGES, CANVAS_W, CANVAS_H, 'r7']);
if (view === 'table') {
  // the table view does not draw lines
} else if (routeCache && routeCache.routeKey === routeKey && Array.isArray(routeCache.routes)) {
  ROUTES = routeCache.routes;
} else for (const e of edgeList) {
  const s0 = stubOf(e, 's'), t0 = stubOf(e, 't');
  const si = ci(s0.x1), sj = cj(s0.y1), ti = ci(t0.x1), tj = cj(t0.y1);
  const sdir = DIRS[e.sd[0]], tdir = (DIRS[e.sd[1]] + 2) & 3;  // leave away from the card, arrive moving toward it
  const cells = astar(si, sj, ti, tj, sdir, tdir, 30, e.idx + 1, true) || astar(si, sj, ti, tj, sdir, tdir, 0, e.idx + 1, true) || astar(si, sj, ti, tj, sdir, tdir, 0, e.idx + 1, false);
  let pts;
  if (cells) pts = [[s0.x0, s0.y0], ...corners(cells), [t0.x0, t0.y0]];
  else pts = [[s0.x0, s0.y0], [s0.x1, s0.y1], [t0.x1, s0.y1], [t0.x1, t0.y1], [t0.x0, t0.y0]];
  pts = pts.filter((p, k) => k === 0 || p[0] !== pts[k - 1][0] || p[1] !== pts[k - 1][1]);
  markLine(pts);
  const lab = placeLabel(e, pts);
  ROUTES.push({ a: e.a, b: e.b, label: e.label, kind: e.kind, d: rounded(pts), pts, lab, ok: !!cells });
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
  const frameSvg = [{ x: hx, y: hy, w: hw, h: hh, color: '#8e8e93', dashed: true, title: 'เครื่อง N.O.R.A.S. · VM ของ Docker Desktop (desktop-linux)', host: true }, ...frames].map((f) => `
    <g class="frame${f.dashed ? ' dashed' : ''}${f.host ? ' host' : ''}">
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
    return `<g class="e e-${r.kind}" data-a="${esc(r.a)}" data-b="${esc(r.b)}" data-routed="${r.ok ? 1 : 0}" data-kind="${r.kind}" data-pts="${esc(JSON.stringify(r.pts || []))}"><path d="${r.d}" marker-end="url(#a-${r.kind})"/>${lab}</g>`;
  }).join('');
  const cards = all.map((n) => `
    <g class="node st-${n.st.k}" transform="translate(${n.x},${n.y})" tabindex="0" data-id="${esc(n.id)}"
       data-name="${esc(n.name)}" data-cat="${esc(n.cat)}" data-container="${esc(n.container)}" data-group="${esc(n.group)}" data-role="${esc(n.role)}" data-image="${esc(n.image)}" data-nets="${esc(n.nets)}" data-ports="${esc(n.ports)}" data-status="${esc(n.st.text)}">
      <title>${esc(n.name)} — ${esc(n.st.text)}</title>
      <rect class="card" width="${W}" height="${H}" rx="18"/>
      <rect class="stripe" x="10" y="14" width="4" height="${H - 28}" rx="2" style="fill:${n.color}"/>
      <circle class="dot" cx="${W - 22}" cy="24" r="8"/>
      <text class="nm" x="22" y="32">${esc(cut(n.name, 24))}</text>
      ${wrap(n.role, 36, 2).map((t, i) => `<text class="rl" x="22" y="${56 + i * 19}">${esc(t)}</text>`).join('')}
      <text class="sl" x="22" y="${H - 12}">${esc(cut(n.st.text, 40))}</text>
    </g>`).join('');
  const marker = (k) => `<marker id="a-${k}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" class="m-${k}"/></marker>`;
  const kinds = [['flow', 'ลำดับ alert', 'var(--flow)'], ['data', 'ข้อมูล', 'var(--data)'], ['repl', 'replication', 'var(--repl)'], ['mon', 'การตรวจ', 'var(--mon)'], ['probe', 'n8n ตรวจ', 'var(--probe)']];
  const toggles = kinds.map(([k, l, c]) => `<label><input type="checkbox" data-kind="${k}"${k === 'flow' ? ' checked' : ''}><span class="sw" style="background:${c}"></span>${l}</label>`).join('');
  const navHtml = frames.map((f) => `<div class="nf"><button class="nfb" data-bb="${f.x},${f.y},${f.w},${f.h}" style="color:${f.color}">${esc(f.title)}</button>${
    cats.filter((c) => c.frame === f.title).map((c) => `<button class="nc" data-bb="${c.x},${c.y},${c.w},${c.h}" data-items="${esc(c.items.join(','))}"><span class="nd"></span>${esc(c.title)} <em>${c.items.length}</em></button>`).join('')}</div>`).join('');
  const netList = Object.keys(nets).sort().map((n) => `<li><code>${esc(n)}</code> <span>(${nets[n].length})</span> — ${esc(nets[n].join(', '))}</li>`).join('');

  const css = CSS + `
header{position:fixed;top:12px;left:12px;right:12px;z-index:3;display:flex;flex-wrap:wrap;gap:8px 16px;align-items:center;padding:12px 20px;border-radius:26px}
/* Liquid glass: only the control layer (header, panels, buttons) is glass; content cards stay solid. */
header,#nav,#probs,.box,#info{isolation:isolate;background:var(--lg-sheen),var(--lg-fill);-webkit-backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);backdrop-filter:blur(var(--lg-blur)) saturate(160%) var(--lg-bd);border:0;box-shadow:var(--lg-in),var(--lg-shadow)}
header::before,#nav::before,#probs::before,.box::before,#info::before{content:"";position:absolute;inset:0;border-radius:inherit;padding:1px;pointer-events:none;z-index:-1;background:linear-gradient(145deg,var(--lg-rim),transparent 38%,transparent 62%,var(--lg-rim2));-webkit-mask:linear-gradient(#000 0 0) content-box,linear-gradient(#000 0 0);-webkit-mask-composite:xor;mask-composite:exclude}
.tools button,.tools a,.tools select,.pmin,header>a{position:relative;background:var(--lg-sheen),var(--lg-fill);-webkit-backdrop-filter:blur(4px) saturate(150%);backdrop-filter:blur(4px) saturate(150%);box-shadow:var(--lg-in),0 1px 3px rgba(0,0,0,.08),inset 0 0 0 .5px var(--lg-rim2)}
@media (prefers-reduced-transparency:reduce){header,#nav,#probs,.box,#info,.tools button,.tools a,.tools select,.pmin,header>a{background:var(--lg-solid);-webkit-backdrop-filter:none;backdrop-filter:none}}
@media (prefers-reduced-motion:no-preference){.tools button,.tools a,.tools select,.pmin,header>a{transition:transform .18s cubic-bezier(.3,.7,.4,1.4),background .15s,color .15s}.tools button:active,.tools a:active,.tools select:active,.pmin:active,header>a:active{transform:scale(.96)}}
header h1{font-size:21px;font-weight:600;letter-spacing:-.022em;margin:0}header .sub{color:var(--mute);font-size:12.5px}
.chip{border-radius:980px;padding:3px 11px;font-size:12.5px;font-weight:600}.c-ok{color:var(--ok);background:var(--okbg)}.c-bad{color:var(--bad);background:var(--badbg)}.c-warn{color:var(--warn);background:var(--warnbg)}
.tg{display:flex;flex-wrap:wrap;gap:4px 14px;font-size:12.5px;color:var(--mute)}.tg label{display:flex;gap:6px;align-items:center;cursor:pointer}.tg input{accent-color:var(--data);margin:0}
.sw{display:inline-block;width:18px;height:4px;border-radius:2px}
.tools{margin-left:auto;display:flex;gap:6px;flex-wrap:wrap}.tools button,.tools a,.tools select{font:inherit;font-size:13px;border:0;color:var(--fg);border-radius:980px;padding:6px 15px;cursor:pointer;text-decoration:none}
.tools button:hover,.tools a:hover{background:var(--data);color:#fff}
:focus-visible{outline:3px solid color-mix(in srgb,var(--data) 55%,transparent);outline-offset:2px}
.err{position:fixed;top:76px;left:20px;right:20px;z-index:5;background:var(--badbg);color:var(--bad);border-radius:14px;padding:12px 16px;font-weight:600}
#cv{position:fixed;inset:0;width:100%;height:100%;cursor:grab;touch-action:none;-webkit-user-select:none;user-select:none}#cv.grab{cursor:grabbing}
.frame rect{fill:color-mix(in srgb,var(--fc) 9%,var(--card));fill-opacity:.71;stroke:var(--fc);stroke-opacity:.35;stroke-width:1.5}.frame.dashed rect{stroke-dasharray:8 8}.frame.host rect{fill:var(--fc);fill-opacity:.015}.frame text{font-size:22px;font-weight:600;letter-spacing:-.02em}
.cat rect{fill:var(--card);fill-opacity:.9;stroke:var(--line);stroke-width:1}.ct{font-size:16px;font-weight:600;letter-spacing:-.01em;fill:var(--fg)}.cs{font-size:13px;font-weight:600;fill:var(--ok)}.cat.c-bad .cs{fill:var(--bad)}.cat.c-warn .cs{fill:var(--warn)}
.e path{fill:none;stroke:var(--data);stroke-width:2;stroke-opacity:.75;stroke-linecap:round;stroke-linejoin:round}.e-flow path{stroke:var(--flow);stroke-width:3.2;stroke-opacity:1}.e-repl path{stroke:var(--repl);stroke-dasharray:7 5;stroke-width:2}
.e-mon path{stroke:var(--mon);stroke-width:2.6;stroke-opacity:1;stroke-dasharray:.5 6}.e-probe path{stroke:var(--probe);stroke-dasharray:5 5;stroke-opacity:.8}
.m-flow{fill:var(--flow)}.m-data{fill:var(--data)}.m-repl{fill:var(--repl)}.m-mon{fill:var(--mon)}.m-probe{fill:var(--probe)}
.lab rect{fill:var(--flow)}.lab text{fill:#fff;font-size:13px;font-weight:600}.lab2 rect{fill:var(--card);stroke:var(--line)}.lab2 text{fill:var(--mute);font-size:12.5px;font-weight:500}
.e-mon .lab2 text{fill:var(--mon);font-weight:600}
svg.focus .e{opacity:.1}svg.focus .e.hi{opacity:1}svg.focus .e.hi path{stroke-width:3.6}
svg.hide-flow .e-flow,svg.hide-data .e-data,svg.hide-repl .e-repl,svg.hide-mon .e-mon,svg.hide-probe .e-probe{display:none}
svg.focus g.e.hi{display:inline!important}  /* a selected card shows all its lines, even hidden types */
.node{cursor:pointer}.node .card{fill:var(--card);stroke:var(--line);stroke-width:1;filter:drop-shadow(0 1px 1px rgba(0,0,0,.12)) drop-shadow(0 10px 18px rgba(0,0,0,.26))}
.node:hover .card,.node.sel .card{stroke:var(--data);stroke-width:2}
.st-bad .card{stroke:var(--baddot);stroke-width:2.5}.st-warn .card{stroke:var(--warndot);stroke-width:2;stroke-dasharray:6 5}
.stripe{opacity:.9}
.dot{fill:var(--mute)}.st-ok .dot{fill:var(--okdot)}.st-bad .dot{fill:var(--baddot)}.st-warn .dot{fill:var(--warndot)}
.nm{font-size:18px;font-weight:600;letter-spacing:-.015em;fill:var(--fg)}.rl{font-size:14px;fill:var(--mute)}.sl{font-size:13px;font-weight:500;fill:var(--mute)}.st-ok .sl{fill:var(--ok)}.st-bad .sl{fill:var(--bad)}.st-warn .sl{fill:var(--warn)}
#info,.box,#nav,#probs{border-radius:22px;background:var(--lg-sheen-p),var(--lg-fill-p)}
#info{position:fixed;right:20px;bottom:20px;z-index:4;width:min(400px,calc(100% - 40px));padding:16px 18px}
#info[hidden]{display:none}#info h3{margin:0 0 2px;font-size:17px;font-weight:600;letter-spacing:-.015em}#info .g{color:var(--mute);font-size:12.5px;margin-bottom:10px}#info dl{margin:0;display:grid;grid-template-columns:82px 1fr;gap:6px 10px;font-size:13px}#info dt{color:var(--mute)}#info dd{margin:0;word-break:break-word}
#info button{position:absolute;top:10px;right:12px;width:26px;height:26px;border:0;border-radius:50%;background:var(--line);color:var(--mute);font-size:15px;line-height:1;cursor:pointer}
.box{position:fixed;left:20px;bottom:20px;z-index:2;max-width:min(520px,calc(100% - 40px));max-height:45vh;overflow:auto;padding:12px 16px;font-size:12.5px}
.box summary{cursor:pointer;font-weight:600;font-size:13px}.box ol,.box ul{margin:6px 0 6px;padding-left:18px}.box li span{color:var(--mute)}
#nav{position:fixed;left:14px;top:var(--top,84px);z-index:2;width:260px;max-height:calc(100% - var(--top,84px) - 76px);overflow:auto;padding:8px}
#nav h2{font-size:13px;font-weight:600;margin:4px 8px 6px;color:var(--mute)}#nav button{display:flex;align-items:center;gap:8px;width:100%;text-align:left;font:inherit;border:0;background:none;color:var(--fg);border-radius:10px;padding:6px 8px;cursor:pointer}
#nav button:hover{background:var(--line)}.nfb{font-weight:600 !important;font-size:13.5px;letter-spacing:-.01em}.nc{font-size:14px;padding-left:18px !important}.nc em{margin-left:auto;color:var(--mute);font-style:normal;font-size:12px}
.nd{width:9px;height:9px;border-radius:50%;background:var(--okdot);flex:none}.nc.c-bad .nd{background:var(--baddot)}.nc.c-warn .nd{background:var(--warndot)}
#navt{display:none}
.ph{display:flex;align-items:center;gap:8px}.ph h2{flex:1}
.pmin{flex:none;width:26px;height:26px;border:0 !important;border-radius:50% !important;color:var(--mute);font:600 15px/1 -apple-system,system-ui;cursor:pointer;padding:0 !important;display:inline-flex !important;justify-content:center;align-items:center}
.panel.collapsed .pbody{display:none}.panel.collapsed{width:auto !important;max-width:calc(100% - 24px);padding:6px 8px 6px 14px !important}.panel.collapsed h2{margin:2px 0 !important}
#nav .pmin{width:26px;padding:0}#nav .ph h2{margin:4px 8px 6px}
#probs.collapsed.has-bad{background:var(--badbg)}#probs.collapsed.has-bad h2{color:var(--bad)}
#probs{position:fixed;right:14px;top:var(--top,84px);z-index:3;width:min(380px,calc(100% - 28px));max-height:calc(55% - 40px);overflow:auto;padding:10px 16px}
#probs h2{font-size:14px;font-weight:600;margin:6px 0}#probs small{font-weight:400;color:var(--mute)}#probs ul{list-style:none;margin:0 0 8px;padding:0}
#probs li{display:flex;gap:8px;align-items:flex-start;padding:7px 4px;border-top:.5px solid var(--line);font-size:13.5px;cursor:pointer}#probs li:first-child{border-top:0}
#probs li b{white-space:nowrap;font-weight:600}#probs li .t{color:var(--mute);font-size:12px;white-space:nowrap;margin-right:6px}#probs .none{color:var(--ok);cursor:default}
#probs .pd{width:9px;height:9px;border-radius:50%;margin-top:6px;flex:none;background:var(--baddot)}#probs .pd.warn{background:var(--warndot)}#probs .pd.ok{background:var(--okdot)}
#probs.has-bad{box-shadow:var(--lg-in),0 0 0 2px var(--baddot),var(--lg-shadow)}
@media (prefers-reduced-motion:no-preference){.tools button,.tools a,#nav button{transition:background .15s,color .15s}}
header h1{display:flex;align-items:center;gap:10px}
.livep{display:none;align-items:center;gap:6px;font-size:12px;font-weight:600;letter-spacing:0;color:var(--ok);background:var(--okbg);border-radius:980px;padding:2px 10px 2px 8px}
.livep i{width:7px;height:7px;border-radius:50%;background:var(--okdot)}
header.is-live .livep{display:inline-flex}
@media (prefers-reduced-motion:no-preference){header.is-live .livep i{animation:lp 2s ease-in-out infinite}@keyframes lp{0%,100%{box-shadow:0 0 0 0 color-mix(in srgb,var(--okdot) 60%,transparent)}50%{box-shadow:0 0 0 5px transparent}}}
.hmin{margin-left:4px}
header.collapsed{padding:8px 10px 8px 18px;gap:10px;left:auto;max-width:calc(100% - 24px)}
header.collapsed .sub,header.collapsed .tg,header.collapsed .tools{display:none}
header.collapsed h1{font-size:16px}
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
function zoomTo(b,maxScale){var hh=hdr.getBoundingClientRect().bottom,lp=leftPad(),r=svg.getBoundingClientRect(),aw=r.width-lp,ah=r.height-hh;
 var s=Math.max(b[2]/aw,b[3]/ah)*1.06;if(maxScale)s=Math.max(s,1/maxScale);
 vb=[b[0]-(aw*s-b[2])/2-lp*s,b[1]-(ah*s-b[3])/2-hh*s,r.width*s,r.height*s];set();}
function fit(){zoomTo(full);}
// Start readable: if the whole canvas would be too small to read, start at about 85 % from the top left.
function readable(){var hh=hdr.getBoundingClientRect().bottom,lp=leftPad(),r=svg.getBoundingClientRect(),aw=r.width-lp,ah=r.height-hh;
 var s=Math.max(full[2]/aw,full[3]/ah)*1.06;if(1/s>=0.62){fit();return;}s=1/0.85;vb=[-lp*s,-hh*s+10,r.width*s,r.height*s];set();}
function setTop(){document.documentElement.style.setProperty('--top',(hdr.getBoundingClientRect().bottom+12)+'px');}setTop();
if(document.fonts&&document.fonts.ready)document.fonts.ready.then(setTop);window.addEventListener('resize',setTop);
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
 var b=el.querySelector('.pmin');if(b){b.textContent=on?'+':'−';b.setAttribute('aria-expanded',on?'false':'true');b.title=on?'ขยาย':'ย่อ';}
 if(id==='hdr'&&typeof setTop==='function')setTop();}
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
// Drag pans from anywhere (cards too) and never selects text; a click without movement
// still opens a card. 2026-11-30 (user request: left-drag must not highlight text).
var noClick=false;
svg.addEventListener('pointerdown',function(e){if(e.button!==0)return;e.preventDefault();noClick=false;var s=window.getSelection&&window.getSelection();if(s&&s.rangeCount)s.removeAllRanges();
 drag={x:e.clientX,y:e.clientY,v:vb.slice(),k:1/svg.getScreenCTM().a,id:e.pointerId,moved:false};});
svg.addEventListener('pointermove',function(e){if(!drag)return;var dx=e.clientX-drag.x,dy=e.clientY-drag.y;
 if(!drag.moved){if(dx*dx+dy*dy<16)return;drag.moved=true;svg.classList.add('grab');try{svg.setPointerCapture(drag.id);}catch(_){}}
 vb[0]=drag.v[0]-dx*drag.k;vb[1]=drag.v[1]-dy*drag.k;set();});
svg.addEventListener('click',function(e){if(noClick){noClick=false;e.stopPropagation();e.preventDefault();}},true);
svg.addEventListener('selectstart',function(e){e.preventDefault();});
function end(){if(drag&&drag.moved)noClick=true;drag=null;svg.classList.remove('grab');}
svg.addEventListener('pointerup',end);svg.addEventListener('pointercancel',end);
svg.addEventListener('wheel',function(e){e.preventDefault();var p=pt(e);zoom(e.deltaY>0?1.12:1/1.12,p.x,p.y);},{passive:false});
document.getElementById('zin').onclick=function(){zoom(1/1.25,vb[0]+vb[2]/2,vb[1]+vb[3]/2);};
document.getElementById('zout').onclick=function(){zoom(1.25,vb[0]+vb[2]/2,vb[1]+vb[3]/2);};
document.getElementById('zfit').onclick=fit;
document.getElementById('zread').onclick=readable;
document.querySelectorAll('input[data-kind]').forEach(function(cb){function apply(){svg.classList.toggle('hide-'+cb.dataset.kind,!cb.checked);}apply();cb.addEventListener('change',apply);});
var info=document.getElementById('info'),sel=null;
function show(n){if(sel)sel.classList.remove('sel');sel=n;n.classList.add('sel');var d=n.dataset;svg.classList.add('focus');
 document.querySelectorAll('.e').forEach(function(e){e.classList.toggle('hi',e.dataset.a===d.id||e.dataset.b===d.id);});if(window.NORAS_REHOP)window.NORAS_REHOP();
 ['name','cat','container','group','role','image','nets','ports','status'].forEach(function(k){document.getElementById('i-'+k).textContent=d[k];});info.hidden=false;}
window.NORAS_API={svg:svg,pt:pt,W:${W},H:${H},G:${G}};
document.querySelectorAll('.node').forEach(function(n){n.addEventListener('click',function(){if(document.body.classList.contains('editing'))return;show(n);});n.addEventListener('keydown',function(e){if(e.key==='Enter')show(n);});});
document.getElementById('iclose').onclick=function(){info.hidden=true;if(sel)sel.classList.remove('sel');svg.classList.remove('focus');if(window.NORAS_REHOP)window.NORAS_REHOP();};
var rf=document.getElementById('rf'),tst=document.getElementById('t-st'),timer=null,left=0,busy=false,mode='fetch',LIVE_S=3;
// Live = status JSON every 3 s, recoloured in place. If the browser blocks that request, fall back to a page reload every 30 s.
function live(){return rf.value==='live'&&mode==='fetch';}function iv(){return rf.value==='live'?(mode==='fetch'?LIVE_S:30):+rf.value;}
function liveUi(){hdr.classList.toggle('is-live',live());}
function stamp(t){tst.textContent=t;}
function saveView(){var k=[];document.querySelectorAll('input[data-kind]').forEach(function(cb){if(cb.checked)k.push(cb.dataset.kind);});
 var h='v='+vb.map(function(n){return Math.round(n);}).join(',')+'&up='+rf.value+'&ln='+k.join(',')+(sel&&!info.hidden?'&sel='+encodeURIComponent(sel.dataset.id):'')+'&m='+mode
  +'&c='+Object.keys(collapsed).filter(function(k){return collapsed[k];}).join(',')
  +'&ps='+encodeURIComponent(Object.entries(snapshot()).filter(function(e){return e[1]!=='ok';}).map(function(e){return e[0]+':'+e[1];}).join(','))
  +'&h='+encodeURIComponent(hist.map(function(h){return h.join('~');}).join('|'));
 try{history.replaceState(null,'','#'+h);}catch(e){location.hash=h;}}
function reloadPage(){saveView();location.reload();}
function setChips(c){document.getElementById('c-ok').textContent='ปกติ '+c.ok;document.getElementById('c-warn').textContent='เฝ้าระวัง '+c.warn;document.getElementById('c-bad').textContent='ผิดปกติ '+c.bad;}
function refresh(){if(mode==='reload'){reloadPage();return;}if(busy)return;busy=true;if(!live())stamp('· กำลังตรวจ…');
 fetch('?view=status',{cache:'no-store'}).then(function(r){if(!r.ok)throw new Error('HTTP '+r.status);return r.json();}).then(function(j){
  if(j.ids!==IDS){reloadPage();return;}  // a container was added/removed: redraw the structure
  var before=snapshot();document.getElementById('t-now').textContent=j.time;setChips(j.cnt);
  document.querySelectorAll('.node').forEach(function(n){var s=j.nodes[n.dataset.id];if(!s)return;
   n.classList.remove('st-ok','st-bad','st-warn');n.classList.add('st-'+s.k);n.dataset.status=s.text;
   n.querySelector('title').textContent=n.dataset.name+' — '+s.text;var sl=n.querySelector('.sl');sl.textContent=s.text.length>40?s.text.slice(0,39)+'…':s.text;});
  catStatus();renderProblems();diff(before,snapshot());
  if(sel&&!info.hidden)document.getElementById('i-status').textContent=sel.dataset.status;
  stamp('');busy=false;left=iv();}).catch(function(){busy=false;mode='reload';reloadPage();});}
function tick(){if(!iv()){stamp('');return;}if(document.hidden||window.NORAS_PAUSED)return;left--;if(left<=0)refresh();else if(!busy&&!live())stamp('· รีเฟรชใน '+left+' วิ');}
function arm(){clearInterval(timer);left=iv();stamp('');liveUi();if(left)timer=setInterval(tick,1000);}
rf.addEventListener('change',arm);document.getElementById('rnow').onclick=refresh;
document.addEventListener('visibilitychange',function(){if(!document.hidden&&iv())refresh();});
readable();
(function(){var p={};location.hash.slice(1).split('&').forEach(function(kv){var i=kv.indexOf('=');if(i>0)p[kv.slice(0,i)]=decodeURIComponent(kv.slice(i+1));});
 if(p.v){var a=p.v.split(',').map(Number);if(a.length===4&&a.every(isFinite)&&a[2]>0&&a[3]>0){vb=a;set();}}
 if(p.up&&rf.querySelector('option[value="'+p.up+'"]'))rf.value=p.up;
 if(p.ln!==undefined){var on=p.ln.split(',');document.querySelectorAll('input[data-kind]').forEach(function(cb){cb.checked=on.indexOf(cb.dataset.kind)>=0;cb.dispatchEvent(new Event('change'));});}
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
  <defs><pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse"><circle cx="1.5" cy="1.5" r="1.1" style="fill:var(--dot)"/></pattern>
    ${['flow', 'data', 'repl', 'mon', 'probe'].map(marker).join('')}</defs>
  <rect x="-5000" y="-5000" width="12000" height="12000" fill="url(#dots)"/>
  ${frameSvg}<g class="edges">${edges}</g><g class="nodes">${cards}</g>
</svg>
<header id="hdr">
  <div><h1>N.O.R.A.S. · ผังโครงสร้างโปรเจค <span class="livep" title="สถานะอัปเดตเองทุก 3 วินาที"><i></i>Live</span></h1><div class="sub">อ่านจากระบบจริงเมื่อ <span id="t-now">${esc(nowText)}</span> <span id="t-st"></span> · ${containers.length} container · ลากเพื่อเลื่อน · scroll เพื่อซูม · คลิกเพื่อดูรายละเอียด</div></div>
  <span class="chip c-ok" id="c-ok">ปกติ ${cnt.ok}</span><span class="chip c-warn" id="c-warn">เฝ้าระวัง ${cnt.warn}</span><span class="chip c-bad" id="c-bad">ผิดปกติ ${cnt.bad}</span>
  <div class="tg">${toggles}</div>
  <div class="tools"><select id="rf" title="อัปเดตสถานะ"><option value="live" selected>Live</option><option value="0">หยุดอัปเดต</option><option value="10">ทุก 10 วิ</option><option value="30">ทุก 30 วิ</option><option value="60">ทุก 1 นาที</option><option value="300">ทุก 5 นาที</option></select><button id="rnow" title="รีเฟรชตอนนี้">⟳</button><button id="zin" title="ขยาย">＋</button><button id="zout" title="ย่อ">－</button><button id="zread">ขนาดอ่านง่าย</button><button id="zfit">ดูทั้งหมด</button><button id="edit" aria-pressed="false" title="แก้ไขผัง: แทรกรูปทรง ข้อความ เส้น และจัดเส้นใหม่">แก้ไขผัง</button><button id="navt">หมวดหมู่</button><a href="?view=table">ตาราง</a><a href="?view=flow">ผังขั้นตอน</a><a href="?view=org">องค์กรและสิทธิ์</a></div>
  <button class="pmin hmin" data-panel="hdr" title="ย่อ" aria-expanded="true" aria-label="ย่อ / ขยายแถบหัว">−</button>
</header>
${errBanner}
<nav id="nav" class="panel"><div class="ph"><h2>หมวดหมู่ (คลิกเพื่อไปดู)</h2><button class="pmin" data-panel="nav" title="ย่อ / ขยาย" aria-expanded="true">−</button></div><div class="pbody">${navHtml}</div></nav>
<section id="probs" class="panel"><div class="ph"><h2>ระบบที่มีปัญหาตอนนี้ <span id="pcount"></span></h2><button class="pmin" data-panel="probs" title="ย่อ / ขยาย" aria-expanded="true">−</button></div>
<div class="pbody"><ul id="plist"></ul>
<h2>ความเปลี่ยนแปลงล่าสุด <small>(ตั้งแต่เปิดหน้านี้)</small></h2><ul id="hlist"><li class="none">ยังไม่มีการเปลี่ยนแปลง</li></ul></div></section>
<details class="box"><summary>ลำดับการวิเคราะห์ alert และเครือข่าย</summary><ol>${FLOW.map((s) => `<li>${esc(s)}</li>`).join('')}</ol><b>เครือข่าย Docker (อ่านจากระบบจริง)</b><ul>${netList}</ul></details>
<aside id="info" hidden><button id="iclose" aria-label="ปิด">×</button><h3 id="i-name"></h3><div class="g" id="i-group"></div>
<dl><dt>หมวด</dt><dd id="i-cat"></dd><dt>หน้าที่</dt><dd id="i-role"></dd><dt>สถานะ</dt><dd id="i-status"></dd><dt>container</dt><dd id="i-container"></dd><dt>image</dt><dd id="i-image"></dd><dt>เครือข่าย</dt><dd id="i-nets"></dd><dt>พอร์ต</dt><dd id="i-ports"></dd></dl></aside>
<script>window.NORAS_SAVED=${JSON.stringify((routeCache && routeCache.editorDoc) || null).replace(/</g, '\\u003c')};</script><script>${script}</script><script>${CANVAS_CLIENT}</script>
</body></html>`;
}

function tablePage() {
  const badge = (s) => `<span class="st ${s.k}">${esc(s.text)}</span>`;
  const groups = [...frames].map((f) => {
    const fc = cats.filter((c) => c.frame === f.title);
    return `<section class="group"><h2 style="color:${f.color}">${esc(f.title)}</h2><p class="proj">${f.key.startsWith('__') ? 'ไม่ได้อยู่ใน Docker' : `Compose project: <code>${esc(f.key)}</code>`} · ${f.count} รายการ · ${fc.length} หมวด</p>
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
