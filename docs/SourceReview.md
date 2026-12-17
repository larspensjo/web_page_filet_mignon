# Harvester source review

12 December 2026 · `main` at `3b6f79b658dae1d4877483569b8868a717fc1c19` · Non-UI code

**Fix startup recovery first.** A temporary Windows file lock was enough to erase a valid list of completed and pending jobs in a test folder. The next priorities are preserving unconfirmed archives, keeping articles eligible after a provider rejects authentication, and retaining downloads when a batch stops.

I reproduced nine problems and three additional risks in controlled examples. The examples establish what the code can do. They provide no evidence that any particular production run lost data. This review changes no application behavior.

| Priority | Findings | Consequence |
|---|---|---|
| High | 1–4 | Saved history, archive bytes, or articles can be lost from the normal workflow. |
| Medium | 5–9 | A run can miss work, report success inaccurately, or understate usage. |
| Policy review | 10–12 | Existing rules have surprising consequences. Changing them needs corresponding test or contract updates. |

## High priority

### 1. A temporary read error can erase saved jobs on startup

**Reproduced on Windows.** I saved one completed job and one pending URL, opened the state file with sharing disabled during startup, then released it before processing the emitted save. The real persistence worker wrote zero completed jobs and zero pending URLs. No recovery backup was created. Article Markdown files remain on disk, but the history and retry queue disappear.

[Runtime loading](../crates/harvester_io/src/persistence.rs#L432) logs a migration error and continues. [Job loading](../crates/harvester_io/src/persistence.rs#L479) and [pending intake](../crates/harvester_io/src/persistence.rs#L543) return empty lists on read errors. Default settings then make startup report fetch-time recovery as complete. [Host startup](../crates/harvester_io/src/host_bootstrap.rs#L414) schedules a save. Once the file is readable, the [writer](../crates/harvester_io/src/persistence.rs#L712) preserves settings but replaces the job lists.

**Fix and regression test.** Distinguish a missing file, a verified recovery from malformed bytes, and an I/O failure. Load jobs, settings and pending intake together. If the read fails, retry or stop startup before any writer can publish, including the batch final save. Repeat the lock test and assert that the original bytes survive and both jobs return on restart.

### 2. A desktop checkpoint can authorize replacement of an unconfirmed morning archive

**Reproduced with the batch fixture.** An existing schema 2 archive ended at 00:00 UTC on 19 September. It had no processed marker or record for the target. The desktop checkpoint was noon UTC the same day. A run with a newer article replaced the old file, reported `previous_kept: null`, and left no kept copy.

[Window resolution](../crates/harvester_core/src/morning_archive.rs#L287) uses the desktop checkpoint to seed the start. It then treats that date as confirmation whenever it covers the old archive's end. The [publisher](../crates/harvester_io/src/archive_publication.rs#L135) skips the copy if the file stamp still matches. This follows the [plan's date comparison](plans/Plan.MorningBatchRun.md#L579) but conflicts with the [promise to preserve unconfirmed targets](ArchiveExportFormat.md#L246). The risk also applies after losing a target record.

**Fix and regression test.** Keep the fallback start for selection. Track separately whether the consumer actually confirmed the old file, including across a restart after seeding. Preserve the old bytes when that evidence is absent. Test equal and later desktop dates, plus a valid confirmation that permits replacement.

### 3. A rejected provider login can permanently exclude articles from the morning feed

**Reproduced across two runs.** With one eligible article, a mock provider returned `AuthenticationFailed`. The first run exited 10 with `nothing_new` and one `failed:triage` omission. A normal mock retry processed the article, yet returned `nothing_new` with zero omissions and wrote no archive. A normal first run with this fixture exports one article.

The [provider maps HTTP 401](../crates/openai_provider_kit/src/openai.rs#L87) to a typed error. [I/O translation](../crates/harvester_io/src/effect_helpers.rs#L309) flattens it into an ordinary article failure. The [run halt logic](../crates/harvester_core/src/update/llm_completed.rs#L124) handles quotas and rate limits. Authentication failure therefore reaches the [durable omission path](../crates/harvester_core/src/update/morning.rs#L479), and [later selection](../crates/harvester_core/src/update/archive.rs#L287) suppresses the URL even after successful processing.

**Fix and regression test.** Carry authentication failure through to the reducer as a run-wide failure. Stop new model requests, drain in-flight work, and return a failed cycle without committing omissions or advancing the window. Repeat the two-run test and require one exported article on retry. Keep the existing behavior for isolated article failures.

### 4. The first Ctrl+C in a plain batch can lose queued downloads

**Reproduced through the batch host.** I injected two source URLs, saved their Brave seen-set entries and fired the installed interrupt callback as the second download was queued. The plain batch exited 130 with zero completed jobs and zero pending URLs. Replaying the same source yielded zero URLs. In a separate reducer check, sending Stop with those two jobs queued preserved both.

The [plain batch](../crates/harvester_batch/src/runner.rs#L604) inherits [`drain_on_interrupt = false`](../crates/harvester_batch/src/runner/dispatch_loop.rs#L30). The [interrupt branch](../crates/harvester_batch/src/runner/dispatch_loop.rs#L327) returns before the reducer can [preserve unstarted jobs](../crates/harvester_core/src/update/pipeline_run.rs#L313). [RSS](../crates/harvester_io/src/effect_helpers.rs#L113) and [Brave](../crates/harvester_io/src/effect_helpers.rs#L739) already record discoveries before handing them to the reducer.

**Fix and regression test.** Use the [morning batch's drain behavior](../crates/harvester_batch/src/runner.rs#L366) for the first plain interrupt, retaining exit 130. Test an in-flight download, queued jobs and a late poll reply. After restarting, require each unstarted URL to be queued exactly once and the completed download to remain saved.

## Medium priority

### 5. A broken source registry can produce a clean morning result

**Reproduced.** I truncated the fixture's `.sources.ron` to `(sources: [` and left one eligible article on disk. The log recorded a load error. The batch exited 0, exported that article, reported zero failed sources and advanced the desktop checkpoint. No source was polled.

The [source loader](../crates/harvester_io/src/source_loader.rs#L16) converts a parse or read failure into an empty registry. [Polling](../crates/harvester_io/src/effect_runner/poll.rs#L57) announces zero enabled sources, and the [morning gate](../crates/harvester_core/src/morning_archive.rs#L422) requires a positive count to detect total failure.

**Fix and regression test.** Report registry load failure as a distinct run outcome before publication. Keep valid empty registries usable and retain the existing warning-and-skip behavior for unsupported individual source types. Test all three inputs with the same carry-over article.

### 6. The per-run download limit can discard URLs that never started

**Reproduced with a reduced limit.** I used the real quota tracker with a one-URL allowance and passed the two outcomes to the reducer. The first download succeeded. The second was refused before fetching. The snapshot contained one completed job and no pending URL. A fresh Full run had nothing to retry, and the saved Brave seen set filtered both URLs.

The [default limit is 500](../crates/harvester_engine/src/quota.rs#L13). The [engine](../crates/harvester_engine/src/engine.rs#L202) reports excess jobs as failures. [I/O translation](../crates/harvester_io/src/effect_runner/mod.rs#L469) reduces the cause to a string. [Pending intake](../crates/harvester_core/src/state/ingest.rs#L65) releases only jobs with no history or exclusively cancelled attempts. Resetting the quota cannot recover a URL the source already considers seen.

**Fix and regression test.** Give a pre-fetch quota refusal a typed deferred outcome and persist its URL. Keep the cap intact. With a one-URL limit, two consecutive Full runs should each start one distinct URL, including after a restart. Leave actual download failures under the existing retry policy.

### 7. A past success can hide total failure in a plain batch

**Reproduced.** Two synthetic downloads failed in each run. With an empty history the process returned 1. With one restored success it returned 0 and printed `intake_success=1`. Both runs reported two new articles even though neither saved one.

[Batch observation](../crates/harvester_core/src/state/batch.rs#L18) counts every job in memory. [Outcome classification](../crates/harvester_batch/src/runner/dispatch_loop.rs#L49) accepts any historical success, while the [final summary](../crates/harvester_batch/src/runner/reporting.rs#L124) mixes those totals with the number of newly created jobs.

**Fix and regression test.** Use the [existing per-cycle counter differences](../crates/harvester_batch/src/runner.rs#L86) for classification and reporting. Label queued jobs separately from successful downloads. Run the same failure case with and without saved history and require identical exit codes and stage counts. Preserve success for a genuinely idle run.

### 8. The call that exceeds a model quota disappears from reported usage

**Reproduced with a mock model.** A completed response reported 10 input and 20 output tokens against a nine-input-token cap. Harvester's own price table calculated 27 microdollars. The worker returned quota exhaustion and reported zero calls, zero tokens and zero cost.

The [tracker](../crates/harvester_engine/src/llm/quota.rs#L74) returns before adding usage. The [worker](../crates/harvester_engine/src/llm/handle.rs#L594) releases the reserved call and discards the response before validation or replay storage. The [batch result](../crates/harvester_batch/src/runner.rs#L402) uses these totals. Other in-flight completions can encounter the same issue.

**Fix and regression test.** Count actual provider-reported usage once for every completed response. Halt new dispatch separately and retain valid work already received. Repeat the test for input, output and cost limits, then include a second in-flight completion. The reported total should include both calls.

### 9. Long URLs can merge distinct articles during export

**Reproduced.** Two 526-character URLs differed only in an article ID after character 500. Both written files contained the same 500-character URL. Reading those URLs back and requesting both produced one archive document.

The [download writer](../crates/harvester_engine/src/frontmatter.rs#L77) and [import writer](../crates/harvester_engine/src/frontmatter.rs#L37) apply the [same length limit](../crates/harvester_engine/src/frontmatter.rs#L186) to URLs and titles. The [exporter](../crates/harvester_engine/src/export.rs#L374) retains one document per resulting URL. Even a single truncated URL can point readers to the wrong page.

**Fix and regression test.** Preserve the full URL while keeping single-line escaping and the title limit. Round-trip two long URLs through both writers and assert two distinct archive entries. Existing truncated files need a trustworthy source for the missing suffix.

## Three policy choices worth revisiting

These behaviors follow existing tests or documented rules. Each example shows a tradeoff that matters when a run fails or the source data changes.

### 10. A failed export clears manual exclusions

With one excluded event, submitting an export that requested a checkpoint emitted a save of the empty exclusion set. After I injected an export failure, the reducer still had zero exclusions and issued no restoring save. A retry can include an event the user removed. The [submit handler](../crates/harvester_core/src/update/archive.rs#L326) and [existing test](../crates/harvester_core/src/update/tests/archive_signal_selection_tests.rs#L571) explicitly choose submission as the reset point. [Morning publication](../crates/harvester_core/src/update/morning.rs#L339) uses the same path.

I recommend clearing the exclusions used by the export only after its checkpoint save succeeds. Cover publication failure, checkpoint failure, and exclusions added while the export was running.

### 11. The morning batch can advance the checkpoint after exporting zero articles

I removed the title field from the only article in the batch fixture. The [article scanner](../crates/harvester_engine/src/briefing.rs#L196) still admitted it. The [exporter](../crates/harvester_engine/src/export.rs#L650) skipped it as the [format specifies](ArchiveExportFormat.md#L61). The result was `exported`, zero documents, zero omissions, an index-only archive and an advanced checkpoint. The [empty-selection check](../crates/harvester_core/src/update/morning.rs#L479) runs before the final file scan. The [publication worker](../crates/harvester_io/src/effect_runner/dispatch.rs#L235) accepts the resulting zero count.

Keep the skip rule when other documents survive. If none survive, I recommend preserving the previous target and checkpoint and reporting why. Test a missing title both with and without a surviving folded article.

### 12. Intake treats case-sensitive query IDs as duplicates

The URLs ending in `/read?id=AbC` and `/read?id=abc` produced distinct [archive keys](../crates/harvester_engine/src/archive_url.rs#L3). Both the Brave filter and the reducer kept only one URL when tested independently. The [shared deduplication rule](../crates/harvester_engine/src/brave_seen_set.rs#L110) lowercases the entire string, and an [existing test](../crates/harvester_engine/src/brave_seen_set.rs#L148) expects path case and trailing slashes to collapse.

I recommend preserving query values exactly while retaining host normalization. Test both examples alongside host-only differences. Account for already lowercased entries in the saved Brave history when changing the rule.

## Scope and verification

This was a risk-based review of source intake, processing, model responses, persistence, batch shutdown and archive publication. I traced those paths against [Architecture](Architecture.md), the [Decision Log](DecisionLog.md), the [corpus format](CorpusFormat.md) and the [archive contract](ArchiveExportFormat.md). The frontend, desktop host, UI bridge and launch scripts were outside this review.

| Repository checks at the reviewed commit | Passed |
|---|---:|
| Library tests for batch, core, engine, I/O and provider kit | 1,202 |
| Batch archive contract tests | 32 |
| Engine integration tests for archive windows and metadata, corpus scanning, frontmatter, model handling, quotas and persistence | 59 |
| **Total** | **1,293** |

The tests ran with Cargo's locked and offline options. I excluded 17 credential tests. The additional reproductions used temporary Windows folders, synthetic articles, mock providers and injected events. The batch examples used the repository's [archive test fixture](../crates/harvester_batch/tests/archive_out_support/mod.rs#L40) or [host adapters](../crates/harvester_batch/src/services.rs#L59). The temporary checks exercised the current behavior and are separate from the passing test count. The proposed fixes and regression tests remain unimplemented.

No launcher, stored credential, live model API or production corpus was used. This review does not establish how often these conditions occur in real runs.

<details>
<summary>Commands for the repository tests</summary>

```powershell
cargo test --locked --offline --lib -p harvester_batch -p harvester_core -p harvester_engine -p harvester_io -p openai_provider_kit --quiet -- --skip credentials::
cargo test --locked --offline -p harvester_batch --test archive_out_contract --quiet
cargo test --locked --offline -p harvester_engine --test archive_export_window --test archive_window_metadata --test corpus_scan_index --test frontmatter_security --test llm_handle --test llm_quota --test quota --test persist --quiet
```

</details>
