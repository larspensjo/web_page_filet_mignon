# Decision Log

## Purpose

This is the append-only record of settled repository commitments. It records intent for architecture, API, product, technology, workflow, safety, and scope decisions that are intended to remain stable.

## How to use

Add a dated entry when settling an architecture or crate-boundary commitment; the corpus contract (`docs/CorpusFormat.md`, `CORPUS_SCHEMA_VERSION`); product behaviour intended to remain stable; a technology or library choice; a safety or scope boundary (including `docs/ThreatModel.md`); a project-wide naming, structural, or coding convention; or a reusable rule learned from an incident.

Do not add implementation summaries, changed-file lists, or test results (git history records those); ordinary bug-fix postmortems except for a reusable rule; tentative ideas; unaccepted plans; or speculative alternatives. The log records intent, not implementation status.

Committed entries are never edited. Record a reversal or material refinement as a new entry that references the earlier entry.

## Entry template

```md
## YYYY-MM-DD - Short decision title
Decision: The commitment, written in the present tense.
Context: Why the decision was necessary and why this option was chosen.
Consequences: What this permits, requires, postpones, or rules out.
Refs: Optional requirements, architecture documents, issues, or earlier decisions.
```

## 2026-08-31 - Use separate decision and engineering records
Decision: `docs/DecisionLog.md` is the append-only record for settled commitments, while `docs/EngineeringDiary.md` records implementation narratives and bug fixes.
Context: The repository needs durable decision memory without mixing commitments into implementation summaries.
Consequences: New commitments are recorded here; diary `Type: Decision` entries are retired; the existing diary remains historical record and is not migrated.
Refs: docs/plans/Plan.TauriDesktopUi.md (Decision records; Phase 1a)

## 2026-08-31 - Retire pre-triage manual overrides
Decision: Pre-triage manual overrides are retired because their only producer belongs to the dropped Triage Review surface.
Context: Invisible, uneditable persisted decisions would be worse than removing a mechanism that no remaining host can create or inspect.
Consequences: Shared startup hydration does not load manual overrides; persistence continues to round-trip the existing field until its planned phase-7 removal; future manual curation is a re-implementation item.
Refs: docs/plans/Plan.TauriDesktopUi.md (Retiring pre-triage manual overrides; Phase 1a)

## 2026-09-03 - Enumerated root desktop build surface
Decision: The workspace enumerates root build targets through `default-members`; the future `harvester_ui` window crate is a workspace member but never a default member.
Context: Root Cargo commands must keep their existing Rust-only surface while allowing the window host to require its independently built frontend and WebView2.
Consequences: `cargo build`, `cargo test`, and root clippy do not require Node or WebView2; the Tauri-free bridge remains in the root surface.
Refs: Cargo.toml, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-04 - Desktop window serves built local assets only
Decision: `harvester_ui` serves a disk-built frontend through its confined custom URI scheme and never starts a dev server or loads remote content.
Context: The desktop host holds user workflow state and may receive scoped secrets through the launcher.
Consequences: Bundle/schema mismatches are blocking errors and launcher builds the frontend before the host binary.
Refs: docs/ThreatModel.md, crates/harvester_ui, frontend/

## 2026-09-04 - Desktop intents are a restricted vocabulary
Decision: The web UI talks to core through `UiIntent`, never by deserializing the internal `Msg` enum.
Context: The renderer displays untrusted harvested content while reducer messages include privileged result and effect paths.
Consequences: IPC decoding is fail-closed and host-stamped context remains outside the web payload.
Refs: crates/harvester_core/src/ui_intent.rs, crates/harvester_ui_bridge/src/ipc.rs

## 2026-09-04 - Native failure dialogs use rfd
Decision: The desktop host uses `rfd::MessageDialog` directly only for pre-window GUI-lock refusal.
Context: The GUI lock must fail before Tauri creates any window or app handle.
Consequences: The host has no dialog-plugin IPC surface and can name the lock holder before window creation; an in-window driver failure rides the snapshot contract instead.
Refs: crates/harvester_ui/src/host.rs

## 2026-09-04 - Desktop hosts persist distinct window geometry
Decision: The Tauri desktop host persists logical inner dimensions in its own optional state fields; the legacy host keeps its existing outer-frame dimensions and persistence path unchanged.
Context: Sharing one pair of dimensions made DPI conversion compound across Tauri launches and gave the two hosts incompatible meanings for the same persisted values.
Consequences: Existing state files remain compatible, each host restores only its own geometry, and the separate Tauri fields remain until phase 7 removes the legacy window-size contract.
Refs: crates/harvester_core/src/msg.rs, crates/harvester_io/src/persistence.rs, crates/harvester_ui/src/host.rs

## 2026-09-06 - Desktop job list has two modes
Decision: The desktop job list offers SinceCheckpoint by default and Results; it offers no unbounded All mode.
Context: All was unused and makes the desktop list unbounded at corpus scale.
Consequences: `JobListMode::All` is removed from the desktop wire vocabulary. The frozen Win32 `JobListScope::All` remains until phase 7, and older articles are reached through archived output files.
Refs: commits 5335ee1, e8b8da8; crates/harvester_core/src/tabs.rs

## 2026-09-06 - Desktop IPC carries only renderable job rows
Decision: The desktop snapshot carries only scoped, searched, capped job rows and one selected-job record; the filter lives in core, not in the page.
Context: The previous full view carried all 9,475 jobs (about 3.4 MB) to render about 110 rows.
Consequences: Scope and search have one reducer-owned definition, the page cannot render a row core did not send, and the cap selects the newest rows after search. If scoped lists regularly exceed the cap, `fetch_job_rows` is the upgrade path rather than a larger cap.
Refs: commits 5335ee1, e8b8da8; `DESKTOP_JOB_LIST_MAX_ROWS`; docs/EngineeringDiary.md (2026-09-06 desktop job-list projection entry)

## 2026-09-06 - An empty desktop job list after archive is correct
Decision: An archive that sets the checkpoint leaves the desktop job list empty until new articles arrive; older articles are reached through the archived output files.
Context: This matches the user's archive workflow and makes the scoped, capped projection safe.
Consequences: The UI treats this as a distinct correct state, not an error, and distinguishes no jobs yet, nothing since checkpoint, and no search matches.
Refs: commits 5335ee1, e8b8da8; frontend/src/App.tsx

## 2026-09-06 - IPC probe isolates each measurement case in its own window
Decision: The IPC probe runs each measurement case in a freshly created webview window, closing the previous window only after the next exists, so frame health is gated per case.
Context: Per-case isolation is required because averaging a healthy case with a failing case hides regressions: equal frame counts with 0% and 3% slow frames produce a passing 1.5% average. Navigating the existing window was implemented and found not to work: WebView2 returned success from `navigate()` and silently discarded it, confirmed when the custom-protocol handler served seven asset requests for the initial load and zero after navigation.
Consequences: `crates/harvester_ui/capabilities/default.json` permanently carries a `probe-*` window-label glob so probe windows can receive events. Its permission set remains `core:default`, which grants no window creation, closing, or destruction; no production window uses that label; and capabilities cannot be conditional because they are embedded at build time. Because Tauri exits when the last window closes, create-before-close is required.
Refs: commit 77cba9a; crates/harvester_ui/src/probe/, crates/harvester_ui/capabilities/default.json, docs/ThreatModel.md

## 2026-09-07 - Run progress is accumulated in the reducer
Decision: Run progress is a reducer-owned accumulator rather than a derivation of live session state.
Context: Poll, download, and pre-triage state is intentionally discarded at stage boundaries, so a derived timeline would erase completed stages.
Consequences: A run reset occurs only at a new accepted run, progress timestamps use host-observed time, and the bounded activity feed is retained in the desktop snapshot.
Refs: crates/harvester_core/src/run_progress.rs, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-07 - One completion query serves both hosts
Decision: `pipeline_activity()` decides pipeline settlement for both GUI and batch hosts, and signal scoring is part of that query.
Context: The previous batch-only status omitted asynchronous signal scoring and could settle while Results was still changing.
Consequences: Deferred work remains non-blocking, while pending and in-flight signal work blocks completion consistently in both hosts.
Refs: crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/state/run_progress.rs, crates/harvester_core/src/state/batch.rs

## 2026-09-08 - Desktop activity feed holds 50 entries
Decision: `ACTIVITY_FEED_CAPACITY` is 50, lowered from the proposed 200 on measurement; raising it again requires evidence that the per-envelope payload got cheaper, not a preference for more scrollback.
Context: The plan proposed 200 assuming ~150 bytes per entry. Real entries average ~245 bytes, so a full feed added ~49 KB to every envelope at 20 emissions/s and held the desktop page a steady two generations behind, failing the probe's `latency_ms_p95 < 100` gate on two consecutive runs (typical-scope 125/319 then 115/290 ms against a phase-1d baseline of 10/16 ms on the same WebView2 runtime 152.0.4191.66). Every case gained the same ~105 ms, including the 1.2 MB selected-links case, which identified queue backlog rather than serialization cost as the mechanism. Open Question 2 pre-authorized exactly this response.
Consequences: The activity feed is a live ticker with short history rather than a several-minute record; the gated envelope falls from 124 KB to 88 KB and the gate passes at 13/17 and 14/20 ms with backlog back to 1/1. Every code reference to the cap is symbolic, so the capacity is a one-constant change. If a later phase wants deeper history it needs a different delivery shape - the feed not re-sent in full on every snapshot - not a larger constant.
Refs: crates/harvester_core/src/run_progress.rs; docs/plans/Plan.TauriDesktopUi.md (The bounded activity feed; Open Question 2); docs/EngineeringDiary.md (2026-09-08 phase 2 entry)

## 2026-09-08 - Desktop reading pane is summary-only
Decision: The desktop reading pane presents the selected article's summary only; its source line opens the original article in the external browser instead of rendering article text inside the window.
Context: The desktop snapshot has no article-text field. Its `preview_text` is a best-available analysis string, while the actual extracted text is session-only and absent for jobs restored from persistence. Adding article text would require a new persisted IO path that the desktop plan deliberately avoids.
Consequences: The body protocol gains no new `BodyKey`, `ReadingPaneMode` and `UiIntent::SetReadingPaneMode` are unused by the desktop page pending phase-7 cleanup, and article text is never rendered inside the key-holding window, narrowing its untrusted-content surface.
Refs: docs/plans/Plan.TauriDesktopUi.md (Information architecture; Phase 3; Phase 7), docs/ThreatModel.md (boundary 2)

## 2026-09-09 - Desktop runs never navigate the user
Decision: The desktop UI never navigates the user during a run; completion is surfaced as a dismissible notice in the run surface.
Context: Triage and job selection still serve the frozen Win32 host's tab model, but the new desktop workspace is a reading surface that must remain stable while background work changes the corpus.
Consequences: The Tauri frontend renders projected run progress and `run_completion_notice` without shadow navigation state, and dismisses completion through `UiIntent::DismissRunFinishedNotice`; the legacy `AppTab`/`LeftTab` jumps remain until phase 7.
Refs: docs/plans/Plan.TauriDesktopUi.md (Navigation, and the Trends trap; Phase 4)

## 2026-09-09 - Desktop job list triage ordering
Decision: The desktop job list is ordered by triage priority descending with unrated rows last; while triage is running it falls back to stable selection order (`job_id` ascending), then re-sorts by priority once triage settles. The row cap still selects by recency, so ordering never changes which rows are visible.
Context: Priority is the user's triage signal, but result completion can arrive incrementally while the reader is scanning. The cap must remain a delivery bound and cannot let an old high-priority job displace a more recent row.
Consequences: Core owns the display order after scope/search/cap selection, and the frontend renders the supplied array without sorting, re-ranking, or holding a shadow order. Active triage uses selection order until the priority re-sort at settlement. Because the cap is applied first, a high-priority article older than the 400 most recent in-scope rows can be absent entirely while newer lower-priority rows are shown.
Refs: docs/plans/Plan.TauriDesktopUi.md (Information architecture; Phase 3), docs/visual_design/VisualDesignSpec.md (Lists and Triage Rows), crates/harvester_core/src/state/view_builder.rs

## 2026-09-11 - Channel-2 payloads are contract fixtures too
Decision: Every `UiCommand` payload the frontend renders is pinned by a reducer-generated fixture under `crates/harvester_ui_bridge/fixtures/ui_commands/`, regenerated with the same `UPDATE_UI_FIXTURES=1` switch as the snapshot fixtures, and the frontend component tests render against that checked-in JSON.
Context: The archive dialog is not snapshot state; its data rides `UiCommand::ShowArchiveDialog`. A hand-written payload in a component test would drift from core silently, which is the failure the snapshot fixtures already guard against.
Consequences: Adding a `UiCommand` variant or changing a payload field fails a Rust test until the fixture is regenerated and a frontend test until the component is updated. The desktop frontend never opens the archive modal on its own; it only renders what channel 2 delivers, and cancelling stays a host no-op through `HostAction::CancelArchiveDialog`.
Refs: crates/harvester_ui_bridge/src/fixtures.rs (named_ui_commands), frontend/src/components/ArchiveModal.test.tsx, docs/plans/Plan.TauriDesktopUi.md (Testing strategy)

## 2026-09-15 - Harvester mark is pages into a solid funnel; no splash
Decision: The Harvester identity is three pages flowing into a solid terracotta funnel on a warm dark tile, drawn as SVG under `assets/identity/source/` with generated PNG and `.ico` outputs committed. The splash screen proposed in the identity plan is dropped.
Context: Three SVG candidates were compared at 16 to 256 px. The solid funnel kept its silhouette at 16 px where the outlined variant thinned out; the filled-funnel-with-output-bar variant read as a cocktail glass. The Tauri window appears quickly enough that a splash would add a second window and lifecycle without user benefit.
Consequences: Any icon change edits the SVG and re-runs `render.py`; raster outputs are never hand-edited. Colours are the existing design tokens, so the mark follows the visual spec rather than a separate brand palette. Remaining identity work is the small in-app mark and empty-state imagery.
Refs: assets/identity/source/identity-sheet.md, docs/visual_design/Plan.VisualIdentityAssetSystem.md (Status), crates/harvester_ui/tauri.conf.json

## 2026-09-16 - Desktop job list adds a Last 24h mode
Decision: The desktop job list offers Since checkpoint (default), Last 24h and Results. Last 24h shows jobs whose fetch time is within 24 hours of host-observed time, regardless of the archive checkpoint, and excludes jobs without a fetch time.
Context: The user collects over several days before archiving, and needs to see what recent downloads added. A "latest run" cutoff would need persisted run timing and batch wiring. A rolling window needs no new persisted data.
Consequences:
- Refines "Desktop job list has two modes". There is still no unbounded All mode: the new scope is bounded by time and by `DESKTOP_JOB_LIST_MAX_ROWS`.
- Scope and search remain core-owned, and one search query is shared by both list modes.
- The window slides by tick-driven view rebuilds, not a timer, and the view shows no window-start caption.
- The UI distinguishes a fourth empty state, "nothing fetched in the last 24 hours".
Refs: `crates/harvester_core/src/tabs.rs`, `crates/harvester_core/src/state/view_builder.rs`, `DESKTOP_JOB_LIST_RECENT_WINDOW_HOURS`.

## 2026-09-18 - Prompt Lab is deleted while briefing domain state remains
Decision: The briefing is dropped as a product deliverable but remains compiled,
tested domain state; Prompt Lab is deleted outright.
Context: Briefing capability remains useful for possible re-enablement, whereas
Prompt Lab was a development editor whose output is independently preserved in
hand-editable prompt and context files.
Consequences: The runtime prompt registry, metadata, and file-loading paths stay.
Prompt tuning would be a fresh implementation against a future UI.
Refs: docs/plans/Plan.TauriDesktopUi.md (Phase 7); crates/harvester_core;
crates/harvester_io

## 2026-09-18 - Host persistence is a reducer-emitted effect
Decision: Host runtime persistence is emitted by the pure reducer as a
`PersistRuntimeState` effect and serviced by `EffectRunner`; hosts do not
schedule state capture.
Context: The desktop driver previously inspected messages, captured `AppState`,
and handed snapshots directly to `PersistenceWorker`, leaving a second I/O path
outside the common runner boundary.
Consequences: The post-update snapshot travels with the effect, the runner owns
an injected persistence sink, and normal hosts supply the existing debounced
newest-wins worker while dry-run supplies a no-op sink. Dropping a runner flushes
pending state in batch and tests; the desktop runner remains process-lifetime,
so this change adds no desktop-exit flush and no new shutdown-loss window. Save
timing remains equivalent for the previously persisted job and blacklist
transitions.
Refs: crates/harvester_core/src/effect.rs,
crates/harvester_core/src/update/mod.rs,
crates/harvester_io/src/effect_runner/, docs/Architecture.md

## 2026-09-19 - The archive export is a versioned external contract
Decision: `archive.md` is a versioned contract with the portfolio model
(`../AI_portfolio`), currently `export_schema: 2`. `docs/ArchiveExportFormat.md`
is authoritative, and the fixtures under
`crates/harvester_engine/tests/fixtures/archive_export/` are shared bytes that
both repositories test against. Changes within a schema number are additive
only; a rename or a change of meaning bumps `export_schema`.
Context: The portfolio's `/process-archive` step re-derived clusters and
relevance from grepped titles while the scraper already held triage and
signal-candidate judgments. Article-only judgments belong to the scraper;
judgments that need the portfolio's private, changing state belong to the
portfolio, which makes the archive the boundary between them.
Consequences: The export carries existing judgments only and adds no model
call. `source_tier`, rationale, reasoning, draft gist and confidence are not
exported, because the scraper's outlet tier would be read as a portfolio
Methodology tier. Reserved marker lines in bodies are escaped, the trailing
index is authoritative for line offsets, and an index-only file is a
recognised archive artifact. The archive stays a generated artifact outside
the corpus schema, so `CORPUS_SCHEMA_VERSION` is unchanged. Fixture bytes are
exempt from line-ending normalisation.
Refs: docs/ArchiveExportFormat.md, docs/CorpusFormat.md,
docs/plans/Plan.ArchiveExportContract.md, crates/harvester_engine/src/export.rs

## 2026-09-20 - Archive coverage counters measure the exporter's window
Decision: The schema-2 index lines `window_count` and `unexported_by_priority`
count the exporter's own `since`-filtered, canonical-URL-deduplicated document
map, which includes harvested link-target pages under `linked/`, rather than
the policy-filtered pinned corpus or the per-document annotation map. The
reducer supplies a submit-time snapshot of every completed triage result it
holds; a URL missing from that snapshot counts as `unavailable`, never as
`untriaged`, and the reducer does not consult any cache by content hash to
fill the gap. Both lines are written only when the export has a `since` bound.
Context: The pinned corpus is already policy-filtered and annotations cover
only selected URLs, so either would hide the exclusions these counters exist
to reveal. Link targets are never triaged, so they land in `unavailable` and
enlarge the window; `docs/ArchiveExportFormat.md` states this so a consumer
does not read the bucket as "articles held back".
Consequences: The counters measure selection coverage, not recall; a recall
claim additionally needs the sampled review of withheld documents that step 3e
must define. The invariant `window_count = doc_count + sum(buckets)` is
structural and readers check it. New index data stays in name-keyed header
lines: index rows keep their six columns, so a seventh column would require
`export_schema: 3`. Narrowing the population later would change the meaning of
a number the portfolio already reads and would need a schema bump, whereas
adding a separate link-page counter remains additive and compatible.
Refs: docs/ArchiveExportFormat.md,
docs/plans/Plan.ArchiveExportContract.md (Phase 3, step 3a),
crates/harvester_engine/src/export.rs,
crates/harvester_core/src/update/archive.rs

## 2026-09-27 - Pipeline stages overlap in waves under one request budget
Decision: A run releases articles to the next stage in waves while earlier stages continue.
All article model work shares one synchronous request budget, dispatched scoring, then
summary, then triage. Batch API buffering has its own allowance. Completeness is judged per
identity under current cache keys, and scoring requires current-key upstream results. Model
requests are issued only inside a run.
Context: The concurrency cap, not stage order, bounds throughput once stages overlap, and
per-article streaming would dissolve the stage concept.
Consequences: Settlement counts intake-refresh demand and admitted work only. Stage sessions
and the wave ledger live for the process. Deferred results release downstream exactly once
through replay waves. Configuration is frozen per run. `batch_next_action` no longer exists.
Batch synchronous concurrency is capped at the worker's limit.
Refs: docs/Architecture.md, crates/harvester_core/src/pipeline_waves.rs,
crates/harvester_core/src/update/waves.rs, crates/harvester_batch/src/runner.rs,
crates/harvester_batch/src/runner/batch_runtime.rs

## 2026-09-27 - Stop halts new work and drains; export waits only for the run
Decision: Stop cancels queued downloads and issues no new model request. The in-flight
download and in-flight model requests finish and are kept. Never-started work becomes
unfinished. The next run may start without a restart. Export is unavailable while a run is
working or draining, and never because articles are unfinished or failed.
Context: An unattended run must be stoppable without losing paid results, and a checkpoint
moved mid-run would split the window. Completion-time checkpoints were rejected because they
would change the public corpus format.
Consequences: Failed articles are retried on the next run, with no retry cap for now.
Refs: docs/Architecture.md, crates/harvester_core/src/update/pipeline_run.rs,
crates/harvester_engine/src/engine.rs

## 2026-09-27 - The desktop Run is one primary action
Context: One press should run unattended; a separate Poll action split the workflow.
Decision: Run performs poll through scoring, and the Poll Sources action is gone. A secondary
action processes unfinished window work without fetching and is enabled only when such work
exists.
Consequences: The desktop intent vocabulary loses `PollSources` and gains
`ResumeUnfinishedWork`.
Refs: docs/Architecture.md, crates/harvester_core/src/ui_intent.rs,
frontend/src/components/RunSurface.tsx


## 2026-09-28 - Paid model results are kept and saved incrementally
Decision: Paid triage, summary and signal-candidate results have no size or age
eviction. Each kind uses the shared append-only JSON Lines store. The reducer
emits incremental SaveResults effects on insertion or provenance change, and
the runner owns an injected result sink that coalesces for about two seconds,
flushing at run end, Stop, runner drop and desktop close. There is no dual-write;
RON files remain untouched backups after verified atomic migration.
Context: Settlement-only saving lost a run's paid results on a crash. Corrupt RON
loads could silently become empty stores, and unordered concurrent full-clone
rewrites could replace newer results with older snapshots.
Consequences: Invalid or unknown-version RON sources and unreadable stores refuse
AI stages with a named file and reason; intake continues and the CLI exits
non-zero. Malformed complete JSONL lines are logged and skipped without rewriting;
torn tails are preserved in sidecars before appending. Returning to a pre-switch
build is emergency-only via git. Conversion back is manual or a separate tool,
outside this commitment. This extends the 2026-09-18 reducer-emitted host
persistence boundary to paid results.
Refs: docs/Architecture.md, docs/CorpusFormat.md,
crates/harvester_core/src/result_store.rs,
crates/harvester_io/src/result_store.rs, crates/harvester_io/src/result_sink.rs

## 2026-09-29 - One lock per output folder for both hosts; a second start refuses and names the holder
Decision: The desktop host, command-line host, and IPC probe share `.harvester.lock` in the output folder. A competing start refuses and identifies the current host, PID, and start time.
Context: Separate desktop and command-line lock files allowed both hosts to write the same runtime state and corpus at once. One shared lock makes the output-folder concurrency policy enforceable while keeping the refusal actionable.
Consequences: The desktop reports refusal through its pre-window dialog, and the command-line host reports the same holder details before exiting non-zero. `--force-unlock` remains an explicit override.
Refs: docs/Architecture.md, docs/FutureIdeas.md (FI-Architecture-HostConcurrency-0001), crates/harvester_io/src/run_lock.rs

## 2026-09-29 - Source registry entries of unknown or removed type are skipped with a warning; the rest load
Decision: A source registry entry with an unknown or removed source type is skipped with a warning; valid entries in the same registry continue to load.
Context: Script entries have no runtime implementation, and strict whole-registry deserialization prevented the remaining valid sources from loading. Registry files are external input that may outlive supported source types.
Consequences: Warnings identify the entry position and its id when readable. Supported entries retain their existing parsing and validation rules, including File and CuratedList.
Refs: docs/Architecture.md, docs/plans/Plan.Simplification.md, crates/harvester_io/src/source_loader.rs

## 2026-09-30 - The Batch API and batch-only modes are removed
Decision: The Batch API and the batch-only modes (drain, dry-run, recurring, single-shot) are removed; all model calls are synchronous.
Context: The owner approved the synchronous path and its approximate $5/month additional cost. The read-only reconciliation confirmed all 33 successful collected signal-candidate records, with nothing missing, invalid or outstanding.
Consequences: The command-line host always runs one poll-download-process cycle and exits; the Batch launch policy supplies no runtime arguments. This retires the "Batch API buffering has its own allowance" clause of 2026-09-27. The dry-run no-op sink recorded on 2026-09-18 is gone with dry-run. The shared synchronous request budget, scoring-first priority, configuration frozen per run, append-only result sink, output-folder lock and Stop drain semantics remain. Replay records stay as forensics and are written only by the synchronous path.
Refs: docs/plans/Plan.Simplification.md, docs/Architecture.md, crates/harvester_batch/src/runner.rs, crates/harvester_core/src/update/waves.rs, crates/harvester_engine/src/llm/handle.rs, scripts/lib/HarvesterLaunch.psm1

## 2026-09-30 - The aggregate briefing is removed
Decision: Remove the aggregate executive briefing, its streaming variant and briefing history outright.
Context: The owner retired this product capability. This supersedes the briefing half of the 2026-09-18 "Prompt Lab is deleted while briefing domain state remains" commitment.
Consequences: Per-article triage, summaries and scoring remain. Summary settlement saves completed results without an aggregate request. Persisted AggregateBriefing summary entries are skipped with an engine_logging warning naming the store file and count; other entries load through JSONL and RON migration. Existing history files are untouched. The desktop view fields remain false or empty, with IPC schema 12 unchanged. Replay records remain write-only forensics, and saved prompt overlays still load.
Refs: crates/harvester_core/src/update/briefing.rs, crates/harvester_io/src/result_store.rs, crates/harvester_io/tests/retired_summary_entries.rs, docs/Architecture.md

## 2026-09-30 - Retired generated artifacts leave the corpus marker without a schema bump
Decision: Remove export.txt, manifest.json, summary_refresh_reports/ and .summary_refresh_last.json from generated_artifacts without changing CORPUS_SCHEMA_VERSION.
Context: The concatenated export and stale-summary refresh mode are retired. None of these patterns can match an article record under the root or linked Markdown patterns, so article classification is unchanged under the CorpusFormat Versioning Rules.
Consequences: The marker lists exactly archive.md and archive-*.md as generated artifacts. Existing files on disk are untouched. Archive bytes, summary resolution and archive-predicting estimates remain unchanged.
Refs: docs/CorpusFormat.md, crates/harvester_engine/src/corpus_manifest.rs, crates/harvester_engine/src/export.rs, crates/harvester_engine/tests/fixtures/archive_export/

## 2026-09-30 - Trends, the entity index, linked-page download and the indirect-link pool are removed
Decision: Harvester has no trends view, entity index, linked-page download/delete workflow or indirect-link intake pool. Desktop IPC 13 carries only fields rendered by the page, bounded job rows, one selected-job record with extracted links, and the summary body reference.
Context: These unused surfaces retained state, article previews and per-result entity-index writes without contributing to the supported desktop workflow. The frontend usage audit confirms 23 consumed top-level fields, including `ai_unavailable_message`.
Consequences: Removed intents and body keys fail closed. Extracted links still open through reducer-resolved browser effects. WorkspaceView/SetWorkspaceView are removed; ReadingPaneMode/SetReadingPaneMode and AppTab/LeftTab jumps referenced by earlier entries are already absent and remain retired. Only desktop logical inner geometry is restored. Old link downloaded paths remain readable and are ignored by runtime state; runtime snapshots no longer carry them forward. Legacy window dimensions remain readable and carried forward on disk, but only desktop geometry drives the host. Summary resolution, archive bytes, the corpus marker schema and launch policy are unchanged; runtime-state restructuring and a link store remain separate work.
Refs: completes DecisionLog 2026-09-04 (legacy geometry) and 2026-09-08 (pending cleanup); docs/Architecture.md; 2026-09-04 Desktop intents are a restricted vocabulary; 2026-09-04 Desktop hosts persist distinct window geometry; 2026-09-08 Summary-only reading pane; 2026-09-09 Runs never navigate

## 2026-10-01 - Extracted links live in a per-article link store, not in runtime state
Decision: Store extracted links in output/.article_links/, addressed by the SHA-256 of the canonical archive URL key. Runtime persistence contains only slim completed-job records, pending intake and geometry.
Context: Persisting every job's link collection after each download made state snapshots and saves unnecessarily large. Links must retain anchor text and kind for future archive link handling.
Consequences: Startup verifies and preserves the original bytes in .harvester_state.pre-slim.ron before atomically publishing link files and slim state. Pinned migration temporaries are recognised on restart. Existing verified backups are never overwritten or deleted. Selection loads links through a reducer-emitted effect and its reply; opening stays core-resolved and IPC 13 is unchanged. New fields default on old files; older builds can load slim files. The corpus marker adds .article_links/ without a schema bump. Legacy geometry remains readable and carried forward.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_io/src/article_links.rs, crates/harvester_core/src/effect.rs, crates/harvester_core/src/update/mod.rs, docs/CorpusFormat.md, docs/Architecture.md, docs/ThreatModel.md

## 2026-10-01 - Runtime-state recovery keeps additional verified backups and continues saving
Decision: A restored state differing from the original pre-slim backup gets a unique dated verified backup; an unparseable active file gets a dated verified backup before default runtime state replaces it. Neither case permanently disables saving.
Context: The owner chose option A after review identified downgrade round-trips, restores and truncated files that otherwise refused every later runtime save. This extends the earlier link-store migration commitment without overwriting or deleting any owner backup.
Consequences: Each fallback names the backup through a reducer message and the existing owner status. Re-migration skips empty link lists and retains existing link data. Fetch-time recovery completes once, including unrecoverable jobs, and its result is persisted through the reducer-emitted runtime effect. Hidden jobs remain retained and block re-download. IPC 13 and corpus schema 1 are unchanged.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_io/src/host_bootstrap.rs, crates/harvester_core/src/update/mod.rs, docs/Architecture.md, docs/CorpusFormat.md

## 2026-10-03 - Desktop stage bars show remaining work this run actually does
Decision: Each desktop run-stage bar shows the work this run still has to do at that stage: admitted minus completed and failed, with in-flight work counted as waiting. For triage, summary and scoring, admission-time reuse is excluded: the snapshot carries a per-stage reused count next to admitted, completed and failed, whose meanings are unchanged, and the desktop subtracts it. Reuse is resolved when an article is admitted to a stage, so reused work settles at once, never waits behind queued requests, and the new-work total only grows. An item judged new work at admission stays new work even if a result produced earlier in the same run later lets it settle without its own request; this deliberate exception trades about one item of bookkeeping and ETA precision for never paying for a duplicate model call and never shrinking the total. Completed and failed accumulate per run and do not fall when a window reload prunes admitted articles. The article stages share one scale, the largest current new-work total; source scanning, which counts sources, uses its own. Count text reads "N of M to do", plus failures, and never mentions reused results. While the run is Stopping every bar is empty, counts show this run's new work done, and no stage shows a time-left estimate or countdown, only its plain status. Time-left estimates use new-work settlements. The completion notice counts this run's new scoring work: articles scored by a model request, plus the rare result that appears only after admission (for example, identical content under two URLs) and settles without its own request; it remains counted as new work. The article-loading row keeps a plain done count and has no bar until the snapshot carries a real loading backlog. Bars and counts are derived from the current snapshot without render-held progress; ETAs also use elapsed time.
Context: Completed-fraction bars all trended to full. A first remaining-work version still counted every window article reused from earlier runs, so on a morning run with about 25 new articles the shared scale was 158 and the bars were slivers. Stop withdraws pending model work, so neither remaining work nor a time-left estimate is shown honestly during the drain.
Consequences: Bars show queue size, not a bottleneck; triage usually holds the longest model-stage bar because model requests are dispatched scoring, then summary, then triage under one budget. The per-stage reused count, meaning "settled without a model request this run", is a snapshot contract that any rebuild of run progress keeps along with these tests; it does not depend on cache-hit counters, the wave ledger or process-lifetime stage sessions. A rebuild should add a per-stage loading backlog so that row can regain a bar. Command-line progress keeps its own counts. The count text now carries the denominator, reversing the earlier compact-row choice that left the fraction to the bar.
Refs: frontend/src/components/RunSurface.tsx, crates/harvester_core/src/run_progress.rs, crates/harvester_core/src/update/waves.rs, docs/Architecture.md, docs/visual_design/VisualDesignSpec.md; 2026-09-07 "Run progress is accumulated in the reducer"; 2026-09-27 "Pipeline stages overlap in waves under one request budget"; 2026-09-27 "Stop halts new work and drains; export waits only for the run"

## 2026-10-03 - Saved current-key results refine the archive coverage snapshot
Decision: Refine 2026-09-20 "Archive coverage counters measure the exporter's window": annotations and the submit-time priority snapshot come from saved current-key results, including compatible dated aliases, rather than only completed live-session results. The snapshot includes every window article with current-key triage, including manually excluded and unselected articles. A URL missing from it is unavailable.
Context: After restart there is no completed live session, but its paid results remain saved. Reading only the session made export annotations and coverage disappear until another run.
Consequences: The exporter retains the 2026-09-20 population: its since-filtered, canonical-URL-deduplicated document map, including linked pages. Missing or malformed corpus fetch dates remain inside the window, matching the scan and exporter, while jobs without fetch times stay hidden from time-scoped lists. Stale keys do not fill snapshot gaps. Coverage meanings, the structural invariant and export_schema 2 remain unchanged.
Refs: docs/ArchiveExportFormat.md, crates/harvester_core/src/update/archive.rs, docs/plans/Plan.Simplification.md (Phase 8)

## 2026-10-03 - The desktop view and export read one saved-results index
Decision: The desktop view and export read one reducer-owned saved-results index covering the union of Since checkpoint and Last 24h. Current keys govern triage and priority, selection, annotations, coverage counters and the reading pane. The exported summary body, summary-mode token estimates and summary_result_for_url keep the newest-summary-for-content-hash rule so archive.md and its predictions are unchanged; summary_result_for_url still prefers a live session summary. Processing and archive selection stay window-bound.
Context: Saved data should produce the same desktop and export after restart without a run. Separate view cache walks, archive indexes and session-only consumers produced contradictory answers. Startup publishes article metadata and hashes for both display scopes through reducer messages; scoring keys use current upstream results and their summary digest.
Consequences: Configuration freezes, saved completions, checkpoint changes and coarse clock movement update derived entries. Live sessions continue to own progress and the 2026-09-09 running-triage ordering rule; remaining-work bars and reused counts are unchanged. Optional serde-default runtime fields remember the tab and article URL, restoring selection only within that tab and discarding pending restoration once a run is active. Changes emit the existing PersistRuntimeState and use the existing debounce/close flush. Search and scroll are not remembered. Existing AI availability wording distinguishes unavailable AI from a missing current summary without changing desktop IPC.
Refs: crates/harvester_core/src/state/saved_results.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_io/src/persistence.rs, docs/Architecture.md, docs/plans/Plan.Simplification.md (Phase 8)

## 2026-10-04 - The command-line host is kept with a compact progress block
Decision: Keep the command-line host for one poll-download-process cycle and browser-page import. Normal runs show elapsed time and cost so far, followed by source scanning, downloading, triage, summaries and scoring from reducer-owned run progress. Their counts match the desktop: `newTotal = max(0, total - reused)`, `newDone = max(0, completed - reused)`, `remaining = max(0, newTotal - newDone - failed)`. Text is `remaining of newTotal to do`, or `0 to do` for zero new work; stopping shows `newDone done`. Append failures when nonzero and never mention reused results. Only Active article stages with no remaining work and open intake show "Waiting for articles"; Pending and Failed labels remain visible. There is no time-left estimate.
Context: The scheduled command-line workflow remains useful, while a second host-owned progress projection and verbose transcript add complexity. This refines the 2026-10-03 desktop-stage decision's statement that the command line keeps separate counts.
Consequences: Progress formatting stays pure and reads state; terminal I/O belongs to the surface. Terminal output redraws in place; redirected output emits stage-status transitions (including Waiting), the start of stopping, changed forced updates and 60-second heartbeats. Count-only changes wait for those updates; identical lines are never repeated. The header explains that stopping is safe and a second Ctrl+C exits immediately. Cursor recovery including the second-interrupt hard exit, once-per-intake poll summary and cycle-start unfinished-work/reprocess notices remain. Remove `--verbose-progress` and `--ascii-progress`. Checkpoint commands are `--set-checkpoint`, `--set-checkpoint-now`, `--clear-checkpoint` and `--show-checkpoint`; their previous briefing-since spellings remain hidden aliases, and `.briefing_checkpoint.ron` stays unchanged. Browser-page import keeps its existing reporter. A small read-only AppState::run_progress_view accessor supplies the same snapshot embedded by view(), avoiding a full desktop view build on each batch paint; core progress behavior, IPC and the desktop stay unchanged.
Refs: docs/plans/Plan.Simplification.md; frontend/src/components/RunSurface.tsx; 2026-09-07 "Run progress is accumulated in the reducer"; 2026-10-03 "Desktop stage bars show remaining work this run actually does"

## 2026-10-07 - The desktop archive meter counts selected scored articles toward a fixed target
Decision: The first header meter shows the number of checkpoint-window, actionable articles in the signal-candidate selection over saved current-key scoring results, applying the threshold, duplicate-cluster representative and manual-exclusion rules. It measures that count against the core-supplied target of 150 articles and never falls back to the triage set. It reads zero with a short hint while startup inputs are pending ("Loading saved results…") or unavailable ("Saved results unavailable"), when no actionable window article has a current score ("Not scored yet"), or when scoring exists but nothing is selected ("None selected yet"). When the selection is non-empty, secondary text shows its summary-mode token estimate. The backlog counts actionable window articles not settled under current keys: failed attempts remain unfinished, while work below the priority cutoffs is settled. A positive backlog is shown only when startup is ready; it reads "still processing" during a run and "unfinished" while idle. The Run idle line uses the same selected count. The archive bar uses Accent Primary at the target and never Accent Warning.
Context: The owner uses the count to answer "do I have enough articles?" Switching from the triage set to the selection after scoring settled produced a roughly 300-to-110 jump. Tokens toward 100,000 did not answer that question.
Consequences: Export population, default selection, fallbacks and coverage counters remain unchanged (2026-09-20 and 2026-10-03). Existing dialog notices explain when its default export differs from the meter; when it defaults to the selection, the counts agree. Manual exclusions and startup readiness are reducer state independent of the scoring session, pre-triage coordinator and request bookkeeping. Meter readiness requires the initial article window to have pre-triage applied and records pending, empty and failed outcomes. Selection restoration uses the same readiness record: it waits until no input remains pending and the initial window is resolved with articles, while tolerating settled failed inputs (owner decision, 2026-10-05). Desktop IPC 15 replaces `token_limit`, `archive_token_estimate`, `archive_filtered_count` and `raw_unprocessed_count` with one grouped `archive_meter` record; `archive_partial_coverage` remains for the archive dialog. The Results list still selects across a wider display scope and can disagree with the meter. The command-line progress block is unchanged.
Refs: docs/plans/Plan.ArchiveCountMeter.md, crates/harvester_core/src/state/archive_meter.rs, crates/harvester_core/src/state/startup_readiness.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_ui_bridge/src/ipc.rs, frontend/src/ipc/schemaVersion.ts, frontend/src/components/StatusMeters.tsx, docs/visual_design/VisualDesignSpec.md, docs/Architecture.md, docs/DecisionLog.md (2026-09-30 "Trends, the entity index, linked-page download and the indirect-link pool are removed"; 2026-10-03 "The desktop view and export read one saved-results index")

## 2026-10-12 - Archive selection folds same-event keys and identical content
Decision: Signal selection folds same-event slugs with a deterministic, keyless, slug-only rule: complete linkage, explicit tables, conservative under-merging and fixture-pinned must-stay-separate cases. Both signal and full-mode exports fold byte-identical clean content; empty clean text is never an identical-content candidate. Manual exclusions apply only to the articles they name.
Context: This refines 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target": its duplicate-cluster rule now includes merged groups and identical copies. Full-mode export is no longer unchanged; it folds identical copies, keeping the earliest corpus-ranked copy.
Consequences: The 2026-09-20 coverage population and invariant remain unchanged. Result-row `dupes_count` retains its per-canonical-key meaning (group size minus one); identical-content twins in other key groups do not enlarge it. Fold membership and canonical-key membership answer different questions.
Refs: docs/Architecture.md, docs/ArchiveExportFormat.md; 2026-09-20 "Archive coverage counters measure the exporter's window"; 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target"

## 2026-10-12 - The live archive meter shows the recomputed selection count
Decision: The archive meter shows the recomputed selection count, which may fall when a newly scored key regroups existing articles. There is no non-decreasing promise during scoring (owner decision, 2026-10-07). Only the archive dialog's pin fixes a count, for one export.
Context: This refines 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target": grouping depends on the set of scored keys, so another score can reduce the selected count.
Consequences: The live meter stays truthful as scoring proceeds; the dialog pin keeps its count and export membership consistent for that export. The target remains 150 articles.
Refs: docs/Architecture.md; 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target"

## 2026-10-12 - Archive exports report every fold and promote surviving members
Decision: The archive reports every fold through a per-document `folded` header field and an `unexported_folded` index line. Both are additive under export schema 2 and absent when no fold report is supplied. An unavailable selected document is replaced by its first surviving folded member in election order rather than failing the export, so every withheld member is listed.
Context: This refines 2026-09-19 "The archive export is a versioned external contract" and 2026-09-20 "Archive coverage counters measure the exporter's window". Fold observability explains omitted copies; promotion follows the owner's preference for tolerance over refusal.
Consequences: Fold counts are an overlapping breakdown of `unexported_by_priority`, not another partition. The population and invariant `window_count = doc_count + sum(unexported_by_priority)` stay unchanged. If no group member survives, nothing is withheld.
Refs: docs/ArchiveExportFormat.md; 2026-09-19 "The archive export is a versioned external contract"; 2026-09-20 "Archive coverage counters measure the exporter's window"

## 2026-10-12 - Unparseable article files are skipped during archive export
Decision: An article file the exporter cannot parse is skipped and logged, stays outside `window_count` and never fails the export, whether or not a fold report is supplied (owner decision via orchestrator, 2026-10-11).
Context: This refines 2026-10-03 "Saved current-key results refine the archive coverage snapshot". Tolerance over refusal applies to malformed article files as well as unavailable representatives.
Consequences: Archive export and window metadata scanning share the parse-and-log rule. Missing or malformed fetch dates in an otherwise parseable article remain inside the window; a malformed date alone is not a parse failure. The coverage invariant and export schema 2 remain unchanged.
Refs: docs/ArchiveExportFormat.md; 2026-10-03 "Saved current-key results refine the archive coverage snapshot"

## 2026-10-13 - The desktop shares the command-line model budget and slows itself under rate limits
Decision: The desktop defaults to 10 concurrent model requests, matching the command-line
host (user decision, 2026-10-12). The reducer owns an adaptive effective cap beneath the
configured budget: a rate-limit signal from a request dispatched under the current cap
halves it, floor 1; older in-flight signals cannot halve it again. Ten consecutive clean completions
raise it by 1 up to the budget, and each run resets it to that budget. A signal includes
retries even when the request eventually succeeds or fails for another reason.
The worker allows at most three rate-limit retries per request, using Retry-After capped
at 20 s, or 2/4/8 s with +/-25% jitter without a hint. Stop does not shorten the wait.
The run halts after three consecutive requests exhaust those retries; a recovered success
resets the counter.
Context: The owner via the orchestrator settled the retry and adaptation policy before the
budget increase. This refines 2026-09-27 "Pipeline stages overlap in waves under one request
budget": the effective cap is runtime adaptation, while configured values remain frozen
per run. Under 2026-09-27 "Stop halts new work and drains; export waits only for the run",
a rate-limit retry during Stop belongs to the in-flight request and is not a new model request.
Consequences: Waiting requests retain their worker permit and reducer slot; requests above
a lowered cap finish normally. Scoring > summary > triage priority and once-per-stage
admission per identity per run are unchanged. Reducer ownership preserves stage priority;
a worker-side gate would not. Wave size remains four times the configured budget, so the
desktop's waves grow from 12 to 40 members; wave tuning is separate work.
Refs: docs/Architecture.md; docs/plans/Plan.FasterRuns.md;
2026-09-27 "Pipeline stages overlap in waves under one request budget";
2026-09-27 "Stop halts new work and drains; export waits only for the run"

## 2026-10-15 - A completed archive checkpoint selects the since-archive view
Decision: After an export requests a new checkpoint, switch the desktop list to
Since checkpoint when that checkpoint's matching save succeeds, and persist the mode.
Context: Retaining Last 24h after archiving made a successful export appear to have
done nothing. The owner requested the since-archive view so the just-archived list clears.
Consequences: Export or checkpoint failures, superseded save acknowledgements, manual
checkpoint changes, and exports without a new checkpoint preserve the current mode.
The view shows actual remaining articles rather than forcing an empty list.
Refs: crates/harvester_core/src/state/briefing_access.rs;
crates/harvester_core/src/update/tests/archive_tests.rs; docs/Architecture.md

## 2026-10-18 - Desktop run progress is a compact glance by default
Decision: While a run is active the desktop Run panel shows six text-free hairline stage
bars in its header row, in stage-table order, with a chevron; the block and chevron are one
disclosure button that expands the stage table and activity feed inline. Bars keep the
2026-10-03 remaining-work meaning and scales and are empty while Stopping. Each compact
track carries state so a zero-width fill still informs: warning when the stage has failures
or is Failed, an accent tint while Active, dim while Pending with no work; Loading articles
is a track-only bar under the same rule. The table rows and the compact tracks use one
shared state rule. The expanded or compact choice is frontend-local session state, never
persisted; it carries over between runs and each launch starts compact. The IPC probe page
starts expanded so its gate keeps measuring the full table and feed.
Context: The full table and 50-entry feed pushed the workspace down during every run; the
owner wanted a calm default with the detail one click away. Fill colour alone could not
show failures or activity when remaining work is zero.
Consequences: The 50-entry activity feed is still sent on every snapshot although it is
now rendered only on demand; this is on record as justification for the different
delivery shape anticipated by 2026-09-08, which remains separate work. Starting a run no
longer changes the panel height; notices still add rows. Core, snapshot IPC and the
command-line progress block are unchanged. Compact bars are decorative; the full view's
meters remain the accessible per-stage values. This refines 2026-10-03 in presentation
only: the Loading row still has no remaining-work bar.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/ipc/probeMode.ts,
docs/visual_design/VisualDesignSpec.md, docs/Architecture.md; 2026-09-07 "Run progress is
accumulated in the reducer"; 2026-09-08 "Desktop activity feed holds 50 entries";
2026-09-09 "Desktop runs never navigate the user"; 2026-10-03 "Desktop stage bars show
remaining work this run actually does"; 2026-10-04 "The command-line host is kept with a
compact progress block"

## 2026-10-24 - The download URL cap applies per pipeline run
Decision: The download engine's 500-URL cap counts URLs started in the current pipeline run, not since the process started. The reducer emits `ResetDownloadQuota` when a run request begins a new run, before any of that run's downloads are enqueued; requests that join an active run do not reset it. Downloads started outside a run count toward the most recent run's allowance. The byte and token "session" limits, which were tracked but never enforced, are removed.
Context: The desktop app stays open for days. The cap reached 500 across several runs and failed every later download with "max urls per session (500) reached" until restart. The cap exists to stop a runaway run, not to limit daily volume.
Consequences: A single run still stops downloading after 500 URLs. The LLM session quotas (calls, tokens, cost) are unchanged and still last for the process lifetime; changing them is a separate decision.
Refs: crates/harvester_engine/src/quota.rs, crates/harvester_engine/src/engine.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_io/src/effect_runner/dispatch.rs; Architecture.md "The 1,000-call session quota"

## 2026-10-24 - One archive export at a time, with visible progress
Decision: Core tracks the export the IO worker is writing. Until its completion or failure message arrives, `archive_enabled` is false, opening the archive dialog is ignored, and the checkpoint status line reads "Exporting archive...". A failed export shows "Archive export failed: <reason>" in that line until the next archive open. The flag is transient and not persisted.
Context: An export scans every article file in the output folder. On 2026-10-24 the first read of each of about 13,900 files cost about 6 ms, so the scan took about 90 seconds while the desktop showed nothing. The dialog closed on submit and the Archive button stayed enabled, so the user started a second, competing export and then closed the app.
Consequences: This refines 2026-09-27 "Stop halts new work and drains; export waits only for the run": export also waits for an earlier export to finish. Unfinished or failed articles still never block it. No IPC field was added, so IPC 15 is unchanged.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/state/view_builder.rs, docs/Architecture.md

## 2026-10-30 - LLM quotas apply per pipeline run, and a halted run says so
Decision: The LLM call, input-token, output-token and cost limits (`LlmQuotas`, defaults 1,000 calls, 2M input tokens, 500k output tokens, $5) count usage in the current pipeline run, not since the process started. A run request that begins a new run clears every model-dispatch halt and the displayed usage, and emits `ResetRunQuotas`, which resets both the download URL counter and the LLM worker's usage before the run's first request. A run that settles while model dispatch is halted (run quota, provider credits or rate limits) reports the reason in its completion notice instead of reading as a normal completion.
Context: By 2026-10-27 the desktop app had stayed open across several daily runs. A run uses roughly 600-700k input tokens, so the 2M session limit was reached during the third run; every later run downloaded articles but sent no model requests, failed the admitted articles with "too many LLM input tokens this session", and still showed "Run finished". The limits exist to stop a runaway run, as with the download cap.
Consequences: This completes the separate decision left open by 2026-10-24 "The download URL cap applies per pipeline run"; `ResetDownloadQuota` is renamed `ResetRunQuotas`. A single run still cannot exceed the limits. Calls still in flight when a new run starts count against the new run. Daily spend across runs is no longer capped by Harvester; the provider account limits remain the backstop. `QuotaOrigin::SessionBudget` keeps its name because it is serialized. The completion notice gains `ai_stopped_message`, so the desktop IPC schema moves to 16.
Refs: crates/harvester_engine/src/llm/quota.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/state/llm.rs, crates/harvester_io/src/effect_runner/dispatch.rs, frontend/src/components/RunSurface.tsx; Architecture.md "caps each run's model usage"

## 2026-10-30 - The run-finished notice reports failed sources
Decision: A run that settles after one or more sources failed to poll shows a warning-styled completion notice with a summary of those failures: how many of the polled sources failed, grouped by error with the most common first, naming up to two sources per group. Brave Search HTTP refusals carry the action to take (402: check the Brave plan and billing; 401/403: check the Brave API key).
Context: On 2026-10-30 the Brave Search API began answering every query with 402 Payment Required partway through the first run. Every later run lost all 23 Brave sources, yet logged `outcome=completed` and showed a normal "Run finished"; the cause was visible only as log warnings. Like the AI-halt notice of the same day, the run outcome must say when intake was degraded.
Consequences: A chronically failing source (such as a feed that rate-limits every poll) makes every run notice warning-styled until the source is fixed or disabled; that is intended. Runs without a poll, and stopped runs, carry no source summary. `RunCompletionNotice` gains `source_failure_message`, so the desktop IPC schema moves to 17.
Refs: crates/harvester_core/src/run_progress.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_io/src/effect_helpers.rs, frontend/src/components/RunSurface.tsx; 2026-10-30 "LLM quotas apply per pipeline run, and a halted run says so"

## 2026-10-30 - Brave sources are searched at most once per 20 hours
Decision: Each Brave source is searched at most once per 20 hours (`BRAVE_MIN_SEARCH_INTERVAL_HOURS`). The poll worker records the time of each search Brave accepted (HTTP success, even if parsing then fails, since it was billed) in `output/.brave_search_log.ron`; a run within the interval skips the source with `SourcePollSkipped`, which counts as scanned rather than failed and shows as "skipped (searched N hours ago ...)" in the log and poll summary. Failed requests are not recorded. Setting `HARVESTER_FORCE_BRAVE_SEARCH` to any non-empty value other than `0` lifts the limit for one process.
Context: Brave retired its free plan; the free tier is now a $5 monthly credit (about 1,000 requests). With 20 Brave sources and about 1.6 runs a day, mostly extra same-day runs for feature testing, usage reached about 1,100 requests a month. Extra same-day runs mostly returned URLs the seen-set already held. The user needs Brave news once a day, not more.
Consequences: Brave usage is bounded at about 20 requests a day (about 600 a month) regardless of how many runs are made. Test runs later in the day still run the whole pipeline, with RSS only. 20 hours rather than 24 lets a daily run drift earlier without skipping a day. An environment variable rather than a CLI flag was chosen because the launch scripts encode a fixed policy and do not forward arguments. A per-source frequency schedule (every 2/3/7 days) was considered and deferred; it can build on the same log if more sources are added. The desktop run notice does not mention skipped sources.
Refs: crates/harvester_engine/src/brave_search_log.rs, crates/harvester_io/src/effect_helpers.rs, crates/harvester_io/src/effect_runner/poll.rs, crates/harvester_core/src/poll_stats_fmt.rs; Architecture.md "Brave sources are searched at most once per 20 hours"

## 2026-11-05 - Desktop driver rate-limits clock-only view rebuilds
Decision: Idle clock-only iterations rebuild the desktop view at most once per second in the driver, using its injected `now()` clock. An iteration is clock-only when its message batch contains only Ticks, the reducer emits no effects or UI commands, pre-triage refresh is neither triggered nor emits effects, and the pipeline phase stays Idle. The first view is always built; other iterations rebuild immediately. The reducer and 75 ms host tick remain unchanged.
Context: Rebuilding the full view on every idle tick used about 60% of a core. This refines the 2026-09-16 "Desktop job list adds a Last 24h mode" consequence about tick-driven view rebuilds.
Consequences: The Last 24h window still slides through tick-driven rebuilds, at most once per second while clock-only, with worst-case lag about 1 s plus one tick. Timing stays at the driver boundary; making `state.view()` cheaper and changing launch policy are outside this change.
Refs: crates/harvester_ui_bridge/src/driver.rs, CLOCK_ONLY_VIEW_REFRESH_MS; 2026-09-16 "Desktop job list adds a Last 24h mode"

## 2026-11-26 - The archive export shows its own notice and reads only what it cannot rule out
Decision: While an archive export runs, the desktop shows its own notice: working, with read progress, then done or failed. The notice stays until the next Archive press. One export at a time is unchanged. This refines 2026-10-24 "One archive export at a time, with visible progress".
Context: A real export spent 93 seconds reading every saved article to find the few hundred since the checkpoint, with only a faint status line and no word when it finished.
Consequences: The live folder listing decides which articles are exported and in what order. The startup scan index may only rule a file out, on per-file proof, and never add one. With no checkpoint or an empty index, every file is read. A file rewritten to the same length while keeping its modification time could be skipped on its old date; this risk is accepted, as it already is for the startup scan.
Refs: docs/Architecture.md (archive export), crates/harvester_engine/src/export.rs
## 2026-11-27 - API keys are read from Windows Credential Manager; hosts start without a typed password
Decision: The Harvester reads its API keys from Windows Credential Manager. The batch and desktop hosts shall start without a typed password. A key is never placed in an environment variable, a file in the repository, a log or the output folder. Supersedes the position that launchers are interactive.
Context: Why: the owner wants to start a run with one command. Approved by Lars 2026-11-27, after being told what it gives up: today a key is usable only after he types the vault password; afterwards any process running as him can read the entries with no one present, as already holds for the Discord reader's OpenAI key. His words: "Yes, I approve the change. By using unique APIs for every application, where each API key has a limit configured, I will minimize the risk."
Consequences: The superseded position predates this log. It is recorded in docs/EngineeringDiary.md 2026-08-16 "Fixed-policy SecretStore launch boundary" and in README.md ("The launchers are interactive because they never add vault secrets to the..."); no earlier DecisionLog entry records it. Agents still never obtain keys, run the launchers or iterate against live APIs.
Refs: docs/EngineeringDiary.md 2026-08-16 "Fixed-policy SecretStore launch boundary"; README.md; docs/ThreatModel.md
## 2026-11-27 - Archive windows are half-open
Decision: Archive windows are half-open. An archive shall cover the articles fetched from its start up to, but not including, its end, which is the time the export started. No article is ever in two consecutive archives, and none falls between them. An article with a missing or unreadable date stays in every archive, as before. The archive format version stays 2. This refines 2026-09-20 "Archive coverage counters measure the exporter's window".
Context: Why: a morning export that ends where the next one starts must neither repeat nor drop an article. Approved by Lars 2026-11-27. He asked why the existing checkpoint mark is not used; he was told it stays the start of every archive, the fixed end makes the boundary exact, and the morning feed gets a second mark that follows what the portfolio step confirmed, with the simpler alternative (existing mark only, failed mornings processed by hand) named. His words: "approved."
Refs: docs/ArchiveExportFormat.md; docs/plans/Plan.MorningBatchRun.md

## 2026-11-27 - Keys are read only when a launcher asks
Decision: Keys are read only when a launcher asks. The Harvester reads its stored keys once at start, and only when started by one of its launchers. A test or tool never reads them, and a key value is never shown anywhere. This refines 2026-11-27 "API keys are read from Windows Credential Manager; hosts start without a typed password".
Context: Why: so no test, probe or agent-run command can touch the real keys. Approved by Lars 2026-11-27.
Refs: docs/Architecture.md (launch policy); docs/ThreatModel.md

## 2026-11-27 - The morning run builds only the released morning branch
Decision: The morning run builds only the released morning branch. That branch moves forward only on purpose, to a commit on main whose full checks are green. Nobody commits on it, and the morning copy is never an agent's working folder. This refines 2026-09-30 "The Batch API and batch-only modes are removed" (its consequence that the Batch launch policy supplies no runtime arguments): the morning path accepts only the archive target.
Context: Why: the run uses real keys and will later run unattended. Approved by Lars 2026-11-27.
Refs: docs/Architecture.md (launch policy and morning checkout); scripts/Advance-MorningBranch.ps1

## 2026-11-27 - Failed articles never hold back the morning archive
Decision: Failed articles never hold back the morning archive. An article whose scoring or summary failed is left out and named in the brief with its link. The archive is held back only when the run as a whole failed. This refines 2026-10-30 "LLM quotas apply per pipeline run, and a halted run says so": a quota halt is a failure of the run as a whole and still holds the archive back. It replaces the two-morning waiting rule of docs/plans/Plan.MorningBatchRun.md, which no earlier entry recorded.
Context: Why: a few failed articles are normal. Approved by Lars 2026-11-27. His words behind it: "It is common that one or a few articles fails. This should be expected."
Refs: docs/ArchiveExportFormat.md (Batch result line); docs/Architecture.md

## 2026-11-27 - The morning feed has its own starting mark
Decision: The morning feed has its own starting mark. It only moves forward, and only when the portfolio step has confirmed an archive as processed. Desktop exports never move it once it exists. This refines 2026-10-15 "A completed archive checkpoint selects the since-archive view" and 2026-11-27 "Archive windows are half-open".
Context: Why: a failed or skipped morning rolls into the next one. Approved by Lars 2026-11-27.
Refs: docs/Architecture.md (morning window); docs/ArchiveExportFormat.md

## 2026-12-13 - A morning run whose saved history cannot be read publishes nothing
Decision: A morning run whose saved history cannot be read publishes nothing. When the Harvester cannot read its saved job history at startup (a file read error, not damaged contents), the morning run ends as a failed cycle with the reason `runtime_state_unreadable`. The previous archive and the morning checkpoint stay as they are. The archive format version stays 2 and the result line gains only this reason value. This refines 2026-11-27 "Failed articles never hold back the morning archive": an unreadable history is a failure of the run as a whole.
Context: Why: a run that cannot read its history would fetch again articles it already has and could not keep what it fetched. Approved by the user 2026-12-13.
Refs: docs/ArchiveExportFormat.md (Batch result line); docs/plans/Plan.DataLossGuards.md

## 2026-12-18 - A morning run shall replace an archive only on the portfolio's confirmation
Decision: A morning run shall replace the previous archive only when the portfolio's confirmation is recorded for that target; otherwise it keeps the old archive aside. A damaged checkpoint shall stop the morning run; a blank checkpoint counts as none. Never replace an archive without recorded confirmation, and never move or rewrite a damaged checkpoint from a morning save.
Context: A seeded start could replace an archive the portfolio never confirmed, and a damaged checkpoint read as empty could lose every target's records.
Consequences: Refines 2026-11-27 "The morning feed has its own starting mark"; that entry is not edited.

## 2026-12-18 - Saved history that could not be read shall never be overwritten
Decision: A session that did not read its saved history at startup shall not save over it, and shall say so. Never overwrite a history file this session did not read.
Context: A brief file lock, or a sync tool briefly removing the file, at startup made the session save an empty history over the full one.
Consequences: Refines 2026-10-01 "Runtime-state recovery keeps additional verified backups and continues saving", which still governs a damaged file with a verified backup; that entry is not edited.

## 2026-12-18 - A session that cannot save its history shall not fetch, queue or export
Decision: A desktop session that cannot save its history shall not fetch, queue URLs or export, and shall say why on each control; a plain batch or import in that state shall exit with an error before working. Never let such a session fetch or export.
Context: Whatever such a session fetches is lost, and an export from its empty history writes a misleading archive.
Consequences: The morning run is governed by 2026-12-13 "A morning run whose saved history cannot be read publishes nothing".

## 2026-12-18 - A domain block list that could not be read shall never be overwritten
Decision: A session that did not read the domain block list at startup shall not save over it, and shall say so; a damaged list shall be kept as a verified copy before a new one replaces it. An unreadable block list shall not stop any work. Never overwrite a block list this session did not read.
Context: A damaged list was erased without a backup, and a briefly locked one was emptied at the next save.
Consequences: Extends 2026-12-18 "Saved history that could not be read shall never be overwritten" to the block list; that entry is not edited.

## 2026-12-18 - A morning run also publishes nothing when its damaged history could not be kept safely
Decision: A morning run whose saved history is damaged and could not be kept as a verified copy shall also publish nothing and report `runtime_state_unreadable`. Such a run may still record the portfolio's confirmation of the previous archive, which does not depend on the history. Never publish from a history that could not be read or kept.
Context: Both cases leave the run without its history, and recording a confirmation the portfolio already gave loses nothing.
Consequences: Refines 2026-12-13 "A morning run whose saved history cannot be read publishes nothing"; that entry is not edited.

## 2026-12-18 - A refused AI key fails the run as a whole
Decision: A run whose AI provider refuses the API key shall stop sending model requests and count as failed as a whole; a morning run in that state shall publish nothing and record no article as left out. Never let a refused key mark an article as permanently left out.
Context: Every article failed one by one, was recorded as left out, and stayed out of the morning feed after the key worked again.
Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive"; that entry is not edited.

## 2026-12-19 - URLs held back by the per-run download limit wait for the next run
Decision: A URL that the per-run download limit refuses before fetching shall be kept for the next run, ahead of new discoveries, and shall not count as a failure. The limit itself is unchanged. Never drop a URL because a run's allowance was used up.
Context: Refused URLs were recorded as failed downloads, which are not saved, while their sources already counted them as seen, so they were never offered again.
Consequences: Refines 2026-10-24 "The download URL cap applies per pipeline run"; that entry is not edited.

## 2026-12-19 - An unreadable source list shall never be read as an empty one
Decision: A run whose source list could not be read shall say so; a morning run in that state, or one whose source list is missing, shall publish nothing and report `source_registry_unreadable`. A source list that reads correctly but names no sources stays usable. Never treat an unreadable source list as an empty one.
Context: A damaged source list polled nothing, the morning run exported carried-over articles and advanced its checkpoint, and the result looked clean.
Consequences: Refines 2026-09-29 "Source registry entries of unknown or removed type are skipped with a warning; the rest load", which still governs single entries; that entry is not edited.

## 2026-12-19 - A selected article the archive cannot include is left out and named
Decision: A selected article that ends with no document in the archive shall be left out and named like a failed article; a morning run in which no selected article has a document shall publish nothing, keep the previous archive and checkpoint, and report `nothing_new`. Never advance the morning checkpoint past an article that was neither published nor named as left out.
Context: An article with a missing title passed selection, was skipped at export, and the run published an empty archive and advanced the checkpoint; with other articles present it vanished unnamed.
Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive"; that entry is not edited.

## 2026-12-20 - A run's model limit stops new requests; completed calls are always counted
Decision: A run's model token and cost limits shall stop new requests once crossed; the call that crosses a limit and calls already in flight shall be counted and their results kept. Never leave a completed, paid call out of a run's reported usage.
Context: The call that crossed a limit, and calls in flight after it, were paid for but neither counted nor kept, so reported cost was too low and the next run paid again.
Consequences: Refines 2026-10-30 "LLM quotas apply per pipeline run, and a halted run says so": recorded usage can exceed a limit by the calls in flight. That entry is not edited.

## 2026-12-20 - A stored article keeps its full URL
Decision: An article file shall carry the full URL of its article, however long; titles keep their length limit. Never shorten a URL when storing an article.
Context: Two long URLs that differed only after 500 characters were stored as the same URL, and the archive kept only one of the two articles; an imported page's URL could also be cut at its first hyphen.
Consequences: The corpus format version stays 1, because readers already accept any length.

## 2026-12-22 - A run whose AI cannot run fails as a whole
Decision: A run whose AI worker has stopped, or whose processing could not start, shall stop sending model requests and count as failed as a whole; a morning run in that state shall publish nothing and record no article as left out, and no run shall wait forever for an answer from a stopped worker. Never let a stopped AI worker or a failed processing start mark an article as left out, and never discard an answer the worker already sent.
Context: A stopped worker left requests unanswered and the run waited forever; a processing start that failed listed every article as unfinished and left them out for good.
Consequences: Applies 2026-12-18 "A refused AI key fails the run as a whole" to these causes; that entry is not edited.

## 2026-12-22 - Connection or system failures never leave an article out for its first week
Decision: An article whose AI request failed because of the connection or the system, not its own content, shall not be left out until seven days after it was fetched; it waits for a later run. After three such failures in a row with no success in between, a run shall stop sending AI requests and count as failed as a whole; a morning run in that state shall publish nothing and record no article as left out. An article still failing this way seven days after it was fetched, or failing because of its own content, is left out and named like any failed article. Never leave an article out because of a connection or system failure in its first seven days.
Context: During an outage every article failed one by one and stayed out of the morning feed for good. Lars decided on 2026-12-20 that such failures wait for the next run, and delegated the limit, which became a week: real outages pass within a day or two, and an article still failing after a week is probably at fault itself.
Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive" and 2026-12-18 "A refused AI key fails the run as a whole"; neither is edited.

## 2026-12-22 - A waiting article goes into a later morning archive
Decision: An article waiting after a connection or system failure goes into a later morning archive once processed, even if it was fetched before that archive's start. Never drop it before it is in an archive the portfolio confirmed, named as left out, or passed over by the normal selection like any other article; never put an article in two confirmed archives.
Context: The morning start moves on once an archive is confirmed, so a waiting article would otherwise never reach a brief.
Consequences: Refines 2026-11-27 "Archive windows are half-open" and 2026-12-19 "A selected article the archive cannot include is left out and named"; neither is edited.

## 2026-12-22 - A manual exclusion lasts until the checkpoint moves
Decision: A story excluded by hand stays excluded until the checkpoint changes, by any path, and then ends; a failed, interrupted, held-back or empty export keeps it. Never end an exclusion before the checkpoint change is saved, and never let one outlive it.
Context: Exclusions were cleared when a checkpoint export was submitted, so a failed export's retry could include a removed story; an exclusion names a news event, so a longer life would hide later articles on it.
Consequences: The exclusion file gains an optional field that older builds ignore.

## 2026-12-23 - Old feed items never enter as new
Decision: A feed item older than its source's age limit shall not enter a run, and an item from before a feed was first used shall never enter later. Never let a feed's history fill a run's limit.
Context: On quiet days a feed's limit was refilled with old items, which then looked freshly published.

## 2026-12-23 - Brave searches stop at the included monthly amount
Decision: Harvester shall make at most 1,000 accepted Brave requests in a calendar month, and trial searches shall stop at 850. Never let a trial use up the searches the morning brief depends on.
Context: The 20-hour rule limits each search, not the month, and more searches are being added.
Consequences: Refines 2026-10-30 "Brave sources are searched at most once per 20 hours"; that entry is not edited.

## 2026-12-23 - The morning run builds the latest commit on main in the Harvester folder
Decision: The morning run builds and runs the latest commit on local main in the normal Harvester folder. Before building, it stops with a clear message if that folder is not on main or has uncommitted changes outside the documentation (docs/ and the top-level Markdown files); uncommitted documentation never stops it. There is no separate morning copy and no release branch. The morning path still accepts only the archive target. Moving main back below a commit a morning run has used is a data downgrade and needs Lars. This supersedes 2026-11-27 "The morning run builds only the released morning branch".
Context: Why: the release branch was moved by hand and fell 30 commits behind main, so finished fixes did not reach the morning brief. Approved by Lars 2026-12-23.
Refs: docs/Architecture.md (launch policy); scripts/lib/HarvesterLaunch.psm1

## 2026-12-23 - The archive meter shows the picked count without a target
Decision: The archive meter at the top of the desktop window shows how many articles are picked for the next brief, with no target and no progress bar. Never present that count as progress toward a fixed number.
Context: Each morning run restarts the count, and the number of days between morning runs varies, so a goal of 150 no longer means anything.
Consequences: Refines 2026-10-07 "The desktop archive meter counts selected scored articles toward a fixed target" and 2026-10-12 "The live archive meter shows the recomputed selection count"; how articles are picked and counted is unchanged.

## 2026-12-23 - Expanded run details never push the article out of the window
Decision: Expanded run details use only the height the window can spare and scroll inside it, with Run, Stop and the collapse control always in view. Never let run details hide the selected headline or every row of the article list at 960×720 or larger.
Context: With a full activity feed, no part of the article list or the article was visible at the default window size.
Consequences: Refines 2026-10-18 "Desktop run progress is a compact glance by default"; the details still start collapsed.

## 2026-12-23 - Theme searches use general industry terms only
Decision: A search by theme shall use general industry terms, and Lars approves its exact phrase before use. Never send the thesis's assumptions, conditions, positions or views to a search provider.
Context: Most searches name companies, so thesis evidence from elsewhere was missed. Lars allowed theme searches within this limit on 2026-12-22.

## 2026-12-23 - Desktop text is always readable against its background
Decision: Enabled desktop text reaches a contrast of at least 4.5:1 against its background in normal, hover, focus and selected states; focus rings, selection edges and input borders reach at least 3:1. Never use the disabled text colour for information, and never change an identity colour to reach these ratios.
Context: Selected rows, links, tags, failure marks and hints were at 1.8:1 to 3.7:1. The limits are those of the accessibility standard WCAG 2.2 AA.
Consequences: The identity colours of 2026-09-15 stay as they are.
