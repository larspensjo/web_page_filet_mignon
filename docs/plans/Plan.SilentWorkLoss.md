# Plan: work that silently disappears (source review findings 3, 4 and 6)

**Status: Phase 1 fully green; Phase 2 fully green; Phase 3 fully green (2026-12-19).** Revision 2, written 2026-12-18 from `main` at `acabc34`. The source
is `docs/SourceReview.md` (12 December, `3b6f79b`), findings 3, 4 and 6. Each loss path was
re-traced against `acabc34`; none was changed by Plan.DataLossGuards. Revision 2 applies all seven
findings of the same-day plan review (see "Revision log" at the end).

Planning only. No phase starts without its own go. Each phase needs a build slot, and before its
commit a full `cargo test --workspace` on the final tree (timing tests in a quiet window, as in
Plan.DataLossGuards). Changes stay uncommitted unless committing is authorized.

Terms:

- **the seen set**: each source's record of URLs it has already handed over. RSS and Brave record a
  URL before the reducer sees it (`crates/harvester_io/src/effect_helpers.rs:113`, `:739`), so a
  URL in the seen set is never offered again.
- **pending intake**: the reducer-owned retry queue, saved in runtime state. The next Full run
  queues it before polling sources.
- **a never-started download**: a job with `stage == Queued` and no outcome.
- **an in-flight download**: a job the engine has started (its stage has moved past `Queued`) with
  no outcome yet.
- **the record**: the per-target portfolio record in the checkpoint. Its `left_out` map keeps a URL
  out of every later morning selection.

## Goal

The three findings share one shape: a failure or stop that is really about the run (a rejected
key, an exit, a run cap) is flattened into a per-item failure or simply dropped, and the item is
written off permanently before anything decided it should be. After this plan:

1. Never-started downloads survive any way the program ends: the first or second Ctrl+C in a plain
   batch, closing the desktop window, or a crash. They come back exactly once.
2. The first Ctrl+C in a plain batch also lets in-flight work finish and be kept, as Stop already
   does, and still ends promptly.
3. A URL turned away by the per-run download limit waits for the next run. The run still settles
   normally and does not count it as a failure.
4. A rejected AI key fails the run as a whole. No article is recorded as permanently left out
   because of it.

None of these changes what happens to a genuinely failed article or download.

## Verified facts (2026-12-18, read from `acabc34`)

### What is saved

- The runtime snapshot holds only successful jobs and pending intake (`PersistenceSnapshot`,
  `crates/harvester_core/src/effect.rs:13-20`; `slim_completed_jobs_snapshot`,
  `state/job_access.rs:74-77`). A never-started or in-flight download is neither.
- Snapshots are captured by the reducer when state is dirty and saved by the persistence worker
  after a short debounce (`update/mod.rs:746`, `:788`). Queuing a job and a job's stage change
  both mark state dirty (`state/ingest.rs:149`, `:248`). **Corrected in Phase 1:** the dirty flag
  alone did not emit a save for these changes; Phase 1 added explicit save triggers.
- At a Full run's start, pending intake is queued before sources are polled
  (`update/pipeline_run.rs:170-181`). The re-admission filter accepts a URL only if it has no job
  or only cancelled jobs, matched by reason text (`state/ingest.rs:65-92`). A URL with a successful
  job, including one restored from the saved history, is never re-admitted.
- `add_pending_intake_urls` de-duplicates by normalized URL (`state/ingest.rs:19-42`).
- A second fetch of the same URL writes a second article file: names never overwrite
  (`crates/harvester_engine/src/filename.rs:17`). Archive selection folds identical content
  (DecisionLog 2026-10-12), so a duplicate file is untidy, not harmful.

### Finding 4: Ctrl+C in a plain batch

- The first interrupt sets a flag; the second exits the process at once
  (`crates/harvester_batch/src/runner.rs:822-837`).
- With `drain_on_interrupt = false` the dispatch loop returns at once
  (`runner/dispatch_loop.rs:337-339`). With `true` it sends `StopFinishClicked` and drains. The
  morning run passes `true` (`runner.rs:386`); the plain cycle uses the default `false`
  (`runner.rs:664-690`).
- Stop moves never-started downloads into pending intake (`update/pipeline_run.rs:313-314`,
  `state/ingest.rs:94-102`), and a poll that replies after Stop is kept there
  (`update/polling.rs:37-51`).
- Stop acts only while work is active (`state/ui_state.rs:94-123`); otherwise
  `StopFinishClicked` does nothing (`update/mod.rs:179-187`). Queued downloads count as active
  work (`state/batch.rs:21-27`), so when Stop is unavailable no download is queued.
- If the loop errors (for example the 60-second no-progress watchdog, `no_progress.rs:6`), the
  plain batch skips its final synchronous save (`runner.rs:448-452`); only the persistence worker's
  own shutdown can still write.
- Import mode returns at once on interrupt too (`import_mode.rs:199-203`) but loses nothing: its
  input stays on disk.
- DecisionLog 2026-09-27 "Stop halts new work and drains" already states the rule the plain batch
  breaks.

### The same loss on the desktop (found in the plan review)

- On `CloseRequested` the desktop only flushes results (`crates/harvester_ui/src/host.rs:851-861`).
  It never runs Stop, so never-started downloads are never moved into pending intake, and their
  URLs are already in the seen set. Closing the window mid-run loses them, exactly as finding 4.

### Finding 6: run download limit

- The cap is 500 URLs per run (`crates/harvester_engine/src/quota.rs:10-16`; DecisionLog
  2026-10-24).
- At the cap the engine completes each remaining queued job with `Err(QuotaExceeded)` without
  fetching (`crates/harvester_engine/src/engine.rs:203-215`). I/O sends
  `JobDone { Failed { reason } }` (`crates/harvester_io/src/effect_runner/mod.rs:475-490`). The
  blacklist classifier ignores it (`harvester_engine/src/fetch_outcome.rs:39`).
- The refused job is not saved, the filter above won't re-admit it, and the seen set has it, so the
  URL is lost.
- The download stage settles only when `completed + failed == total`; a `Skipped` or `Started`
  outcome is not counted (`update/pipeline_run.rs:444-460`). A job with no outcome counts as in
  flight (`state/batch.rs:21-27`). A held-back job left without a counted outcome would stop the
  run from settling until the watchdog fires.
- The plain batch's cycle outcome is `TotalFailure` when there are failures and no successes
  (`runner/dispatch_loop.rs:50-59`), which drives exit code 1 (`runner.rs:112-118`).

### Finding 3: rejected AI key

- HTTP 401 becomes `LlmError::AuthenticationFailed` (`crates/openai_provider_kit/src/openai.rs:88`);
  403 becomes a plain `LlmError::Http`.
- I/O keeps quota and rate-limit errors typed and turns every other provider error into
  `LlmResultKind::Failed { reason }` (`crates/harvester_io/src/effect_helpers.rs:322-330`).
- The reducer halts model dispatch only for quota and rate limits (`update/llm_completed.rs:124`;
  halt kinds at `state/llm.rs:250`). After a refused key, every later article fails on its own.
- When a halt is set, pending model work is marked failed with the halt reason, not withdrawn
  (`update/model_dispatch.rs:25-40`). Those failures are not saved as results, and an article with
  no saved result counts as unfinished (`state/saved_results.rs:24-38`), so a later run retries it.
- In a morning run each failed completion is noted (`llm_completed.rs:58-117`). The gate
  (`morning_archive.rs:480`) blocks on `quota_halted` only when a halt is set, so it passes. The
  run records every unsettled in-window article as an omission (`update/morning.rs:434-452`) and
  commits it to `record.left_out` (`morning.rs:497`, `:510`). Later selections skip it
  (`update/archive.rs:287-289`) even after it is processed; it leaves the record only once it is
  outside the window (`morning_archive.rs:352-354`). The loss is permanent.
- A new run clears every halt (`reset_run_model_budget`, `state/llm.rs:120-127`). The desktop's
  interactive triage start clears provider halts (`update/triage.rs:200-201`).
- DecisionLog 2026-11-27 "Failed articles never hold back the morning archive": the archive is held
  back only when the run as a whole failed, and a quota halt counts as such.

## Requirements

### Recovery across exits (RX): Phase 1

- **RX1** Every runtime snapshot saves the URLs of never-started downloads as pending intake,
  merged with the existing pending intake and de-duplicated by normalized URL. The in-memory
  pending intake is not changed by this, so nothing is queued twice in the running session.
- **RX2** In-flight downloads are not added. Fetching one again after an exit would write a second
  article file.
- **RX3** After a restart each saved URL is queued exactly once, and a URL whose download
  succeeded and was saved is never queued again.
- **RX4** This holds for every exit: normal end, first Ctrl+C, second Ctrl+C, closing the desktop
  window, and a crash after the last save.
- **RX5** The runtime-state file format is unchanged (the field already exists); no corpus or IPC
  version change.
- **RX6** Accepted, stated residue: the reducer's view of a job can lag the engine by one message.
  A job the engine has just started may still read as never-started; after a crash it can be
  fetched again and leave a second article file. The window is bounded by the engine's concurrent
  downloads at the moment of the crash.

### Plain-batch interrupt (PI): Phase 1

- **PI1** The first Ctrl+C in a plain batch takes the Stop path: no new downloads or model requests
  start, in-flight work finishes and is saved, and a poll that replies late is kept.
- **PI2** If Stop is not available when the interrupt is seen, the loop returns at once as today.
  Nothing is lost by that: with no active work there is no queued download, and unfinished
  articles are retried by the next run.
- **PI3** Exit code stays 130. The second Ctrl+C still exits at once; never-started downloads
  survive it through RX1, and work in flight at that moment is lost as today.
- **PI4** A drain that ends in the no-progress watchdog still leaves the never-started URLs saved.
- **PI5** The morning run's interrupt behaviour and result line are unchanged.

### Run download limit (DL): Phase 3

- **DL1** A download the run cap refuses before fetching reaches the reducer as a typed deferral,
  not a failure.
- **DL2** The deferred job gets a settled outcome that counts toward the download stage's total, so
  the run settles normally; it is not counted as in flight.
- **DL3** The reducer puts its URL in pending intake. It is not a failed job, not a failure in the
  cycle outcome and not a blacklist signal.
- **DL4** A run where every download was deferred, or that has deferrals and successes, has cycle
  outcome `Success` and the plain batch exits 0. Real download failures keep today's outcome rule.
- **DL5** Pending intake re-admits a URL whose jobs were all cancelled or deferred, recognised by
  type, not by reason text.
- **DL6** The cap is unchanged: one run never starts more than the cap allows.
- **DL7** The run reports how many URLs it held for the next run: batch final summary, log, and the
  desktop's run-finished notice.
- **DL8** A real download failure keeps today's retry policy.

### Rejected AI key (AK): Phase 2

- **AK1** A provider authentication refusal reaches the reducer typed. HTTP 401 always counts; HTTP
  403 counts too (my call; see "Settled by Claude").
- **AK2** The first such result halts model dispatch with a new halt kind, `ai_access_refused`.
  First-halt-wins is kept. Pending model work is failed with the halt reason (not saved), so a
  later run retries it. Requests already in flight finish; further refusals among them change
  nothing.
- **AK3** The completion notice says the provider refused the API key and to check it, then start
  another run. It reuses `ai_stopped_message`; no IPC change.
- **AK4** The halt clears when a new run begins and, like `ProviderCredits`, at the desktop's
  interactive triage start.
- **AK5** A morning run with this halt ends `cycle_failed`, exit 20, commits no omission and
  publishes nothing; the record, target, sidecar and checkpoint are unchanged.
- **AK6** Result-line reason: a new token `ai_access_refused`, directly before `quota_halted` in
  the gate order (decision 1, settled by Lars 2026-12-18 20:33).
- **AK7** An isolated per-article failure (validation, content filter, a single 400 or 5xx) keeps
  today's behaviour: left out and named in the brief.
- **AK8** A later run with a working key processes and publishes the articles the refused run did
  not.

## Design

### Phase 1: never-started downloads survive any exit, and the first Ctrl+C drains

- `PersistenceSnapshot::capture` (`effect.rs`) adds never-started download URLs to the snapshot's
  `pending_intake`, in both its ordinary and its import-history branch, de-duplicated against the
  pending list. Pending intake keeps its order; never-started URLs follow in job order.
- As built: queue admission, leaving `Queued`, and finishing without prior progress each request a
  save, so the saved file holds the current never-started set within one debounce interval. A job
  leaving the queue whose URL Stop already put in pending intake requests no save, so a Stop with
  many queued downloads causes one save, not one per cancellation. (The draft assumed the dirty
  flag was enough; it was not.)
- After a normal end of run no download is still queued, so nothing is added. After Stop the URLs
  are already in the in-memory pending intake; the merge de-duplicates them.
- The plain cycle passes `drain_on_interrupt: true`. The dispatch loop gains the PI2 fallback: if
  the interrupt arrives while Stop is unavailable, return as with `false`. Both the plain cycle and
  the morning run take this path; for the morning run it only shortens a case that today runs to
  the end.
- As built: closing the desktop waits for the persistence worker to write its latest snapshot,
  for at most 10 seconds, then logs a warning naming the file and closes. Tauri's run path exits
  the process directly, so without this the last debounced save could be lost.
- As built: only the no-progress watchdog ending an interrupted drain exits 130 (with the final
  summary printed); any other dispatch error keeps exit 2.

### Phase 2: rejected key

- I/O: `map_llm_event` maps `ProviderError { AuthenticationFailed | Http { status: 403, .. } }` to
  a new `LlmResultKind::AccessRefused { reason }`. The reason is the provider error's display text,
  which never contains the key (`scrub_echo`).
- Reducer: `note_article_model_result` halts with `ModelDispatchHalt::AccessRefused`;
  `reset_provider_model_dispatch_halt` clears it as it clears `ProviderCredits`.
- Morning gate: a fact from the halt kind; with the recommended token, `morning_block_reason`
  returns `ai_access_refused` before `quota_halted`.
- `ArchiveExportFormat.md`: the token, the gate-order sentence and a byte-exact result-line fixture.

### Phase 3: download limit

- The effect runner turns `Err(FailureKind::QuotaExceeded)` for a download into
  `Msg::JobDeferred { job_id }`. The engine is unchanged.
- The reducer gives the job a typed deferred outcome, adds a `deferred` count to the download
  stage that is included in its settled sum, and adds the URL to pending intake.
- The batch observation and `classify_cycle_outcome` ignore deferred jobs for success and failure.
- `pending_intake_for_reingest` checks cancelled and deferred outcomes by type.
- `RunCompletionNotice` gains `deferred_message`; the desktop IPC moves to 22 (desktop only; the
  morning run does not read it).

## Settled by Claude (robustness calls; cheap to change)

- **Save never-started downloads in every snapshot** rather than adding a Stop to each exit path.
  One change covers Ctrl+C, the second Ctrl+C, the desktop close and a crash.
- **In-flight downloads are not saved for retry**; a duplicate file is worse than losing the one
  article being fetched at a forced exit.
- **403 counts as a refused key.** For OpenAI a 403 means the account or project may not use the
  model or region. One failed morning beats a feed of permanently excluded articles; narrowing it
  later is one line.
- **Deferred URLs go first in the next run**, through the existing pending-intake order.
- **Import's immediate interrupt stays.** Its input stays on disk.
- **No new reason for the interrupt.** Exit 130 and the summary already say what happened.

## Decisions needed from Lars

1. **Result-line reason for a refused key (AK6).** SETTLED 2026-12-18 20:33: Lars chose (a). AI_portfolio reads this line and accepts
   unfamiliar tokens.
   - (a) Recommended: a new token, `ai_access_refused`.
   - (b) Reuse `quota_halted`: no contract change, but it points at credits when the key is the
     problem.
2. **DecisionLog entries** (exact text for his yes):

   > **2026-12-?? - A refused AI key fails the run as a whole**
   > Decision: A run whose AI provider refuses the API key shall stop sending model requests and
   > count as failed as a whole; a morning run in that state shall publish nothing and record no
   > article as left out. Never let a refused key mark an article as permanently left out.
   > Context: Every article failed one by one, was recorded as left out, and stayed out of the
   > morning feed after the key worked again.
   > Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive"; that
   > entry is not edited.

   > **2026-12-?? - URLs held back by the per-run download limit wait for the next run**
   > Decision: A URL that the per-run download limit refuses before fetching shall be kept for the
   > next run, ahead of new discoveries, and shall not count as a failure. The limit itself is
   > unchanged. Never drop a URL because a run's allowance was used up.
   > Context: Refused URLs were recorded as failed downloads, which are not saved, while their
   > sources already counted them as seen, so they were never offered again.
   > Consequences: Refines 2026-10-24 "The download URL cap applies per pipeline run"; that entry
   > is not edited.

   Phase 1 needs no entry: 2026-09-27 "Stop halts new work and drains" already states the rule,
   and saving never-started downloads is how it is kept, not a new commitment. If Lars wants the
   "survives any exit" guarantee on record, a third entry can be drafted.

## Phases

Phase 1 needs no decision. Phase 2's decision 1 and entry 1 were approved by Lars 2026-12-18 20:33. Entry 2 was approved by Lars 2026-12-19 08:48 ("yes") and added to the DecisionLog; Phase 3 started then.

### Phase 1: never-started downloads survive any exit; the first Ctrl+C drains (RX1-RX6, PI1-PI5)

**2026-12-18 implementation note.** Implemented snapshot recovery and plain-batch Stop with
the immediate fallback. Dirty flags alone did not emit saves, so queue changes now do.
Confirmed that Tauri can exit before worker drop and added a desktop close flush.

**2026-12-18 review and verification note.** An independent review approved Phase 1 (no lost or
duplicate work on any exit path). Its corrections were applied: no save per cancellation after
Stop, a 10-second limit on the desktop close flush, exit 130 only for a stalled interrupted drain
(other errors keep 2, and the final summary prints), deterministic interrupt tests, and tests for
the worker flush and the morning Stop-unavailable fallback. `cargo test --workspace` (-j 1) on the
final tree, 20:09-20:10: 1,737 passed, 0 failed, 1 ignored (the real-corpus test). The seven timing
tests (the six in `harvester_ui_bridge/tests/host_drain_cost.rs` and
`driver_flushes_the_trailing_snapshot_without_another_message`) were left out because another
project was compiling; the review found this change does not touch what they measure. **Phase 1
is not fully green until they pass in a quiet window.**

**2026-12-18 timing-test note.** The seven timing tests ran once on `0eea06d` in a quiet moment
(no other build, CPU 3 %, 10.3 GB free), 20:14:00-20:14:54: `cargo test -p harvester_ui_bridge`
passed, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` included, no budget changed, no
rerun. **Phase 1 is fully green.**

Regression tests, each seen failing first:

- Core: `snapshot_saves_never_started_downloads_as_pending_intake`: queued jobs are in the
  snapshot's pending intake; in-flight and successful jobs are not; a URL already pending appears
  once; the in-memory pending intake is unchanged.
- Core: `restart_queues_each_saved_url_exactly_once`: capture, restore into a fresh state, start a
  Full run: each never-started URL is queued once; a URL with a restored successful job is not.
- Batch (host adapter, `install_interrupt`):
  - `plain_interrupt_keeps_queued_downloads_for_the_next_run`: exit 130; both URLs saved; a
    restart queues each once.
  - `plain_interrupt_keeps_the_download_in_flight`: it completes during the drain, is saved, and is
    not queued again after restart.
  - `plain_interrupt_keeps_a_late_poll_reply`.
  - `interrupt_when_stop_is_unavailable_returns_promptly`: no further model request is sent after
    the interrupt.
  - `second_interrupt_leaves_queued_urls_saved`: the last saved snapshot, without the final save,
    already holds the never-started URLs.
  - `stalled_drain_keeps_never_started_urls`: the watchdog ends the drain; the saved file still
    holds them.
- Desktop exit, windowless: `desktop_close_mid_run_keeps_queued_downloads`: a session with queued
  downloads saves through the persistence worker; a new startup from that file queues each once.
  Written at the I/O or desktop-host level, in the style of the Phase 3 DataLossGuards startup
  tests (`crates/harvester_ui/src/host.rs` tests).
- The morning contract tests stay green unchanged.

Planted faults: (1) remove the never-started merge from `capture`: the snapshot, restart, second
interrupt and desktop-close tests fail; (2) restore `drain_on_interrupt: false` for the plain
cycle: the in-flight test fails; (3) remove the PI2 fallback: the Stop-unavailable test fails.

Docs: README (Ctrl+C in a plain batch, what survives an exit), Architecture (persistence and batch
shutdown), EngineeringDiary.

### Phase 2: a refused AI key fails the run as a whole (AK1-AK8)

**2026-12-18 implementation note.** HTTP 401 and 403 now halt dispatch. The
morning gate reports reason `ai_access_refused` and commits no
omissions. The two-run mock reproduced `nothing_new` before the fix and exported
the article on retry afterward. At `96e5c90` a late run quota could replace a
provider halt. That exception still applies to credits and rate limits, but
the first halt wins when a key refusal and a quota arrive in either order.
Lars approved decision 1(a) and DecisionLog entry 1 on 2026-12-18 at 20:33. After the review a
refused key wins over any earlier halt (credits, rate limit, run quota), so the user is told to check
the key, which is what blocks the run.

**2026-12-18 review and verification note.** An independent review found no lost-work or
wrong-halt defect. Its corrections were applied: a refused key wins over an earlier halt, gate tests
with several failure facts at once, end-to-end tests that a single HTTP 400 or 501 affects only its
article, and doc wording. `quota_halt_first_still_reports_quota` was replaced by the new precedence
tests, because it pinned the reversed rule. `cargo test --workspace` (-j 1) on the final tree,
20:59-21:00: 1,755 passed, 0 failed, 1 ignored (the real-corpus test). The seven timing tests were
left out because another project was compiling; the review found this change does not touch what
they measure. **Phase 2 is not fully green until they pass in a quiet window.**

**2026-12-18 timing-test note.** The seven timing tests ran once on `5e7a65e` in a quiet moment
(no other build, CPU 10 %, 10.1 GB free), 21:01:57-21:02:50: `cargo test -p harvester_ui_bridge`
passed, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` included, no budget changed, no
rerun. **Phase 2 is fully green.**

Regression tests:

- I/O: `map_llm_event` maps `AuthenticationFailed` and `Http { 403 }` to the typed result;
  `Http { 400 }` and `Http { 500 }` stay `Failed`.
- Core:
  - `refused_key_halts_dispatch_and_fails_pending_work_unsaved`.
  - `several_refusals_in_flight_set_one_halt_and_one_notice`.
  - `quota_halt_first_still_reports_quota`.
  - `refused_key_halt_clears_when_a_new_run_starts`, and at the desktop's interactive triage start.
  - `refused_key_morning_gate_commits_no_omissions`, with `left_out` unchanged.
- Batch contract: the review's two-run reproduction. Run 1 with the mock provider refusing the key
  exits 20 with the agreed reason and writes nothing; run 2 with a working mock exports the
  article (today it reports `nothing_new`).
- Batch contract: an isolated validation failure is still left out and named (AK7 pinned).
- Byte-exact result-line fixture for the new reason.

Planted faults: (1) drop the halt: the two-run test fails on run 2's export; (2) map 401 back to
`Failed`: the I/O test fails.

Docs: ArchiveExportFormat, Architecture (model halts), EngineeringDiary, DecisionLog entry 1.

### Phase 3: a URL turned away by the run limit waits for the next run (DL1-DL8)

**2026-12-19 implementation note.** The effect runner reports download cap refusals as typed
deferrals. The reducer settles deferred jobs and saves their URLs in pending intake. The next Full
run queues them before polling and includes them in the download stage. Runtime snapshots persist
only successful job history, so a fresh process tests durable intake and queue order. The
same-session retry tests the cancellation and deferral outcome filter. The morning gate uses
source-poll failure counts and continues to allow publication after download deferrals. The
desktop notice and stage progress are covered by IPC 22 fixtures.

Regression tests:

- I/O: with a one-URL cap, the second job reaches the reducer as `JobDeferred`.
- Core:
  - `deferred_job_settles_the_download_stage`: a run at the cap settles without the watchdog.
  - `deferred_job_goes_to_pending_intake_and_is_not_a_failure`: cycle outcome, failure counts and
    blacklist unchanged.
  - `reingest_accepts_cancelled_and_deferred_urls_by_type`.
  - `deferred_job_is_not_saved_twice`: its URL is in pending intake once, not also as a
    never-started download (RX1).
- Batch:
  - The review's reproduction: with a one-URL cap, two consecutive Full runs each start one
    distinct URL, including across a restart.
  - `all_deferred_run_exits_0`, and a run with deferrals and a real failure keeps today's exit code.
  - The final summary prints the deferred count.
- Frontend and bridge: the deferred sentence on the run-finished notice; the IPC 22 pin and
  fixtures.

**2026-12-19 review note.** An independent review approved Phase 3: no held URL is lost, fetched
twice or saved twice, the cap still holds, and the test-only `test-engine-config` feature is absent
from normal builds. Its corrections were applied: the desktop job list shows quiet "Stopped" and
"Held" markers (neither is a failure; IPC 22 also carries both outcome values); a test for a
deferral after Stop mixed with a cancellation; a deferral for a download that already started
settles the job, logs a warning and is not retried (a started fetch may have written a file); the
notice and batch summary say "next Full run". Unlike Phases 1 and 2, this change touches what the
`host_drain_cost` tests measure (every snapshot gains small fields), so the seven timing tests must
pass in a quiet window before Phase 3 is fully green.

**2026-12-19 verification note.** On the final Phase 3 tree: `cargo test --workspace` on one core,
09:38-09:41, 1,783 passed, 0 failed, 1 ignored, with exactly the seven timing tests left out
(another project was compiling); `harvester_ui` tests, both clippy checks, `cargo fmt --check`, and
the frontend check, build and 195 tests all passed. The seven timing tests (`cargo test -p
harvester_ui_bridge`, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message`) passed once in a quiet moment,
10:19-10:20, on the same tree, no budget changed, no rerun. The desktop connection check (`cargo run
-p harvester_ui -- --probe-ipc`) ran once on Lars's word, with his Harvester closed, 11:19-11:21:
exit 0, report `passed: true`, all four cases passed. **Phase 3 is fully green.**

Planted faults: (1) send the deferral as `Failed` again: the two-run and exit-code tests fail;
(2) leave the deferred outcome out of the settled sum: the settle test fails; (3) drop "deferred"
from the re-admission filter: the same-session retry test
(`held_url_is_retried_before_polling_again_in_the_same_session`) fails. A restart cannot catch
this fault, because snapshots keep only successful jobs, so no outcome survives a restart.

Docs: Architecture (download cap), README (held for the next run), EngineeringDiary,
VisualDesignSpec if the notice needs a style note, DecisionLog entry 2.

## Resource needs

| Phase | Builds | Quiet window | Desktop connection check | Lars |
| --- | --- | --- | --- | --- |
| 1 | core, I/O, batch, desktop host (`-j 2`) | one full workspace run before commit | no (no IPC change) | none |
| 2 | provider kit, I/O, core, batch | one full workspace run | no | decision 1, entry 1 |
| 3 | engine, I/O, core, batch, bridge, frontend | one full workspace run | yes (IPC 22); his window closed | entry 2 |

No phase needs network, API keys, the launchers, a live model or the GPU. Reproductions use the
mock provider, host adapters and temporary folders.

## Unknowns (stated, not resolved here)

- **Resolved in Phase 1: the desktop's last save at exit.** Confirmed: Tauri 2.11.5's run path
  exits the process directly, so the last debounced snapshot could be lost. Fixed in Phase 1 with
  a bounded close flush (see Design). Remaining: a URL queued between that flush and process exit,
  or a flush that hits the 10-second limit, recovers only from the last completed save.
- **How often these happened in real runs.** The review reproduced them only in controlled
  examples. Reading the morning logs to check is Lars's call.
- **Backlog growth (Phase 3).** If discoveries steadily exceed 500 a run, held URLs accumulate.
  Nothing is lost and the count is reported.
- **Model results in flight when the desktop closes** are lost as today; they are retried by the
  next run at the cost of the calls. Not changed here.

## Out of scope

Findings 5, 7, 8 and 9 and policy findings 10-12 (a later plan); import's interrupt (nothing lost).

Found in the Phase 2 review, for a later plan: when the AI worker is missing or unavailable, I/O
sends a per-article `Failed` (`crates/harvester_io/src/effect_runner/dispatch.rs` ~386-411), so a
morning run would still record every article as left out. Same shape as finding 3: a run-level
cause flattened into article failures.

## Coupled documents

`docs/ArchiveExportFormat.md` (Phase 2), `docs/Architecture.md` (all phases), `README.md` (Phases 1
and 3), `docs/EngineeringDiary.md` (all phases), `docs/DecisionLog.md` (Phases 2 and 3, on Lars's
yes), `docs/visual_design/VisualDesignSpec.md` (Phase 3, if needed). `docs/SourceReview.md` is
deleted in the commit that handles its last finding.

## Revision log

- **Revision 1** (2026-12-18 15:24-15:29): first draft.
- **Revision 2** (2026-12-18 16:12-16:14, after the plan review of 15:38-15:40). The review's seven findings:
  1. Desktop close loses queued downloads too: now covered by RX1 (save never-started downloads in
     every snapshot), which also covers the second Ctrl+C and a crash. Duplicates handled by RX2,
     RX3 and the stated residue RX6.
  2. A deferred job could stop the run from settling: DL2 and a settle test.
  3. Ctrl+C could be ignored when Stop is unavailable: PI2 fallback and a test.
  4. An all-deferred run could exit 1: DL4 and exit-code tests.
  5. Phase 2 wording ("failed, not withdrawn") corrected; tests added for the halt clearing and for
     several refusals in flight.
  6. A stalled drain could skip the final save: PI4 and a test.
  7. The desktop's last save at exit: marked UNVERIFIED under Unknowns, with the fix if confirmed.
  Phase order changed: the exit-recovery phase is first, the rejected key second, the download limit
  third.
