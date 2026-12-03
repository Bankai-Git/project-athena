# 2026-11-25: redraw NORAS_System_Architecture_v2.pdf from the running system
# (docker ps / networks / ports on desktop-linux), REV. 03 · AS-BUILT.
# Usage: uv run --no-project --with weasyprint python -I <this> <out.pdf> [out.png]
import html
import sys

from weasyprint import HTML

W, H = 2700, 1800
boxes, arrows = [], []

C = {  # accent colours per role
    "ai": "#7c4dcc", "core": "#13897b", "zbx": "#d32f2f", "obs": "#e07b1f",
    "data": "#c8901c", "ext": "#5b7083", "off": "#9aa7b3", "net": "#2f7ee6",
}


def e(s):
    return html.escape(s)


def chip(text, colour, solid=False):
    style = (f"background:{colour};color:#fff" if solid
             else f"background:{colour}1a;color:{colour}")
    return f'<span class="chip" style="{style}">{e(text)}</span>'


def badge(n):
    return f'<span class="num">{n}</span>'


def card(x, y, w, h, kind, title, image="", lines=(), chips=(), nums=(), dim=False):
    head = "".join(badge(n) for n in nums)
    body = "".join(f"<div class='ln'>{ln}</div>" for ln in lines)
    tags = "".join(chips)
    img = f"<div class='img'>{e(image)}</div>" if image else ""
    boxes.append(
        f'<div class="card{" dim" if dim else ""}" style="left:{x}px;top:{y}px;width:{w}px;height:{h}px;'
        f'border-top:6px solid {C[kind]}"><div class="ct">{head}<span style="color:{C[kind]}">'
        f'{e(title)}</span></div>{img}{body}<div class="tags">{tags}</div></div>')


def frame(x, y, w, h, cls, label, sub="", colour="#17324d"):
    boxes.append(f'<div class="{cls}" style="left:{x}px;top:{y}px;width:{w}px;height:{h}px">'
                 f'<div class="fl" style="background:{colour}">{e(label)}</div>'
                 f'{f"<div class=fs>{sub}</div>" if sub else ""}</div>')


def raw(x, y, w, h, inner, cls="free"):
    boxes.append(f'<div class="{cls}" style="left:{x}px;top:{y}px;width:{w}px;height:{h}px">{inner}</div>')


def arrow(points, colour, both=False, dash=False, width=4):
    arrows.append((points, colour, both, dash, width))


def label(x, y, text, colour, n=None):
    raw(x, y, 520, 40, f'<span class="al" style="color:{colour};border-color:{colour}">'
        f'{badge(n) if n else ""}{e(text)}</span>')


# ------------------------------------------------------------------ header
raw(90, 40, 1600, 170,
    '<div class="kicker">N.O.R.A.S SYSTEM ARCHITECTURE</div>'
    '<div class="title">N.O.R.A.S — System Architecture</div>'
    '<div class="subtitle">แผนภาพตามระบบที่รันจริง (as-built 2026-11-25): Ubuntu Server เครื่องเดียว · '
    'Docker Desktop · 2 Container Group · 22 containers</div>')
raw(2080, 40, 530, 44, '<span class="rev">SINGLE HOST · AS-BUILT · REV. 03 · 2026-11-25</span>')
raw(1880, 100, 730, 112,
    '<div class="legend"><b>LEGEND</b><br>'
    f'{chip("container", C["core"])} การ์ด = 1 container (ชื่อ service · image · port) &nbsp; '
    f'{chip("127.0.0.1:port", C["ext"])} port ที่เปิดบน host (localhost เท่านั้น)<br>'
    f'{badge(1)} ลำดับใน Alert flow &nbsp; ── ข้อมูล/API &nbsp; - - - ขอบเขตการติดตั้ง &nbsp; '
    f'<span style="color:{C["off"]}">■</span> หยุดอยู่ (ตั้งใจ)</div>')

# ------------------------------------------------------------------ external
raw(90, 228, 1000, 152,
    f'<div class="ext"><div class="et" style="color:{C["ext"]}">ภายนอก · Internet (HTTPS ขาออกเท่านั้น)</div>'
    '<div class="ecol"><b>AI ภายนอก: SCB 10X Typhoon</b><br>typhoon-v2.5-30b-a3b-instruct · OpenAI-compatible<br>'
    'รับเฉพาะสรุปที่ปิดข้อมูลแล้ว (ไม่มี IP/MAC/serial/รหัสผ่าน)<br>ถอด/เปลี่ยนได้: EXTERNAL_AI_ENABLED=false</div>'
    '<div class="ecol"><b>แหล่งความรู้ของ Hermes</b><br>เรียนรู้ด้านเครือข่ายเท่านั้น · 01:00–05:00<br>'
    '≥2 แหล่งที่เชื่อถือได้ (อย่างน้อย 1 tier A)<br>สอบ 100 ข้อ + Typhoon รับรองผล</div></div>')
raw(1820, 228, 790, 152,
    f'<div class="ext"><div class="et" style="color:{C["ext"]}">Network Devices · LAN 172.18.144.0/24</div>'
    '<div>สวิตช์/เราเตอร์ที่ Zabbix ดึงข้อมูลผ่าน <b>SNMPv3 authPriv</b> (read-only)</div>'
    '<div class="muted">SNMP trap และ ICMP ปิดอยู่ · Oxidized จะสำรอง config เมื่อมีอุปกรณ์ใน router.db</div></div>')

# ------------------------------------------------------------------ host / VM
frame(60, 405, 2580, 1068, "host", "UBUNTU SERVER · HOST เดียว · ProLiant DL360 Gen9",
      colour="#17324d")
frame(85, 462, 2530, 868, "vm", "DOCKER DESKTOP · context desktop-linux · VM 94 GiB RAM / 40 CPU · "
      "address pool 172.24.0.0/13", colour="#2c6e9e")

# host-native strip (outside the VM)
card(110, 1345, 570, 112, "zbx", "Zabbix agent 2 (native บน host)", "",
     ["ตรวจตัวเครื่อง · 127.0.0.1:10050 ← zabbix-server ผ่าน host.docker.internal"])
card(700, 1345, 320, 112, "ai", "โมเดล Ollama บน host", "",
     ["/usr/share/ollama → bind mount เข้า ollama"])

# ------------------------------------------------------------------ group 1
frame(110, 515, 900, 800, "group g1", "CONTAINER · SERVER UBUNTU 1",
      sub=f"AI &amp; ANALYSIS · Compose project <b>noras-server-ubuntu-1</b> {chip('net: noras_ai', C['ai'])}",
      colour=C["ai"])
card(130, 620, 860, 270, "ai", "hermes · Hermes Agent v0.23.1", "noras/hermes-agent:psql",
     ["รับ alert จาก Core → วิเคราะห์ → ส่งผลกลับ Core (ไม่แจ้ง Admin เอง)",
      "Hybrid: hermes-tools เก็บ+ตัดข้อมูล → gpt-oss ตรวจ/สรุป 1 ครั้ง → Typhoon เขียนภาษาไทย",
      "Typhoon ล้มเหลว/ปิดอยู่ → วิเคราะห์ในเครื่องทั้งหมด",
      "Self-learning ตอนกลางคืน · skill network · memory-guard hook",
      "อ่านจาก Cache · เขียน DB หลัก · role hermes (SUPERUSER) · skill noras-data"],
     [chip("127.0.0.1:8642 API", C["ext"]), chip("127.0.0.1:9119 dashboard", C["ext"]),
      chip("noras_link · noras_database · noras_observability · noras_ai", C["net"])], nums=(3, 4, 5))
card(130, 910, 420, 180, "ai", "ollama · Local LLM", "ollama/ollama:0.40.17",
     ["โมเดล <b>gpt-oss:20b</b> (MXFP4) · context 32k", "ใช้ไฟล์โมเดลจาก host"],
     [chip("127.0.0.1:11434", C["ext"])])
card(570, 910, 420, 180, "ai", "hermes-tools", "noras/hermes-agent:psql",
     ["สคริปต์ดึงข้อมูลแบบอ่านอย่างเดียว", "ตัดรหัสผ่าน/คีย์/IP/MAC/serial ด้วยโค้ด"],
     [chip("noras_link · noras_ai", C["net"])], nums=(4,))
card(130, 1110, 420, 180, "data", "hermes-cache-noras", "postgres:17-alpine",
     ["Hot standby อ่านอย่างเดียว", "← noras-postgres (streaming WAL)"],
     [chip("noras_database · noras_ai", C["net"])])
card(570, 1110, 420, 180, "data", "hermes-cache-netbox", "postgres:18-alpine",
     ["Hot standby อ่านอย่างเดียว", "← netbox-db (streaming WAL)"],
     [chip("netbox default · noras_ai", C["net"])])

# ------------------------------------------------------------------ noras_link
raw(1030, 515, 200, 800,
    f'<div class="link"><div class="lt">noras_link</div><div class="muted">Docker network ระหว่าง 2 กลุ่ม '
    '(แทน Tailscale เดิม)</div>'
    '<div class="nets"><b>เครือข่ายอื่น</b><br><b>noras_database</b>: Postgres, Core, bot, Zabbix, Grafana, '
    'Adminer, agent2, Hermes, cache<br><b>noras_observability</b>: Prometheus, Loki, Fluent Bit, Grafana, '
    'Zabbix, Core, NetBox, Oxidized, Hermes<br><b>noras_ai</b>: Ollama, Hermes, tools, cache</div></div>')

# ------------------------------------------------------------------ group 2
frame(1250, 515, 1340, 800, "group g2", "CONTAINER · SERVER UBUNTU 2",
      sub="CORE &amp; DATA PLATFORM · Compose project <b>noras-server-ubuntu-2</b>",
      colour=C["core"])
# column A: Core, bot, Grafana, Prometheus
card(1270, 620, 420, 230, "core", "core · N.O.R.A.S. Core", "noras-server-ubuntu-2-core (FastAPI)",
     ["รับ Zabbix webhook → เก็บ event", "≥ Warning → ขอ Hermes วิเคราะห์ → alert_analyses",
      "event.acknowledge กลับ Zabbix API", "สรุปรายวัน 05:30 → Discord (daily_reports)"],
     [chip("127.0.0.1:8000", C["ext"])], nums=(2, 3, 5, 6))
card(1270, 865, 420, 150, "core", "discord-bot · N.O.R.A.S. AI", "image เดียวกับ Core",
     ["แชต #noras-chat ↔ Typhoon โดยตรง", "/help /ask /alert /problems /status /clear"],
     [chip("WebSocket ขาออก · ไม่มี port", C["ext"])], nums=(8,))
card(1270, 1030, 420, 125, "obs", "grafana", "grafana/grafana:13.3.1",
     ["Dashboard คู่กับ Zabbix · อ่าน view noras_zabbix"], [chip("127.0.0.1:3000", C["ext"])])
card(1270, 1170, 420, 120, "obs", "prometheus", "prom/prometheus:v3.16.0",
     ["metrics ของบริการ (Loki, Fluent Bit)"], [chip("127.0.0.1:9090", C["ext"])])
# column B: Zabbix + logs
card(1710, 620, 420, 170, "zbx", "zabbix-server · Zabbix 7.0.32", "zabbix-server-pgsql",
     ["SNMPv3 polling · Template · Trigger", "Alerting: Trigger → Action → Webhook",
      "ข้อมูลอยู่ใน noras DB (schema zabbix)"], nums=(1, 2, 7))
card(1710, 805, 420, 125, "zbx", "zabbix-web · Management หลัก", "zabbix-web-nginx-pgsql",
     ["Frontend + API (Core ใช้ acknowledge)"], [chip("127.0.0.1:8080", C["ext"])], nums=(6,))
card(1710, 945, 420, 120, "zbx", "zabbix-agent2 (sidecar)", "zabbix-agent2:7.0.32",
     ["ตรวจ PostgreSQL ทั้ง 2 DB · role zbx_monitor"])
card(1710, 1080, 420, 100, "obs", "loki", "grafana/loki:3.7.8", [], [chip("127.0.0.1:3100", C["ext"])])
card(1710, 1195, 420, 95, "obs", "fluent-bit → loki", "fluent/fluent-bit:5.2.0", [],
     [chip("127.0.0.1:1514 · :5514 syslog TCP", C["ext"])])
# column C: data stores
card(2150, 620, 420, 210, "data", "noras-postgres · PostgreSQL 17", "postgres:17-alpine",
     ["DB noras: Core (event, incident, analyses, chat, learning)",
      "schema zabbix (role zabbix) · view noras_zabbix", "→ hermes-cache-noras (replica)"],
     [chip("127.0.0.1:54329", C["ext"])])
card(2150, 845, 420, 230, "data", "NetBox stack", "netboxcommunity/netbox:v4.7",
     ["netbox · netbox-worker", "netbox-db (PostgreSQL 18) → hermes-cache-netbox",
      "redis · redis-cache (Valkey 9.1)", "Inventory / IPAM / Topology"],
     [chip("127.0.0.1:8008", C["ext"])])
card(2150, 1090, 420, 95, "data", "adminer · เว็บจัดการ DB", "adminer:5.5.1", [],
     [chip("127.0.0.1:8081", C["ext"])])
card(2150, 1200, 420, 90, "off", "oxidized · หยุดอยู่ (router.db ว่าง)", "oxidized/oxidized", [],
     [chip("127.0.0.1:8888", C["off"])], dim=True)

# ------------------------------------------------------------------ bottom
raw(90, 1498, 1180, 210,
    f'<div class="ext"><div class="et" style="color:#5865f2">Discord · เซิร์ฟเวอร์ Project Athena</div>'
    '<div class="ecol"><b>#noras-notification</b> (แจ้งเตือนเท่านั้น)<br>Zabbix โพสต์ตรงผ่าน REST API '
    '(action N.O.R.A.S. Discord · token ใน secret macro)<br>alert ทุกระดับ + ผลวิเคราะห์ · ไม่รับคำสั่ง</div>'
    '<div class="ecol"><b>#noras-chat</b> + thread ต่อ alert<br>discord-bot (slash commands)<br>'
    'สรุปรายวัน 05:30 จาก Core</div></div>')
raw(1310, 1498, 500, 210,
    '<div class="admin"><div class="at">Admin</div>ผู้ดูแลระบบ<br>รับแจ้งเตือนทาง Discord<br>'
    'จัดการผ่าน Zabbix (+ Grafana)<br>ปุ่ม "คุยกับ AI" → thread ใน #noras-chat</div>')
steps = [
    "zabbix-server ดึงข้อมูลอุปกรณ์ผ่าน SNMPv3",
    "Zabbix Alerting ส่ง webhook → core (เก็บทุก event)",
    "core ขอ hermes วิเคราะห์ (ระดับ Warning ขึ้นไป) ผ่าน noras_link",
    "hermes: hermes-tools → gpt-oss → Typhoon (ส่งออกเฉพาะสรุป)",
    "hermes ส่งผลกลับ core → เก็บใน alert_analyses",
    "core เพิ่มผลเป็นข้อความใน problem (event.acknowledge)",
    "Zabbix update operation → Discord #noras-notification",
    "Admin คุยต่อใน #noras-chat (discord-bot ↔ Typhoon)",
]
raw(1850, 1478, 760, 266,
    '<div class="flow"><b>ALERT FLOW</b> · การอัปเดตจาก flow นี้ไม่ย้อนกลับไป Hermes (ไม่วนลูป)'
    + "".join(f"<div class='st'>{badge(i)}{e(s)}</div>" for i, s in enumerate(steps, 1)) + "</div>")
raw(90, 1752, 1750, 40,
    '<span class="muted"><b>NOTATION</b> · Host = Ubuntu Server เครื่องเดียว · Container Group = Docker Compose '
    'project · การ์ด = container จริงจาก docker ps · port ทุกตัว bind 127.0.0.1 เท่านั้น · '
    'Remember/README.md เป็นแหล่งอ้างอิงหลัก</span>')

# ------------------------------------------------------------------ arrows
arrow([(1920, 380), (1920, 616)], C["zbx"])                                  # 1 devices
label(1935, 430, "SNMPv3 authPriv · UDP/161", C["zbx"], 1)
arrow([(1268, 735), (994, 735)], C["net"], both=True)                       # 3/5 core<->hermes
label(1040, 680, "วิเคราะห์ / ผล", C["net"], 3)
arrow([(760, 616), (760, 384)], C["ext"], both=True, dash=True)            # 4 Typhoon
label(775, 560, "HTTPS · สรุปที่ปิดข้อมูลแล้ว", C["ext"], 4)
arrow([(1920, 1312), (1920, 1484), (1000, 1484), (1000, 1494)], C["zbx"])   # 7 zabbix->discord
label(1290, 1440, "Discord REST API", C["zbx"], 7)
arrow([(1268, 960), (1244, 960), (1244, 1494)], "#5865f2", both=True)       # 8 bot<->discord
arrow([(1272, 1610), (1306, 1610)], "#5865f2", both=True)                   # discord<->admin


def svg():
    out = []
    for pts, col, both, dash, wd in arrows:
        d = " ".join(f"{x},{y}" for x, y in pts)
        da = ' stroke-dasharray="14 10"' if dash else ""
        out.append(f'<polyline points="{d}" fill="none" stroke="{col}" stroke-width="{wd}"{da}/>')
        ends = [(pts[-2], pts[-1])] + ([(pts[1], pts[0])] if both else [])
        for (x1, y1), (x2, y2) in ends:
            import math
            a = math.atan2(y2 - y1, x2 - x1)
            s = 18
            p = [(x2, y2), (x2 - s * math.cos(a - .45), y2 - s * math.sin(a - .45)),
                 (x2 - s * math.cos(a + .45), y2 - s * math.sin(a + .45))]
            out.append(f'<polygon points="{" ".join(f"{px:.1f},{py:.1f}" for px, py in p)}" fill="{col}"/>')
    return (f'<svg class="ov" width="{W}" height="{H}" viewBox="0 0 {W} {H}" '
            f'xmlns="http://www.w3.org/2000/svg">{"".join(out)}</svg>')


F = "/usr/share/fonts/truetype/noto/"
CSS = f"""
@font-face {{font-family: N; src: url(file://{F}NotoSans-Regular.ttf);}}
@font-face {{font-family: N; font-weight: bold; src: url(file://{F}NotoSans-Bold.ttf);}}
@font-face {{font-family: T; src: url(file://{F}NotoSansThai-Regular.ttf);}}
@font-face {{font-family: T; font-weight: bold; src: url(file://{F}NotoSansThai-Bold.ttf);}}
@font-face {{font-family: M; src: url(file://{F}NotoSansMono-Regular.ttf);}}
@page {{size: {W}px {H}px; margin: 0;}}
* {{box-sizing: border-box; margin: 0; padding: 0;}}
body {{width: {W}px; height: {H}px; position: relative; background: #f4f8fc;
      font-family: N, T; color: #1d3d5b; font-size: 17px; line-height: 1.35;}}
.free, .card, .host, .vm, .group {{position: absolute;}}
.ov {{position: absolute; left: 0; top: 0;}}
.kicker {{font-size: 20px; font-weight: bold; letter-spacing: 3px; color: #2f6f99;}}
.title {{font-size: 58px; font-weight: bold; color: #17324d; margin-top: 6px;}}
.subtitle {{font-size: 22px; color: #52657a; margin-top: 6px;}}
.rev {{background: #e2edf7; border-radius: 22px; padding: 9px 22px; font-weight: bold; font-size: 16px;}}
.legend {{background: #fff; border: 1.5px solid #d4e0eb; border-radius: 12px; padding: 12px 18px;
         font-size: 14px; line-height: 1.75;}}
.chip {{display: inline-block; border-radius: 12px; padding: 1px 10px; font-size: 13.5px;
       font-weight: bold; margin: 3px 4px 0 0;}}
.num {{display: inline-block; width: 26px; height: 26px; border-radius: 13px; background: #17324d;
      color: #fff; font-size: 15px; font-weight: bold; text-align: center; line-height: 26px;
      margin-right: 6px;}}
.host {{border: 3px dashed #17324d; border-radius: 26px;}}
.vm {{border: 2.5px dashed #2c6e9e; border-radius: 20px; background: #ffffff55;}}
.group {{border-radius: 18px; border: 2px solid #c6d7e6;}}
.g1 {{background: #f3effc;}} .g2 {{background: #eaf6f3;}}
.fl {{position: absolute; left: 20px; top: -17px; color: #fff; font-weight: bold; font-size: 17px;
     border-radius: 16px; padding: 4px 18px; white-space: nowrap;}}
.group .fl {{font-size: 24px; top: 18px; left: 20px; padding: 6px 20px;}}
.fs {{position: absolute; left: 24px; top: 66px; font-size: 16px; color: #52657a;}}
.card {{background: #fff; border-radius: 12px; border: 1.5px solid #d4e0eb; padding: 10px 14px;
       overflow: hidden;}}
.card.dim {{background: #eef1f4; color: #7d8a96;}}
.ct {{font-size: 20px; font-weight: bold;}}
.img {{font-family: M; font-size: 13px; color: #6b7f92; margin: 1px 0 4px;}}
.ln {{font-size: 15.5px;}}
.tags {{margin-top: 3px;}}
.ext {{background: #fff; border: 2px solid #b8c6d3; border-left: 8px solid #5b7083; border-radius: 14px;
      padding: 12px 20px; height: 100%; font-size: 16px;}}
.et {{font-size: 22px; font-weight: bold; margin-bottom: 4px;}}
.ecol {{display: inline-block; vertical-align: top; width: 48%; margin-right: 1%; font-size: 15.5px;}}
.muted {{color: #6b7f92; font-size: 15px;}}
.link {{background: #eaf2fd; border: 2px dashed #2f7ee6; border-radius: 16px; height: 100%; padding: 14px;}}
.lt {{font-size: 24px; font-weight: bold; color: #2f7ee6;}}
.nets {{margin-top: 330px; font-size: 13.5px; color: #3d5873;}}
.admin {{background: #17324d; color: #e7f0f8; border-radius: 16px; height: 100%; padding: 18px 26px;
        font-size: 17px;}}
.at {{font-size: 30px; font-weight: bold; color: #fff;}}
.flow {{background: #fff; border: 2px solid #17324d; border-radius: 14px; height: 100%;
       padding: 8px 16px; font-size: 14.5px; line-height: 1.25;}}
.st {{margin-top: 2px;}} .flow .num {{width: 22px; height: 22px; line-height: 22px; font-size: 13px;}}
.al {{background: #ffffffee; border: 1.5px solid; border-radius: 14px; padding: 3px 12px 3px 4px;
     font-size: 15px; font-weight: bold;}}
"""

doc = (f"<html><head><meta charset='utf-8'><style>{CSS}</style></head><body>"
       + "".join(boxes) + svg() + "</body></html>")
out = sys.argv[1]
HTML(string=doc).write_pdf(out)
if len(sys.argv) > 2:
    import pymupdf
    pymupdf.open(out)[0].get_pixmap(dpi=60).save(sys.argv[2])
print("saved", out)
