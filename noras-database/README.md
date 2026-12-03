# N.O.R.A.S. Database

กลุ่มบริการข้อมูลของ N.O.R.A.S. ทุกตัวรันเป็น container แยกจาก Core และเป็นส่วนหนึ่งของ Compose project `noras-server-ubuntu-2` (`../server-ubuntu-2/compose.yaml` include ไฟล์ `compose.yaml` ของโฟลเดอร์นี้) ภาพรวมของทั้งระบบและขั้นตอนติดตั้งเต็มอยู่ใน [README หลัก](../README.md) ไฟล์นี้อธิบายเฉพาะส่วนข้อมูล

## มีอะไรบ้าง

| บริการ | Container | พอร์ตบน host | หน้าที่ |
|---|---|---|---|
| PostgreSQL 17 | `noras-postgres` | 127.0.0.1:54329 | ฐานข้อมูล `noras` ของ Core, Zabbix, Guacamole และแคตตาล็อก skill |
| Adminer | `adminer` | 127.0.0.1:8081 | หน้าเว็บดู PostgreSQL (รหัสผ่านพิมพ์เองตอน login ไม่อยู่ใน URL) |
| NetBox 4.7 | `netbox`, `netbox-worker`, `netbox-db`, `redis`, `redis-cache` | 127.0.0.1:8008 | inventory ของอุปกรณ์ (include จาก `netbox-docker/`) |
| Loki 3.7 | `noras-loki` | 127.0.0.1:3100 | เก็บ log ดิบ |
| Fluent Bit 5.2 | `noras-fluent-bit`, `noras-fluent-bit-mgmt` | ดูหัวข้อ log | รับ syslog จากสวิตช์และส่งต่อไป Loki และ Core |
| Oxidized | `oxidized` | 127.0.0.1:8888 | สำรอง config อุปกรณ์ทุกครั้งที่เปลี่ยน |

ทุกพอร์ต bind กับ loopback ยกเว้น syslog ของเครือข่ายอุปกรณ์ (ตั้งผ่าน `SYSLOG_MGMT_ADDRESS` และ `SYSLOG_MGMT_PORT`)

## โครงสร้างโฟลเดอร์

```text
noras-database/
├── compose.yaml            PostgreSQL + Adminer และ include อีก 3 กลุ่มด้านล่าง
├── postgres.compose.yaml   PostgreSQL อย่างเดียว (ใช้ตอนพัฒนา)
├── .env.example            ตัวอย่างค่าตั้งต้น (ไฟล์ .env จริงไม่อยู่ใน git)
├── init/                   สคริปต์สร้าง role และ schema (รันครั้งแรกที่สร้างฐานข้อมูล)
├── roles/                  SQL ลดสิทธิ์ role hermes (และ rollback)
├── zabbix-views/           view ที่คัดแล้วใน schema noras_zabbix
├── noras-logs/             Loki และ Fluent Bit
├── oxidized/               ตั้งค่า Oxidized
├── netbox-docker.patch     การแก้ของ NORAS บน netbox-docker
├── netbox-docker-overrides/   ไฟล์ format เวลา 24 ชั่วโมงของ NetBox
└── netbox-docker/          checkout ของ upstream (ไม่อยู่ใน git ดูหัวข้อ NetBox)
```

## PostgreSQL

ฐานข้อมูลเดียวชื่อ `noras` ใช้ร่วมกัน แยกตาม schema และ role

| Schema | เจ้าของ | ใครอ่านได้ |
|---|---|---|
| `public` | role ของ Core | Core (อ่านเขียน), Grafana (อ่าน), Hermes (อ่านผ่าน cache) |
| `zabbix` (ตารางของ Zabbix ราว 200 ตาราง) | role `zabbix` | Zabbix เท่านั้น |
| `noras_zabbix` (view ที่คัดแล้ว) | `postgres` | Core และ Grafana (SELECT) |
| `learning` (แคตตาล็อก skill ของ Hermes) | role ของ Core | Core, Grafana |
| `guacamole` | role `guacamole` | Guacamole (Core อ่านรายการ connection และ sync รายการอุปกรณ์) |

Zabbix ไม่มีฐานข้อมูลของตัวเอง ตัดสินใจเมื่อ 2026-11-24 จึงต้องสำรองฐานข้อมูล `noras` ทั้งก้อนเพื่อให้ได้ข้อมูล Zabbix ด้วย และประวัติ Zabbix จะโตในฐานข้อมูลนี้ (housekeeping ของ Zabbix เป็นผู้ตัด)

ข้อมูลอยู่ใน volume `noras-database_noras_postgres_data` (`docker compose down` ไม่ลบ) พอร์ตเปิดที่ `127.0.0.1:54329` เท่านั้น

### Role ที่ถูกสร้างตอนเริ่มครั้งแรก

สคริปต์ใน `init/` รันตามลำดับเลขเมื่อฐานข้อมูลถูกสร้างครั้งแรกเท่านั้น (ถ้าฐานข้อมูลมีอยู่แล้ว สคริปต์ไม่รันซ้ำ ต้องสร้างด้วยมือ)

| ไฟล์ | สร้างอะไร | ตัวแปรใน `.env` |
|---|---|---|
| `01-create-app-role.sql` | role ของ Core (สิทธิ์เฉพาะ schema `public`) | `NORAS_DB_USER`, `NORAS_DB_PASSWORD` |
| `02-create-grafana-reader.sql` | role อ่านอย่างเดียวของ Grafana | `GRAFANA_DB_USER`, `GRAFANA_DB_PASSWORD` (ต้องตรงกับ `GF_POSTGRES_*` ใน `noras-core/noras-monitoring/.env`) |
| `03-create-zabbix-role.sql` | role `zabbix` และ schema `zabbix` | `ZABBIX_DB_USER`, `ZABBIX_DB_PASSWORD` (ต้องตรงกับ `noras-core/noras-monitoring/zabbix/.env`) |
| `04-create-zabbix-monitor-role.sql` | role ของ Zabbix agent2 สำหรับ template PostgreSQL (เป็น SUPERUSER ตามการตัดสินใจ 2026-11-24) | `ZABBIX_MONITOR_DB_PASSWORD` |
| `05-create-hermes-role.sh` | role `hermes` | `HERMES_DB_PASSWORD` |
| `06-create-guacamole-role.sql` | role `guacamole` และ schema `guacamole` | `GUACAMOLE_DB_PASSWORD` |
| `07-create-learning-schema.sql` | schema `learning` | (ใช้ role ของ Core) |

หมายเหตุ
- `05-create-hermes-role.sh` ยังสร้าง role ตามนโยบายเก่า (SUPERUSER) ส่วนสิทธิ์ปัจจุบันของ Hermes คืออ่านข้อมูลปฏิบัติการอย่างเดียว ให้รัน `roles/hermes-least-privilege.sql` ต่อจากนั้น (ดูหัวข้อถัดไป)
- `GUACAMOLE_DB_PASSWORD` compose บังคับต้องมี แต่ยังไม่อยู่ใน `.env.example` ให้เพิ่มเองก่อนยกระบบ
- ตารางของ Core ถูกสร้างโดย `noras-core migrate` ตอน Core เริ่ม (ไม่ต้องรัน Alembic) ตารางของ Guacamole มาจาก `../noras-access/guacamole-initdb.sql` และสิทธิ์ของ Core ต่อ Guacamole ตั้งด้วย `../noras-access/apply-db.sh` หลังตารางถูกสร้าง

### สิทธิ์ของ Hermes

ตั้งแต่ 2026-12-01 role `hermes` เป็น NOSUPERUSER อ่านข้อมูลปฏิบัติการอย่างเดียว ไม่เห็นตารางลับและคอลัมน์ลับ (macros, tokens, sessions, ช่องที่มี pass, psk, secret, token, key, community ฯลฯ) และไม่เห็น schema `guacamole` เลย ข้อกำหนดอยู่ใน `../spec/SPEC-hermes-least-privilege.md`

| ไฟล์ | หน้าที่ |
|---|---|
| `roles/hermes-least-privilege.sql` | ให้สิทธิ์ฐานข้อมูล `noras` (รันซ้ำได้) |
| `roles/hermes-least-privilege.netbox.sql` | ให้สิทธิ์ฐานข้อมูลของ NetBox |
| `roles/*.rollback.sql` | ย้อนกลับ |

ต้องรันซ้ำทุกครั้งหลังอัปเกรด Zabbix หรือ NetBox เพราะอาจมีตารางหรือคอลัมน์ใหม่

Hermes อ่านจาก cache ซึ่งเป็น PostgreSQL แบบ hot standby ของ `noras-postgres` และ `netbox-db` (อยู่ในกลุ่ม `server-ubuntu-1`) ตัว replicate ใช้ role `hermes_replicator` ที่มีสิทธิ์ REPLICATION อย่างเดียว ค่า `REPLICATION_USER` และ `REPLICATION_PASSWORD` อยู่ใน `server-ubuntu-1/.env` ต้องมี `pg_hba.conf` ที่อนุญาต `host replication hermes_replicator samenet` ในทั้งสองฐานข้อมูล

### เริ่มใช้งาน

คำสั่งทั้งหมดรันจากโฟลเดอร์ที่มี `server-ubuntu-1/` อยู่ข้างใน

```bash
cp noras-database/.env.example noras-database/.env
```

แก้ค่า `replace-with-...` ทุกตัว รหัสผ่านของ role ของ Core อยู่ใน `DATABASE_URL` จึงควรใช้ตัวอักษรที่ปลอดภัยใน URL แล้วสร้าง network และยกฐานข้อมูลอย่างเดียวเพื่อทดลองได้

```bash
docker network create noras_database
docker network create noras_observability
docker compose --env-file noras-database/.env -f noras-database/postgres.compose.yaml up -d postgres
```

การใช้งานจริงให้ยกทั้งกลุ่มด้วย `docker compose -f server-ubuntu-2/compose.yaml up -d --build` ตาม README หลัก ตารางของ Core จะถูกสร้างตอน Core เริ่ม

## view ของ Zabbix (`noras_zabbix`)

Core และ Grafana ไม่อ่าน schema `zabbix` ตรงๆ ใช้ view ที่ตัดความลับออกแล้ว (เช่น `items.password`, `hosts.ipmi_*` และ `alerts.sendto` ที่เก็บ webhook token)

| View | เนื้อหา |
|---|---|
| `noras_zabbix.hosts` | host ที่ตรวจ พร้อม host group, inventory และสถานะ maintenance |
| `noras_zabbix.interfaces` | interface ของ agent และ SNMP พร้อมสถานะ |
| `noras_zabbix.items` | item พร้อม key, หน่วย, ชนิดค่า, สถานะ และ error |
| `noras_zabbix.item_latest` | ค่าล่าสุดของ item ตัวเลข (24 ชั่วโมงหลัง) |
| `noras_zabbix.problems_open` | ปัญหาที่ยังเปิดอยู่ พร้อมระดับ host และ tag |
| `noras_zabbix.trigger_events` | เหตุการณ์ problem และ OK ของ trigger |
| `noras_zabbix.trends_hourly` | ค่า min, avg, max รายชั่วโมง |

สร้างหลังจาก Zabbix สร้างตารางของตัวเองเสร็จตอนเริ่มครั้งแรก

```bash
bash noras-database/zabbix-views/apply.sh
```

สคริปต์อ่าน `noras-database/.env` และรัน `views.sql` ใน container `noras-postgres` สั่งซ้ำได้

## Log: Fluent Bit และ Loki (`noras-logs/`)

- Fluent Bit รับ syslog แบบ TCP เท่านั้น: RFC 5424 ที่พอร์ต 1514 และ RFC 3164 ที่พอร์ต 5514 (instance `noras-fluent-bit`, ผูกกับ `SYSLOG_BIND_ADDRESS` ค่าเริ่มต้น 127.0.0.1)
- instance `noras-fluent-bit-mgmt` รับ syslog จากสวิตช์ผ่านเครือข่ายจัดการ ผูกกับ `SYSLOG_MGMT_ADDRESS` ที่พอร์ต `SYSLOG_MGMT_PORT` (บนเครื่องจริงคือ 192.168.100.1:5514) ต้องมีกฎ ufw อนุญาต 192.168.100.0/24 ไปยังพอร์ตนี้
- ส่ง log ไป Loki ด้วย label `job` และ `source_type` เท่านั้น ข้อมูลของอุปกรณ์ โปรเซส เวลา และข้อความอยู่ในบรรทัด JSON เพื่อไม่ให้ label มีค่าหลากหลายเกินไป Fluent Bit เก็บ buffer ลงไฟล์และลองส่งใหม่เมื่อ Loki ไม่ตอบ
- Loki เก็บ log ดิบใน volume ของตัวเองและตั้งอายุเริ่มต้นไว้ 30 วัน ควรทบทวนให้ตรงนโยบายการเก็บจริง
- Core ไม่เก็บ log ดิบ มีแต่ log ที่คัดแล้วผ่าน `POST /log-intelligence/selected` (ดู `../noras-core/README.md`) ส่วนข้อความระดับ 0 ถึง 3 ส่งไป `/integrations/syslog/alerts` เพื่อสร้าง problem ทันที

## NetBox

compose ของโฟลเดอร์นี้ include `netbox-docker/docker-compose.yml` ซึ่งเป็น checkout ของ upstream [netbox-community/netbox-docker](https://github.com/netbox-community/netbox-docker) ที่ NORAS แก้ไว้เล็กน้อย จึงไม่ได้เก็บในโฟลเดอร์นี้ใน git เก็บเฉพาะ `netbox-docker.patch` และ `netbox-docker-overrides/` ตั้งค่าตามนี้

```bash
git clone https://github.com/netbox-community/netbox-docker.git noras-database/netbox-docker
git -C noras-database/netbox-docker checkout 7689fec
git -C noras-database/netbox-docker apply ../netbox-docker.patch
mkdir -p noras-database/netbox-docker/noras-overrides
cp noras-database/netbox-docker-overrides/django-en-formats.py noras-database/netbox-docker/noras-overrides/
```

patch เปลี่ยนชื่อบริการฐานข้อมูลเป็น `netbox-db`, ตั้ง `restart: unless-stopped`, เชื่อม network `noras_observability`, เปิดพอร์ต 127.0.0.1:8008 และ mount ไฟล์ format ที่ทำให้เวลาเป็น 24 ชั่วโมง (NetBox 4 ไม่ฟัง `DATE_FORMAT` ใน configuration) path ของ mount มี `python3.14` อยู่ ถ้า image NetBox เปลี่ยนเวอร์ชัน Python ต้องแก้ path ใน `docker-compose.yml`

ไฟล์ `netbox-docker/env/*.env` ใช้ค่าของ upstream แล้วเปลี่ยนรหัสผ่าน (`DB_PASSWORD` ใน `netbox.env` ต้องเท่ากับ `POSTGRES_PASSWORD` ใน `postgres.env`) และไฟล์เหล่านี้ไม่อยู่ใน git

ครั้งแรก NetBox migrate ฐานข้อมูลหลายนาที compose อาจรายงาน `netbox is unhealthy` และ `netbox-worker` ไม่ขึ้น ให้รอจน `netbox` healthy แล้วสั่ง `up -d` ซ้ำ

## Oxidized

เก็บ config ของอุปกรณ์ทุกครั้งที่เปลี่ยน (Core จับข้อความ syslog ว่า config เปลี่ยนแล้วสั่ง Oxidized) ต้องมีไฟล์รายการอุปกรณ์ `oxidized/config/router.db` ก่อน ถ้าไม่มี container จะวน restart ไฟล์นี้ไม่อยู่ใน git เพราะเป็นข้อมูลของเครือข่ายจริง กู้ config ย้อนหลังด้วย

```bash
noras-rs/dist/noras-setup oxidized-restore list
noras-rs/dist/noras-setup oxidized-restore diff <ver>
```

Hermes อ่าน config อุปกรณ์จาก Oxidized เท่านั้น

## ข้อควรระวัง

- ข้อมูลของ Zabbix ก่อนรวมฐานข้อมูล (2026-11-24) เหลือสำเนาเดียวเป็นไฟล์ dump (volume เก่าถูกลบไปแล้ว) ตำแหน่งของ dump ดูใน `Remember/README.md`
- สคริปต์ใน `init/` รันเฉพาะตอนสร้างฐานข้อมูลครั้งแรก ถ้าเปลี่ยนรหัสผ่านใน `.env` ภายหลัง ต้องแก้ใน PostgreSQL ด้วย (`ALTER ROLE ... PASSWORD`) และแก้ทุกไฟล์ที่ใช้รหัสผ่านเดียวกัน
- `.env` ห้าม commit (`.gitignore` กันไว้แล้ว เหลือแต่ `.env.example`)
