# Project Athena (N.O.R.A.S.)

N.O.R.A.S. เป็นระบบเฝ้าดูเครือข่ายที่รันบนเครื่องเดียว ใช้ Zabbix ตรวจสวิตช์และอุปกรณ์ผ่าน SNMPv3 เมื่อเกิดปัญหา ระบบจะให้ AI วิเคราะห์สาเหตุเป็นภาษาไทย แล้วส่งผลไปที่ Discord ของผู้ดูแล AI ในระบบมีสองตัว ตัวแรกคือ Hermes Agent ที่รันบนเครื่องผ่าน Ollama (gpt-oss:20b) ตัวที่สองคือ Typhoon ซึ่งเป็น API ภายนอกที่เขียนคำตอบสุดท้าย ข้อมูลดิบไม่ออกจากเครื่อง ส่วนที่ออกไปถูกปิดบังรหัสผ่าน คีย์ IP และ MAC ก่อนเสมอ

repo นี้เก็บโค้ดทั้งหมดของโปรเจกต์ (Rust), Docker Compose ของทุก container, สคริปต์ติดตั้งฝั่ง host และเอกสารอ้างอิงใน `Remember/`

สถานะ: ใช้งานจริงบนเครื่องเดียวอยู่ที่ห้องปฏิบัติการ ยังไม่มี license และยังไม่ได้ออกแบบให้ติดตั้งซ้ำบนเครื่องอื่นแบบกดครั้งเดียว ดูหัวข้อ "ข้อจำกัดที่ควรรู้" ท้ายไฟล์

## สารบัญ

1. [ระบบทำอะไรได้](#ระบบทำอะไรได้)
2. [ภาพรวมสถาปัตยกรรม](#ภาพรวมสถาปัตยกรรม)
3. [ผังงานการแจ้งเตือนและวิเคราะห์](#ผังงานการแจ้งเตือนและวิเคราะห์)
4. [ผังงานการเรียนรู้ของ Hermes](#ผังงานการเรียนรู้ของ-hermes)
5. [ผังเครือข่ายของเครื่อง](#ผังเครือข่ายของเครื่อง)
6. [ระบบปฏิบัติการและฮาร์ดแวร์ที่รองรับ](#ระบบปฏิบัติการและฮาร์ดแวร์ที่รองรับ)
7. [สิ่งที่ต้องติดตั้งก่อน](#สิ่งที่ต้องติดตั้งก่อน)
8. [ขั้นตอนติดตั้ง](#ขั้นตอนติดตั้ง)
9. [ไฟล์ตั้งค่าและตัวแปรสภาพแวดล้อม](#ไฟล์ตั้งค่าและตัวแปรสภาพแวดล้อม)
10. [โครงสร้างโปรเจกต์](#โครงสร้างโปรเจกต์)
11. [โค้ด Rust](#โค้ด-rust)
12. [Container และพอร์ต](#container-และพอร์ต)
13. [ความปลอดภัย](#ความปลอดภัย)
14. [การใช้งานและดูแลระบบ](#การใช้งานและดูแลระบบ)
15. [เอกสารอื่นใน repo](#เอกสารอื่นใน-repo)
16. [ข้อจำกัดที่ควรรู้](#ข้อจำกัดที่ควรรู้)

## ระบบทำอะไรได้

ตรวจจับและแจ้งเตือน
- Zabbix 8.0 LTS ดึงข้อมูลสวิตช์ Cisco WS-C2960S-48TD-L (ชื่อ SW-2960S-01) ด้วย SNMPv3 และรับ syslog ผ่าน Fluent Bit ถ้าพบ syslog ระดับ 0 ถึง 3 จะสร้าง problem ทันที
- ตรวจ topology อัตโนมัติจาก CDP/LLDP และแสดงเป็นแผนที่ใน Zabbix
- ตรวจอุปกรณ์ที่เสียบเข้ามาใหม่ทันทีจาก DHCP lease และ ARP (เหมือนเสียบ USB) และมีเมนู "Detect operating system" ผ่าน nmap
- ตรวจอินเทอร์เน็ตจาก OS ของ host และสลับจาก eno52 (เครือข่ายมหาวิทยาลัย) ไปใช้ Wi-Fi สำรองเมื่อ eno52 ใช้ไม่ได้ รวมถึงโหมดที่ eno52 ติดหน้า login ของมหาวิทยาลัย
- ตรวจทุก data store (PostgreSQL, NetBox, Loki, Oxidized, Valkey) ผ่าน Zabbix agent2

วิเคราะห์ด้วย AI
- ปัญหาระดับ Warning ขึ้นไปจะถูกวิเคราะห์ ระดับ Not classified ("ระบุไม่ได้") ถือว่าด่วนและวิเคราะห์ทันที ระดับ Information ไม่วิเคราะห์
- gpt-oss ในเครื่องเลือกเครื่องมืออ่านข้อมูลอย่างเดียว (ไม่เกิน 6 ครั้งต่อปัญหา) จากนั้น Typhoon เขียนคำตอบภาษาไทย ถ้า Typhoon ใช้ไม่ได้ ระบบวิเคราะห์ในเครื่องแทน และตั้ง `EXTERNAL_AI_ENABLED=false` เพื่อใช้แบบออฟไลน์ทั้งหมดได้
- ผลวิเคราะห์ถูกเก็บในตาราง `alert_analyses` และเขียนกลับเป็นข้อความในปัญหาของ Zabbix
- ทุกการวิเคราะห์ที่สำเร็จเก็บ trace รูปแบบ OpenAI ที่ปิดบังข้อมูลแล้วไว้ในตาราง `analysis_traces` เผื่อใช้ fine-tune ภายหลัง (ตอนนี้ยังไม่ได้ฝึกโมเดลใด)

แจ้งผู้ดูแลทาง Discord
- บอท "N.O.R.A.S. AI" ส่งการแจ้งเตือนเป็นภาษาไทย มีปุ่ม "คุยกับ AI" ที่เปิด thread ใน `#noras-chat` ให้ถามต่อ
- คำสั่ง `/problems`, `/status`, `/clear` ใช้ได้เฉพาะใน `#noras-chat`
- รายงานสรุปรายวันส่งเวลา 05:30 ทุกวัน
- ระดับ Disaster และ Not classified ส่งซ้ำทุก 5 นาทีจนกว่าจะมีคนกดรับทราบใน Zabbix

Hermes เรียนรู้ด้วยตัวเอง
- ตั้งแต่ 00:00 ถึง 05:00 Hermes อ่านเอกสารเครือข่ายจากอินเทอร์เน็ตและจากปัญหาที่ผู้ดูแลยืนยันแล้ว จดบันทึก สอบข้อเขียน สอบปฏิบัติกับสวิตช์จริงผ่านเครื่องมือที่ควบคุมสิทธิ์ แล้วเขียน skill ด้านเครือข่าย
- Typhoon ออกข้อสอบและรับรอง skill ทีละตัว ผลการสอบส่งไปที่ Discord
- ถ้ามี alert เข้ามา การเรียนจะหยุดและกลับมาต่อใน session เดิม

จัดการอุปกรณ์
- Oxidized สำรอง config ของสวิตช์ทุกครั้งที่เปลี่ยน และกู้คืนย้อนหลังได้ด้วย `noras-setup oxidized-restore`
- Apache Guacamole เปิด CLI ของอุปกรณ์ผ่านเว็บ โดยไม่เก็บรหัสผ่านอุปกรณ์ ต้องกรอกทุกครั้ง
- NetBox เก็บ inventory ของอุปกรณ์
- n8n แสดงหน้า "โครงสร้างระบบ" (ผังระบบ, flowchart, ผังองค์กรและสิทธิ์) ที่ตรงกับระบบจริง (ใช้เพื่อตรวจสอบ Architecture ของระบบสำหรับ Admin เท่านั้น)
- Grafana และ Prometheus แสดง metric ของบริการ

## ภาพรวมสถาปัตยกรรม

ทุกอย่างอยู่บน Ubuntu เครื่องเดียว บน Docker Engine ของ Docker Desktop (VM บนเครื่องเดียวกัน, context `desktop-linux`) แบ่งเป็น 3 Compose project

| Compose project | โฟลเดอร์ | หน้าที่ |
|---|---|---|
| `noras-server-ubuntu-1` | `server-ubuntu-1/` | AI และการวิเคราะห์: Ollama, Hermes, hermes-tools, cache ของฐานข้อมูล, sandbox ของ Hermes |
| `noras-server-ubuntu-2` | `server-ubuntu-2/` | Core และข้อมูล: Core, Discord bot, Zabbix, PostgreSQL, NetBox, Loki, Oxidized, Grafana, Prometheus, Guacamole |
| `noras-n8n` | `n8n/` | n8n และตัวสร้างข้อมูลหน้าโครงสร้างระบบ |

ชื่อ "server-ubuntu-1/2" เป็นชื่อเดิมตอนที่ระบบรันบนสองเครื่อง ตอนนี้เป็นเพียงกลุ่ม container บนเครื่องเดียว

```mermaid
flowchart LR
  SW["สวิตช์ SW-2960S-01<br/>SNMPv3 / syslog / CDP"]
  subgraph HOST["Ubuntu host เครื่องเดียว"]
    direction LR
    subgraph U2["noras-server-ubuntu-2 (Core และข้อมูล)"]
      ZBX["Zabbix server + web"]
      CORE["Core (Rust)"]
      BOT["discord-bot"]
      PG[("PostgreSQL<br/>noras / zabbix / learning")]
      NB["NetBox"]
      LOKI["Loki + Fluent Bit"]
      OXI["Oxidized"]
      GRAF["Grafana + Prometheus"]
      GUAC["Guacamole"]
    end
    subgraph U1["noras-server-ubuntu-1 (AI)"]
      HERMES["Hermes Agent"]
      OLL["Ollama gpt-oss:20b"]
      TOOLS["hermes-tools<br/>(อ่านอย่างเดียว)"]
      CACHE[("hermes-cache<br/>PostgreSQL standby")]
      SBX["hermes-sandbox + gate"]
    end
    N8N["noras-n8n"]
    AGENT["Zabbix agent2 (host)<br/>lldpd, dnsmasq, noras-uplink"]
  end
  TY["Typhoon API (ภายนอก)"]
  DC["Discord"]
  SW --> ZBX
  SW --> LOKI
  ZBX -->|webhook| CORE
  CORE --> PG
  CORE --> HERMES
  HERMES --> OLL
  CORE --> TOOLS
  TOOLS --> CACHE
  PG -.->|WAL stream| CACHE
  CORE -->|ข้อมูลที่ปิดบังแล้ว| TY
  CORE --> ZBX
  ZBX --> DC
  BOT <--> DC
  CORE --- BOT
  AGENT --> ZBX
  OXI --> SW
```

Docker network ที่ใช้

| Network | เชื่อมอะไร |
|---|---|
| `noras_database` | PostgreSQL กับ Core, Zabbix, Grafana |
| `noras_observability` | Core, Zabbix, Grafana, Prometheus, Loki, NetBox, Oxidized |
| `noras_link` | Core กับ Hermes และ hermes-tools |
| `noras_ai` | Hermes กับ Ollama (และ Core เมื่อเรียก gpt-oss โดยตรง) |
| `noras_access` | Guacamole และ guacd |
| `noras_hermes_sandbox`, `noras_hermes_gate` | sandbox ของ Hermes และตัวคั่น |

Zabbix ไม่มีฐานข้อมูลของตัวเอง ใช้ schema `zabbix` ในฐานข้อมูล `noras` ร่วมกับ Core และมี view ที่คัดแล้วใน schema `noras_zabbix`

## ผังงานการแจ้งเตือนและวิเคราะห์

```mermaid
sequenceDiagram
  autonumber
  participant SW as สวิตช์
  participant Z as Zabbix
  participant C as Core
  participant T as hermes-tools
  participant G as gpt-oss (Ollama)
  participant H as Hermes
  participant TY as Typhoon
  participant D as Discord

  SW->>Z: SNMPv3 / syslog
  Z->>C: webhook (problem)
  Z->>D: แจ้งเตือนทันที (บอท N.O.R.A.S. AI)
  Note over C: รอ 120 วินาทีให้ปัญหานิ่ง<br/>ถ้า Zabbix ปิดปัญหาแล้วจะข้าม
  C->>T: collect_context
  T-->>C: ข้อมูลที่ปิดบังแล้ว
  loop ไม่เกิน 6 ครั้ง
    C->>G: สรุปที่ปิดบังแล้ว + เครื่องมืออ่านอย่างเดียว 8 ตัว
    G-->>C: เรียกเครื่องมือ หรือ ENOUGH
    C->>T: เรียกตามที่เลือก
    T-->>C: ผลที่ผ่าน allow-list และ redaction
  end
  C->>TY: สรุป + ผลที่ตรวจแล้ว (ไม่เกิน 50 messages)
  TY-->>C: คำวิเคราะห์ภาษาไทย
  C->>C: เก็บ alert_analyses และ analysis_traces
  C->>Z: event.acknowledge (ข้อความวิเคราะห์)
  Z->>D: อัปเดตข้อความแจ้งเตือน
  Note over H: Hermes Agent ใช้ในเส้นทางเดิม<br/>และเป็นตัวสำรองถ้า Typhoon ล้ม
```

กฎที่ใช้กับเส้นทางนี้
- ระดับความรุนแรงที่ Core ใช้ตัดสินใจคือตัวเลข `nseverity` ชื่อใน payload ใช้แสดงผลเท่านั้น
- คำขอไป Typhoon มีได้ไม่เกิน 50 messages ต่อครั้ง วางแผนขนาดก่อนส่ง ถ้าเกินจะไม่ส่ง และส่งได้ทีละคำขอ (semaphore ใน process และ `pg_advisory_lock` ใน PostgreSQL)
- ถ้ามี host เพิ่งเปิดเครื่องไม่ถึง 900 วินาที การวิเคราะห์จะรอก่อน
- การอัปเดตที่เกิดจากขั้นตอนนี้จะไม่ถูกส่งกลับไปที่ Hermes จึงไม่วนลูป
- Trigger ที่มี tag `noras_ai=skip` ไม่ถูกวิเคราะห์

ชื่อระดับความรุนแรง (ใช้เหมือนกันทั้ง Zabbix, Discord และรายงาน; ที่เดียวที่กำหนดคือ `noras-rs/crates/noras-common/src/severity.rs`)

| ระดับ | English | ไทย |
|---|---|---|
| 0 | Not classified | ระบุไม่ได้ (ด่วน) |
| 1 | Information | แจ้งเตือนข้อมูล (ไม่ใช่ปัญหา) |
| 2 | Warning | คำเตือน |
| 3 | Average | ปานกลาง |
| 4 | High | รุนแรง |
| 5 | Disaster | ภัยพิบัติ (ด่วน) |

## ผังงานการเรียนรู้ของ Hermes

```mermaid
flowchart TD
  A["เริ่ม session 00:00<br/>(หรือ make-up ที่ผู้ดูแลกด 'ใช่')"] --> B{"อินเทอร์เน็ตใช้ได้?<br/>(เช็คทั้ง Core และ Zabbix)"}
  B -- "ไม่ได้ทั้งคู่" --> P["หยุดรอ แล้วต่อใน session เดิม"]
  P --> B
  B -- "ได้" --> C["เลือกหัวข้อจากฐานข้อมูล<br/>(คำขอ admin, ปัญหาซ้ำ, รุ่นอุปกรณ์)"]
  C --> V["Typhoon ตรวจหัวข้อ และแบ่งเป็นหัวข้อย่อย 2–6 ข้อ"]
  V --> H1["Typhoon helper (delegate_task)<br/>ค้นและเปิดหน้าเว็บจากรายการที่เชื่อถือ"]
  H1 --> D["เรียน 3 ชม.<br/>จดบันทึก [note] จากแหล่งที่เชื่อถือ ≥2 เว็บ<br/>Typhoon checkpoint ทุก 20 นาที"]
  D --> E["สอบข้อเขียน 1 ชม.<br/>(ปิดตำรา, Typhoon ออกข้อสอบ)"]
  E --> F["สอบปฏิบัติ 1 ชม.<br/>บนสวิตช์จริงผ่านเครื่องมือที่คุมสิทธิ์"]
  F --> G["กู้ config จาก Oxidized<br/>แล้วตรวจว่าตรงกับก่อนสอบ"]
  G --> H["Typhoon รับรองแต่ละ skill<br/>(ใช้ได้จริง, ทันสมัย, เชื่อถือได้)"]
  H --> I{"ผ่านเกณฑ์?"}
  I -- "ผ่าน" --> J["Hermes เขียน skill (category network)"]
  I -- "ไม่ผ่าน" --> K["หัวข้อกลับเข้าคิว"]
  J --> L["รายงานผลที่ Discord"]
  K --> L
```

ข้อกำหนดสำคัญ ทั้งหมดบังคับด้วยโค้ดใน `memory-guard` ไม่ได้อาศัยให้ Hermes ทำตามเอง
- เรียนเฉพาะเรื่องเครือข่ายและตัวระบบ NORAS ห้ามข้อมูลทดสอบหรือข้อมูลชั่วคราว
- ทุกข้อเท็จจริงต้องมีแหล่งอิสระอย่างน้อย 2 แหล่ง และอย่างน้อย 1 แหล่งต้องเป็นระดับ A (เอกสารผู้ผลิตหรือมาตรฐาน, ข้อมูล Zabbix/NetBox ของเรา หรือการยืนยันของผู้ดูแล) ผลลัพธ์ของ AI ไม่นับเป็นแหล่ง
- ทุกลิงก์ที่อ้างต้องเปิดได้จริงตอนนั้น
- ในช่วงสอบ ห้ามใช้เว็บ และ session สอบข้อเขียนห้ามใช้เครื่องมือใดเลย
- Sub-agent ของ Hermes รันบน Typhoon และใช้ได้เฉพาะเครื่องมือเว็บสาธารณะ
- Alert มาก่อนการเรียนเสมอ: เมื่อมี Alert ที่ต้องวิเคราะห์ งานเรียนทุกชนิดหยุดชั่วคราว แล้วทำต่อใน session เดิม และได้เวลาคืน
- Typhoon เป็นทั้งผู้ช่วยค้น (helper) และผู้คุมการเรียน (checkpoint และตรวจโน้ตตามนโยบาย) ส่วน Gemini (free tier ข้อมูลถูกปิดบัง) เป็นผู้ตรวจสอบอิสระ และเป็นความเห็นที่สองของ guard ว่าหน้าเว็บตรงหัวข้อหรือไม่ (โหมด shadow)
- เครื่องมือ terminal และไฟล์ของ Hermes ทำงานใน `hermes-sandbox` ที่มองไม่เห็นข้อมูลของ Hermes และออกอินเทอร์เน็ตไม่ได้
- รายละเอียดเกณฑ์ผ่าน การอุทธรณ์ผลสอบ และประวัติการแก้ไข อยู่ใน `Remember/README.md`

## ผังเครือข่ายของเครื่อง

```mermaid
flowchart LR
  subgraph HOST["NORAS host"]
    E49["eno49<br/>192.168.100.1/24<br/>downlink: DHCP, NAT, NTP, syslog"]
    E52["eno52<br/>uplink เครือข่ายมหาวิทยาลัย"]
    WIFI["Wi-Fi สำรอง"]
    TS["tailscale<br/>(เฉพาะหน้าโครงสร้างระบบ)"]
  end
  E49 --- SW["SW-2960S-01"]
  SW --- DEV["อุปกรณ์ปลายทาง / AP"]
  E52 --- CAMPUS["เครือข่ายมหาวิทยาลัย"]
  WIFI -.->|"เมื่อ eno52 ไม่มีอินเทอร์เน็ต"| NET["อินเทอร์เน็ต"]
  CAMPUS --> NET
```

- `eno49` (192.168.100.0/24) คือเครือข่ายจัดการอุปกรณ์ host แจก DHCP ด้วย dnsmasq ของ NetworkManager ทำ NAT ให้อุปกรณ์ออกอินเทอร์เน็ต เป็นแหล่งเวลา (chrony) และรับ syslog ที่ 5514 พอร์ตเดียวที่เปิดนอก loopback นอกจากนี้คือ 8099 (hermes-tools เสิร์ฟไฟล์ config ให้สวิตช์ restore ตอนสอบปฏิบัติ)
- `eno52` ต่อเครือข่ายมหาวิทยาลัย (172.18.144.0/24) ห้ามแตะโดย Hermes (memory-guard บล็อก) และ Docker ถูกตั้ง address pool เป็น 172.24.0.0/13 เพื่อไม่ชนกับเครือข่ายนี้
- Tailscale ใช้เปิดหน้าโครงสร้างระบบของ n8n ให้เฉพาะ tailnet (`tailscale serve`, ไม่มี Funnel)

## ระบบปฏิบัติการและฮาร์ดแวร์ที่รองรับ

| รายการ | สถานะ |
|---|---|
| Ubuntu 26.04 LTS, x86_64 | ใช้งานจริงและทดสอบ (kernel 7.0) |
| Ubuntu รุ่นอื่น, Debian | ไม่ได้ทดสอบ น่าจะรันได้ถ้ามี systemd, NetworkManager, lldpd, ufw และ Docker Desktop for Linux |
| Windows, macOS | ไม่รองรับ สคริปต์ฝั่ง host ใช้ systemd, NetworkManager, lldpd, ufw โดยตรง |
| CPU | ต้องมี AVX2 (x86-64-v3) เพราะ build ด้วย `target-cpu=x86-64-v3` ถ้าใช้ CPU เก่ากว่านี้ ให้ลบ `noras-rs/.cargo/config.toml` แล้ว build ใหม่ |
| ARM | ไม่รองรับ (binary เป็น `x86_64-unknown-linux-musl`) |
| GPU | ไม่ต้องมี Ollama รันบน CPU |

เครื่องที่ใช้อยู่: HP ProLiant DL360 Gen9, Intel Xeon E5-2630 v4 (40 threads), RAM 123 GB, ไม่มี GPU Docker Desktop VM ได้ RAM ประมาณ 94 GiB กับ 40 CPU เพื่อให้ gpt-oss:20b เก็บ prompt cache ได้ ใช้เวลาตอบประมาณ 70 วินาทีต่อคำขอบน CPU (ครั้งแรกประมาณ 4 นาที)

ขนาดขั้นต่ำที่ลองแล้วไม่มี ผู้ติดตั้งต้องดูเอง RAM ของโมเดลอย่างเดียวประมาณ 14 GB ที่ context 32k และตั้ง context ไว้ 65536 (Hermes ปฏิเสธโมเดลที่ context ต่ำกว่า 64,000 โทเคน)

อุปกรณ์เครือข่ายที่ระบบเขียนมาเพื่อใช้ด้วย: Cisco Catalyst 2960S (IOS 12.2(55)SE7) ส่วน Wi-Fi AP, ISR และสวิตช์รุ่นอื่นอยู่ในรายการเรียนรู้ แต่ยังไม่มีการทดสอบเต็มรูปแบบ

## สิ่งที่ต้องติดตั้งก่อน

บน host (Ubuntu)

| ซอฟต์แวร์ | ใช้ทำอะไร |
|---|---|
| Docker Desktop for Linux | engine ของทุก container ตั้ง auto start, Resource Saver ปิด, share `/home` และ `/usr/share/ollama` |
| Docker Compose v2 | มากับ Docker Desktop (ใช้ `include:` ใน compose) |
| Zabbix agent2 (บน host) | ตรวจ OS, อินเทอร์เน็ต, uplink และรับคำสั่งที่อนุญาต ติดตั้งด้วย `server-ubuntu-2/host-agent/install-zabbix-agent2.sh` |
| lldpd | ให้ NORAS รู้ว่าเสียบเข้าพอร์ตไหนของสวิตช์ (CDP + LLDP เฉพาะ eno49) |
| NetworkManager + dnsmasq (shared) | แจก DHCP/NAT บน eno49 |
| chrony | เป็นแหล่งเวลาของเครือข่ายจัดการ |
| nmap | เมนู Detect operating system |
| ufw | ไฟร์วอลล์ host |
| Tailscale | ไม่บังคับ ใช้เปิดหน้าโครงสร้างระบบ |
| Git | clone repo และ netbox-docker |

ไม่ต้องติดตั้ง Rust บน host การ build ทำใน Docker (`noras-rs/cargo.sh` สร้าง image `noras-rs-builder:1.91` จาก `rust:1.91-slim-bookworm` ให้เอง)

บริการภายนอกที่ต้องมี
- Discord bot และ channel สองห้อง: `#noras-notification` (แจ้งเตือน) กับ `#noras-chat` (คุยกับ AI)
- API key ของ Typhoon (หรือ API ที่เข้ากับ OpenAI) ถ้าจะใช้เส้นทางเต็ม ถ้าไม่มี ตั้ง `EXTERNAL_AI_ENABLED=false`
- สวิตช์ที่เปิด SNMPv3 และบัญชีแยกสำหรับการสอบปฏิบัติ (`noras-exam`) ถ้าจะใช้ระบบเรียนรู้

ภาพ container ที่ดึงจากภายนอก: `ollama/ollama`, `nousresearch/hermes-agent` (pin ด้วย digest ใน `server-ubuntu-1/hermes/Dockerfile`), `postgres` 17 และ 18, `zabbix/*` 8.0, `grafana`, `prometheus`, `grafana/loki`, `fluent/fluent-bit`, `oxidized/oxidized`, `guacamole/*`, `netboxcommunity/netbox`, `valkey/valkey`, `adminer`, `n8nio/n8n` เวอร์ชันที่ตรึงไว้อยู่ในไฟล์ compose ของแต่ละกลุ่ม

## ขั้นตอนติดตั้ง

ลำดับที่เขียนไว้ที่นี่มาจากไฟล์ compose และสคริปต์ใน repo ผมยังไม่ได้ลองติดตั้งตามขั้นตอนนี้บนเครื่องใหม่ตั้งแต่ต้น ระบบจริงเติบโตทีละส่วนและมีขั้นตอนที่ทำด้วยมือซึ่งไม่ได้อยู่ในสคริปต์ จึงถือว่านี่คือคู่มือที่ต้องตรวจตามไปด้วย ไม่ใช่สคริปต์ติดตั้งอัตโนมัติ

คำสั่งทั้งหมดรันจากโฟลเดอร์ที่ clone มา (โฟลเดอร์ที่มี `server-ubuntu-1/` อยู่ข้างใน)

### 1. เตรียม Docker

```bash
docker context use desktop-linux
```

ตั้ง address pool ใน `~/.docker/daemon.json` ให้ไม่ชนกับเครือข่ายจริง (ของเดิมใช้ `172.24.0.0/13`) แล้วสร้าง network ที่ใช้ร่วมกัน

```bash
docker network create noras_observability
docker network create noras_database
docker network create noras_link
```

### 2. เตรียม NetBox

`noras-database/compose.yaml` include `noras-database/netbox-docker/docker-compose.yml` ซึ่งเป็น checkout ของ upstream ที่แก้ไว้ จึงไม่ได้อยู่ใน repo นี้ ให้ clone แล้วใส่ patch

```bash
git clone https://github.com/netbox-community/netbox-docker.git noras-database/netbox-docker
git -C noras-database/netbox-docker checkout 7689fec
git -C noras-database/netbox-docker apply ../netbox-docker.patch
mkdir -p noras-database/netbox-docker/noras-overrides
cp noras-database/netbox-docker-overrides/django-en-formats.py noras-database/netbox-docker/noras-overrides/
```

patch ทำสามอย่าง คือเปลี่ยนชื่อบริการฐานข้อมูลเป็น `netbox-db`, เพิ่ม `restart: unless-stopped` กับ network `noras_observability` และ mount ไฟล์ที่ทำให้ NetBox แสดงเวลา 24 ชั่วโมง ถ้า image NetBox เปลี่ยนเวอร์ชัน Python ต้องแก้ path `python3.14` ใน `docker-compose.yml`

ไฟล์ `noras-database/netbox-docker/env/*.env` ใช้ค่าตั้งต้นของ upstream แล้วเปลี่ยนรหัสผ่าน (`DB_PASSWORD` ใน `netbox.env` ต้องเท่ากับ `POSTGRES_PASSWORD` ใน `postgres.env`)

### 3. สร้างไฟล์ `.env`

ไฟล์ `.env` ไม่อยู่ใน repo ให้คัดลอกจากตัวอย่างแล้วแทนค่า `replace-with-...` ทุกตัวด้วยค่าสุ่มของเครื่องนั้น

```bash
cp noras-database/.env.example noras-database/.env
cp noras-core/.env.example noras-core/.env
cp noras-core/noras-monitoring/.env.example noras-core/noras-monitoring/.env
cp noras-core/noras-monitoring/zabbix/.env.example noras-core/noras-monitoring/zabbix/.env
```

ยังต้องสร้าง `server-ubuntu-1/.env` เอง (ไม่มีไฟล์ตัวอย่าง) ค่าที่ต้องมีดูในหัวข้อ "ไฟล์ตั้งค่า" รหัสผ่านที่ใช้ซ้ำข้ามไฟล์ (`HERMES_TOOLS_TOKEN`, `HERMES_API_TOKEN`, รหัสผ่านของ role `hermes`) ต้องมีค่าเดียวกันทุกที่ที่ใช้

### 4. Build โค้ด Rust

```bash
bash noras-rs/build.sh
```

ได้ binary แบบ static ใน `noras-rs/dist/` (ไม่อยู่ใน git) รวม `noras-core`, `hermes-tools`, `memory-guard`, `n8n-inventory`, `n8n-build` และ `noras-setup` จากนั้น Dockerfile ใน `noras-rs/docker/` จะคัดลอกไปใส่ image ไฟล์ `server-ubuntu-1/hermes/hooks/memory-guard` เป็น binary ที่ commit ไว้แล้ว ถ้า build ใหม่ให้คัดลอกทับและอนุมัติ hook ใหม่ (ดูหัวข้อดูแลระบบ)

### 5. ยก SERVER UBUNTU 2 ก่อน (ฐานข้อมูลอยู่ที่นี่)

```bash
docker compose -f server-ubuntu-2/compose.yaml up -d --build
```

ครั้งแรก NetBox migrate ฐานข้อมูลหลายนาที compose อาจรายงาน `netbox is unhealthy` และ `netbox-worker` ไม่ขึ้น ให้รอจน `netbox` healthy แล้วสั่ง `up -d` ซ้ำ Oxidized จะวน restart จนกว่าจะมีไฟล์ `router.db` ใน `noras-database/oxidized/config/` (รายการอุปกรณ์ ไฟล์นี้ไม่อยู่ใน git)

หลัง Zabbix สร้างตารางเสร็จ ให้สร้าง view ที่คัดแล้ว

```bash
bash noras-database/zabbix-views/apply.sh
```

จากนั้นรัน SQL กำหนดสิทธิ์ของ role `hermes` (อ่านอย่างเดียว) จาก `noras-database/roles/hermes-least-privilege.sql` และ `hermes-least-privilege.netbox.sql` ต้องรันซ้ำทุกครั้งที่อัปเกรด Zabbix หรือ NetBox

### 6. ยก SERVER UBUNTU 1 (AI)

เตรียมข้อมูลของ Hermes

```bash
sh server-ubuntu-1/hermes/make-pg-service.sh
```

สคริปต์สร้าง `~/.hermes/noras/pg_service.conf` (สิทธิ์ 600) ตั้ง `~/.hermes/config.yaml` ให้ใช้โมเดลในเครื่อง

```yaml
model:
  provider: "custom"
  base_url: "http://ollama:11434/v1"
  default: "gpt-oss:20b"
  context_length: 65536
```

ถ้าเคยมี Ollama บน host ให้หยุดก่อนเพราะ container เข้ามาแทนที่ (ใช้พอร์ตและไฟล์โมเดลชุดเดียวกัน)

```bash
sudo systemctl disable --now ollama
docker compose -f server-ubuntu-1/compose.yaml up -d --build
docker compose -f server-ubuntu-1/compose.yaml exec ollama ollama pull gpt-oss:20b
```

Hermes ต้องอนุมัติ hook `memory-guard` ด้วย `HERMES_ACCEPT_HOOKS=1` ตอนเริ่ม และตรวจด้วย `hermes hooks doctor`

### 7. ยก n8n

```bash
docker compose -f n8n/compose.yaml up -d --build
```

หน้าโครงสร้างระบบสร้างและนำเข้าด้วย `n8n/workflows/import.sh` ถ้าจะเปิดให้ tailnet ดู ใช้ `sudo tailscale serve --bg --https=443 --set-path=/webhook/noras-structure http://127.0.0.1:5678/webhook/noras-structure`

### 8. ติดตั้งส่วนของ host

สคริปต์ติดตั้งอยู่ใน `host/` รันครั้งเดียวด้วย sudo ตามหน้าที่

```bash
sudo sh host/downlink/install.sh     # lldpd บน eno49 + ตัวเฝ้า downlink
sudo sh host/devices/install.sh      # DHCP/ARP รายงานอุปกรณ์ใหม่ให้ Core
sudo sh host/detect-os/install.sh    # nmap + sudoers + กฎของ agent2
sudo install -m 644 -o root -g root host/polkit/50-noras-wifi-scan.rules /etc/polkit-1/rules.d/
```

สองสคริปต์แรกอ่าน `DEVICE_EVENT_TOKEN` จาก `noras-core/.env` ดังนั้นต้องทำขั้นตอนที่ 3 ก่อน ไฟล์ polkit มีชื่อบัญชีผู้ใช้ฝังอยู่ ต้องแก้ให้ตรงกับบัญชีของเครื่อง

`noras-uplink` (สลับ eno52 กับ Wi-Fi) ไม่มีตัวติดตั้งใน repo ไฟล์ติดตั้งอยู่ที่ `/opt/noras/uplink/` บนเครื่องจริง ตัวติดตามใน Zabbix สร้างด้วย `noras-setup zabbix-uplink`

### 9. ตั้งค่า Zabbix ด้วย `noras-setup`

ค่าเริ่มต้นของ Zabbix ยังไม่รู้จักระบบนี้ `noras-setup` สร้าง template, item, trigger, action, แผนที่และสคริปต์ให้ ดูรายการคำสั่งทั้งหมด

```bash
noras-rs/dist/noras-setup
```

กลุ่มที่ใช้บ่อย: `zabbix-topology`, `zabbix-switch`, `zabbix-discord`, `zabbix-hermes`, `zabbix-datastores`, `zabbix-devices`, `zabbix-downlink`, `zabbix-internet`, `zabbix-uplink`, `zabbix-access`, `zabbix-skills` และ `sandbox-keys` ลำดับที่ใช้จริงและเหตุผลอยู่ใน `Remember/README.md` ผมยังไม่ได้รวมเป็นลำดับเดียวที่รันต่อกันได้

## ไฟล์ตั้งค่าและตัวแปรสภาพแวดล้อม

ชื่อตัวแปรที่มีในไฟล์ตัวอย่าง (ค่าจริงต้องตั้งเอง และห้าม commit)

`noras-core/.env`

| กลุ่ม | ตัวแปร |
|---|---|
| Zabbix | `ZABBIX_WEBHOOK_TOKEN`, `ZABBIX_TIMEZONE`, `ZABBIX_API_URL`, `ZABBIX_API_TOKEN` |
| Hermes | `HERMES_ENABLED`, `HERMES_BASE_URL`, `HERMES_API_TOKEN`, `HERMES_MIN_SEVERITY`, `HERMES_CONNECT_TIMEOUT_SECONDS`, `HERMES_READ_TIMEOUT_SECONDS`, `HERMES_TOOLS_URL`, `HERMES_TOOLS_TOKEN` |
| ช่วงรอวิเคราะห์ | `ANALYSIS_SETTLE_SECONDS` (120), `ANALYSIS_BOOT_GRACE_SECONDS` (900) |
| AI ภายนอก | `EXTERNAL_AI_ENABLED`, `EXTERNAL_AI_BASE_URL`, `EXTERNAL_AI_MODEL`, `EXTERNAL_AI_API_KEY`, `EXTERNAL_AI_TIMEOUT_SECONDS` |
| gpt-oss เลือกเครื่องมือ | `TOOL_AI_ENABLED`, `TOOL_AI_BASE_URL`, `TOOL_AI_MODEL`, `TOOL_AI_TIMEOUT_SECONDS`, `TOOL_AI_REASONING` (ต้องเป็น `low`) |
| การเรียนรู้ | `HERMES_LEARNING_ENABLED`, `HERMES_LEARNING_POLL_SECONDS`, `HERMES_LEARNING_WINDOW`, `HERMES_LEARNING_MAX_TOPICS_PER_NIGHT` |
| รายงานรายวัน | `DAILY_REPORT_ENABLED`, `DAILY_REPORT_AT` |
| Discord | `DISCORD_BOT_TOKEN`, `DISCORD_CHANNEL_ID` |
| อุปกรณ์ | `DEVICE_EVENT_TOKEN`, `DEVICE_ACTION_TOKEN`, `DEVICE_ZABBIX_TOKEN` |
| Gemini auditor (ตั้งแต่ 2026-12-04) | `NORAS_AUDITOR_SHADOW` (true), `NORAS_AUDITOR_MODELS_LIGHT`, `NORAS_AUDITOR_MODELS_HEAVY`, `NORAS_AUDITOR_CAPS` (guard=15,steer=6,plan=3,night_parts=6,night_total=150), `NORAS_AUDITOR_LIMITS`, `NORAS_AUDITOR_CHUNK_TOKENS` |
| Guard + Gemini (ตั้งแต่ 2026-12-05) | `NORAS_GUARD_GEMINI_SHADOW` (true) |

`noras-database/.env`: `POSTGRES_SUPERUSER_PASSWORD`, `NORAS_DB_USER`, `NORAS_DB_PASSWORD`, `DATABASE_URL`, `GRAFANA_DB_USER`, `GRAFANA_DB_PASSWORD`, `ZABBIX_DB_USER`, `ZABBIX_DB_PASSWORD`, `ZABBIX_MONITOR_DB_PASSWORD`, `HERMES_DB_PASSWORD`, `GUACAMOLE_DB_PASSWORD`, `NETBOX_ADMIN_USER`, `NETBOX_ADMIN_PASSWORD` รหัสผ่านที่อยู่ใน `DATABASE_URL` ควรใช้ตัวอักษรที่ปลอดภัยใน URL

`noras-core/noras-monitoring/.env`: `GF_SECURITY_ADMIN_PASSWORD`, `GF_POSTGRES_USER`, `GF_POSTGRES_PASSWORD`, `GF_ZABBIX_API_TOKEN`

`noras-core/noras-monitoring/zabbix/.env`: `ZABBIX_DB_PASSWORD`, `ZABBIX_TIMEZONE`, `ZABBIX_MONITOR_DB_PASSWORD`

`server-ubuntu-1/.env` (ไม่มีไฟล์ตัวอย่าง): `HERMES_DB_PASSWORD`, `HERMES_TOOLS_TOKEN`, `HERMES_TOOLS_ADMIN_TOKEN`, `REPLICATION_USER`, `REPLICATION_PASSWORD` และเลือกตั้ง `OLLAMA_MODELS_DIR`, `HERMES_DATA_DIR` ได้ ค่าตั้งต้นของสองตัวหลังคือ `/usr/share/ollama/.ollama/models` และ `${HOME}/.hermes` ทั้งหมดนี้คือตัวแปรที่ `server-ubuntu-1/compose.yaml` อ้างถึง

ไฟล์ที่อยู่นอก repo และต้องมีบนเครื่อง

| ที่อยู่ | เนื้อหา |
|---|---|
| `~/.hermes/` | ข้อมูลของ Hermes (config, `.env`, memory, skills, `noras/learning/`) |
| `~/.config/noras-secrets/` | บัญชีสอบ `noras-exam` (`exam-device.json`, สิทธิ์ 0600), กุญแจ sandbox, `gemini.env` (`GEMINI_API_KEY`) และ `guard-core.env` (`GUARD_CORE_TOKEN`) ตั้งไว้นอก Dropbox |
| `~/.hermes/noras/guard-core.token` | token เดียวกับ `GUARD_CORE_TOKEN` ให้ guard ใช้เรียก Core (สิทธิ์ 0600) |
| `~/.config/noras-hermes-managed/` | ค่าที่ระบบบังคับให้ Hermes (mount เป็น `/etc/hermes`) |
| `/etc/noras/device-token` | token ของ host ที่ส่งเหตุการณ์อุปกรณ์ให้ Core |
| `/var/lib/noras-uplink/` | สถานะของ noras-uplink |

## โครงสร้างโปรเจกต์

```text
.
├── AGENTS.md                  กฎการทำงานของโปรเจกต์ (ต้องอ่าน Remember/ ก่อนทำงาน)
├── Remember/                  แหล่งอ้างอิงหลักของโปรเจกต์
│   ├── README.md              ข้อกำหนด การตัดสินใจ และประวัติการเปลี่ยนแปลงทั้งหมด
│   ├── NORAS_System_Architecture_v2.pdf   แผนภาพสถาปัตยกรรม (as-built)
│   ├── defense-handbook-ocr/  สรุปและ OCR คู่มือระบบป้องกัน
│   └── งานวิจัยที่เกี่ยวข้อง/
├── docs/                      เอกสารสถาปัตยกรรม ความปลอดภัย และตัวอย่าง config ของ host
├── spec/                      SPEC ของการลดสิทธิ์ Hermes
├── tasks/                     แผนและรายการงาน
│   ├── plan.md, todo.md       ลดสิทธิ์ฐานข้อมูลของ Hermes (เหลือตรวจหลังคืนเรียน)
│   ├── plan-hermes-sandbox.md, todo-hermes-sandbox.md   ย้ายเครื่องมือ Hermes ไป sandbox
│   └── plan-rag-qlora.md, todo-rag-qlora.md   RAG และ QLoRA (รออนุมัติ)
├── noras-rs/                  โค้ด Rust ทั้งหมด (Cargo workspace)
│   ├── crates/
│   │   ├── noras-core/        Core: API, worker, การเรียนรู้และสอบ, บอท Discord
│   │   │   ├── src/analysis/  pipeline/service (วิเคราะห์ Alert), learning, exam, practical,
│   │   │   │                  appeal, skills, sessions, supervisor (Typhoon คุมการเรียน),
│   │   │   │                  auditor + auditor_models (Gemini), guard_check, daily_report
│   │   │   └── migrations/    SQL 26 ไฟล์ (0001–0026)
│   │   ├── memory-guard/      hook ตรวจเครื่องมือของ Hermes: hook, sources, notes, tiers,
│   │   │                      delegation, evidence, gemini_check, auditor_rules, writes ฯลฯ
│   │   ├── hermes-tools/      เครื่องมืออ่านข้อมูลและตัวเปิดสอบปฏิบัติ
│   │   ├── noras-setup/       ตั้งค่า Zabbix, Oxidized, Guacamole, กุญแจ sandbox
│   │   ├── noras-common/      ตัวช่วยร่วม
│   │   └── n8n-inventory/, n8n-build/
│   ├── docker/                Dockerfile ของ image ที่เราสร้างเอง
│   ├── build.sh, cargo.sh     build ใน Docker (output เก็บใน volume)
│   └── PORTING.md             บันทึกการย้ายจาก Python
├── server-ubuntu-1/           Compose: Ollama, Hermes, hermes-tools, cache, sandbox
│   ├── hermes/                Dockerfile, hooks (memory-guard), make-pg-service.sh
│   │   └── skills/            noras-learning-policy, noras-data (mount เข้า Hermes แบบอ่านอย่างเดียว)
│   └── hermes-cache/          entrypoint ของ PostgreSQL standby
├── server-ubuntu-2/           Compose: include ทุก sub-stack ด้านล่าง
│   └── host-agent/            ตัวติดตั้ง Zabbix agent2 บน host
├── noras-database/            PostgreSQL, NetBox, Loki, Fluent Bit, Oxidized
│   ├── init/                  SQL และสคริปต์สร้าง role ตอนสร้างฐานข้อมูลครั้งแรก
│   ├── roles/                 SQL สิทธิ์ของ role hermes (และ rollback)
│   ├── zabbix-views/          view ที่คัดแล้วใน schema noras_zabbix
│   ├── noras-logs/            ตั้งค่า Loki และ Fluent Bit
│   ├── oxidized/              ตั้งค่า Oxidized
│   ├── netbox-docker.patch    patch ของ NORAS บน netbox-docker (upstream ไม่อยู่ใน repo)
│   └── netbox-docker-overrides/  ไฟล์ format เวลา 24 ชั่วโมง
├── noras-core/                Compose ของ Core + Prometheus + Grafana
│   └── noras-monitoring/      ตั้งค่า Grafana, Prometheus และ Zabbix
├── noras-access/              Guacamole (CLI ผ่านเว็บ) และ SQL เริ่มต้น
├── noras-monitoring/          Grafana, Prometheus และตัวจำลอง topology
├── n8n/                       Compose, ตัวสำรวจ inventory และ workflow หน้าโครงสร้างระบบ
├── host/                      ตัวติดตั้งและไฟล์ของ host (downlink, devices, detect-os, polkit, console)
└── work/                      สคริปต์ครั้งเดียว ไฟล์สำรองก่อนเปลี่ยนแปลง และบันทึกรอบเรียน
                               (เช่น vlan-run-20261205/ รายงานภาษาไทยของรอบ VLAN)
```

รายละเอียดของส่วนที่ทำงานเป็นหน่วยของตัวเองอยู่ใน `noras-core/README.md` (Core, endpoint, worker) และ `noras-database/README.md` (PostgreSQL, role, NetBox, log, Oxidized) ทั้งสองไฟล์ปรับให้ตรงกับระบบ Rust แล้วเมื่อ 2026-12-03

## โค้ด Rust

ตั้งแต่ 2026-11-30 โค้ด NORAS ทั้งหมดเป็น Rust ใน `noras-rs/` (ประมาณ 25,300 บรรทัด) ซอฟต์แวร์ของคนอื่น (Hermes, NetBox, Zabbix, Oxidized, n8n, Guacamole) ไม่ได้แก้ซอร์ส

| Crate | ผลลัพธ์ | หน้าที่ |
|---|---|---|
| `noras-core` | `noras-core serve`, `discord-bot`, `migrate`, `health`, `diag` | API รับ webhook, worker วิเคราะห์ปัญหา, การเรียนรู้และสอบของ Hermes, บอท Discord, Typhoon คุมการเรียน, Gemini auditor, migration 26 ไฟล์ใน `migrations/` |
| `noras-common` | library | ระดับความรุนแรง, ตัวช่วยร่วม |
| `noras-setup` | `noras-setup <command>` | ตั้งค่า Zabbix, Oxidized, Guacamole, บัญชีสอบ และกุญแจ sandbox |
| `hermes-tools` | image `noras/hermes-tools:rust` | เครื่องมืออ่านข้อมูลแบบตายตัวสำหรับ Core (ไม่รับ SQL หรือ shell) และตัวเปิดการสอบปฏิบัติ |
| `memory-guard` | hook `/opt/noras-hooks/memory-guard` | ตรวจทุกการเรียกเครื่องมือของ Hermes ล้มแบบปิด (fail closed, timeout 45 วินาที) และถาม Gemini ผ่าน Core เมื่อการนับคำบอกว่าไม่ตรงหัวข้อ |
| `n8n-inventory` | image `noras/n8n-inventory:rust` | สำรวจ inventory ให้ n8n |
| `n8n-build` | binary | สร้าง workflow และ flowchart หน้าโครงสร้างระบบจาก `structure-data.json` |

คำสั่งพัฒนา

```bash
noras-rs/cargo.sh test
noras-rs/cargo.sh clippy
noras-rs/build.sh
```

Release build ใช้ fat LTO, `codegen-units = 1` และ mimalloc ในเซิร์ฟเวอร์ (malloc ของ musl ช้าเมื่อใช้กับ tokio)

## Container และพอร์ต

พอร์ตทุกตัว bind กับ `127.0.0.1` ยกเว้นสองตัวบน `192.168.100.1` (ฝั่ง eno49)

| Container | พอร์ตบน host | หมายเหตุ |
|---|---|---|
| `noras-server-ubuntu-2-core-1` | 127.0.0.1:8000 | API ของ Core (มี `/docs`) |
| `noras-server-ubuntu-2-zabbix-web-1` | 127.0.0.1:8080 | หน้าเว็บ Zabbix |
| `noras-server-ubuntu-2-grafana-1` | 127.0.0.1:3000 | Grafana |
| `noras-server-ubuntu-2-prometheus-1` | 127.0.0.1:9090 | Prometheus |
| `noras-server-ubuntu-2-netbox-1` | 127.0.0.1:8008 | NetBox |
| `noras-server-ubuntu-2-oxidized-1` | 127.0.0.1:8888 | Oxidized |
| `noras-server-ubuntu-2-adminer-1` | 127.0.0.1:8081 | Adminer (หน้าเว็บของ PostgreSQL) |
| `noras-postgres` | 127.0.0.1:54329 | PostgreSQL (ข้อมูลใน volume `noras_postgres_data`) |
| `noras-loki` | 127.0.0.1:3100 | Loki |
| `noras-fluent-bit` | 127.0.0.1:1514, 5514 | รับ log ภายในเครื่อง |
| `noras-fluent-bit-mgmt` | 192.168.100.1:5514 | รับ syslog จากสวิตช์ |
| `noras-guacamole` | 127.0.0.1:8095 | CLI ผ่านเว็บ |
| `hermes` | 127.0.0.1:8642, 9119 | API ของ Hermes (ต้องใช้ `API_SERVER_KEY`) และ dashboard |
| `noras-server-ubuntu-1-ollama-1` | 127.0.0.1:11434 | Ollama |
| `noras-server-ubuntu-1-hermes-tools-1` | 192.168.100.1:8099 | เสิร์ฟไฟล์ config ให้สวิตช์ restore ตอนสอบปฏิบัติ (ufw ต้องเปิดเฉพาะ 192.168.100.0/24) |
| `n8n` | 127.0.0.1:5678 | n8n |

container ที่ไม่เปิดพอร์ตออกมา: `discord-bot`, `zabbix-server`, `zabbix-agent2`, `netbox-worker`, `netbox-db`, `redis`, `redis-cache`, `guacd`, `hermes-cache-noras`, `hermes-cache-netbox`, `hermes-sandbox`, `hermes-sandbox-gate`, `n8n-inventory`

## ความปลอดภัย

- ข้อมูลดิบไม่ออกนอกเครื่อง สิ่งที่ส่งไป Typhoon ผ่าน HTTPS ถูกกรองด้วย allow-list ของฟิลด์ และปิดบังรหัสผ่าน คีย์ SNMP IP, MAC และ serial ส่วนที่ส่งไป Gemini (free tier) ถูกปิดบังทั้งหมดก่อนส่ง และไม่มีชื่อ host
- Sub-agent ของ Hermes รันบน Typhoon guard อนุญาตเฉพาะเครื่องมือเว็บและการอ่านแคชหน้าเว็บ (Hermes v0.23 ไม่มีตัวจำกัด toolsets ของตัวเอง guard จึงเป็นด่านเดียว)
- Hermes ไม่มีสิทธิ์เขียนฐานข้อมูล role `hermes` เป็น NOSUPERUSER อ่านเฉพาะข้อมูลปฏิบัติการ ไม่มีตารางลับ (macros, tokens, sessions) และอ่านจาก cache แบบ hot standby การทำ replication ใช้ role แยก `hermes_replicator` ที่มีสิทธิ์ REPLICATION อย่างเดียว ข้อกำหนดอยู่ใน `spec/SPEC-hermes-least-privilege.md`
- `memory-guard` ตรวจทุกการเรียกเครื่องมือของ Hermes: บล็อกการเขียน memory ที่ไม่ตรงกฎ, บล็อกการเข้าถึงไฟล์ลับ, ห้ามแตะ eno52 และ `noras-uplink`, ห้ามส่ง IP/MAC/ความลับออกไปในคำขอเว็บ และจำกัด sub-agent ให้ใช้เว็บสาธารณะได้อย่างเดียว
- Hermes แยกออกจากเครือข่ายอุปกรณ์ ใช้ sandbox ผ่านตัวคั่น (`hermes-sandbox-gate`) ข้อมูลรายละเอียดอยู่ใน `Remember/README.md`
- Hermes ไม่ส่งข้อความหาผู้ดูแลโดยตรง ต้องผ่าน Core และ Zabbix
- Hermes อ่าน config อุปกรณ์จาก Oxidized เท่านั้น
- Guacamole ไม่เก็บรหัสผ่านอุปกรณ์
- รายการสิ่งที่ยังค้างจากคู่มือระบบป้องกันอยู่ใน `Remember/defense-handbook-ocr/defense-handbook.md` ตัวอย่างที่ยังไม่แก้: รหัสผ่าน Oxidized ใช้ซ้ำกับ SNMPv3 passphrase ทั้งสองตัว และ `zbx_monitor` ยังเป็น SUPERUSER รายงานตรวจสอบอยู่ใน `docs/security/security-audit-2026-11-25.md`

## การใช้งานและดูแลระบบ

- ยก/หยุดกลุ่ม: `docker compose -f <กลุ่ม>/compose.yaml up -d` และ `down` (volume ไม่หาย) ยก `server-ubuntu-2` ก่อน `server-ubuntu-1` เสมอ เพราะ cache ต้อง clone จากฐานข้อมูลหลัก
- ก่อน restart `core`, `hermes` หรือ `ollama` ให้ดูว่าไม่มี session เรียนรู้หรือสอบอยู่ เพราะการ restart กลางคันทำให้ session เสีย
- หลัง build `memory-guard` ใหม่ ให้ revoke และอนุมัติ hook ใหม่ (`hermes hooks revoke /opt/noras-hooks/memory-guard` แล้ว restart Hermes ที่มี `HERMES_ACCEPT_HOOKS=1`)
- หลังอัปเกรด Zabbix หรือ NetBox ให้รัน SQL ของ role `hermes` ซ้ำ และ `apply.sh` ของ zabbix-views
- เวลาในระบบใช้ 24 ชั่วโมงทุกที่ (Zabbix, Grafana, n8n, NetBox, ข้อความ Discord)
- ผู้ดูแลกู้ config สวิตช์ด้วย `noras-setup oxidized-restore list|diff <ver>|serve <ver>` และใช้ `configure terminal revert timer <นาที>` ทุกครั้งที่แก้ config ด้วยมือ
- ถ้ากำลังเปลี่ยนชื่อบัญชีผู้ใช้หรือ hostname ของเครื่อง มีสคริปต์และผลกระทบที่ตรวจไว้แล้วใน `work/rename-athena-20261203/`

## เอกสารอื่นใน repo

| ไฟล์ | เนื้อหา |
|---|---|
| `Remember/README.md` | เอกสารหลักและบันทึกการตัดสินใจทั้งหมด (ยาวมาก ใช้ค้นด้วย grep) |
| `Remember/NORAS_System_Architecture_v2.pdf` | แผนภาพสถาปัตยกรรมที่วาดจากระบบจริง |
| `Remember/defense-handbook-ocr/defense-handbook.md` | สรุปคู่มือระบบป้องกัน และรายการเทียบกับ NORAS |
| `docs/architecture/phase6-monitoring-integration.md` | การรวม Zabbix เข้ากับระบบ |
| `docs/architecture/phase7-hermes-tailnet-connection.md` | การเชื่อม Hermes (ส่วนที่เกี่ยวกับ Tailscale เลิกใช้แล้ว) |
| `docs/security/security-audit-2026-11-25.md` | รายงานตรวจความปลอดภัย |
| `docs/host/` | ตัวอย่าง config ของ chrony และ NetworkManager dnsmasq |
| `spec/SPEC-hermes-least-privilege.md` | ข้อกำหนดการลดสิทธิ์ Hermes |
| `tasks/` | แผนงานและรายการงาน |
| `noras-rs/PORTING.md` | บันทึกการเทียบ Python กับ Rust |
| `server-ubuntu-1/README.md`, `server-ubuntu-2/README.md` | รายละเอียดของแต่ละกลุ่ม container |

## ข้อจำกัดที่ควรรู้

- ไม่มีไฟล์ license ผู้ที่จะนำไปใช้ต่อควรถามเจ้าของ repo ก่อน
- repo นี้ไม่รวมข้อมูลลับและไฟล์ที่เกินขนาด ได้แก่ `.env` ทุกไฟล์, กุญแจ, ฐานข้อมูล, `noras-rs/dist/`, `.venv`, `.tools`, `work/hermes-sandbox-spike/`, log ที่เปลี่ยนตลอดเวลา และไฟล์ `Remember/คู่มือระบบป้องกัน.pdf` (136 MB เกินขีดจำกัดของ GitHub, ส่วน OCR และสรุปยังอยู่ครบ)
- `noras-database/netbox-docker/` ไม่อยู่ใน repo แต่มี patch ให้ ตามหัวข้อติดตั้งข้อ 2 patch ผมตรวจแล้วว่าใช้กับ upstream commit `7689fec` ได้โดยไม่ติด
- ระบบถูกออกแบบรอบเครื่องเดียว สวิตช์เดียว และเครือข่ายมหาวิทยาลัยหนึ่งแห่ง ค่าบางอย่าง (ชื่อ interface `eno49` และ `eno52`, subnet `192.168.100.0/24` และ `172.18.144.0/24`, ชื่อสวิตช์ `SW-2960S-01`) ฝังอยู่ในโค้ด สคริปต์ และ Zabbix template ถ้าจะใช้กับเครื่องอื่น ต้องแก้หลายจุด
- ส่วนที่ไม่ได้ตรวจในรอบเขียนเอกสารนี้: การทำงานของ `noras-uplink` และขั้นตอนสร้างบัญชี Discord bot ซึ่งบันทึกอยู่ใน `Remember/README.md` เท่านั้น
- ที่เขียนไว้ในไฟล์นี้ตรงกับสถานะของโค้ดวันที่ 2026-12-05 ถ้าเอกสารกับ `Remember/README.md` ขัดกัน ให้ถือ `Remember/README.md` เป็นหลัก
