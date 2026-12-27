# Architecture

## Purpose and scope
This document describes the overall system shape, centered on a unidirectional data flow. It focuses on responsibilities and boundaries that should remain stable as features evolve.

## Unidirectional data flow (UDF)

1. Inputs create intent messages.
2. A pure update step derives the next state and emits effect requests.
3. Effects perform all I/O and return results as new messages.
4. Views render read-only snapshots of state.

### Host credentials and Brave sources

The fixed launch policies pass the hidden `--use-stored-keys` flag. With no
arguments, both launchers build the working tree and run it. The batch launcher's
only other accepted argument is one absolute `--archive-out` target (space or
equals form; the drive-colon split that `pwsh -File` makes in the equals form is
rejoined). That morning route builds and runs the latest commit on local `main` in
the repository that holds the script. It refuses with an `update_failed` result line
(exit 23) when the folder is not on `main` or has uncommitted changes, staged,
unstaged or untracked, outside `docs/` and the top-level Markdown files. It only
reads Git state and never changes it. It builds
`cargo build --locked -p harvester_batch --bin harvester_batch` in the repository's
own `target` (`build_failed`, exit 24, on failure or a failed child start) and
repeats the folder check. A changed commit, branch or code file gives `update_failed`
with `changed_during_build`, and nothing runs. Otherwise it runs the binary with
absolute output, sources, contexts and prompts paths and
`HARVESTER_MORNING_COMMIT` set to the commit, which the batch reports as the last
result-line field. The child's exit code passes through and its result line stays
last. Each refusal also prints one plain sentence prefixed `[morning-archive] `,
which AI_portfolio shows on screen.

Limits (approved by the Orchestrator, 2026-11-27): the batch launcher forwards only
`--archive-out`; it never forwards any other argument, `--force-unlock` or a
checkpoint command, and refuses them with `usage_error` before any git or cargo call.

Each launch policy passes the hidden
`--use-stored-keys` flag. At runtime startup, each host derives a `StoredKeyAccess`
proof from the flag. `harvester_io::credentials` requires the proof to read the
generic entries `Harvester/OpenAI` and `Harvester/BraveSearch` from Windows
Credential Manager once each. Without the proof the host records that stored
keys were not requested. The batch reports the entry status on stdout. The
shared bootstrap configures OpenAI from the read result. Both hosts apply AI
availability through a reducer message. The desktop host also sends a startup
message containing only the two credential statuses for the header line.
The Brave key stays with the effect runner for all polls in the process.

Every Brave source uses `Harvester/BraveSearch`. The registry accepts a legacy
`api_key_env` as a bare string, `Some`, `None`, or an omitted field. It retains
only whether a string was present. The loader reports the corresponding source
IDs and the poll worker logs them together once per poll-all. A missing Brave
key emits `SourcePollFailed` only for Brave sources due for a search. Recently
searched sources still report `SourcePollSkipped`, and other sources continue
polling.

Limits (approved by the Orchestrator, 2026-11-27): all Brave sources share the one stored
entry. A legacy `api_key_env` never fails the sources file or drops another source; a
per-source key could only return as a new optional field.

### Source registry loading

Each poll reads the configured source list using the startup reader, which
allows three attempts on read errors and returns immediately when the file is
missing. Loading distinguishes a usable registry, a missing file and a read,
parse or whole-registry validation failure. Unsupported individual source types
are skipped with a warning. A usable registry can contain zero sources.

On a loading problem the worker reports the raw path and problem to the reducer
before announcing a zero-source scan. Source poll state retains the problem
until the next poll starts. When the morning publication gate, desktop run
notice or plain-batch summary reads the state, an unreadable list counts as a
failure. A missing list counts only for a morning archive or a plain batch
given `--sources`. Plain batch reports the failure after completing and saving
work from pending intake. The desktop run notice shows the problem only for a
run whose own scan started; a Resume run, or one that skipped the poll, does not
repeat a problem left by an earlier poll.

### Run timing

Both hosts observe each reducer result through a shared `RunTimeline` in
`harvester_io`. The reducer stays clock-free: read-only accessors expose the run
identifier, settlement, stop status, provider halt, model requests in flight,
and this run's released waves in ledger order. Effect boundaries supply polling, download step timings,
provider headroom, model dispatch/completion, enqueue hand-off, and event
forwarding delay. Terminal observation logs one `[run-timing]` summary and
`[run-timing-waves]` release offsets and sizes per model stage, including Stop
and drain timing, then resets. Outcomes (`completed`, `stopped`, `halted`) follow
read-only state rather than message names. Poisoned diagnostics locks recover
without interrupting completion forwarding. Observation adds no reducer state
or effects and does not change scheduling, retry policy, or output bytes.

### Source record and archive history

Every host writes a private record of where each link came from and what became
of it: `output/.source_log-YYYY-MM.jsonl` (UTC month), one JSON object per line,
only ever appended to and never deleted. `harvester_io::SourceLog` owns the file
on a thread of its own, so neither effects nor polls wait for the disk. A line
that cannot be written is logged with its source and URL and dropped; the
record never stops or fails a run.

| `line` | Written by | Content |
|---|---|---|
| `run_start`, `run_end` | reducer effect, or the batch host for a morning's end | kind of run, commit, contexts fingerprint, enabled sources with a settings fingerprint; outcome, and for a morning the result status, reason and window |
| `poll`, `link` | poll worker | request, answer and counts; each new link with title, the source's own dates and `passed_on`, `held_back`, `repeat` or `trial` |
| `intake`, `download`, `text` | reducer effect `RecordActivity` | `queued`, `already_known`, `blocked` or `waiting`; `saved`, `failed`, `cancelled` or `deferred`; `usable` or `excluded` with the filter's reasons |

The reducer decides these outcomes and stays clock-free; the writer adds the
time. The run name combines process start, process id and run number, because run
numbers restart at 1 in every process. `key` is the lower-cased form used to
recognise links, and `archive_key` the address after redirects as used by the
archive. Feed repeats are only counted; search repeats are listed, because all
searches share one memory. A run without `run_end` is incomplete. Writing is a
separate `PersistenceSink` operation that does nothing in the no-write sink.

A source with `max_urls_per_poll: 0` is in trial mode: it is polled and
recorded, passes nothing on and marks nothing as seen. A trial search is still a
paid request.

A feed passes on only news. An item is dated by its publication date, else its
update date, and enters only within the feed's `max_age_days` (7 when left out).
The newest items come first, and `max_urls_per_poll` applies after the age limit.
The first successful real poll saves a permanent starting point in
`.seen_set.ron`, even for an empty feed: items dated more than 2 days before it,
and undated items present at that poll, never enter. Failed polls and trials set
none. A feed with memory but no starting point was in use before this rule, and
only the age limit applies. Items that are too old are counted in the record's
`too_old`, not marked as seen. An older build drops the starting points when it
saves, so feeds added under this rule are removed from the source list before
such a build runs.

After publishing a morning archive, the worker that published it writes the same
bytes to `output/.archive_history/`. A failed copy is only a warning.
`scripts/Show-SourceReport.ps1` joins the record and the copies per source and day.

### Reducer-owned pipeline lifecycle

The reducer owns process-lifetime triage, summary and scoring sessions and a
`PipelineWaves` release ledger. Entries retain the key under which they completed;
identities leaving the window are removed. Admission is independent for each stage:
missing, failed or stale completed work becomes pending, while current results and
pending or in-flight entries remain unchanged. Stale results remain in caches.
Each identity is admitted at most once per stage per run; a later run can retry failures.

`PipelineRunRequested` carries Full (intake and processing) or Resume (the current
window). Resume upgrades an active poll run
to Full. Compatible requests join the active run. A run arms model dispatch only when
AI is available; Full otherwise performs intake only. Configuration loads once before
the run's first preparation read and model dispatch, then stays fixed. Hydration
discovers unfinished work without admitting scoring. Import completion uses Resume
to process the current window without starting another source poll.

Brave bills per request, so a configured Brave source is searched at most once per 20 hours.
The poll worker records each source's last search Brave accepted in
`.brave_search_log.ron` and reports a source searched more recently as
`SourcePollSkipped` with the age; that counts as scanned, not failed, and appears as
"skipped" in the poll summary. Failed requests are not recorded, so they are retried on
the next run. `HARVESTER_FORCE_BRAVE_SEARCH=1` lifts the limit for testing.

The same file counts accepted requests per calendar month (UTC), including those
whose answer could not be read. At 850, sources in trial mode are skipped for the
rest of the month; at 1,000 every Brave source is, also when the 20-hour limit is
lifted. The skip shows its reason and is not a failed source. If the file is lost
or an older build saves it, that month's count starts again from zero.

Both hosts overlap intake and processing: triage can start after the quiet
interval while later downloads continue. Admissions split in window order at
four times the synchronous request budget. A triage wave releases completed,
summary-eligible members in the same reducer step once no pending or in-flight
member remains. Identity and upstream-key markers prevent duplicate downstream
releases. Summaries release scoring per article.
Within a stage, dispatch follows wave and member order. Across stages, scoring precedes
summary, then triage, all sharing one request budget. Indexed queues and changed-wave
tracking keep completion work bounded without rebuilding the full ledger per dispatch.

`AppState::pipeline_activity()` is the single settlement query for both hosts. It
counts admitted pending and in-flight work plus intake refresh demand, loads and
processing preparation. A run becomes Terminal exactly once after intake closes
and activity settles. Hosts pump `PipelineRunAdvance` while their dispatch loops
run. A Full or Resume run arms model work only when AI is available; an unarmed
Full run still polls and becomes Terminal after intake settles. Hosts mark AI unavailable before requesting a run if the OpenAI key cannot be used.
The command-line host performs one Full cycle (poll, download, process, exit).
Browser-page import starts Resume after importing; checkpoint commands remain
separate operations. The command-line and import loops use a 60-second monotonic
no-progress watchdog: a received message or in-flight operation restarts its
deadline. Quiet downloads do not exhaust an iteration cap. A stalled loop logs
its pipeline/import operation and phase through `engine_logging` before failing.
Batch processing, including its interrupt drain, also tracks time while article
model requests are outstanding. A completion or usage update restarts the
15-minute deadline. Other activity cannot extend it. Silence ends processing
as a stall (`cycle_stalled` for an uninterrupted morning). Downloads alone,
import and publication retain their own watchdog rules.
An accepted Stop moves the run to Stopping, disarms model dispatch, closes intake,
and withdraws never-dispatched Pending entries from triage, summary, and scoring
without failing them. The engine cancels queued downloads while the in-flight
download completes; in-flight model results are applied, cached, and persisted.
No downstream work is released during the drain. Completion counters continue to
advance, and the run remains Stopping until downloads, model work, and intake
refreshes have settled. It then becomes Terminal and the session returns to Idle.
The download engine keeps its in-flight fetch alive for Finish and rejects any
enqueue after Stop until `StartSession` dispatches an explicit Resume command.
Resume creates a fresh cancellation token before the new run's first enqueue, so
another Full run can poll and download without restarting. Withdrawn and never-started identities remain
unfinished under their current keys.

After dispatch, the plain batch classifier and final summary read the same
`RunProgress` counters and `AppState::run_failures()` view. Downloads contribute
completed and failed counts. Triage, summaries and scoring each contribute
completed minus reused and all failures. The change in job count measures
queued URLs only, including jobs still waiting when interrupted. The poll
tracker covers both pending intake from earlier runs and fresh poll URLs.

The view uses the morning gate's scan counts. Polls contribute a failure only
when the scan count is positive and equals the failure count. A successful poll
adds no success. The summary groups source errors even for a partial failure.
For runs admitted with AI, run progress keeps the first processing failure,
including a failed configuration reload or article-list read in any wave.
A processing failure stops model dispatch for the rest of that run, on the
desktop too: queued model work fails with the failure's reason, and replies
already in flight are still stored.
Download-only runs also refresh the article list. Failure of that refresh
does not count as a processing failure. The summary prints the processing
failure and the model halt or worker restart notice when present. Each counts
as a failure. Settlement freezes the run's notice so later interactive work
cannot alter it. The next run starts with fresh failure facts.

Failures with no new successes give exit 1. Mixed results, absent progress,
idle runs and deferrals alone give exit 0, subject to the separate source-list,
storage and interruption rules. Morning and saved-page import keep their own
outcome rules and reports.

The first Ctrl+C in a plain batch requests the same Stop. If Stop is disabled,
the dispatch loop returns before taking another message. The morning work loop
uses the same fallback and retains its publication gate and result line. A
plain interrupt exits with 130. A second signal exits immediately without
unwinding. If the idle watchdog ends an interrupted plain drain, the host
reports the stall, prints the final summary and keeps exit code 130. Other
fatal dispatch errors retain exit code 2 even after a signal. Dropping the
runner drains the persistence worker even when the final synchronous save is skipped.
Saved-page import still returns immediately on interruption.

Archive availability is owned by core and depends on run state and on whether an
export is already being written: it is disabled while a run is Active or Stopping or
while an export is in flight, and enabled while Idle, including immediately
after restart without a run, regardless of failed or unfinished articles. The desktop
shows "Opening…" locally until the dialog arrives or the next snapshot acknowledges the
click. Its archive notice shows "Exporting archive..." on submit and checked-file progress
while the worker runs. The written basename and article count, or the failure reason,
stay visible until the next Archive click. Checkpoint saves have their own status.
Saved current-key results supply the dialog, selection, annotations and priority
snapshot; a completed live triage session is not required. Both opening the archive
dialog and submitting an export
are gated by this state; a rejected submit reports that export is unavailable while
a run is in progress. Opening uses in-memory window data and one file-exists check.
The click gate, ready data and bridge hand-off log the same request ID. Desktop snapshots
expose `archive_enabled`, `archive_export_notice` and `run_state`
(`Idle`, `Active`, or `Stopping { in_flight }`) as IPC fields.
The reducer selects the loaded portfolio record with the latest window start
and includes it in `OpenArchiveDialog`. The channel-2 `ShowArchiveDialog` command
delivers that timestamp as `portfolio_start_utc`. The value is null when no loaded
record has a window start. The dialog takes this information from the loaded
checkpoint alone, including starts seeded from the desktop checkpoint. It displays
one note above the checkpoint box.

- With a window start, "Ticking the box does not change where the morning brief starts: its next
  archive starts at \<date and time, local> or later." The date is a lower bound. The morning run
  reads AI_portfolio's processed mark and advances the start when it confirms a later bound within
  the published window.
- Without a window start, "No morning archive has been made yet. The first one starts where
  the last processed archive ended, or at the checkpoint if there is none, so ticking the box
  below may move where it starts."
- Both statements add “If you tick it, every "Left out of next brief" choice ends once the moved
  checkpoint is saved; without it they stay.”

After an archive export requests a new checkpoint, its matching successful checkpoint
write switches the desktop job list to Since checkpoint and persists that mode. This
shows the articles remaining since the archive rather than retaining the Last 24h
list. Failed exports, failed or superseded checkpoint writes, manual checkpoint changes,
and exports without a new checkpoint do not switch the list. Export diagnostics record
submission, effect hand-off, worker start, scan/render/write boundaries, result delivery,
and checkpoint writes. The worker reports progress from zero to the current listing total,
throttled between the endpoints by 250 files or 200 ms. Scan logs record the current path
every 1,000 files. Early returns and unwinding record the last export phase and article path.

The reducer builds the export request from the pinned selection and the half-open
fetch window `[since, until)`. `since` keeps its exact instant and `until` is the
submission time rounded up to the second. The exporter applies the same bounds
before URL deduplication and coverage counting. Schema 2 records the bounds in
the trailing index, with `window_until_utc` present for every request. The checkbox
reads "Move the checkpoint: later desktop exports leave out everything before now."
It defaults to off on each open. A successful export requests a checkpoint save at
`until` only when the checkbox is ticked.
The desktop sends an output basename and the engine also accepts an explicit
external target. The corpus and its manifest stay in `output/`.

The engine stages writes beside their target and publishes them with a single
replacing rename. The external publication operation in IO can first expose a
complete, synced copy of an unconfirmed or changed target under a kept-aside
name. It installs the new archive after that copy is visible. It reuses readable
identical copies and attempts to clear matching temporary files over an hour old.
The portfolio owns the processed sidecar. `ArchiveExportFormat.md` defines the
external contract.

For `--archive-out`, the batch host acquires the output lock and reduces
`BatchArchiveConfigured` before dispatching hydration effects. The core joins
checkpoint hydration with a separate observation of the target and processed
sidecar, in either reply order. Article-window work and polling wait for both
replies and acknowledgement of any startup record write. A valid
sidecar can seed a new target, with the desktop checkpoint as the fallback.
After seeding, only a valid later confirmation at or before the target's last
published bound can advance the start. The checkpoint loader distinguishes
missing, loaded, malformed, and unreadable files. It treats an empty file or
one containing only ASCII whitespace or NUL bytes after an optional UTF-8 BOM
as missing. A malformed or unreadable reply stops morning startup before
intake with `record_unreadable`.
Each portfolio-record save re-reads the checkpoint under the write lock and
refuses to move or rewrite a malformed or unreadable file.

The desktop window uses `since_utc`. A malformed reply carries the parse
position and any recoverable desktop date. The reducer uses that date and
stores a session notice that the existing checkpoint status field displays
when no transient checkpoint status is active. Desktop exports
and CLI checkpoint commands use a separate edit policy. They preserve the
per-target records when the file decodes and move malformed bytes to a
dated backup before applying the edit. The desktop save acknowledgement
replaces the damage notice with one naming the kept copy. CLI edits name
the kept copy on stderr, where `--show-checkpoint` also warns about malformed
or unreadable checkpoints.

The CLI holds the output lock through the checkpoint edit and subsequent
exclusion cleanup. Setting the same instant leaves the exclusion file untouched.
A change, including clearing the checkpoint, removes entries outside the new
window. If the previous date was unknown, the command also checks the file.
A cleanup failure is logged and reported on stderr. The saved checkpoint still
counts as a successful edit.

Each normalized target key owns a window start, a last-published bound, a
pending publication bound, and the URLs left out of that target's still-open
window in `.briefing_checkpoint.ron`. The window start retains the historical
on-disk name `confirmed_until_utc` for older readers. A sidecar can seed it,
and a later sidecar within the last-published bound can advance it. The
desktop checkpoint can supply the initial start when no usable seed exists.
The record stores consumer evidence separately. A parseable non-null
sidecar at or before the current time and within the last-published bound
supplies evidence even for an equal or older window start. Null or invalid
observations leave saved evidence intact.

Publication intent includes new omissions and marks that this build started
the publication. The same intent stages new waits and carried publication
marks in `pending_waiting`. It stages ordinary selection omissions separately
in `pending_passed_over`. The reducer reconciles a pending bound against the target's
validated trailing index. A match recovers the last-published bound and
omissions, waits and retirements and advances an earlier desktop checkpoint. A mismatch
discards the provisional changes and preserves earlier waits. Neither operation creates consumer evidence.
A superseding archive can replay an unconfirmed span with its reported
omissions removed, and the publish worker keeps the old bytes. A start past
a dated omission retires its URL because the new window excludes it by date.

Window resolution is the only source of the confirmation proof required for
replacement. The IO publisher takes the same disposition as the reducer, and
keeps a copy if the observed target stamp has changed. Existing records
migrate on their first completed publication started with confirmation
tracking, including a completion recovered at startup. Until then, a
publication keeps the previous archive even with valid consumer evidence.
Missing tracking fields from an older writer restore as unconfirmed.

The morning gate checks interruption, withheld runtime-state saving, result-store
refusal, startup readiness and this run's processing failure, source registry
failure, AI access refusal, AI unavailability, LLM quota, credit or rate-limit
halt, then total failure of this run's source intake. A failed configuration
reload or article-list load in any wave gives `saved_results_unavailable`.
A stopped worker, a system-failure halt or other remaining AI unavailability
gives `ai_unavailable`. Individual waiting articles allow publication.

The morning tracks system-only failures separately by archive URL. Success
removes a wait. A content failure in either order makes the article an
ordinary failure with all failed stages in pipeline order. For an unsettled
in-window article, the reducer compares the fetch timestamp with the export
request instant before rounding the archive bound. At seven days or more it
names a still-failing article as usual. A younger article waits. An undated
article counts from its first saved wait. The batch logs and prints the
waiting count and URLs before its result line.

The reducer resolves morning membership once per target. Each URL in
`waiting` can cross the lower date bound. Initial loads and refreshes pass
that membership to the corpus matcher. Saved results use it for the window
flag, keeping recent desktop-only rows out of morning selection. The same
rule governs unfinished work, signal folds, priorities, annotations and
export coverage. Read hints use the earliest carried fetch date or a full
read for an undated carry. The archive bounds stay unchanged.

A published carry keeps the earliest window end that included it, even
when a later replay supersedes the first copy. Only consumer evidence
reaching that end retires it as delivered. Confirmed undated carries need
a separate URL set to prevent a repeat. A missing saved article ends its wait
with a named `article_unavailable` omission. Ordinary selection omissions
count toward coverage and leave the waiting list on completion or an empty
save without entering `left_out`. Age alone never removes a published carry.

The gate blocks selection and omission recording before any publication write.
A run that passes the gate uses the desktop
archive's signal selection and request builder with summaries enabled. The
saved-results projection supplies in-window articles missing required current
results, including files the pipeline never loaded. The version 2 result line
lists their URLs, source titles and current-run failed stages, or `not_finished`.
The batch prints and logs each failed source ID and a short reason.

For a nonempty selection the reducer saves an initial intent and starts
preparation. The worker holds the rendered bytes under the request ID and
returns the document count and selected URLs with no surviving document or
promoted folded member. These omissions use `article_unavailable` and the
fetch date from saved results. The reducer saves all omissions in the intent
and waits for acknowledgement before releasing publication. A successful
publication saves its bound in `since_utc` and the last-published field,
records completion of confirmation tracking, moves pending omissions to
`left_out`, commits waits and clears the intent in one write. Startup reconciliation uses
the same saved omissions when the target index matches the pending bound.

An empty selection or zero surviving documents gives `nothing_new`. The reducer
saves waits and omissions and clears any intent without moving the checkpoint or
replacing the target. Empty, failed, interrupted and held-back runs keep manual
exclusions. A publication ends them only when its completion record saves a
changed checkpoint. This also applies when recovering a lost reply or saving
an advance during startup reconciliation. The reference is the shared
`since_utc`, even when the target's window begins earlier. Desktop Archive
still prepares and writes in a single worker request.

Preparation, publication and record replies restart the 60-second watchdog.
The worker counts as active from dispatch through the preparation reply,
including waits before the first read and rendering after the last read.
Until the publish instruction, a graceful interrupt prevents replacement.
If the worker exits without a preparation reply, the batch reports
`export_failed` with `export_ack_lost` and leaves the intent for reconciliation.
The prepared archive is discarded and never published. Its bytes can remain
in memory until the batch exits.
Once publication starts, its outcome takes precedence over a first interrupt.
If the publication reply is lost, the host checks whether the target's
validated index has the pending bound and sends that result through the same
reducer. The host keeps the effect runner alive through the checkpoint save,
flushes paid results and persists final state, and then prints the result line
as its last stdout line. Under the tolerance-over-refusal preference, if the
process dies after publication but before printing the result line, the next
startup retires that run's omissions without their appearing in a brief.

Archive export previously filtered by checkpoint after a full read. The export worker now
takes an owned hint snapshot from the process-lifetime root scan index and releases the lock
before reading files. The directory listing determines membership and order. A hint can
rule out a listed root article only when the per-file length and modification time still
match and the shared frontmatter date is valid and strictly before the checkpoint.
Linked files and all files without that proof use the normal read and filter path:
files unknown to the index, changed files, non-articles and archive artifacts, and articles
with a missing or malformed date. With no checkpoint, or an empty index, every file is read.
The desktop IPC field `archive_export_notice` reports Working (with read progress),
Done or Failed. Done and Failed persist through the following checkpoint save until the next
Archive press. The checkpoint status line no longer carries export text.
The worker logs the hint count, files read and files skipped.
A file rewritten to the same byte length while keeping its modification time would be skipped on its old date; the startup scan already accepts this risk.

The desktop's primary Run action requests Full (poll, download and process). Process
unfinished requests Resume without fetching and is enabled only when AI is available
and the reducer's stored unfinished-work summary is known and nonzero. The view also
provides both actions' enablement, the unfinished count and disabled reason, and any
non-blocking reprocess notice; rendering does not classify work. Poll Sources is not
part of the desktop intent vocabulary. Stop remains separate and destructive, and
reads `Stopping…` while in-flight work drains. Open stage totals have no ETA, and no
stage shows an ETA while the run is Stopping; a stage with no admitted work while its
total remains open reads “Waiting for articles.”

Each visible stage bar shows admitted work still waiting at that stage: completed and
failed items are settled, while in-flight items remain waiting. For triage, summary and
scoring, the bar total excludes work settled without a model request at admission, using
the snapshot's per-stage `reused` count. Downloading, triage, summary and scoring share
the largest current new-work total as their scale; Scanning sources has its own scale.
Count text reads `N of M to do` and never mentions reused results; Loading articles has
a plain done count and no bar. While Stopping, every bar is empty, bar-row counts show
this run's new work as `N done`, and statuses are plain labels; Loading articles keeps
its full count. Bars and counts are derived from the current snapshot without
render-held progress. ETAs use new-work settlements and elapsed time.

During a run the desktop shows these bars by default as a compact, text-free glance in
the Run panel header. The full stage table and the activity feed are a frontend-local
disclosure: the expanded or compact choice is session view state and never reaches the
core. While collapsed, the table and feed are not rendered. In the compact glance,
Loading articles is a track-only bar, and each track's colour comes from the stage's
state (failures, active or pending with no work). During expansion, the Run header sits
above one keyboard-scrollable region for notices, stages and activity. The workspace
reserve and the Run region's 6rem minimum and 31rem cap bound that layout. Collapsed
notices use their natural height. If a focused disclosure, Dismiss button or scroll
region disappears, React sends focus to the Run heading. Newly shown runtime-state or
AI warnings reset the expanded region's scroll position without moving focus.
The IPC probe page starts expanded with the uncapped Run panel and the original
activity-list scrolling so its gate measures the same layout.

The UI review render harness uses reducer-generated snapshot and channel-2 fixtures
with the real React `App` and a fake Tauri bridge. Vite's separate `render` mode
writes the harness to `.local/render/site`. The desktop serves only
`frontend/dist`, which is built from the production entry, so the harness never
ships in the Tauri bundle. The dependency-free `npm run render` command, run from
`frontend/`, serves the harness over loopback and drives installed headless Edge
over CDP to capture 960×720 and 1280×800 screenshots and write `report.json`.
The harness pins the clock to the fixtures and delivers archive replies after the
disabled opener has had time to lose focus. It samples enabled controls and
requires the scenarios' expected contrast states to be present. The driver
removes the run's isolated profile after Edge shuts down.

`RunProgress` accumulates this run's admitted totals, including items later marked
reused. Each model stage also carries a `reused` count for this run's items settled
without a model request at admission; it is always less than or equal to completed. An item
judged new work at admission stays new work if a result produced earlier in this run
later lets it settle without its own request. Completed and failed accumulate per run,
so they do not fall when a window reload prunes admitted articles. Scoring already
completed under the same digest is not readmitted, so it is neither counted nor reused.
The completion notice counts this run's new scoring work: articles scored by a model
request, plus the rare case where a result appears only after admission (for example,
identical content under two URLs) and settles without its own request; it remains
counted as new work. Multiple stages can be Active together; model stages become Done
only at Terminal. Totals grow with waves, and `total_is_final` becomes true once
upstream can add no more members. Every stage is terminal when the run is Terminal.
Wave releases and the initial reprocessing notice use `engine_logging` with run and
count context; they do not consume the bounded 50-entry activity feed.

### Desktop intent runtime diagram
```mermaid
flowchart LR
    UI[UI Action: Run or Process unfinished]
    I[Restricted UiIntent]
    U[Core Update/Reducer]
    E[Effect Runner]
    P[Source and Pipeline Effects]
    M[Core Result Messages]
    S[Core AppState]
    R[UI Render]

    UI -->|RunPipeline Full / ResumeUnfinishedWork Resume| I
    I --> U
    U -->|Effect requests| E
    E --> P
    P -->|result messages| M
    M --> U
    U --> S --> R
```

Key rules:
- Paid model results use one generic in-memory store and one append-only JSON Lines
  implementation for triage, summaries and signal candidates, without size or age
  eviction. The reducer emits only newly inserted or updated records in `SaveResults`;
  hydration emits no save. `EffectRunner` owns an injected, ordered result sink next to
  the runtime-persistence sink. It coalesces for at most about two seconds from the first
  unsaved record. Reducer requests on run end and Stop enqueue an ordered flush fence
  without waiting on the host loop; runner drop and desktop close wait for durability.
- The I/O layer migrates RON through a flushed, re-read temporary file before renaming
  it to JSONL. RON backups stay byte-identical and are never dual-written. Invalid or
  unknown-version RON sources and unreadable stores refuse AI with a filename and reason;
  metadata refresh cannot clear this refusal. Intake remains available. Complete malformed
  JSONL lines are logged with line numbers and errors and skipped without rewriting;
  later records for a key win. Unterminated tails are saved to sidecars before truncation.
  Store reads, recovery and appends share an in-process lock so a reader in the same
  host cannot truncate a live write. Separate hosts need a folder-level lock.
- The update step is deterministic and free of side effects.
- Effects are isolated and the only place where I/O happens.
- Runtime-state persistence is a reducer-emitted `PersistRuntimeState` effect:
  its snapshot is captured from the post-update state and the `EffectRunner`
  hands it to a host-selected sink. Normal hosts inject the debounced worker;
  tests and fixtures may inject a no-op sink. Import uses this same path for both
  recovery and settlement. The regular batch host also captures a synchronous
  cycle snapshot and repeats its final save after draining the worker. Both
  writes require the same startup writer as the worker.
  Desktop `CloseRequested` flushes paid results and waits up to 10 seconds for
  the runtime worker to finish the latest snapshot and earlier link writes.
  On timeout it logs the state path and pending sequence and lets close proceed.
  Recovery then depends on the last completed write.
  Tauri can exit the process while the driver still owns the runner, so worker
  drop alone cannot guarantee this save.
- State is the single source of truth and is not mutated outside the update step.
- Rendering never mutates state and never triggers I/O directly.

## System responsibilities
- **Input handling:** user actions and timers create messages.
- **State management:** a single authoritative state tracks session, work items, progress, and UI-facing snapshots.
- **Content pipeline:** downloading, extraction, conversion, safety checks, budgeting, and persistence are executed as effects.
- **Corpus contract:** output folders publish `harvester-corpus.json` with a `schema_version`; external readers may depend on the documented Markdown article layout, not on hidden cache/state files.
- **LLM workflow:** request orchestration and validation are executed as effects with results fed back into state. The synchronous path writes replay records for forensic review; it never reads them to satisfy requests.
- **Rendering:** UI is a projection of state, designed for fast updates and clear feedback.

## Incremental corpus preparation

`EffectRunner` owns one process-lifetime `CorpusScanIndex` from `harvester_engine`.
The index lists article files on each scan, reuses metadata when length and modification
time match, reads new or changed files, and forgets deleted files. It retains URL, title,
fetched time, content hash and article/non-article status, but no text. Clearing the
imported corpus resets this index through an effect. The index is never persisted and
does not change the public corpus format.

Cold reads and budget-driven re-preparation use a chunked worker pool.
`LoadArticlesForTriage` carries held URL/content-hash identities and their preparation
budgets. Completed jobs match files by exact URL, then query-preserving URL aliases,
then an exact fetch instant shared by one job and one file, then query-stripped aliases.
At each URL step, the saved final URL takes priority over the requested URL. A lookup
with multiple candidates prefers files in the active window.
Only files in the active window enter pre-triage.
The response carries matched members in download order, the current summary preparation
budget, and prepared text only for missing or differently budgeted identities.
The budget subtracts the effective summary template overhead, including
saved overlays, from the configured input limit. Content hashes derive from untruncated
clean text; a budget change does not change identity. This path builds no aggregate
collection text. `[corpus-index]` logs carry the pre-triage request ID. A load issues one matching
warning when needed, naming up to 20 unmatched jobs in the window or without fetch times.
It counts out-of-window unmatched jobs and jobs whose article was already claimed separately.

The reducer merges these deltas into pre-triage, preserving verdicts for unchanged
identities, replacing changed preparation, evaluating new identities and removing departed
members. The hand-off to triage makes pre-triage non-actionable while retaining preparation
for later deltas. Refresh demand does not erase pre-triage or reset it to Loading.
`pipeline_activity().intake_refresh_pending` counts pending demand, in-flight loads and
processing-start preparation; both hosts therefore keep the run open until refresh completion.

An armed run loads contexts, saved template overlays and LLM metadata as one ordered
configuration operation. Every stage and later intake wave reuses that snapshot.
Background refreshes do not begin a configuration snapshot.
Only triage starts require the ArticleTriage context. A failed processing start preserves
an already completed session.
Before either stage dispatches, the reducer checks the stored preparation budget against
the snapshot budget and requests a delta load when necessary. A failed or mismatched
preparation cannot dispatch model work. Summaries take their text directly from the triage
session. Summary settlement saves per-article results and completes without another model request.

## Shared article-model request budget

Desktop, batch and keyless startup share the same article models. GPT-6 Luna
handles triage with reasoning off. GPT-5.4 mini summarizes and scores.
Changing triage models leaves old results stored under their original model.
Eligible articles in the processing window need current triage. Saved summaries
can still match, while changed priorities or tags can require fresh scoring.

The worker prices Luna using Standard Chat Completions rates. Prompt cache
reads and writes are separate portions of total input. A missing count means
zero. The output count already includes any reasoning tokens. See the
[model rates](https://developers.openai.com/api/docs/models/gpt-6-luna).

`update/model_dispatch.rs::dispatch_model_work` schedules admitted triage, summary
and signal-scoring work after reducer messages. All three stages share
`llm_max_in_flight`, clamped by `harvester_engine::llm::MAX_LLM_CONCURRENT_REQUESTS`
(10); the LLM worker's semaphore stays at this configured budget. Desktop uses `LLM_MAX_CONCURRENT_REQUESTS`
(default 10). Batch uses `--llm-concurrency` (default 10, maximum 10).

The reducer owns an effective cap for new article-model dispatch, reset to the
configured budget at each run start. A completion returning `RateLimited`, or
metadata showing any rate-limit retries (including a failed request ending with
a different provider error), signals pressure. A signal from a request
issued in the current cap epoch halves the effective cap, with a floor of 1, and
starts a new epoch at the next request id to be allocated. Older in-flight signals
cannot halve it again. Ten consecutive article-model completions without a
rate-limit signal raise the cap by 1, up to the configured budget; any signal resets
that streak. Requests already in flight above a lowered cap finish normally.
Stage selection and admission order remain the same in both hosts. The host's
`RunTimeline` reducer observer logs each change as `[llm-adaptive-cap]`; the
`[run-timing]` summary reports `min_effective_llm_cap`, `llm_cap_changes`, and
`rate_limit_retries`. The reducer uses no clock or logging effect for adaptation.

The LLM worker retries rate limits up to three times per request, separately from
its existing single transient-error retry. Each rate-limit wait uses Retry-After
capped at 20 seconds, or 2, 4, then 8 seconds with +/-25% jitter when no hint is
present. The request retains its worker permit and reducer slot during the wait;
Stop lets that wait and request finish. Exhausted retries return `RateLimited`.
Each wait is logged as `[llm-retry]` with its request id, attempt and duration, and
success and provider-error logs include transient attempt and rate-limit retry
counts. Run metadata retains `rate_limit_retries` on provider failures as well as
successes. Provider quota exhaustion is never
retried; the provider kit's generic retry classification remains unchanged.

The scheduler selects scoring, then summaries, then triage, in that fixed priority
order. Within each stage it preserves admission order. At stage admission, a current
saved result is applied immediately without a request slot, before queued new work is
dispatched. Priority among model requests is unchanged and is reconsidered after each
completion, including results that admit downstream scoring. A result that appears only
after admission can still be applied in dispatch without a slot, but the item remains
counted as new work. A freed slot goes to the highest-priority pending stage. Hydration
admits no scoring; eligible unscored articles are unfinished work until a run admits
them through this scheduler.

Scoring admission requires triage under the current triage key and a summary under
the current summary key, from the summary session or a current-key cache lookup.
Historical summaries found by URL cannot supply scoring inputs. Each scoring entry
retains its input-key digest and a frozen input snapshot while pending or in flight.
A changed digest replaces a completed or failed score. Pending entries update their
input snapshot without another admission count; in-flight entries keep
their original request until it settles. A same-digest admission is refused.
Successful summary sessions retain their cache
identity so scoring can validate their provenance.

The download engine caps each pipeline run at 500 started URLs. The LLM worker uses
`LlmQuotas` to decide whether a run can start another model call. Starting a
new run clears any model-dispatch halt and the displayed usage, then emits
`ResetRunQuotas`, which resets both engine counters before the run's first request, so
neither cap accumulates across runs in a long-lived app.

The download cap settles the refused job as deferred before fetching. The reducer
saves its URL in pending intake and queues it before new discoveries on the next
Full run. Only cancelled or deferred job history permits re-admission of a URL
that already has jobs. Deferrals count toward download-stage settlement and are
reported separately from failures in batch output, run logs, and the desktop notice.
An unexpected deferral after a job starts settles the job and emits a warning
effect with its ID and URL. The reducer keeps the URL out of pending intake
because the fetch may have written a file.

The worker reserves a call slot before sending a request. It refuses a reservation
when the call count has reached its limit or a completed response has taken input
tokens, output tokens or cost over a limit. A refusal spends nothing. The crossing
response and other responses already in flight keep their slots, count once and
go through normal validation and replay storage. Their usage can take the reported
totals above the limits, including the morning result's `cost_usd`.

A guard awaits each request task and sends its answer, including a fixed
worker fault on panic. Unwinding releases only an uncharged reservation.
Tracker locks recover the last usage even if poisoned. Poison closes command
intake and queued requests receive faults while outstanding calls drain.

The worker sends each completion and its usage snapshot together, in that order.
The snapshot identifies the first token or cost limit exceeded until the next reset.
The I/O bridge forwards usage to the reducer first so the final completion cannot
settle the run or dispatch more work before the halt and cost are visible. The
marker stops article-model dispatch until the next run starts, even when the
response has no article owner. The worker and reducer each count quota resets,
so the reducer ignores both usage and halt markers from an earlier generation.
The forwarder drains the reply channel and flushes any held completion before
reporting an unexpected closure. Explicit shutdown and last-handle drop mark
the closure as expected. A failed send answers only the unsent request.
If that answer or a tracker fault is the last reply, the run can settle
before channel closure. A typed reason immediately blocks further dispatch
and publication for the run, preserving every other request owner. A task
panic on a healthy worker counts as one system failure.
With no worker configured, I/O also reports the stop because no forwarder exists.
The reducer disables AI until restart, retains usage and saved replies, then
settles remaining owners through normal completion handling without saving
a result. The active run's worker halt outranks all halts except access refusal.
Metadata reloads and new runs preserve the session's restart notice.

A refused reservation follows the existing call-count refusal path (`SessionBudget`).
The engine treats HTTP 404, 408 and 5xx, network errors, timeouts, unreadable
provider JSON, missing choices, configuration errors, missing prompts, template
rendering errors, replay persistence failures and worker faults as system
failures. The provider scrubs both unreadable replies and unusable message
text. Unusable text, filtering, oversized input and validation failures are
content failures. A summary with an empty company, technology or product name, or
with more than eight key points, is not one of them: the blank names and the extra
points are dropped, logged with the request, and the rest is kept. Other 4xx
responses are also content failures except for access refusal (401 or 403) and rate or credit limits (429).

Two independent counters track article requests ending in a system failure
or exhausted rate-limit retries. Both start at zero when a run is created,
including runs with no initial articles. Only an article success resets them
during the run. Content failures leave both unchanged. Three failures of
either kind halt new dispatch. A failed send or terminal worker fault also
halts immediately, even before the stop announcement.
The desktop and plain batch name the last system failure with a short label
such as `HTTP 503`. Provider bodies stay out of the halt and its notice.

Access refusal outranks worker loss, which outranks a run quota. A run quota
outranks provider credit exhaustion, repeated rate limits and repeated system
failures. Among those three the first halt stands. A new run clears the halt.
The next interactive triage start clears provider halts. Clearing a halt
refreshes the unfinished-work count. Pending work fails without a saved
result, so the next run can retry it. In-flight requests can finish.
The access-refusal notice asks the user to check the API key and start another run.
If the worker also stopped, the desktop and plain batch instead advise restarting Harvester.
A run that settles while halted carries the halt's
explanation in its completion notice (`ai_stopped_message`), which the desktop shows as
"Run stopped early" in the warning colour instead of a normal completion. Sources that
fail to poll during a run are kept with their error on the run's progress, and the
completion notice summarizes them (`source_failure_message`: failed of polled, grouped
by error, most common first, a few source names per group). Brave HTTP refusals name
the account action: 402 says to check the plan and billing, 401/403 the API key.
Completions from replaced sessions do not create a scheduler halt.

### Identity-based completeness

The pure classifier evaluates each pre-triage window member by its URL and content
hash. The reducer uses the same current-key builders as article dispatch: triage must
hit its current cache key, summaries must hit their current summary key, and signal
scoring must hit the key built from those current upstream results. A stale or failed
stage result does not make the member complete. Pre-triage exclusions and articles
below the applicable priority cutoffs do not request model work. Admitted pending,
and in-flight work is reported as in progress, including a pending
stage entry that has not yet received its dispatch-time key. Unadmitted work is only in
the completeness summary and never enters a stage queue or `pipeline_activity()`.

`AppState::unfinished_stage_verdicts()` reports the triage, summary, and scoring
verdicts for one URL and content-hash identity. A downstream verdict is Unknown
until its current-key upstream result exists. The aggregate uses the first
actionable stage for each member. `AppState::unfinished_work()` reads a stored
aggregate with counts for each classification, the number of window articles
needing an unadmitted stage, and an upper-bound
call estimate: three calls per article needing triage, two per article needing a
summary, and one per article needing scoring. It is Unknown until the article-stage
prompt metadata and contexts are available. Relevant state mutators advance an
input revision. The reducer rebuilds the aggregate after global inputs or broad
session changes and refreshes the affected identity after an article completion,
along with identities affected by cache eviction. A quota halt rebuilds it after
pending entries are failed. View and snapshot construction only read state and
never recompute this aggregate.
Scheduler probes do not mutate session cache keys when they are already equal,
or fail already-empty pending queues. Waiting for occupied model slots and draining
a quota halt therefore do not invalidate the aggregate on every host message.

The triage cache keeps a skipped-from-persistence alias index keyed by content
hash for current-metadata lookups, including compatible dated model aliases.
Cache hydration, writes and eviction keep it aligned with authoritative entries.

The live triage session indexes article URLs to their positions, preserving first-entry
lookup and first-completed-result precedence when duplicate URLs occur. Pre-triage
indexes the first filter entry by URL and stores its unresolved-review count; set,
merge, replacement, and manual-decision operations refresh those values. The
reducer owns one saved-results index over the union of the checkpoint window and
Last 24h, with explicit window membership. Startup effects publish root article
metadata (including content hashes before the checkpoint), prompt contexts and
metadata, and loaded result stores through messages; reducers perform no I/O.
Each entry resolves current-key triage, summary and scoring, including scoring's
upstream summary digest, plus the newest saved summary under any key for its hash.
Rows, priorities, Results, reading-pane summaries and archive readiness read this
index without walking result stores during view construction. Stale keys remain
stored but are invisible to those current-key consumers. Live sessions still drive
run progress and the running-triage ordering rule.
Saved-results window membership follows corpus frontmatter, including missing
or malformed fetch dates. The exporter and archive-window metadata scan skip
and log article files with no frontmatter or an empty `url`, `title` or
`fetched_utc`, excluding them from `window_count` without failing the export.
An unavailable selected article is replaced by its first surviving folded
member; without one, the export holds one fewer document. A present but malformed
(unparseable RFC3339) fetch date remains inside the export window. Time-scoped
article lists still exclude jobs without a valid fetch time when their time reference is known.
Both time-based lists report the same number of recorded successful downloads with no fetch date,
regardless of search. The undated count is zero in Results and when the time reference is unknown.
Startup selection
restoration is discarded once a run is active, so late hydration never navigates
during a run. Keyless
and keyed startup share prompt-model defaults and model resolution.
Restoration uses the job lists' fetch-time rules, so an undated archive member
does not become a selected article hidden from the remembered time-scoped tab.
One reducer-owned `StartupReadiness` record tracks checkpoint, prompt metadata,
prompt contexts, all three result stores and the initial article window. Inputs have
pending, loaded and failed outcomes; the window distinguishes pending, loaded with
pre-triage verdicts applied, empty (no completed jobs to load) and failed. The corpus
scan alone does not resolve that window. Any failure makes the meter unavailable;
otherwise it waits while an input is pending and becomes ready once all complete.
Selection restoration uses the same record's settled-with-articles predicate: no
input remains pending and the initial window is loaded with pre-triage applied.
It tolerates failed contexts, metadata or stores, but never restores into an empty
or failed window.

Archive selection and processing remain window-bound.
Each manual exclusion belongs to the last known durable checkpoint. It ends
when that value changes in either direction, including a manual edit or a
full-mode export. A desktop toggle during export still uses the old value
until the save succeeds. Save replies carry their order under the checkpoint
write lock. A superseded save can move the exclusion reference even though
only the latest request settles the desktop status.

In version 1 of `.signal_candidate_overrides.ron`, each key has an optional
`window`. An absent window means unassigned. A window with no date means a
known empty checkpoint. The first valid load assigns unassigned entries.
Unreadable files, malformed files and invalid dates leave the reference
unknown. A successful move before the first load ends unassigned entries.
Older builds ignore the field and drop it on rewrite, so every move must
remove ended entries from disk. A single worker writes whole sets in
`PersistSignalCandidateOverrides` order and flushes on shutdown. A failed
write is logged and reported to the reducer for a rewrite on the next change.
Startup also removes dated entries that disagree with the checkpoint.

The pure signal selection groups all above-threshold canonical keys before
exclusions, removes the named exclusions, then folds identical clean-text hashes
by tier, score and URL before electing same-event representatives. Unknown hashes
and the SHA-256 of empty clean text never cause an identical-content fold.
Content followers retain reason `identical_content` under the final representative,
including when their surviving copy is later folded as `same_event`; all membership
stays in representative election order (tier, score, URL).
Slug-only normalization folds compound names and aliases, removes
noise and quantities, and requires a shared lead plus class-specific object
evidence (or three shared objects without disjoint event classes). Explicit
period, year and version differences veto a merge, including fiscal `fqN`/`fyNN`
forms, dotted model generations and letter-suffixed versions. Parameter sizes
preserve the preceding generation, while rounded loan amounts do not veto.
Period-derived `quarter`/`half` objects never become the lead. Compound company
names keep their trailing words out of evidence; singular `sale` is an ordinary
object, while plural `sales` remains results evidence. Keys are bucketed by lead in
ascending byte order and grouped by complete linkage, so every member must match
every other member. Same-event members retain their own raw slugs with reason
`same_event`. Exclusions remove only articles with the named canonical key;
excluding a representative promotes the next eligible member. Candidate rows count
their canonical-key group's above-threshold members minus one, even for a
below-threshold row whose key matches that group. Identical-content twins from
other key groups do not enlarge this count. The kept gist follows the article's
final exported representative.
The dialog pins the signal selection and its membership, and a full-mode URL
list folded by known non-empty clean-text hashes beside the triage corpus.
Full mode keeps the earliest corpus-ranked copy and records its followers as
`identical_content`, with no same-event collapse. Its article count and token
estimates use this folded list. The dialog also pins four counts at the click. The scored-mode
exclusion count is the number of actionable, above-threshold current-key scores removed by the
active exclusions. The full-mode exclusion count comes from the full-mode pin, counting a folded
document once if its representative or any identical-content follower has an excluded current-key
score at any threshold. The successful-score count covers actionable window articles with
current-key scores. The failed count covers actionable window articles whose session scoring
state failed and whose current-key score is missing. The dialog-ready message reuses all four
counts from the pin. The full-mode labels describe the folded archive size.
Full mode and the missing-signal-snapshot fallback
export that same full-mode pin with its membership; triage coverage notices retain
their original population. Submit sends the chosen
membership through `ArchiveRequested`, with annotations and summaries covering
members too. The exporter promotes the first surviving member if its selected
representative is missing, and writes the additive `folded` headers and bounded
`unexported_folded` index counts described in `ArchiveExportFormat.md`.
Annotations use current-key results and the matching stored triage model; the
priority snapshot includes every window article with current-key triage, including
excluded and unselected articles.
Export bodies, dialog and header summary-token estimates use the indexed newest
summary under any key, with full article tokens when no summary resolves. The
legacy summary accessor still prefers a live session summary before that lookup.
The grouped `archive_meter` counts only selected saved current-key scored articles
that are actionable and in the checkpoint window, applying the score threshold,
manual exclusions, identical-content folds and merged same-event group
representatives. It shows the
recomputed selection count, which may decrease when a newly scored key regroups
existing articles. Only the dialog pin fixes a selection for one export. It never
falls back to the triage corpus. The meter shows the count picked for the next brief with no
target or bar. Its summary-token estimate uses the same newest-summary-for-content-hash rule
over just those selected articles.
Its backlog counts actionable window articles missing current-key triage, summary
above the summary cutoff, or scoring at or above the scoring cutoff. Failed attempts
remain unfinished; settled articles below the cutoffs do not count. Pending startup
reads Loading with zero count, estimate and backlog; failed startup reads Unavailable
with the same zeros. Ready startup reads NotScoredYet when no actionable window
article has a current score, otherwise Scored even when none is selected. The Run
idle line uses the meter's selected count and the number of recorded successful downloads,
including downloads with a missing file. Loading and unavailable results show a dash in the
meter and omit the picked count from the idle line. Results sorts scored outcomes first, followed
by Scoring, Waiting and Failed rows. Waiting covers system and other run-level failures, and
Failed covers content failures. Both carry the reason, and a saved current-key score takes
precedence over a session failure. The Waiting retry flag uses the corpus window membership
shared with the load worker, a completed download, pre-triage inclusion and current scoring
inputs above the summary and scoring cutoffs. Archive-dialog coverage and export
defaults retain their own corpus counts and fallbacks.
The desktop Results list presents up to three themes per row and gives the rest as a count.
The selected article still receives the full theme list.
Global configuration and checkpoint changes rebuild membership and current keys;
saved completions refresh affected entries, and clock movement expires Last 24h
entries outside the window. The index is derived state, never persisted.

Each job stores its canonical archive URL key when its URL is created or changed.
The reducer maintains a job-token index on restore and token progress; duplicate
canonical keys retain the later job's tokens. The view and archive dialog use one
token-estimate helper and read this index without rebuilding it. These indexes are
derived state, are not persisted, and do not perform a window scan on article
completion.

The pure reprocess-notice evaluator uses named defaults: more than 150 previously
in-window articles needing work, or an estimate strictly greater than 50 percent of
the remaining session call quota. Equality at either threshold does not trigger the
notice. Recording the result at initial admission, logging it, and displaying it are
owned by the run surface and host lifecycle. Batch startup reduces metadata and the
restored article window before its first intake cycle, then prints the stored
unfinished count. A host prints the reducer-recorded notice after initial admission.

## Determinism and robustness
- Stable ordering, identifiers, and output formats keep behavior reproducible.
- Corpus schema changes are versioned through `CORPUS_SCHEMA_VERSION` and documented in `docs/CorpusFormat.md`.
- Resource usage is bounded by quotas and budgets.
- All failures are surfaced as explicit outcomes and never silently ignored.

## Security and trust boundaries
- External content is untrusted and treated as data only.
- Persisted data is untrusted when reloaded.
- Model outputs are untrusted until validated and never cause side effects directly.
- All I/O flows through effect handling with policy checks.

## Planned evolution (aligned with current plans)
- **Reading pane:** render the selected article summary and open its extracted links through reducer-resolved browser effects. Download progress carries stage, bytes and tokens, without article previews.
- **Automation path:** future input sources (such as feeds) and scheduled runs remain subject to the same unidirectional flow and security boundaries.

## Crates and purposes
- **harvester_batch:** command-line and scheduled batch host orchestration.
- **harvester_core:** domain state, update logic, and the single desktop view
  projection. `AppState::view()` emits the 27 top-level fields consumed by desktop IPC schema 23,
  including AI availability, run controls, the downloaded-article count and the four-field
  archive meter (selected count, token estimate, unsettled count and status). It builds the scoped, capped
  desktop job list and one selected-job record with extracted links directly.
  Summary bodies use the single `SummaryMarkdown` body key. Workspace navigation,
  trends, the entity index, article previews and link download controls are removed.
- **harvester_engine:** content processing pipeline and LLM-related workflows.
- **harvester_io:** shared runtime paths, effect execution, and persistence. Its
  `EffectRunner` owns an injected runtime-persistence sink, so the same effect
  boundary services both hosts while write-free modes can choose a no-op sink.
  `harvester_io::host_bootstrap` is the shared home for executable-host startup
  and state hydration, including the shared environment check for AI
  availability. `harvester_io::run_lock` uses one `.harvester.lock` per output
  folder across the command-line host, desktop host, and IPC probe. Lock
  metadata identifies the holder, and a competing start reports its host, PID,
  and start time. `source_loader` reads the registry entry by entry: unknown or
  removed source types are skipped with a warning that identifies their
  registry path, position and readable id, while valid entries load with existing validation.
  File and CuratedList remain supported source types.
  Runtime persistence contains URL, tokens, bytes and fetch time per completed job,
  pending intake and both geometry pairs. Only desktop logical inner dimensions
  restore geometry; legacy window dimensions remain readable and carried forward.
  Desktop, batch and import each read `.harvester_state.ron` once under
  `RUNTIME_IO`. The desktop uses that read even for its initial window size.
  Jobs, pending intake, both geometry pairs, view settings and recovery markers
  come from one parse. A missing file starts a new history. Other read errors
  are logged per attempt and retried after 250 ms and then 1 s.
  `Missing`, `Loaded` and `RecoveredAfterVerifiedBackup` grant a shared
  `RuntimeStateWriter`. Only the startup read constructs it. A parse error
  requires a verified dated backup before starting from defaults. If that
  fails, recovery reports both errors separately from an unreadable file.

  **Sessions without a runtime writer.** An exhausted read or failed recovery
  leaves the original bytes unchanged for the entire session, even after a lock
  clears. `RuntimeStateUnavailable` sets `RuntimeSaving::Withheld` and settles
  the initial article window as `Withheld`. Other startup inputs still settle
  independently. The notice names the history file and error, explains what
  the session cannot save, and advises restarting. For a read failure it
  suggests checking whether another program has the file open. For a backup
  failure it suggests checking disk space and folder permissions. The desktop
  displays the notice below the Run controls and adds why the buttons are disabled.
  The header shows checkpoint status, with ordinary runtime notices as a
  fallback. IPC 21 carries the Add URLs availability, Run and Archive reasons,
  and the warning. The reducer refuses Run, Resume, URL submission and desktop
  archive open and submit requests. The article list starts empty because it is
  built from history.

  Batch prints the runtime notice to stdout at startup and in the final summary
  when it reaches one. Plain batch and import exit 1 before polling or importing
  if saving is withheld at startup. They also exit 1 if saving is withheld
  later, and print the notice in the final summary. A morning run with saving
  withheld at startup resolves its archive window and skips polling. Its gate
  reports `cycle_failed` (exit 20) with `runtime_state_unreadable`, leaving the
  archive and sidecar untouched. The gate and the intent-save acknowledgement both
  block publication if the first save has refused a history file that appeared
  after startup. A refusal that reaches the host after publication has started
  leaves the published result intact, and batch prints the notice.

  A later normal start restores the original jobs and pending URLs. Paid results,
  links, seen sets, checkpoint, overrides and blacklist operate independently.
  The reducer continues to emit persistence effects so the worker can save the
  blacklist.

  **Domain block list.** Desktop, batch and import hydrate `.domain_blacklist.ron`
  once, sharing the runtime state's read retry schedule. Each host passes the same
  startup-granted block-list writer to its persistence paths. An unreadable file or
  a failed backup withholds that writer for the session. If the contents fail to
  parse, Harvester verifies a dated copy of the bytes it read, shows an advisory
  naming the copy, and uses the startup-granted writer to replace the damaged file
  with an empty list. If the replacement fails, Harvester logs the error and the
  first later save can replace the damaged file. A blank file also starts an empty
  list. The first save can replace the blank bytes observed at startup. If the path
  was absent at startup, the first save uses an atomic create that preserves any
  file that has appeared there.
  A changed blank file or a file that appears before creation triggers a single
  advisory and withholds further block-list saves for the session. The desktop
  shows these advisories in the existing checkpoint status field and batch prints
  them. Block-list notices leave run, intake and export eligibility unchanged.

  `PersistenceSnapshot` captures slim records without cloning job links.
  The writer serializes publications and keeps the last hydrated or successfully
  published state. If the file was missing at startup, the first save creates
  it only if the path is still free. If a file is already there, the writer
  preserves it and refuses further saves for the session. The first refusal
  sends a dedicated action that withholds runtime saving and displays the same
  desktop controls and warning as an unavailable start. Active work can finish.
  Migration failures send an advisory notice because each save retries the
  migration. Geometry changes go through the same writer and use its held state. No save
  reads the active file. Slim saves neither verify backups nor enumerate
  article-link files.
  job_list_mode and selected_article_url are optional serde-default fields: old files
  load and older readers ignore the additions. Startup restores selection after no
  startup input remains pending and the initial article window is loaded with
  pre-triage applied; settled failures are tolerated, and the article must belong to
  the restored tab.
  Search and scroll are not persisted. Tab or selection changes emit PersistRuntimeState;
  the existing 350 ms debounce and 2 s maximum interval coalesce writes, and close
  flushes the worker. Geometry saves preserve the remembered view.
  Extracted links live in .article_links/<SHA-256 of canonical archive URL key>.json.
  Each record keeps URL, anchor text (text) and link kind. Selection emits
  LoadArticleLinks only for successful jobs with no resident links;
  ArticleLinksLoaded fills only the still-selected matching successful job.
  Error replies are logged with job and URL context and ignored; empty replies
  never replace non-empty resident links.
  The selected-job record shape in IPC 15 remains unchanged, and browser opening
  stays reducer-resolved.
  Successful downloads with links emit StoreArticleLinks before PersistRuntimeState.
  The persistence worker publishes queued link effects in order before the associated
  slim runtime snapshot, off the reducer loop. Empty lists create no link files.
  Only the writer can migrate legacy links. It retains the original bytes and
  SHA-256 from startup. While migration is pending, every publication, including
  a geometry change, first retries migration from that original. A failed
  link write, temporary file operation or replacement blocks publication.
  The first refused save sends a RuntimeStateNotice to the header explaining
  the failure and automatic retry. Later refusals log the error without
  repeating the notice. A successful retry proceeds with the requested save.
  Migration copies the original state to a pinned temporary, flushes and verifies
  length and SHA-256, then publishes .harvester_state.pre-slim.ron without overwriting
  an existing backup. It atomically writes each article's links before verifying and
  atomically replacing the slim active state. links_in_store defaults to false in old
  files; older readers ignore it and default absent links to empty. Backup and slim
  temporaries use .harvester_state.pre-slim-partial-*.ron and
  .harvester_state.slim-partial-*.ron. On restart these temporaries are discarded;
  an identical backup plus old active state resumes link publication, while a slim
  active state completes migration. A mismatched or unreadable existing backup stays
  untouched; migration publishes an additional verified byte-identical backup named
  .harvester_state.pre-slim-<UTC timestamp>-<collision counter>.ron and continues.
  An unparseable original is likewise backed up under a unique dated name before
  migration continues from default runtime state. Publication never overwrites a backup.
  Retries in the same session reuse the verified backup. Each fallback returns
  one backup notice through RuntimeStateNotice and the
  existing rendered status field (checkpoint_status_message), with no new IPC field.
  Re-migration skips empty link lists and merges valid stored records with restored
  links. If an existing link file cannot be read for the merge, migration logs
  the failure, leaves that file untouched and continues with the other articles.
  The verified backup preserves the skipped links. After successful migration,
  startup restores jobs without embedded links. Display skips malformed link files,
  and individual malformed records are logged and skipped. No owner backup
  is deleted. Startup recovers missing fetch times by reading only leading frontmatter
  blocks in root and legacy linked articles, without reading or preparing their bodies.
  FetchTimeRecoveryCompleted immediately emits PersistRuntimeState with recovered
  dates and fetch_time_recovery_done (serde default false). Normal saves preserve
  that marker, so later startups skip recovery even when unrecoverable jobs remain.
  `ImportHistoryRestored` retains a separate history base in reducer state,
  including pending intake, view settings and the recovery marker. Restoring it
  requests no refresh. Only arrivals enter active jobs and Resume processing.
  Any recovery save is emitted before arrivals. `ImportSettled` emits the merged
  save through the same worker. Every import snapshot appends arrivals to the
  saved jobs in order and preserves the base settings.
  Geometry saves on slim state skip migration. Jobs still without a date remain hidden in time-scoped desktop lists,
  counted in the existing note, retained on disk and protected from duplicate intake.
  There is no indirect-link intake pool or linked-page download/delete workflow.
  Runtime snapshots retain pending intake first, then append jobs in ID order
  whose stage is `Queued` and whose outcome is absent. The first spelling of
  each normalized URL wins, including in import history. Capture leaves live
  intake unchanged. Enqueue and removal from the saved retry list trigger
  snapshots. Cancellations after Stop leave that list unchanged and skip
  redundant captures. Successful completions still save. The rendering dirty flag
  alone does not save. The worker coalesces updates for 350 ms of quiet with
  a two-second maximum interval under sustained updates.

  Stop also preserves never-started jobs and late poll replies in live intake.
  A crash or second interrupt recovers only the last completed write. An
  in-flight job is excluded once progress reaches the reducer and the new
  snapshot is saved. An earlier snapshot may still show it queued, so a retry
  may produce a second article file. The next Full run ingests pending URLs
  before polling. Pending URLs are released from deduplication when they have no
  job history or every prior job ended as Cancelled or Deferred. Resume processes
  unfinished window work without fetching pending-intake URLs.
- **harvester_ui_bridge:** Tauri-free IPC projection, intent decoding, asset
  confinement, and the core-thread boundary for the desktop host. Its snapshot
  IPC 15 projection carries only fields and rows the page consumes; removed
  intents and body keys fail decoding. IPC 22 adds download deferral counts and
  the run-finished notice for URLs held by the limit. It also carries the
  `Cancelled` and `Deferred` outcomes in desktop job rows and the selected job.
  The driver does not capture
  state for I/O. `ShowArchiveDialog` is intercepted for the host and never
  reaches the effect runner.
- **harvester_ui:** non-default Tauri desktop host. It serves only the built frontend bundle through the confined `harvester://` scheme, sends restricted `UiIntent` values to the core-thread driver, and services effects only through `harvester_io::EffectRunner`. The bridge's snapshot projection and host-serviced `ShowArchiveDialog` boundary keep Tauri out of core/reducer logic.
- **engine_logging:** shared logging setup used across the workspace.

## External dependencies (selected)
- **reqwest:** HTTP fetching with TLS.
- **tokio:** async runtime and scheduling.
- **serde / serde_json:** structured data serialization.
- **url:** URL parsing and normalization.
- **html2md / scraper:** HTML extraction and conversion.
- **chrono:** timestamps and time handling.
- **thiserror / anyhow:** error modeling and context.
- **log / simplelog:** logging facade and output.

## Glossary
- **Message:** a discrete intent or result that drives state changes.
- **Effect:** an I/O request issued by the update step.
- **State:** the single source of truth for application behavior.
- **View snapshot:** a read-only projection of state for rendering.
- **Pipeline:** the ordered stages that transform external content into outputs.
- **Replay:** write-only model request and response records retained for forensic review.
