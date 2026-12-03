# N.O.R.A.S. Monitoring

> **Zabbix is the primary management console**
> (`http://127.0.0.1:8080`). Grafana (`http://127.0.0.1:3000`) is used
> alongside it for dashboards. Grafana's home page *N.O.R.A.S. Home* and every
> N.O.R.A.S. dashboard carry a link to Zabbix.

Device monitoring uses **Zabbix 7.0 LTS** polling network devices over
**SNMP**. Zabbix evaluates triggers and sends alerts to N.O.R.A.S. Core through a
**webhook**. Prometheus and Grafana run separately from Core and PostgreSQL:

- Prometheus scrapes service metrics (itself, Loki, and Fluent Bit). It does not
  handle alerting.
- Grafana shows Prometheus, Loki, and Zabbix data.

All of these services join the external `noras_observability` network. Every
Compose file declares it as external, so create it once per host
(`docker network create noras_observability`). Grafana, Prometheus, and the
Zabbix frontend are bound to host loopback only.

N.O.R.A.S. runs on the Docker Desktop engine (context `desktop-linux`). The
system Docker Engine (context `default`) holds only the stopped pre-migration
containers. Make sure the current context is `desktop-linux` with
`docker context use desktop-linux`, or prefix commands with
`DOCKER_CONTEXT=desktop-linux`.

This design follows the related research in `Remember/งานวิจัยที่เกี่ยวข้อง/`:

- Zabbix collects status and traffic from network switches over SNMP.
- Zabbix organizes monitoring with host groups, templates, and triggers.
- Zabbix and its database run in Docker containers.
- Grafana is added through the Zabbix plugin for readable dashboards.
- Zabbix sends alerts through a webhook media type.

LINE Notify was used in those papers, but it was shut down on 31 March 2025. In
N.O.R.A.S. the webhook goes to Core instead, and Core keeps each alert as an
Event.

```text
Network devices --SNMPv3 UDP/161--> Zabbix server --triggers/actions-->
  "N.O.R.A.S. Core" webhook --HTTP + Bearer token--> Core POST /integrations/zabbix/events
  --> PostgreSQL Event (zabbix.problem | zabbix.recovery | zabbix.problem_update)
Grafana --Zabbix API (read-only token)--> zabbix-web
```

## Start

Zabbix, Prometheus, and Grafana are sub-containers of Container group
**SERVER UBUNTU 2** and start with it. Each sub-stack keeps its own `.env`,
created from its `.env.example`. See `server-ubuntu-2/README.md` for the
one-time network setup. Then, from the `NORAS` directory:

```bash
docker compose -f server-ubuntu-2/compose.yaml up -d --build
```

These services are available on the host:

| Service | Address | Sign-in |
|---|---|---|
| Zabbix frontend | `http://127.0.0.1:8080` | First sign-in is `Admin` / `zabbix`. Change that password immediately. |
| Grafana | `http://127.0.0.1:3000` | `admin` with the password from `noras-core/noras-monitoring/.env` |
| Prometheus | `http://127.0.0.1:9090` | none |

## Zabbix setup (SNMP polling)

Zabbix has no database of its own. It stores its data in N.O.R.A.S.
PostgreSQL (database `noras`, schema `zabbix`, role `zabbix`). See
`noras-database/zabbix-views/README.md`. ICMP pingers and SNMP trap processing are
disabled (`ZBX_STARTPINGERS=0`, `ZBX_ENABLE_SNMP_TRAPS=false`) under the
transport policy in `docs/architecture/phase6-monitoring-integration.md`.

1. **On each device**, configure a read-only **SNMPv3 `authPriv`** user. Use
   SHA-family authentication and AES privacy, attach a read-only view, and
   restrict it with an ACL that permits only the Zabbix server address. Do not
   enable SNMPv1/v2c communities or write views.
2. **In Zabbix**, create a host group such as `NORAS/Network devices`. Add each
   device as a host with an SNMP interface (port 161, SNMPv3, `authPriv`). Keep
   the credentials in host or global secret macros rather than plain text.
3. **Link templates.** Use *Cisco IOS by SNMP* for the router and switches, and a
   matching template for the AP 2700. If a template includes ICMP ping items,
   disable those items, because ICMP is not used under the transport policy.
4. **Verify each target individually.** Test the Cisco 2900, WS-C3560CG-8TC-S
   (IOS 12.2(55)EX2), and AP 2700 (IOS 15.3(3)JA3) one at a time. A template
   name alone does not prove that every item works on a given IOS version.

## Webhook alerts to Core

1. Generate a token and put it in `noras-core/.env` as `ZABBIX_WEBHOOK_TOKEN`
   (see `noras-core/.env.example`). Set `ZABBIX_TIMEZONE` to the Zabbix server
   timezone. Restart Core.
2. Import `zabbix/media-types/noras-core-webhook.yaml` in Zabbix under
   *Alerts → Media types → Import*. The media type posts to
   `http://core:8000/integrations/zabbix/events` on the shared network.
3. Create a dedicated Zabbix user, for example `noras-webhook`, with read-only
   access to the device host group. Give it a media of type *N.O.R.A.S. Core*
   and put the webhook token in the media's **Send to** field.
4. Create a trigger action (*Alerts → Actions → Trigger actions*) whose
   operation, recovery operation, and update operation all send to that user
   through *N.O.R.A.S. Core*.

Core handles each delivery as follows:

- It checks the Bearer token, validates the body, and stores one Event per
  delivery.
- The event identity is `zabbix` + `<eventid>:problem`, `<eventid>:recovery`, or
  `<eventid>:update:<time>`. A retried delivery therefore gets `200` as a
  duplicate rather than creating a second Event.
- It answers `401` for a wrong token and `503` while the token is unset or the
  database is down. Zabbix shows failed deliveries under *Reports → Action log*
  and retries them.
- Alert content is stored as untrusted external evidence.

## Hermes analysis of alerts

For problems of severity Warning or higher (`HERMES_MIN_SEVERITY=2`), Core sends the alert to Hermes in
the background. When Hermes finishes, Core:

1. stores the result in table `alert_analyses`, and
2. adds it to the Zabbix problem as a message from user `noras-core`, starting
   with "[Hermes AI วิเคราะห์]".

The message appears under *Problems → (problem) → Update*. Zabbix Alerting then
runs the action's **update operation**, so the analysis reaches everyone that
operation notifies. Core also receives it as `zabbix.problem_update`, but does
not send it to Hermes again. `GET http://127.0.0.1:8000/integrations/hermes/analyses`
lists the latest analyses.

## Discord bot "N.O.R.A.S. AI": alerts to the administrator

**Since 2026-11-25, Discord is the only administrator channel** (user decision).

- LINE was removed because its free plan counts every group member against 300 push
  messages a month.
- Microsoft Teams was removed because the university tenant does not allow us to register
  our own bot.

On Discord the bot is our own: its own name and icon, no monthly quota, and only a short
rate limit (HTTP 429).

`zabbix/setup_discord_bot.py` (idempotent) makes Zabbix post every severity **directly**
to the channel through the Discord REST API, as the bot. It is outbound HTTPS, and Core
is not involved, so alerts still arrive when Core is down.

1. Discord Developer Portal → New Application **N.O.R.A.S. AI** → Bot: set the icon,
   **Reset Token**, and turn off *Public Bot*.
2. OAuth2 → URL Generator, scope `bot`, with **only** View Channels, Send Messages,
   Embed Links and Read Message History. **Never Administrator.** (For `/clear`, add
   Manage Messages as a permission override on `#noras-chat` only.) Then invite the bot to
   the server.
3. Put `DISCORD_BOT_TOKEN` and `DISCORD_CHANNEL_ID` (the channel's ID, not the server's)
   in `noras-core/.env` (mode 600) with a hidden prompt.
4. Run:

```bash
ZABBIX_API_PASSWORD=<Admin password> .venv/bin/python noras-core/noras-monitoring/zabbix/setup_discord_bot.py
```

The script:

- creates webhook media type **N.O.R.A.S. Discord Bot**. It makes 5 attempts, 10 s apart
  (to cover 429), with the token in **secret** macro `{$NORAS.DISCORD.TOKEN}`;
- creates user `noras-discord` (no frontend login, group "NORAS read-only");
- creates action **N.O.R.A.S. Discord** covering problem, recovery and update. The update
  carries the Hermes analysis.

Messages are **Thai** and **LINE-like**: an emoji by severity (⚪🔵🟤🟡🟠🔴, ✅ resolved,
✳️ update), a coloured side bar, the lines as they are, and a "ดูใน Zabbix" link. **Fitted to Discord's limits:**

- An embed holds a title of 256 and a description of 4,096 characters; one message holds
  10 embeds and 6,000 characters. Core splits long reports at line breaks into several
  embeds and messages, so nothing is cut off.
- Discord markdown is escaped (`_ * ~ | \``, and `> # -` or `1.` at a line start), so
  names like `hermes_tools` render as written.
- Every embed has a timestamp, shown in the reader's local time.
- Mentions are disabled. Core (`app/integrations/discord.py`)
posts the nightly learning report and the 05:30 daily summary as the same bot. Everything
is masked.

**Removed on 2026-11-25:**

- LINE: action, user and token were removed. Media type "Line" is disabled.
- Teams: action "N.O.R.A.S. Teams", user `noras-teams` with the Workflow URL, the
  `TEAMS_*` settings, `setup_teams_*.py` and `app/integrations/teams.py`. Media type
  "MS Teams Workflow" is disabled.
- The Workflow in Teams and the LINE channel can be deleted by their owner.

## Chat with the AI about an alert (`#noras-chat`)

User decision 2026-11-25: a second channel for talking with the AI about alerts, **fast**
and **with the alert's context**.

- **Speed.** The chat talks to the external AI (Typhoon) directly and bypasses Hermes.
  Answers take about 15 s.
- **Context.** Every alert has a **"💬 คุยกับ AI"** button. Clicking it opens a **thread in
  `#noras-chat`** that starts with a copy of the alert and an AI summary of the problem
  and first checks. Follow-up questions in that thread keep the alert, Core's earlier
  analysis, a host-data snapshot and the conversation history. Two other ways open the
  same thread: **forwarding** an alert into `#noras-chat`, or writing `#<eventid>` there.
  A question written straight in the channel gets a general answer.
- **No sensitive data to the external AI.** The alert, the snapshot (hermes-tools
  `collect_context`, script-checked), tool results and the users' own messages are all
  masked in code. The AI may ask for more read-only data once per question, for the
  alert's host only.
- **Slash commands** (registered for the N.O.R.A.S. server; work only in `#noras-chat`
  and its threads). Since 2026-11-25 (user request) **no command works in the
  notification channel** (`DISCORD_CHANNEL_ID`, `#noras-notification`), which is for
  Zabbix alerts only: one check in the command tree refuses every command there with an
  ephemeral note. The "💬 คุยกับ AI" button on an alert is not a command and still works.
  To also hide the commands from the `/` menu there: Server Settings → Integrations →
  N.O.R.A.S. AI → Channels → deny `#noras-notification`.
  - `/help`: lists the commands.
  - `/ask`: asks the AI, with the thread's alert context.
  - `/alert <id>`: opens a thread for a problem.
  - `/problems`: lists open problems.
  - `/status`: shows alerts, analyses, Hermes and the external AI.
  - `/clear`: the AI forgets this thread's or channel's conversation. The masked audit
    rows are kept, and `chat_threads.cleared_at` and `cleared_by` record the clear
    (migration 0009).
    Since 2026-11-25 (user request) it also **deletes the conversation's messages in
    Discord** in that thread or channel. Pinned messages, system messages and, in the
    channel, the messages that start an alert thread are kept, so the threads stay
    reachable. The reply is ephemeral. This needs the bot permission **Manage Messages**
    on `#noras-chat` only (a channel permission override for the bot, not server-wide).
    Without it the AI still forgets, and the bot says it could not delete.
- **Who can talk to it:** whoever can post in `#noras-chat`. Keep that channel private to
  the team.
- **Pieces:**
  - service `discord-bot` (Core image, `python -m app.chat.discord_bot`), which keeps one
    outbound gateway WebSocket and opens no ports;
  - `app/chat/engine.py`;
  - tables `chat_threads` and `chat_messages` (migration 0008), which keep the masked
    audit;
  - the button in `setup_discord_bot.py`.
- The bot needs **Message Content Intent** plus View, Send, Embed, History, Create Public
  Threads and Send Messages in Threads. **Never Administrator.**

## Daily summary on Discord (05:30)

Every day at **05:30 Asia/Bangkok**, Core (`app/analysis/daily_report.py`) posts one Discord
message that summarizes the previous 24 hours (user decision 2026-11-25). The window is
after the night's learning and exam.

- **Written by code.** No AI writes it and nothing goes to the external AI. It only checks
  once that the external AI is reachable.
- **Sent every day,** with "เมื่อวานปกติ" on a quiet day. If no message arrives in the
  morning, Core or the system is down.
- **Content:**
  - alerts by severity and top hosts;
  - problems still open;
  - administrator updates and fixes (`noras_zabbix.problem_updates`);
  - Zabbix configuration changes by user (`noras_zabbix.audit_recent`, without details or
    IPs);
  - AI analyses (Typhoon or local, failures, average time);
  - last night's learning and exam;
  - failed Zabbix logins and memory-guard blocks;
  - health;
- **Stored** in table `daily_reports` (migration 0007). When Discord fails, the stored
  report is retried every 5 minutes until 12:00 (changed 2026-11-26). Before, it gave up
  after 3 tries one minute apart, and the 2026-11-26 report was lost: from 00:43 to about
  06:53 the campus network's login had expired and its portal intercepted all outgoing
  HTTPS with a self-signed certificate (NetworkManager: `portal`), so Discord and Typhoon
  were unreachable.
- Settings in `noras-core/.env`: `DAILY_REPORT_ENABLED`, `DAILY_REPORT_AT`, and `DISCORD_*`.
- Changes made outside Zabbix (config files, container restarts, manual DB edits) are not
  covered.

## Grafana

The Grafana Zabbix app `alexanderzobnin-zabbix-app@6.12.0` is installed at
startup through `GF_PLUGINS_PREINSTALL_SYNC`. It is provisioned with:

- `grafana/provisioning/plugins/zabbix.yaml`
- the `Zabbix` data source in `grafana/provisioning/datasources/datasources.yaml`

To connect it:

1. Create a Zabbix user with a read-only role.
2. Create an API token for that user (*Users → API tokens*).
3. Set `GF_ZABBIX_API_TOKEN` in `noras-core/noras-monitoring/.env` and recreate
   Grafana.

The provisioned dashboards are:

| Dashboard | Content |
|---|---|
| **N.O.R.A.S. Devices (Zabbix SNMP)** | Active problems, SNMP availability, CPU, memory, interface traffic, errors/discards, and uptime. Item filters match *Cisco IOS by SNMP* item names. |
| **N.O.R.A.S. Overview** / **Metrics** | Prometheus scrape health and Fluent Bit input rate |
| **N.O.R.A.S. Logs** | Recent TCP Syslog from Loki |

The device dashboard stays empty until a device host is configured in Zabbix.
If some item filters do not match a device's template, adjust them after the
first device has been polled successfully.

## Stop

```bash
docker compose -f server-ubuntu-2/compose.yaml down
```

The `down` command keeps persistent volumes. Add `-v` only when you intend to
delete monitoring, Zabbix, raw-log, and database history.

## Zabbix monitors every data store

Host group `N.O.R.A.S DataBase` is created by `zabbix/setup_datastore_monitoring.py`.
The script is idempotent and reads its secrets from the ignored `.env` files.

| Zabbix host | How |
|---|---|
| DataBase · Postgres | *PostgreSQL by Zabbix agent 2* via the `zabbix-agent2` sidecar → `postgres:5432` with role `zbx_monitor`, which is **SUPERUSER** by user decision |
| DataBase · Netbox | **One host for all of NetBox:** *PostgreSQL by Zabbix agent 2* → `netbox-db:5432` (create `zbx_monitor` there manually), *Redis by Zabbix agent 2* → `redis:6379`, and HTTP agent `http://netbox:8080/login/` |
| DataBase · Loki | HTTP agent `http://loki:3100/ready` |
| DataBase · Oxidized | HTTP agent `http://oxidized:8888/nodes.json`. **Disabled** until `router.db` lists real devices, because Oxidized exits when the list is empty. |

The `zabbix-agent2` sidecar joins `zabbix-internal`, `noras_database`, and the
project default network (NetBox DB/Redis). It accepts passive checks from
`zabbix-server` only. The "NORAS read-only" Zabbix user group can read this
host group, so its alerts also reach Core through the webhook.

```bash
ZABBIX_API_PASSWORD=<Admin password> .venv/bin/python noras-core/noras-monitoring/zabbix/setup_datastore_monitoring.py
```

### Web UI per data store (Zabbix host menu → NORAS → Open web UI)

Each host's own `{$NORAS.WEB.URL}` macro defines its link. The global URL script
"Open web UI" is limited to the group `N.O.R.A.S DataBase`.

| Zabbix host | Opens |
|---|---|
| DataBase · Postgres | Adminer `http://127.0.0.1:8081/?pgsql=postgres&username=zbx_monitor&db=noras` |
| DataBase · Loki | Grafana "N.O.R.A.S. Logs" `http://127.0.0.1:3000/d/noras-logs` |
| DataBase · Netbox | NetBox `http://127.0.0.1:8008/`, the single web server for NetBox's data, queues and API |
| DataBase · Oxidized | Oxidized web `http://127.0.0.1:8888/`, which is up only once `router.db` has devices |

### Zabbix ↔ Hermes Agent

`zabbix/setup_hermes_monitoring.py` creates the host **Hermes Agent** in group
`CONTAINER · SERVER UBUNTU 1` and adds a row "Zabbix ↔ Hermes Agent" to
dashboard **Global view**. zabbix-server checks Hermes every 30 s over
`noras_observability`. ICMP is not used.

| Item | Check | Trigger |
|---|---|---|
| Hermes API | HTTP `http://hermes:8642/health`: `status: ok` → **Up (2)**, answers but not ok → **Problem (1)**, unreachable → **Down (0)** | *API unreachable from Zabbix* (High), *API reports a problem* (Warning) |
| Response time | TCP connect time to `hermes:8642` (0 = no connection) | *API slow* (Warning): above 1 s for 5 min |
| Dashboard | TCP `hermes:9119` → Up (1) / Down (0) | *dashboard down* (Warning) |

The widget colours are **green = Up**, **yellow = problem** (Problem, or a
response slower than 1 s), and **red = Down** (no connection). The graph is
shaded while a Hermes problem is open.

The "NORAS read-only" group can read the host group, so these problems also
reach Core through the webhook.

### Geomap location

`zabbix/set_geolocation.py` writes the machine's location into the inventory of
every N.O.R.A.S. host and centres every Geomap widget on it. Run it again after
the machine moves. The location comes from one of three sources:

- **Browser (default).** The script serves a one-shot page on
  `http://127.0.0.1:8765`. Open it in your own browser and allow location
  access. A position with accuracy worse than 200 m is rejected, because that
  usually came from the IP. Change the limit with `NORAS_GEO_MAX_ACCURACY`. The
  page stops once it has answered.
- **Manual.** Set `NORAS_GEO_LATLON=lat,lon` to use an exact position.
- **IP.** Set `NORAS_GEO_SOURCE=ip` for a public-IP lookup (ipinfo.io). It is
  accurate to the city only.

Adminer is the `adminer` sub-container in `noras-database/compose.yaml`, bound to
`127.0.0.1:8081`. Passwords are always typed at the Adminer login and never put
in URLs.
