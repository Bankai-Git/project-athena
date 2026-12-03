# N.O.R.A.S. Core

Core คือส่วนกลางของระบบ N.O.R.A.S. รับเหตุการณ์จาก Zabbix และอุปกรณ์ เก็บลง PostgreSQL ส่งปัญหาให้ AI วิเคราะห์ ดูแลการเรียนรู้และการสอบของ Hermes และเป็นเจ้าของบอท Discord "N.O.R.A.S. AI"

ตั้งแต่ 2026-11-30 Core เป็นโปรแกรม Rust (crate `noras-core` ใน `noras-rs/crates/noras-core`) ที่แทน FastAPI เดิมทั้งหมด โค้ด Python เก่าเก็บไว้ดูอย่างเดียวที่ `work/python-archive/` ภาพรวมของทั้งระบบอยู่ใน [README หลัก](../README.md) ไฟล์นี้อธิบายเฉพาะ Core

Core ทำงานในกลุ่ม container `noras-server-ubuntu-2` (ดู `../server-ubuntu-2/`) และรันได้โดยไม่ต้องมี Hermes, Ollama หรือ AI ภายนอก ถ้าปิดสิ่งเหล่านี้ ส่วนรับเหตุการณ์และเก็บลงฐานข้อมูลยังทำงานปกติ

## คำสั่งของ binary

Image `noras/core:rust` มี binary เดียว `noras-core` เลือกงานด้วยคำสั่งย่อย

| คำสั่ง | หน้าที่ |
|---|---|
| `noras-core serve` (ค่าเริ่มต้น) | เปิด API ที่พอร์ต 8000 พร้อม worker วิเคราะห์ปัญหา, worker เรียนรู้และสอบ, รายงานรายวัน และการ sync ต่างๆ |
| `noras-core discord-bot` | บอท Discord ต่อ WebSocket ขาออกอย่างเดียว ไม่เปิดพอร์ต |
| `noras-core migrate` | รัน migration SQL ใน `crates/noras-core/migrations/` (20 ไฟล์ ตั้งแต่ `0001_initial_schema.sql` ถึง `0020_external_skills.sql`) และคงตาราง `alembic_version` ไว้เพื่อให้ตรงกับฐานข้อมูลเดิม |
| `noras-core health` | ตรวจสถานะ ใช้เป็น healthcheck ของ container |
| `noras-core diag <ชื่อ>` | เครื่องมือวินิจฉัย เช่น `diag gate-test` ที่ทดสอบการล็อกร่วมกันของ Core กับบอท |
| `noras-core analyze-dry <analysis_id>` | รันการวิเคราะห์ของเหตุการณ์ที่เก็บไว้ซ้ำ แล้วพิมพ์คำตอบและ trace โดยไม่บันทึกและไม่ส่งอะไรออกไป |

compose ของ Core สั่ง `noras-core migrate && exec noras-core serve` ทุกครั้งที่เริ่ม จึงไม่ต้องรัน migration เอง

## การติดตั้งและรัน

Core ไม่ถูกรันแยก ให้ยกพร้อมกับกลุ่ม `server-ubuntu-2` ตามหัวข้อติดตั้งใน [README หลัก](../README.md) สรุปสำหรับ Core

1. คัดลอก `noras-core/.env.example` เป็น `noras-core/.env` แล้วตั้งค่า อย่างน้อยต้องมี `ZABBIX_WEBHOOK_TOKEN` และ `ZABBIX_TIMEZONE` ถ้ายังไม่ตั้ง token ปลายทาง `/integrations/zabbix/events` จะตอบ 503
2. คัดลอก `noras-database/.env.example` เป็น `noras-database/.env` เพราะ compose ของ Core อ่าน `NORAS_DB_USER` และ `NORAS_DB_PASSWORD` จากที่นั่นเพื่อสร้าง `DATABASE_URL` ให้เอง
3. build binary แล้วยกกลุ่ม

```bash
bash noras-rs/build.sh
docker compose -f server-ubuntu-2/compose.yaml up -d --build
```

Core เข้าร่วม network `noras_database` (PostgreSQL), `noras_observability` (Zabbix webhook), `noras_link` (Hermes และ hermes-tools) และ `noras_ai` (เรียก gpt-oss บน Ollama ตรง) พอร์ต `127.0.0.1:8000` เปิดให้เฉพาะเครื่องนี้ และ `${HOME}/.config/noras-hermes-managed` ถูก mount เข้าไปให้ Core ปิดการ review เบื้องหลังของ Hermes ระหว่างเรียน

ถ้าจะพัฒนาโค้ด ไม่ต้องติดตั้ง Rust บน host

```bash
noras-rs/cargo.sh test
noras-rs/cargo.sh clippy
```

## Endpoint

เอกสารเชิงโต้ตอบแบบ `/docs` ของ FastAPI ไม่มีแล้ว ตารางนี้ตรงกับ `crates/noras-core/src/api/` ณ วันที่เขียน

| Method และ path | ยืนยันตัวตน | หน้าที่ |
|---|---|---|
| `GET /health` | ไม่ต้อง | ตรวจ Core และการเชื่อมต่อ PostgreSQL (200 ถ้าปกติ, 503 ถ้าฐานข้อมูลไม่พร้อม) |
| `POST /events` | ไม่ต้อง | รับเหตุการณ์ทั่วไป |
| `POST /integrations/zabbix/events` | `Bearer ZABBIX_WEBHOOK_TOKEN` | รับ webhook ของ Zabbix |
| `GET /integrations/hermes/analyses?limit=N` | ไม่ต้อง | รายการผลวิเคราะห์ล่าสุด (limit 1 ถึง 100, ค่าเริ่มต้น 20) |
| `POST /log-intelligence/selected` | ไม่ต้อง | รับ log ที่คัดมาแล้ว (log ดิบอยู่ใน Loki) และตรวจรูปแบบที่เกิดซ้ำ |
| `POST /incidents` และ `GET /incidents/{id}` | ไม่ต้อง | สร้างและอ่าน incident |
| `POST /incidents/{id}/transitions` | ไม่ต้อง | เปลี่ยนสถานะ incident |
| `POST /incidents/{id}/events` | ไม่ต้อง | ผูกเหตุการณ์กับ incident |
| `POST /incidents/{id}/evidence` และ `PATCH .../evidence/{evidence_id}` | ไม่ต้อง | เพิ่มหลักฐาน และอัปเดตความพร้อมใช้ของหลักฐาน |
| `POST /integrations/topology/link-events` | `Bearer TOPOLOGY_EVENT_TOKEN` | ข้อความ syslog ของสวิตช์ ถ้ามี link ขึ้น (`LINK-3-UPDOWN` หรือ `LINEPROTO-5-UPDOWN` ... up) จะปลุกตัวอัปเดต topology ให้ทำงานทันที (ตอบ 202) |
| `POST /integrations/syslog/alerts` | `Bearer TOPOLOGY_EVENT_TOKEN` | syslog ระดับ 0 ถึง 3 จาก Fluent Bit |
| `POST /integrations/syslog/config-changes` | `Bearer TOPOLOGY_EVENT_TOKEN` | ข้อความว่า config สวิตช์เปลี่ยน: จับคู่กับ host ใน Zabbix แล้วสั่ง Oxidized ให้สำรอง และส่งรายการเปลี่ยนแปลงเข้า item `noras.config.change` ของ Zabbix (ตอบ 202) |
| `POST /api/v1/downlink/lldp` | `Bearer DEVICE_EVENT_TOKEN` | ข้อมูล lldpd ของ eno49 จาก host |
| `POST /api/v1/devices/events` | `Bearer DEVICE_EVENT_TOKEN` | อุปกรณ์ใหม่จาก DHCP lease, ARP sweep และ profile |
| `POST /api/v1/devices/zabbix-action` | `Bearer DEVICE_ACTION_TOKEN` | เมนู Link และ Unlink ที่ผู้ดูแลกดใน Zabbix |
| `GET /cli/{host}` | ไม่ต้อง | redirect ไป Guacamole ของ host นั้น (เมนู "Open CLI" ใน Zabbix) Guacamole ถามรหัสผ่านเอง |
| `GET /skills`, `POST /skills/action` | ไม่ได้ตรวจ | หน้าจัดการ skill ของ Hermes (ขอลบหรืออัปเดต) |

ข้อสังเกต
- endpoint ที่ไม่ต้องยืนยันตัวตนปลอดภัยได้เพราะ bind ไว้ที่ `127.0.0.1` เท่านั้น ห้ามเปิดออกนอกเครื่องโดยไม่เพิ่มการยืนยันตัวตน
- ตัวแปร `TOPOLOGY_EVENT_TOKEN`, `NETBOX_URL` และ `NETBOX_TOKEN` ถูกอ่านในโค้ดแต่ไม่อยู่ใน `.env.example` ถ้าไม่ตั้ง ปลายทางที่ใช้จะตอบ 503 หรือข้ามการทำงานส่วนนั้น
- ตารางนี้อ่านจากโค้ด ไม่ได้ทดสอบเรียกทีละปลายทาง การยืนยันตัวตนของ `/skills` ผมไม่ได้ตรวจ

### `POST /events`

ตัวอย่างเนื้อหา

```json
{
  "source": "example",
  "source_event_id": "evt-001",
  "event_type": "example.test",
  "occurred_at": "2026-12-03T08:00:00+07:00",
  "payload": {"message": "hello"}
}
```

ฟิลด์ที่ต้องมี: `source`, `source_event_id`, `event_type`, `occurred_at` (ต้องมี timezone) และ `payload` (ต้องเป็น object)

| รหัส | ความหมาย |
|---|---|
| 201 | รับเหตุการณ์ใหม่ |
| 200 | เคยรับเหตุการณ์นี้แล้ว (source และ source_event_id เดียวกัน ข้อมูลตรงกัน) |
| 409 | source และ source_event_id นี้เคยใช้กับข้อมูลที่ต่างกัน |
| 422 | ข้อมูลไม่ผ่านการตรวจ |

การกันซ้ำใช้ unique constraint บน `(source, source_event_id)` ในฐานข้อมูล เหตุการณ์จึงคงอยู่เมื่อ Core restart

### `POST /integrations/zabbix/events`

รับจาก media type "N.O.R.A.S. Core" ของ Zabbix (`noras-monitoring/zabbix/media-types/noras-core-webhook.yaml`) ต้องส่ง `Authorization: Bearer <ZABBIX_WEBHOOK_TOKEN>` แต่ละครั้งที่ส่งกลายเป็นเหตุการณ์ source `zabbix` ชนิด `zabbix.problem`, `zabbix.recovery` หรือ `zabbix.problem_update` เวลาจาก `{EVENT.DATE}` และ `{EVENT.TIME}` ตีความตาม `ZABBIX_TIMEZONE`

| รหัส | ความหมาย |
|---|---|
| 201 หรือ 200 | บันทึกแล้ว หรือเคยบันทึกการส่งซ้ำนี้แล้ว |
| 401 | ไม่มี token หรือ token ผิด |
| 422 | ข้อมูลไม่ผ่านการตรวจ |
| 503 | ยังไม่ได้ตั้ง token หรือฐานข้อมูลไม่พร้อม |

ระดับความรุนแรงที่ Core ใช้ตัดสินใจคือตัวเลข `nseverity` ชื่อใน payload ใช้แสดงผลเท่านั้น

## Worker และการทำงานเบื้องหลัง

`noras-core serve` รัน worker หลายตัวในโปรเซสเดียว รายละเอียดการตัดสินใจและเกณฑ์อยู่ใน `Remember/README.md`

| งาน | สรุป |
|---|---|
| วิเคราะห์ปัญหา | ปัญหาระดับ Warning ขึ้นไปต้องค้างอย่างน้อย `ANALYSIS_SETTLE_SECONDS` (120 วินาที) จึงเริ่มวิเคราะห์ ระดับ 0 (ระบุไม่ได้) วิเคราะห์ทันที ถ้า host เปิดมาไม่ถึง `ANALYSIS_BOOT_GRACE_SECONDS` (900 วินาที) ให้รอก่อน ปัญหาที่ Zabbix ปิดแล้วถูกข้าม ผลเก็บใน `alert_analyses` และเขียนกลับ Zabbix ด้วย `event.acknowledge` |
| เลือกเครื่องมือด้วย gpt-oss | เรียก gpt-oss บน Ollama (`TOOL_AI_*`) วนไม่เกิน 6 ครั้ง ต้องตั้ง `TOOL_AI_REASONING=low` ถ้าสูงกว่านี้โมเดลใช้เวลาคิดจนไม่เรียกเครื่องมือเลย |
| เขียนคำตอบด้วย Typhoon | ส่งสรุปที่ปิดบังข้อมูลแล้วและผลเครื่องมือที่ตรวจแล้ว คำขอหนึ่งครั้งมีได้ไม่เกิน 50 messages ส่งได้ทีละคำขอ ผ่านตัวล็อกที่ใช้ร่วมกับบอท Discord ถ้าตั้ง `EXTERNAL_AI_ENABLED=false` ระบบวิเคราะห์ในเครื่องแทน |
| การเรียนรู้ | `HERMES_LEARNING_WINDOW` (ค่าเริ่มต้น 00:00 ถึง 05:00): เรียน สอบข้อเขียน สอบปฏิบัติ รับรอง skill รายงาน Discord |
| รายงานรายวัน | `DAILY_REPORT_AT` (05:30) เก็บใน `daily_reports` |
| sync | ดึง skill ของ Hermes, รายการอุปกรณ์สำหรับ Guacamole และอื่นๆ ทุก 5 นาที |
| บอท Discord | แยกเป็นอีก container (`discord-bot`) ใช้ image เดียวกัน |

## ตารางสำคัญในฐานข้อมูล

ชื่อด้านล่างมาจาก `CREATE TABLE` ใน `crates/noras-core/migrations/` (ฐานข้อมูล `noras`)

| กลุ่ม | ตาราง |
|---|---|
| เหตุการณ์และ incident | `events`, `incidents`, `incident_events`, `incident_evidence`, `audit_records`, `outbox_records` |
| การวิเคราะห์ | `alert_analyses`, `analysis_traces`, `hermes_runs` |
| แชทและรายงาน | `chat_threads`, `chat_messages`, `daily_reports` |
| การเรียนรู้ (schema `public`) | `learning_topics`, `learning_exams`, `learning_events`, `learning_records`, `learning_revisions`, `learning_outages`, `learning_pauses`, `learning_makeup_offers`, `learning_makeup_windows` |
| แคตตาล็อก skill (schema `learning`) | `learning.skills`, `learning.skill_events`, `learning.skill_proposals`, `learning.update_requests`, `learning.notes`, `learning.practical_exams`, `learning.cert_appeals`, `learning.external_skills` |
| อุปกรณ์ | `devices`, `device_events` |

## การทดสอบ

```bash
noras-rs/cargo.sh test
```

มีชุดทดสอบที่รันการวิเคราะห์จริงกับ mock ของ Typhoon, Ollama และ hermes-tools เพื่อตรวจจำนวน messages ในทุกสถานการณ์ (`message_plan_scenarios`) และชุดตรวจว่าบอท Discord กับ Core ผลัดกันถือล็อกถูกต้อง

## ข้อควรระวัง

- ก่อน restart Core ให้ดูว่าไม่มี session เรียนรู้หรือสอบอยู่ ไม่เช่นนั้น session นั้นเสีย
- `memory-guard` มีตัวแปรของตัวเองคือ `NORAS_LEARNING_HOURS` (ค่าเริ่มต้น `0-5`) ถ้าเปลี่ยน `HERMES_LEARNING_WINDOW` ควรตั้งสองค่านี้ให้ตรงกัน
- ไฟล์ `.env` ห้าม commit (`.gitignore` กันไว้แล้ว เหลือแต่ `.env.example`)
