import re,sys,html
h=open(sys.argv[1]).read()
W, H = map(int, re.search(r'const W = (\d+), H = (\d+)', open(sys.argv[2]).read()).groups()) if len(sys.argv) > 2 else (324, 108)  # card size (structure-page.js)
cards=[(float(a),float(b),i) for a,b,i in re.findall(r'<g class="node[^"]*" transform="translate\(([-\d.]+),([-\d.]+)\)" tabindex="0" data-id="([^"]+)"',h)]
edges=re.findall(r'<g class="e e-(\w+)" data-a="([^"]+)" data-b="([^"]+)" data-routed="(\d)"[^>]*><path d="([^"]+)"',h)
def pts(d):
    toks=re.findall(r'([MLQ])([^MLQ]+)',d); out=[]
    for c,args in toks:
        nums=[float(x) for x in re.findall(r'-?[\d.]+',args)]
        if c=='M' or c=='L': p=(nums[0],nums[1])
        else: p=(nums[0],nums[1])  # corner control point
        if c=='L' and out and toks.index((c,args))<len(toks)-1: continue  # L before Q = trimmed corner start
        out.append(p)
    return out
segs=[]; unrouted=[]
for k,(kind,a,b,ok,d) in enumerate(edges):
    if ok=='0': unrouted.append((a,b))
    P=pts(html.unescape(d))
    for i in range(len(P)-1):
        segs.append((k,kind,a,b,P[i],P[i+1]))
ov=[]
for i in range(len(segs)):
    for j in range(i+1,len(segs)):
        k1,_,a1,b1,p,q=segs[i]; k2,_,a2,b2,r,t=segs[j]
        if k1==k2: continue
        if abs(p[1]-q[1])<.5 and abs(r[1]-t[1])<.5 and abs(p[1]-r[1])<4:
            lo=max(min(p[0],q[0]),min(r[0],t[0])); hi=min(max(p[0],q[0]),max(r[0],t[0]))
            if hi-lo>6: ov.append((a1,b1,a2,b2,'H',round(p[1]),round(hi-lo)))
        if abs(p[0]-q[0])<.5 and abs(r[0]-t[0])<.5 and abs(p[0]-r[0])<4:
            lo=max(min(p[1],q[1]),min(r[1],t[1])); hi=min(max(p[1],q[1]),max(r[1],t[1]))
            if hi-lo>6: ov.append((a1,b1,a2,b2,'V',round(p[0]),round(hi-lo)))
hit=[]
for k,kind,a,b,p,q in segs:
    for x,y,i in cards:
        x0,y0,x1,y1=x+3,y+3,x+W-3,y+H-3
        sx0,sx1=sorted((p[0],q[0])); sy0,sy1=sorted((p[1],q[1]))
        if sx1>x0 and sx0<x1 and sy1>y0 and sy0<y1: hit.append((a,b,i))
print('edges',len(edges),'segments',len(segs),'overlaps',len(ov),'card hits',len(hit),'unrouted',unrouted)
for o in ov[:15]: print('OV',o)
for x in hit[:15]: print('HIT',x)

# ---- 2026-12-02: text and crossings ----
def segs_hit(rx, ry, rw, rh, skip=None):
    out = []
    for k, kind, a, b, p, q in segs:
        if skip is not None and k == skip: continue
        sx0, sx1 = sorted((p[0], q[0])); sy0, sy1 = sorted((p[1], q[1]))
        if sx1 > rx and sx0 < rx + rw and sy1 > ry and sy0 < ry + rh: out.append((a, b))
    return out
texts = []
for x, y, w, hh_, t in re.findall(r'<g class="cat"[^>]*>\s*<rect x="([-\d.]+)" y="([-\d.]+)" width="([-\d.]+)" height="([-\d.]+)"[^>]*/>\s*<text class="ct"[^>]*>([^<]*)<', h):
    texts.append(('category title', html.unescape(t), float(x) + 12, float(y) + 12, len(html.unescape(t)) * 8.5, 24))
for x, y, w, hh_, t in re.findall(r'<g class="frame[^"]*">\s*<rect x="([-\d.]+)" y="([-\d.]+)" width="([-\d.]+)" height="([-\d.]+)"[^>]*/>\s*<text[^>]*>([^<]*)<', h):
    texts.append(('frame title', html.unescape(t), float(x) + 18, float(y) + 18, len(html.unescape(t)) * 11, 28))
labels = []
for k, m in enumerate(re.finditer(r'<g class="e e-\w+" data-a="[^"]+" data-b="[^"]+" data-routed="\d"[^>]*><path d="[^"]+"[^>]*/>(?:<g class="lab2?"><rect x="([-\d.]+)" y="([-\d.]+)" width="([-\d.]+)" height="([-\d.]+)")?', h)):
    if m.group(1): labels.append((k, float(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(4))))
th = [(t[0], t[1][:30], segs_hit(*t[2:])) for t in texts]
th = [x for x in th if x[2]]
lh = [(k, edges[k][1] + '>' + edges[k][2], segs_hit(x, y, w, hh_, skip=k)) for k, x, y, w, hh_ in labels]
lh = [x for x in lh if x[2]]
cross = 0
for i in range(len(segs)):
    k1, _, _, _, p, q = segs[i]
    for j in range(i + 1, len(segs)):
        k2, _, _, _, r, t = segs[j]
        if k1 == k2: continue
        if abs(p[1] - q[1]) < .5 and abs(r[0] - t[0]) < .5: hz, vt = (p, q), (r, t)
        elif abs(p[0] - q[0]) < .5 and abs(r[1] - t[1]) < .5: hz, vt = (r, t), (p, q)
        else: continue
        if min(hz[0][0], hz[1][0]) < vt[0][0] < max(hz[0][0], hz[1][0]) and min(vt[0][1], vt[1][1]) < hz[0][1] < max(vt[0][1], vt[1][1]): cross += 1
m = re.search(r'full=\[0,0,(\d+),(\d+)\]', h)
print('titles crossed', len(th), 'labels crossed', len(lh), 'crossings', cross, 'labels', len(labels), 'canvas', m.groups() if m else None)
for x in th[:10]: print('TITLE', x)
for x in lh[:10]: print('LABEL', x)
# crossings among the lines shown by default (alert flow, data, replication)
vis = [s for s in segs if s[1] in ('flow', 'data', 'repl')]
cv = 0
for i in range(len(vis)):
    k1, _, _, _, p, q = vis[i]
    for j in range(i + 1, len(vis)):
        k2, _, _, _, r, t = vis[j]
        if k1 == k2: continue
        if abs(p[1] - q[1]) < .5 and abs(r[0] - t[0]) < .5: hz, vt = (p, q), (r, t)
        elif abs(p[0] - q[0]) < .5 and abs(r[1] - t[1]) < .5: hz, vt = (r, t), (p, q)
        else: continue
        if min(hz[0][0], hz[1][0]) < vt[0][0] < max(hz[0][0], hz[1][0]) and min(vt[0][1], vt[1][1]) < hz[0][1] < max(vt[0][1], vt[1][1]): cv += 1
print('crossings among default-visible lines', cv)
