// Save the structure-page editor drawing (POST /webhook/noras-structure, 2026-12-02).
// n8n serves the page in a CSP sandbox (no localStorage), so the drawing lives in this
// workflow's static data and the page embeds it. Everything is checked and trimmed here:
// only known shape types and colours, numbers in range, text cut to 500 characters.
const MAX = 300000;
let raw = $input.first().json.body, d;
try { d = typeof raw === 'string' ? JSON.parse(raw) : raw; } catch (e) { return [{ json: { ok: false, error: 'ข้อมูลไม่ใช่ JSON' } }]; }
if (!d || d.v !== 1 || JSON.stringify(d).length > MAX) return [{ json: { ok: false, error: 'ข้อมูลไม่ถูกรูปแบบหรือใหญ่เกิน' } }];
const TYPES = ['rect', 'round', 'term', 'ellipse', 'diamond', 'para', 'cyl', 'doc', 'text'];
const FILLS = ['', '#e8f1fd', '#e6f6ea', '#fff3dc', '#fde8ec', '#efeafd'];
const num = (v) => typeof v === 'number' && isFinite(v) && Math.abs(v) < 100000;
const txt = (v) => (typeof v === 'string' ? v.slice(0, 500) : '');
const id = (v) => (typeof v === 'string' ? v.slice(0, 120) : '');
const pts = (a) => (Array.isArray(a) ? a.slice(0, 200).filter((p) => Array.isArray(p) && p.length === 2 && num(p[0]) && num(p[1])) : []);
const anc = (a) => (a && typeof a.id === 'string' && ['T', 'B', 'L', 'R'].includes(a.side) && num(a.t) ? { id: id(a.id), side: a.side, t: Math.min(1, Math.max(0, a.t)) } : null);
const out = { v: 1, shapes: [], conns: [], routes: {} };
for (const s of (Array.isArray(d.shapes) ? d.shapes : []).slice(0, 500))
  if (s && id(s.id) && TYPES.includes(s.type) && num(s.x) && num(s.y) && num(s.w) && num(s.h) && s.w > 0 && s.h > 0)
    out.shapes.push({ id: id(s.id), type: s.type, x: s.x, y: s.y, w: s.w, h: s.h, text: txt(s.text), fill: FILLS.includes(s.fill) ? s.fill : '' });
for (const c of (Array.isArray(d.conns) ? d.conns : []).slice(0, 500)) {
  const f = c && anc(c.from), t = c && anc(c.to);
  if (id(c && c.id) && f && t) out.conns.push({ id: id(c.id), from: f, to: t, mid: Array.isArray(c.mid) ? pts(c.mid) : null, text: txt(c.text) });
}
for (const [k, v] of Object.entries(d.routes && typeof d.routes === 'object' ? d.routes : {}).slice(0, 300))
  if (k.length < 300) { const p = pts(v); if (p.length >= 2) out.routes[k] = p; }
const sd = $getWorkflowStaticData('global');
sd.editorDoc = out; sd.editorSaved = new Date().toISOString();
return [{ json: { ok: true, saved: sd.editorSaved, shapes: out.shapes.length, conns: out.conns.length, routes: Object.keys(out.routes).length } }];
