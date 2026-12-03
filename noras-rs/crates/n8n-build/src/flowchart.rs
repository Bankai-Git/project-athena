//! End-to-end flowchart of the N.O.R.A.S. alert flow (Thai), as a standalone SVG, with the
//! standard flowchart symbols (terminator, process, decision with exactly ใช่ / ไม่ใช่, data,
//! database, document, connector). Lines never cross (connectors A/B instead). Numbers are
//! printed the way Python prints int/float, so the SVG is identical to the earlier one.
use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, Div, Mul, Sub};

/// A number that remembers whether Python would hold it as int or float.
#[derive(Clone, Copy, Debug)]
pub struct N(f64, bool);

pub fn i(v: i64) -> N {
    N(v as f64, false)
}
pub fn f(v: f64) -> N {
    N(v, true)
}
impl Add for N {
    type Output = N;
    fn add(self, o: N) -> N {
        N(self.0 + o.0, self.1 || o.1)
    }
}
impl Sub for N {
    type Output = N;
    fn sub(self, o: N) -> N {
        N(self.0 - o.0, self.1 || o.1)
    }
}
impl Mul for N {
    type Output = N;
    fn mul(self, o: N) -> N {
        N(self.0 * o.0, self.1 || o.1)
    }
}
impl Div for N {
    type Output = N;
    fn div(self, o: N) -> N {
        N(self.0 / o.0, true)
    }
}
impl fmt::Display for N {
    fn fmt(&self, fm: &mut fmt::Formatter) -> fmt::Result {
        if !self.1 {
            write!(fm, "{}", self.0 as i64)
        } else if self.0.fract() == 0.0 && self.0.abs() < 1e16 {
            write!(fm, "{:.1}", self.0)
        } else {
            write!(fm, "{}", self.0)
        }
    }
}

const ROWH: i64 = 156;
const TOP: i64 = 310;

fn colx(c: i64) -> i64 {
    [190, 640, 1110, 1540][c as usize]
}

fn size(t: &str) -> (i64, i64) {
    match t {
        "T" => (320, 60),
        "P" => (360, 74),
        "D" => (360, 104),
        "IO" => (360, 70),
        "DB" => (360, 86),
        "DOC" => (360, 84),
        _ => (48, 48),
    }
}

/// col -1 = the B connector's own column (x 860)
const NODES: [(&str, &str, i64, i64, &str); 42] = [
    ("start", "T", 1, 0, "เริ่ม: อุปกรณ์หรือบริการเริ่มมีปัญหา"),
    ("poll", "P", 1, 1, "Zabbix ตรวจตามรอบ (SNMPv3 / agent / HTTP)"),
    ("d_trig", "D", 1, 2, "trigger ทำงาน?"),
    ("hook", "IO", 1, 3, "Zabbix ส่ง webhook (problem) ถึง Core"),
    ("d_tok", "D", 1, 4, "token ถูกต้อง?"),
    ("end401", "T", 2, 4, "จบ: ปฏิเสธ (HTTP 401)"),
    ("d_dup", "D", 1, 5, "เหตุการณ์นี้เคยรับแล้ว?"),
    ("enddup", "T", 2, 5, "จบ: ตอบว่าซ้ำ ไม่บันทึกใหม่"),
    ("store_ev", "DB", 1, 6, "บันทึก Event ลง noras-postgres"),
    ("d_need", "D", 1, 7, "ระดับ ≥ คำเตือน (Warning) หรือ ระบุไม่ได้ (Not classified)?"),
    ("endno", "T", 2, 7, "จบ: ไม่ต้องวิเคราะห์"),
    ("d_urg", "D", 1, 8, "ระบุไม่ได้ (Not classified, ระดับ 0)?"),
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
    ("typhoon", "P", 1, 17, "GPT ในเครื่องเลือกเครื่องมือ (≤6 ครั้ง) → Typhoon เขียนผลภาษาไทย"),
    ("d_ty", "D", 1, 18, "Typhoon สำเร็จ?"),
    ("local", "P", 2, 19, "Hermes วิเคราะห์เองในเครื่อง (รอได้ถึง 45 นาที)"),
    ("d_loc", "D", 2, 20, "วิเคราะห์สำเร็จ?"),
    ("connB_in", "C", -1, 21, "B"),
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
];

#[derive(Clone)]
struct Node {
    t: &'static str,
    x: N,
    y: N,
    w: N,
    h: N,
    text: &'static str,
}

fn nodes() -> (Vec<(&'static str, Node)>, BTreeMap<&'static str, Node>) {
    let mut list = Vec::new();
    for (id, t, col, row, text) in NODES {
        let x = if col == -1 { 860 } else { colx(col) };
        let (w, h) = size(t);
        list.push((id, Node { t, x: i(x), y: i(TOP + row * ROWH), w: i(w), h: i(h), text }));
    }
    let map = list.iter().cloned().collect();
    (list, map)
}

/// html.escape(s, quote=True)
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

fn wrap(text: &str, n: usize) -> Vec<String> {
    let (mut out, mut cur) = (Vec::new(), String::new());
    for w in text.split(' ') {
        let cand = format!("{cur} {w}").trim().to_string();
        if cand.chars().count() <= n {
            cur = cand;
        } else {
            if !cur.is_empty() {
                out.push(cur);
            }
            cur = w.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn shape(n: &Node) -> String {
    let (x, y, w, h, t) = (n.x, n.y, n.w, n.h, n.t);
    let two = i(2);
    let (l, r, tp, bt) = (x - w / two, x + w / two, y - h / two, y + h / two);
    let s = match t {
        "T" => format!("<rect class=\"s s-t\" x=\"{l}\" y=\"{tp}\" width=\"{w}\" height=\"{h}\" rx=\"{}\"/>", h / two),
        "P" => format!("<rect class=\"s s-p\" x=\"{l}\" y=\"{tp}\" width=\"{w}\" height=\"{h}\" rx=\"12\"/>"),
        "D" => format!("<polygon class=\"s s-d\" points=\"{x},{tp} {r},{y} {x},{bt} {l},{y}\"/>"),
        "IO" => {
            let k = i(24);
            format!("<polygon class=\"s s-io\" points=\"{},{tp} {r},{tp} {},{bt} {l},{bt}\"/>", l + k, r - k)
        }
        "DB" => {
            let e = i(12);
            format!("<path class=\"s s-db\" d=\"M{l},{} A{},{e} 0 0 1 {r},{} L{r},{} A{},{e} 0 0 1 {l},{} Z\"/><path class=\"s-db2\" d=\"M{l},{} A{},{e} 0 0 0 {r},{}\"/>",
                    tp + e, w / two, tp + e, bt - e, w / two, bt - e, tp + e, w / two, tp + e)
        }
        "DOC" => {
            let wv = i(12);
            format!("<path class=\"s s-doc\" d=\"M{l},{tp} L{r},{tp} L{r},{} C{},{} {},{} {l},{} Z\"/>",
                    bt - wv, x + w / i(4), bt - f(2.4) * wv, x - w / i(4), bt + f(1.2) * wv, bt - wv)
        }
        _ => format!("<circle class=\"s s-c\" cx=\"{x}\" cy=\"{y}\" r=\"{}\"/>", w / two),
    };
    let txt = if t == "C" {
        format!("<text class=\"tc\" x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{}</text>", y + i(7), escape(n.text))
    } else {
        let width = if t == "D" { 22 } else { 30 };
        let lines = wrap(n.text, width);
        let dy = -((lines.len() as i64 - 1) * 10) + if t == "DOC" { -6 } else { 0 };
        lines.iter().enumerate().map(|(k, li)| format!("<text class=\"tx{}\" x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            if t == "D" { " td" } else { "" }, y + i(6 + dy + k as i64 * 20), escape(li))).collect()
    };
    format!("<g class=\"n n-{}\">{s}{txt}</g>", t.to_lowercase())
}

type Pt = (N, N);

fn edge(pts: &[Pt], label: Option<&str>) -> String {
    let d = format!("M{}", pts.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" L"));
    let mut lab = String::new();
    if let Some(label) = label {
        let ((x1, y1), (x2, _)) = (pts[0], pts[1]);
        if x1.0 == x2.0 {
            lab = format!("<text class=\"yl\" x=\"{}\" y=\"{}\">{label}</text>", x1 + i(10), y1 + i(22));
        } else {
            let sx = if x2.0 > x1.0 { 1 } else { -1 };
            lab = format!("<text class=\"yl\" x=\"{}\" y=\"{}\" text-anchor=\"{}\">{label}</text>", x1 + i(sx * 12), y1 - i(9), if sx > 0 { "start" } else { "end" });
        }
    }
    format!("<g class=\"f\"><path d=\"{d}\" marker-end=\"url(#fa)\"/>{lab}</g>")
}

fn legend() -> String {
    let items = [("T", "จุดเริ่ม / จุดจบ (Terminator)"), ("P", "ขั้นตอนการทำงาน (Process)"), ("D", "การตัดสินใจ: ใช่ / ไม่ใช่ (Decision)"),
                 ("IO", "รับ / ส่งข้อมูล (Data)"), ("DB", "บันทึกข้อมูล (Database)"), ("DOC", "ข้อความ / เอกสาร (Document)"), ("C", "จุดเชื่อมต่อ (Connector)")];
    let mut out = String::new();
    for (k, (t, name)) in items.iter().enumerate() {
        let (cx, cy) = (150 + (k as i64 % 4) * 430, 120 + (k as i64 / 4) * 86);
        let (w, h) = size(t);
        let (sw, sh) = if *t != "C" { (w.min(120), h.min(56)) } else { (36, 36) };
        let fake = Node { t, x: i(cx - 70), y: i(cy), w: i(sw), h: i(sh), text: if *t == "C" { "A" } else { "" } };
        out += &format!("{}<text class=\"lg\" x=\"{}\" y=\"{}\">{}</text>", shape(&fake), cx + 6, cy + 6, escape(name));
    }
    out += "<g class=\"f\"><path d=\"M1440,206 L1540,206\" marker-end=\"url(#fa)\"/></g><text class=\"lg\" x=\"1556\" y=\"212\">ทิศทางการไหล</text>";
    out
}

pub fn svg() -> String {
    let (list, m) = nodes();
    let two = i(2);
    let top = |n: &str| (m[n].x, m[n].y - m[n].h / two);
    let bot = |n: &str| (m[n].x, m[n].y + m[n].h / two);
    let lft = |n: &str| (m[n].x - m[n].w / two, m[n].y);
    let rgt = |n: &str| (m[n].x + m[n].w / two, m[n].y);
    let y = |n: &str| m[n].y;
    let bus = i(colx(2));
    let jy = y("d_loc");
    let loop_x = i(colx(0) + 120);
    let edges: Vec<(Vec<Pt>, Option<&str>)> = vec![
        (vec![bot("start"), top("poll")], None),
        (vec![bot("poll"), top("d_trig")], None),
        (vec![lft("d_trig"), (loop_x, y("d_trig")), (loop_x, y("poll")), lft("poll")], Some("ไม่ใช่")),
        (vec![bot("d_trig"), top("hook")], Some("ใช่")),
        (vec![bot("hook"), top("d_tok")], None),
        (vec![rgt("d_tok"), lft("end401")], Some("ไม่ใช่")),
        (vec![bot("d_tok"), top("d_dup")], Some("ใช่")),
        (vec![rgt("d_dup"), lft("enddup")], Some("ใช่")),
        (vec![bot("d_dup"), top("store_ev")], Some("ไม่ใช่")),
        (vec![bot("store_ev"), top("d_need")], None),
        (vec![rgt("d_need"), lft("endno")], Some("ไม่ใช่")),
        (vec![bot("d_need"), top("d_urg")], Some("ใช่")),
        (vec![rgt("d_urg"), lft("q_urg")], Some("ใช่")),
        (vec![bot("q_urg"), (i(colx(2)), y("worker")), rgt("worker")], None),
        (vec![bot("d_urg"), top("q_norm")], Some("ไม่ใช่")),
        (vec![bot("q_norm"), top("worker")], None),
        (vec![rgt("connA_in"), lft("worker")], None),
        (vec![bot("worker"), top("d_res")], None),
        (vec![rgt("d_res"), lft("skipped")], Some("ใช่")),
        (vec![bot("d_res"), top("d_ext")], Some("ไม่ใช่")),
        (vec![rgt("d_ext"), (bus, y("d_ext")), top("local")], Some("ไม่ใช่")),
        (vec![bot("d_ext"), top("tools")], Some("ใช่")),
        (vec![bot("tools"), top("d_tools")], None),
        (vec![rgt("d_tools"), (bus, y("d_tools"))], Some("ไม่ใช่")),
        (vec![bot("d_tools"), top("review")], Some("ใช่")),
        (vec![bot("review"), top("d_rev")], None),
        (vec![lft("d_rev"), rgt("connB_out")], Some("ไม่ใช่")),
        (vec![bot("d_rev"), top("typhoon")], Some("ใช่")),
        (vec![bot("typhoon"), top("d_ty")], None),
        (vec![rgt("d_ty"), (bus, y("d_ty"))], Some("ไม่ใช่")),
        (vec![bot("d_ty"), top("store_res")], Some("ใช่")),
        (vec![bot("local"), top("d_loc")], None),
        (vec![lft("d_loc"), (m["d_ty"].x, jy)], Some("ใช่")),
        (vec![bot("d_loc"), top("d_to")], Some("ไม่ใช่")),
        (vec![rgt("connB_in"), lft("d_to")], None),
        (vec![rgt("d_to"), lft("endto")], Some("ใช่")),
        (vec![bot("d_to"), top("d_try")], Some("ไม่ใช่")),
        (vec![rgt("d_try"), lft("endtry")], Some("ใช่")),
        (vec![bot("d_try"), top("wait")], Some("ไม่ใช่")),
        (vec![bot("wait"), top("connA_out")], None),
        (vec![bot("store_res"), top("ack")], None),
        (vec![bot("ack"), top("d_ack")], None),
        (vec![lft("d_ack"), rgt("ack_wait")], Some("ไม่ใช่")),
        (vec![top("ack_wait"), (m["ack_wait"].x, y("ack")), lft("ack")], None),
        (vec![bot("d_ack"), top("action")], Some("ใช่")),
        (vec![bot("action"), top("discord")], None),
        (vec![bot("discord"), top("end")], None),
    ];
    let joins: [Pt; 3] = [(bus, y("d_tools")), (bus, y("d_ty")), (m["d_ty"].x, jy)];
    let height = TOP + 26 * ROWH + 100;
    let width = 1780;
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"ผังขั้นตอนการทำงาน N.O.R.A.S.\">\
<defs><marker id=\"fa\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\"><path d=\"M0,0 L10,5 L0,10 z\" class=\"fa\"/></marker></defs>\
<text class=\"h1\" x=\"60\" y=\"56\">ผังขั้นตอนการทำงาน (Flowchart): จากปัญหาเกิด จนถึงแจ้งผู้ดูแล</text><rect class=\"lgb\" x=\"40\" y=\"80\" width=\"{}\" height=\"160\" rx=\"18\"/>", width - 80);
    out += &legend();
    for (pts, label) in &edges {
        out += &edge(pts, *label);
    }
    for (x, yy) in joins {
        out += &format!("<circle class=\"j\" cx=\"{x}\" cy=\"{yy}\" r=\"6\"/>");
    }
    for (_, n) in &list {
        out += &shape(n);
    }
    out + "</svg>"
}
