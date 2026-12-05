# VLAN make-up 2026-12-05 09:40–14:40 — findings (live log)

Make-up window approved in chat ("เริ่มเรียนหัวข้อ Vlan อีกครั้ง"). Plan config:vlans-ports (split, 5 sub-topics).
vlan-create-name already failed 4 times (SUBTOPIC_TRIES 3) so the planner starts at vtp-transparent-mode.

## F1 09:45 Hermes spent ~10 min (3 turns) searching the web for how to call delegate_task
- Seen: turn 1 web_search "delegate_task tool usage", turn 2 skill_view, turn 3 web_search 'delegate_task "toolsets"';
  guard refused both searches (correct). Turn 4 (09:50) delegate_task {tasks:[{goal, toolsets:["web"]}]} -> ran.
- Root cause: Hermes v0.23 delegate_task schema has NO `toolsets` field (tasks[].goal/context/output_schema/images
  only; delegate_tool.py: "there is no model-facing toolsets argument", children get toolsets=None = inherit the
  parent's). Our learning prompt and the guard (delegation_toolset_problem) both demand toolsets ["web"], so the
  model is told to pass a parameter its tool definition does not have, and goes looking for how.
- Consequence 2 (safety): the `toolsets` Hermes passes is ignored; a child inherits the parent's toolsets (terminal,
  file, memory, code_execution …). Still contained: memory-guard child_tool_problem refuses any non-web tool in a
  sub-agent session (source = subagent). So the guard is the only line, not two.

## F2 09:53–10:07 one read_file of the cached Cisco page (67,900 chars) cost ~14 min
- Helper (Typhoon) finished in 78 s: cisco swvtp.html + networklessons VTP + packetlife PDF (blocked), exit max_iterations.
- Hermes then read ~/.hermes/cache/web/www.cisco.com-12f7dd55d7.md with limit 2000 lines: 67,900 chars (~17k tokens)
  entered the context; the next turn came 14 min later (CPU prompt processing ~44 tok/s). Not a bug, a cost:
  each whole-page read eats ~5% of the 3 h phase. Watch whether the context reaches the 65,536 limit.

## F3 10:00 Typhoon checkpoint 1 judged wrongly and steered Hermes
- Verdict: on_track false, "No notes recorded", "Search term 'VT' likely typo for 'VTP'", "Only one page read",
  advice = search again on cisco.com. Reality at 10:00: helper had read 3 pages (cisco swvtp, networklessons VTP,
  packetlife PDF blocked), Hermes was reading the 67,900-char Cisco page. Steered 554 chars at 10:00:47.
- What Core received (log "watch …"): 6 min 2 events (1 tool.started), 10 min 1 started, 12 min 1 event,
  13 min 2 events; 0 searches all along. The two web_search calls were refused by the guard in pre_tool_call,
  so Hermes never emitted tool.started for them (expected). The helper's 3 searches + 2 web_extract run in the
  child session and never reach the parent run's stream (inline delegation), so Typhoon sees at most the
  delegate_task call and its completion.
- Hypotheses: (a) the 12-min event is tool.completed of delegate_task (preview None), not subagent.complete,
  so Typhoon never got the helper summary and counted only read_file = "one page"; (b) "VT" comes from a
  truncated preview (Hermes build_tool_preview of delegate_task/read_file), Typhoon read it as a search.
- Can't verify or fix now: Core keeps the events only in memory; adding a log of the checkpoint input needs
  a Core restart, which is not allowed while the session runs (check-learning-before-restart).
- Effect seen 10:27: the steer reached Hermes after its 20-min turn (msg 13) and Hermes called delegate_task a
  SECOND time with the same goal (msg 14) instead of writing notes from the 2 pages it had already read.
  Wrong checkpoint -> repeated helper work -> lost time.
- 10:20 checkpoint 2: on_track false again ("searches not focused", "used non-tier A/B source" = networklessons,
  which IS on the list as tier B) -> steer "search Cisco docs, avoid generic VTP guides". Delivered 10:36;
  Hermes (reasoning): "Need another site maybe developer.cisco.com. Let's delegate again." -> 3rd delegate_task.
  The 2nd helper (10:27) had returned the same Cisco + networklessons pages and the same facts.
- Pattern = loop: checkpoint sees "no notes" -> says search more -> Hermes delegates again -> 20 min later
  still no notes -> checkpoint says search more. Typhoon's checkpoint never sees the pages' content (only
  event lines), so "no notes yet" always reads as "searching wrong".
- Not fixed now (needs a Core change + restart while the session runs). See report.
- 10:44 first note refused by the guard (correct): src was two cisco.com pages = one site. Hermes had opened
  networklessons VTP itself at 10:07, so the fix was one line away.
- 10:40 checkpoint 3 (on_track false, "repeated searches", "reading irrelevant content") steered "search for …";
  it reached Hermes at 10:48 together with the refusal, and Hermes followed the steer: web_search again (10:49)
  instead of re-citing networklessons. Third wrong steer in a row.

## Fix prepared for F3 (not deployed: Core restart waits for the session to end)
- supervisor.rs event_lines: delegate_task's tool.completed becomes "helper done (… pages it opened count as read):"
  with 600 chars (Hermes sends ≤500), was "done delegate_task:" cut to 160. subagent.start reads "preview" too.
- helper_running: also true between delegate_task tool.started and tool.completed (no subagent.* events here).
- checkpoint_prompt: helper pages count as opened; do not advise searching again when the helper found pages
  from two sites; with pages but no note, advise writing notes; every list site is allowed (tier A or B).
- Test the_helper_result_reaches_the_checkpoint_without_subagent_events; noras-core 196 pass.

## F4 10:54 Hermes compacted its context (65,536 tokens) and lost the page texts
- Cause: the 67,900-char Cisco read + 16,202-char networklessons extract + three helper results + a 22,333-char
  search result (F2) filled the window in 75 min.
- Compaction kept the request and the recent turns, but replaced the old tool results with one-line stubs
  ("[read_file] … (67,900 chars)", "[web_extract] https://networklessons.com/… (16,202 chars)"), and its summary
  says "Goal: None", "Completed: skill_view" only. Hermes no longer has the page text it must copy facts from.
- Guard side is fine: state.db keeps the originals (active=0, compacted rows), and session_fetched_text does not
  filter on active, so the pages still count as read for citations and the topic check.

## F5 11:10 vtp-transparent-mode ended: HermesTimeout 5400 s, 0 notes (3rd failure of this sub-topic)
- Timeline (90 min): 10 min finding how to call delegate_task (F1) · 3 helper runs (09:50, 10:27, 10:36) for the
  same 2 pages (F3 steers) · 1 note at 10:44 refused, src two cisco pages (correct) · 10:49 search (steer) ·
  10:54 compaction (F4) · 11:01 search packetlife · 11:10 re-reading the cached Cisco page at offset 2000 -> stopped.
- Hermes did 13 model turns in 90 min (~7 min each); the 3 helper runs + re-reads used ~6 of them.
- 4th checkpoint (11:00) delivered at 11:10 just before the stop.
- Next: access-ports-config started 11:10:24.

## F6 11:38 guard bug: a URL at the end of a sentence kept its full stop
- access-ports-config note 1: "...Cisco: https://www.cisco.com/.../swvlan.html. NetworkLessons: https://..." ->
  refused "source …/swvlan.html. was not actually read in this session". The helper DID open swvlan.html
  (its result in the session). The URL regex (settings.rs `URL`, [^\s,;)\]>"']+) took the "." as part of the path,
  so url_key "…swvlan.html." matched no read page.
- Fixed in code: URL may not end with . : ! ? (dots inside a path stay). Test tests/vlan_run_20261205.rs; all
  memory-guard tests pass. NOT deployed: needs hooks revoke + restart hermes = after the session.
- Also seen: the note's last line was "src: Cisco page, NetworkLessons page" (no URLs there); the guard reads URLs
  anywhere in the note, so that alone does not refuse it.
- F3 again on topic 2: checkpoint 1 (11:30) "stop scanning files, search" while Hermes was reading the helper's
  cached pages with grep + 200-line reads (the efficient way). Delivered 11:40 with the F6 refusal; Hermes
  followed the steer and searched (11:40) instead of re-citing swvlan.html without the dot.
- 11:58 checkpoint 2 of topic 2 (steered 11:50) -> Hermes searched again (web_search) instead of noting from the read pages.

## F7 12:08 note refused "4094 not in the pages this note cites" — guard right, Hermes misattributed
- The note quoted "Step 4 | switchport access vlan vlan-id | Assigns the port to a VLAN. Valid VLAN IDs are 1 to 4094."
  as "From Cisco CLI reference" and cited cli3.html (command reference). That sentence is in the configuration
  guide (swvlan.html, which the helper read), not in cli3. The full cli3 page has 4094 only once, in the
  spanning-tree "vlan-id range" row. So the refusal is correct: the value must come from a cited page.
- Improvement idea (not built): when a value is missing, name a page read in this session that has it
  ("4094 is in …/swvlan.html you read; cite that page"), so Hermes fixes the citation instead of searching.

## Deploy 12:45–12:48 (session closed 12:40:06, busy 0)
- Core rebuilt (F3 fix), core + discord-bot up, healthy.
- Guard 2e8ac278 -> 26286c7a (F6). Backup work/memory-guard.before-20261205-1250. `hermes hooks revoke /opt/noras-hooks/memory-guard`
  (the path is required), restart hermes, hooks doctor healthy.
- Report for the Admin: work/vlan-run-20261205/report-th.md

## 13:30–13:45 all remaining F fixed + deployed (user: "แก้ทุก F ตอนนี้")
- F1: learning prompt gives the exact call delegate_task(tasks=[{"goal": ...}]) (no toolsets argument); guard
  delegation_toolset_problem: no toolsets = fine, a non-web toolset still refused; hook messages updated.
- F2/F4: prompt + skill: search_files first, read_file <= 200 lines; guard cache_read_problem refuses read_file under
  the web cache without limit or > 200 lines in learning sessions.
- F7: cited text also takes the full cached page of each cited page that was opened (topic_page_text); refusal
  adds value_hint (read page that has the missing values, or "leave it out").
- Window message "01:00-05:00" -> "00:00-05:00 or the approved make-up".
- Skill noras-learning-policy 1.7.0 (bind mount, live). Guard f4e75643 (backup memory-guard.before-20261205-1335),
  hooks doctor healthy; live hook test: delegate_task without toolsets passes, toolsets ["terminal"] refused.
- Tests: memory-guard all pass (vlan_run_20261205: 4), tests/delegation.rs updated to the new rule; noras-core 196.
