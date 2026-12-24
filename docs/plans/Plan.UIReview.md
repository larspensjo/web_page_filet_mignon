# Plan: act on the desktop UI review

**Status: revision 3 (2026-12-23). Phase 0 done. Phase 1 done (wording approved by Lars and connection check passed 2026-12-23). Phase 2 done (look approved by Lars 2026-12-23). Phase 3 done (look approved and Run button A chosen by Lars 2026-12-23). Phase 4 done (look approved by Lars 2026-12-23). Phase 5 done (look approved by Lars 2026-12-24). Plan complete.**
Revision 2 was written from `main` at `34cb7fc`. Revision 1 was written at `900d737`; three
Plan.NewsCoverage commits came in between
(its planning documents; a private per-source link record, with a new activity-record effect in
core; kept morning archives with a report script). They do not touch `frontend/` or the desktop
view model. In core they add to `effect.rs`, `lib.rs`, `update/pipeline_run.rs`,
`update/tests/mod.rs` and `state/ingest.rs`, all of which this plan also touches or cites; every
file:line below was re-read at `34cb7fc`, and the Rust test baseline is re-recorded (see "Tests,
counts and tooling").
The sources include the 12 December review and screenshot, reviewed at `3b6f79b`. Phase 5 deleted
`docs/UIReview.md` and `docs/visual_design/UIReview-960x720.png`. Both files remain in git history.
Other sources include the design brief of 2026-12-22 with its blindspot-pass section, Lars's answers of
2026-12-22 ("plan the UI review"; "You decide" on recommendation A for the archive meter), the
Codex review of revision 1, and Claude's settlement of revision 1's four open questions (cheap to
change; Lars can overturn any). Where the code differs from the review or the brief, "Verified
facts" says so and the plan follows the code.

Planning only. No phase starts without its own go. Changes stay uncommitted unless committing is
authorized. Commit headlines follow `Plan.UIReview Phase N: ...`.

Terms:

- **Results list**: the job list in `Results` mode, built from `signal_candidate_rows`
  (`frontend/src/components/JobList.tsx:82-123`, `:222-236`).
- **exclusion**: a manual choice in the reading pane that keeps a story's event out of the scored
  selection; settled lifetime in DecisionLog 2026-12-22 "A manual exclusion lasts until the
  checkpoint moves". It ends when a checkpoint change is successfully saved, by a morning
  publication, a desktop export with "Move the checkpoint" ticked, or a manual checkpoint change.
  Saving an export file does not end it.
- **scored count** / **full count**: the two left-out counts the archive dialog receives. The scored
  count covers articles at or above the threshold whose key is excluded (the scored selection's own
  removals). The full count covers documents in the pinned full-mode list that contain an excluded
  article at any score (see XL3).
- **scored selection** / **full mode**: the archive dialog's two export modes (checkbox "Use
  signal-candidate selection" on or off).
- **wait** / **content failure**: a scoring attempt that failed for a reason outside the article
  (connection, system, rate limit, quota, refused key, a halted run) versus one that failed because
  of the article or the model's answer for it. Same split as Plan.HonestOutcomes (SF1), widened to
  the run-level stops for display only (see "Settled by Claude").
- **render harness**: a second, test-only frontend entry that renders the real `App` against
  checked-in fixtures with a fake Tauri bridge, plus a Node script that drives the installed
  Microsoft Edge headless over it (Phase 0).
- **combined workspace scenario**: an expanded run with a full activity feed, a populated and
  truncated list that also shows the undated note, and a selected article with a long headline. It
  is the worst case for the height left to the workspace (Phases 2 and 4).
- **by-eye verdict**: Lars looks at the renders and says whether they are right. Only Lars gives it.
- **the seven timing tests**: the six tests in `crates/harvester_ui_bridge/tests/host_drain_cost.rs`
  and `driver_flushes_the_trailing_snapshot_without_another_message`
  (`crates/harvester_ui_bridge/src/driver.rs:845`).

## Goal

The reader can trust what the desktop screen says, keep the article in view during a run, and read
every important text at WCAG 2.2 AA contrast. After this plan:

- the exclusion control and the Archive dialog describe exactly what an exclusion does and does not
  do, without changing what it does (item 1);
- a score that does not exist is never shown as a number: Results rows read "Scoring…",
  "Not scored yet – retries next run" or "Scoring failed", and the reader shows why (item 2);
- expanded run details take only the height the window can spare; Run, Stop and the collapse
  control, the selected headline and at least one list row stay visible at 960×720 and 1280×800
  (item 3);
- every count in the status area and the Archive dialog says what it counts and claims only what
  core can confirm; the archive meter shows the picked count without a target (Lars's answer), and
  user-facing text says "articles", not "jobs" (item 4);
- the reader's title has the full width, metadata wraps between items, and tags beyond three sit
  behind a keyboard-accessible "+N more" (item 5);
- normal, hover, focus and selected states reach 4.5:1 for text and 3:1 for focus rings,
  selection edges and input borders, through new tokens that keep the warm palette and the
  identity colours (item 6);
- Run alone has the strongest fill, Archive looks secondary and visibly disabled during a run, the
  active scope is underlined, warning red is kept for failures and Stop, the list scrolls under a
  compact heading, and scrollbars are native dark ones that respect high contrast (polish);
- both dialogs follow the W3C modal dialog pattern (item 7).

Kept, from the review's strengths: the two-pane layout, aligned headlines and dates, the repeated
headline in the reader, warm surfaces, generous line spacing, the Key Points heading, and the source
link to the original.

Done: every item fixed and checked as the review's "Check" describes, `VisualDesignSpec.md` and
`tokens.css` updated together, and `docs/UIReview.md` plus its screenshot deleted.

## Verified facts (2026-12-22, re-read from `34cb7fc`; the review was at `3b6f79b`)

### Item 1: exclusion wording against the export rules

- The control reads "Exclude from archive" / "Excluded from archive" with `aria-pressed`
  (`frontend/src/components/ReadingPane.tsx:119-137`; the review cited `:125`). It is shown only
  for a candidate row with a non-empty `signal_key` (`frontend/src/App.tsx:161-167`).
- Full mode ignores exclusions: `full_archive_selection` folds identical content only
  (`crates/harvester_core/src/state/signal_candidate_access.rs:199-233`, unchanged since the review).
- **A scored-selection count cannot predict full-mode membership.** A row is marked excluded
  before the threshold test (`crates/harvester_core/src/state/view_builder.rs:524-535`), so
  articles below the threshold can carry exclusions too; and full mode folds identical content, so
  two excluded articles with the same clean text are one exported document. A count of excluded
  above-threshold articles can therefore say 2 where full mode exports one document that contains
  them, and 0 where full mode exports an excluded below-threshold article. Any full-mode claim must
  be derived from the full-mode pin itself (XL3).
- The dialog default comes from `compute_dialog_default`
  (`crates/harvester_core/src/signal_candidate.rs:781-797`; the review cited `:725`). A settled,
  empty selection gives `OffEmpty` whether the threshold or exclusions emptied it, and the dialog
  then says "No candidates above threshold (N scored). Exporting the full triage set."
  (`frontend/src/components/ArchiveModal.tsx:68-72`). The dialog payload has no field that could
  tell the two causes apart (`crates/harvester_ui_bridge/src/driver.rs:30-45`).
- **"N scored" counts failures.** `handle_archive_clicked` builds `signal_candidate_scoring_done`
  from the saved scores plus the session's failed attempts and `signal_candidate_scoring_total` as
  the larger of that and the enqueued count (`crates/harvester_core/src/update/archive.rs:97-102`);
  the `OffEmpty` text prints the total. `compute_dialog_default` also returns `OffEmpty` when every
  attempt failed (no saved score, at least one failure, nothing in flight, empty selection). The
  successful count exists in core as `saved_signal_count` (window, actionable, current-key score;
  `signal_candidate_access.rs:128-134`, read at `archive.rs:58`), but it does not reach the dialog.
- The morning run always exports the scored selection with exclusions applied and has no
  full-corpus fallback (`crates/harvester_core/src/update/archive.rs:280-333`), so an exclusion
  always holds for the morning; on the desktop it holds only in scored-selection mode.
- Since the review, exclusion lifetime changed (Plan.ExclusionsAndUrlCase Phase 2, DecisionLog
  2026-12-22): an exclusion ends only when a checkpoint change is successfully saved, by any path.
  Those paths are every morning publication, a desktop export with the checkpoint box ticked (once
  its checkpoint write succeeds, including a recovered write), and a manual checkpoint change once
  saved. A failed export, a failed checkpoint write and an export without a checkpoint move keep
  it (`crates/harvester_core/src/update/tests/exclusion_tests.rs:115-229`). The dialog's
  checkpoint box starts unticked (`ArchiveModal.tsx:92`), so saving an export file does not end
  an exclusion by default. The review's core finding (full mode can export an excluded story) is
  unchanged.
- The dialog's morning statement "The morning brief is not affected: its next archive starts at …
  or later." (`ArchiveModal.tsx:18-19`; quoted in `docs/visual_design/VisualDesignSpec.md:218-219`
  and `docs/Architecture.md:247-253`) is about the morning window start. It sits next to the
  checkbox whose successful checkpoint save ends every exclusion, and the morning run shares those
  exclusions (`output/.signal_candidate_overrides.ron`).
- Exclusions remove only articles carrying the named canonical key; excluding a representative
  promotes the next eligible member (`docs/Architecture.md:834-835`), so a related story with a
  different key can still be picked.

### Item 2: failed scores shown as a poor rating

- Core already distinguishes the states: `SignalCandidateRowState::{Scoring, Scored, Failed {
  reason }}` (`crates/harvester_core/src/view_model.rs:71-76`), set in `build_signal_candidate_rows`
  (`crates/harvester_core/src/state/view_builder.rs:429-569`; the review cited `:452`). Scoring and
  failed rows carry placeholder `score: 0`, `ScoreBand::Low`, `SourceTier::Tier3`.
- `SignalCandidateState::Failed { reason }` is matched exhaustively outside the row builder too:
  in `display_signal_states` (`signal_candidate_access.rs:156-158`) and in the scoring stage's
  activity outcome (`crates/harvester_core/src/update/pipeline_run.rs:681-689`, the pattern at
  `:683`), so a new class field reaches both.
- The frontend ignores `state_label`: `CandidateRow` always renders the score badge, the tier and the
  band (`JobList.tsx:82-123`). Confirmed as reviewed.
- **The wait/content split does not reach the view.** `SignalCandidateState::Failed { reason:
  String }` (`crates/harvester_core/src/signal_candidate.rs:18-23`) is set from every non-success
  kind through `fail(url, reason)` (`crates/harvester_core/src/update/signal_candidate.rs:83-139`),
  from halts and unavailable AI through `fail_all_pending`
  (`crates/harvester_core/src/update/model_dispatch.rs:24-48`), and from a missing input snapshot
  (`model_dispatch.rs:78-82`). So item 2's three-state display needs a new class in core and a new
  IPC value (the brief's open question: yes, a new field is needed).
- A saved current-key result wins over a session failure in the display
  (`signal_candidate_access.rs:136-164`), so a row never shows "failed" once a score exists.
- The reading pane receives no candidate for a failed or scoring row, because `App.tsx:161-167`
  requires a non-empty `signal_key`; the failure reason is therefore nowhere in the reader today.
  The activity feed already shows `Failed: <reason>` for these (`RunSurface.tsx:191-197`), so
  showing the reason in the reader adds no new exposure.
- The desktop retries every failed score on the next run (`SignalCandidateSession::enqueue` accepts
  a `Failed` state, `signal_candidate.rs:174-196`; DecisionLog 2026-09-27 "Failed articles are
  retried on the next run"), content failures included.

### Item 3: expanded run details displace the workspace

- `.run-surface` is `flex: 0 0 auto` (`frontend/src/styles/workspace.css:28-35`) inside a
  `100vh` column (`frontend/src/styles/base.css:35-41`), so it never shrinks; `.workspace` has
  `min-height: 0` and absorbs the loss (`workspace.css:1-8`).
- The activity list has its own scroll at `calc(24px * 6)` = 144 px (`workspace.css:342-345`); the
  stage table does not scroll. Two nested scroll regions, not one.
- Expansion is frontend session state, persists between runs, and the probe page starts expanded
  (`RunSurface.tsx:288-300`, `App.tsx:238-243`; DecisionLog 2026-10-18). The probe measures frames,
  slow frames and acknowledgement latency (`frontend/src/ipc/useProbe.ts`), so capping the probe
  page's run area would paint less and weaken its gate.

### Item 4: the status area

- The "19935 articles" of the review is the Run idle line `Idle · {job_count} articles · {n} ready
  to archive` (`RunSurface.tsx:361-364`); `job_count` is `self.jobs.len()`
  (`view_builder.rs:130`), which includes this session's failed, cancelled, queued and in-flight
  downloads. Restored jobs are all recorded successful downloads
  (`crates/harvester_core/src/state/job_access.rs:159-186`).
- **A recorded successful download does not prove that the article file exists.**
  `job_without_article_stays_hidden_survives_restart_and_blocks_redownload`
  (`crates/harvester_io/src/host_bootstrap.rs:1054-1100`) restores a successful job whose article
  file is missing; it survives restart, blocks a re-download and counts in the undated note
  (`:1088-1091`). Core can confirm "a download was recorded as successful", not "the article is
  saved" or "an archive window will export it".
- The meter label is `{selected} / {target} articles` with a bar (`frontend/src/components/StatusMeters.tsx:56-110`);
  the target is `ARCHIVE_ARTICLE_TARGET = 150` (`view_model.rs:13`), also used by the IPC probe's
  synthetic view (`crates/harvester_ui_bridge/src/probe.rs:149-155`) and pinned by
  `crates/harvester_ui_bridge/src/snapshot.rs:267-290`.
- The list has no count of its own unless truncated ("Showing X of Y jobs.", `JobList.tsx:211-215`).
- **The undated note counts more than undated articles.** `hidden_without_fetch_time` counts every
  job without `fetched_utc` in the two time-based lists when their time reference is known
  (`view_builder.rs:270-280`); new jobs start without a fetch time
  (`crates/harvester_core/src/state/ingest.rs:296`), so queued, in-flight and failed downloads are
  counted too. A failed download has no article file and is never archived, and even a recorded
  successful download may have lost its file (above). The brief's draft ("hidden from the time
  lists but still archived") therefore cannot be promised from job state. The plan narrows the
  count to recorded successful downloads and drops the archive claim (settled 2026-12-22, see
  "Settled by Claude").
- User-facing "job" wording: heading "Jobs", legend "Job list mode", placeholder and label "Search
  jobs", "Loading jobs…", "No jobs yet.", "No jobs since checkpoint.", "Showing X of Y jobs.", the
  undated note (`JobList.tsx:125-221`), and "Selected job …" visibility texts
  (`frontend/src/components/jobPresentation.ts:44-57`).
- The view has 26 top-level fields, pinned by `snapshot.rs:266`; `docs/Architecture.md:911-913` still
  says 20 and a "five-field" meter. Stale; corrected in Phase 1.

### Item 5: reader metadata

- Title and source link share a column with a `document-meta` column beside it that holds the
  retry marker, the exclusion button, tokens and date as pills (`ReadingPane.tsx:157-194`,
  `workspace.css:600-617`); `document-header` is `justify-content: space-between`, so the right
  column squeezes the title. The annotation band renders every tag (`ReadingPane.tsx:101-117`).
  Confirmed as reviewed (the review cited `workspace.css:588`; now `:600`).

### Item 6: contrast (recomputed from the tokens at `34cb7fc`, unchanged since `900d737`)

The review's five ratios reproduce exactly (3.70, 3.39, 2.98, 1.81, 2.80). The review missed
these, all normal text below 4.5:1 (disabled controls excluded):

| Text and background | Ratio | Where |
|---|---:|---|
| Text Tertiary `#87867f` on Surface Raised `#30302e` | 3.62 | dialog notes and fact labels (`frontend/src/styles/chrome.css:188-204`), reader empty state and visibility note |
| Accent Hover `#d97757` on Surface Raised | 4.24 | dialog warning notes (`chrome.css:206-208`) |
| Accent Warning `#b53333` on Surface `#1e1e1c` | 2.77 | failed stage counts, warning notice lines (`workspace.css:213-226`, `:297-299`) |
| Accent Warning on Base Dark `#141413` | 3.06 | key-status warning, quota meter warning, failed export notice (`chrome.css:31-33`, `:59-61`, `:137-139`) |
| Accent Warning on Surface Raised | 2.19 | pressed exclusion toggle (`chrome.css:281-284`) |
| Accent Warning on Surface Overlay `#3d3d3a` | 1.81 | "Excluded" pill (`chrome.css:286-288`) |
| Text Disabled `#5e5d59` on Surface | 2.53 | pending stage names, statuses and counts (`.stage-row--muted`, `workspace.css:291-294`): informational text, not disabled controls |
| Text Disabled on Surface Raised | 2.00 | unavailable link and image markers in the summary (`workspace.css:678-680`; the reading pane is Surface Raised, `:23-24`): informational text |

Non-text: the focus ring is a 1 px `#c96442` box-shadow (`frontend/src/styles/tokens.css:16,20`):
3.39:1 on Surface Raised, 2.80:1 on a hovered row, and the same colour as a primary button's fill,
so a focused Run button barely changes. Box-shadow rings disappear in forced-colors mode. Input
borders are Border Default on Surface (1.26:1). Dialog inputs sit on Surface Raised (the dialog,
`chrome.css:155-162`) with a Base Dark fill (`:219-223`); the search box sits on Surface with a
Base Dark fill (`workspace.css:18-19`, `:421`). Revision 1's draft input border `#6b6a64` reached
3.08:1 on Surface but only 2.44:1 on Surface Raised, so it would have failed in both dialogs;
CT1 replaces it.

The identity SVGs use only `#1e1e1c`, `#b0aea5`, `#faf9f5` and `#c96442`
(`assets/identity/source/harvester-mark.svg`, `harvester-icon.svg`); no plan change touches these
hexes.

### Item 7: dialog focus

- `Modal` is a `div role="dialog" aria-modal="true"` over a backdrop div; it focuses the first
  `input, textarea, button, [tabindex]` and restores `document.activeElement` captured at mount
  (`frontend/src/components/Modal.tsx:14-51`). Nothing makes the background inert.
- The Archive dialog opens from an asynchronous UI command; the Archive button is disabled while
  "Opening…" (`App.tsx:149-160`, `:209-220`), so focus is usually on `<body>` when `Modal` mounts
  and is restored there. After a submit the export disables Archive (`archive_enabled` is false
  while an export is in flight, `view_builder.rs:153-155`).
- Escape is handled twice: by `Modal`'s `onKeyDown` (with `stopPropagation`) and by a window
  listener in `App.tsx:83-111`. That listener also clears a non-empty search on Escape, and its
  shortcut guard (`if (modalOpen) return;`) sits after the Escape branch, so only `Modal`'s
  `stopPropagation` keeps a dialog's Escape from reaching the search. A native `<dialog>` fires
  `keydown` before `cancel`, so dropping that `onKeyDown` without guarding the listener would let
  one Escape close the dialog and clear the search.
- Export and Cancel leave differently: `Modal`'s `onClose` is `cancel`, which dispatches
  `CancelArchiveDialog`; Export dispatches `SubmitArchiveDialog` and calls the bare `onClose`
  (`ArchiveModal.tsx:107-125`). The snapshot that disables Archive after Export arrives
  asynchronously, so at the moment the dialog closes Archive is usually still enabled.
- **jsdom 30.0.1 does not implement `showModal` or `close`**
  (`frontend/node_modules/jsdom/lib/jsdom/living/nodes/HTMLDialogElement-impl.js` is an empty
  class). WebView2 (Chromium) does. So jsdom tests need a minimal polyfill, and the real
  top-layer and inert behaviour is checked in Edge (Phase 0's harness).

### Polish

- Every `button` defaults to the accent fill with Text Primary (`base.css:18-34`); the header
  "Archive…" button has no disabled style, so it keeps the orange fill while disabled during a run
  (`App.tsx:209-220`). `archive_disabled_reason` is set only for withheld runtime state
  (`view_builder.rs:156`), so a disabled Archive during a run gives no reason.
- The active scope uses the accent fill (`workspace.css:408-411`); the selected job row too
  (`:474-476`).
- `priorityClass` gives P4 and P5 the same warning fill (`jobPresentation.ts:16-18`,
  `workspace.css:503-505`).
- The job pane scrolls as a whole (`workspace.css:10-21`), so the scope buttons and search scroll
  away. At 960 px the pane is about 326 px wide inside its padding and the heading plus three
  scope buttons wrap, putting Results on a second line.
- No `color-scheme` is set (`base.css`), so WebView2 draws light scrollbars.

### Tests, counts and tooling

- Rust baseline **R0** at `73bfcaa` was 1,994 passed, 0 failed, 1 ignored in the workspace
  run without the seven timing tests.
- Frontend baseline **F0** at `73bfcaa` was 195 passed with `npm run check`.
- Snapshot and channel-2 fixtures are reducer-generated (`crates/harvester_ui_bridge/src/fixtures.rs`;
  DecisionLog 2026-09-11) and checked by `checked_in_snapshot_fixtures_match_core_projection` and
  `checked_in_ui_command_fixtures_match_core_effects` (`fixtures.rs:1092-1129`). The frontend
  imports them through the `@fixtures` alias (`frontend/vite.config.ts:8-12`).
- **Every snapshot fixture carries generation 1** (`fixtures.rs:151`, `.with_generation(1)`), and
  `useSnapshot` applies a snapshot only when its generation is greater than the last applied one
  (`frontend/src/ipc/useSnapshot.ts:41`). Replaying fixtures as they are would silently drop every
  snapshot after the first.
- The reader shows "changed" instead of the summary when the `fetch_body` answer's `content_hash`
  differs from the selected job's body reference (`frontend/src/ipc/body.ts:34-37`).
- The frontend pins the snapshot shape in `App.test.tsx:139-180` (26 top-level fields, schema 22,
  the five meter keys), beside the bridge's `snapshot.rs:266-290`.
- Microsoft Edge is installed (`C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`,
  version 159). **Node 26.15.0 is installed**, so the CDP driver can use Node's built-in
  `WebSocket` (Node 22 or later) without a dependency.
- `biome.json` checks only `src/**`, `*.json` and `*.ts` (`frontend/biome.json:5`); a script under
  `frontend/scripts/` needs adding there. `.local/` is git-ignored (`.gitignore:41`).

## Requirements

### Verification harness (VH): Phase 0

- **VH1** Reducer-generated scenario fixtures, named for what they show: a Results list with a
  scoring row, a system-failure row, a content-failure row, a real score of 0, a selected row and an
  excluded row; a selected article with a 150-character title, 12 tags, a summary, tokens, a fetch
  date and a candidate; an active run with every stage (at least one still pending, so muted stage
  rows render) and a full activity feed (50 entries) and a key-status line, with an article
  selected; an expanded run with exactly two activity entries; an excluded selection with an
  extracted link and the dialog closed; a run notice with an enabled Dismiss button; a run
  sequence from one reducer state (run 1 active, then idle, then run 2 active, each
  a separate fixture); the combined workspace scenario (the active run with the full feed, a
  time-scoped list with at least 401 jobs in scope so the list is truncated at 400 rows, recorded
  downloads without a fetch date so the undated note shows, and the 150-character title selected);
  an idle corpus whose recorded downloads include undated ones and whose meter is Scored with a
  nonzero count; three archive-dialog commands: the only eligible story excluded (`OffEmpty`), two
  candidates of which one is excluded (`OnAllSettled`), and every scoring attempt failed
  (`OffEmpty` with no successful score). No hand-written payloads.
- **VH2** A render harness entry (`frontend/render.html`, `frontend/src/render/`) that renders the
  real `App` with a fake `@tauri-apps/api` bridge serving one scenario chosen by query string. It is
  built only in a separate Vite mode into `.local/render/site/`; `npm run build` and the Tauri
  bundle never contain it (DecisionLog 2026-09-04 "Desktop window serves built local assets only").
  The fake stamps every snapshot it serves or emits with the next value of one page-local,
  strictly increasing generation counter, never the fixture's own generation. It answers
  `fetch_body` with the `content_hash` of the body reference that carries the requested key in the
  snapshot currently served, so the reader shows the summary, not its "changed" message.
  The page pins the clock shortly after the reducer fixture time and gives the disabled Archive
  opener two animation frames before the channel-2 reply. A scenario may be a replay sequence,
  an ordered list of fixtures, each with a DOM expectation that proves the step rendered.
- **VH3** A dependency-free Node script (`frontend/scripts/render-ui.mjs`, `npm run render`) that
  builds the harness, serves it on `127.0.0.1` with `node:http`, starts the installed Edge headless
  with its own profile under `.local/render/edge-profile/` and background networking off, drives it
  over CDP with the built-in `WebSocket`, takes screenshots at 960×720 and 1280×800 CSS pixels
  (device scale 1), runs named check groups in the page, writes `report.json` and the PNGs to the
  chosen folder under `.local/render/`, stops only the Edge process it started, removes its run
  profile after shutdown, and exits non-zero when an enforced group fails or has no record.
  A check with no findings fails its group record. The browser path is found in the standard locations or
  `HARVESTER_RENDER_BROWSER`. It never downloads a browser and never installs anything.
- **VH4** Check groups, each named for the behaviour and marked enforced or report-only in one table
  in the script: run area keeps the workspace visible; reader metadata wraps between items; scope
  controls stay in reach; text contrast in normal, hover, focus and selected states, with input
  borders; dialog focus stays inside. Phase 0 adds them all report-only; the phase that fixes a
  behaviour enforces its group, and a group once enforced stays enforced in every later phase's
  render run.
- **VH5** A pure WCAG contrast function (`frontend/src/styles/contrast.ts`) with unit tests that
  reproduce the review's ratios.

### Exclusion wording (XL): Phase 1

- **XL1** The reading-pane control states the effect, not a mechanism, using the drafts in
  "Wording drafts". Its explanation is visible text tied to the control with `aria-describedby`,
  not a tooltip only.
- **XL2** Excluding, putting back and the stored behaviour do not change: same intent
  (`ToggleSignalCandidateExclusion` with `signal_key`), same lifetime (DecisionLog 2026-12-22),
  same selection rules.
- **XL3** The archive dialog payload carries four counts, each computed when the dialog pins its
  selections and stored with that pin, so none can disagree with the membership the export will
  use:
  - `signal_candidate_excluded_count` (the scored count): window articles, actionable, with a
    current-key score at or above the threshold, whose canonical key is excluded at the active
    prompt version. It describes the scored selection only.
  - `full_archive_excluded_count` (the full count): documents in the pinned full-mode list whose
    representative or any identical-content follower has a current-key score, at any score, whose
    key is excluded at the active prompt version. It is derived from the full-mode pin, so it
    counts exported documents, not exclusions.
  - `signal_candidate_scored_count`: window articles, actionable, with a current-key score (the
    successful attempts; the same population as `saved_signal_count`).
  - `signal_candidate_failed_count`: actionable window articles with no current-key score
    whose session scoring state is Failed, in either failure class.
- **XL4** The dialog names the export mode in its checkbox and submit button, and says, before
  confirming, whether left-out articles are in the export. In scored-selection mode it states the
  scored count as left out. In full mode it says that the full export ignores "Left out of next
  brief" and states the full count; with a full count of 0 it adds no note. When the selection is
  empty because of exclusions, it says so. OffEmpty uses the window's successful and failed counts
  to describe why the scored selection is empty. OffEmpty and OffDisabled name the full archive
  and its size when it has articles.
- **XL5** The morning statement next to the checkpoint checkbox no longer says "not affected"; it
  keeps its lower-bound meaning for the morning start and adds that every left-out choice ends
  once the moved checkpoint is saved (not when the export file is saved), and that exporting
  without ticking the box keeps them.
- **XL6** Results rows show "Left out" using neutral styling. "Put back" is also neutral.

### Score states (SS): Phase 1

- **SS1** `SignalCandidateState::Failed` carries a class, Wait or Content. Wait: `SystemFailure`,
  `RateLimited`, `QuotaExhausted`, `AccessRefused`, every `fail_all_pending` cause (halt, AI
  unavailable, processing failure, refused result store) and a missing input snapshot. Content:
  `ValidationFailed`, `Failed`, and a `Success` whose output fails validation.
- **SS2** `SignalCandidateRowState` gains `Waiting { reason, retries_next_run }`; `Failed { reason }` means a content
  failure only. Results sort: selection outcomes as today, then Scoring, Waiting, Failed. Waiting
  promises a retry only for a completed download eligible for loading and scoring in the current
  checkpoint window under the current configuration.
- **SS3** The Results list shows no number, tier or band for Scoring, Waiting or Failed rows; it
  shows the state text instead. A completed score of 0 shows "0". Only Failed uses the warning
  treatment; Scoring and Waiting are neutral.
- **SS4** Each Results row's accessible name includes its state (drafts below).
- **SS5** Selecting a Scoring, Waiting or Failed row shows the state and, for Waiting and Failed,
  the reason in the reading pane. The exclusion control appears only when a scored key exists.
- **SS6** Known gap, out of scope: articles that wait or failed in a morning run do not appear in the
  desktop Results list, because those states live only in the desktop session.

### Status counts (SC): Phase 1

- **SC1** The archive meter shows the picked count with its token estimate and hints, and no target
  or bar (Lars, 2026-12-22, recommendation A). `ArchiveMeterView.target` and
  `ARCHIVE_ARTICLE_TARGET` are removed. The selected count, backlog and status rules of DecisionLog
  2026-10-07 and 2026-10-12 are otherwise unchanged.
- **SC2** Hint texts stay, except two clearer equivalents (wording settled 2026-12-22 as drafts
  for Lars to judge in the renders): "Not scored yet" becomes "No scored articles yet" and
  "None selected yet" becomes "None picked yet". "Loading saved results…", "Saved results
  unavailable" and the backlog words stay. Loading or unavailable results show a dash in place
  of the picked count, and the idle line omits that count.
- **SC3** The view gains `downloaded_article_count`: jobs whose download is recorded as
  successful, which is all core can confirm (a recorded download's file can be missing). The Run
  idle line uses it, labelled as downloaded articles, and the meter's picked count; it never calls
  `job_count` "articles" and never claims the articles are saved or archived. `job_count` stays for
  the "no articles yet" empty state.
- **SC4** `hidden_without_fetch_time` counts only recorded successful downloads without a fetch
  time, still independent of scope. The note says they have no fetch date, so time-based lists
  leave them out. It makes no claim about archive membership, because job state cannot confirm the
  article file or what an archive window will export.
  Both time-based lists report the same count regardless of search text, and the count stays zero
  in Results or when the time reference is unknown.
- **SC5** The list heading reads "Articles" with the list's own count; every user-facing "job" in
  the frontend becomes "article". Internal names and intents do not change.
- **SC6** `archive_disabled_reason` also explains a disabled Archive while a run is working or
  stopping and while an export is running. Withheld runtime state keeps precedence.
- **SC7** One schema bump for SS, XL3 (all four counts), SC1, SC3 and SC4: desktop IPC 22 → 23
  (`frontend/src/ipc/schemaVersion.ts` and `crates/harvester_ui_bridge/src/ipc.rs` together),
  fixtures regenerated, the frontend schema pins in `App.test.tsx:139-180` rewritten in place,
  one IPC probe run.

### Run details (RD): Phase 2

- **RD1** The compact default and the session-lasting expanded choice stay (DecisionLog 2026-10-18).
  Collapsed notices take their natural height, including at 960×520.
- **RD2** The run surface keeps its header row (Run heading, glance or disclosure, Run, Process
  unfinished, Stop) outside any scroll region. Notices and expanded details share one scroll region
  below it, labelled "Run details" and keyboard-scrollable. Disappearing focus returns to the Run
  heading. Newly shown runtime-state and AI warnings scroll into view without moving focus.
- **RD3** While details are expanded, the workspace keeps 22rem and the Run details region takes
  between 6rem and `--run-details-max-height`, including notices. At 960×720 and larger, the selected
  headline and at least one list row stay fully visible without scrolling the document, including
  after a second run starts. This covers the combined workspace scenario and Results rows with
  long themes. Results rows have up to three themes, truncate long themes, and give the extra count
  in a neutral pill with an accessible description. Below 960×720 the document may scroll.
- **RD4** The IPC probe page starts expanded and keeps the uncapped Run panel and the original
  144 px activity-list scroller, so its gate measures the same layout as before.

### Contrast and polish (CT): Phase 3

- **CT1** New tokens, drafts (the contrast test is the gate, the renders the by-eye check):
  `--text-on-accent: #141413` (4.73:1 on `#c96442`, 5.90:1 on hover), `--accent-text: #e08a6c`
  (5.05:1 on Surface Raised), `--accent-text-hover: #ec9f82` (6.20:1), `--text-warning: #f29488`
  (4.86:1 on Surface Overlay, 5.90:1 on Surface Raised), `--selection-fill: #402c24` (Text Primary
  12.4:1, Text Secondary 5.89:1), `--priority-top-fill: #5a372a` (Text Primary 9.9:1),
  `--border-control: #807f79` (3.29:1 on Surface Raised, where the dialog inputs sit; 4.16:1 on
  Surface, where the search box sits; 4.59:1 against the inputs' Base Dark fill). Revision 1's
  `#6b6a64` failed on Surface Raised (2.44:1). `--ring-focus` changes value to `#e08a6c` and the
  ring becomes a 2 px outline (3:1 or more on every surface it meets, and it survives forced
  colours). No accent, surface or identity hex changes.
- **CT2** Usage rules: primary fills use Text on Accent; links and accent-coloured text use Accent
  Text; Text Tertiary only on Base Dark and Surface (5.04 and 4.57), Text Secondary on Raised and
  Overlay; warning-coloured text uses Text Warning; Accent Warning stays a fill and border colour.
  Text Disabled is only for disabled controls (WCAG 1.4.3 exempts them). Muted informational text
  uses the tertiary or secondary rule above: pending stage names, statuses and counts become Text
  Tertiary on Surface (4.57:1, still quieter than active rows in Text Secondary), and the
  unavailable link and image markers become Text Secondary on Surface Raised. Placeholders follow
  the same rule.
- **CT3** `tokens.test.ts` checks every documented text pair at 4.5:1 and every documented
  non-text pair (focus ring, selection edge, input border on Surface, Surface Raised and Base
  Dark) at 3:1, and the token map against `tokens.css`, `tokenValues.ts` and the spec tables. The
  pairs are the combinations actually rendered, including muted stage rows, the unavailable
  markers and the dialog's input border, not only the review's five.
- **PL1** Run alone keeps the accent fill. The header Archive button is a secondary outlined button
  with a visible disabled state and a reason in its title. The active scope is underlined, not
  filled. The selected job row uses Selection Fill with a 3 px Accent Primary leading edge.
- **PL2** P5 uses Priority Top Fill, P4 a neutral badge with an accent ring, P1-P3 neutral; labels
  unchanged. Warning red marks only failures and Stop: the "Failed" pill becomes Text Primary on
  Accent Warning; "Left out" and the pressed exclusion control are neutral.
- **PL3** `color-scheme: dark` for native dark scrollbars; no custom scrollbar colours. A
  `forced-colors: active` block keeps the selected row, active scope and focus visible with system
  colours.

### Reader and list layout (RM): Phase 4

- **RM1** The title spans the reader's width. Below it, one metadata row: source link · fetched
  date · tokens, wrapping only between items. Below that, the actions (retry marker, exclusion
  control and its note), each kept whole.
- **RM2** The annotation band shows priority, category and the first three tags, then a "+N more"
  button (`aria-expanded`, `aria-controls`) that reveals every tag and becomes "Show fewer".
- **RM3** The job pane's heading (title and count), scope buttons, search and hints stay fixed; only
  the list scrolls, in its own region, so no sticky element can hide a focused row (WCAG 2.4.11).
  At 960 px the three scope buttons share one row. The fixed block must not consume RD3's budget:
  in the combined workspace scenario at 960×720 and 1280×800 with run details expanded, the list's
  scroll region still shows at least one full row, and the run-area check stays enforced.

### Dialog focus (DF): Phase 5

- **DF1** `Modal` renders a native `<dialog>` opened with `showModal()`: top layer, inert
  background, `::backdrop` replacing the backdrop div. Escape arrives as `cancel`, which the
  component turns into its `onClose`; Escape is handled once.
- **DF2** Tab and Shift+Tab wrap inside the dialog between the first and last enabled focusable
  elements, so behaviour does not depend on the host having browser chrome; disabled actions are
  skipped.
- **DF3** Each dialog gets an explicit opener: Archive's is the Archive button; Add URLs' is the
  element focused when it opened, or the Add URLs button if that was `<body>`. Close by Cancel,
  Close or Escape returns focus to the opener if it is still connected and enabled; otherwise it
  goes to the fallback: the selected list row if rendered, else the list heading
  (`tabIndex={-1}`).
- **DF4** Export is a dismissal, not a cancellation. `Modal` reports how it closed (cancelled or
  submitted). An Archive submit sends focus straight to the fallback without checking the Archive
  button, because the snapshot that disables Archive arrives later and the button would otherwise
  take focus and then lose it to `<body>`. A submit never dispatches `CancelArchiveDialog`, and
  closing the native dialog after a submit (its `close` event) is not treated as a cancel.
- **DF5** The channel-2 contract is unchanged: cancel still dispatches `CancelArchiveDialog` once.
- **DF6** While any dialog is open, the window key handler in `App` ignores every key, Escape
  included, so one Escape closes the dialog and leaves a non-empty search untouched; the next
  Escape, with no dialog open, clears the search as today.

## Wording drafts (every new or changed label; all drafts, Lars sees them in renders)

Settled 2026-12-22 (Claude; cheap to change): the drafts stand as written, "brief" for the meter
and the exclusion control and "archive" for the file the dialog writes. Lars judges them in the
Phase 1 renders, and any change there is a text edit. The exclusion texts follow the settled
lifetime exactly: a left-out choice ends when the checkpoint successfully moves (a morning
publication, a desktop export with the checkpoint box ticked, or a manual checkpoint change), never
when an export file is saved.

Item 1, reading pane:

| Where | Today | Draft |
|---|---|---|
| Control, not left out | Exclude from archive | **Leave out of next brief** |
| State, left out | Excluded from archive | **Left out of next brief** (text) with a button **Put back** |
| Note, left out (`aria-describedby`) | – | **Lasts until the checkpoint moves: when a morning archive is published, a desktop export moves it, or you change it by hand. A related story can still be picked instead.** |
| Results pill | Excluded | **Left out** |

Item 1, archive dialog (S = scored selection exclusions, F = full archive exclusions,
N = successful scores, K = failed articles; see XL3). Omit the full-archive sentence when its
count is zero.

| Where | Today | Draft |
|---|---|---|
| Mode checkbox | Use signal-candidate selection | **Export only the scored selection** |
| Selected count and full archive facts | 1 candidates selected; (1 articles) | **1 candidate selected (threshold + dedup)** and **(1 article)** |
| Submit, scored mode | Export 5 articles | **Export 5 selected articles** / **Export 1 selected article** |
| Submit, full mode | Export 12 articles | **Export full archive (12 articles)** / **Export full archive (1 article)** |
| Note, scored mode, S > 0 | – | **The scored selection skips 2 articles above the threshold that you left out.** (singular: **The scored selection skips 1 article above the threshold that you left out.**) |
| Note, full mode, F > 0 | – | **The full export ignores "Left out of next brief": 1 exported article contains a story you left out.** (plural: **3 exported articles contain stories you left out.**) |
| Note, full mode, F = 0 | – | (no note) |
| `OffEmpty`, S > 0 | No candidates above threshold (N scored). Exporting the full triage set. | **The scored selection is empty because you left out every article above the threshold (2). Exporting the full archive instead (12 articles).** + the full-mode note when F > 0 |
| `OffEmpty`, S = 0, N > 0 | (same) | **No scored article reached the threshold (N scored). Exporting the full archive instead (12 articles).** |
| `OffEmpty`, S = 0, N = 0, K > 0 | (same) | **No article in this export has a score: scoring failed for 3. Exporting the full archive instead (12 articles).** Use **for 1.** in the singular. |
| `OffEmpty`, S = 0, N = 0, K = 0 | (same) | **No article in this export has a score. Exporting the full archive instead (12 articles).** |
| `OffDisabled` | No candidates settled yet | **No article has been scored yet. Exporting the full archive (12 articles).** |
| Morning statement, confirmed start | The morning brief is not affected: its next archive starts at X or later. | **Ticking the box does not change where the morning brief starts: its next archive starts at X or later. If you tick it, every "Left out of next brief" choice ends once the moved checkpoint is saved; without it they stay.** |
| Morning statement, no morning archive yet | No morning archive has been made yet. … may move where it starts. | (unchanged) **+ If you tick it, every "Left out of next brief" choice ends once the moved checkpoint is saved; without it they stay.** |

Item 2:

| Where | Draft |
|---|---|
| Results row, in flight | **Scoring…** (neutral) |
| Results row, wait | **Not scored yet – retries next run** if eligible, otherwise **Not scored** (neutral) |
| Results row, content failure | **Scoring failed** (warning pill) |
| Row accessible names | **"<title>, score 72, high, tier 1, selected"**; **"<title>, scoring"**; **"<title>, not scored yet, retries next run"** or **"<title>, not scored"**; **"<title>, scoring failed"**; **"<title>, score 64, mid, tier 2, left out of next brief"** |
| Reader, scoring | **Scoring…** |
| Reader, wait | **Not scored yet – retries next run. Last attempt: <reason>** if eligible, otherwise **Not scored. Last attempt: <reason>** |
| Reader, content failure | **Scoring failed: <reason>** |

Item 4:

| Where | Today | Draft |
|---|---|---|
| Meter label | 0 / 150 articles (+ bar) | **42 picked for the next brief** (no bar), or **Picked for the next brief: –** while loading or unavailable |
| Meter hints | Not scored yet; None selected yet | **No scored articles yet**; **None picked yet** (others unchanged) |
| Run idle line | Idle · 19935 articles · 0 ready to archive | **Idle · 19,935 downloaded articles · 42 picked for the next brief**. Use **1 downloaded article** in the singular. Omit the picked part while loading or unavailable. |
| List heading | Jobs | **Articles** with **37 in this list** (Results: same) |
| Search | Search jobs | **Search articles** |
| Mode legend (hidden) | Job list mode | **Article list** |
| Truncated hint | Showing 400 of 512 jobs. | **Showing the newest 400 of 512.** |
| Undated note | 13 jobs are hidden because their fetch time is missing. | **13 downloaded articles have no fetch date, so time-based lists leave them out.** / **1 downloaded article has no fetch date, so time-based lists leave it out.** |
| Empty states | Loading jobs… / No jobs yet. / No jobs since checkpoint. | **Loading articles…** / **No articles yet.** / **Nothing since the checkpoint.** |
| Reader visibility | Selected job is outside this list's scope. (and three others) | **This article is not in this list.** / **This article does not match the search.** / **This article is beyond the newest rows shown.** / **This article is in this list.** |
| Archive title, run working | (none) | **Archive is available when the run has finished.** |
| Archive title, export running | (none) | **An archive export is already running.** |

Item 5: **+9 more** (accessible name **Show 9 more tags**), **Show fewer**. Item 3: region name
**Run details**. Item 7: no new visible text.

## Design

### Phase 0: verification harness

Fixtures are new named entries in `named_snapshots()` and `named_ui_commands()`, built through the
reducer as today; the meter status table at `fixtures.rs:115-139` gains their expected statuses.
The full feed reuses the run-progress seeding pattern of `host_drain_cost.rs:305-376` through public
messages. The run sequence comes from one reducer state taken through run 1, its finish and the
start of run 2, captured at each step. The combined workspace scenario adds 401 or more in-scope
jobs (so the list emits 400 rows and the truncation hint shows) and recorded downloads without a
fetch time. The harness entry imports the fixture JSON, sets up a fake bridge, and renders `App`
unchanged. The fake bridge has four parts:

- `invoke("get_snapshot")` serves the scenario's current fixture.
- `fetch_body` returns a fixed Markdown body with a Key Points list. Its `content_hash` is looked
  up by body key in the snapshot currently served, because `useBody` shows "changed" on a mismatch
  (`frontend/src/ipc/body.ts:34-37`).
- `dispatch_intent` is recorded on `window`.
- `listen` keeps its callbacks, so the page can emit the next snapshot of a replay or a channel-2
  command.

Every snapshot leaving the fake gets the next value of a page-local counter as its `generation`
(1, 2, 3 …), because the fixtures all carry generation 1 and `useSnapshot` drops non-increasing
generations. A replay step is applied only after the previous step's DOM expectation has been
met, and a step whose expectation is not met within a timeout fails the check that uses it. `vite.config.ts` becomes a function
of the mode: in `render` mode it aliases `@tauri-apps/api/core` and `@tauri-apps/api/event` to the
fake, uses `render.html` as input and writes to `../.local/render/site`. Check groups run in the
page (`window.__renderChecks`), so the Node script only navigates, sizes, presses keys
(`Input.dispatchKeyEvent`), forces pseudo-states (`CSS.forcePseudoState`), emulates
`forced-colors` (`Emulation.setEmulatedMedia`) and captures PNGs. Colour reading resolves
`getComputedStyle` values in `rgb()` and `color(srgb …)` forms and walks ancestors for the effective
background.

### Phase 1: core-backed truthfulness (items 1, 2 and 4; schema 23)

- Core: `ScoringFailureClass { Wait, Content }` on `SignalCandidateState::Failed`; `fail` and
  `fail_all_pending` take it; the mapping lives in one function beside `handle_completed` and is
  tested as a table over every `LlmResultKind`. The exhaustive `Failed { reason }` matches in
  `display_signal_states` (`signal_candidate_access.rs:156`) and the scoring activity outcome
  (`update/pipeline_run.rs:683`) take the new field; the activity feed keeps its `Failed: <reason>`
  text for both classes. `SignalCandidateRowState::Waiting { reason, retries_next_run }` and the sort rank.
- Core, dialog counts: when `pin_archive_selection` pins the two selections at `ArchiveClicked`
  (`archive.rs:36`), it also stores the four counts. The scored count comes from
  `SignalCandidateSelection::compute`, which already knows which keys it removed. The full count
  walks the pinned `FullArchiveSelection` (ordered URLs and their identical-content followers) and
  tests each article's current-key score against the exclusions at the active prompt version. The
  scored-article count is `saved_signal_count` at the same moment. The failed count filters the
  current actionable window to failed rows without a current score. `handle_dialog_ready`
  (`crates/harvester_core/src/update/archive.rs:120-161`) reads all four from the pin into
  `Effect::ShowArchiveDialog`. So `Effect::OpenArchiveDialog`, `Msg::ArchiveDialogReady` and the
  I/O round trip (`crates/harvester_io/src/effect_runner/dispatch.rs`) stay unchanged. The
  existing `signal_candidate_scoring_done`/`_total` stay for the unchanged `OffPartial` progress
  text ("Scoring in progress (done/total)"), which reports finished attempts, not scores; no other
  text uses them.
- Core, view: `ArchiveMeterView` loses `target`; `AppViewModel` gains `downloaded_article_count`
  (jobs with a recorded `Success` outcome); the undated count filters to the same jobs inside the
  existing pass at `view_builder.rs:270-280`. `downloaded_article_count` is one pass over `jobs`;
  if the timing tests show a cost, it becomes a reducer-maintained count instead.
  `archive_disabled_reason` adds the run and export reasons.
- Bridge: `ArchiveDialogRequest` gains the four counts; `IPC_SCHEMA_VERSION` 23; the probe's
  synthetic view drops `target` and includes a few Waiting rows in the populated-results case;
  fixtures regenerated.
- Frontend: types and schema version; `ReadingPane` exclusion control, note and state section;
  `App` passes the selected candidate row even without a `signal_key`; `ArchiveModal` texts;
  `JobList` row states, accessible names, heading, count, hints; `StatusMeters` without bar;
  `RunSurface` idle line; `jobPresentation` visibility texts. Numbers use
  `Intl.NumberFormat("en-GB")`.

### Phase 2: run details within the window

`main` stays a 100vh column. During expansion, the Run surface can shrink and its header
keeps its natural height. The named `section.run-body` takes overflow, with a 6rem minimum
and a `--run-details-max-height` cap. The workspace uses the `--workspace-min-height`
reserve during expansion. The Run panel never shrinks below its header plus that
minimum, so in shorter windows the document scrolls. Collapsed notices flow at their natural height. A new
runtime-state or AI warning scrolls the expanded region to its top while focus stays
where it was. When the focused disclosure, Dismiss button, or scroll region disappears,
the Run heading takes focus. The heading is outside the tab order and accepts no run action.

The expanded region's 31rem cap (496 px) follows the old layout: six stage rows at
45 px plus five 1 px dividers, a 16 px gap before the table, a 16 px gap and 16 px
padding before Activity plus a 1 px divider, a 16.8 px heading with a 12 px gap,
and up to 144 px for the feed. That gives about 497 px. The feed scrolls with the stages
and notices. On the probe page `data-layout="uncapped"` retains the previous layout and the
144 px feed scroller.

The minimum is sized from the combined workspace scenario. Revision 1's 14rem draft leaves about
174 px inside the list pane after its padding and borders. The heading, scope controls, search box,
truncation hint and the two-line undated note can use all of that before a row appears, so 14rem
is known to be too small. The phase measures the fixed content above the first row in that
scenario at 960×720 (pane about 326 px wide), adds one full row and a small margin, and rounds up
to a rem value. The 22rem reserve (352 px) left 144 px for Run details at 960×720 in the
measured fixture and 111 px when the page header wrapped to three lines. The run-area gate
requires at least 96 px for expanded details. In Results, the first three theme pills use
ellipses when needed, and a neutral count pill describes how many more themes the row has.

### Phase 3: contrast tokens and colour polish

Tokens land in `tokens.css`, `tokenValues.ts`, the spec tables and `tokens.test.ts` together. The
test gains `contrastPairs`: each entry names a foreground token, a background token or mix, the
minimum, and the selector it covers; the spec lists the same pairs. `base.css` gets the primary
button text, `color-scheme: dark`, the focus outline and the forced-colors block; component
stylesheets switch to the new tokens. `priorityClass` returns `priority-top`, `priority-high` or
`priority-normal`. The pairs table also covers the stage and notice warning lines, the key-status
warning, the quota warning, the export notice states, dialog notes and placeholders, the muted
(pending) stage names, statuses and counts on Surface, the unavailable link and image markers on
Surface Raised, and the input border against Surface, Surface Raised and Base Dark. Each
`.stage-row--muted` text rule and `.unavailable-link`/`.unavailable-image` move off Text Disabled;
disabled buttons and disabled dialog checkboxes keep it.

### Phase 4: reader metadata and list heading

`ReadingPane` header becomes three rows (title; metadata; actions), dates and tokens as plain
metadata text instead of pills, each item `white-space: nowrap` inside a wrapping flex row. Tag
overflow is local component state (resets when the selected job changes). `JobList` becomes a
column: a fixed heading block and a `.job-list-scroll` region that alone scrolls; the scope
fieldset moves to its own row under the heading. The fixed block now includes the count and the
scope row on its own line, so it is taller than before. Phase 4 re-measures the combined workspace
scenario, and if the scroll region no longer shows a full row it either raises
`--workspace-min-height` (spec and token test together) or tightens the block, for example by
placing the hints in one line. The choice is reported to Lars with the renders.

### Phase 5: modal dialogs

`Modal` takes `opener`, `fallbackFocus` and `onClose(reason)` with reason `"cancel"` or
`"submit"`. It calls `showModal()` in a layout effect, `close()` on unmount, handles `cancel`
(prevent default, call `onClose("cancel")`) and a Tab keydown wrap over `dialog.querySelectorAll`
of enabled focusables. The `close` event it causes itself on unmount is ignored. On `"cancel"`
focus goes to the opener when it is connected and enabled, else to the fallback. On `"submit"`
the Archive dialog sends focus straight to the fallback (its export disables Archive a snapshot
later). Add URLs stays open on submit and focuses the URL field. If the browser closes the dialog
on its own, the native `close` event resolves it as a cancellation. `ArchiveModal` dispatches
`CancelArchiveDialog` for `"cancel"` and `SubmitArchiveDialog` for Export. `App` holds refs for the Archive and Add
URLs buttons and the fallback, records the focused element when Add URLs opens, drops the modal
branches of its window Escape handler, and moves its `modalOpen` guard ahead of the Escape branch,
so the handler ignores every key while a dialog is open. `frontend/src/test/setup.ts` adds a minimal
`showModal`/`close` polyfill when jsdom lacks them (sets and clears `open`, fires `close`); jsdom
tests cover the component logic, the harness's dialog-focus group covers the browser behaviour.

## Settled by Claude (open to challenge, cheap to change)

- **"Articles", not "jobs"**, in every user-facing frontend string (brief). Internal identifiers,
  intents and IPC field names stay.
- **Phase order.** Item 4 moves into Phase 1 with items 1 and 2, because all three need the one
  schema bump and the meter's target removal forces the meter's frontend change in the same
  commit. Item 3 follows as Phase 2; contrast tokens (Phase 3) come before the layout polish that
  uses them (Phase 4); dialogs last.
- **Wait includes run-level stops.** Rate limits, quota, a refused key, a halt and unavailable AI
  use the neutral Waiting state, as do connection and system failures. Waiting rows advertise a retry
  only while eligible for another run under the current window and configuration.
- **"Scoring failed" claims nothing about retries,** because the desktop also retries content
  failures; the wait text alone mentions the next run.
- **A downloaded-article count instead of relabelling the job count** (SC3), since the schema
  bump is already happening; `job_count` keeps its meaning for the empty state. It counts recorded
  successful downloads and is labelled as such, because core cannot confirm the article file.
- **The undated note counts recorded downloads with no fetch date and promises nothing about
  archives** (SC4; settled 2026-12-22, replacing revision 1's "saved articles … archive windows
  keep them", which job state cannot support). An archive-membership claim would need confirmed
  corpus metadata, which the view does not have.
- **"Brief" against "archive"**: the drafts stand (settled 2026-12-22); Lars judges them in the
  Phase 1 renders.
- **The left-out and scored counts come from the dialog pin,** read when the dialog is shown, so
  the I/O round trip and its many test sites are untouched. The full count is derived from the
  full-mode pin because the scored count cannot predict full-mode membership; the scored-article
  count replaces the attempt total in the `OffEmpty` text because the total includes failures.
- **The Run button's look: A by default, B rendered for comparison** (settled 2026-12-22). A is
  dark text `#141413` on the unchanged orange (4.73:1), as the review suggested. B is light text on
  a new darker fill `#a9502f` (5.14:1). Phase 3 ships A and renders B through a render-only
  override; Lars picks by eye, and choosing B is a token change in that phase.
- **A Decision Log entry for the contrast rule** (settled 2026-12-22): yes, drafted under "Entry
  for Phase 3"; Lars approves its exact text when Phase 3 starts.
- **A changed Archive-disabled reason in core, not text in the page,** following DecisionLog
  2026-12-18 ("say why on each control").
- **Focus ring colour.** `--ring-focus` takes the lighter accent text value (`#e08a6c`) and becomes a
  2 px outline; it is not an identity colour, so the brief's "add tokens, do not change accent
  hexes" still holds for every accent and identity hex.
- **Input borders** get `--border-control` (WCAG 1.4.11), although the review did not list them.
- **The job list scrolls in its own region** instead of under a sticky heading, so a focused row
  can never be hidden (WCAG 2.4.11) and no scroll padding is needed.
- **Native `<dialog>` plus an explicit Tab wrap**: native for inertness, top layer and Escape;
  the wrap so Tab never leaves the dialog in a host without browser chrome.
- **The render harness is test tooling**: a second Vite entry built only in render mode into
  `.local/`, never part of `npm run build` output or the Tauri bundle.

## Decisions from Lars

1. **Plan the UI review.** Settled 2026-12-22 ("plan the UI review").
2. **Archive meter: keep the selected count, drop the 150 target and its bar** (recommendation A,
   Lars: "You decide", 2026-12-22). It reads roughly "42 picked for the next brief"; the Run idle
   line uses the same count; hint texts stay unless the relabel needs clearer equivalents; the
   tokens secondary text stays.
3. **Settled elsewhere and not changed here:** exclusion lifetime (DecisionLog 2026-12-22 "A manual
   exclusion lasts until the checkpoint moves"); export population, default selection and fallbacks
   (DecisionLog 2026-09-20, 2026-10-03, 2026-10-07).
4. **Decision Log entries**, drafts below. Each text is approved by Lars when its phase starts and
   written only with its phase.

### Entry for Phase 1

> **2026-12-23 - The archive meter shows the picked count without a target**
> Decision: The archive meter at the top of the desktop window shows how many articles are picked for the next brief, with no target and no progress bar. Never present that count as progress toward a fixed number.
> Context: Each morning run restarts the count, and the number of days between morning runs varies, so a goal of 150 no longer means anything.
> Consequences: Refines 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target" and 2026-10-12 "The live archive meter shows the recomputed selection count"; how articles are picked and counted is unchanged.

### Entry for Phase 2

> **2026-12-23 - Expanded run details never push the article out of the window**
> Decision: Expanded run details use only the height the window can spare and scroll inside it, with Run, Stop and the collapse control always in view. Never let run details hide the selected headline or every row of the article list at 960×720 or larger.
> Context: With a full activity feed, no part of the article list or the article was visible at the default window size.
> Consequences: Refines 2026-10-18 "Desktop run progress is a compact glance by default"; the details still start collapsed.

### Entry for Phase 3 (approved)

> ## 2026-12-23 - Desktop text is always readable against its background
> Decision: Enabled desktop text reaches a contrast of at least 4.5:1 against its background in normal, hover, focus and selected states; focus rings, selection edges and input borders reach at least 3:1. Never use the disabled text colour for information, and never change an identity colour to reach these ratios.
> Context: Selected rows, links, tags, failure marks and hints were at 1.8:1 to 3.7:1. The limits are those of the accessibility standard WCAG 2.2 AA.
> Consequences: The identity colours of 2026-09-15 stay as they are.

## Phases

Lars decided on 2026-12-23 that UI phases use the `plan/ui-review` branch in
`C:\Users\larsp\src\harvester-ui-wt`. Run Rust commands from that worktree and `npm` commands from
its `frontend/` directory. The regular repository stays on `main` for the morning brief, which
builds there and requires a clean code tree. Codex works offline, reads git state, and leaves
changes uncommitted. Claude pre-warms the cargo cache, confirms `frontend/node_modules` is present,
and handles Edge and any authorized IPC probe outside Codex's sandbox.

**Rust checks** (phases that change Rust): `cargo build` (while a plain batch holds the executable:
`cargo build --workspace --exclude harvester_batch`), the named tests, `cargo clippy --all-targets
-- -D warnings`, `cargo clippy -p harvester_ui --all-targets -- -D warnings` (core and bridge
changes reach that host), `cargo fmt` then `cargo fmt --check`, and `git diff --check`. Fixture
regeneration (PowerShell): `$env:UPDATE_UI_FIXTURES='1'; cargo test -p harvester_ui_bridge --lib
fixtures; Remove-Item Env:UPDATE_UI_FIXTURES`, then the same test without the variable must pass.
Before the commit, Claude runs the full workspace without the seven timing tests:

```powershell
cargo test --workspace -- --skip view_build_compare_and_project_stay_within_the_drain_budget --skip search_driven_view_rebuild_stays_within_the_drain_budget --skip production_scale_included_window_view_cost --skip production_scale_loaded_triaging_view_cost --skip production_scale_loaded_complete_view_cost --skip production_scale_article_completion_reducer_stays_within_budget --skip driver_flushes_the_trailing_snapshot_without_another_message
```

and, when the phase touches view building, the seven via `cargo test -p harvester_ui_bridge` once
the machine has been quiet for a minute (ask the Orchestrator for the window).

**Frontend checks** (every phase that changes `frontend/`): `npm run check` (tsc, biome, vitest),
`npm run build`, `npm run fmt` and then `npm run check` again if formatting changed anything.

**Renders** (every phase that changes what Lars sees; Claude, outside the sandbox):
`npm run render -- --out ..\.local\render\<phase-name>`; Claude shows the PNGs at 960×720 and
1280×800 to Lars with `report.json`'s enforced and report-only results, and waits for his by-eye
verdict before the commit.

**Counts.** Before Phase 0, Claude recorded R0 (1,994 passed, 0 failed, 1 ignored without the
seven timing tests) and F0 (195 passed with `npm run check`) at `73bfcaa`. Each phase ends at no
less than the previous phase's final count plus its new tests, in both suites. A test is rewritten in place,
never deleted, unless the behaviour it pins is removed by this plan; every removed or renamed test
is listed in the phase's verification note and audited.

### Phase 0: renders and fixtures for every review scenario (VH1-VH5)

Files: `crates/harvester_ui_bridge/src/fixtures.rs`, new JSON under
`crates/harvester_ui_bridge/fixtures/{snapshots,ui_commands}/`, `frontend/render.html`,
`frontend/src/render/{main.tsx,fakeTauri.ts,checks.ts,scenarios.ts}`,
`frontend/scripts/render-ui.mjs`, `frontend/vite.config.ts`, `frontend/package.json` (script
`render`, no new dependency), `frontend/biome.json` (`scripts/**`),
`frontend/src/styles/contrast.ts` and its test, `frontend/src/App.test.tsx` (new fixtures in
`reviewFixtures`).

Behaviour: none visible in the desktop.

Tests:

- `review_fixtures_cover_the_ui_review_scenarios` (bridge lib): each new fixture has the property
  it exists for (state mix and a completed 0 in Results; title length and 12 tags; 50 activity
  entries, an active run and at least one pending stage; the run sequence's run IDs differ and
  its middle step is idle; the combined scenario is truncated, has a nonzero undated count and the
  long title selected; dialog defaults `OffEmpty` and `OnAllSettled` with one excluded key in the
  reducer state that produced them, and `OffEmpty` with failures and no saved score).
- Existing `checked_in_*_fixtures_match_*` cover the JSON; the meter status table gains the new
  names.
- `contrast ratio reproduces the review` (vitest): `#faf9f5`/`#c96442` 3.70, `#141413`/`#c96442`
  4.73, `#c96442`/`#30302e` 3.39, `#87867f`/`#3d3d3a` 2.98, `#b53333`/`#3d3d3a` 1.81,
  `#5e5d59`/`#141413` 2.80, and the two found since: `#6b6a64`/`#30302e` 2.44, `#5e5d59`/`#1e1e1c`
  2.53 (two decimals).
- `fake bridge serves the chosen scenario and records intents` (vitest).
- `fake bridge stamps strictly increasing generations` (vitest): a replay of three fixtures that
  all carry generation 1 reaches `App` as 1, 2, 3, and each step's DOM expectation is met (run 1
  active and its details expanded by one click; the idle line; run 2 active with the details still
  expanded without another click).
  Planted fault: pass the fixture's own generation through; the test fails at the second step.
- `fake bridge answers bodies with the served content hash` (vitest): for every scenario with a
  selected article, the reader shows the Key Points heading and never the "changed" message.
  Planted fault: answer with a constant hash; the test fails.
- App renders each new snapshot fixture without error (`reviewFixtures`).

Checks: Rust checks (bridge only; no view-building change), frontend checks. Claude outside the
sandbox: the first render run into `.local\render\baseline` (Node 26.15.0 is installed, so no
version gate is needed). Claude compares the baseline with
the review screenshot in git history and the review's visible pane measurements, excluding
workspace padding (about 68 px with two entries at 960×720, 0 px with a full feed at 960×720,
96 px with a full feed at 1280×800). The report-only groups should reproduce the review's
failures, including archive focus return in all three archive scenarios at both sizes.

Timing tests: not needed (no view-building change). IPC probe: no (schema unchanged). By-eye
verdict: not needed; Lars may look at the baseline.

Counts: Rust ≥ R0 + new; frontend ≥ F0 + new.

Docs: `docs/Architecture.md` (one paragraph beside the desktop fixture and probe description: the
render harness, its build mode, and that it never ships). No DecisionLog entry (tooling). EngineeringDiary: implementation entry (render harness, CDP without
dependencies).

### Phase 1: exclusions, scores and counts say what is true (XL1-XL6, SS1-SS6, SC1-SC7)

Files: core `signal_candidate.rs`, `update/signal_candidate.rs`, `update/model_dispatch.rs`,
`update/archive.rs`, `update/pipeline_run.rs` (the exhaustive `Failed { reason }` match at `:683`
takes the class), `state/signal_candidate_access.rs`, `state/view_builder.rs`,
`state/archive_meter.rs`, `view_model.rs`, `effect.rs` (`ShowArchiveDialog`), `lib.rs`; tests in
`state/tests/`, `update/tests/` and `signal_candidate.rs`; bridge `driver.rs`, `ipc.rs`,
`probe.rs`, `snapshot.rs`, `fixtures.rs` and regenerated fixtures; frontend `ipc/types.ts`,
`ipc/schemaVersion.ts`, `App.tsx`, `App.test.tsx` (the schema pins at `:139-180`: 27 fields,
schema 23, four meter keys), `components/{ReadingPane,ArchiveModal,JobList,StatusMeters,RunSurface}.tsx`,
`components/jobPresentation.ts`, `styles/{workspace,chrome}.css` (only what the new texts need)
and their tests.

Behaviour: the drafts in "Wording drafts" for items 1, 2 and 4.

Tests (Rust; each must fail before the change unless marked):

- `scoring_failure_class_table` (core): every non-success `LlmResultKind`, a `Success` with invalid
  JSON, `fail_all_pending` and the missing-snapshot path map to Wait or Content as SS1 says.
- `results_rows_carry_scoring_waiting_and_failed_states` (core view): one row of each, in SS2's
  order, after the selection outcomes.
- `saved_score_replaces_a_session_failure_row` (core view). Passes before; pins the display rule.
- `archive_dialog_counts_left_out_articles_per_mode` (core), each case giving default, scored
  count S and full count F:
  - the only eligible story excluded → `OffEmpty`, S 1, F 1;
  - two candidates, one excluded → `OnAllSettled`, S 1, F 1;
  - an excluded key below the threshold → S 0, F 1 (a zero scored count beside an excluded
    article that full mode exports);
  - two excluded above-threshold articles with identical clean text → S 2, F 1 (one exported
    document);
  - an excluded key at an older prompt version → S 0, F 0.
- `archive_dialog_scored_count_ignores_failed_attempts` (core): saved scores plus failures give a
  scored count equal to the saved scores only; every attempt failed with nothing in flight →
  `OffEmpty` with scored count 0, while `signal_candidate_scoring_total` is nonzero (pins why the
  total must not be shown as "scored").
- `dialog_counts_come_from_the_dialog_pin` (core): a toggle or a newly saved score between
  `ArchiveClicked` and `ArchiveDialogReady` changes none of the four counts shown.
- `archive_dialog_failed_count_follows_the_checkpoint_and_current_scores`: a later score
  supersedes a failure, and moving past the article removes the failure from the dialog count
  even while the session failure total still remembers it.
- `waiting_row_only_promises_a_retry_inside_the_current_scoring_window`: the same Waiting row
  stops promising a retry after the checkpoint moves past its article.
- `meter_has_no_target` (bridge `snapshot.rs`, rewritten in place): the meter's keys are
  `selected_count`, `token_estimate`, `unsettled_count`, `status`; top-level keys 27 with
  `downloaded_article_count`.
- `downloaded_article_count_counts_recorded_successful_downloads` (core view): restored jobs
  (including one whose article file is missing, which still counts: the label claims only a
  recorded download), one failed, one cancelled, one queued.
- `undated_note_counts_recorded_downloads_only` (core view): a queued and a failed job without
  fetch time are not counted; a restored success without fetch time is. The existing assertions
  at `state/tests/mod.rs:1378`, `:1395`, `:1776-1786`, `update/tests/saved_results_tests.rs:833`
  and `harvester_io/src/host_bootstrap.rs:1088-1091` (a restored success with a missing file, still
  1) are kept and adjusted only if their fixtures include jobs without a recorded success (listed
  in the verification note).
- `archive_disabled_reason_explains_run_and_export` (core view), with runtime-state precedence.
- `scoring_activity_keeps_the_failure_reason_for_both_classes` (core, `pipeline_run.rs`): a Wait
  and a Content failure both show `Failed: <reason>` in the activity feed, as today.
- Schema: `ipc.rs` test pins 23 against `schemaVersion.ts`.
- Adapted, assertions unchanged in meaning: every test that builds `ArchiveMeterView` or reads
  `target` (`update/tests/archive_meter_tests.rs:335`), every test calling `fail(url, reason)` or
  matching `Failed { reason }` (`archive_meter_tests.rs:799`, `:935`, `update/tests/mod.rs:151`,
  `state/tests/signal_candidate_tests.rs:18`, `update/model_dispatch_tests.rs:426`, `:476`,
  `:502`, `:515`, and the `s.fail`/`session.fail` unit tests in `signal_candidate.rs:1061-1163`).

Tests (frontend):

- Reading pane: "Leave out of next brief" dispatches the unchanged intent; the left-out state shows
  its note via `aria-describedby` and "Put back"; no control for an unscored row; Scoring, Wait and
  Failed sections with reasons.
- Archive dialog (against the three new channel-2 fixtures and the existing one): checkbox and
  submit labels follow the mode; the scored-mode note uses S; the full-mode note uses F and says
  the full export ignores left-out choices, and is absent when F is 0; `OffEmpty` with exclusions,
  without exclusions (shows N), and without a score (shows K when positive). Exercise both forms
  of each mode-specific note and the singular full-archive label. Test both morning statements, each saying the choices
  end once the moved checkpoint is saved and stay without the box, and neither saying "once the
  export is saved".
- Results rows: no number, tier or band for the three states; a real 0 shows "0"; accessible names
  as drafted; only Failed has the warning class. Test both Waiting labels in the list and reader.
  The Results render scenario also captures the Waiting and Failed articles selected in the reader.
- Meter: label, no `progressbar`, hints, backlog, tokens. Run idle line with grouped digits.
- List: heading, count, search label, empty states, truncated and undated hints, visibility texts.
- Rewritten in place (listed in the note): `App.test.tsx` uses of "Jobs", "Search jobs", "No jobs
  yet.", "No jobs since checkpoint.", the two hidden-note strings, "0 / 150 articles", "Exclude from
  archive" and "Excluded from archive"; the schema pin test at `App.test.tsx:139-180` (27 fields
  with `downloaded_article_count`, schema 23, meter keys without `target`; its title's stale "IPC
  20" becomes the current version); `StatusMeters.test.tsx` "/ 150" assertions;
  `RunSurface.test.tsx:1090` idle line. Removed with the behaviour: the bar-fill assertions in
  `StatusMeters.test.tsx` (`:92-112`), replaced by one test that no progress bar exists.

Planted faults (each must fail the named tests, then be reverted): (1) map `SystemFailure` to
Content; the class table and the Results-state test fail. (2) Render `candidate.score` for a
Failed row; the frontend no-number test fails. (3) Compute the counts from live state at
dialog-ready time; the pin test fails. (4) Count every job in the undated note; the
recorded-downloads test fails. (5) Set the full count equal to the scored count; the per-mode test
fails on the below-threshold and identical-content cases. (6) Print
`signal_candidate_scoring_total` in the `OffEmpty` text; the failure-only dialog test fails. (7) Use the session failed counter in place of the pinned
window count. The checkpoint regression fails. (8) Always set `retries_next_run` to true.
The moved-checkpoint Waiting test fails.

Checks: Rust checks, fixture regeneration, frontend checks. Claude outside the sandbox: the full
workspace run; the seven timing tests in a quiet window (view building changed); **the IPC probe**,
only with Lars's OK and Harvester closed: `npm run build`, then `cargo run -p harvester_ui --
--probe-ipc` from the repository root (about 150 s, needs the display and the GUI lock, writes
`.local/probe/ipc-report.json`, non-zero on a failed gate); renders into `.local\render\truthful-text`
and Lars's by-eye verdict on the wording.

Counts: Rust ≥ Phase 0 final + new; frontend ≥ Phase 0 final + new − 5 (the five runs of the
bar-fill `.each` at `StatusMeters.test.tsx:92-112`, which the one no-progress-bar test replaces
and which is counted among the new tests).

Docs: `VisualDesignSpec.md` (Archive export dialog: both morning statements, the mode texts, the
left-out notes per mode and the `OffEmpty` and `OffDisabled` texts; Lists: Results row states, "Left out";
Status Indicators: meter without target or bar, the two hints; a vocabulary line: user-facing text
says "articles", and counts name what core confirms, such as "downloaded"); `docs/Architecture.md`,
changed together with the spec where it repeats it (`:247-253` the two quoted morning statements,
which repeat the spec's "not affected" text; `:857-872` meter without target, Run idle line count;
`:911-913` field count 27 and a four-field meter; Results row states, and the four dialog counts
next to the dialog pin at `:840-846`, including that the full count comes from the full-mode pin;
the undated count of recorded downloads);
`README.md:218-219` (one phrase: shown in the desktop as "Left out of next brief");
`docs/EngineeringDiary.md` (bug fix: a missing score shown as 0; counts named for something they did
not count, including an attempt total shown as "scored"; lesson: a count from one export mode
cannot describe another mode's membership); DecisionLog entry for Phase 1 once approved.

External testing recommended (Lars, after the commit, in his own desktop session): open Archive with
one story left out and read whether the dialog predicts its presence in each mode (the review's
check); export once without ticking the checkpoint box and confirm the story is still left out.

### Phase 2: run details within the window (RD1-RD4)

Files: `RunSurface.tsx`, `JobList.tsx`, their frontend styles and tests, and the render harness.

Behaviour: RD1-RD4.

Tests (frontend):

- `expanded details share one labelled scroll region`: stage table and activity feed are inside the
  "Run details" region; Run, Stop and the disclosure are outside it.
- `notices scroll with the details`.
- `probe page keeps the uncapped layout` (`data-layout="uncapped"` with `?probe`).
- Existing expansion-persistence tests keep passing unchanged.
- Focus returns to the Run heading when a focused region, disclosure or Dismiss button goes away.
  Enter and Space at the heading do not dispatch a run. Newly shown warnings scroll to the top,
  while ordinary snapshots and unchanged messages preserve the scroll position.
- Results rows with three, four and six themes preserve their accessible name and expose the extra
  count as an accessible description.
- Render group enforced at 960×720 and 1280×800, including:
  - the run sequence: details expanded during run 1, then the idle step, then run 2. Each step
    must be shown to have rendered through its DOM expectation (run state text, and for run 2 the
    second run's feed). Expansion must have persisted without another click, so a dropped snapshot
    fails the check instead of re-measuring run 1;
  - the combined workspace scenario (full feed, truncation hint, undated note, populated list, long
    selected headline);
  - expanded Results with a full feed and six 32-character themes on its first row.

  In every measured step the selected headline and one list row are fully visible, Run, Stop and
  the active disclosure are inside the viewport, and the document does not scroll. Expanded
  details measure at least 96 px. The full feed is also checked against the cap at 1412×1280
  and 1920×1040, and the run-area checks also run at 960×700. At 960×520 the collapsed finished-run notice and Dismiss must be fully visible.

Planted faults: (1) put `max-height` back on `.activity-list` and remove the workspace minimum; the
render group fails at 960×720. (2) Set `--workspace-min-height` to revision 1's 14rem; the combined
scenario fails at 960×720 while the plain run scenario may still pass, which shows the combined
scenario is the one that sizes the minimum.

Checks: frontend checks; renders into `.local\render\run-details` and Lars's by-eye verdict. No Rust
change; no timing tests; no IPC probe (schema unchanged, probe layout unchanged by RD4).

Verification note: The combined workspace budget at 960 × 720, measured in headless
Edge, is 318 px: 246 px from the workspace top to the first row and 72 px for that row (283 px in
all at 1280 × 800). The final reserve is `22rem` (352 px), which leaves 34 px for the pane's lower
padding and rounding. The run-area group passed on all six steps at both sizes. Fault (1) failed
it on all five expanded steps at both sizes. Fault (2) also failed all five: 14rem is too small for
the plain run scenarios too, not only for the combined one.

The first frontend pass had 236 tests across 12 files. The corrections bring the total to 242
across 12 files, up from 233. No tests were removed.
The test “starts expanded with initialDetailsExpanded and still allows collapse” is now named
“starts expanded in probe mode and still allows collapse.” The test “leaves no focusable run
region when idle without notices” is now named “focuses the Run heading when a run ends with
the region focused” and still checks that the idle region has no tab stop.

Final measurements in headless Edge: with a full feed the Run details region is 496 px at
1412 × 1280 (article panes 577 px, as before this phase) and at 1920 × 1040 (337 px), 257 px at
1280 × 800, 144 px at 960 × 720 and 124 px at 960 × 700. It never goes below 96 px; in shorter
windows the page scrolls. The Results row with six long themes needs 331 px of the 352 px reserve
at 960 × 720. The finished-run notice is fully visible at 960 × 520.

Counts: Rust unchanged from Phase 1; frontend ≥ Phase 1 final + new.

Docs: `VisualDesignSpec.md` (Desktop run surface: replace "pushing the panes down" with the capped
region; the workspace minimum in the spacing section, with the measured budget it was sized from);
`docs/Architecture.md:460-467` (capped region,
probe page uncapped); `docs/EngineeringDiary.md` (bug fix); DecisionLog entry for Phase 2 once
approved.

External testing recommended (Lars): expand run details during a real run at the default window
size.

### Phase 3: readable contrast and one strong fill (CT1-CT3, PL1-PL3)

Files: `frontend/src/styles/{tokens,base,workspace,chrome}.css`, `tokenValues.ts`, `tokens.test.ts`,
`contrast.ts`, `components/jobPresentation.ts` and its test, `App.tsx` (Archive button class and
title), the render script's check table (enforce "text contrast").

Behaviour: CT and PL as stated. Run ships as option A, dark text `#141413` on the existing orange
(settled 2026-12-22). The render harness also renders option B, light text on `#a9502f`, through a
render-only stylesheet override; the override never ships. Lars picks by eye from the two renders,
and if he picks B the phase changes the token before its commit.

Tests:

- `tokens.css matches tokenValues and the spec` (existing test, extended to the new tokens).
- `every documented pair meets its minimum` (new): text pairs at 4.5, including muted stage text on
  Surface and the unavailable markers on Surface Raised; ring, selection edge and input border at
  3, the input border against Surface, Surface Raised and Base Dark.
- `informational text never uses Text Disabled` (new): no documented text pair other than the
  disabled-control pairs uses `--text-disabled` as its foreground.
- `priorityClass separates P5, P4 and the rest`.
- `Archive is a secondary action and says why it is disabled` (App).
- Render group enforced: every enabled text element in the review scenarios measures 4.5:1 or more
  in normal, hover (forced), focus (keyboard) and selected states, including pending stage rows in
  the active-run fixture and both dialogs' notes; input borders measure 3:1 against the surface
  around them (the Output file field in the Archive dialog, the URL field in Add URLs, the search
  box); focus outlines 3:1 against the surface they sit on; in emulated forced colours the selected
  row and active scope keep a visible border or underline (also a screenshot for Lars).

Planted faults: (1) set `--accent-text` back to `#c96442`; the pairs test and the render group
fail. (2) Set `--border-control` to revision 1's `#6b6a64`; the pairs test fails on Surface Raised
and the render group fails on the Archive dialog's field. (3) Put the muted stage rows back on Text
Disabled; the pairs test and the render group fail.

Checks: frontend checks; renders into `.local\render\contrast` (including a forced-colors set) and
Lars's by-eye verdict. No Rust change; no timing tests; no IPC probe.

Counts: Rust unchanged; frontend ≥ Phase 2 final + new.

Docs: `VisualDesignSpec.md` (Color System tables with the new tokens and roles; a "Contrast pairs"
table matching the test; Button hierarchy: Primary text is Text on Accent, Archive secondary;
Links table to Accent Text; Tabs: underline; Lists: selection fill and edge, priority treatments,
failure pill; Status: warning text; Text Disabled reserved for disabled controls; input border;
focus ring; `color-scheme` and forced colours); `docs/EngineeringDiary.md` (the review missed
eight failing text pairs and the input border; a pairs table built from rendered combinations
catches them); the DecisionLog entry for Phase 3 once Lars approves its text.

### Phase 4: reader metadata and list heading (RM1-RM3)

Files: `frontend/src/components/{ReadingPane,JobList}.tsx` and tests,
`frontend/src/styles/workspace.css`, `frontend/src/styles/{tokens.css,tokenValues.ts}` and the spec
only if the workspace minimum must rise, the render script's check table (enforce "reader metadata
wraps between items" and "scope controls stay in reach"; "run area keeps the workspace visible"
stays enforced and is rerun).

Behaviour: RM1-RM3.

Tests:

- Reader: title, metadata row and actions row in that order; three tags then "+9 more" for the
  12-tag fixture; activating it (Enter and click) shows all 12, sets `aria-expanded`, and offers
  "Show fewer"; selecting another article collapses again.
- List: heading block outside the scrolling region; the region contains the rows.
- Render groups enforced: at both sizes the long-title fixture's metadata items never break inside
  an item and the exclusion control stays on one line; the three scope buttons share a top edge at
  960×720; after scrolling the list to its end, the search box and scope buttons are inside the
  viewport.
- Run-area group, enforced again after the fixed heading lands: the combined workspace scenario at
  both sizes with run details expanded, and the run sequence. The `.job-list-scroll` region shows at
  least one full row below the fixed heading block, the selected headline is fully visible, and
  the document does not scroll.

Planted faults: (1) remove `white-space: nowrap` from `.document-meta-item` in `workspace.css`;
the wrap group fails. (2) Add `padding-block-end: 6rem` to `.job-list-heading` in
`workspace.css` to simulate extra hint lines without changing the minimum. The run-area group
fails the full-row check on the combined scenario at 960×720.

Checks: frontend checks; renders into `.local\render\layout` and Lars's by-eye verdict. No Rust
change; no timing tests; no IPC probe.

Counts: Rust unchanged; frontend ≥ Phase 3 final + new.

Docs: `VisualDesignSpec.md` (Reading Pane: header structure, tag overflow; Lists: fixed heading,
scrolling rows, scope row; the workspace minimum if it rose); no Architecture change;
EngineeringDiary entry only if a reusable lesson appears.

Implementation note: The workspace reserve stays at 22rem. The list count shares the heading row
and compact gaps keep the scope, search and existing hints above the scroll region. The render report
records the scroll region height and the space through the first complete row. In headless Edge the
combined workspace needs 273 px through its first full row at 960×720 (318 px before) and 256 px at
1280×800, of 336 px of pane height, so the scroll region (135 px and 152 px) shows a full 72 px row
with room to spare. The tightest case is Results with long themes at 960×720: 309 px. Both planted
faults fail their groups. Lars approved the look 2026-12-23.

After the review the list keeps the browser's scroll anchoring, so rows added above by a live update
do not move the visible ones, and the one-column layout no longer lets expanded Run details spill
out of their panel. The render checks cover both, the latter in one 768×900 render.

The frontend checks passed with 256 tests across 13 files, up from 252. The production and
render-mode builds, formatting, render script syntax check and whitespace check passed.

Intended removal: Run button A is settled, so Phase 4 removes the render-only A/B comparison
page, option B captures and styles, and the test “checks Run comparison hover and focus
independently for both options.” The normal, hover and keyboard-focus captures of the shipped
Run button remain. No other test was removed or renamed.

### Phase 5: dialogs keep focus, and the review is closed (DF1-DF6)

Files: `frontend/src/components/{Modal,ArchiveModal,AddUrlModal}.tsx` and tests, `App.tsx` and
`App.test.tsx`, `frontend/src/test/setup.ts`, `frontend/src/styles/chrome.css` (`::backdrop`), the
render script's check table (enforce "dialog focus stays inside"); delete `docs/UIReview.md` and
`docs/visual_design/UIReview-960x720.png`.

Behaviour: DF1-DF6.

Tests (frontend):

- Tab from the last enabled control moves to the first, Shift+Tab from the first to the last, in
  both dialogs; a disabled Export is skipped.
- Escape closes once and dispatches `CancelArchiveDialog` once.
- Escape with a populated search box, in each dialog: the dialog closes, the search text and its
  query are unchanged, and no `ClearJobsSearch` is dispatched; a second Escape, with no dialog
  open, clears the search as today.
- While a dialog is open, Ctrl+L and Ctrl+F do nothing (the window handler's guard).
- Cancel and Escape return focus to the Archive button.
- Export is a dismissal: it dispatches `SubmitArchiveDialog` once and never `CancelArchiveDialog`,
  and focus goes to the selected row (or the list heading when none is rendered) even though the
  Archive button is still enabled at that moment. A later snapshot that disables Archive leaves
  focus where it is. Closing the native dialog after Export fires no cancel.
- Add URLs opened by the button returns focus to it; opened by Ctrl+L from the search box returns to
  the search box; from `<body>` returns to the Add URLs button.
- Rewritten in place: existing `AddUrlModal`, `ArchiveModal` and `App` Escape tests (listed).
- Render group enforced (Edge): with each dialog open, 15 Tab and 15 Shift+Tab presses keep
  `document.activeElement` inside the dialog and never on a disabled control; a programmatic
  `focus()` on Run leaves focus where it was (inert background); Escape closes and focus lands on
  the opener; with search text present, one Escape keeps it; after Export, and after the harness
  emits the snapshot that disables Archive, focus is on the fallback, not on `<body>`.

Planted faults: (1) drop `showModal()` for a plain `open` attribute; the inert check fails in Edge.
(2) Move the window handler's `modalOpen` guard back below the Escape branch; the populated-search
Escape test fails. (3) Route Export through the cancel path; the Export dismissal test fails on
the dispatched intent and the focus target.

Checks: frontend checks; final renders into `.local\render\final` (all scenarios, both sizes, a
forced-colors set and both dialogs) and Lars's by-eye verdict. No Rust change; no timing tests; no
IPC probe.

Counts: Rust unchanged; frontend ≥ Phase 4 final + new.

Implementation note, 2026-12-23: 275 frontend tests pass (Phase 4: 256). In Edge, all five groups are
enforced and pass in all 57 rendered situations, at about 14 s. Planted fault 1 fails the inert,
Escape and opener checks in all four dialog scenarios at both sizes; faults 2 and 3 fail their
frontend tests. Rewritten in place: the `App` tests for channel-2 Escape, Export, the Archive opener,
Add URLs paste and Escape, and the shortcut guard; the `ArchiveModal` Cancel and Escape test; the
`AddUrlModal` Close, Escape and submit-focus tests; the render inertness test. None was removed.

After the review, an open dialog keeps focus inside when a live update disables the focused control,
Add URLs stays closed when intake returns, dialog buttons have an outline in forced colors, and the
once-only close guards have their own tests.

Docs: `VisualDesignSpec.md` (a "Dialogs" section: modal pattern, opener and fallback focus,
Export as a dismissal to the fallback, Escape closes only the dialog, backdrop);
`docs/EngineeringDiary.md` (jsdom 30 lacks `showModal`; a native dialog's Escape reaches window
listeners first; browser checks live in the render harness); delete the two review files.

External testing recommended (Lars, in his own desktop session after the commit): Tab, Shift+Tab
and Escape in both dialogs, once with text in the search box; where focus lands after an export;
that the background cannot be reached. A screen-reader pass is optional.

## Resource needs

- Phases 0 and 1: a build slot with `-j 2`, a full workspace test run before the commit; Phase 1
  also the seven timing tests in a quiet window and one IPC probe run (Lars's OK, Harvester closed,
  display and GUI lock).
- Every phase from 1 on: one render run per verdict round (Edge headless, about a minute, offline,
  its own profile under `.local/render/`).
- No network, API keys, launchers, live model or GPU. No machine-wide install. The morning run
  builds `main` in the regular repository at `C:\Users\larsp\src\web_page_filet_mignon`. UI phase
  work stays in the worktree.

## Unknowns (stated, not resolved here)

- Whether headless Edge renders exactly as the WebView2 window does (same engine, same fonts are
  bundled; window chrome and DPI are excluded by using CSS-pixel viewports). Lars's desktop checks
  after Phases 1, 2 and 5 cover the difference.
- Whether `downloaded_article_count` costs measurable view time at production scale; the timing
  tests decide, with a reducer-maintained count as the fallback.
- The workspace reserve is 22rem based on the combined scenario. Phase 4 may raise it if its
  list changes increase the measured budget.
- The wait/content split shown on the desktop does not reach articles that waited or failed in a
  morning run (SS6).

## Out of scope

- Changing exclusion lifetime, export population, defaults or fallbacks (decisions above).
- Showing morning-run failures or waits in the desktop Results list (SS6).
- A different activity-feed delivery shape (DecisionLog 2026-10-18 consequence).
- Making the scope selector an ARIA tablist; it stays a group of pressed buttons.
- Changing identity colours or the launch scripts.

## Coupled documents

`docs/visual_design/VisualDesignSpec.md` with `frontend/src/styles/tokens.css`,
`frontend/src/styles/tokenValues.ts` and `tokens.test.ts` (Phases 1-5); `docs/Architecture.md`
(Phases 0-2; in Phase 1 its quoted morning statements at `:247-253` change together with the
spec); `docs/DecisionLog.md` (Phases 1, 2 and 3, each text approved by Lars when its phase
starts); `docs/EngineeringDiary.md` (Phases 0-3 and 5); `README.md` (Phase 1, one phrase); the
desktop IPC schema pair and fixtures (Phase 1). Not affected: `docs/CorpusFormat.md`,
`CORPUS_SCHEMA_VERSION`, `docs/ArchiveExportFormat.md`, the launch scripts, the identity SVGs.

## Open questions

None open. Revision 1's four questions were settled by Claude on 2026-12-22 (cheap to change; Lars
can overturn any) and are folded in above: the "brief"/"archive" drafts stand, judged by Lars in
the Phase 1 renders ("Wording drafts", "Settled by Claude"); the undated note counts recorded
downloads with no fetch date and promises nothing about archives (SC4); the Run button ships as A
with B rendered for comparison (Phase 3); the contrast rule gets a Decision Log entry, its text
approved when Phase 3 starts ("Entry for Phase 3"). The by-eye verdicts in every phase and the
exact text of each Decision Log entry remain Lars's.

## Revision log

- **Revision 1 (2026-12-22):** first draft, from the design brief including its blindspot-pass
  section and Lars's answer on the meter. Corrections to the review and the brief found while
  verifying: six further text pairs below 4.5:1 and three non-text failures (focus ring, input
  borders, forced colours); the wait/content class does not reach the view, so item 2 needs a new
  IPC value; the undated count includes downloads with no article; the morning always applies
  exclusions while desktop full mode never does; the excluded count can come from the dialog pin
  without touching the I/O round trip; jsdom 30 lacks `showModal`; the probe page must keep the
  uncapped run area; `Architecture.md` still says 20 view fields (26 today). Item 4 joined Phase 1
  for the single schema bump.
- **Revision 1, verification pass (2026-12-22):** anchors re-checked at `900d737` (all within a
  line or two). Added: the expected frontend run count (188); the harness's body answer must carry
  the fixture's content hash; `Architecture.md:247-253` among Phase 1's docs; the Phase 1 entry
  draft says the hints keep their meanings and the bar-colour rule lapses; the exact count drop
  from the removed bar test.
- **Revision 2 (2026-12-22):** written from `34cb7fc` after three Plan.NewsCoverage commits;
  anchors re-checked (`view_builder.rs` row builder now `:429-569`, `driver.rs:30-45`,
  `fixtures.rs:1092-1129`, `update/tests/mod.rs:151`, `archive_meter_tests.rs:935`), Rust
  baseline to be re-recorded as R0. Applied the Codex review in full:
  - exclusion texts now end on a successful checkpoint move (morning publication, a desktop export
    with the box ticked, a manual change), never on saving an export;
  - the dialog carries a full count derived from the full-mode pin beside the scored count, with
    tests for a below-threshold exclusion and identical-content twins;
  - a successful-score count replaces the attempt total in `OffEmpty`, with a failure-only fixture
    and text;
  - the undated note and the idle line count recorded downloads and make no archive promise;
  - the harness stamps increasing generations, proves each replay step rendered, and answers
    bodies with the served content hash;
  - a combined workspace scenario sizes the workspace minimum (14rem dropped, 22rem draft) and is
    enforced again after Phase 4's fixed heading;
  - `--border-control` becomes `#807f79`, and muted stage rows and unavailable markers leave Text
    Disabled, all in the pairs table and render checks;
  - `pipeline_run.rs:683` and `App.test.tsx:139-180` are in Phase 1's files, and
    `Architecture.md:247-253` changes with the spec;
  - Phase 5 tests Escape with a populated search, guards the window handler while a dialog is open,
    and treats Export as a dismissal to the fallback.

  Folded in Claude's settlement of the four open questions and Node 26.15.0. Open Questions is now
  empty.
- **Revision 3 (2026-12-23):** applied the Phase 0 review findings, recorded R0 and F0 at `73bfcaa`, and documented Lars's worktree decision and the current morning build location.
