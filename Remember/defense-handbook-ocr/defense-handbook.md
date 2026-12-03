# Defense handbook: summary and NORAS checklist

Source: `คู่มือระบบป้องกัน.pdf` (390 scanned pages, Thai edition of *Defensive Security
Handbook*, 2nd ed.). Book page = PDF page + 4 to + 10 (the offset grows through the book);
the OCR file gives the printed page for each PDF page.
User decision 2026-11-30: **this book is the reference for how NORAS is defended.**
Before changing security-relevant behaviour, check the rules below; when a change would go
against one, say so and let the user decide (same rule as for the rest of `Remember/`).

Full text: the whole book was OCR'd with Typhoon OCR (hosted API, 2026-11-30, 390/390
pages, no errors) into `defense-handbook-ocr.md` (one section
per PDF page, with the printed book page number) and `pages/` (all in this folder).
OCR accuracy: prose is nearly exact, but there are scattered Thai typos, code/command
screenshots have errors (e.g. the Sigma rule on book p. 383), and ~130 pages have figures
described instead of transcribed. Check the PDF page before quoting code, commands or
figure contents.
All chapters 1–23 and the appendix are read; ch. 10 (Windows / Active Directory) only for
what applies outside Windows.

## How to use the handbook (user decision 2026-11-30)

1. **`pages/` is the primary handbook for all Security work.** `pages/pNNN.md` is PDF page
   NNN. Look up and cite the rule there (grep `pages/`, or `defense-handbook-ocr.md`, which
   is the same text joined).
2. **When a picture or exact text is needed to explain something** (a figure, a table, a
   screenshot, code or commands, or wording to quote), OCR that page again from the
   original `../คู่มือระบบป้องกัน.pdf` with the Typhoon OCR tool (`typhoon_ocr`, path to the
   PDF, `pages` = the PDF page number). The PDF is the authoritative source; use it to
   confirm or correct the page in `pages/`. If a page in `pages/` turns out wrong, fix that
   file from the re-OCR (and the PDF image when OCR still cannot read the figure), so
   `pages/` stays correct.
3. This summary is the quick index of rules and NORAS gaps; when it and a page disagree,
   the page (checked against the PDF) wins.

## Rules from the book (short)

**Programme (ch. 1)**: NIST CSF 2.0 (Govern, Identify, Protect, Detect, Respond, Recover).
Risk = likelihood x impact (5x5); mitigate by avoid / remediate / transfer / accept.
Accepting a risk is the last resort: written down, a named owner, an expiry date.
Use cases and tabletop drills; map controls to the Kill Chain (block + detect at each step).
Keep a risk register and review it in regular meetings. Do not take a vendor's or tool's
priority as given: rank by your own environment; first stop the attack and the loss, the
"who and how" comes after. Sort work into 4 progress levels: now (hours/days, e.g. a patch
or moving an old device to a safer network), this year, next year, long term.

**Assets (ch. 2)**: one source of truth, kept current automatically; for network devices
record host, IP, model, firmware, serial, config-backup location, owner; track certs and
domains with expiry; no default passwords on deploy; secure wipe on retirement.

**Policy, standards, procedures (ch. 3–4)**: policy says *why/what* in "must" language
(never "should"/"try"), standards say *what technology/values*, procedures say *how*
step by step per platform. Every document has a version, change summary, owner/approver,
roles, purpose, scope, related documents; review yearly; keep a printed copy of the
recovery procedures (they are needed when systems are down).

**User awareness (ch. 5)**: repeat and demonstrate instead of one-off training; make
reporting easy and never punish the victim (reward over punishment); measure (reports,
clicks) and track the trend.

**Frameworks and physical security (ch. 8–9)**: compliance is a minimum, not the goal;
CIS, ISO 27001/27002/27005, NIST CSF, MITRE ATT&CK are the reference frameworks.
Physical: two factors for sensitive rooms, lock racks and keep keys central, no live
network jacks in public places, CCTV at entries and server rooms, visitors signed and
escorted, staff trained against tailgating, badge cloning, dropped USB sticks and fake
technicians or "replacement" devices.

**Windows (ch. 10)**, what applies elsewhere: retire unsupported OS versions or isolate
them in their own VLAN; patch third-party software too and remove what is not needed;
find and close open file shares.

**Incident response (ch. 6)**: define what an incident is and its severity; one incident
manager; one clear goal (stop access, find persistence, scope the loss); preserve evidence
before cleaning; logs must live off the host (SIEM) so an attacker cannot erase them;
lessons learned soon after.

**Disaster recovery (ch. 7)**: set RPO and RTO; map dependencies (DNS, auth, network);
backups must be restorable and **restore-tested**; backup copies need the same access
control as production; name who declares a disaster; plan failback.

**Servers (ch. 11)**: patch through the package manager with a rollback plan; disable
unneeded services; least-privilege service users; host firewall even behind a network
firewall; file-integrity monitoring; mount options nodev/nosuid/noexec; MAC (AppArmor).

**Endpoints (ch. 12)**: patch the OS and third-party software; keep a software inventory so
an advisory tells you at once which machines are affected; disable unused services; a host
firewall (ufw on Linux); full-disk encryption, knowing that the key stays in RAM while the
screen is locked or the machine sleeps (only power-off protects it); anti-malware is still
better than nothing; endpoint monitoring (osquery, Sysmon) after agreeing privacy rules;
printers, IP cameras, door locks, SCADA: change default passwords and isolate them.

**Cloud and secrets (ch. 14)**: misconfiguration is the top cause (Capital One: an
over-privileged role behind SSRF). Secrets: scan code and history for leaked ones
(TruffleHog, git-secret, Horusec), keep them in a vault (HashiCorp Vault or the cloud's
secret manager), block them in a pre-commit hook / CI, detect them (e.g. CodeQL), and rotate
on a schedule. RBAC by role, alert when privileges are granted, remove access at once on
offboarding, MFA for admin accounts first. CIS Controls is the easiest baseline if none
exists. Three-tier design: only the front end faces the internet, the rest sits behind ACLs.

**OSINT and purple team (ch. 20)**: look at yourself as an attacker would (Shodan, public
documents and metadata, staff details) — but only with **written** approval, like a
pentest. A purple team runs attacks and fixes defences together; repeat it, and also
rehearse disasters. The defender has to win every time; the attacker only once.

**Databases (ch. 13)**: the application must **never be a DB superuser**; roles per need
(read-only where possible); TLS in transit (may be skipped only when traffic stays on one
host); encrypt backups; secrets in a vault, not in files or code; disable unused features;
CIS/STIG baseline; strong passwords + lockout; database activity monitoring.

**Authentication (ch. 15)**: length beats complexity; never default passwords; store
passwords only as slow salted KDF (Argon2/bcrypt/scrypt/PBKDF2); retire MD5/SHA-1/3DES;
MFA for admins first, then everyone; cleartext protocols (Telnet, FTP, HTTP, SNMPv1/v2c)
must be off; central AAA (TACACS+/RADIUS) for network devices.

**Network infrastructure (ch. 16)**: verify firmware hashes, back up config before an
upgrade, test after; config as code, secrets kept out of the repo; SNMPv3 authPriv only;
a separate management network reached only through a bastion/VPN/PAM tool (the book
names Apache Guacamole); router/switch ACLs with explicit sources and a final deny+log;
switch hardening: shut unused ports, port security, DHCP snooping, Dynamic ARP Inspection,
BPDU guard; egress filtering; watch IPv6 (tunnels bypass IPv4-only controls).

**Segmentation (ch. 17)**: separate dev/test from production; default deny (allow-list),
no "any" in ACLs; servers rarely need the internet; VLANs alone are not enough;
web / app / DB on separate tiers; admins use separate daily and privileged accounts;
no "universal admin" account, alert when one is used.

**Vulnerability management (ch. 18)**: scan on a schedule (authenticated + attacker's view),
prioritise by severity x exposure x data sensitivity, track to closure. Fix deadlines in
days (book table 18-1), columns internet-facing / partner-facing / internal / isolated:
Critical 1/1/2/7, High 3/3/5/7, Medium 5/5/7/14, Low 14/14/7/21. A risk that cannot be
fixed in time is accepted only in writing by a named senior person, with an expiry.

**Development (ch. 19)**: Rust is a good choice (memory safety); validate every input
(type, length, range); use standard libraries for crypto/DB/auth; SAST in CI including
secret scanning; dynamic tests and code review; threat model at design time.

**IDS/IPS (ch. 21)**: NIDS (Suricata/Zeek) + HIDS (OSSEC FIM, osquery) + honeypots
(e.g. Sticky Elephant for PostgreSQL, Cowrie for SSH): any touch on a honeypot is a
high-confidence alert. Tune against alert fatigue: high severity alerts, low severity
goes to the SIEM as data.

**Logging and monitoring (ch. 22)**: central log store; alert ideas: failed logins over a
threshold, logins over cleartext protocols, new service/port vs baseline, admin-group
changes, DB access from unusual hosts, egress to unexpected places, long sessions,
logging being switched off. Test detections regularly (self-made attack scripts,
tabletop); write where logs live and how long (record of authority); map to
MITRE ATT&CK; Sigma for portable rules.

**Going further (ch. 23)**: mail servers: no open relay, correct HELO and reverse DNS,
role aliases (e.g. alerts go to an alias, not a person). DNS: limit recursion, separate
internal and external resolvers, zone transfers only to trusted servers, passive DNS
logging, a DNS sinkhole (Pi-hole / RPZ) for malicious domains; the book advises against
DNSSEC (fragile, amplification). Obscurity is only an extra layer: change default ports
and admin names, hide versions; never block Shodan (use it to see yourself) and never put
a service on the internet without a test. The appendix is a ready awareness handout
("you were phished, it is OK, report it").

## NORAS against the book (checked 2026-11-30)

Already in line:
- Switch management: SSH v2 only, vty ACL `NORAS-MGMT` (one host), separate management
  network `192.168.100.0/24`, SNMPv3 authPriv, Oxidized config backup on every change,
  device access through Guacamole (web UI on 127.0.0.1 only).
- Syslog from the switch is central in Loki (retention 30 days) and severity 0–3 is an
  instant Zabbix problem; Zabbix monitors every data store.
- All published ports are on 127.0.0.1, except hermes-tools 8099 and fluent-bit-mgmt 5514,
  which are on the management address only, with ufw rules.
- AI guard rails match ch. 13/16/17: Hermes cannot change devices except in the guarded
  practical exam (allow-list, token, time window, restore after).
- Code is Rust (ch. 19).

Gaps (open items; most were already listed in `../../docs/security/security-audit-2026-11-25.md`):

| Gap | Book rule | Status |
| --- | --- | --- |
| `hermes`, `zbx_monitor` are SUPERUSER in both PostgreSQL servers; `netbox` too (verified 2026-11-30) | ch. 13, 17: app never DB superuser | Open. `hermes` superuser is an explicit user decision (2026-11-25); `zbx_monitor` could use `pg_monitor` |
| No PostgreSQL backup/restore procedure (audit D11) | ch. 7: restorable, tested backups | Open, High |
| PostgreSQL `ssl=off` (audit D9) | ch. 13: TLS in transit | Accepted while all traffic stays on one host (the book allows this exception) |
| Weak/default service passwords (audit D1, D2) | ch. 15 | Open per audit; not re-verified (would need a login) |
| Secrets and dumps inside Dropbox (audit D6) | ch. 13, 14: secrets in a vault | Open |
| Hermes runs as root with an unsandboxed terminal (audit D12) | ch. 11: MAC + least privilege | Open |
| No NIDS/HIDS/honeypot | ch. 21 | Not built (a candidate: a PostgreSQL honeypot or OSSEC FIM on config files) |
| No scheduled vulnerability scan with fix deadlines | ch. 18 | Not built |
| Switch: port security, DHCP snooping, DAI, BPDU guard, unused ports shut | ch. 16 | Not checked yet (read-only check possible with the exam account) |
| No MFA on Zabbix/Grafana/Guacamole admin | ch. 15 | Open |
| Container logs are not collected into Loki | ch. 22 | Open (not decided) |
| No secret scanning of the project files (`.env`, configs, history in Dropbox) and no rotation schedule | ch. 14, 19 | Not built (e.g. TruffleHog over `NORAS/`) |
| No risk register: the open items live only in the audit file and this table | ch. 1 | This table can serve as the start of one |
| Test container `noras-rs-testdb` (parity DB from the Rust port) still running | ch. 11: no unneeded services | Leftover, remove when no longer needed |
