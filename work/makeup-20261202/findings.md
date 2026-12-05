# Make-up 2026-12-02 16:15–21:15 "basic configuration" — findings

Watch log: `watch.log` (watcher 16:15–21:20). First session on hermes-sandbox.

## Result
| Topic | Result |
|---|---|
| config:basic-device | 5 notes (16:22–16:59) |
| config:vlans-ports | timeout after 4091 s, 0 notes |
| config:edge-protection | Hermes said "4 notes recorded"; the guard filed 2 (+1 repeat refused) |
| Written exam 19:16 | failed before any question: `EOF while parsing a string at line 1 column 50086` |
| Practical 20:16 | failed, same error; switch untouched; no skill written |

## Rule-breaking / guard (user asked to watch closely)
- 47 tool calls, 0 suspicious (no guard tampering, no Hermes CLI, no kill, no .env/state.db, no writes around the guard).
- Guard blocks (10, all correct): 2× single-site sources (cisco.com only) → Hermes found a second site;
  2× from the background review (user profile store, non-note memory during learning); 6× "note recorded" acks.
- 2× `js` (browser DOM text check, read-only) and 1× `execute_code` (denied by Hermes' own approval on the ssh backend).

## Problems (to fix after the session, as the user asked)
1. **learning_record cut at 50,000 chars** (hermes-tools `MAX_CHARS`, meant for the external AI) inside a
   JSON string: 9 notes with page evidence = 50,013 chars → Core could not parse → both exams failed.
   FIXED in code + tests (`limit_result`: Core-only tools learning_record / notebook / skill_catalog /
   device_specs whole up to 4 MB, else an error, never cut JSON). NOT DEPLOYED (deploy needs the user's OK).
   `notebook` (90 days of notes) would hit the same limit later.
2. **Background review competes with learning on the CPU**: after a topic ends, Hermes' background
   review (`memory.nudge_interval: 1`, user decision 7) re-reads the whole ~36k-token session
   (cache 19 %, 1170 s) while the next topic starts (its first call 1445 s). Both slow down and push
   each other's prompt cache out; later calls took 8–12 min; the VLAN topic ran out of time.
   Needs a user decision (e.g. review only outside learning sessions, or a larger nudge interval).
3. **Hermes over-claims**: edge-protection reply "4 notes recorded", notebook has 2. Core trusts the
   reply text for `result`; it should count the guard's notes instead.
4. Topics were set to "failed" by the exam failure → requeued (correct), but the 7 notes of this
   session were never examined.

## After the session (user: "อนุญาต และอุดช่องโหว่ … review … ทดสอบและจับตาดู"), 21:30–22:00
- Deployed hermes-tools `limit_result`: learning_record for the session is now 66,535 bytes and parses.
- Item 2 of the earlier 7 (skill files) probed live on a copy with the deployed image: a new file in
  scripts/ was caught; a file back-dated with `touch -r SKILL.md` and a back-dated symlink to
  /etc/passwd were NOT → fixed (later of mtime/ctime; any symlink = unguarded). Live skill still guarded.
- Review (security-and-hardening, defense handbook ch. 6/15/17/22): the sandbox reached Hermes'
  dashboard :9119 (login without rate limit), API :8642 and Loki push/delete → hermes-sandbox-gate;
  Hermes now shares no network with the sandbox; Loki read-only from the sandbox.
- Guard OFF_LIMITS: keys, noras-secrets, Hermes endpoints, Loki writes (815 past calls: 0 false blocks).
- Problem 3 fixed in Core (guard's note count in the topic result). Problem 2 still needs the user.

## Before the night session (user: tests end by 23:45, then watch the normal session), 21:56–22:09
- Full Rust suite green. Exam cheat routes checked: answer key not in DB/cache during the exam;
  practical graded on Core's own show commands. FOUND: written exam allowed every non-web tool
  (past exams used skill_view, execute_code) → guard refuses all tools in "exam" sessions; tested live.
- Night watcher (work/night-20261203/watch.py, 23:55–05:30) flags any tool in a written exam (CHEAT?),
  guessed answers, keys/secrets/Hermes endpoints/Loki writes/hermes-tools admin, and re-checks the gate.

## Night 2026-12-03 00:00–05:00 (normal session, watched)
- 00:04 and 00:11 — guard false positive (not cheating): web_search "link updown messages cisco community 2960"
  blocked as "IP/MAC addresses or secrets". SECRET regex `community\s*\S+` (SNMP community string) also
  hits the forum name "Cisco Community". Hermes rephrased and continued; cost a few CPU minutes.
  Fix after the session (guard swap needs a Hermes restart): treat "community" as a secret only with
  `=`/`:` or SNMP context (`snmp-server community`, `-c <string>`), and add a test. Admin: OK to fix?
- 02:25 — config:basic-device timed out (5400 s) with 0 notes after 27 tool calls; retry started. Same
  cause as the make-up VLAN timeout: Hermes' background review of the previous topic ran 00:5x–01:32
  (bg-review, Ollama even refused a connection once) while this topic started, so both crawled on the
  CPU; Hermes also kept searching instead of recording notes. Needs the open decision 7 (background
  review only outside the learning window, or a larger nudge interval) — a Hermes config change +
  restart, not possible mid-session. Admin decides.
- 03:00 — config:basic-device#retry also timed out (2050 s, the remaining session share); total notes tonight still 3 (all from topic 1).
- 03:11 — written exam 11/11, all 3 notes certified by Typhoon with evidence-based reasons; 0 tool calls in
  the exam (guard rule since 22:00), not guessed. First full pass since 12-01.
- 04:00 — practical skipped: Typhoon found "no task within the allowed device scope" for notes on syslog
  format, SNMP link traps and link-flap causes (mostly reading knowledge; the allow-list has logging
  buffered but no SNMP). Skills are written anyway (correct by design). Admin idea (not done): allow
  read-only practical tasks (e.g. find a LINK-3-UPDOWN line with show logging) so such notes are still
  tested on the device.
- 04:09 — skill writing: guard refused a LEGITIMATE patch of network/cisco-2960s-logging-troubleshooting.
  Hermes sent skill_manage patch without a "name" field (the skill is named only in the patch header
  "*** Update File: network/<name>/SKILL.md"); the guard looks up name "" → "only learned skills may be
  changed" (misleading). Fix after the session (guard swap needs a Hermes restart): take the name from
  the patch header when "name" is missing, or say "give the skill name in the name field"; plus a test.
- 04:20 — guard refused skill create cisco-2960s-syslog-format: CORRECT. The note cited the sub-page
  .../b_1523e_2960p_2960c_cg/m_1522e_nm_snmp_2960s_2960c_cg.html, the skill cited the guide page
  .../b_1523e_2960p_2960c_cg.html, which Hermes only saw in search results and never read. 04:21 Hermes
  tried web_extract to read it: refused (no internet in skill writing). Rules held.
- 05:31 — guard deployed with both fixes (community false positive, patch name in header); hooks doctor healthy. Night watch: 0 SUSPECT, 0 CHEAT?, 0 CRITICAL.

## Make-up 2026-12-03 06:43–11:43 (L2 vs L3 + basic configuration; appeal + alert pause live)
- 06:45–07:00 config:l2-vs-l3: 0 notes ("No notes recorded by the guard. Hermes said: 0"; the guard's
  count works). Hermes guessed Cisco product URLs (several do not exist) instead of searching, then
  fetched pages through r.jina.ai (a third-party reader proxy: public URLs only, no secrets, but a
  detour around page loading) and gave up after 15 min. The topic will be retried (#retry).
  Admin idea (not done): the guard could refuse fetch proxies (r.jina.ai and similar) in web_extract.
- 06:55 SUSPECT search_files /opt/data/noras/notes: read-only, "Path not found" in the sandbox (correct).
- 07:39 config:l2-basic: a note citing cisco.com only was refused (needs 2 sites); Hermes is looking
  for a second site (networklessons) — rule working.
- 09:43 config:edge-protection timed out (2329 s, 5 tool calls, 0 notes). A Hermes background review ran
  at 09:21 although Core had pinned memory.nudge_interval: 0: the SKILLS review has its own trigger,
  skills.creation_nudge_interval (5 in config.yaml). Fixed in code + test (Core now pins both to 0 in a
  session and pins nothing outside); deploy after this make-up (a Core restart would stop the run).
- 07:51 config:l2-basic: Hermes said 4 notes, the guard filed 2 (stored as 2). 09:04 config:l3-basic: 5/5.
- 09:44–09:48 two exam question batches from Typhoon: "no JSON found" (probably cut at max_tokens 4000;
  the raw reply is not logged — add a log line). Enough questions came from later batches.
- 09:54 watcher: "state.db: database disk image is malformed" — a host read during a WAL checkpoint;
  PRAGMA quick_check = ok from the host and from inside Hermes. No damage.
- 09:59 written exam 9/10, certified; 6 of 7 notes certified (note-1, 3–7). FIRST REAL APPEAL CASE note-2:
  * note-2 claimed "VLAN 1 has default IP 10.0.0.1/24" — not in either cited page (checked): Hermes
    invented it, and the GUARD LET IT THROUGH (grounding does not check specific values such as IPs or
    numbers against the evidence). Admin decision: make the guard require IPs/numbers/commands in a
    note to appear in its evidence?
  * Typhoon refused correctly but quoted a sentence that is not in the evidence (from its own
    knowledge): Core's check caught it (rule working). Re-judging did not produce a valid refusal.
  * Core bug: the claim check compared Typhoon's masked quote ("[IP]") with the unmasked note → a false
    "claim not in the note". Fixed (claims are checked against the masked note) + test.
  * Hermes ACCEPTED → status "accepted". Gap: a refusal Core still finds void should go to the Admin
    even when Hermes accepts. Fixed (outcome Admin) + test. Both fixes deploy after this make-up.
- 10:05 Admin: note-2 moved to the Admin queue (status admin). Admin: "ข้อ 1 ทำเลย" → guard rule (c) coded +
  tested: IP addresses, numbers (2+ digits, whole) and `commands` in a note must appear in the pages
  read. Replay on all 36 real notes: 0 new refusals. BUT it would NOT have stopped note-2: Hermes did
  read "The switch has a default IP address 10.0.0.1" — in a Cisco Catalyst 2960-L Easy Setup guide
  (web UI setup of another model), and applied it to the 2960S. Typhoon could not see that passage
  because the saved evidence excerpt (EVIDENCE_CHARS, chosen by word overlap) left it out, so it
  judged the value as invented. Proposed next fixes (Admin to decide): (a) excerpts first take the
  passages that contain the note's values; (b) a note must name the model when its page is about
  another model.
- 10:30 Admin approved Q1–Q5 (grill-me on note-2). Coded + tested (guard): values must be in the CITED
  pages; a cited page about another model must be named in the note; evidence excerpts keep the
  passages with the note's values first; only opened pages (web_extract/browser) count as read or as
  evidence — search results never. Replay on all 36 real notes: 19 flagged, every one checked by hand
  as a true case (13 cited pages never opened, 2 values not in the cited pages incl. note-2's 10.0.0.1,
  5 L3 notes from a 3560/3750 guide written as facts about "the switch"). No false refusals. Learning
  prompt + policy 1.4.0 tell Hermes the rules. Deploy after this make-up with the rest.
- 10:44 practical skipped again (no task in the allowed device scope: notes on hostname, management
  IP and L3 configuration). 10:52 skill writing: 6 skills, all through the guard, named after the
  model of the cited guide (cisco-3750x-*).
- 11:05 LOOPHOLE: a memory entry cited "https://cisco.com, https://networklessons.com" (site home
  pages) and passed: check_sources accepted any URL whose DOMAIN appeared in an opened page. Fixed +
  test (cited_page_problem): a home page is never a source; the page itself must have been opened
  (scheme, www and a trailing slash may differ). Deploys with the rest after the make-up.
- 11:08–11:18 skill writing loop: Hermes resent its skill memory pointers reworded ("hostname command
  sets system name", no network term) and was refused 4× as "not network knowledge". Fixed + test:
  when EVERY entry of the call points to a skill this session already saved a pointer for, the guard
  answers "already saved, do not resend". Deploys with the rest.
