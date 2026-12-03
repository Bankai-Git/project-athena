"""End-to-end flowchart of the N.O.R.A.S. alert flow (Thai), as a standalone SVG.

Drawn with the standard flowchart symbols (ISO 5807 / ANSI):
  terminator (start / end), process, decision (exactly two labelled exits: ใช่ / ไม่ใช่),
  data input/output, stored data (database), document, on-page connector,
  flow lines with arrowheads, read top to bottom. One start point; lines never cross
  (connectors A/B are used instead of crossing lines).

It follows the code as of 2026-11-26/27:
  noras-core/app/api/routes.py (webhook intake), app/analysis/service.py (queue,
  settle / boot grace, urgent severity 0, skipped, retries, timeout not retried),
  app/analysis/pipeline.py (hybrid: hermes-tools -> Hermes review -> Typhoon, local fallback),
  Zabbix action -> Discord.
"""
from html import escape

COLX = {0: 190, 1: 640, 2: 1110, 3: 1540}
ROWH, TOP = 156, 310
SIZE = {"T": (320, 60), "P": (360, 74), "D": (360, 104), "IO": (360, 70), "DB": (360, 86), "DOC": (360, 84), "C": (48, 48)}

# id, type, col, row, Thai text
NODES = [
    ("start", "T", 1, 0, "เริ่ม: อุปกรณ์หรือบริการเริ่มมีปัญหา"),
    ("poll", "P", 1, 1, "Zabbix ตรวจตามรอบ (SNMPv3 / agent / HTTP)"),
    ("d_trig", "D", 1, 2, "trigger ทำงาน?"),
    ("hook", "IO", 1, 3, "Zabbix ส่ง webhook (problem) ถึง Core"),
    ("d_tok", "D", 1, 4, "token ถูกต้อง?"),
    ("end401", "T", 2, 4, "จบ: ปฏิเสธ (HTTP 401)"),
    ("d_dup", "D", 1, 5, "เหตุการณ์นี้เคยรับแล้ว?"),
    ("enddup", "T", 2, 5, "จบ: ตอบว่าซ้ำ ไม่บันทึกใหม่"),
    ("store_ev", "DB", 1, 6, "บันทึก Event ลง noras-postgres"),
    ("d_need", "D", 1, 7, "ระดับ ≥ Warning หรือ Not classified?"),
    ("endno", "T", 2, 7, "จบ: ไม่ต้องวิเคราะห์"),
    ("d_urg", "D", 1, 8, "Not classified (ระดับ 0)?"),
    ("q_urg", "P", 2, 8, "คิวด่วน: วิเคราะห์ทันที ก่อนงานอื่น"),
    ("q_norm", "P", 1, 9, "คิวปกติ: รอ 2 นาที (หลังบูตรอจนเครื่องเปิดครบ 15 นาที)"),
    ("connA_in", "C", 0, 10, "A"),
    ("worker", "P", 1, 10, "worker หยิบงานถัดไป (ทีละงาน)"),
    ("d_res", "D", 1, 11, "Zabbix แจ้งว่าปัญหาหายแล้ว?"),
    ("skipped", "T", 2, 11, "จบ: บันทึก skipped ไม่เรียก AI"),
    ("d_ext", "D", 1, 12, "เปิดใช้ AI ภายนอก (Typhoon, https)?"),
    ("tools", "P", 1, 13, "hermes-tools เก็บข้อมูล + ปิดบังข้อมูลลับ"),
    ("d_tools", "D", 1, 14, "เก็บข้อมูลได้?"),
    ("review", "P", 1, 15, "Hermes ตรวจทาน 1 ครั้ง + ปิดบัง IP/MAC"),
    ("d_rev", "D", 1, 16, "ตรวจทานสำเร็จ?"),
    ("connB_out", "C", 0, 16, "B"),
    ("typhoon", "P", 1, 17, "Typhoon เขียนผลภาษาไทย (เครื่องมือ 1 รอบ · สคริปต์ตรวจผล)"),
    ("d_ty", "D", 1, 18, "Typhoon สำเร็จ?"),
    ("local", "P", 2, 19, "Hermes วิเคราะห์เองในเครื่อง (รอได้ถึง 45 นาที)"),
    ("d_loc", "D", 2, 20, "วิเคราะห์สำเร็จ?"),
    ("connB_in", "C", "B_IN", 21, "B"),
    ("d_to", "D", 2, 21, "หมดเวลารอ?"),
    ("endto", "T", 3, 21, "จบ: failed (ไม่ส่งซ้ำ เพราะ Hermes ยังทำงานต่อ)"),
    ("d_try", "D", 2, 22, "ลองครบ 4 ครั้งแล้ว?"),
    ("endtry", "T", 3, 22, "จบ: failed"),
    ("wait", "P", 2, 23, "รอ 1 / 5 / 15 นาที แล้วลองใหม่"),
    ("connA_out", "C", 2, 24, "A"),
    ("store_res", "DB", 1, 21, "บันทึกผลลง alert_analyses (completed)"),
    ("ack", "P", 1, 22, "Core เพิ่มผลในปัญหา Zabbix (event.acknowledge)"),
    ("ack_wait", "P", 0, 23, "รอ 1 / 5 / 15 นาที แล้วส่งใหม่"),
    ("d_ack", "D", 1, 23, "บันทึกใน Zabbix สำเร็จ?"),
    ("action", "P", 1, 24, "Zabbix Action (update operation) ทำงาน"),
    ("discord", "DOC", 1, 25, "ข้อความแจ้งผู้ดูแลใน Discord #noras-notification"),
    ("end", "T", 1, 26, "จบ"),
]


def _xy(col, row):
    x = 860 if col == "B_IN" else COLX[col]
    return x, TOP + row * ROWH


N = {}
for nid, typ, col, row, text in NODES:
    x, y = _xy(col, row)
    w, h = SIZE[typ]
    N[nid] = {"id": nid, "t": typ, "x": x, "y": y, "w": w, "h": h, "text": text}


def top(n): return (N[n]["x"], N[n]["y"] - N[n]["h"] / 2)
def bot(n): return (N[n]["x"], N[n]["y"] + N[n]["h"] / 2)
def lft(n): return (N[n]["x"] - N[n]["w"] / 2, N[n]["y"])
def rgt(n): return (N[n]["x"] + N[n]["w"] / 2, N[n]["y"])


BUS_X = COLX[2]
JY = N["d_loc"]["y"]  # junction of the local result into the main line
LOOP_X = COLX[0] + 120

# (points, label, label anchor index) — every line ends with an arrow, except joins (arrow onto the joined line)
EDGES = [
    ([bot("start"), top("poll")], None),
    ([bot("poll"), top("d_trig")], None),
    ([lft("d_trig"), (LOOP_X, N["d_trig"]["y"]), (LOOP_X, N["poll"]["y"]), lft("poll")], "ไม่ใช่"),
    ([bot("d_trig"), top("hook")], "ใช่"),
    ([bot("hook"), top("d_tok")], None),
    ([rgt("d_tok"), lft("end401")], "ไม่ใช่"),
    ([bot("d_tok"), top("d_dup")], "ใช่"),
    ([rgt("d_dup"), lft("enddup")], "ใช่"),
    ([bot("d_dup"), top("store_ev")], "ไม่ใช่"),
    ([bot("store_ev"), top("d_need")], None),
    ([rgt("d_need"), lft("endno")], "ไม่ใช่"),
    ([bot("d_need"), top("d_urg")], "ใช่"),
    ([rgt("d_urg"), lft("q_urg")], "ใช่"),
    ([bot("q_urg"), (COLX[2], N["worker"]["y"]), rgt("worker")], None),
    ([bot("d_urg"), top("q_norm")], "ไม่ใช่"),
    ([bot("q_norm"), top("worker")], None),
    ([rgt("connA_in"), lft("worker")], None),
    ([bot("worker"), top("d_res")], None),
    ([rgt("d_res"), lft("skipped")], "ใช่"),
    ([bot("d_res"), top("d_ext")], "ไม่ใช่"),
    ([rgt("d_ext"), (BUS_X, N["d_ext"]["y"]), top("local")], "ไม่ใช่"),
    ([bot("d_ext"), top("tools")], "ใช่"),
    ([bot("tools"), top("d_tools")], None),
    ([rgt("d_tools"), (BUS_X, N["d_tools"]["y"])], "ไม่ใช่", "join"),
    ([bot("d_tools"), top("review")], "ใช่"),
    ([bot("review"), top("d_rev")], None),
    ([lft("d_rev"), rgt("connB_out")], "ไม่ใช่"),
    ([bot("d_rev"), top("typhoon")], "ใช่"),
    ([bot("typhoon"), top("d_ty")], None),
    ([rgt("d_ty"), (BUS_X, N["d_ty"]["y"])], "ไม่ใช่", "join"),
    ([bot("d_ty"), top("store_res")], "ใช่"),
    ([bot("local"), top("d_loc")], None),
    ([lft("d_loc"), (N["d_ty"]["x"], JY)], "ใช่", "join"),
    ([bot("d_loc"), top("d_to")], "ไม่ใช่"),
    ([rgt("connB_in"), lft("d_to")], None),
    ([rgt("d_to"), lft("endto")], "ใช่"),
    ([bot("d_to"), top("d_try")], "ไม่ใช่"),
    ([rgt("d_try"), lft("endtry")], "ใช่"),
    ([bot("d_try"), top("wait")], "ไม่ใช่"),
    ([bot("wait"), top("connA_out")], None),
    ([bot("store_res"), top("ack")], None),
    ([bot("ack"), top("d_ack")], None),
    ([lft("d_ack"), rgt("ack_wait")], "ไม่ใช่"),
    ([top("ack_wait"), (N["ack_wait"]["x"], N["ack"]["y"]), lft("ack")], None),
    ([bot("d_ack"), top("action")], "ใช่"),
    ([bot("action"), top("discord")], None),
    ([bot("discord"), top("end")], None),
]
JOINS = [(BUS_X, N["d_tools"]["y"]), (BUS_X, N["d_ty"]["y"]), (N["d_ty"]["x"], JY)]


def _wrap(text, n):
    words, out, cur = text.split(" "), [], ""
    for w in words:
        if len((cur + " " + w).strip()) <= n:
            cur = (cur + " " + w).strip()
        else:
            if cur:
                out.append(cur)
            cur = w
    if cur:
        out.append(cur)
    return out


def _shape(n):
    x, y, w, h, t = n["x"], n["y"], n["w"], n["h"], n["t"]
    l, r, tp, bt = x - w / 2, x + w / 2, y - h / 2, y + h / 2
    if t == "T":
        s = f'<rect class="s s-t" x="{l}" y="{tp}" width="{w}" height="{h}" rx="{h/2}"/>'
    elif t == "P":
        s = f'<rect class="s s-p" x="{l}" y="{tp}" width="{w}" height="{h}" rx="4"/>'
    elif t == "D":
        s = f'<polygon class="s s-d" points="{x},{tp} {r},{y} {x},{bt} {l},{y}"/>'
    elif t == "IO":
        k = 24
        s = f'<polygon class="s s-io" points="{l + k},{tp} {r},{tp} {r - k},{bt} {l},{bt}"/>'
    elif t == "DB":
        e = 12
        s = (f'<path class="s s-db" d="M{l},{tp + e} A{w/2},{e} 0 0 1 {r},{tp + e} L{r},{bt - e} A{w/2},{e} 0 0 1 {l},{bt - e} Z"/>'
             f'<path class="s-db2" d="M{l},{tp + e} A{w/2},{e} 0 0 0 {r},{tp + e}"/>')
    elif t == "DOC":
        wv = 12
        s = (f'<path class="s s-doc" d="M{l},{tp} L{r},{tp} L{r},{bt - wv} '
             f'C{x + w/4},{bt - 2.4 * wv} {x - w/4},{bt + 1.2 * wv} {l},{bt - wv} Z"/>')
    else:  # connector
        s = f'<circle class="s s-c" cx="{x}" cy="{y}" r="{w/2}"/>'
    if t == "C":
        txt = f'<text class="tc" x="{x}" y="{y + 7}" text-anchor="middle">{escape(n["text"])}</text>'
    else:
        width = {"D": 22, "T": 30}.get(t, 30)
        lines = _wrap(n["text"], width)
        dy = (-(len(lines) - 1) * 10) + (-6 if t == "DOC" else 0)
        txt = "".join(f'<text class="tx{" td" if t == "D" else ""}" x="{x}" y="{y + 6 + dy + i * 20}" text-anchor="middle">{escape(li)}</text>'
                      for i, li in enumerate(lines))
    return f'<g class="n n-{t.lower()}">{s}{txt}</g>'


def _edge(e):
    pts, label = e[0], e[1]
    join = len(e) > 2
    d = "M" + " L".join(f"{x},{y}" for x, y in pts)
    lab = ""
    if label:
        (x1, y1), (x2, y2) = pts[0], pts[1]
        if x1 == x2:   # leaves downward: label right of the line
            lab = f'<text class="yl" x="{x1 + 10}" y="{y1 + 22}">{label}</text>'
        else:          # leaves sideways: label above the line
            sx = 1 if x2 > x1 else -1
            lab = f'<text class="yl" x="{x1 + sx * 12}" y="{y1 - 9}" text-anchor="{"start" if sx > 0 else "end"}">{label}</text>'
    return f'<g class="f"><path d="{d}" marker-end="url(#fa)"/>{lab}</g>'


def _legend():
    items = [("T", "จุดเริ่ม / จุดจบ (Terminator)"), ("P", "ขั้นตอนการทำงาน (Process)"),
             ("D", "การตัดสินใจ: ใช่ / ไม่ใช่ (Decision)"), ("IO", "รับ / ส่งข้อมูล (Data)"),
             ("DB", "บันทึกข้อมูล (Database)"), ("DOC", "ข้อความ / เอกสาร (Document)"),
             ("C", "จุดเชื่อมต่อ (Connector)")]
    out, x = [], 60
    for i, (t, name) in enumerate(items):
        cx, cy = 150 + (i % 4) * 430, 120 + (i // 4) * 86
        w, h = SIZE[t]
        sw, sh = (min(w, 120), min(h, 56)) if t != "C" else (36, 36)
        fake = {"x": cx - 70, "y": cy, "w": sw, "h": sh, "t": t, "text": "A" if t == "C" else ""}
        g = _shape(fake)
        out.append(g + f'<text class="lg" x="{cx + 6}" y="{cy + 6}">{escape(name)}</text>')
    out.append(f'<g class="f"><path d="M1440,206 L1540,206" marker-end="url(#fa)"/></g><text class="lg" x="1556" y="212">ทิศทางการไหล</text>')
    return "".join(out)


def svg() -> str:
    height = TOP + 26 * ROWH + 100
    width = 1780
    joins = "".join(f'<circle class="j" cx="{x}" cy="{y}" r="6"/>' for x, y in JOINS)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" role="img" aria-label="ผังขั้นตอนการทำงาน N.O.R.A.S.">'
        '<defs><marker id="fa" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">'
        '<path d="M0,0 L10,5 L0,10 z" class="fa"/></marker></defs>'
        f'<text class="h1" x="60" y="56">ผังขั้นตอนการทำงาน (Flowchart): จากปัญหาเกิด จนถึงแจ้งผู้ดูแล</text>'
        f'<rect class="lgb" x="40" y="80" width="{width - 80}" height="160" rx="12"/>'
        + _legend()
        + "".join(_edge(e) for e in EDGES) + joins
        + "".join(_shape(n) for n in N.values())
        + "</svg>"
    )


if __name__ == "__main__":
    import pathlib
    out = pathlib.Path(__file__).with_name("flowchart.svg")
    out.write_text(svg(), encoding="utf-8")
    print(out)
