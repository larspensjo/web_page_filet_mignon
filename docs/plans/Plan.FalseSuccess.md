# Plan: runs that report success when they shouldn't (source review findings 5, 7, 8 and 11)

**Status: revision 2, reviewed draft (2026-12-19). Phase 1 fully green (2026-12-19). Decisions 1, 2 and 3 settled. Phase 2 fully green (2026-12-19). Phase 3 fully green (2026-12-20). Phase 4 fully green (2026-12-20). All four phases done.** Written from `main` at `52bc94a`. The source
is `docs/SourceReview.md` (12 December, `3b6f79b`), findings 5, 7, 8 and 11. Each path was re-traced
against `52bc94a`; none was changed by Plan.DataLossGuards or Plan.SilentWorkLoss. Revision 2
applies all eleven findings of the same-day plan review (see "Revision log").

Planning only. No phase starts without its own go. Each phase needs a build slot, and before its
commit a full `cargo test --workspace` on the final tree, with the seven timing tests in a quiet
window. Changes stay uncommitted unless committing is authorized.

Terms:

- **the source list**: `.sources.ron`, the source registry. The poll thread reads it at the start
  of every poll.
- **the record**: the per-target portfolio record in the checkpoint. Its `left_out` map keeps a URL
  out of every later morning selection; `pending_left_out` holds the omissions of a publication
  that is recorded as intended but not yet confirmed.
- **the result line**: the morning run's machine-readable last line, read by AI_portfolio
  (`docs/ArchiveExportFormat.md`, "Batch result line").
- **run progress**: `RunProgress` (`crates/harvester_core/src/run_progress.rs:112`), the per-run
  stage counts. Completed and failed accumulate per run and never fall when a window reload prunes
  articles; each model stage also counts `reused` items settled without a model request
  (`docs/Architecture.md:330-336`).

## Goal

The four findings share one shape: a run that did not do its job still reports a clean result,
either because a failure was read as "nothing there" or because the numbers mix this run with
earlier ones. After this plan:

- a source list that cannot be read is reported as such, and a morning run in that state publishes
  nothing (finding 5);
- a selected article with no readable document is left out and named, on every path that completes
  a publication, and a morning run with no readable document publishes nothing and keeps the old
  archive and checkpoint (finding 11);
- every model response that completed is counted in the run's usage and cost, and its result is
  kept; once a token or cost limit is crossed, no further request is sent (finding 8);
- a plain batch's exit code and summary describe only this run's own work, so neither saved history
  nor reused results can hide a run in which every download failed (finding 7).

## Verified facts (2026-12-19, read from `52bc94a`; checked again by the plan review)

### Finding 5: broken source list

- `load_sources` (`crates/harvester_io/src/source_loader.rs:18-43`) returns an empty registry for a
  missing file and, after one log warning, for any read, parse or validation error. Callers cannot
  tell the three apart. Callers: the poll thread (`crates/harvester_io/src/effect_runner/poll.rs:39`),
  the batch's startup log (`crates/harvester_batch/src/runner.rs:285`), and the replay example
  (`crates/harvester_batch/examples/replay_support/mod.rs:901`, built by `--all-targets`).
- The poll thread announces `PollStarted { total: 0 }` (`poll.rs:75`) when the result is empty.
- The morning gate reports `total_failure` only when `sources_scanned > 0` and every scanned source
  failed (`crates/harvester_core/src/morning_archive.rs:498`). With zero sources it passes, so a
  morning run with a damaged source list exports the carried-over articles, reports a clean
  `exported` and advances the checkpoint.
- Single unsupported entries are skipped with a warning while the rest load
  (`source_loader.rs:59-66`), as 2026-09-29 decided. That stays.
- A poll can start without a run: `PollSourcesClicked` (`crates/harvester_core/src/update/polling.rs:4-19`).
- A plain batch can be given an explicit list path with `--sources` (`crates/harvester_batch/src/cli.rs:113-116`).
- The desktop already has a warning line for source problems in the run-finished notice:
  `RunCompletionNotice.source_failure_message` (`run_progress.rs:265`).
- `output/.sources.ron` exists, so today's morning folder is unaffected by the "missing list" rule.

### Finding 11: zero articles exported, and the silent omission beside it

- The morning reducer decides `nothing_new` only when its selection is empty
  (`crates/harvester_core/src/update/morning.rs:495`), before the export worker reads any article
  file. Otherwise it saves a publication intent (`morning.rs:510-532`) whose `pending_left_out`
  holds this run's failed-article omissions.
- The exporter skips a file it cannot parse (`crates/harvester_engine/src/export.rs:623-670`). The
  parse fails before any URL is known (an empty `url` is itself a failure), so the exporter cannot
  name the file's URL. What it can tell is which requested URL ended with no surviving document
  (`export.rs:393-444`). That also covers a missing or deleted file, a frontmatter `fetched_utc`
  outside the window (`export.rs:371`), and a URL key mismatch. A requested URL skipped because a
  promoted folded member already represents it (`selected.contains` → `continue`) is not missing.
- The publication worker publishes whatever was prepared, including zero documents
  (`crates/harvester_io/src/effect_runner/dispatch.rs:223-260`). `published` then completes the
  record and advances the checkpoint (`morning.rs:535-570`).
- Two more paths complete a publication without any knowledge of what the exporter dropped:
  - a lost reply: `recover_publication` (`crates/harvester_batch/src/runner/archive.rs:200-235`)
    builds `BatchArchivePublished` from the target's index;
  - a crash or failed completion save: startup reconciliation (`morning_archive.rs:305-313`)
    completes the intent from `pending_left_out` alone (`complete_publication`,
    `morning_archive.rs:50-60`).
- So there are two losses, not one:
  - **zero survivors** (the review's case): an index-only archive replaces the old one and the
    checkpoint moves on;
  - **some survivors** (found while tracing): the missing article is neither published nor in
    `left_out`; once the consumer confirms, the window start passes it and it never reaches a brief.
- A publication that never touched the target is safe at startup: reconciliation completes an
  intent only when the target's index matches the intended window, otherwise it clears it.

### Finding 8: the call that crosses the model budget

- `LlmQuotaTracker::record_call_usage` (`crates/harvester_engine/src/llm/quota.rs:74-109`) checks
  each limit first and returns before adding anything, so the crossing call's usage is never added.
- The worker (`crates/harvester_engine/src/llm/handle.rs:594-626`) then releases the crossing call's
  slot and sends `QuotaExhausted` with `QuotaOrigin::SessionBudget`. The response is dropped before
  validation and replay storage (`handle.rs:640` onwards is skipped).
- A later in-flight completion is dropped too if it also does not fit. Because the crossing call
  was never added, a smaller one can still fit and be kept today.
- `reserve_call` checks only the call count (`quota.rs:55-66`). Nothing in the worker refuses a new
  call once token or cost usage is over its limit; that is left to the reducer's halt.
- The reducer sets the `RunQuota` halt only for completions that have an owner
  (`crates/harvester_core/src/update/llm_completed.rs:54-56`, `:140-150`). The morning gate then
  reports `quota_halted`. The result line's `cost_usd` comes from `state.llm_quota().usage`
  (`runner.rs:442`), so it is understated.
- Every completion is followed by `LlmEvent::UsageUpdated` (`handle.rs:317-318`), which becomes
  `Msg::LlmQuotaUsageUpdated` (`crates/harvester_core/src/update/mod.rs:360`). That usage struct is
  not part of the desktop snapshot.
- `Msg::LlmCompleted` is built in 107 places across 35 files, including the timing test
  `crates/harvester_ui_bridge/tests/host_drain_cost.rs:226`.
- `QuotaOrigin::SessionBudget` is this run's own budget (both the call-count refusal before a call,
  `handle.rs:465`, and the token/cost refusal after one); `QuotaOrigin::Provider` is the provider's
  credit limit. `SessionBudget` keeps its name because it is serialized (2026-10-30).
- 2026-10-30 "LLM quotas apply per pipeline run, and a halted run says so" states "A single run
  still cannot exceed the limits."

### Finding 7: plain batch outcome and summary

- `classify_cycle_outcome` (`crates/harvester_batch/src/runner/dispatch_loop.rs:79-89`) reads
  `state.batch_observation()`, which counts every job in memory, including successes restored from
  saved history (`crates/harvester_core/src/state/batch.rs:13-31`).
- The baseline differences (`runner.rs:66-107`, baseline at `runner.rs:364`) do not fix this. The
  triage list is loaded during the run (`update/processing.rs:100`), after the baseline;
  `TriageSession::set_articles` resets every article to Pending (`triage.rs:188-209`) and reuse
  marks cached results Completed again (`update/reuse.rs:33`). A window with 30 already-triaged
  articles therefore adds 30 to `triage_completed` in a run where every download failed.
  `saturating_sub` also hides falling totals.
- Run progress already has the right numbers (see Terms).
- The final summary (`crates/harvester_batch/src/runner/reporting.rs:116-148`) prints whole-history
  stage counts and labels newly created jobs "new articles". `runner/interrupt_tests.rs:385` checks
  that text.
- Import mode has its own classifier (`crates/harvester_batch/src/import_mode.rs:24-36`).
- The morning run's result comes from the morning gate. On Stop or Ctrl+C the exit code is 130
  whatever the classification says (`exit_code_with_shutdown`).

## Requirements

### Source list (SL): Phase 1

- **SL1** Reading the source list has three typed outcomes: loaded (possibly with no sources),
  missing, and unreadable (read, parse or validation error, carrying the error text). A transient
  read error gets the same three attempts the runtime state gets, through the injectable reader
  `read_startup_bytes` already takes.
- **SL2** An explicit list with no sources, and a list whose only problems are unsupported single
  entries, stay usable exactly as today.
- **SL3** When the poll thread finds a problem it polls nothing and tells the reducer the raw
  problem (missing or unreadable, with path and error) before `PollStarted`.
- **SL4** The reducer stores the raw problem with the poll's source state, not only in run progress,
  so a poll started by `PollSourcesClicked` keeps it too. It is cleared when the next poll starts.
  What the problem means is decided when it is read (gate, notice, exit code), not when the message
  arrives.
- **SL5** It counts as a failure when the list is unreadable; or when it is missing and either a
  morning archive is configured or a plain batch was given the path explicitly with `--sources`. A
  desktop session, or a plain batch on the default path, keeps treating a missing list as "no
  sources".
- **SL6** A morning run with a counting problem publishes nothing and reports `cycle_failed` with
  reason `source_registry_unreadable` (decision 1), exit 20. The gate checks it right after
  `saved_results_unavailable` and before the model checks (decision 1). Target, sidecar, record and
  checkpoint stay as they stood after startup reconciliation; no omission is recorded.
- **SL7** The desktop shows the problem in the existing `source_failure_message` warning line, naming
  the file and saying no sources were polled. No desktop format change.
- **SL8** A plain batch prints the same text and exits 1 after its cycle. Work it did from pending
  intake is kept.

### Missing article documents (UA): Phase 2

- **UA1** "Unavailable" means: a URL the reducer selected that ends with no surviving document and
  no promoted folded member representing it. It covers an unparseable, missing or out-of-window
  file and a key mismatch.
- **UA2** Publication becomes two steps. The worker first prepares the archive without touching the
  target and replies with the document count and the unavailable URLs. The reducer then decides.
- **UA3** If at least one document survives, the reducer adds the unavailable URLs to the intent's
  `pending_left_out` (with `fetched_utc` from saved results, so they age out as other omissions do)
  and saves the intent before it allows publishing. Every path that completes the publication
  (normal reply, lost-reply recovery, startup reconciliation) therefore records them.
- **UA4** The result's `left_out` names each unavailable URL with reason `article_unavailable`
  (decision 2), exactly like a failed article.
- **UA5** If no document survives, nothing is published and the target is untouched. The reducer
  saves the record with the intent cleared, moving the intent's `pending_left_out` and the
  unavailable URLs into `left_out` (as the `selected == 0` path does, `morning.rs:502`), and
  finishes as `nothing_new` (exit 10). The checkpoint does not move.
- **UA6** A failed save in UA3 or UA5 reports `record_not_saved`. Nothing was published, and
  startup reconciliation clears a leftover intent because the target's index does not match it.
- **UA7** A lost reply at either step is handled: the morning wait loop counts both replies as
  progress, and a lost "prepared" reply ends as today's `export_failed` / `export_ack_lost` with the
  intent left for reconciliation.
- **UA8** The handlers finish the export in the reducer (`finish_archive_export`), so no "Working"
  notice is left behind.
- **UA9** The skip rule is unchanged: an unreadable file never fails the export. The desktop's own
  Archive keeps today's behaviour (out of scope, see finding 10).

### Model usage (MU): Phase 3

- **MU1** Every completed model response adds its provider-reported tokens and cost to the run's
  usage exactly once, including the response that crosses a limit and any that complete after it.
- **MU2** The crossing call keeps its call slot.
- **MU3** A response that crosses a token or cost limit continues through validation and replay
  storage as normal, and its result reaches the reducer as normal.
- **MU4** Once token or cost usage is over a limit, `reserve_call` refuses new calls before they are
  sent, with `QuotaOrigin::SessionBudget`. Nothing is spent on a refused call.
- **MU5** The usage update that follows the crossing completion carries a typed "run budget
  reached" marker. The reducer sets the `RunQuota` halt from it, whether or not the completion had
  an owner. The halt, its precedence (an earlier key refusal still wins) and its notice are
  unchanged; the morning run still reports `quota_halted`.
- **MU6** Results of requests already in flight when the halt is set are kept when they succeed.
- **MU7** The result line's `cost_usd` and the desktop's usage display include every completed call.
  Recorded usage can therefore exceed a limit by the calls that were in flight (decision 3).

### Plain batch outcome (PB): Phase 4

- **PB1** A plain batch classifies its outcome from run progress: downloads by completed and failed;
  each model stage by completed minus reused, and failed. Reused results and saved history never
  count as this run's success.
- **PB2** The final summary prints the same run-progress counts.
- **PB3** The summary labels newly created jobs as queued URLs, not new articles.
- **PB4** A run with nothing to do exits 0. A run with only held-back downloads exits 0
  (Plan.SilentWorkLoss DL7).
- **PB5** The morning run's result and exit code, the interrupt exit code 130, and import mode's
  own classifier are unchanged.

## Design

### Phase 1: source list

`load_sources` returns an enum (`Loaded`, `Missing`, `Unreadable { error }`) and reads through
`read_startup_bytes`. The poll thread sends a new `Msg::SourceRegistryProblem { path, problem }`
before `PollStarted { total: 0 }`. The reducer keeps the raw problem in its source-poll state and
knows whether the path was given explicitly (a field set at startup, as the batch already sets
other run facts). Gate facts, the notice text and the plain-batch exit code each apply SL5 when they
read it. The batch's startup load stays informational but logs the typed outcome; the replay
example uses the loaded registry or stops on a problem.

### Phase 2: missing article documents

The morning `ArchiveRequested` effect gains a prepare-only step. The worker prepares the archive,
keeps it under the request id, and replies `Msg::BatchArchivePrepared { request_id, doc_count,
unavailable }`. The reducer then either saves the updated intent and emits
`Effect::PublishPreparedArchive { request_id }` (survivors) or saves the cleared record and finishes
as `nothing_new` (none). An interrupt or lost reply between the steps drops the prepared archive;
the target is untouched. `ExportSummary` gains the unavailable list. The desktop's own export keeps
the single-step path. This is larger than a check inside the worker, but it keeps the decision in
the reducer and puts the omissions into the saved intent before the target can change.

### Phase 3: model usage

`record_call_usage` adds the usage first, then reports whether a limit is now exceeded, and the
tracker remembers it so `reserve_call` refuses from then on. The worker no longer releases the slot
or returns early. `LlmEvent::UsageUpdated` and `Msg::LlmQuotaUsageUpdated` gain an optional
"budget reached" description; the reducer sets the `RunQuota` halt from it. `Msg::LlmCompleted`
keeps its shape, so the 107 construction sites and `host_drain_cost.rs` are not edited.

### Phase 4: plain batch outcome

`classify_cycle_outcome` takes run progress instead of `BatchObservation`; with no run progress (no
run started) the outcome is success. The runner classifies after the dispatch loop returns, as it
already measures counts there. The summary prints run-progress counts and "queued URLs". The settle
log line may keep whole-state totals, labelled as such.

## Settled by Claude (robustness calls; cheap to change)

- **A missing source list fails a morning run, and a plain batch given `--sources` explicitly
  (SL5).** Both exist to poll that list. Desktop and default-path plain batches keep treating a
  missing list as "no sources", because a new output folder starts without one. This is visible: a
  morning run on a folder without `.sources.ron` will now fail. It is in the Phase 1 entry text.
- **Transient read errors are retried (SL1)**, as for the runtime state.
- **Two-step morning publication (UA2)**, so a missing article is recorded before the target can
  change, on every completion path.
- **The crossing call's result is kept, and the worker stops new calls once over a limit (MU3,
  MU4).** The result is already paid for; the stop ends spending that today relies on the reducer
  alone. This changes a settled rule, so it is decision 3.

## Decisions needed from Lars

1. **Morning result for an unreadable source list (Phase 1).** **Settled 2026-12-19: Lars chose (a).**
   - (a) **Recommended:** a new reason, `source_registry_unreadable`, under `cycle_failed` (exit 20),
     checked right after the saved-history checks and before the model checks. A broken file comes
     back every morning, so it should show even if the run also hit its model budget.
   - (b) Reuse `total_failure`. No new value, but it points at the sources instead of the file.
2. **A selected article with no readable document (Phase 2).** **Settled 2026-12-19: Lars chose (a).** Phase 2 stays on hold until he gives it a go.
   - (a) **Recommended:** name it in `left_out` with the new reason `article_unavailable`, like a
     failed article, and don't offer it again. If no document survives, report `nothing_new`
     (exit 10); the old archive and checkpoint stay.
   - (b) If no document survives, report `export_failed` (exit 21) with reason
     `no_articles_available` and record nothing as left out. The run fails every morning until the
     files are fixed.
   - The token is neutral because the exporter cannot tell an unparseable file from a missing one.
3. **Model budget (Phase 3).** **Settled 2026-12-20: Lars approved it and the Phase 3 entry text ("approved.", 06:17).** Approve that a run's model limit stops new requests, while the call
   that crosses it and calls already in flight are counted and kept. Recorded spend can then pass
   the limit by those calls. This refines 2026-10-30, which says a run cannot exceed its limits.
4. **Three Decision Log entries**, texts below. Phase 4 needs none.

### Entry for Phase 1

> **2026-12-19 - An unreadable source list shall never be read as an empty one**
> Decision: A run whose source list could not be read shall say so; a morning run in that state, or one whose source list is missing, shall publish nothing and report `source_registry_unreadable`. A source list that reads correctly but names no sources stays usable. Never treat an unreadable source list as an empty one.
> Context: A damaged source list polled nothing, the morning run exported carried-over articles and advanced its checkpoint, and the result looked clean.
> Consequences: Refines 2026-09-29 "Source registry entries of unknown or removed type are skipped with a warning; the rest load", which still governs single entries; that entry is not edited.

### Entry for Phase 2

> **2026-12-19 - A selected article the archive cannot include is left out and named**
> Decision: A selected article that ends with no document in the archive shall be left out and named like a failed article; a morning run in which no selected article has a document shall publish nothing, keep the previous archive and checkpoint, and report `nothing_new`. Never advance the morning checkpoint past an article that was neither published nor named as left out.
> Context: An article with a missing title passed selection, was skipped at export, and the run published an empty archive and advanced the checkpoint; with other articles present it vanished unnamed.
> Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive"; that entry is not edited.

### Entry for Phase 3

> **2026-12-20 - A run's model limit stops new requests; completed calls are always counted**
> Decision: A run's model token and cost limits shall stop new requests once crossed; the call that crosses a limit and calls already in flight shall be counted and their results kept. Never leave a completed, paid call out of a run's reported usage.
> Context: The call that crossed a limit, and calls in flight after it, were paid for but neither counted nor kept, so reported cost was too low and the next run paid again.
> Consequences: Refines 2026-10-30 "LLM quotas apply per pipeline run, and a halted run says so": recorded usage can exceed a limit by the calls in flight. That entry is not edited.

## Phases

The phases are independent and each is committable on its own. Phases 1 and 2 affect the morning
run and come first. Phase 4 needs no decision and can start first if the decisions wait.

### Phase 1: an unreadable source list is reported, and a morning run publishes nothing (SL1-SL8)

Tests (each must fail before the fix unless marked):

- `source_list_read_is_typed` (I/O): a truncated `(sources: [` file gives `Unreadable` with the
  error; a missing file gives `Missing`; `(sources: [])` gives `Loaded` with none.
- `transient_source_list_error_within_retries_loads` (I/O), with the injectable reader.
- `unsupported_single_entry_still_skips_and_loads_the_rest` (I/O). Passes before; pins SL2.
- `poll_reports_source_list_problem_before_poll_started` (I/O), for missing and unreadable.
- `missing_source_list_counts_for_morning_and_explicit_path_only` (core).
- `source_list_problem_survives_a_poll_without_a_run` (core, `PollSourcesClicked`).
- `source_list_problem_is_read_at_gate_time_whatever_the_message_order` (core).
- `unreadable_source_list_fails_morning_with_its_reason` (core gate): reason, no effects, and gate
  order against `saved_results_unavailable` and `quota_halted`.
- Batch contract, same carried-over article in all three: truncated list gives exit 20 with the
  byte-exact fixture `source_registry_unreadable.txt` and untouched target, sidecar and checkpoint;
  missing list gives the same; `(sources: [])` gives `exported` as today (passes before).
- `plain_batch_with_unreadable_source_list_exits_1_and_says_so` and
  `plain_batch_default_path_missing_list_exits_0` (batch; the second passes before).
- `desktop_notice_names_the_unreadable_source_list` (core view).

Planted faults: (1) map `Unreadable` back to an empty registry; the contract test must fail on its
exit code. (2) Drop the gate check; the core gate test must fail.

Docs: `ArchiveExportFormat.md` (reason, gate order), `Architecture.md` (source loading), README
(morning failures), EngineeringDiary, DecisionLog entry for Phase 1.

**2026-12-19 verification note.** Implemented by Codex GPT-6.2-Sol; reviewed by a separate Claude
Opus 5.5 agent (no blocking findings). Review corrections made by the primary: a desktop run that
did not start its own scan no longer repeats a source-list problem left by an earlier poll (new test
`source_list_problem_from_a_manual_poll_is_not_repeated_by_a_run_without_a_poll`, failed before the
fix); a persistent read error is pinned as `Unreadable` after three attempts; a misplaced doc
comment and a possible double period fixed. Not done: a test that an interrupted plain batch with a
source-list problem still exits 130 (shared, unchanged path), and the cosmetic refactors. On the
final tree, with the machine checked quiet at 15:41: `cargo test --workspace` 15:43-15:45, 1,793
passed, 0 failed, 1 ignored, including all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message`; both clippy checks, `cargo fmt
--check` and `git diff --check` clean. No desktop format change, so no IPC probe. **Phase 1 is fully
green.**

### Phase 2: a selected article with no document is left out and named (UA1-UA9)

Tests:

- `export_reports_selected_urls_without_a_document` (engine): an untitled file and a missing file
  are reported; a good file is not.
- `promoted_folded_member_is_not_reported_unavailable` (engine). May pass before; pins UA1.
- `survivors_put_unavailable_urls_in_the_intent_before_publishing` (core): the intent save carries
  them, and `PublishPreparedArchive` is emitted only after its acknowledgement.
- `no_survivor_moves_pending_omissions_and_unavailable_urls_to_left_out` (core): intent cleared,
  both kinds recorded with `fetched_utc`.
- `no_survivor_save_failure_reports_record_not_saved` (core).
- Batch contract, missing title with a survivor: exported; `left_out` names the URL with
  `article_unavailable`; the next run does not offer it.
- Batch contract, missing title without a survivor: `nothing_new`, exit 10, target and sidecar bytes
  unchanged, checkpoint unchanged, the URL in `left_out`; the next run with a good new article
  exports only that article.
- `completion_save_failure_still_records_the_unavailable_url` (batch contract): reconciliation on
  the next start records it.
- `lost_publish_reply_recovery_still_records_the_unavailable_url` (batch contract).
- `lost_prepared_reply_ends_export_ack_lost_with_target_untouched` (batch contract).

Planted faults: (1) publish without the prepare step's decision; the no-survivor contract test must
fail on the target bytes. (2) Leave the unavailable URLs out of the intent save; the completion
save failure test must fail.

Docs: `ArchiveExportFormat.md` (skip rule, `left_out` reasons, exit 10 meaning, two-step
publication), Architecture, EngineeringDiary, DecisionLog entry for Phase 2.

**2026-12-19 implementation note.** At `acc345c`, malformed frontmatter was skipped, but file
read and UTF-8 errors still aborted export. For UA9, morning preparation also skips files that
vanish after listing or contain invalid UTF-8. It retries other read errors after 250 ms and then
another second. A third failure gives `export_failed` without recording omissions or moving the
checkpoint. Desktop export still fails on the first read error. The watchdog counts preparation
as active from dispatch until the worker sends its reply or exits.

**2026-12-19 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent, which approved after two fixes, both made by Codex: on the morning path only a
missing file or invalid UTF-8 is skipped and named `article_unavailable`; any other read error is
retried (250 ms, then 1 s) and then fails the export, so a briefly locked file is never recorded as
an omission. Preparation is registered as work in flight, so the no-progress watchdog cannot report
a lost reply while the worker is still preparing. On the final tree, with another project compiling:
`cargo test --workspace` without the seven timing tests, 21:35-21:37, 1,806 passed, 0 failed, 1
ignored; both clippy checks, `cargo fmt --check` and `git diff --check` clean. Not yet run on this
change: the six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` (the review found this change off
their path). Phase 2 is not fully green until they pass. No desktop format change, so no IPC probe.
Timing tests on `0169ef6`, run once when the machine had been quiet for a minute (22:00:54,
CPU 3 %): `cargo test -p harvester_ui_bridge` 22:00-22:02, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
**Phase 2 is fully green.**

### Phase 3: every completed model call is counted and kept; the limit stops new calls (MU1-MU7)

Tests:

- `crossing_call_usage_is_recorded` (engine quota): for input, output and cost limits, the totals
  include the crossing call, which keeps its slot.
- `reserve_refuses_once_token_or_cost_is_over` (engine quota).
- `crossing_call_result_is_validated_stored_and_delivered` (engine worker, mock provider): the
  10-in/20-out response against a nine-token cap is validated, stored for replay and delivered; the
  usage update carries the marker; totals are one call, 10, 20 and 27 microdollars.
- `second_in_flight_completion_after_crossing_is_counted_and_kept` (engine worker): totals include
  both calls, and the second is delivered even when it would not fit.
- `budget_marker_halts_dispatch_without_an_owner` (core): `RunQuota` set from the usage update.
- `budget_marker_does_not_replace_an_earlier_key_refusal` (core). May pass before; pins precedence.
- `results_in_flight_after_the_halt_are_kept` (core).
- `morning_quota_halt_cost_includes_the_crossing_call` (batch contract): `quota_halted`, and
  `cost_usd` includes the crossing call.

Planted faults: (1) restore the early return in the worker; the worker test must fail on its totals.
(2) Ignore the marker in the reducer; the core halt test must fail. (3) Drop the `reserve_call`
check; the quota test must fail.

The timing tests (`host_drain_cost`) time an `LlmCompleted` reduce. This design does not edit them,
but the quiet-window run is required before calling the phase green.

Docs: Architecture (model budget), EngineeringDiary, DecisionLog entry for Phase 3. No result-line
format change; `cost_usd` becomes accurate.

**2026-12-20 implementation note.** The worker charges and keeps the crossing and in-flight
responses, remembers the first exceeded limit and refuses later reservations. It sends each
completion followed by its usage update as an adjacent pair. The I/O bridge forwards usage
first so the final completion cannot settle the run before the halt and cost arrive. An extra
I/O test covers that ordering. The worker stamps each update with its quota reset generation.
The reducer counts the resets it requests and ignores earlier totals and halt markers so a late
update cannot charge or stop a new run. The morning contract crosses the limit on the final score.

**2026-12-20 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent, which approved after fixes (one should-fix, four nits; nothing blocking). Codex
made the corrections: the reset generation above (a late "budget reached" update from the
previous run could halt a new desktop run and fail its articles; new test
`stale_budget_marker_after_new_run_start_does_not_halt_dispatch`, failed before the fix); the I/O
bridge no longer drops a held completion when two arrive in a row or the worker disconnects; one
test reordered to production order; docs. The primary checked the generation guard (state and
worker are created once per process, so the counters cannot drift) and added the third Unknowns
line. The review confirmed every completed call is counted once and that the morning contract's
$2.25 is the mock's large final score, not a double count. On the final tree: `cargo test
--workspace` without the seven timing tests, 06:54-06:55, 1,817 passed, 0 failed, 1 ignored; both
clippy checks, `cargo fmt --check` and `git diff --check` clean. Timing tests, run once when the
machine had been quiet for a minute (07:13:51, CPU 3 %): `cargo test -p harvester_ui_bridge`
07:13-07:15, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
No desktop format change, so no IPC probe. **Phase 3 is fully green.**

### Phase 4: a plain batch's outcome and summary describe only this run (PB1-PB5)

Tests:

- `restored_success_does_not_hide_total_failure` (batch): two failing downloads, once with empty
  history and once with one restored success; both exit 1 with identical stage counts.
- `reused_triage_does_not_hide_total_failure` (batch): a window with already-triaged articles and
  every download failing exits 1.
- `idle_run_with_saved_history_exits_0` (batch). Passes before.
- `summary_reports_this_runs_counts_and_queued_urls` (batch reporting); `interrupt_tests.rs:385` is
  updated to the new wording.
- Existing `classify_cycle_outcome` tests are rewritten to take run progress; none is removed.
- Morning contract suite and import tests pass unchanged (PB5).

Planted faults: (1) classify from the whole observation again; the restored-success test must fail.
(2) Count reused work as completed; the reused-triage test must fail.

Docs: README (summary wording), EngineeringDiary.

**2026-12-20 implementation note.** The plain batch now uses the same run-progress counts for
classification after dispatch and for the final summary. Only queued URLs use a job-count
difference, so interrupted runs include unstarted jobs. The settle log labels whole-state totals.
Both planted faults failed their named tests and were reverted. The existing
`all_deferred_run_exits_0` covers held URLs. No change to the planned behavior.

**2026-12-20 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve, no blocking or should-fix findings. The primary made the small
corrections: a saturating subtraction for completed minus reused (the invariant holds today, but a
break would otherwise wrap to a false success in a release build); a stale test name renamed to
`restored_download_is_not_counted_as_this_runs_success`; README now states that a run with no new
downloads whose only work is retrying an article that fails again exits 1 (before: 0, from restored
history), and that failed source polls do not count; the gaps the review found went to "Out of
scope". No script reads the plain batch's exit code or the old "new articles" wording. On the final
tree: `cargo test --workspace` without the seven timing tests, 10:24-10:26, 1,821 passed, 0 failed,
1 ignored; both clippy checks, `cargo fmt --check` and `git diff --check` clean. Timing tests, run
once when the machine had been quiet for a minute (10:27:09, CPU 5 %): `cargo test -p
harvester_ui_bridge` 10:27-10:28, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
No desktop format change, so no IPC probe. **Phase 4 is fully green.**

## Resource needs

- Each phase: a build slot with `-j 2`, and one full workspace test run before its commit, with the
  seven timing tests in a quiet window. Phase 3 is on their measured path.
- No phase changes the desktop format, so none needs the desktop connection check, unless Phase 1's
  notice cannot use the existing `source_failure_message` field (then IPC 23 and the check).
- No phase needs network, API keys, the launchers, a live model or the GPU. Phase 3 uses a mock
  provider.

## Unknowns (stated, not resolved here)

- Whether AI_portfolio shows an unfamiliar `left_out` reason as plain text. The format says
  consumers should accept unfamiliar reason tokens, but AI_portfolio is outside this repository and
  was not read.
- How often any of these four happened in real runs. The review reproduced them only in controlled
  examples.
- Existing behaviour outside Phase 3: if replay storage fails, the call counts but the worker
  reports `PersistenceFailed` and discards the result, so the next run pays again.
- Existing behaviour outside Phase 3: if shutdown times out (`wait_for_inflight_tasks` then
  `shutdown_timeout`), a call can finish at the provider without being counted.
- Existing behaviour, narrowed but not closed by Phase 3: on the desktop, a call from the previous
  run that finishes after a new run starts but before the worker has processed its reset is
  counted in the previous run's totals, which the reset then clears. The new run is neither
  charged nor halted by it, but the call appears in neither run's usage. A morning run starts in
  a fresh process and is not affected.

## Out of scope

- Finding 9 (long URLs merging two articles), findings 10 and 12 (policy questions), and the UI
  review.
- The desktop's own Archive with zero documents, and the signal-candidate overrides already cleared
  when a morning publication is requested (`update/archive.rs:327-339`). A run that then publishes
  nothing keeps them cleared, as `publication_failed` already does today. Both belong with
  finding 10.
- A morning run with no model worker at all still fails every article one by one and leaves them
  all out (noted in Plan.SilentWorkLoss). It is the same shape as finding 3 and needs its own small
  plan.
- Failures a plain batch's exit code still does not see (found by the Phase 4 review; existing
  behaviour): a run in which every source fails to poll exits 0 with "0 queued URLs", and a failed
  article-list load and downloads outside the poll tracker do not reach the classifier. Run
  progress already records poll failures. Same shape as finding 7; a small follow-up.

## Coupled documents

`docs/ArchiveExportFormat.md`, `docs/Architecture.md`, `README.md`, `docs/EngineeringDiary.md`,
`docs/DecisionLog.md`, `docs/SourceReview.md` (deleted once its last finding is handled).

## Revision log

- **Revision 1 (2026-12-19 13:28):** first draft.
- **Revision 2 (2026-12-19):** applies the plan review's eleven findings.
  1. Phase 4 classifies from run progress; baseline differences counted reused triage as success.
  2. Phase 2 records missing articles in the saved intent before publishing, through a two-step
     publication, so lost replies, crashes and failed completion saves keep them.
  3. "Unavailable" is defined as "selected URL with no surviving document"; the token became
     `article_unavailable`; promoted folded members are excluded.
  4. Phase 3 gets a Decision Log entry and decision 3, since it refines 2026-10-30.
  5. `reserve_call` refuses once token or cost usage is over a limit.
  6. The budget marker moves to the usage update, so `LlmCompleted` and the timing test source stay
     unchanged.
  7. Phase 2 wiring listed: wait-loop progress, lost "prepared" reply, `finish_archive_export`, and
     the signal-candidate overrides noted.
  8. The no-survivor save moves `pending_left_out` and takes `fetched_utc` from saved results.
  9. Gate order moves before the model checks (decision 1); the raw problem is stored and read at
     decision time; `--sources` and `PollSourcesClicked` covered; the entry names the missing case.
  10. Corrected the `SessionBudget` description and the "every in-flight call" claim.
  11. Added the replay example caller, the interrupt-test wording, the import classifier, the
      injectable reader, and "passes before" marks.
