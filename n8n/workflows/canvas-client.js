// N.O.R.A.S. structure page, browser side (2026-12-02). Embedded by n8n-build as a string.
// 1. Line jumps: where two visible lines cross, the horizontal one hops over the vertical one.
// 2. Editor mode ("แก้ไขผัง"): insert shapes, text and connectors, move/resize, reshape any line
//    by dragging its segments (both ends always stay on their boxes), delete, undo/redo.
//    Saved in this browser (localStorage); export/import as a JSON file.
(function () {
  'use strict';
  var API = window.NORAS_API; if (!API) return;
  var svg = API.svg, W = API.W, H = API.H, G = API.G, NS = 'http://www.w3.org/2000/svg';
  var KEY = 'noras-editor-v1', STUB = 24, HOP = 5;
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  function el(tag, attrs, parent) { var e = document.createElementNS(NS, tag); for (var k in attrs) e.setAttribute(k, attrs[k]); if (parent) parent.appendChild(e); return e; }
  function snap(v) { return Math.round(v / G) * G; }
  function clone(o) { return JSON.parse(JSON.stringify(o)); }

  // ---------- geometry ----------
  function simplify(p) {  // drop zero-length and collinear points (keeps both ends)
    var out = [p[0]];
    for (var i = 1; i < p.length; i++) {
      var a = out[out.length - 1], b = p[i];
      if (Math.abs(a[0] - b[0]) < .5 && Math.abs(a[1] - b[1]) < .5 && i < p.length - 1) continue;
      if (out.length >= 2) { var z = out[out.length - 2];
        if ((Math.abs(z[0] - a[0]) < .5 && Math.abs(a[0] - b[0]) < .5) || (Math.abs(z[1] - a[1]) < .5 && Math.abs(a[1] - b[1]) < .5)) { out[out.length - 1] = b; continue; } }
      out.push(b);
    }
    return out;
  }
  function ortho(p) {  // insert corners so every segment is horizontal or vertical
    var out = [p[0]];
    for (var i = 1; i < p.length; i++) { var a = out[out.length - 1], b = p[i];
      if (Math.abs(a[0] - b[0]) > .5 && Math.abs(a[1] - b[1]) > .5) out.push([b[0], a[1]]);
      out.push(b); }
    return out;
  }
  function pathD(pts, hops) {  // rounded corners + line jumps (hops[k] = x list on horizontal segment k)
    var r = 5, d = 'M' + pts[0][0] + ',' + pts[0][1], cur = pts[0];
    function line(p, e, xs) {
      if (xs && xs.length && Math.abs(p[1] - e[1]) < .5) {
        var dir = e[0] > p[0] ? 1 : -1;
        xs.filter(function (x) { return (x - p[0]) * dir > HOP && (e[0] - x) * dir > HOP; })
          .sort(function (a, b) { return (a - b) * dir; })
          .forEach(function (x) { d += ' L' + (x - dir * HOP) + ',' + p[1] + ' A' + HOP + ',' + HOP + ' 0 0 ' + (dir > 0 ? 1 : 0) + ' ' + (x + dir * HOP) + ',' + p[1]; });
      }
      d += ' L' + e[0] + ',' + e[1];
    }
    for (var k = 1; k < pts.length; k++) {
      var q = pts[k];
      if (k === pts.length - 1) { line(cur, q, hops && hops[k - 1]); break; }
      var p = pts[k - 1], n = pts[k + 1];
      var l1 = Math.hypot(q[0] - p[0], q[1] - p[1]), l2 = Math.hypot(n[0] - q[0], n[1] - q[1]), rr = Math.min(r, l1 / 2, l2 / 2);
      var a = [q[0] - (q[0] - p[0]) / (l1 || 1) * rr, q[1] - (q[1] - p[1]) / (l1 || 1) * rr];
      var b = [q[0] + (n[0] - q[0]) / (l2 || 1) * rr, q[1] + (n[1] - q[1]) / (l2 || 1) * rr];
      line(cur, a, hops && hops[k - 1]); d += ' Q' + q[0] + ',' + q[1] + ' ' + b[0] + ',' + b[1]; cur = b;
    }
    return d;
  }
  function longestMid(pts) { var best = 0, m = pts[0];
    for (var i = 0; i < pts.length - 1; i++) { var a = pts[i], b = pts[i + 1], l = Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]);
      if (l > best) { best = l; m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]; } }
    return m; }

  // ---------- document (user shapes, connectors, reshaped structure lines) ----------
  var doc = { v: 1, shapes: [], conns: [], routes: {} }, undo = [], redo = [];
  // n8n serves this page in a CSP sandbox (no localStorage), so the drawing is saved on the
  // server (POST to this same URL) and comes back embedded in the page as NORAS_SAVED.
  if (window.NORAS_SAVED && window.NORAS_SAVED.v === 1) doc = window.NORAS_SAVED;
  else try { var s0 = localStorage.getItem(KEY); if (s0) { var d0 = JSON.parse(s0); if (d0 && d0.v === 1) doc = d0; } } catch (e) {}
  var saveT = null, saveFailed = false;
  function save() { try { localStorage.setItem(KEY, JSON.stringify(doc)); } catch (e) {}
    clearTimeout(saveT); saveT = setTimeout(function () {
      fetch(location.pathname, { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body: JSON.stringify(doc) })
        .then(function (r) { return r.json(); }).then(function (j) { if (!j.ok) throw new Error(j.error);
          if (saveFailed) say('บันทึกแล้ว'); saveFailed = false; })
        .catch(function () { if (!saveFailed) say('บันทึกที่เซิร์ฟเวอร์ไม่ได้ กด "ส่งออก" เก็บเป็นไฟล์ไว้ก่อน'); saveFailed = true; }); }, 700); }
  function commit(fn) { undo.push(JSON.stringify(doc)); if (undo.length > 200) undo.shift(); redo = []; fn(); save(); render(); }
  function doUndo() { if (!undo.length) return; redo.push(JSON.stringify(doc)); doc = JSON.parse(undo.pop()); sel = null; save(); render(); }
  function doRedo() { if (!redo.length) return; undo.push(JSON.stringify(doc)); doc = JSON.parse(redo.pop()); sel = null; save(); render(); }
  var uid = function (p) { return p + Date.now().toString(36) + Math.random().toString(36).slice(2, 6); };

  // ---------- boxes: cards of the live structure and user shapes ----------
  function cardBox(id) { var n = $('.node[data-id="' + CSS.escape(id) + '"]'); if (!n) return null;
    var m = /translate\(([-\d.]+),([-\d.]+)\)/.exec(n.getAttribute('transform')); return m ? { x: +m[1], y: +m[2], w: W, h: H } : null; }
  function shapeById(id) { for (var i = 0; i < doc.shapes.length; i++) if (doc.shapes[i].id === id) return doc.shapes[i]; return null; }
  function box(id) { var s = shapeById(id); return s ? { x: s.x, y: s.y, w: s.w, h: s.h } : cardBox(id); }
  var DIR = { T: [0, -1], B: [0, 1], L: [-1, 0], R: [1, 0] };
  function anchor(a) { var b = box(a.id); if (!b) return null; var t = Math.min(.95, Math.max(.05, a.t));
    return a.side === 'T' ? [b.x + t * b.w, b.y] : a.side === 'B' ? [b.x + t * b.w, b.y + b.h] : a.side === 'L' ? [b.x, b.y + t * b.h] : [b.x + b.w, b.y + t * b.h]; }
  function near(b, p) { return b && p[0] >= b.x - 30 && p[0] <= b.x + b.w + 30 && p[1] >= b.y - 30 && p[1] <= b.y + b.h + 30; }
  function anchorOf(b, a) { var t = a.t; return a.side === 'T' ? [snap(b.x + t * b.w), b.y] : a.side === 'B' ? [snap(b.x + t * b.w), b.y + b.h] : a.side === 'L' ? [b.x, snap(b.y + t * b.h)] : [b.x + b.w, snap(b.y + t * b.h)]; }
  function nearestSide(b, p) {  // which side of box b is nearest to point p, and where along it
    var ds = [['T', Math.abs(p[1] - b.y)], ['B', Math.abs(p[1] - b.y - b.h)], ['L', Math.abs(p[0] - b.x)], ['R', Math.abs(p[0] - b.x - b.w)]].sort(function (a, c) { return a[1] - c[1]; });
    var side = ds[0][0], t = side === 'T' || side === 'B' ? (p[0] - b.x) / b.w : (p[1] - b.y) / b.h;
    return { side: side, t: Math.round(Math.min(.95, Math.max(.05, t)) * 20) / 20 }; }
  function hitBox(p, except) {  // user shape first (on top), then a live card
    for (var i = doc.shapes.length - 1; i >= 0; i--) { var s = doc.shapes[i]; if (s.id !== except && p[0] >= s.x && p[0] <= s.x + s.w && p[1] >= s.y && p[1] <= s.y + s.h) return s.id; }
    var hit = null; $$('.node').forEach(function (n) { var b = cardBox(n.dataset.id); if (b && p[0] >= b.x && p[0] <= b.x + b.w && p[1] >= b.y && p[1] <= b.y + b.h) hit = n.dataset.id; });
    return hit; }

  // full point list of a user connector: anchor, stub, middle points, stub, anchor
  function connRaw(c) {
    var A = anchor(c.from), B = anchor(c.to); if (!A || !B) return null;
    var da = DIR[c.from.side], db = DIR[c.to.side];
    var SA = [A[0] + da[0] * STUB, A[1] + da[1] * STUB], SB = [B[0] + db[0] * STUB, B[1] + db[1] * STUB];
    var mid = c.mid;
    if (!mid || !mid.length) {  // automatic elbow
      var hA = c.from.side === 'L' || c.from.side === 'R', hB = c.to.side === 'L' || c.to.side === 'R';
      if (hA && hB) { var mx = snap((SA[0] + SB[0]) / 2); mid = [[mx, SA[1]], [mx, SB[1]]]; }
      else if (!hA && !hB) { var my = snap((SA[1] + SB[1]) / 2); mid = [[SA[0], my], [SB[0], my]]; }
      else mid = hA ? [[SB[0], SA[1]]] : [[SA[0], SB[1]]];
    }
    return ortho([A, SA].concat(mid, [SB, B]));  // raw: index 1 and -2 are always the stubs
  }
  function connPts(c) { var r = connRaw(c); return r && simplify(r); }

  // ---------- structure lines: points from the server, or the user's reshaped version ----------
  function ekey(g) { return g.dataset.a + '|' + g.dataset.b + '|' + g.dataset.kind; }
  function basePts(g) { try { return JSON.parse(g.dataset.pts || '[]'); } catch (e) { return []; } }
  function onBorder(bx, p) { if (!bx) return false; var inX = p[0] >= bx.x - 1 && p[0] <= bx.x + bx.w + 1, inY = p[1] >= bx.y - 1 && p[1] <= bx.y + bx.h + 1;
    return (inY && (Math.abs(p[0] - bx.x) < 1.5 || Math.abs(p[0] - bx.x - bx.w) < 1.5)) || (inX && (Math.abs(p[1] - bx.y) < 1.5 || Math.abs(p[1] - bx.y - bx.h) < 1.5)); }
  // a reshaped structure line is used only while both its ends still sit on the border of their cards
  function edgeOver(g) { var o = doc.routes[ekey(g)];
    return o && o.length >= 2 && onBorder(cardBox(g.dataset.a), o[0]) && onBorder(cardBox(g.dataset.b), o[o.length - 1]) ? o : null; }
  function edgePts(g) { return edgeOver(g) || basePts(g); }   // an override whose ends no longer match the live layout is ignored

  // ---------- drawing ----------
  var layer = el('g', { id: 'ed-layer' }); svg.appendChild(layer);
  var defs = svg.querySelector('defs');
  el('path', { d: 'M0,0 L10,5 L0,10 z', 'class': 'ed-ah' }, el('marker', { id: 'a-ed', viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 8, markerHeight: 8, orient: 'auto-start-reverse' }, defs));
  var gConns = el('g', { 'class': 'ed-conns' }, layer), gShapes = el('g', { 'class': 'ed-shapes' }, layer), gUi = el('g', { 'class': 'ed-ui' }, layer);
  function shapeEl(s, g) {
    var x = s.x, y = s.y, w = s.w, h = s.h, k = 'ed-body', t = s.type;
    if (t === 'ellipse') el('ellipse', { cx: x + w / 2, cy: y + h / 2, rx: w / 2, ry: h / 2, 'class': k }, g);
    else if (t === 'diamond') el('polygon', { points: [x + w / 2, y, x + w, y + h / 2, x + w / 2, y + h, x, y + h / 2].join(' '), 'class': k }, g);
    else if (t === 'para') el('polygon', { points: [x + 18, y, x + w, y, x + w - 18, y + h, x, y + h].join(' '), 'class': k }, g);
    else if (t === 'cyl') { var e = Math.min(14, h / 5);
      el('path', { d: 'M' + x + ',' + (y + e) + ' A' + w / 2 + ',' + e + ' 0 0 1 ' + (x + w) + ',' + (y + e) + ' L' + (x + w) + ',' + (y + h - e) + ' A' + w / 2 + ',' + e + ' 0 0 1 ' + x + ',' + (y + h - e) + ' Z', 'class': k }, g);
      el('path', { d: 'M' + x + ',' + (y + e) + ' A' + w / 2 + ',' + e + ' 0 0 0 ' + (x + w) + ',' + (y + e), 'class': 'ed-line2' }, g); }
    else if (t === 'doc') el('path', { d: 'M' + x + ',' + y + ' L' + (x + w) + ',' + y + ' L' + (x + w) + ',' + (y + h - 10) + ' C' + (x + w * .7) + ',' + (y + h - 26) + ' ' + (x + w * .3) + ',' + (y + h + 8) + ' ' + x + ',' + (y + h - 8) + ' Z', 'class': k }, g);
    else el('rect', { x: x, y: y, width: w, height: h, rx: t === 'round' ? 18 : t === 'term' ? h / 2 : t === 'text' ? 6 : 4, 'class': k + (t === 'text' ? ' ed-textbox' : '') }, g);
    var body = g.lastChild.classList.contains('ed-line2') ? g.firstChild : g.lastChild;
    if (s.fill) body.style.fill = s.fill;
    var lines = String(s.text || '').split('\n'), lh = 20, ty = y + h / 2 - (lines.length - 1) * lh / 2 + 6;
    var tx = el('text', { x: x + w / 2, y: ty, 'text-anchor': 'middle', 'class': 'ed-text' + (t === 'text' ? ' ed-free' : '') }, g);
    lines.forEach(function (ln, i) { var sp = el('tspan', { x: x + w / 2, y: ty + i * lh }, tx); sp.textContent = ln; });
  }
  function render() {
    gConns.textContent = ''; gShapes.textContent = ''; gUi.textContent = '';
    doc.shapes.forEach(function (s) { var g = el('g', { 'class': 'ed-shape', 'data-sid': s.id, tabindex: '0' }, gShapes); shapeEl(s, g); });
    doc.conns.forEach(function (c) { var p = connPts(c); if (!p) return;
      var g = el('g', { 'class': 'ed-conn', 'data-cid': c.id }, gConns);
      el('path', { d: pathD(p), 'class': 'ed-hit' }, g); el('path', { d: pathD(p), 'class': 'ed-cline', 'marker-end': 'url(#a-ed)' }, g);
      if (c.text) { var m = longestMid(p), tw = c.text.length * 7.6 + 16;
        el('rect', { x: m[0] - tw / 2, y: m[1] - 13, width: tw, height: 26, rx: 13, 'class': 'ed-lab' }, g);
        el('text', { x: m[0], y: m[1] + 5, 'text-anchor': 'middle', 'class': 'ed-labt' }, g).textContent = c.text; } });
    $$('g.e').forEach(function (g) { var p = edgePts(g); if (p.length < 2) return; g.__pts = p;
      var lab = g.querySelector('.lab,.lab2');
      if (lab) { var r = lab.querySelector('rect'); if (!lab.__c) lab.__c = [+r.getAttribute('x') + +r.getAttribute('width') / 2, +r.getAttribute('y') + +r.getAttribute('height') / 2];
        var moved = !!edgeOver(g); var m = moved ? longestMid(p) : lab.__c;
        lab.setAttribute('transform', moved ? 'translate(' + (m[0] - lab.__c[0]) + ',' + (m[1] - lab.__c[1] - 22) + ')' : ''); } });
    hops(); drawUi();
  }
  // line jumps over every visible crossing (structure lines and user connectors)
  function hops() {
    var list = [];
    $$('g.e').forEach(function (g) { var hit = g.querySelector('.e-hit');
      if (!hit) { hit = document.createElementNS(NS, 'path'); hit.setAttribute('class', 'e-hit'); g.insertBefore(hit, g.firstChild); }
      if (g.__pts && getComputedStyle(g).display !== 'none') list.push({ p: g.__pts, path: g.querySelector('path:not(.e-hit)'), hit: hit }); });
    $$('.ed-conn').forEach(function (g) { var c = connById(g.dataset.cid), p = c && connPts(c); if (p) list.push({ p: p, path: g.querySelector('.ed-cline'), hit: g.querySelector('.ed-hit') }); });
    var vert = [];
    list.forEach(function (it, i) { for (var k = 0; k < it.p.length - 1; k++) { var a = it.p[k], b = it.p[k + 1];
      if (Math.abs(a[0] - b[0]) < .5 && Math.abs(a[1] - b[1]) > .5) vert.push([i, a[0], Math.min(a[1], b[1]), Math.max(a[1], b[1])]); } });
    list.forEach(function (it, i) { var hs = {};
      for (var k = 0; k < it.p.length - 1; k++) { var a = it.p[k], b = it.p[k + 1]; if (Math.abs(a[1] - b[1]) > .5) continue;
        var x0 = Math.min(a[0], b[0]), x1 = Math.max(a[0], b[0]);
        hs[k] = vert.filter(function (v) { return v[0] !== i && v[1] > x0 && v[1] < x1 && a[1] > v[2] && a[1] < v[3]; }).map(function (v) { return v[1]; }); }
      var d = pathD(it.p, hs); it.path.setAttribute('d', d); if (it.hit) it.hit.setAttribute('d', d); });
  }
  function connById(id) { for (var i = 0; i < doc.conns.length; i++) if (doc.conns[i].id === id) return doc.conns[i]; return null; }

  // ---------- selection handles ----------
  var sel = null;  // {kind:'shape'|'conn'|'edge', id, g}
  function selPts() { if (!sel) return null; if (sel.kind === 'conn') { var c = connById(sel.id); return c && connPts(c); }
    if (sel.kind === 'edge') return sel.g.__pts; return null; }
  // points whose middle segments can be dragged: user connector = raw route, structure line = with stubs
  function editPts() { if (!sel) return null; if (sel.kind === 'conn') { var c = connById(sel.id); return c && connRaw(c); }
    return sel.g.__pts ? withStubs(sel.g.__pts) : null; }
  function drawUi() {
    gUi.textContent = ''; $$('.ed-sel').forEach(function (n) { n.classList.remove('ed-sel'); });
    if (!sel || !editing) return;
    if (sel.kind === 'shape') { var s = shapeById(sel.id); if (!s) { sel = null; return; }
      el('rect', { x: s.x - 4, y: s.y - 4, width: s.w + 8, height: s.h + 8, rx: 6, 'class': 'ed-outline' }, gUi);
      [['nw', s.x, s.y], ['ne', s.x + s.w, s.y], ['sw', s.x, s.y + s.h], ['se', s.x + s.w, s.y + s.h]].forEach(function (c) {
        el('rect', { x: c[1] - 6, y: c[2] - 6, width: 12, height: 12, rx: 3, 'class': 'ed-h ed-rs', 'data-h': c[0] }, gUi); });
      return; }
    var p = selPts(), q = editPts(); if (!p || !q) { sel = null; return; }
    if (sel.kind === 'edge') sel.g.classList.add('ed-sel');
    for (var k = 1; k < q.length - 2; k++) { var a = q[k], b = q[k + 1], hz = Math.abs(a[1] - b[1]) < .5;
      if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) < 14) continue;
      el('rect', { x: (a[0] + b[0]) / 2 - (hz ? 14 : 5), y: (a[1] + b[1]) / 2 - (hz ? 5 : 14), width: hz ? 28 : 10, height: hz ? 10 : 28, rx: 5, 'class': 'ed-h ed-seg ' + (hz ? 'ns' : 'ew'), 'data-k': k }, gUi); }
    [['from', p[0]], ['to', p[p.length - 1]]].forEach(function (e) {
      el('circle', { cx: e[1][0], cy: e[1][1], r: 7, 'class': 'ed-h ed-end', 'data-end': e[0] }, gUi); });
  }
  function select(s) { sel = s; drawUi(); updateBar(); }

  // ---------- reshaping a line: drag one middle segment; the two ends never move ----------
  function withStubs(p) {  // make sure the first and last segments are short fixed stubs
    p = p.map(function (q) { return q.slice(); });
    function stub(i0, i1, at) { var a = p[i0], b = p[i1], L = Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]);
      if (L > STUB + 6) { var ux = Math.sign(b[0] - a[0]), uy = Math.sign(b[1] - a[1]); p.splice(at, 0, [a[0] + ux * STUB, a[1] + uy * STUB]); } }
    stub(0, 1, 1); stub(p.length - 1, p.length - 2, p.length - 1);
    return p;
  }
  function moveSeg(p, k, dx, dy) {  // p already has stubs; k is a middle segment
    var a = p[k], b = p[k + 1], hz = Math.abs(a[1] - b[1]) < .5;
    if (k === 1) { p.splice(1, 0, p[1].slice()); k = 2; a = p[k]; b = p[k + 1]; }
    if (k + 1 === p.length - 2) { p.splice(k + 1, 0, p[k + 1].slice()); }
    if (hz) { p[k][1] = snap(p[k][1] + dy); p[k + 1][1] = p[k][1]; } else { p[k][0] = snap(p[k][0] + dx); p[k + 1][0] = p[k][0]; }
    return p;
  }

  // ---------- editor UI ----------
  var editing = false, tool = 'select';
  var style = document.createElement('style'); style.textContent = [
    '#ed-bar{position:fixed;left:14px;top:var(--top,96px);z-index:4;display:none;flex-direction:column;gap:4px;padding:8px;width:212px;border-radius:22px;background:var(--lg-sheen-p),var(--lg-fill-p);-webkit-backdrop-filter:blur(var(--lg-blur)) saturate(160%);backdrop-filter:blur(var(--lg-blur)) saturate(160%);box-shadow:var(--lg-in),var(--lg-shadow);max-height:calc(100% - var(--top,96px) - 20px);overflow:auto}',
    'body.editing #ed-bar{display:flex}body.editing #nav,body.editing .box{display:none}',
    '#ed-bar h2{font-size:12.5px;font-weight:600;color:var(--mute);margin:6px 8px 2px}',
    '#ed-bar .row{display:grid;grid-template-columns:repeat(3,1fr);gap:4px}',
    '#ed-bar button{font:inherit;font-size:12px;border:0;border-radius:12px;padding:6px 4px;background:var(--line);color:var(--fg);cursor:pointer;display:flex;flex-direction:column;align-items:center;gap:3px}',
    '#ed-bar button svg{width:30px;height:20px;overflow:visible}#ed-bar button svg *{fill:none;stroke:currentColor;stroke-width:1.6}',
    '#ed-bar button[aria-pressed="true"]{background:var(--data);color:#fff}#ed-bar button:disabled{opacity:.4;cursor:default}',
    '#ed-bar .ed-sw{display:flex;gap:6px;flex-wrap:wrap;padding:2px 6px}#ed-bar .ed-sw button{width:22px;height:22px;border-radius:50%;padding:0;box-shadow:inset 0 0 0 1px var(--line)}',
    '#ed-bar p{margin:4px 8px;font-size:11.5px;color:var(--mute);line-height:1.45}',
    '#edit[aria-pressed="true"]{background:var(--data)!important;color:#fff!important}',
    'body.editing #cv{cursor:default}body.editing.tool-shape #cv,body.editing.tool-conn #cv{cursor:crosshair}',
    '.ed-body{fill:var(--card);stroke:var(--fg);stroke-width:1.6;filter:drop-shadow(0 6px 14px rgba(0,0,0,.25))}.ed-line2{fill:none;stroke:var(--fg);stroke-width:1.6}',
    '.ed-textbox{fill:transparent;stroke:none;filter:none}body.editing .ed-textbox{stroke:var(--mute);stroke-dasharray:4 4;stroke-width:1}',
    '.ed-text{font-size:16px;font-weight:500;fill:var(--fg);pointer-events:none}.ed-free{font-size:18px;font-weight:600}',
    '.ed-cline{fill:none;stroke:var(--fg);stroke-width:2.4;stroke-linejoin:round}.ed-ah{fill:var(--fg)}.ed-hit{fill:none;stroke:transparent;stroke-width:14}',
    '.ed-lab{fill:var(--card);stroke:var(--line)}.ed-labt{font-size:12.5px;fill:var(--fg)}',
    'body.editing .ed-shape,body.editing .ed-conn,body.editing g.e{cursor:pointer}',
    '.ed-outline{fill:none;stroke:var(--data);stroke-width:2;stroke-dasharray:6 4;pointer-events:none}',
    '.ed-h{fill:var(--card);stroke:var(--data);stroke-width:2}.ed-rs[data-h=nw],.ed-rs[data-h=se]{cursor:nwse-resize}.ed-rs[data-h=ne],.ed-rs[data-h=sw]{cursor:nesw-resize}',
    '.ed-seg.ns{cursor:ns-resize}.ed-seg.ew{cursor:ew-resize}.ed-end{cursor:move;fill:var(--data)}',
    'g.e.ed-sel path{stroke-width:4!important;opacity:1}.ed-ta{position:fixed;z-index:6;font:500 15px/1.4 Inter,"Noto Sans Thai",system-ui,sans-serif;text-align:center;border-radius:10px;border:2px solid var(--data);background:var(--card);color:var(--fg);padding:6px;resize:none}',
    '#ed-toast{position:fixed;left:50%;bottom:22px;transform:translateX(-50%);z-index:7;padding:8px 16px;border-radius:980px;background:var(--fg);color:var(--bg);font-size:13px;display:none}'
  ].join('\n'); document.head.appendChild(style);

  var ICON = {
    select: '<path d="M8 2 L8 18 L12 14 L15 20 L17 19 L14 13 L19 13 Z"/>',
    rect: '<rect x="2" y="3" width="26" height="14" rx="1.5"/>', round: '<rect x="2" y="3" width="26" height="14" rx="6"/>',
    term: '<rect x="2" y="3" width="26" height="14" rx="7"/>', ellipse: '<ellipse cx="15" cy="10" rx="13" ry="7"/>',
    diamond: '<polygon points="15,1 28,10 15,19 2,10"/>', para: '<polygon points="7,3 28,3 23,17 2,17"/>',
    cyl: '<path d="M3 5 A12 3 0 0 1 27 5 L27 15 A12 3 0 0 1 3 15 Z M3 5 A12 3 0 0 0 27 5"/>',
    doc: '<path d="M3 2 L27 2 L27 15 C20 12 10 20 3 16 Z"/>', text: '<path d="M7 4 L23 4 M15 4 L15 17"/>',
    conn: '<path d="M3 16 L12 16 L12 4 L25 4"/><path d="M21 1 L25 4 L21 7"/>'
  };
  var TOOLS = [['select', 'เลือก/ย้าย'], ['conn', 'ลากเส้น'], ['text', 'ข้อความ'], ['rect', 'สี่เหลี่ยม'], ['round', 'มุมมน'], ['term', 'เริ่ม/จบ'],
    ['ellipse', 'วงรี'], ['diamond', 'ตัดสินใจ'], ['para', 'ข้อมูล'], ['cyl', 'ฐานข้อมูล'], ['doc', 'เอกสาร']];
  var SIZE = { text: [204, 48], diamond: [168, 108], ellipse: [168, 96], term: [168, 60] };
  var COLORS = [['', 'ค่าเดิม'], ['#e8f1fd', 'ฟ้า'], ['#e6f6ea', 'เขียว'], ['#fff3dc', 'ส้ม'], ['#fde8ec', 'ชมพู'], ['#efeafd', 'ม่วง']];
  var bar = document.createElement('aside'); bar.id = 'ed-bar'; bar.setAttribute('aria-label', 'เครื่องมือแก้ไขผัง');
  bar.innerHTML = '<h2>รูปทรงและเส้น</h2><div class="row">' + TOOLS.map(function (t) {
      return '<button data-tool="' + t[0] + '" aria-pressed="false" title="' + t[1] + '"><svg viewBox="0 0 30 20">' + ICON[t[0] === 'select' ? 'select' : t[0]] + '</svg>' + t[1] + '</button>'; }).join('') + '</div>'
    + '<h2>สีพื้น (รูปที่เลือก)</h2><div class="ed-sw">' + COLORS.map(function (c) { return '<button data-fill="' + c[0] + '" title="' + c[1] + '" style="background:' + (c[0] || 'var(--card)') + '"></button>'; }).join('') + '</div>'
    + '<h2>แก้ไข</h2><div class="row"><button id="ed-undo" title="ย้อนกลับ (Ctrl+Z)">ย้อนกลับ</button><button id="ed-redo" title="ทำซ้ำ (Ctrl+Y)">ทำซ้ำ</button><button id="ed-del" title="ลบ (Delete)">ลบ</button>'
    + '<button id="ed-export" title="บันทึกเป็นไฟล์ JSON">ส่งออก</button><button id="ed-import" title="เปิดไฟล์ JSON">นำเข้า</button><button id="ed-clear" title="ลบทุกอย่างที่แก้ไว้">ล้างทั้งหมด</button></div>'
    + '<p>ดับเบิลคลิกรูปหรือเส้นเพื่อพิมพ์ข้อความ · ลากแถบกลางเส้นเพื่อจัดเส้นใหม่ · ลากจุดปลายเพื่อเลื่อนไปตามขอบกล่อง (ไม่หลุดจากกล่อง) · Delete บนเส้นเดิมของผัง = คืนเส้นเดิม · บันทึกอัตโนมัติ</p>'
    + '<input type="file" id="ed-file" accept="application/json" hidden>';
  document.body.appendChild(bar);
  var toast = document.createElement('div'); toast.id = 'ed-toast'; toast.setAttribute('role', 'status'); document.body.appendChild(toast);
  function say(t) { toast.textContent = t; toast.style.display = 'block'; clearTimeout(say.t); say.t = setTimeout(function () { toast.style.display = 'none'; }, 2200); }
  function setTool(t) { tool = t; $$('#ed-bar [data-tool]').forEach(function (b) { b.setAttribute('aria-pressed', b.dataset.tool === t ? 'true' : 'false'); });
    document.body.classList.toggle('tool-shape', t !== 'select' && t !== 'conn'); document.body.classList.toggle('tool-conn', t === 'conn'); }
  function updateBar() { $('#ed-undo').disabled = !undo.length; $('#ed-redo').disabled = !redo.length; $('#ed-del').disabled = !sel; }
  $$('#ed-bar [data-tool]').forEach(function (b) { b.onclick = function () { setTool(b.dataset.tool); }; });
  $$('#ed-bar [data-fill]').forEach(function (b) { b.onclick = function () { if (!sel || sel.kind !== 'shape') { say('เลือกรูปทรงก่อน แล้วค่อยเลือกสี'); return; }
    var id = sel.id; commit(function () { shapeById(id).fill = b.dataset.fill; }); }; });
  $('#ed-undo').onclick = function () { doUndo(); updateBar(); }; $('#ed-redo').onclick = function () { doRedo(); updateBar(); };
  $('#ed-del').onclick = function () { del(); };
  $('#ed-clear').onclick = function () { if (!doc.shapes.length && !doc.conns.length && !Object.keys(doc.routes).length) { say('ยังไม่มีอะไรให้ล้าง'); return; }
    if (confirm('ลบรูปทรง เส้นที่เพิ่ม และเส้นที่จัดใหม่ทั้งหมด? (กดย้อนกลับได้)')) { commit(function () { doc.shapes = []; doc.conns = []; doc.routes = {}; }); sel = null; updateBar(); } };
  $('#ed-export').onclick = function () { var a = document.createElement('a'); a.href = URL.createObjectURL(new Blob([JSON.stringify(doc, null, 1)], { type: 'application/json' }));
    a.download = 'noras-editor.json'; a.click(); setTimeout(function () { URL.revokeObjectURL(a.href); }, 1000); say('บันทึกไฟล์ noras-editor.json แล้ว'); };
  $('#ed-import').onclick = function () { $('#ed-file').click(); };
  $('#ed-file').onchange = function () { var f = this.files[0]; if (!f) return; f.text().then(function (t) { var d = JSON.parse(t);
      if (!d || d.v !== 1 || !Array.isArray(d.shapes)) throw new Error('bad'); commit(function () { doc = d; }); say('เปิดไฟล์แล้ว'); })
    .catch(function () { say('ไฟล์นี้ไม่ใช่ไฟล์ผังที่ส่งออกจากหน้านี้'); }); this.value = ''; };

  var editBtn = $('#edit');
  function setEditing(on) { editing = on; document.body.classList.toggle('editing', on); editBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    editBtn.textContent = on ? 'เสร็จสิ้น' : 'แก้ไขผัง'; window.NORAS_PAUSED = on; if (!on) { sel = null; setTool('select'); } drawUi(); updateBar();
    if (on) say('โหมดแก้ไข: หยุดอัปเดตสถานะชั่วคราว'); }
  if (editBtn) editBtn.onclick = function () { setEditing(!editing); };

  // ---------- pointer handling (capture phase: runs before the page's pan handler) ----------
  var act = null;
  function P(e) { var q = API.pt(e); return [q.x, q.y]; }
  function del() { if (!sel) return; var s = sel;
    if (s.kind === 'shape') commit(function () { doc.shapes = doc.shapes.filter(function (x) { return x.id !== s.id; });
      doc.conns = doc.conns.filter(function (c) { return c.from.id !== s.id && c.to.id !== s.id; }); });
    else if (s.kind === 'conn') commit(function () { doc.conns = doc.conns.filter(function (c) { return c.id !== s.id; }); });
    else if (s.kind === 'edge') { if (!doc.routes[ekey(s.g)]) { say('เส้นเดิมของผังลบไม่ได้ (เป็นการเชื่อมต่อจริง) จัดรูปเส้นได้อย่างเดียว'); return; }
      commit(function () { delete doc.routes[ekey(s.g)]; }); say('คืนเส้นเดิมแล้ว'); }
    sel = null; drawUi(); updateBar(); }
  svg.addEventListener('pointerdown', function (e) {
    if (!editing || e.button !== 0) return;
    var t = e.target, p = P(e), h = t.closest && t.closest('.ed-h');
    var stop = function () { e.stopImmediatePropagation(); e.preventDefault(); try { svg.setPointerCapture(e.pointerId); } catch (_) {} };
    if (h && h.classList.contains('ed-rs')) { stop(); act = { type: 'resize', id: sel.id, h: h.dataset.h, p0: p, s0: clone(shapeById(sel.id)), before: JSON.stringify(doc) }; return; }
    if (h && h.classList.contains('ed-end')) { stop(); act = { type: 'end', sel: sel, end: h.dataset.end, p0: p, base: selPts().map(function (q) { return q.slice(); }), before: JSON.stringify(doc) }; return; }
    if (h && h.classList.contains('ed-seg')) { stop(); act = { type: 'seg', p0: p, base: editPts(), k: +h.dataset.k, before: JSON.stringify(doc), sel: sel }; return; }
    if (tool === 'conn') { var from = hitBox(p); if (!from) return; stop();
      act = { type: 'newconn', from: from, p0: p, ghost: el('path', { 'class': 'ed-cline', 'stroke-dasharray': '6 5', d: 'M' + p + ' L' + p }, gUi) }; return; }
    if (tool !== 'select') { stop(); var sz = SIZE[tool] || [168, 84], id = uid('s');
      commit(function () { doc.shapes.push({ id: id, type: tool, x: snap(p[0] - sz[0] / 2), y: snap(p[1] - sz[1] / 2), w: sz[0], h: sz[1], text: tool === 'text' ? 'ข้อความ' : '' }); });
      select({ kind: 'shape', id: id }); setTool('select'); edText(); return; }
    var sh = t.closest && t.closest('.ed-shape'), cn = t.closest && t.closest('.ed-conn'), eg = t.closest && t.closest('g.e');
    if (sh) { stop(); var s = shapeById(sh.dataset.sid); select({ kind: 'shape', id: s.id });
      act = { type: 'move', id: s.id, p0: p, x0: s.x, y0: s.y, before: JSON.stringify(doc) }; return; }
    if (cn) { stop(); select({ kind: 'conn', id: cn.dataset.cid }); return; }
    if (eg) { stop(); select({ kind: 'edge', g: eg }); return; }
    if (sel) { select(null); }  // empty canvas: deselect, then let the page pan
  }, true);
  svg.addEventListener('pointermove', function (e) {
    if (!act) return; var p = P(e), dx = p[0] - act.p0[0], dy = p[1] - act.p0[1];
    if (act.type === 'move') { var s = shapeById(act.id); s.x = snap(act.x0 + dx); s.y = snap(act.y0 + dy); act.moved = true; render(); }
    else if (act.type === 'resize') { var s2 = shapeById(act.id), o = act.s0, x1 = o.x + o.w, y1 = o.y + o.h, nx = o.x, ny = o.y;
      if (act.h.indexOf('w') >= 0) nx = Math.min(snap(o.x + dx), x1 - 48); else x1 = Math.max(snap(x1 + dx), o.x + 48);
      if (act.h.indexOf('n') >= 0) ny = Math.min(snap(o.y + dy), y1 - 36); else y1 = Math.max(snap(y1 + dy), o.y + 36);
      s2.x = nx; s2.y = ny; s2.w = x1 - nx; s2.h = y1 - ny; act.moved = true; render(); }
    else if (act.type === 'seg') { var np = moveSeg(act.base.map(function (q) { return q.slice(); }), act.k, dx, dy); act.moved = true;
      if (act.sel.kind === 'conn') { var c = connById(act.sel.id); c.mid = np.slice(2, -2); } else doc.routes[ekey(act.sel.g)] = simplify(np);
      render(); }
    else if (act.type === 'end') { act.moved = true;
      if (act.sel.kind === 'conn') { var c2 = connById(act.sel.id), own = c2[act.end].id, ob = box(own), hitId = hitBox(p);
        // slide along its own box; dropping on another box moves the end there; never detached
        var id2 = hitId && hitId !== own && !near(ob, p) ? hitId : own, ns = nearestSide(box(id2), p);
        if (id2 !== own) c2.mid = null; c2[act.end] = { id: id2, side: ns.side, t: ns.t }; }
      else { var g = act.sel.g, cid = act.end === 'from' ? g.dataset.a : g.dataset.b, cb = cardBox(cid), ns2 = nearestSide(cb, p);
        var AP = anchorOf(cb, ns2), d = DIR[ns2.side], S = [snap(AP[0] + d[0] * STUB), snap(AP[1] + d[1] * STUB)];
        if (ns2.side === 'T' || ns2.side === 'B') S[0] = AP[0]; else S[1] = AP[1];
        var b0 = act.base, cut = b0.length > 3 ? 2 : 1;  // drop the old end (and its stub when there is one)
        var np2 = act.end === 'from' ? [AP, S].concat(b0.slice(cut)) : b0.slice(0, -cut).concat([S, AP]);
        doc.routes[ekey(g)] = simplify(ortho(np2)); }
      render(); }
    else if (act.type === 'newconn') act.ghost.setAttribute('d', 'M' + act.p0 + ' L' + p);
  }, true);
  function finish(e) {
    if (!act) return; var a = act; act = null; e.stopImmediatePropagation();
    if (a.type === 'newconn') { var p = P(e), to = hitBox(p, null); a.ghost.remove();
      if (!to || to === a.from) { say('ปล่อยเส้นบนกล่องปลายทาง เส้นต้องเริ่มและจบที่กล่องเสมอ'); return; }
      var f = nearestSide(box(a.from), a.p0), t = nearestSide(box(to), p), id = uid('c');
      commit(function () { doc.conns.push({ id: id, from: { id: a.from, side: f.side, t: f.t }, to: { id: to, side: t.side, t: t.t }, mid: null, text: '' }); });
      select({ kind: 'conn', id: id }); setTool('select'); return; }
    if (a.moved) { undo.push(a.before); if (undo.length > 200) undo.shift(); redo = []; save(); }
    drawUi(); updateBar();
  }
  svg.addEventListener('pointerup', finish, true); svg.addEventListener('pointercancel', finish, true);
  svg.addEventListener('click', function (e) { if (editing) { e.stopImmediatePropagation(); e.preventDefault(); } }, true);
  svg.addEventListener('dblclick', function (e) { if (!editing) return; var t = e.target;
    var sh = t.closest && t.closest('.ed-shape'), cn = t.closest && t.closest('.ed-conn');
    if (sh) select({ kind: 'shape', id: sh.dataset.sid }); else if (cn) select({ kind: 'conn', id: cn.dataset.cid }); else return;
    e.preventDefault(); edText(); });

  // ---------- typing text into a shape or connector ----------
  function edText() {
    if (!sel || (sel.kind !== 'shape' && sel.kind !== 'conn')) return;
    var obj = sel.kind === 'shape' ? shapeById(sel.id) : connById(sel.id), r;
    if (sel.kind === 'shape') r = $('.ed-shape[data-sid="' + obj.id + '"]').getBoundingClientRect();
    else { var m = longestMid(connPts(obj)), q = svg.createSVGPoint(); q.x = m[0]; q.y = m[1]; q = q.matrixTransform(svg.getScreenCTM()); r = { left: q.x - 90, top: q.y - 20, width: 180, height: 40 }; }
    var ta = document.createElement('textarea'); ta.className = 'ed-ta'; ta.value = obj.text || '';
    ta.style.left = r.left + 'px'; ta.style.top = r.top + 'px'; ta.style.width = Math.max(140, r.width) + 'px'; ta.style.height = Math.max(40, r.height) + 'px';
    ta.setAttribute('aria-label', 'ข้อความ'); document.body.appendChild(ta); ta.focus(); ta.select();
    var done = false; function ok(keep) { if (done) return; done = true; var v = ta.value.replace(/\s+$/, ''); ta.remove();
      if (keep && v !== (obj.text || '')) { var id = obj.id, isS = sel && sel.kind === 'shape'; commit(function () { (isS ? shapeById(id) : connById(id)).text = v; }); } }
    ta.addEventListener('keydown', function (e) { e.stopPropagation(); if (e.key === 'Escape') ok(false); if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) ok(true); });
    ta.addEventListener('blur', function () { ok(true); });
  }

  // ---------- keyboard ----------
  document.addEventListener('keydown', function (e) {
    if (!editing || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
    var k = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
    if (mod && k === 'z' && !e.shiftKey) { e.preventDefault(); doUndo(); updateBar(); }
    else if (mod && (k === 'y' || (k === 'z' && e.shiftKey))) { e.preventDefault(); doRedo(); updateBar(); }
    else if (k === 'delete' || k === 'backspace') { e.preventDefault(); del(); }
    else if (k === 'escape') { setTool('select'); select(null); }
    else if (k === 'enter' && sel) { e.preventDefault(); edText(); }
  });


  // ---------- click a line: explain it; Shift/Ctrl-click several: explain the path A → B → C ----------
  var KIND = { flow: 'ขั้นตอนในลำดับการแจ้งเตือน', data: 'รับ-ส่งข้อมูล', repl: 'คัดลอกข้อมูลไปเก็บอีกที่ (replication)', mon: 'ตรวจสุขภาพ / เฝ้าดู', probe: 'n8n เช็กว่ายังทำงานอยู่' };
  function nodeInfo(id) { var n = $('.node[data-id="' + CSS.escape(id) + '"]'); var d = n ? n.dataset : {};
    return { name: d.name || id, role: d.role || '', group: d.group || '' }; }
  var picks = [];
  var panel = document.createElement('aside'); panel.id = 'ln-info'; panel.hidden = true; panel.setAttribute('aria-live', 'polite'); document.body.appendChild(panel);
  var st2 = document.createElement('style'); st2.textContent = [
    '.e-hit{fill:none;stroke:transparent;stroke-width:16;pointer-events:stroke;cursor:pointer}',
    'svg.picking g.e:not(.pick){opacity:.1}svg.picking .node{opacity:.35}svg.picking .node.pk{opacity:1}',
    'g.e.pick path:not(.e-hit){stroke-width:5!important;stroke-opacity:1!important}g.e.pick{display:inline!important}',
    '#ln-info{position:fixed;right:20px;bottom:20px;z-index:5;width:min(440px,calc(100% - 40px));max-height:60vh;overflow:auto;padding:16px 18px;border-radius:22px;background:var(--lg-sheen-p),var(--lg-fill-p);-webkit-backdrop-filter:blur(var(--lg-blur)) saturate(160%);backdrop-filter:blur(var(--lg-blur)) saturate(160%);box-shadow:var(--lg-in),var(--lg-shadow)}',
    '#ln-info h3{margin:0 0 4px;font-size:17px;font-weight:600;letter-spacing:-.015em;padding-right:30px}#ln-info .route{font-size:13px;color:var(--mute);margin:0 0 10px}',
    '#ln-info ol{margin:0;padding:0;list-style:none;display:grid;gap:10px}#ln-info li{display:grid;grid-template-columns:26px 1fr;gap:4px 10px}',
    '#ln-info .n{width:24px;height:24px;border-radius:50%;display:grid;place-items:center;font-size:12px;font-weight:600;background:var(--fg);color:var(--bg)}',
    '#ln-info .hop b{font-weight:600}#ln-info .hop small{display:block;color:var(--mute);font-size:12.5px;margin-top:2px}',
    '#ln-info .what{display:inline-block;margin:3px 0;padding:1px 9px;border-radius:980px;font-size:12px;font-weight:600;background:var(--line)}',
    '#ln-info .warn{margin:10px 0 0;padding:8px 10px;border-radius:12px;background:var(--warnbg);color:var(--warn);font-size:12.5px}',
    '#ln-info .tip{margin:10px 0 0;font-size:12px;color:var(--mute)}',
    '#ln-info .x{position:absolute;top:10px;right:12px;width:26px;height:26px;border:0;border-radius:50%;background:var(--line);color:var(--mute);font-size:15px;cursor:pointer}'
  ].join('\n'); document.head.appendChild(st2);
  function E(g) { return { a: g.dataset.a, b: g.dataset.b, kind: g.dataset.kind, label: (g.querySelector('.lab text,.lab2 text') || {}).textContent || '', g: g }; }
  function order(es) {  // arrange the picked lines into one path if they connect; returns {nodes, steps} or null
    var n = es.length, best = null;
    function walk(path, used, at) {
      if (best) return; if (path.length === n) { best = path.slice(); return; }
      for (var i = 0; i < n; i++) if (!used[i]) { var e = es[i], fwd = e.a === at, back = e.b === at;
        if (at === null || fwd || back) { var dir = at === null ? 1 : (fwd ? 1 : -1); used[i] = 1; path.push({ e: e, dir: dir }); walk(path, used, dir > 0 ? e.b : e.a); path.pop(); used[i] = 0;
          if (at === null && !best) { used[i] = 1; path.push({ e: e, dir: -1 }); walk(path, used, e.a); path.pop(); used[i] = 0; } } }
    }
    // prefer a start that is nobody's destination (the real beginning of the path)
    var starts = es.map(function (e) { return e.a; }).filter(function (a) { return !es.some(function (x) { return x.b === a; }); });
    for (var s = 0; s < starts.length && !best; s++) walk([], [], starts[s]);
    if (!best) walk([], [], null);
    return best;
  }
  function hopHtml(e, dir, k) { var A = nodeInfo(dir > 0 ? e.a : e.b), B = nodeInfo(dir > 0 ? e.b : e.a), what = e.label.replace(/^\d+\s*/, '') || KIND[e.kind];
    return '<li><span class="n">' + k + '</span><div class="hop"><b>' + esc(A.name) + '</b> → <b>' + esc(B.name) + '</b><br><span class="what">' + esc(what) + '</span>'
      + (dir < 0 ? '<small>เส้นนี้จริง ๆ ชี้จาก ' + esc(B.name) + ' ไป ' + esc(A.name) + ' (ทิศกลับกับเส้นทางที่เลือก)</small>' : '')
      + '<small>' + esc(A.name) + ': ' + esc(A.role) + '</small><small>' + esc(B.name) + ': ' + esc(B.role) + '</small></div></li>'; }
  function esc(t) { return String(t).replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); }
  function showPicks() {
    $$('g.e.pick').forEach(function (g) { g.classList.remove('pick'); }); $$('.node.pk').forEach(function (n) { n.classList.remove('pk'); });
    svg.classList.toggle('picking', picks.length > 0);
    if (!picks.length) { panel.hidden = true; hops(); return; }
    var info = $('#info'); if (info) info.hidden = true;
    var es = picks.map(E); es.forEach(function (e) { e.g.classList.add('pick');
      [e.a, e.b].forEach(function (id) { var n = $('.node[data-id="' + CSS.escape(id) + '"]'); if (n) n.classList.add('pk'); }); });
    var html = '<button class="x" aria-label="ปิด">×</button>';
    if (es.length === 1) { var e = es[0], A = nodeInfo(e.a), B = nodeInfo(e.b);
      html += '<h3>' + esc(A.name) + ' → ' + esc(B.name) + '</h3><p class="route">' + esc(KIND[e.kind]) + '</p><ol>' + hopHtml(e, 1, 1) + '</ol>'
        + '<p class="tip">กด Shift หรือ Ctrl ค้างแล้วคลิกเส้นต่อไป เพื่อดูเส้นทางหลายช่วง เช่น A → B → C</p>'; }
    else { var path = order(es);
      if (path) { var names = [nodeInfo(path[0].dir > 0 ? path[0].e.a : path[0].e.b).name].concat(path.map(function (h) { return nodeInfo(h.dir > 0 ? h.e.b : h.e.a).name; }));
        html += '<h3>เส้นทาง ' + es.length + ' ช่วง</h3><p class="route">' + names.map(esc).join(' → ') + '</p><ol>' + path.map(function (h, i) { return hopHtml(h.e, h.dir, i + 1); }).join('') + '</ol>'
          + '<p class="tip">เริ่มที่ ' + esc(names[0]) + ' ผ่าน ' + (names.length > 2 ? names.slice(1, -1).map(esc).join(', ') : '-') + ' แล้วไปจบที่ ' + esc(names[names.length - 1]) + '</p>'; }
      else { html += '<h3>เลือกไว้ ' + es.length + ' เส้น</h3><ol>' + es.map(function (e, i) { return hopHtml(e, 1, i + 1); }).join('') + '</ol>'
          + '<p class="warn">เส้นที่เลือกไม่ได้ต่อกันเป็นเส้นทางเดียว ลองเลือกเส้นที่ปลายของเส้นหนึ่งเป็นต้นทางของอีกเส้น</p>'; } }
    panel.innerHTML = html; panel.hidden = false; panel.querySelector('.x').onclick = function () { picks = []; showPicks(); };
    hops();
  }
  svg.addEventListener('click', function (e) {
    if (editing) return; var g = e.target.closest && e.target.closest('g.e'); if (!g) return;
    e.stopImmediatePropagation(); var multi = e.shiftKey || e.ctrlKey || e.metaKey, i = picks.indexOf(g);
    if (multi) { if (i >= 0) picks.splice(i, 1); else picks.push(g); } else picks = (i >= 0 && picks.length === 1) ? [] : [g];
    showPicks();
  }, true);
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape' && picks.length && !editing) { picks = []; showPicks(); } });
  window.NORAS_REHOP = function () { setTimeout(hops, 0); };

  // redraw line jumps when a line type is shown or hidden
  $$('input[data-kind]').forEach(function (cb) { cb.addEventListener('change', function () { setTimeout(hops, 0); }); });
  render(); updateBar();
})();
