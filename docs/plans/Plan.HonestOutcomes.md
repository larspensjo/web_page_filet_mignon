# Plan: long URLs, run-level AI failures and plain-batch outcomes (source review finding 9 and the FalseSuccess follow-ups)

**Status: revision 2, reviewed draft (2026-12-20). Phase 1 fully green and committed (2026-12-20). Phase 2 fully green and committed (2026-12-21). Phase 3 fully green and committed (2026-12-22). Phase 4 fully green and committed (2026-12-22). Phase 5 fully green and committed (2026-12-22); the plan is complete. Decisions 1 and 2 settled
(delegated by Lars to Claude, 2026-12-20); decision 3 (Decision Log texts) is approved phase by
phase when each phase starts.** Written from `main` at `1aa8c36`. Sources: `docs/SourceReview.md`
finding 9 (12 December, `3b6f79b`), the "Out of scope" list of `docs/plans/Plan.FalseSuccess.md`,
the note at `docs/plans/Plan.SilentWorkLoss.md:481-483`, the blindspot scout's report of
2026-12-20, and Lars's decision of 2026-12-20 "A, outage failures wait for the next run", as
narrowed by decision 2 below. Revision 2 applies all eight issues and four recommendations of the
same-day Codex review (see "Revision log"). Every file:line below was read at `1aa8c36`.

Planning only. No phase starts without its own go. Each phase needs a build slot, and before its
commit a full `cargo test --workspace` on the final tree without the seven timing tests, plus the
seven timing tests run separately in a quiet window. Changes stay uncommitted unless committing is
authorized; commit headlines read `Plan.HonestOutcomes Phase N: ...`.

Terms:

- **the result line**: the morning run's machine-readable last line, read by AI_portfolio
  (`docs/ArchiveExportFormat.md`, "Batch result line").
- **the record**: the per-target portfolio record in the checkpoint
  (`crates/harvester_core/src/morning_archive.rs:29-47`). Its `left_out` map keeps a URL out of
  every later morning selection; `pending_left_out` holds the omissions of a publication that is
  recorded as intended but not yet confirmed.
- **confirmation**: the portfolio's processed mark for an archive, recorded as consumer evidence.
  Only confirmation moves the morning window start; an unconfirmed span is replayed by the next
  run (`morning_archive.rs:287-388`, `docs/Architecture.md:256-274`).
- **run progress**: `RunProgress` (`crates/harvester_core/src/run_progress.rs:112-128`), the
  per-run stage counts, source failures and activity feed.
- **the AI worker**: the model worker thread started by `LlmHandle::new`
  (`crates/harvester_engine/src/llm/handle.rs:119-127`) and the I/O thread that forwards its
  replies to the reducer (`crates/harvester_io/src/effect_runner/mod.rs:36-75`, `:567-572`).
- **system failure**: a model request that failed because of the connection or the system, not
  the article's content (Lars's decision; the exact list is SF1). Lars's own word was "outage".
- **content failure**: a model request that failed because of the article or the model's answer
  for it, for example an answer that fails validation.
- **waiting article**: an article whose model work failed only with system failures, less than
  seven days after it was fetched, in a run that was not halted.
- **carried article**: a waiting article that a later morning includes although it was fetched
  before that morning's window start (Phase 5).

## Goal

The three problems share one shape: something went wrong for the whole run, or for a reason that
was not the article's fault, and the run either reports a clean result or quietly drops articles.
After this plan:

- a stored article always carries its full URL, and two articles never merge because their URLs
  are long (finding 9);
- a run whose AI worker has stopped, whose processing could not start, or whose model requests
  keep failing on the connection or the system fails as a whole; a morning run in that state
  publishes nothing and records no article as left out; no run waits forever for a stopped
  worker, and no completed, paid answer is thrown away while detecting it (follow-up 2, widened by
  Lars's decision);
- an article whose model request failed on the connection or the system is not left out of the
  morning feed for seven days after it was fetched; it waits and reaches a later morning archive
  once processed; only if it is still failing that way after seven days is it named as a failed
  article (Lars's decision as narrowed by decision 2);
- a plain batch that did nothing because everything it tried failed exits 1 and says why
  (follow-up 3).

## Verified facts (2026-12-20, read from `1aa8c36`)

### Finding 9: long URLs

- Both article writers pass the URL through `sanitize_yaml_value`
  (`crates/harvester_engine/src/frontmatter.rs:37`, `:77`), which replaces CR and LF with a space,
  cuts the value to `FRONTMATTER_VALUE_MAX` = 500 characters (`:4`, `:186-191`) and quotes and
  escapes it. Titles, encoding, dates and the import fields go through the same function.
- `parse_frontmatter` reads each line whole and unescapes it (`frontmatter.rs:109-169`); it has
  no length limit. Neither has the corpus scanner (`crates/harvester_engine/src/briefing.rs:150-169`)
  nor the scan index (`crates/harvester_engine/src/briefing/corpus_index.rs:204-207`).
- File names hash the full URL (`crates/harvester_engine/src/filename.rs:7-11`), so two long URLs
  give two files with the same stored (cut) URL.
- The exporter keys documents by `archive_url_key` of the stored URL and keeps the first
  (`crates/harvester_engine/src/export.rs:420-424`), so one of the two articles disappears from
  the archive. The source review placed this at `export.rs:374`; it has moved.
- The cut URL also no longer matches the job's URL, so the scanner's article is not the job's
  article.
- The import path has a second way to cut a URL (Codex review): its last fallback, the browser
  "saved from url" comment (`crates/harvester_engine/src/import.rs:538-539`, `:605-627`), looks
  only at the first 2,048 bytes (`:35`, `:608`), gives up if that prefix ends inside a multi-byte
  character (`:609`), and ends the URL at the first whitespace **or hyphen** (`:618-620`), so most
  real URLs found this way are cut. The canonical link, `og:url` and JSON-LD fallbacks come first.
- The existing tests pin the title limit (`crates/harvester_engine/tests/frontmatter_security.rs:55-67`)
  and the single-line rule for URLs (`:41-52`). No test covers a long URL or a comment-only URL
  with a hyphen.
- `docs/CorpusFormat.md:45` requires `url`, `title` and `fetched_utc` and sets no length;
  `CORPUS_SCHEMA_VERSION` is 1 (`crates/harvester_engine/src/corpus_manifest.rs:9`).
- Live corpus, checked 2026-12-20: no frontmatter `url` of 400 characters or more in
  `output/**/*.md`; one of 340 or more (the brief's scan found the longest at 354, in both the
  corpus and the saved history). The 27 imported files (`*--imported-*.md`) all carry complete
  URLs; none was cut at a hyphen. No stored file needs repair.
- URL intake has no length rule (`crates/harvester_engine/src/url_policy.rs:8-13`); invalid URLs
  are refused visibly before download (`crates/harvester_io/src/effect_runner/mod.rs:575-584`).

### Run-level AI failures: where a morning run can lose its AI

The brief asked in which real situations a morning run has no AI worker or a worker that stops
taking requests. Traced:

- **Missing, empty or unreadable key**: the morning run ends as `usage_error` before any work
  (`crates/harvester_batch/src/runner.rs:211-219`). So a morning run always has a worker, and the
  "LLM not configured" branch (`crates/harvester_io/src/effect_runner/dispatch.rs:419-431`) is
  unreachable there.
- **No triage model or bad prompt metadata**: startup readiness fails
  (`crates/harvester_core/src/state/startup_readiness.rs:84-95`, `:166-190`) and the gate reports
  `saved_results_unavailable` (`crates/harvester_core/src/morning_archive.rs:496-497`).
- **Worker thread dies**: possible through `Runtime::new().expect` at worker start
  (`handle.rs:342`), a poisoned usage-tracker lock in the worker loop (`:353`, `:357`), or
  `.expect("semaphore closed")` (`:366`; the semaphore is never closed, so in practice not).
  Then sending a request fails and I/O answers that one request with an ordinary
  `Failed { reason: "LLM worker unavailable" }` (`dispatch.rs:399-411`). The forwarder ends
  quietly when the worker's channel closes (`effect_runner/mod.rs:50`); requests already sent
  never get an answer.
- **One request's task panics** (found while tracing): each request runs as a separate task
  (`handle.rs:372-376`) whose join result is looked at only at shutdown (`:385-408`). A panic
  inside it leaves that request without an answer while the worker lives on. The task reserved a
  call slot before calling the provider (`:455-483`) and releases it only on the ordinary failure
  paths (`:498`, `:568`), so a panic before the usage is charged (`:600-621`) also leaves the
  reservation counted. Every answer goes through `send_llm_completed`, which unwraps the
  usage-tracker lock (`:321`); after a panic that held that lock, no further answer or usage update
  can be sent.
- **The forwarder holds each completion until its usage update arrives** and forwards the usage
  first (`effect_runner/mod.rs:41-74`), so a completion can be in transit when another thread
  notices the worker is gone. The reducer applies a completion to its article only while the
  request still has an owner (`crates/harvester_core/src/update/llm_completed.rs:31-44`,
  `:55-119`); a request settled earlier has none, so a late genuine result would be lost.
- **The run then hangs**: the batch's no-progress watchdog resets whenever work is in flight
  (`crates/harvester_batch/src/no_progress.rs:25-44`), fed by `pipeline_has_in_flight_work()`
  (`crates/harvester_batch/src/runner/dispatch_loop.rs:276`, `:495`). An unanswered model request
  counts as in flight forever. The same watchdog type also guards import
  (`crates/harvester_batch/src/import_mode.rs:194`, `:323`) and archive publication
  (`crates/harvester_batch/src/runner/archive.rs:84`, `:135-173`), and a regression test allows
  1,100 seconds of quiet download work (`no_progress.rs:62-73`).
- **Provider or network outage** (the realistic case): every provider error that is not 401, 403
  or 429 becomes a per-article `Failed` (`crates/harvester_io/src/effect_helpers.rs:321-333`),
  and so does a failed save of a paid result to `llm_results/` ("replay persistence failed",
  `:334-342`) and every other worker error (`:343-348`). The worker already retries a
  retryable error once after 2 seconds (`handle.rs:521-537`, `:65`, `:936`). In a morning run each
  such article is then left out as `failed:<stage>` for good; the contract test
  `isolated_http_501_leaves_out_only_the_failed_article`
  (`crates/harvester_batch/tests/archive_out_contract.rs:1098-1122`) pins that today, beside the
  HTTP 400 case (`:1093-1096`).
- Provider error types (`crates/openai_provider_kit/src/types.rs:249-276`): `Http { status }`,
  `RateLimited`, `AuthenticationFailed`, `InvalidResponse`, `Network`, `Timeout`,
  `QuotaExhausted`, `Configuration`, `ContentFiltered`. OpenAI maps 401 to
  `AuthenticationFailed`, 429 to `RateLimited` or `QuotaExhausted`, any other status to `Http`
  (`crates/openai_provider_kit/src/openai.rs:81-105`); a transport timeout (120 s, `:13`) to
  `Timeout` and any other transport error to `Network` (`:183-191`). `InvalidResponse` covers
  three different things: a reply body that is not the expected JSON, a reply without choices, and
  a message whose text cannot be extracted (refusal, empty, cut off) (`openai.rs:135-155`). Only
  `InvalidResponse` has the key scrubbed from its detail on the way out (`openai.rs:233-240`);
  `Http` and `Network` details are scrubbed where they are built.
- Worker errors (`handle.rs:261-290`): `ProviderError`, `ValidationFailed`, `QuotaExhausted`,
  `PromptNotFound`, `PersistenceFailed` (both after a successful and after a failed validation,
  `:664-688`, `:744`), `InputTooLarge`, `TemplateRenderFailed`.
- The reducer already turns two provider causes into run-level halts: an access refusal at once,
  and three rate-limited requests in a row (`llm_completed.rs:124-138`; counter in
  `crates/harvester_core/src/state/provider_alert.rs:4-19`). Only a `Success` resets that counter.
  It is reset only at triage start (`crates/harvester_core/src/update/triage.rs:199-201`), which a
  run skips when its initial article set is empty
  (`crates/harvester_core/src/update/processing.rs:123-131`); later loads admit work directly
  (`triage.rs:75-81`). A run is created in `begin_run_if_needed`
  (`crates/harvester_core/src/update/pipeline_run.rs:118-139`).
- Halts: `ModelDispatchHalt` has `RunQuota`, `AccessRefused`, `ProviderCredits` and `RateLimit`
  (`crates/harvester_core/src/state/llm.rs:256-262`). An access refusal always wins; a run quota
  replaces credit and rate-limit halts; otherwise the first stays (`:97-117`). A new run clears
  every halt (`:127-134`); each halt's notice ends with "start another run" (`:136-150`, crate
  private).
- The morning gate (`morning_archive.rs:476-509`) checks, in order: interrupted, runtime state
  withheld, result store refused, startup readiness not ready (`saved_results_unavailable`),
  source registry failed, access-refused halt (`ai_access_refused`), any other halt
  (`quota_halted`), every scanned source failed (`total_failure`). It never reads AI
  availability. A rate-limit or credit halt therefore reports `quota_halted` today.
- AI availability (`crates/harvester_core/src/state/mod.rs:100-111`) has the reasons
  `ResultStoreUnavailable`, `MissingApiKey` and `NoTriageModel`. A run is armed for AI work only
  when triage AI is available (`pipeline_run.rs:179-183`). The desktop shows the reason as
  `ai_unavailable_message`, a plain string
  (`crates/harvester_core/src/state/ai_availability.rs:78-97`, `view_builder.rs:102-107`), and
  disables Resume with it. Metadata reconciliation keeps `MissingApiKey` but resets any other
  reason (`ai_availability.rs:45-69`).
- `LlmResultKind` (`crates/harvester_core/src/msg.rs:413-446`) has `Success`, `ValidationFailed`,
  `QuotaExhausted`, `RateLimited`, `AccessRefused` and `Failed`. Stage handlers fail the article
  for every non-success (`llm_completed.rs:288-301`, `:351-359`). `Msg::LlmCompleted` is built in
  many places, including the timing test `crates/harvester_ui_bridge/tests/host_drain_cost.rs`;
  adding a variant does not touch those sites.
- The byte-exact result-line fixtures are compared against lines built from fixed values in
  `crates/harvester_batch/src/archive_result/tests.rs:35-78`, separately from the end-to-end
  contract tests.

### Processing that could not start (scout 3)

- `processing::fail` (`processing.rs:39-52`) disarms the run's AI admission. It is called for
  `ProcessingConfigurationFailed` (`crates/harvester_core/src/update/mod.rs:568-577`; the run-start
  reload of the prompt contexts, `crates/harvester_io/src/effect_runner/configuration.rs:108-122`)
  and for a failed article-list load (`triage.rs:84-116`), but acts only while the run's
  processing start is pending, so a later wave's failed load does not disarm, it only drops that
  wave (`triage.rs:107`).
- Only a failed *initial* article-window load reaches startup readiness (`triage.rs:108-113`,
  `startup_readiness.rs:88`). Neither of the other two reaches the morning gate.
- The morning request lists every unsettled in-window article as `failed:<stage>` or
  `not_finished` and saves them as omissions (`crates/harvester_core/src/update/morning.rs:464-490`,
  `:515-544`). Not yet confirmed by a test that a configuration failure or a later failed load ends
  this way; Phase 3 starts by confirming it.

### Morning window, processing window and replay

- A morning run sets the processing window to the morning window start (`morning.rs:270`).
- Every layer filters by that window: article loading forwards the bound
  (`corpus_index.rs:229-256`, applied at `:355-373`) and matching rejects members outside it
  (`crates/harvester_engine/src/briefing/corpus_index/matching.rs:214`); the saved-results
  projection marks window membership and keeps older entries only if fetched in the last 24 hours
  (`crates/harvester_core/src/state/saved_results.rs:24-38`, `:183-196`); signal selection takes
  only in-window entries (`crates/harvester_core/src/state/signal_candidate_access.rs:174-181`);
  the morning request filters by the window (`morning.rs:464-467`); archive selection, folds, the
  priority snapshot and annotations filter by it (`crates/harvester_core/src/update/archive.rs:397-427`,
  `:468-499`); the export keeps only in-window documents (`export.rs:421`) and its read hints may
  skip a file proven older than the window start (`export.rs:409-411`; `corpus_index.rs:111-129`).
- The window start moves only when the portfolio confirms an archive. Without confirmation the
  next run replays the same span with a superseding archive (`morning_archive.rs:345-379`);
  `left_out` entries retire once the window start passes their fetch date (`:351-353`);
  `pending_left_out` is cleared when an intent does not match the target (`:314`).
- An article fetched in a published window that was neither published nor recorded as left out is
  therefore outside every later window once that archive is confirmed. The 2026-12-19 entry "A
  selected article the archive cannot include is left out and named" says: "Never advance the
  morning checkpoint past an article that was neither published nor named as left out."

### Plain batch outcome (follow-up 3)

- `classify_cycle_outcome` reads downloads and the three model stages from run progress
  (`dispatch_loop.rs:78-95`, counts from `crates/harvester_batch/src/runner/reporting.rs:19-37`);
  nothing to do counts as success. Exit 1 only for total failure or an unreadable source list
  (`runner.rs:78-80`), or for a refused result store or failed final save (`runner.rs:466-473`).
- Run progress already records source poll results (`pipeline_run.rs:431-448`) and a failed
  article-list load (`:513-525`, stage `LoadingArticles`). The classifier reads neither, nor model
  halts, nor processing failures. So a run in which every source failed exits 0 with "0 queued
  URLs", and so does a run whose processing could not start.
- The helpers that would explain these are private to core: the grouped source-failure text
  (`run_progress.rs:270`), the halt notice (`state/llm.rs:136`) and the poll counts
  (`morning.rs:97-105`).
- A finished download outside the poll tracker returns before touching the download stage
  (`pipeline_run.rs:486-490`). Whether a plain batch can have such a download is not known (it
  has no URL option, `crates/harvester_batch/src/cli.rs`); Phase 2 checks it first.
- The final summary (`reporting.rs:114-160`) prints counts and the deferral message only. The
  source-list problem is printed separately (`runner.rs:459-462`).
- README (`README.md:152-159`) says "Failed source polls do not count toward the exit code".
- No script reads the plain batch's exit code (Plan.FalseSuccess Phase 4 review).

## Requirements

### Full URLs (UL): Phase 1

- **UL1** Both article writers store the URL in full, whatever its length. The single-line rule
  (CR and LF become a space) and the quoting and escaping stay.
- **UL2** Titles and every other frontmatter value keep the 500-character limit.
- **UL3** No new length limit on URLs anywhere: not in the writers, not at intake, not in export.
- **UL4** Two articles whose URLs differ only after character 500 export as two documents, on the
  download path and on the import path, and each is found by its job's URL.
- **UL5** The import fallback that reads the browser "saved from url" comment returns the whole
  URL: it finds the marker within the first 2,048 bytes as today, reads the URL to the end of the
  comment (`-->`) or the first whitespace even if that lies past those bytes, keeps hyphens, and
  does not give up when the 2,048-byte prefix ends inside a multi-byte character.
- **UL6** Existing article files are not touched. There is nothing to repair (verified fact).
- **UL7** No corpus schema bump: every reader already accepts any length. `docs/CorpusFormat.md`
  states that `url` is the full URL.

### Plain batch outcome (PE): Phase 2

- **PE1** Core offers one public, read-only view of this run's run-level facts, built only from
  state the reducer owns: (a) sources were polled and every one failed (the morning gate's poll
  counts); (b) this run's processing could not start or continue (configuration reload failed, or
  an article-list load failed in any wave); (c) model dispatch was halted during this run (any
  kind), with its notice; (d) the AI stopped during this run (added by Phase 3). It also exposes
  the grouped source-failure text. The batch only reads this view.
- **PE2** Each fact present counts as a failure. The existing rule stays: exit 1 when the run has
  a failure and no new success (download, or model result not reused). A failed source poll
  counts only through (a); one of several sources failing changes nothing, and a successful poll
  is not a success.
- **PE3** AI that was unavailable before the run started (no key, no triage model) is not a
  failure of this run; such a run is classified by its downloads as today.
- **PE4** The final summary prints one plain line per fact present: the source failure summary,
  the processing failure reason, and the halt or AI notice.
- **PE5** Unchanged: an idle run and a run with only held URLs exit 0; mixed results exit 0; a
  refused result store or failed final save still exits 1; Stop or Ctrl+C gives 130; the morning
  result and exit codes and import mode's own classifier do not change.
- **PE6** A failed download outside the poll tracker counts as a failed download, if a plain batch
  can have one (checked first).
- **PE7** The processing failure is stored on run progress, so it belongs to one run and the next
  run starts without it.

### Stopped AI worker and failed processing start (WS): Phase 3

- **WS1** Only the forwarder announces that the AI worker stopped, and only after it has
  delivered every reply the worker had already sent, including a held completion and its usage
  update. It does so when the worker's reply channel closes without a stop having been requested.
  An orderly shutdown is never announced. A failed send answers only that unsent request (which no
  genuine reply can follow) and announces nothing itself.
- **WS2** Every request the worker accepted gets exactly one answer, through the same reply
  channel as ordinary answers. A request whose task panics is answered as a system failure ("AI
  worker fault"). A reservation that was not yet charged is released when the task unwinds; usage
  already charged stays counted. Every use of the usage-tracker lock recovers from poisoning, so
  the answer and its usage update are always sent; after the first poisoning the worker refuses
  new requests as worker faults and stops, which WS1 then announces.
- **WS3** Stopped and faulted answers arrive as a new result kind, `SystemFailure { reason }`.
  Stage handlers treat it like `Failed` in this phase.
- **WS4** On "worker stopped" the reducer: sets AI availability to unavailable with a new reason,
  `ModelWorkerStopped`, for the rest of the session (metadata reconciliation and new runs keep
  it, as for `MissingApiKey`); halts article-model dispatch for the active run with a new halt
  kind, `WorkerStopped`, which replaces every earlier halt except an access refusal; settles every
  model request still pending at that moment as a system failure without a saved result; and
  emits no further model request while AI is unavailable, including after an interactive triage
  start clears provider halts. A repeated announcement changes nothing. Usage totals are left as
  the last usage update set them (the 2026-12-20 rule that completed calls are always counted).
- **WS5** No batch run waits forever: in the processing dispatch loop only, outstanding model
  requests with no model reply (completion or usage update) for 15 minutes end the loop as a stall
  (`cycle_stalled`). Downloads, import and archive publication keep their current watchdog rules,
  including the 1,100-second quiet-download regression.
- **WS6** A run whose processing could not start or continue is a run-level failure (fact from
  Phase 2).
- **WS7** The morning gate (decision 1): a processing failure of this run reports
  `saved_results_unavailable` at that check's position; AI unavailable for a reason no earlier
  check covers, or a `WorkerStopped` halt, reports `ai_unavailable`, checked right after
  `ai_access_refused` and before `quota_halted`. Nothing is published and no omission recorded;
  target, sidecar, record and checkpoint stay as they stood after startup reconciliation.
- **WS8** The desktop shows "AI features unavailable: the AI worker stopped unexpectedly. Restart
  the Harvester." in the existing `ai_unavailable_message`, and the run's completion notice says
  the same. No notice says "start another run" for this state. No desktop format change.
- **WS9** The plain batch counts a stopped worker as PE1 (d) and prints the notice.

### System failures (SF): Phase 4

- **SF1** A model failure is a system failure when its cause is: provider HTTP status 404, 408 or
  500-599; `Network` (DNS, TLS, proxy, refused or reset connection); `Timeout`; a reply body
  that is not readable provider JSON or has no choices; `Configuration`; `PromptNotFound`;
  `TemplateRenderFailed`; `PersistenceFailed` (a paid result that could not be saved); a worker
  fault; a stopped worker. It is a content failure when its cause is: `ValidationFailed`;
  `InputTooLarge`; `ContentFiltered`; a reply whose message text cannot be used (refusal, empty,
  cut off); any other HTTP status from 400 to 499 except 401, 403, 404, 408 and 429. Access
  refusals, rate limits and quota exhaustion keep their own paths.
- **SF2** One function in the engine classifies a worker error; I/O maps system failures to
  `SystemFailure` and content failures to `Failed` or `ValidationFailed` as today. The provider
  kit distinguishes an unreadable reply body from unusable message text; both keep the key
  scrubbed from their detail.
- **SF3** Three article-owned system failures in a row, with no `Success` in between, halt
  article-model dispatch with a new per-run halt kind, `SystemFailure`. Content failures neither
  count nor reset. The counter is separate from the rate-limit counter and uses the same
  threshold of three. Both counters reset when a run is created (`begin_run_if_needed`), so every
  run starts at zero whether or not it reaches triage start; `Success` also resets them.
- **SF4** Precedence: an access refusal wins over everything; `WorkerStopped` over every other
  halt; a run quota over credit, rate-limit and system-failure halts; among those three the first
  stays.
- **SF5** The morning gate reports a `SystemFailure` halt as `ai_unavailable` (decision 1), with
  WS7's effects.
- **SF6** The desktop notice reads "AI requests stopped after repeated connection or system
  failures (<reason>). Start another run later to process the rest." It is a per-run halt: the
  next run clears it.
- **SF7** In a morning run that is not halted, an article whose only failures this run were system
  failures, and which was fetched less than seven days before the run's export request, is a
  waiting article: it is not noted as failed, not named in `left_out` and not recorded. An article
  without a usable fetch date counts as fetched at the run's export request in this phase. Any
  content failure makes it an ordinary failed article. A system-failed article fetched seven or
  more days ago is an ordinary failed article, named `failed:<stages>`.
- **SF8** Until Phase 5 lands, a morning run that passes every other gate check but has a waiting
  article publishes nothing: it reports `cycle_failed` with `ai_unavailable`, records nothing, and
  the next run retries every article in the unchanged window. This interim rule means Phase 4
  never runs with an outage-failed article recorded as left out. Phase 5 replaces it.
- **SF9** The plain batch prints the halt notice (PE4) and counts the halt (PE1 c). Single system
  failures count as failed work in run progress, as today.

### Waiting and carried articles (WA): Phase 5 (decision 2)

- **WA1** In a morning run that passes the gate, waiting articles (SF7) are saved with the intent
  (`pending_waiting`) and move to the record's `waiting` map on every path that completes the
  publication (normal reply, lost-reply recovery, startup reconciliation), as pending omissions
  do; an intent that does not match the target drops them with its omissions, since that window
  did not move. A `nothing_new` run records them in the same write as its omissions. SF8's
  hold-back is removed.
- **WA2** Each `waiting` entry keeps the URL, the fetch date and, for an article without a usable
  fetch date, the time it first waited. Its seven days count from the fetch date, or else from
  that first time.
- **WA3** The record's `waiting` entries are morning members although fetched before the window
  start. One reducer-owned membership rule, used only by morning runs, admits them in every
  layer that filters by the window: the initial article load and every later refresh (the load
  carries them as an exemption from the date bound), the saved-results projection, signal
  selection and folds, the morning request's unfinished-article list, archive selection, the
  priority snapshot and annotations, and the export. No other article before the window start is
  admitted, including one fetched in the last 24 hours that the saved-results projection keeps
  for the desktop.
- **WA4** The exporter includes a selected carried article although its fetch date is before the
  window start: the read hints never skip its file, and the coverage counts treat it as part of the
  window population, so `window_count = doc_count + sum(unexported_by_priority)` still holds.
- **WA5** A carried article that a run publishes stays in `waiting`, marked with that archive's
  window end, and stays a morning member, so every replay of an unconfirmed span includes it again.
  It leaves `waiting` only when the portfolio confirms an archive that contains it (consumer
  evidence at or after that window end), when it is named as left out, or when the selection
  rules omit it after it was processed (for example a priority below the cutoff, an ordinary
  selection omission). `waiting` entries never retire by date the way `left_out` entries do.
- **WA6** The seven-day limit applies only while an article is still unprocessed: a carried
  article still failing on system causes seven days after its fetch date (or first wait) is named
  `failed:<stages>` and recorded as left out by the normal rules. An article that was processed
  and published before its seven days ended is never named for age; it stays replay-eligible until
  confirmed, however long that takes. A content failure in any later run names it as usual.
- **WA7** A record without `waiting` loads as empty. An older build that saves the record drops
  the field, as it already drops the confirmation-tracking fields.
- **WA8** Result line fields do not change. The run prints and logs "N articles wait for a later
  morning" with their URLs before the result line.

## Design

### Phase 1: full URLs

`sanitize_yaml_value` splits into a limited form for titles and the other values and an unlimited
form for the URL; both keep the single-line rule, quoting and escaping. Both writers use the
unlimited form for `url`. `FRONTMATTER_VALUE_MAX` stays for everything else. `browser_saved_url`
searches the marker in the first 2,048 bytes of the raw bytes (not a UTF-8 slice), then reads the
URL bytes after `(NNNN)` up to `-->` or ASCII whitespace from the whole file, and decodes only
that slice. No reader changes.

### Phase 2: plain batch outcome

Run progress gains `processing_failure: Option<String>`. For an active run admitted with AI,
`processing::fail` records the first failure, including an article-list load failure in any wave.
Core gains a public read-only
`AppState::run_failures()` returning a `RunFailures` value: all sources failed (the morning gate's
counts, `crates/harvester_core/src/update/morning.rs:97-105`: scanned > 0 and scanned == failed),
the grouped source-failure text, the processing failure, and the halt notice. Phase 3 adds the
stopped worker. `classify_cycle_outcome` takes run progress and that value;
`format_final_summary` prints one line per present fact. The settle and exit paths in `runner.rs`
stay as they are apart from passing the new value.

### Phase 3: stopped AI worker and failed processing start

- Engine: the handle shares a "stop requested" flag set by `drain_and_stop` and by dropping the
  last handle. Each accepted request holds a reservation guard: dropping it (including during a
  panic) releases the slot unless the usage was charged. A guard task awaits each request task's
  join handle; a task that ended without answering gets a `LlmCompletionError::WorkerFault` answer
  through `send_llm_completed`. All tracker locks use a poison-recovering lock; a poisoned tracker
  makes the worker answer new requests as worker faults and end its loop.
- I/O: a failed send answers that request with `SystemFailure` on the reducer channel. The
  forwarder, after `recv` reports the channel closed (which `mpsc` does only once every buffered
  reply is delivered) and after flushing a held completion, sends `Msg::LlmWorkerStopped { reason }`
  if no stop was requested. The "LLM not configured" branch answers like a failed send and sends
  `LlmWorkerStopped` itself, since no forwarder exists then.
- Core: `Msg::LlmWorkerStopped` is idempotent. It sets availability, halts with `WorkerStopped`,
  and feeds a `SystemFailure` completion for each request still pending through the normal
  completion handler, so owners, run progress and morning tracking update as for a real answer.
  Because the forwarder has already delivered every genuine reply, no genuine completion can
  arrive for a request settled this way. The dispatch paths check availability before emitting a
  request.
- Batch: the processing dispatch loop (`run_dispatch_loop_with_state_observer` and its drain)
  records when the last `LlmCompleted` or `LlmQuotaUsageUpdated` arrived and, while
  `article_model_requests_in_flight()` (`state/llm.rs:163-177`) is above zero, ends with a stall
  after 15 minutes without one. `NoProgressWatchdog` itself does not change. A single request's
  worst case is about 5 minutes (two 120 s attempts plus up to three rate-limit waits of at most
  20 s).
- Gate: `GateFacts` gains the processing failure and whether AI is available;
  `BatchArchiveReason` gains `AiUnavailable` (`ai_unavailable`).

Why availability and not only a halt: a halt is per run and every new run clears it, so a desktop
session with a dead worker would start, fail and halt again on every run, and each notice would
say "start another run". Availability is the existing session-level state, already disarms new
runs and already has desktop text. The active run still needs the halt so its pending work
settles. Restarting the worker was considered and left out: a worker dies only from a bug, a
restart could loop, and a key is read only once at start.

### Phase 4: system failures

A classification function next to `LlmCompletionError` returns `System` or `Content` and is
tested as a table over every variant and the listed HTTP statuses. `map_llm_event` uses it. The
provider kit splits `InvalidResponse` into an unreadable reply (envelope parse failure, missing
choices) and unusable message text; the new variant is additive, not retryable, and its detail is
scrubbed like `InvalidResponse`'s. The reducer adds a system-failure counter beside the rate-limit
counter, resets both in `begin_run_if_needed`, and adds the `SystemFailure` halt kind with its
notice. The morning state gains a `waiting` set next to `failures`: a `SystemFailure` completion
adds the article (unless it already has a content failure or is seven or more days old, which
makes it a normal failure), a later success removes it. The gate maps the halt to
`ai_unavailable`, and in this phase also blocks with `ai_unavailable` when the morning request
would otherwise have a waiting article (SF8), before any record write.

### Phase 5: waiting articles reach a later archive

The morning request skips waiting articles when it builds `left_out`, saves them as
`pending_waiting` in the intent, and `complete_publication` moves them to `waiting`. Window
resolution keeps `waiting` entries, removes those whose carrying archive is confirmed (consumer
evidence at or after the recorded window end), and gives the run a `carried` set. That set drives
one membership rule: `LoadArticlesForTriage` gains a list of URLs exempt from the date bound,
which the engine passes through `load_delta` and the matcher for both initial and refresh loads;
the saved-results projection treats carried entries as in window; archive selection, folds,
priority snapshot, annotations and the unfinished-article list use the same rule; the export
request carries the carried URLs with their fetch dates, and the exporter reads from the earliest
carried date where hints would skip, keeps only carried URLs from before the window, and counts
them in the coverage population. When a run publishes a carried article, its entry records that
archive's window end. Entries that reach the seven-day limit while unprocessed become omissions
with their failed stages.

## Settled by Claude (robustness calls; open to challenge, cheap to change)

- **No repair of existing article files (UL6).** Verified 2026-12-20: no stored URL is long enough
  to have been cut, and every imported file has its full URL.
- **No URL length cap anywhere (UL3).** A cap in the writer would come after the download, when
  the source already counts the URL as seen; intake already refuses invalid URLs visibly. The
  other frontmatter values keep the 500 limit (UL2).
- **No corpus schema bump (UL7).** Readers accept any length; the format only gains a sentence.
  The Codex review agreed.
- **The plain batch fails when every polled source failed and nothing else succeeded (PE1 a,
  PE2).** This deliberately differs from the morning gate's `total_failure`, which fails whenever
  every scanned source failed, even if queued downloads succeeded: a morning run must not publish
  from a run whose intake failed, while a plain batch that still saved something did useful work.
  A partial poll failure alone does not change the exit code. README's "Failed source polls do
  not count toward the exit code" changes with it.
- **Run-level facts count as failures in the plain batch; AI that was unavailable before the run
  started does not (PE1, PE3).** A keyless plain batch stays a download-only run.
- **A stopped worker is a session state, plus a halt for the active run (WS4).** Reasons under
  Phase 3's design. No automatic restart.
- **One announcer, after the drain (WS1).** Only the forwarder can know that every genuine reply
  has been delivered, so it alone announces a stopped worker; this keeps every paid result.
- **Every accepted request gets exactly one answer (WS2), and a 15-minute model-only backstop in
  the batch's processing loop (WS5).** Detection is the main fix; the backstop covers a fault
  nobody foresaw, without touching downloads, import or publication.
- **The system/content list (SF1).** Timeouts count as system failures, so an article that always
  times out waits rather than being left out; the seven-day limit ends that. A 400 that every
  request gets (for example after a model change) stays a content failure and still leaves
  articles out; telling it apart from a per-article 400 would need the provider's error codes and
  is out of scope. An unreadable reply body is a system failure (a proxy or provider fault, not
  the article); unusable message text is a content failure. HTTP 501 is a system failure, so the
  existing 501 contract test changes.
- **The streak counts only `Success` as "a success in between" (SF3)**, Lars's wording, mirroring
  the rate-limit counter. Content failures neither count nor reset it. Both counters reset at run
  creation; the rate-limit counter's reset moves there too, a robustness fix for runs that never
  reach triage start.
- **An interim hold-back in Phase 4 (SF8)** so Phase 4 never leaves an outage-failed article out
  and never lets the window pass it. It delays a morning by one stray error, so Phase 4 and
  Phase 5 should reach the morning branch together (see Phases).
- **A failed processing start is a per-run fact on run progress (PE7)**, not a startup-readiness
  input, so a later run in the same desktop session starts clean.

## Decisions from Lars

1. **What the morning result says when the AI could not run (Phases 3 and 4).** **Settled
   2026-12-20: Lars said "you decide"; Claude chose (a), recorded as Lars's decision delegated to
   Claude.** One new reason, `ai_unavailable`, for a stopped worker and for repeated connection or
   system failures (and, until Phase 5, for a morning with a waiting article), checked right after
   `ai_access_refused` and before `quota_halted`. A failed processing start reuses
   `saved_results_unavailable`. The alternatives were (b) three new reasons and (c) reusing
   `quota_halted`.
2. **An article whose AI request failed on the connection or the system, in a morning that
   otherwise went fine (Phases 4 and 5).** **Settled 2026-12-20: Lars said "you decide"; Claude
   chose (a) with a seven-day limit, recorded as Lars's decision delegated to Claude.** The article
   is carried into a later morning archive once processed, even though it is older than that
   archive's window start. An article still waiting (still failing on connection or system
   causes) seven days after it was fetched is treated as an ordinary failed article, left out and
   named in the brief with its link. Why: real outages are over within hours or a day or two;
   something still failing after a week is probably caused by the article itself, so it is named
   instead of waiting invisibly. This narrows the earlier decision A ("outage failures wait for
   the next run") to "wait up to a week"; Lars accepted that by delegating the choice after it was
   spelled out to him. A carried article that was published stays in every replay of an
   unconfirmed archive until the portfolio confirms one that contains it.
3. **Decision Log entries**, drafts below. Each text is approved when its phase starts, as in
   Plan.FalseSuccess, and written only with its phase. Phase 2 needs none.

### Entry for Phase 1

> **2026-12-2x - A stored article keeps its full URL**
> Decision: An article file shall carry the full URL of its article, however long; titles keep their length limit. Never shorten a URL when storing an article.
> Context: Two long URLs that differed only after 500 characters were stored as the same URL, and the archive kept only one of the two articles; an imported page's URL could also be cut at its first hyphen.
> Consequences: The corpus format version stays 1, because readers already accept any length.

### Entry for Phase 3

> **2026-12-22 - A run whose AI cannot run fails as a whole**
> Decision: A run whose AI worker has stopped, or whose processing could not start, shall stop sending model requests and count as failed as a whole; a morning run in that state shall publish nothing and record no article as left out, and no run shall wait forever for an answer from a stopped worker. Never let a stopped AI worker or a failed processing start mark an article as left out, and never discard an answer the worker already sent.
> Context: A stopped worker left requests unanswered and the run waited forever; a processing start that failed listed every article as unfinished and left them out for good.
> Consequences: Applies 2026-12-18 "A refused AI key fails the run as a whole" to these causes; that entry is not edited.

### Entry for Phase 4

> **2026-12-22 - Connection or system failures never leave an article out for its first week**
> Decision: An article whose AI request failed because of the connection or the system, not its own content, shall not be left out until seven days after it was fetched; it waits for a later run. After three such failures in a row with no success in between, a run shall stop sending AI requests and count as failed as a whole; a morning run in that state shall publish nothing and record no article as left out. An article still failing this way seven days after it was fetched, or failing because of its own content, is left out and named like any failed article. Never leave an article out because of a connection or system failure in its first seven days.
> Context: During an outage every article failed one by one and stayed out of the morning feed for good. Lars decided on 2026-12-20 that such failures wait for the next run, and delegated the limit, which became a week: real outages pass within a day or two, and an article still failing after a week is probably at fault itself.
> Consequences: Refines 2026-11-27 "Failed articles never hold back the morning archive" and 2026-12-18 "A refused AI key fails the run as a whole"; neither is edited.

### Entry for Phase 5

Shortened at Lars's request (2026-12-22: "Decision log is fine, but too verbose. Shorten it, and then start phase 5."). After the Phase 5 review the clause "or passed over by the normal selection like any other article" was added for option A below; Lars answered that question, shown with this exact text, "You decide" (2026-12-22), so option A and this text stand.

**Phase 5 review decision (2026-12-22, delegated by Lars: "You decide"): option A.** A processed carried article that the normal selection passes over (below the cutoff, excluded by hand, blocked domain) is treated like any other low-priority article: counted in that archive's coverage numbers, never listed in `left_out`, and its wait ends when that publication completes. No `not_selected` token. A carried article whose saved result is gone is named `article_unavailable`.

> **2026-12-22 - A waiting article goes into a later morning archive**
> Decision: An article waiting after a connection or system failure goes into a later morning archive once processed, even if it was fetched before that archive's start. Never drop it before it is in an archive the portfolio confirmed, named as left out, or passed over by the normal selection like any other article; never put an article in two confirmed archives.
> Context: The morning start moves on once an archive is confirmed, so a waiting article would otherwise never reach a brief.
> Consequences: Refines 2026-11-27 "Archive windows are half-open" and 2026-12-19 "A selected article the archive cannot include is left out and named"; neither is edited.

## Phases

The phases run in order. Phases 1 and 2 can start now; Phases 3-5 have their decisions. Phase 4
builds on Phase 3 and Phase 5 on Phase 4. Each phase builds, commits and verifies on its own.
Release note for the Orchestrator: Phase 4 alone is safe (SF8 holds a morning back instead of
leaving an article out) but can delay a brief by a day for one stray error, so the morning branch
should advance past Phase 4 only together with Phase 5 unless Lars says otherwise.

All commands run from `C:\Users\larsp\src\web_page_filet_mignon`. Every phase finishes with
`cargo build`, the named tests, `cargo clippy --all-targets -- -D warnings`, `cargo fmt` (then
`cargo fmt --check`) and `git diff --check`; while a plain batch holds the executable, build with
`cargo build --workspace --exclude harvester_batch`. Before its commit: `cargo test --workspace`
on the final tree, skipping the seven timing tests (the six in
`crates/harvester_ui_bridge/tests/host_drain_cost.rs` and
`driver_flushes_the_trailing_snapshot_without_another_message`), then those seven via
`cargo test -p harvester_ui_bridge` once the machine has been quiet for a minute, as
Plan.FalseSuccess did. If a phase touches `crates/harvester_ui`, also `cargo clippy -p
harvester_ui --all-targets -- -D warnings`. No phase changes the frontend, so no `npm` checks.
Record the workspace test count before each phase and audit any removed test. Byte-exact
result-line fixtures stay in `crates/harvester_batch/src/archive_result/tests.rs` with fixed
values; end-to-end contract tests check status, reason, `left_out` and files, not costs or times.

### Phase 1: a stored article keeps its full URL (UL1-UL7)

Tests (each must fail before the fix unless marked):

- `long_url_is_written_in_full` (engine, `frontmatter_security.rs`): a 526-character URL through
  both writers comes back unchanged from `parse_frontmatter`.
- `long_url_keeps_single_line_quoting` (engine): a long URL with `"`, `\` and a newline after
  character 500 is one quoted, escaped line and round-trips with the newline as a space.
- `long_title_truncates_at_char_boundary` and `url_with_newlines_gets_sanitized` pass before; they
  pin UL2 and the single-line rule.
- `two_long_urls_export_as_two_documents` (engine export): two downloaded articles whose URLs
  differ only after character 500 give `doc_count` 2.
- `two_long_imported_urls_export_as_two_documents` (engine import): the same through the import
  writer, from two saved pages with canonical links.
- `saved_from_comment_url_keeps_hyphens` (engine import): a page with only the browser comment,
  URL `https://example.com/a-long-article-title`, imports with that URL.
- `saved_from_comment_url_past_the_scan_prefix_is_whole` (engine import): the comment starts
  inside the first 2,048 bytes and its hyphenated URL ends after them.
- `saved_from_comment_found_when_prefix_ends_mid_character` (engine import): multi-byte text puts
  byte 2,048 inside a character; the URL is still found.
- `two_comment_only_imports_with_long_urls_export_as_two_documents` (engine import).
- `scanner_finds_a_long_url_article_by_its_job_url` (engine briefing loader).

Planted faults: (1) cut the URL again in the download writer only; the download tests must fail
and the import tests pass. (2) The same in the import writer only. (3) Restore the hyphen stop in
the comment reader; the hyphen test must fail.

Docs: `docs/CorpusFormat.md` (`url` is the full URL), EngineeringDiary (bug fix), DecisionLog
entry for Phase 1 once approved. `docs/SourceReview.md` stays (findings 10 and 12 remain).

External testing: none needed.

**2026-12-20 implementation note.** Both writers now preserve full URLs. Browser imports
limit only the marker search to 2,048 bytes. All nine new regressions failed before the
fix and passed after it. Each of the three planted faults failed its intended tests and
was reverted. Existing files and schema version 1 remain unchanged.

**2026-12-20 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve, four nits, nothing blocking. The reviewer ran the nine new tests against
the old code (all failed) and repeated the planted faults plus one of its own (a 2,048-byte limit on
the comment URL). The primary made the test nit: the shared long-URL check now also finds each
article by its job URL, so UL4 is covered on both import paths, not only downloads. Two nits went
to "Unknowns" (the 64 KiB fetch-time reader; control characters the writer does not clean). On the
final tree: `cargo test --workspace` without the seven timing tests, 21:33-21:37, 1,830 passed, 0
failed, 1 ignored; both clippy checks and `git diff --check` clean; `cargo fmt` then applied to the
edited test, which passed again with the engine clippy check. Timing tests, run once when the
machine had been quiet for a minute (21:39:19, CPU 2 %): `cargo test -p harvester_ui_bridge`
21:39-21:40, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
No desktop format change, so no IPC probe. **Phase 1 is fully green.**

### Phase 2: a plain batch that did nothing because everything failed exits 1 and says why (PE1-PE7)

First, two characterization tests that show today's behaviour and become regression tests:
every source failing exits 0; and whether a plain batch can produce a download outside the poll
tracker (if it can, PE6 applies; if not, a test pins that every plain download is tracked).

Tests:

- `all_sources_failed_and_nothing_else_exits_1_and_says_why` (batch runner): two sources fail,
  nothing queued; exit 1; the summary names "2 of 2 sources failed" with the grouped errors.
- `all_sources_failed_but_a_queued_download_succeeded_exits_0_and_says_why` (batch): exit 0
  passes before; the source line in the summary fails before.
- `one_of_two_sources_failed_idle_run_exits_0` (batch). Passes before; pins PE2.
- `run_without_sources_exits_0` (batch). Passes before.
- `processing_configuration_failure_exits_1_and_says_why` (batch).
- `later_article_list_failure_exits_1_and_says_why` (batch).
- `halt_without_new_success_names_the_halt` (batch): exit 1 may pass before; the printed notice
  fails before.
- `keyless_run_is_classified_by_downloads` (batch). Passes before; pins PE3.
- `processing_failure_belongs_to_one_run` (core): set by both causes, cleared by the next run.
- `run_failures_view_reports_each_fact` (core): the public view against reducer state.
- Existing `classify_cycle_outcome` tests are rewritten to the new input; none is removed. The
  morning contract suite and the import tests pass unchanged (PE5).

Planted faults: (1) ignore the all-sources fact; the first test must fail on its exit code.
(2) Count any source failure; the one-of-two test must fail. (3) Drop the processing failure; both
processing tests must fail. (4) Drop the summary lines; the text assertions must fail.

Docs: README (plain batch exit rules, replacing "Failed source polls do not count toward the exit
code"), Architecture (plain batch outcome), EngineeringDiary. No DecisionLog entry.

External testing: none needed.

**2026-12-21 implementation note.** Two failed polls and no work reproduced exit 0.
The plain batch now exits 1 in that case and explains source, processing and
dispatch failures. Both fresh and carried-over URLs reached the poll tracker,
so PE6 needed no extra counting. All four planted faults failed their intended
tests and were reverted. Review reproduced a keyless article refresh reporting
a processing failure and turning an idle exit 0 into exit 1. Only runs admitted
with AI now record processing failures. Tests also cover an idle AI run, a
refresh after startup, repeated rate limits and the safe key-refusal notice.

**2026-12-21 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve after fixes, two should-fix (the keyless processing line above; no test
pinned an AI-configured idle run exiting 0) and four nits, all applied by Codex. The reviewer
confirmed the morning gate's poll counts moved unchanged, the 66 morning contract tests and the
import tests pass unchanged, and the earlier keyless drain-test fixture hid no regression (its old
fixture lacked contexts, so its configuration reload really failed). On the final tree, run by the
primary: `cargo test --workspace` without the seven timing tests, 09:41-09:43, 1,844 passed, 0
failed, 1 ignored; clippy, `cargo fmt --check` and `git diff --check` clean. Timing tests, run once
when the machine had been quiet for a minute (09:47:03, CPU 4 %): `cargo test -p
harvester_ui_bridge` 09:47-09:48, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
No desktop format change, so no IPC probe. **Phase 2 is fully green.**

### Phase 3: a run whose AI cannot run fails as a whole and never hangs (WS1-WS9)

First, confirm scout 3 with two morning tests that show today's loss (they become regression
tests): a `ProcessingConfigurationFailed` at run start, and a later wave whose article load fails,
each put in-window articles into `left_out` and the record.

Tests:

- `failed_send_answers_only_that_request` (I/O): a request after the worker is gone gets one
  `SystemFailure`; no `LlmWorkerStopped` comes from that path.
- `worker_death_is_announced_after_queued_replies` (I/O): a successful completion and its usage
  update are queued when the worker ends; the reducer channel receives the usage, then the
  completion, then `LlmWorkerStopped`, within a test timeout.
- `queued_success_is_kept_when_the_worker_dies` (core, from that message order): the article's
  result is stored and usage counted; only the other pending request is settled as a system
  failure.
- `orderly_stop_is_not_announced` (I/O). May pass before; pins WS1.
- `panicking_request_is_answered_as_a_worker_fault` (engine worker, mock provider that panics):
  one answer within a test timeout; other requests complete.
- `panic_before_charge_releases_the_reservation` and `panic_after_charge_keeps_the_usage` (engine
  worker): call totals afterwards.
- `poisoned_tracker_still_answers_and_stops_the_worker` (engine worker, test hook that panics while
  holding the tracker lock): the request is answered, later requests are answered as worker
  faults, the worker ends, and the stop is announced.
- `worker_stopped_settles_pending_requests_and_halts` (core): pending triage and summary requests
  fail, the run settles, no `RequestLlmCompletion` is emitted afterwards; a second announcement
  changes nothing.
- `worker_stopped_survives_metadata_reload_and_new_runs` (core).
- `no_request_while_ai_is_unavailable_after_triage_start_clears_halts` (core).
- `worker_stopped_notice_says_restart` (core view, `ai_unavailable_message` and completion notice).
- `silent_model_requests_stall_after_15_minutes` (batch dispatch loop, injected clock) and
  `quiet_downloads_can_outlast_the_old_iteration_cap` (unchanged, passes before).
- Gate (core): processing failure gives `saved_results_unavailable`; worker stopped gives
  `ai_unavailable`; precedence of `ai_unavailable` against `runtime_state_unreadable`,
  `saved_results_unavailable`, `source_registry_unreadable`, `ai_access_refused` and
  `quota_halted`; no effects.
- `result_line_matches_ai_unavailable_fixture` (batch formatter, fixed values): byte-exact
  `tests/fixtures/result_line/ai_unavailable.txt`.
- Batch contract, same carried-over article: worker dies mid-run gives exit 20,
  `cycle_failed`/`ai_unavailable`, empty `left_out`, target, sidecar, record and checkpoint
  unchanged, and the run ends within the test timeout; the next healthy run exports the article.
- Batch contract: a failed processing start gives `saved_results_unavailable` and records nothing.
- `worker_stopped_plain_run_exits_1_and_says_why` (batch).

Planted faults: (1) make the forwarder ignore a closed channel; the in-flight contract test must
fail by timeout, not hang. (2) Announce the stop from the failed-send path before the drain; the
queued-success test must fail. (3) Let metadata reconciliation reset `ModelWorkerStopped`; the
survival test must fail. (4) Drop the gate check; the contract test must fail on its exit code.
(5) Remove the task guard; the panic test must fail by timeout. (6) Skip the reservation release;
the before-charge test must fail.

Docs: `ArchiveExportFormat.md` (reason, gate order, fixtures list), Architecture (worker liveness,
gate, model backstop), README (morning failures), EngineeringDiary, DecisionLog entry for Phase 3.

Timing tests: the completion reduce changes, so the quiet-window run is required.

External testing: none practical; a stopped worker cannot be caused from outside without code.

**2026-12-22 implementation note.** Both scout 3 tests reproduced a saved
omission. The gate now blocks both failures and worker loss. Worker replies
drain before synthetic failures. A terminal fault or failed send can settle
the last article before the stop announcement, so its typed reason blocks
refill and publication without settling any other request. The run retains
its own restart notice after settlement. The two morning contracts verify unchanged files and a
successful retry. The seven timing tests remain for the quiet window.

**2026-12-22 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve after fixes. It judged the terminal fault reason necessary (without it the
morning gate could publish with an article left out before the stop is announced) and freezing the
settled run's notice sound; found no lock held across a send, no deadlock and no discarded reply.
Should-fix, applied by the primary: a processing failure from a later wave's article-list read now
stops model dispatch for the rest of the run, desktop included (queued work fails with the reason,
replies in flight are stored); this follows the approved entry and is now pinned by
`processing_failure_mid_run_stops_dispatch_but_keeps_in_flight_replies` (a planted fault that skips
the check fails it) and stated in Architecture; the `triage.rs` comment is corrected. Nits applied: a
repeated `WorkerStopped` halt is no longer logged again; README says `cycle_failed` with reason
`cycle_stalled`. On the final tree: `cargo test --workspace` without the seven timing tests,
1,867 passed, 0 failed, 1 ignored; both clippy checks (incl. `-p harvester_ui`), `cargo fmt --check`
and `git diff --check` clean. Timing tests, run once when the machine had been quiet for a minute
(09:10:51, CPU 5 %): `cargo test -p harvester_ui_bridge` 09:10-09:11, all six `host_drain_cost` tests
and `driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no
rerun. Desktop IPC schema stays 22, so no IPC probe. **Phase 3 is fully green.**

### Phase 4: connection or system failures wait, and three in a row fail the run (SF1-SF9)

Tests:

- `failure_cause_table` (engine): every `LlmCompletionError` variant and HTTP 400, 403, 404, 408,
  413, 422, 429, 500, 501, 503, 599 map as SF1 says.
- `unreadable_reply_body_is_distinct_from_unusable_text` (provider kit).
- `both_reply_errors_scrub_the_key` (provider kit): a synthetic key marker in the body or detail
  never appears in either error's text.
- `system_failures_reach_the_reducer_as_system_failures` (I/O `map_llm_event`): 503, `Network`,
  `Timeout`, `PersistenceFailed`.
- `three_system_failures_in_a_row_halt` and `success_resets_the_streak` (core);
  `validation_failure_neither_counts_nor_resets` (core).
- `streak_starts_at_zero_in_a_run_with_an_empty_article_set` (core): run 1 ends with two system
  failures; run 2 starts with no articles, admits work through a later load, and is not halted by
  its first system failure. The same for the rate-limit counter.
- `system_failure_halt_precedence` (core): against access refusal, worker stopped, run quota,
  rate limit.
- `system_failure_notice_says_start_another_run_later` (core); the next run clears the halt.
- `system_failed_article_waits` and `week_old_system_failed_article_is_named` (core morning).
- Batch contract: a mock provider answering 503 to every request gives exit 20,
  `cycle_failed`/`ai_unavailable`, empty `left_out`, nothing recorded; the next run with a healthy
  mock exports the articles.
- Batch contract, the existing `isolated_http_501_leaves_out_only_the_failed_article` rewritten as
  `isolated_http_501_holds_the_morning_back`: exit 20, `ai_unavailable`, nothing recorded; the next
  run exports both articles. Phase 5 rewrites it again.
- Batch contract: `isolated_http_400_leaves_out_only_the_failed_article` and
  `isolated_validation_failure_is_left_out_and_named` pass unchanged (content failures).
- `system_failure_halt_plain_run_names_the_halt` (batch).

Planted faults: (1) classify 503 as content; the streak contract test must fail. (2) Reset the
streak on a validation failure; the core test must fail. (3) Reset the counter only at triage
start; the empty-article-set test must fail. (4) Map the halt to `quota_halted`; the contract test
must fail. (5) Note a system failure as `failed:triage`; the 501 contract test must fail.

Docs: `ArchiveExportFormat.md` (what `ai_unavailable` covers, including the interim hold-back),
Architecture (failure classes, streak, precedence, waiting articles), README,
`crates/openai_provider_kit/README.md` if it lists the error variants, EngineeringDiary,
DecisionLog entry for Phase 4.

Timing tests: on the measured path; quiet-window run required.

External testing recommended: after the Orchestrator advances the morning branch (together with
Phase 5, see the release note), Lars can read the next mornings' result lines; a real outage
cannot be produced by agents.

**2026-12-22 implementation note.** The third article-owned system failure
without a success stops new dispatch. Terminal worker failures still stop it
immediately. The halt notice uses a short cause label such as `HTTP 503` and
excludes provider bodies. Success clears only the recovered waiting stage.
The export request supplies the seven-day cutoff. Until Phase 5
can carry waiting articles forward, even one waiting article blocks publication
and omission recording. Both outage contracts verify a healthy retry. All five
planned faults and a review fault bypassing unreadable-reply key scrubbing
in `complete()` were caught and reverted. The seven timing tests remain for
the quiet window. **Advance the morning branch past Phase 4 only together
with Phase 5 unless Lars says otherwise.**

**2026-12-22 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve after fixes. It traced the first-week rule on every path (isolated and
multi-stage failures, mixed with content failures in either order, streak, interrupt, quota halt,
stopped worker, processing failure, missing or invalid fetch dates) and agreed with Codex's streak
and cutoff choices. Should-fix, applied by Codex: the halt notice carried the raw provider body (now
a short cause label); key scrubbing of the new reply error is now tested through `complete()`; the
provider kit is 0.6.0 with a changelog entry. Nits applied: success clears only the recovered stage;
a fixed archive clock fails fast on a repeated export bound; the scoring system-failure log line is
back. Three edge cases went to "Unknowns". On the final tree, run by the primary: `cargo test
--workspace` without the seven timing tests, 1,886 passed, 0 failed, 1 ignored; both clippy checks
(incl. `-p harvester_ui`), `cargo fmt --check` and `git diff --check` clean. Timing tests, run once
when the machine had been quiet for a minute (10:27:36, CPU 2 %): `cargo test -p harvester_ui_bridge`
10:27-10:28, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
Desktop IPC schema stays 22, so no IPC probe. **Phase 4 is fully green.**

### Phase 5: a waiting article goes into a later morning archive (WA1-WA8)

Tests:

- `waiting_article_is_not_left_out_and_is_saved_with_the_intent` (core morning request).
- `content_failure_after_a_system_failure_is_left_out` (core).
- `waiting_articles_survive_every_completion_path` (core and batch contract: normal reply,
  lost-reply recovery, failed completion save then startup reconciliation; a mismatched intent
  drops them).
- `nothing_new_run_records_waiting_articles` (core).
- `carried_membership_spans_every_layer` (core and engine): a carried article fetched more than
  24 hours before the window start is loaded (initial load and a later refresh), projected,
  selected, folded with an in-window member and exported; an unrelated article of the same age
  stays out everywhere.
- `export_includes_a_carried_article_before_the_window` (engine): document present, coverage
  invariant holds, read hints do not skip its file.
- Batch contract, two runs: run 1 has article A fail once with 503 and B succeed; exported B, A
  not in `left_out`; the consumer confirms; run 2 exports A although fetched before its window,
  and after its confirmation A leaves `waiting`.
- Batch contract, three runs without confirmation: run 2 publishes carried A and the consumer does
  not confirm; run 3 replays the span and its superseding archive includes A again.
- `processed_carried_article_is_never_named_for_age` (core): A published on day 6, still
  unconfirmed on day 9; run 4 includes it again and does not name it.
- `unprocessed_article_is_named_after_seven_days` (core): A still failing with system failures on
  day 7 is named `failed:triage` and recorded.
- `undated_waiting_article_counts_from_its_first_wait` (core).
- The 501 contract test rewritten as `isolated_http_501_waits_for_a_later_morning`: exported B, A
  absent from `left_out` and from the record's `left_out`, present in `waiting`.
- `record_without_waiting_loads` (core). Passes before.
- `waiting_articles_are_printed_before_the_result_line` (batch).

Planted faults: (1) record a waiting article as left out; the two-run contract test must fail.
(2) Remove a carried article from `waiting` on publication; the three-run test must fail.
(3) Drop carried documents outside the window in the exporter; the engine test must fail.
(4) Apply the date bound to carried URLs on a refresh load; the membership test must fail.
(5) Remove the seven-day limit; the day-7 test must fail.

Docs: `ArchiveExportFormat.md` (carried articles, coverage population, waiting articles not in
`left_out`, removal of the interim hold-back), Architecture (morning window, carried membership,
replay), README, EngineeringDiary, DecisionLog entry for Phase 5.

External testing recommended: Lars or the AI_portfolio side confirms that AI_portfolio accepts an
archive document older than `window_since_utc` before the morning branch takes this phase.

**2026-12-22 implementation note.** A passing morning now saves waits with
the intent or empty result. The first publication end survives replays so a
late confirmation can retire the carry. Confirmed undated carries need a
URL exclusion. Under option A, ordinary selection omissions count toward
coverage and never enter `left_out`. The intent stages these URLs in
`pending_passed_over`. Completion or a `nothing_new` save ends their waits.
A mismatched intent preserves the waits. A missing saved article is named
`article_unavailable`. All five original planted faults and the review fault
that kept a passed-over article waiting were caught and reverted.
The result fields and IPC schema 22 are unchanged.
Consumer acceptance of older documents remains an external check.

**Do not downgrade.** When a pre-Phase-5 build saves the record it drops
`waiting`, `pending_waiting`, `pending_passed_over` and `confirmed_undated`.
Waiting articles fetched before the window start are lost without being
named. The morning branch must never move back below Phase 5. A pre-Phase-5
desktop build must never run on the same output folder while anything waits.

**2026-12-22 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve after fixes. It traced every path and found no way to lose a waiting article
silently or put one in two confirmed archives. Should-fix: a processed carry that was excluded by hand
or whose saved result was gone stayed in `waiting` forever. The review also questioned Codex's
`not_selected` deviation from WA5; Lars delegated the choice ("You decide") and option A (the plan's
version, see "Entry for Phase 5") was applied by Codex together with the fix and the nits (retirement
log lines, original URLs and plural in the waiting notice, the older-build warning). On the final tree,
run by the primary: `cargo test --workspace` without the seven timing tests, 1,911 passed, 0 failed,
1 ignored; both clippy checks (incl. `-p harvester_ui`), `cargo fmt --check` and `git diff --check`
clean. Timing tests, run once when the machine had been quiet for a minute (12:53:34, CPU 4 %):
`cargo test -p harvester_ui_bridge` 12:53-12:54, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
Desktop IPC schema stays 22. **Phase 5 is fully green.** Still unverified externally: that AI_portfolio
accepts an archive document older than `window_since_utc`; confirm before the morning branch takes
Phases 4 and 5. Never move the morning branch back below Phase 5.

## Resource needs

- Each phase: a build slot with `-j 2`, and one full workspace test run before its commit without
  the seven timing tests, plus those seven in a quiet window. Phases 3 and 4 change the completion
  reduce that the timing tests measure.
- No phase changes the desktop snapshot format (schema 22): the new texts travel in the existing
  `ai_unavailable_message` and completion notice strings. No desktop connection check (IPC probe)
  is needed unless an implementation adds a snapshot field; then schema 23 and the probe.
- No phase needs network, API keys, the launchers, a live model or the GPU. Model failures use
  mock providers; worker death, task panics and a poisoned tracker use test-only providers and
  hooks.
- Codex works offline without git writes; pre-warm the cargo cache. Tests that could hang use
  timeouts so a regression fails instead.

## Unknowns (stated, not resolved here)

- The practically unreachable "Request serialization failed" path in `openai.rs` remains `InvalidResponse` and counts as content even though the fault is ours.
- A key with an invalid header character maps to `Network`. Three failures safely hold the morning back but report `ai_unavailable` instead of `ai_access_refused`.
- SF1 treats `TemplateRenderFailed` and `PersistenceFailed` as system failures. Either could affect just one article and hold mornings back for up to seven days under SF8, another reason to release Phases 4 and 5 together.
- On desktop, an interactive triage halt after settlement would appear in the settled run's failure view. Phase 3 should account for this when adding its session-level worker fact.
- How AI_portfolio shows an unfamiliar reason (`ai_unavailable`) and whether it checks that
  documents fall inside the archive window (Phase 5). AI_portfolio is outside this repository and
  was not read.
- How often system failures happen in real runs, and how many survive the worker's one retry. The
  morning logs (`[llm-worker] ... provider error=`) could tell; not scanned for this plan.
- A provider error that every request gets but that is classed as content (a systemic 400) still
  leaves every article out.
- In Phase 4 alone, an undated article that keeps failing on system causes never reaches seven
  days, so it would hold back every morning until Phase 5 adds the first-wait date. One more
  reason to release Phases 4 and 5 together.
- `OpenAiProvider::new` panics if the HTTP client cannot be built (`openai.rs:40-44`); that ends
  the process at startup without a result line. Existing behaviour, not changed.
- `LlmResultKind` derives `Serialize`; if any saved file or recording contains it, the new variant
  only adds a value. Not checked beyond the code paths above.
- A desktop run whose processing could not start still shows the triage failure but no completion
  notice line for it; changing that needs a snapshot field (out of scope).
- Found by the Phase 1 review: the fetch-time recovery reader (`briefing/corpus_index.rs:200`) reads
  at most 64 KiB of a file's header, so for a URL longer than that it cannot recover the fetch
  time. "Every reader already accepts any length" holds for every other reader; web servers reject
  URLs anywhere near that long, so this is accepted as is.
- Found by the Phase 1 review, existing behaviour: the frontmatter writer turns only CR and LF into
  spaces; other line-break and control characters (U+0085, U+2028/2029, C0 controls) pass through
  unescaped, while the exporter's own clean-up removes more. Rust readers are unaffected; a strict
  outside YAML parser could disagree. A small follow-up: give the writer the exporter's set.

## Out of scope

- Findings 10 and 12 (policy questions) and the UI review.
- Restarting a stopped AI worker inside a session.
- Telling a systemic 400 from a per-article 400.
- A desktop completion-notice line for a failed processing start.
- A model-request backstop for the desktop; detection (WS1, WS2) covers it there.
- Repairing article files whose URL was cut (none exist).

## Coupled documents

`README.md`, `docs/Architecture.md`, `docs/ArchiveExportFormat.md` (with the result-line fixtures
under `crates/harvester_batch/tests/fixtures/result_line/`), `docs/CorpusFormat.md`,
`docs/EngineeringDiary.md`, `docs/DecisionLog.md`, `crates/openai_provider_kit/README.md` (Phase 4,
if it lists error variants). `docs/SourceReview.md` stays until findings 10 and 12 are handled.

## Revision log

- **Revision 1 (2026-12-20):** first draft, from the design brief, the blindspot scout's report
  (each lead re-read at `1aa8c36`) and Lars's decision "A, outage failures wait for the next run".
  Added beyond the brief: a panicking request task as a second way to hang a run; the morning
  window passing a waiting article (decision 2); the split of `InvalidResponse`.
- **Revision 2 (2026-12-20):** applies the Codex review (eight issues, four recommendations) and
  Lars's answers (decisions 1 and 2 delegated to Claude; decision 3 approved per phase).
  1. Phase 1 also fixes the import comment fallback (hyphen stop, 2,048-byte prefix, multi-byte
     cut) with three regressions (UL5).
  2. Only the forwarder announces a stopped worker, after delivering every queued reply; a failed
     send answers only its own request; the reducer settles only what is still pending; a test
     keeps a queued success (WS1, WS4).
  3. The panic guard releases uncharged reservations, keeps charged usage and answers through a
     poison-recovering lock; a poisoned tracker stops the worker (WS2).
  4. The 15-minute backstop is limited to outstanding model requests in the processing loop;
     downloads, import and publication keep their watchdog (WS5).
  5. Both streak counters reset at run creation; a test covers a run with an empty article set
     (SF3).
  6. Phase 4 no longer records an isolated outage as `failed:triage`: it holds the morning back
     until Phase 5 (SF7, SF8), the 501 contract test is rewritten, the 400 test kept, and a release
     note keeps Phase 4 from reaching the morning branch alone. Per decision 2 the three-morning
     expiry became a seven-day limit on fetch age, stated in the Phase 4 entry as narrowing A.
  7. Phase 5 defines one morning-only membership rule across loading, refreshes, saved results,
     selection, folds, omissions and export, tested with an article older than 24 hours beside an
     unrelated old one (WA3).
  8. A published carried article stays replay-eligible until confirmed; the seven-day limit applies
     only while unprocessed; the Phase 5 entry refines 2026-12-19 (WA5, WA6).
  Recommendations: a public read-only run-failure view in core (PE1); key scrubbing for both
  reply errors; formatter fixtures kept apart from end-to-end tests, gate precedence extended to
  source-registry and readiness checks; timing tests run separately from the workspace run.
