# Plan: URL letter case at intake, and manual exclusions that outlive a failed export (source review findings 12 and 10)

**Status: revision 2, reviewed (2026-12-22). Phase 2 runs first (open question 1 settled: (a)); Phase 2 fully green and committed (2026-12-22). Phase 1 dropped (2026-12-22, Lars: "B"): finding 12 is an accepted risk; see decision 5. Plan complete.** Written
from `main` at `814f609`. Sources: `docs/SourceReview.md` findings 10 and 12 (12 December,
`3b6f79b`), the design brief of 2026-12-22 and its blindspot-pass section, Lars's answers of
2026-12-22 ("Yes" to fixing both findings; "You decide" on exclusion lifetime, which Claude
settled as option A), and the Codex review of revision 1 (seven issues, three recommendations,
all applied; see "Revision log"). Every file:line below was read at `814f609`. The brief's claims
were checked against the code; where the code differs, "Verified facts" says so and the plan
follows the code.

Planning only. No phase starts without its own go. Each phase needs a build slot, and before its
commit a full `cargo test --workspace` on the final tree without the seven timing tests, plus the
seven timing tests run separately in a quiet window. Changes stay uncommitted unless committing is
authorized; commit headlines read `Plan.ExclusionsAndUrlCase Phase N: ...`. The two phases build
and test independently. Phase 1 has a release precondition tied to the morning branch (UK8 and
the open question); Phase 2 has none and may land first.

Terms:

- **intake key**: the string the reducer and the Brave history compare to decide that two links
  are the same link. Today `normalize_url_for_dedupe`
  (`crates/harvester_engine/src/brave_seen_set.rs:110-116`).
- **archive key**: `archive_url_key` (`crates/harvester_engine/src/archive_url.rs:3-20`), the
  identity the exporter, saved results and the morning record use. It does not change here.
- **Brave history**: `output/.brave_seen_set.ron`, the persisted `BraveSeenSet`.
- **pending intake**: links saved in the runtime state to be queued by the next Full run (after
  Stop, the per-run download limit, or a poll reply after intake closed).
- **exclusion**: a manual "Exclude from archive" choice in the desktop reading pane, stored as an
  `OverrideKey` (canonical signal key, prompt id, prompt version;
  `crates/harvester_core/src/signal_candidate.rs:42-49`) in reducer state and in
  `output/.signal_candidate_overrides.ron`.
- **the checkpoint**: the desktop checkpoint, `since_utc` in `output/.briefing_checkpoint.ron`
  (`crates/harvester_core/src/morning_archive.rs:23-28`). It is not the per-target morning window
  start (`PortfolioRecord::window_start_utc`, `morning_archive.rs:36-40`), which moves only on the
  portfolio's confirmation.
- **checkpoint move**: a durable change of the checkpoint's value, by any writer.
- **older build**: a build without the phase in question, in practice the morning branch, which
  is at `3b6f79b` (`.git/packed-refs`) and advances only when the Orchestrator moves it.

## Goal

Two quiet losses, both robustness fixes (Lars: robustness changes are Claude's call):

- **Finding 12.** Intake lowercases the whole link, so two articles whose links differ only in
  letter case after the host (for example `/read?id=AbC` and `/read?id=abc`) count as one, and
  the second is never downloaded. After Phase 1, intake treats two links as one only when the
  archive does, apart from a trailing slash.
- **Finding 10.** Submitting a checkpoint export clears every exclusion at once, so if the export
  then fails, its retry can include a story the user removed. After Phase 2, an exclusion lasts
  exactly as long as the checkpoint it was made under: it survives a failed, interrupted,
  held-back or empty export, and it ends on every path that moves the checkpoint.

Done: both phases committed with regression tests and documents updated, and
`docs/SourceReview.md` deleted (review files are temporary) by whichever phase lands second.

## Verified facts (2026-12-22, read from `814f609`)

### Finding 12: the intake key

- `normalize_url_for_dedupe` is `url.trim().to_lowercase().trim_end_matches('/')`
  (`brave_seen_set.rs:114-116`). It is re-exported by the engine (`crates/harvester_engine/src/lib.rs:40`)
  and core (`crates/harvester_core/src/state/mod.rs:580`, `crates/harvester_core/src/lib.rs:71`).
- Callers: the Brave history (`brave_seen_set.rs:46`, `:71`, `:89`); pending intake add, remove
  and dedup (`crates/harvester_core/src/state/ingest.rs:29-47`, `:57-65`); reingest of cancelled
  or deferred URLs (`ingest.rs:71-93`); queue removal (`ingest.rs:127-136`); imported entries into
  `seen_urls` (`ingest.rs:176-177`); source intake (`ingest.rs:199-219`); `seen_urls` rebuilt from
  restored jobs (`crates/harvester_core/src/state/job_access.rs:199-200`); the saved pending list's
  dedup (`crates/harvester_core/src/effect.rs:73-77`); and the replay example, whose canned
  provider the batch contract tests also use (`crates/harvester_batch/examples/replay_support/mod.rs:753`,
  `:771`, `:1087`, `:1106`, `:1133`, `:1253`, `:1278`, `:1418`, `:1441`, `:1496`).
- **Only the Brave history persists intake keys.** It stores already-normalized strings
  (`brave_seen_set.rs:52-64`, `:68-77`) and caps them at 10,000 with FIFO eviction (`:4-5`,
  `:100-107`). Pending intake, saved jobs and the snapshot store original links
  (`effect.rs:59-77`, `ingest.rs:20-23`); every other intake key is recomputed from original
  links at load. `seen_urls` is in memory only (`state/mod.rs:319`).
- **Pending intake is deduplicated again whenever it is restored.** `restore_pending_intake`
  clears the list and re-adds it through `add_pending_intake_urls`, which drops a second link with
  the same intake key (`ingest.rs:20-47`); the next save persists the reduced list
  (`effect.rs:59-77`). Links reach pending intake after Stop, the download limit, or a poll reply
  that arrives after intake closed, and by then the poll worker has already marked them seen
  (`crates/harvester_core/src/update/polling.rs:37-52`). So an older build that restores a list
  holding two case-distinct links written by a newer build keeps one and loses the other for good.
  The morning branch (`3b6f79b`) has the old rule. Not in the brief (Codex review issue 1).
- Brave polling marks only the links it emits, up to the per-poll limit
  (`crates/harvester_io/src/effect_helpers.rs:827-832`, `brave_seen_set.rs:79-98`); links beyond
  the limit are left for the next poll. RSS sources dedupe by entry GUID per source
  (`crates/harvester_engine/src/rss_seen_set.rs:9-49`), not by the intake key; across sources,
  RSS and Brave links meet the reducer's `seen_urls` (`ingest.rs:199-219`).
- `archive_url_key` parses the link (scheme and host lowercased by the `url` crate), drops the
  fragment and default ports, keeps path and query exactly, and lowercases only an unparseable
  string (`archive_url.rs:3-20`). So intake and archive disagree today in both directions: intake
  merges path- and query-case variants the archive keeps apart, and keeps apart fragment-only and
  default-port variants the archive merges.
- An existing case-preserving precedent: the corpus matcher's `url_lookup_aliases` parses, keeps
  path case and trims a trailing `/` only when there is no query
  (`crates/harvester_engine/src/briefing.rs:392-436`). It is not an intake key and does not change.
- Tests that rely on path case collapsing at intake (the brief named only the first):
  `filter_unseen_uses_same_normalization_as_reducer` (`brave_seen_set.rs:147-157`) and
  `snapshot_saves_never_started_downloads_as_pending_intake`
  (`crates/harvester_core/src/update/mod.rs:839-924`), whose pending link
  `https://EXAMPLE.com/OTHER/` is expected to absorb `https://example.com/other` (`:872-895`).
  `stop_cancellations_do_not_resave_pending_downloads` (`update/mod.rs:926-936`) varies only host
  case and a trailing slash, so it still passes.
- The benchmark-only `BraveSeenSet::forget_url` (`brave_seen_set.rs:44-50`), used on a copy of
  real data (`replay_support/mod.rs:1090-1094`), would no longer find a pre-change lowercased
  entry for a link with capitals under a new rule. Not in the brief.
- Identical content costs no second paid call: triage and summary cache keys come from the
  article's content hash (`crates/harvester_core/src/update/signal_candidate.rs:284-293`), and
  identical clean text folds in exports (DecisionLog 2026-10-12, `docs/DecisionLog.md:366-370`).
  File names hash the full link (`crates/harvester_engine/src/filename.rs:7-11`, per
  Plan.HonestOutcomes), so case variants become two files and two archive documents.
- `docs/FutureIdeas.md:1771` warns that the two URL functions drive identity in about 18 files,
  including saved scoring keys. Checked: the saved stores key by `archive_url_key` or content
  hash, which this plan does not change; only the Brave history stores intake keys.
- `README.md` does not describe the intake rule (searched for "seen", "duplicate", "letter case").
  `docs/Architecture.md` mentions it only as "The first spelling of each normalized URL wins"
  (`:1006-1008`). Neither `docs/CorpusFormat.md` nor the corpus manifest covers hidden `.ron`
  files beyond the `.*.ron` internal-state pattern (`docs/CorpusFormat.md:29`, `:65`).
- Corpus counts in the brief (21,204 saved articles; 7,644 with a path ending in `/`; 1,508 with
  capitals in path or query; 45 with `%` escapes) were counted on 2026-12-22 from `output/`
  frontmatter by the brief's author. Not re-counted for this plan.
- The morning branch cannot take a new `main` commit on its own: it advances linearly, and
  `main` already holds Plan.HonestOutcomes Phases 4 and 5, which the morning branch takes only
  together and only after the external AI_portfolio check (`docs/plans/Plan.HonestOutcomes.md:858-861`,
  `:953-955`).

### Finding 10: manual exclusions

- Exclusions are reducer state, `SignalExclusions { excluded: HashSet<OverrideKey> }`
  (`signal_candidate.rs:51-95`). Loaded: `handle_overrides_loaded` replaces the whole set
  (`crates/harvester_core/src/update/signal_candidate.rs:240-246`). Toggled:
  `handle_toggle_exclusion` adds or removes and persists the whole set (`:248-272`). Selection,
  meter and result rows read the set (`crates/harvester_core/src/state/signal_candidate_access.rs:174-197`,
  `crates/harvester_core/src/state/view_builder.rs:445-456`, `:524-528`); the dialog pin carries
  its fingerprint (`signal_candidate.rs:73-94`). Full mode ignores exclusions
  (`signal_candidate_access.rs:199-201`).
- **Override writes are unordered and never drained.** Each
  `Effect::PersistSignalCandidateOverrides` starts its own thread that writes the whole set and
  sends no reply; a failed write is only logged
  (`crates/harvester_io/src/effect_runner/dispatch.rs:566-590`). The runner flushes results and
  runtime state (`crates/harvester_io/src/effect_runner/mod.rs:454-460`; used by the batch at
  `crates/harvester_batch/src/runner.rs:532-547`, import at `crates/harvester_batch/src/import_mode.rs:123`,
  the desktop at `crates/harvester_ui/src/host.rs:836-839`, and `Drop` at
  `effect_runner/mod.rs:665-672`) but never waits for these threads. So an earlier write can land
  after a later one, and a batch can exit before its last write lands (Codex review issue 2).
- The store has `version: 1` and discards any other version with a warning
  (`crates/harvester_io/src/signal_candidate_overrides_store.rs:9`, `:18-23`, `:57-81`). No
  `deny_unknown_fields`. RON is 0.12.2 (`Cargo.lock:3694-3695`); older readers ignore added
  serde-default fields, a precedent the runtime state and the morning record already rely on
  (`docs/Architecture.md:944-945`; Plan.HonestOutcomes WA7).
- Loading: `hydrate_state_from_disk` reduces `SignalCandidateOverridesLoaded` synchronously,
  before any checkpoint reply (`crates/harvester_io/src/host_bootstrap.rs:425-442`;
  `crates/harvester_core/src/update/mod.rs:692-699`), and the checkpoint arrives later through
  `Effect::LoadBriefingCheckpoint` (`dispatch.rs:596-620`). A test pins that order
  (`host_bootstrap.rs:929-976`). The batch uses the same hydration
  (`crates/harvester_batch/src/runner/bootstrap.rs:86-95`), then reduces `BatchArchiveConfigured`
  (`bootstrap.rs:56-66`).
- **Clearing today:** `begin_export(state, request_id, set_checkpoint, effect)`
  (`crates/harvester_core/src/update/archive.rs:335-362`) clears every exclusion and emits the
  persist effect at submit whenever `set_checkpoint` is true. Callers: desktop Archive
  (`archive.rs:267`) and the morning once its intent is saved and preparation starts
  (`crates/harvester_core/src/update/morning.rs:430-433`).
- **Tests that choose submit as the reset point** (the brief named one, there are three):
  `archive_dialog_submit_uses_pinned_signal_candidate_snapshot_and_clears_overrides`
  (`crates/harvester_core/src/update/tests/archive_signal_selection_tests.rs:484-579`, assertion
  `:571-578`); `archive_dialog_checkpoint_submit_skips_override_persist_when_overrides_already_empty`
  (`:637-662`); and `fresh_window_after_checkpoint_archive_reads_zero_then_grows`
  (`crates/harvester_core/src/update/tests/archive_meter_tests.rs:1005-1022`). The dialog pins its
  selection when it opens, not at submit (`archive_signal_selection_tests.rs:565`).
- **Every writer of the checkpoint:**
  - Desktop checkpoint export: after `ArchiveExportCompleted`, `handle_export_completed` starts a
    checkpoint save at the window end (`archive.rs:545-593`; the optimistic value changes there,
    `:575-588`). `begin_briefing_checkpoint_save` sets the in-memory checkpoint optimistically and
    keeps only the newest pending save (`crates/harvester_core/src/state/briefing_access.rs:75-94`);
    success settles it, failure reverts it, and an acknowledgement for a superseded save is
    ignored (`:96-127`; `crates/harvester_core/src/update/briefing.rs:74-114`). A recovered save
    (damaged file kept aside) is a success too (`update/mod.rs:444-446`).
  - Desktop manual set: `handle_checkpoint_set` (`briefing.rs:116-136`), the same save path.
    Ignored while a morning is configured (`update/mod.rs:450`).
  - Each desktop save runs on its own thread (`dispatch.rs:665-704`). `edit_checkpoint` serializes
    the file edits with a process-wide mutex (`crates/harvester_io/src/persistence.rs:1087-1094`),
    but replies are sent after the lock is released, so two replies can arrive in the opposite
    order of the two writes (Codex review issue 5).
  - Morning publication completion: `published` saves the record with
    `CheckpointWrite::Set(window.until_utc())` (`morning.rs:799-832`); `record_saved` handles the
    reply (`:443-448`). The lost-reply path reaches the same `published` through
    `recover_publication` (`crates/harvester_batch/src/runner/archive.rs:193-197`, `:237-274`).
    The morning has at most one record save in flight (`morning.rs:345-347`).
  - Morning startup reconciliation: `resolve_window` completes a pending publication whose bound
    matches the target and returns `checkpoint_advance` (`morning_archive.rs:332-343`);
    `try_resolve` saves it with `CheckpointWrite::AdvanceTo` (`morning.rs:298-317`), and the
    startup save reply makes the window ready (`morning.rs:385`). `merge_portfolio_record` applies
    `AdvanceTo` only when it moves forward (`morning_archive.rs:100-119`); `try_resolve` computes
    the advance under the same rule (`morning_archive.rs:339-341`).
  - CLI `--set-checkpoint`, `--set-checkpoint-now`, `--clear-checkpoint`: written directly by
    `execute_checkpoint_write` under the output lock, with no reducer and without touching the
    exclusion file (`crates/harvester_batch/src/runner.rs:162-178`, `:804-829`).
  - Nothing else in production. `nothing_new` and intent saves use `CheckpointWrite::Unchanged`
    (`morning.rs:571-577`, `:584-592`, `:779-796`).
- **The morning's `briefing_since_utc` is its window start, not the checkpoint.** `window_ready`
  sets it to the resolved morning window start (`morning.rs:324-336`); the stored checkpoint value
  exists only in the loaded `BriefingCheckpoint` (`morning.rs:213-223`, `:268-287`). So the
  exclusion reference in a morning run cannot be `briefing_since_utc`.
- **Three load outcomes look like "no checkpoint" but are not known values.**
  `handle_checkpoint_load_failed` reduces an empty checkpoint in the desktop (`briefing.rs:34-40`);
  a malformed file gives the recovered date or none (`briefing.rs:42-72`); and a decodable file
  whose `since_utc` is not RFC 3339 is reported as `CheckpointRead::Loaded` with `since_utc: None`
  and its portfolio records intact (`persistence.rs:1004-1021`), pinned by
  `checkpoint_invalid_timestamp_returns_none` (`persistence.rs:1369-1388`). Exclusion logic must
  not read any of the three as a known checkpoint (Codex review issue 4).
- Shared file and processes: the morning launcher passes `--output-dir <repo>\output`
  (`scripts/lib/HarvesterLaunch.psm1:446`; `scripts/tests/HarvesterMorningLaunch.Tests.ps1:348`),
  so the morning batch and the desktop share the exclusion file and the checkpoint. Both hosts
  take `.harvester.lock` (`crates/harvester_io/src/run_lock.rs:17-34`), and CLI checkpoint
  writes take it too (`runner.rs:168-175`), so no two writers run at once. An older build reads
  and rewrites the files the desktop writes.
- Exclusions apply only to the articles carrying the named canonical key (DecisionLog 2026-10-12,
  `docs/DecisionLog.md:367`; `docs/Architecture.md:777-778`); the submit-time priority snapshot
  includes excluded articles (DecisionLog 2026-10-03, `:343`). No Decision Log entry commits to
  the submit-time reset; only `docs/Architecture.md:757-758` ("cleared by a checkpoint export")
  and `:361-365` ("`begin_export(..., true, ...)` has already cleared signal-candidate overrides
  if preparation started") describe it.
- Desktop IPC: the snapshot carries only per-row outcomes derived from the set
  (`view_builder.rs:524-536`); no exclusion list or window is exposed. Schema 22.
- The batch contract fixture injects `export-failure` by creating a directory at the archive
  target and leaves it there (`crates/harvester_batch/tests/archive_out_support/mod.rs:720-727`).
  Its provider is the replay example's canned provider (`archive_out_support/mod.rs:599-600`),
  which gives each article `signal_key: "replay-event-{hash:08x}"` and `signal_score: hash % 101`
  from a stable hash of its URL (`replay_support/mod.rs:1492`, `:1513-1516`), so whether an
  article is selected depends on that hash.

### The seven timing tests

The six tests in `crates/harvester_ui_bridge/tests/host_drain_cost.rs` (`:32-262`) and
`driver_flushes_the_trailing_snapshot_without_another_message`. Their measured sections are the
view build and the article-completion reduce; neither computes an intake key or touches exclusion
lifetime. Their setup does (`RestoreCompletedJobs`, `SourcePollCompleted`,
`BriefingCheckpointSet`, `BriefingCheckpointLoaded`; `host_drain_cost.rs:289-360`, `:513`), so a
setup slowdown cannot fail a budget but a panic there would fail the test.

## Requirements

### Intake key (UK): Phase 1

- **UK1** Intake treats two links as the same exactly when their archive keys are equal after one
  normalization: a trailing `/` at the end of the path is ignored when the link has no query.
  So scheme and host case, default ports and fragments are ignored; path case, query case and
  query values are kept.
- **UK2** An unparseable string keeps today's fallback: trimmed, lowercased, trailing `/`
  removed.
- **UK3** One function, `intake_url_key`, defined beside `archive_url_key` and built from it,
  serves every caller listed under "Verified facts", including the Brave history; the old name is
  removed, not aliased.
- **UK4** Invariant, pinned by a table test over every pair of a fixed link list: two links with
  equal intake keys have equal archive keys or archive keys that differ only by that trailing
  slash.
- **UK5** No migration of the Brave history and no change to its file format. A link the history
  holds in the old lowercased spelling may be offered once more; the reducer's `seen_urls` is
  rebuilt from original job links at every start (`job_access.rs:199-200`), so an article already
  downloaded is not downloaded again.
- **UK6** The benchmark-only `forget_url` removes both the new key and the old lowercased spelling,
  so a benchmark copy of pre-change history still forgets its held articles.
- **UK7** No change to `archive_url_key`, export, the corpus format (`CORPUS_SCHEMA_VERSION` stays
  1) or the desktop snapshot (schema 22).
- **UK8** Release precondition: no build with the new rule writes pending intake to the shared
  output folder while the morning branch can still run the old rule on it. The Orchestrator
  advances the morning branch to the Phase 1 commit in the same step that commits it, before the
  desktop or a plain batch from `main` runs it; afterwards the morning branch never moves back
  below Phase 1. Because the morning branch must first take Plan.HonestOutcomes Phases 4 and 5
  (verified facts), Phase 1 is committed only once that release can happen (open question 1).

### Exclusion lifetime (EX): Phase 2

- **EX1** Each exclusion records the checkpoint it was made under: the value of `since_utc`
  (an instant, or "no checkpoint") that the reducer knows to be durable when the exclusion is
  added. While no durable value is known (before the checkpoint reply, or after an unreadable,
  malformed or invalid-date checkpoint), a new exclusion is recorded as unassigned.
- **EX2** An exclusion applies only while the durable checkpoint equals its recorded value. Any
  checkpoint move ends it, in either direction, on every path:
  - a desktop checkpoint export (signal or full mode), when its checkpoint save succeeds;
  - a desktop manual checkpoint set, when its save succeeds;
  - a morning publication completion, when the completion record write succeeds, on the normal
    reply and on lost-reply recovery;
  - morning startup reconciliation, when the startup record write carrying the advance succeeds;
  - CLI `--set-checkpoint`, `--set-checkpoint-now` and `--clear-checkpoint`: in the same command,
    under the same output lock, right after the checkpoint write (EX11); the next start's load
    ends any that remain (for example after a failed exclusion write).
- **EX3** Submitting an export changes no exclusion and writes no exclusion file. An export that
  fails, is interrupted, is held back by the morning gate, ends `nothing_new` (including zero
  surviving documents after preparation started), or whose checkpoint or completion record write
  fails, keeps every exclusion. An export without "set checkpoint" keeps every exclusion.
- **EX4** An exclusion added while an export is running (after submit, before its checkpoint save
  is acknowledged, including between `ArchiveExportCompleted` and the save reply) is recorded under
  the old checkpoint and ends with that export's move. One removed while it runs stays removed.
- **EX5** Ended exclusions leave both reducer state and the file: the reduce that ends one emits
  one `PersistSignalCandidateOverrides` with the remaining set, and logs through `engine_logging`
  the count, the old and new checkpoint and the cause with its request or save id. No write when
  nothing changed.
- **EX6** Unassigned entries (from an older file, a file rewritten by an older build, or a toggle
  before the checkpoint was known) belong to the checkpoint first loaded in this session: they are
  assigned that value as soon as it is known and persisted assigned. An unassigned entry still
  present when a move happens before any load ends with that move.
- **EX7** The final state and the file's final contents do not depend on the order of the
  exclusion load and the first checkpoint reply; the effects in between may differ. Only the
  first checkpoint reply of a session that carries a valid value (`BriefingCheckpointLoaded` with
  a valid or absent date, or `BriefingCheckpointMissing`) sets the loaded value; later load replies
  never change it. A failed load, a malformed file, or a decodable file with an invalid date sets
  nothing, ends nothing and assigns nothing; a decodable file's portfolio records still load.
- **EX8** File compatibility: the file stays `version: 1`; each entry gains an optional `window`
  field; a file without it loads as unassigned (EX6); an unknown version is still discarded as
  today. An older build reads the new file, ignores the field and applies every entry, which are
  all live because ended entries are removed (EX5, EX11) on every move path including the CLI; if
  it rewrites the file it drops the field and the entries load as unassigned.
- **EX9** Unchanged: exclusion keys, the toggle, which articles an exclusion removes, full mode
  ignoring exclusions, the priority snapshot including excluded articles, the dialog pin and its
  fingerprint, the meter. Desktop IPC schema stays 22.
- **EX10** The morning compares against the checkpoint (`since_utc` as loaded, then as moved by
  its own acknowledged writes), never against its window start.
- **EX11** Exclusion-file writes are ordered and drained: they land in the order the reducer
  emitted them; every host exit path (batch run, import, desktop close, CLI checkpoint command,
  runner drop) waits for the last one; a failed write is reported to the reducer, which rewrites
  the current set with its next change and logs the failure with the file path.
- **EX12** A checkpoint move is applied in write order, not reply order: every successful desktop
  checkpoint save, including one the desktop's own tracking has superseded, moves the exclusion
  reference to its value if its write is newer than the last one applied; a failed save moves
  nothing.

## Design

### Phase 1: one intake key derived from the archive key

`intake_url_key(url)` goes in `crates/harvester_engine/src/archive_url.rs`: trim; if
`Url::parse` succeeds, take the `archive_url_key` serialization and, when the parsed link has no
query, trim trailing `/`; otherwise return the old fallback. `normalize_url_for_dedupe` is renamed
to `intake_url_key` at every caller and re-export (a mechanical rename; the replay example
included). `BraveSeenSet` keeps its format; its doc comment states that it stores intake keys and
that pre-2026-12 entries are lowercased. `forget_url` also removes
`url.trim().to_lowercase().trim_end_matches('/')`, kept as a private, documented legacy spelling
used nowhere else.

Effects of routing through the parser, all accepted (blindspot pass): a bare host gains and then
loses its `/` (no change), dot segments resolve, non-ASCII becomes upper-case `%XX`, existing
`%2f`/`%2F` are no longer folded, fragments and default ports now merge. Fragments merging is
intended: a download never sends the fragment, so both links fetch the same page.

Release (UK8): no code guards against an older build; the precondition is a release step. A
transitional compatibility file for colliding pending links was considered (an older build never
reads or rewrites a separate file, so the new build could keep the second spelling there) and is
the fallback if open question 1 is answered that way.

### Phase 2: exclusions belong to a checkpoint

State:

- `SignalExclusions` keeps `excluded()` returning the live key set, so selection, meter, view
  and fingerprint code are untouched (EX9), and adds each key's recorded window: unassigned, or
  assigned to `Option<DateTime<Utc>>`.
- `AppState` gains a reducer-owned exclusion reference: the checkpoint first loaded this session,
  the current durable checkpoint (each unknown until set), the write sequence of the last move
  applied, and the values of desktop checkpoint saves still awaiting a reply, by save id. It is
  separate from `briefing_since_utc` (EX10) and from the desktop's pending-save tracking, whose UI
  rules (only the newest save settles the status message) stay as they are.

Rules, in one module beside `handle_toggle_exclusion`, plus one pure function shared with the CLI:

- **End for a move** (pure, in core): given entries and a new value, keep entries recorded at
  that value and end the rest, including unassigned ones. The reducer and the CLI both use it.
- **Settle** (after any change below): assign unassigned entries the first-loaded value if known;
  then, if the current value is known, end every entry whose recorded value differs, and every
  still-unassigned entry if a move made the current value known. If anything was assigned or
  ended, emit one persist effect and log (EX5).
- **Exclusions loaded**: replace the set with the file's entries and windows, then settle.
- **First valid checkpoint reply** (`BriefingCheckpointLoaded` with a valid or absent date,
  `BriefingCheckpointMissing`), in both the desktop and the morning branch of
  `handle_checkpoint_loaded`: set first-loaded and current, then settle. Later replies,
  `BriefingCheckpointLoadFailed`, `BriefingCheckpointMalformed` and a loaded reply flagged as an
  invalid date do not touch the reference (EX7). The load reply gains that flag: `CheckpointRead::Loaded`
  reports that the stored date was present but invalid, `BriefingCheckpointLoaded` carries it, and
  the desktop and morning handlers keep using the portfolio records as today. The desktop's
  failed-load path must not reach this rule through its internal call to `handle_checkpoint_loaded`
  with an empty checkpoint (`briefing.rs:34-40`).
- **Durable move**:
  - Desktop: `SaveBriefingCheckpoint` replies (`BriefingCheckpointSaveSucceeded`,
    `BriefingCheckpointSaveRecovered`, `BriefingCheckpointSaveFailed`) carry a write sequence that
    `edit_checkpoint` takes from a process-wide counter while it holds the checkpoint write lock.
    The reducer records each save's value when it emits the save. On any success, whether or not
    the UI tracking still follows that save, it moves the reference to that save's value if the
    sequence is newer than the last applied one, then settles. A failure removes the save's
    record and moves nothing (EX12).
  - Morning: `record_saved` with success for `SavePurpose::Completion` (value: the publication's
    window end) and for `SavePurpose::Startup` when the resolved window has a `checkpoint_advance`
    (value: that advance). One save is in flight at a time, so no sequence is needed.
- **Toggle add**: record the current durable value, or unassigned if unknown (EX1). A toggle during
  an export therefore records the old value, because the desktop's optimistic in-memory checkpoint
  is not the durable reference (EX4).
- `begin_export` loses its clearing block and its `set_checkpoint` parameter; both callers
  (`archive.rs:267`, `morning.rs:433`) are updated.

Effects, writer and storage:

- `Msg::SignalCandidateOverridesLoaded` and `Effect::PersistSignalCandidateOverrides` carry each
  key with its window. Tests that load bare keys load them unassigned, which is the documented
  older-file path.
- The exclusion file gets one ordered writer in `harvester_io`, beside the existing ordered
  persistence sinks (`runner.rs:544-545`): a single worker takes writes in emission order (it may
  skip a write that a later queued one replaces, since each carries the whole set), and
  `EffectRunner` gains a flush that waits until the queue is empty. The batch run, import, the
  desktop close path (within its existing close wait) and `Drop` call it, next to the existing
  flushes. The writer replies `SignalCandidateOverridesSaved { result }`; on failure the reducer
  marks the file stale, logs with `engine_warn` and the path, and includes the current set in the
  next persist it emits (next toggle, settle or move), so a desktop session heals without a retry
  loop. A batch cannot heal in-process; the next start's load ends anything left over, and the
  failure is in the log.
- `PersistedOverrideKey` gains `#[serde(default, skip_serializing_if = "Option::is_none")] window:
  Option<PersistedWindow>`, with `PersistedWindow { since_utc: Option<String> }` so "assigned to
  no checkpoint" and "unassigned" stay distinct. Instants are written with
  `format_archive_timestamp` and compared as parsed instants, never as strings.
- CLI: `execute_checkpoint_write` (still under the output lock) reads the previous checkpoint
  value, writes the new one, and if the value changed or the previous one was not a known valid
  value, loads the exclusion file, applies "end for a move" and saves the result before releasing
  the lock. A failed exclusion load or save is printed on stderr and logged; the command still
  exits 0 because the checkpoint was written, and the next start finishes the cleanup. An
  unchanged value leaves the file untouched.

Why the reference is the stored checkpoint and why ended entries are removed rather than ignored:
it needs no new checkpoint field, it covers the CLI, and removing ended entries keeps an older
build (the lagging morning branch) from reviving them, because it applies whatever the file holds.
An exclusion survives only if the checkpoint is moved away and back to the identical instant by
an older CLI with no Harvester start in between; accepted.

## Settled by Claude (robustness calls; open to challenge, cheap to change)

- **Path case is kept, not only query case (UK1).** The review suggested the query; paths are
  case-sensitive too, and Lars prefers a duplicate download (identical copies fold, cached results
  are reused by content hash) over a lost article.
- **The trailing slash stays ignored, and only when there is no query (UK1).** 7,644 of 21,204
  saved articles end their path in `/` (brief's count), so dropping the rule would cause many
  duplicate downloads; distinct pages differing only by a trailing slash are rare. Limiting it to
  links without a query keeps query values exact and matches the existing corpus matcher
  (`briefing.rs:392-399`). Old intake also trimmed a `/` that ended a query value; that edge is
  dropped.
- **No Brave history migration (UK5).** The original case cannot be recovered. Side effect: during
  a short transition, links the history holds in lowercase and that contain capitals can be
  offered again; downloaded ones are skipped by the reducer, but they can occupy a Brave source's
  per-poll slots, so some genuinely new links of that source wait for the next poll (at most once
  per 20 hours). Delay only; nothing is lost. A dual lookup against legacy entries was rejected
  because it would keep the very merge this fix removes until those entries age out.
- **Rename to `intake_url_key` (UK3)** so the name says which identity it is; no alias.
- **Option A mechanics (EX1-EX12)**: the reference is the stored checkpoint, compared for
  equality, so a move in either direction ends exclusions, including `--clear-checkpoint`; ended
  entries are removed from the file, by the CLI too; unassigned entries belong to the first loaded
  checkpoint; an unknown checkpoint (unreadable, malformed or invalid date) ends nothing (prefer
  tolerance).
- **Full mode moves end exclusions too (EX2).** The checkpoint moved, so the window the user
  curated is over, even though full mode ignored the exclusions when selecting.
- **A replayed morning span may include a story whose exclusion ended at the previous
  publication.** Under option A an exclusion ends when a morning publication completes, because
  that moves the checkpoint. If the portfolio does not confirm that archive, the next morning
  replays the span in a superseding archive, and the excluded story can appear in it. Today's code
  behaves the same (it cleared at submit). Accepted for now; revisit if excluded stories show up
  in replays (listed under "Unknowns").
- **A failed exclusion write does not change a run's outcome (EX11).** It is logged and healed by
  the next change or start; the morning result line and exit codes are untouched.
- **No desktop wording change.** The UI review's exclusion item (`docs/UIReview.md`, item 1) is
  separate and out of scope.

## Decisions from Lars

1. **Fix both findings.** Settled 2026-12-22: "Yes" to planning findings 10 and 12 after Claude
   recommended fixing both as robustness changes.
2. **Exclusion lifetime: option A.** Settled 2026-12-22, Lars: "You decide" on Claude's
   recommendation A. Each exclusion records the window it was made in and stops applying once the
   checkpoint moves past it, on every path that moves the checkpoint; it replaces the earlier
   "clear the exclusions in effect at submit, after the save" design. Reason: an exclusion names a
   news event, not an article (`docs/Architecture.md:777`), so one that outlived its window would
   silently hide later articles on the same event.
4. **Phase 1 release timing: option (a).** Settled 2026-12-22, Lars: "You decide" on Claude's
   recommendation (a). Phase 2 is implemented and committed first. Phase 1 is implemented and
   reviewed, but committed to `main` only when the Orchestrator can advance the morning branch
   with it in the same step (UK8); no transitional code.
5. **Phase 1 dropped; finding 12 accepted as a risk.** Settled 2026-12-22, Lars: "B". Phase 1 was
   implemented and reviewed (1,965 tests passing; one startup slowdown found), then discarded
   uncommitted; the patch is not kept in the repository. Reason: letter case after the host rarely
   separates articles in practice. Of the 21,204 saved articles, 1,508 have capitals after the
   host (196 YouTube links, many random-ID sites), but no two differ only in case or a trailing
   slash; two random IDs differing only in case are very unlikely. Against that, the fix needed a
   release coordinated with the morning branch (UK8), a startup-cost fix for restored pending
   intake, and a Decision Log entry. Intake keeps lowercasing links. Revisit only if a source is
   found where case separates articles; the Phase 1 design below still describes the fix.
3. **Decision Log entries**, drafts below, kept short. Each text is approved by Lars when its phase
   starts, as in Plan.HonestOutcomes, and written only with its phase.

### Entry for Phase 1

> **2026-12-2x - Links that differ in letter case after the host are different articles**
> Decision: Intake shall treat two links as the same only when the archive does, apart from a trailing slash. Never merge two links whose path or query differ in letter case.
> Context: Intake lowercased whole links, so a second article whose ID differed only in case was never downloaded.
> Consequences: The saved Brave history is not migrated; nothing already downloaded is downloaded again.

### Entry for Phase 2

Approved as written, dated 2026-12-22 (Lars, 2026-12-22: "I approve the Decision Log entry as written.").

> **2026-12-22 - A manual exclusion lasts until the checkpoint moves**
> Decision: A story excluded by hand stays excluded until the checkpoint changes, by any path, and then ends; a failed, interrupted, held-back or empty export keeps it. Never end an exclusion before the checkpoint change is saved, and never let one outlive it.
> Context: Exclusions were cleared when a checkpoint export was submitted, so a failed export's retry could include a removed story; an exclusion names a news event, so a longer life would hide later articles on it.
> Consequences: The exclusion file gains an optional field that older builds ignore.

## Phases

All commands run from `C:\Users\larsp\src\web_page_filet_mignon`. Every phase finishes with
`cargo build`, the named tests, `cargo clippy --all-targets -- -D warnings`, `cargo fmt` (then
`cargo fmt --check`) and `git diff --check`; while a plain batch holds the executable, build with
`cargo build --workspace --exclude harvester_batch`. Phase 2 changes `crates/harvester_ui` (the
close flush), and core changes reach it in both phases, so both also run `cargo clippy -p
harvester_ui --all-targets -- -D warnings`. Neither phase changes the frontend, so no `npm`
checks.

Before each commit: `cargo test --workspace` on the final tree, skipping the seven timing tests
exactly as Plan.HonestOutcomes Phase 5 did; then the seven via `cargo test -p harvester_ui_bridge`
once the machine has been quiet for a minute (ask the Orchestrator for the window). **Baseline:
1,911 passed, 0 failed, 1 ignored at `814f609` without the seven.** Record the count before each
phase. The first phase to land must end at no less than 1,911 plus its new tests; the second must
end at no less than the first phase's final count plus its own new tests, so the first phase's
additions are included. Rewritten tests keep their place in the count; no test is deleted,
weakened or newly ignored, and any renamed or removed test is listed and audited in the phase's
verification note.

Codex works offline without git writes; pre-warm the cargo cache. Tests that build real files use
temporary folders; no test reads `output/`.

### Phase 1: links that differ in letter case after the host are different articles (UK1-UK8)

**Dropped 2026-12-22 (decision 5); not implemented on `main`. Kept as the design if revisited.**

Precondition (UK8): commit only when the Orchestrator can advance the morning branch to this
commit in the same step (open question 1). Implementation and review can happen before that.

Tests (each must fail before the fix unless marked):

- `intake_key_keeps_path_and_query_case` (engine, `archive_url.rs`): the review's
  `/read?id=AbC` and `/read?id=abc`, and `/Article` and `/article`, give different keys.
- `intake_key_table` (engine): one table, each row a pair and whether the keys are equal: host
  case and scheme case (equal; passes before), trailing slash without a query (equal; passes
  before), trailing slash before a query (different; passes before), default port (equal; fails
  before), fragment only (equal; fails before), `http` against `https` (different; passes before),
  `%2F` against `%2f` (different; fails before), whitespace around the link (equal; passes before).
- `unparseable_intake_key_keeps_the_old_fallback` (engine). Passes before; pins UK2.
- `intake_merges_imply_a_shared_archive_key` (engine): over every pair of a fixed list of about 20
  links covering the rows above, equal intake keys imply archive keys equal or differing only by
  the trailing `/` of a query-less path (UK4). Fails before on the case pairs.
- `filter_unseen_uses_same_normalization_as_reducer` (engine, `brave_seen_set.rs:147-157`),
  **rewritten, not deleted**: host case and trailing slash still match; a path-case variant is now
  unseen. The new half fails before.
- `brave_filter_keeps_case_distinct_query_ids` (engine): marking `/read?id=abc` leaves
  `/read?id=AbC` unseen.
- `legacy_lowercased_entry_matches_only_its_spelling` (engine): a history holding the old spelling
  of `https://example.com/read?id=abc` filters that link and lets `.../read?id=AbC` through
  (pins UK5: no migration, no dual lookup).
- `forget_url_also_removes_the_legacy_spelling` (engine): a history holding the old spelling of a
  link with capitals forgets it. Passes before (the old rule is the legacy spelling); it fails if
  the new `forget_url` drops the legacy half (UK6).
- `case_distinct_links_are_both_enqueued` (core, beside `crates/harvester_core/tests/brave_integration.rs`):
  one `SourcePollCompleted` with both review links enqueues two downloads, for a Brave and an RSS
  source.
- `restored_job_blocks_only_its_own_spelling` (core): after `RestoreCompletedJobs` with
  `https://example.com/Article`, a poll offering `/Article` and `/article` enqueues only
  `/article`.
- `pending_intake_keeps_case_distinct_links` (core): add, restore (`RestorePendingIntake`),
  saved-list dedup (`PersistenceSnapshot::capture`), removal and reingest keep `/Read?id=AbC` and
  `/read?id=abc` apart and still merge `https://EXAMPLE.com/x/` with `https://example.com/x`.
- `snapshot_saves_never_started_downloads_as_pending_intake` (core, `update/mod.rs:839-924`),
  **rewritten, not deleted**: its pending link becomes `https://EXAMPLE.com/other/` (host case and
  trailing slash, still merged); a second assertion adds a path-case variant and expects it kept.
- Unchanged and passing: `stop_cancellations_do_not_resave_pending_downloads`, the Brave seen-set
  tests in `harvester_io` and `harvester_batch/tests/replay_bench.rs` (all lowercase links). If
  any other test turns out to rely on path case collapsing, it is rewritten the same way and
  listed in the verification note.

Planted faults (each must fail the named tests, then be reverted): (1) lowercase the query again;
the query half of `intake_key_keeps_path_and_query_case` and `brave_filter_keeps_case_distinct_query_ids`
fail. (2) Drop the trailing-slash rule; the trailing-slash row and the rewritten
`filter_unseen...` test fail. (3) Give `BraveSeenSet` its own copy of the old rule while the
reducer uses the new one; the rewritten `filter_unseen...` test fails. (4) Keep the fragment; the
fragment row fails. (5) Restore pending intake through the old rule; `pending_intake_keeps_case_distinct_links`
fails.

Docs: `docs/Architecture.md` (a short paragraph on intake identity next to the Brave paragraph at
`:110-115`, and "normalized URL" at `:1007-1008` named as the intake key);
`docs/FutureIdeas.md:1771` (the intake key now derives from the archive key; only the Brave
history persists it); `docs/EngineeringDiary.md` (bug fix, per its "How to use"); DecisionLog
entry for Phase 1 once approved. README: no change (it does not describe intake dedup).
`docs/CorpusFormat.md`: no change. `docs/SourceReview.md`: delete only if Phase 2 has landed.

Timing tests: not on their measured path (setup only); the quiet-window run before the commit is
still required.

Desktop IPC: schema 22 unchanged; no IPC probe.

External testing: none practical. After the release, the poll summary's Brave "dedup-filtered"
counts may dip for a few days as old lowercased history entries stop matching; that is the
expected transition (UK5), not a fault.

Release note for the Orchestrator: **not safe in either order.** An older build restoring
pending intake written by this phase can drop one of two case-distinct links for good (verified
facts). Advance the morning branch to this commit in the same step as the commit, before the
desktop or a plain batch from `main` runs it, and never move the morning branch back below it.
Until both builds have the new rule, Brave history entries are also written in two spellings, so a
link with capitals can be offered once more; nothing already downloaded is downloaded again.

### Phase 2: a manual exclusion lasts until the checkpoint moves (EX1-EX12)

Tests (each must fail before the fix unless marked). Core tests use the reducer only; I/O tests
use temporary files; batch tests use `archive_out_contract.rs` and its fixtures or the runner's
CLI tests.

Desktop (core, beside `archive_signal_selection_tests.rs`):

- `failed_checkpoint_export_keeps_exclusions`: toggle, submit with "set checkpoint",
  `ArchiveExportFailed`; the exclusion is still there, no persist effect at submit, and a second
  submit's `ArchiveRequested` still leaves the excluded story out (the finding's retry).
- `failed_checkpoint_save_keeps_exclusions`: export completes, `BriefingCheckpointSaveFailed`;
  the exclusion stays and applies.
- `checkpoint_export_ends_exclusions_once_its_checkpoint_is_saved`: no change at submit or
  completion; on `BriefingCheckpointSaveSucceeded` the exclusion ends, one persist effect carries
  the empty set, and a log line is written. Also for `BriefingCheckpointSaveRecovered`.
- `full_mode_checkpoint_export_ends_exclusions`: the same with `use_signal_candidates: false`.
- `exclusion_added_during_an_export_ends_with_it`: two cases, a toggle after submit and a toggle
  after `ArchiveExportCompleted` but before the save reply (when the optimistic checkpoint already
  shows the new value, `archive.rs:575-588`); both end on save success.
- `exclusion_removed_during_an_export_stays_removed`. Passes before.
- `exclusion_added_after_the_move_survives_it`: toggle after save success; it stays through a
  later failed export.
- `export_without_checkpoint_keeps_exclusions`. Passes before.
- `manual_checkpoint_set_ends_exclusions_once_saved` and `failed_manual_checkpoint_set_keeps_exclusions`
  (the second passes before).
- `superseded_checkpoint_save_still_ends_exclusions`: save A starts, save B starts (superseding A
  for the UI), A succeeds, B fails; the exclusion ends at A's value, and the UI tracking behaves
  as today.
- `checkpoint_save_replies_apply_in_write_order`: A and B both succeed with B written later but
  B's reply arriving first; the reference ends at B's value and an exclusion toggled under B
  survives A's late reply.
- Rewritten, not deleted: `archive_dialog_submit_uses_pinned_signal_candidate_snapshot_and_clears_overrides`
  becomes `..._and_keeps_exclusions_until_the_checkpoint_is_saved` (the pin assertion unchanged;
  the clearing assertions move to after the save);
  `archive_dialog_checkpoint_submit_skips_override_persist_when_overrides_already_empty` becomes
  `checkpoint_move_skips_override_persist_when_nothing_ends`;
  `fresh_window_after_checkpoint_archive_reads_zero_then_grows` asserts the empty set and its
  persist after `BriefingCheckpointSaveSucceeded` instead of after submit.

Loading and the reference (core unless marked):

- `checkpoint_moved_while_closed_ends_exclusions_at_load`: an exclusion recorded at S, a loaded
  checkpoint U ≠ S; it ends at load and the set is persisted. Also U = "no checkpoint" and a
  loaded checkpoint earlier than S (the backstop for an older CLI).
- `exclusion_recorded_under_no_checkpoint_survives_a_missing_checkpoint`: recorded while no
  checkpoint existed, it still applies when `BriefingCheckpointMissing` arrives at the next start
  and ends once a checkpoint is set ("no checkpoint" is a value, not "unknown").
- `unassigned_exclusion_belongs_to_the_loaded_checkpoint`: loads unassigned, is assigned S on the
  checkpoint reply (persisted), applies, and ends on the next move.
- `exclusions_and_checkpoint_load_in_either_order`: an unassigned exclusion and checkpoint S, then
  an acknowledged move to U, in each order of the exclusion load and the checkpoint reply,
  including the exclusion load arriving after the move. Required: the same final reducer state and
  the same final persisted contents (the last persist effect's set) in every order. The effects
  may differ: loading first gives an assignment write and then a removal write; loading after the
  move gives only the removal write (EX7).
- `unreadable_or_malformed_checkpoint_ends_nothing`: `BriefingCheckpointLoadFailed` and
  `BriefingCheckpointMalformed` assign and end nothing; a toggle then is unassigned.
- `invalid_checkpoint_date_ends_no_exclusion` (I/O to reducer, `harvester_io`): a checkpoint file
  with `since_utc: Some("not-a-timestamp")` and one portfolio record, read through
  `load_checkpoint_record` and reduced as the dispatch would send it; an exclusion recorded at S
  is kept and nothing is persisted, and the portfolio record still reaches the state. The existing
  `checkpoint_invalid_timestamp_returns_none` (`persistence.rs:1369-1388`) keeps its assertions
  and gains one for the invalid-date flag.
- `later_load_reply_does_not_change_the_reference`.
- `submit_time_override_fingerprint_is_unchanged`: the dialog pin's fingerprint for the same live
  set matches today's value. Passes before; pins EX9.
- Adapted to the new message payload, assertions unchanged: `signal_candidate_overrides_loaded_sets_exclusions`
  (`signal_candidate_tests.rs:738`), `exclusions_survive_scoring_session_changes`
  (`update/tests/mod.rs:97`), the multi-morning test that loads `fixture.exclusions`
  (`morning_archive_tests.rs:2527`, `:2623-2633`).

Morning (core, `morning_archive_tests.rs`):

- `morning_preparation_keeps_exclusions_until_publication_completes`: no change when preparation
  starts (today it clears there).
- `morning_publication_failure_keeps_exclusions`, `interrupted_morning_keeps_exclusions` and
  `zero_document_morning_keeps_exclusions` (prepared with zero documents, `nothing_new`).
- `gate_blocked_morning_keeps_exclusions`. Passes before.
- `morning_completion_ends_exclusions_after_the_record_write`, and with a failed completion write
  (`checkpoint_not_saved`) the exclusion is kept.
- `startup_reconciliation_ends_exclusions_of_the_published_window`: a pending publication whose
  bound matches the target; the exclusion ends when the startup write succeeds; with a mismatched
  intent, or a failed startup write, it is kept.
- `morning_compares_with_the_checkpoint_not_its_window_start`: record window start W earlier than
  the checkpoint S; an exclusion recorded at S applies during the run and ends at completion.

Writer, store and host (I/O):

- `override_writes_land_in_order`: the ordered writer with a test hook that delays the first
  write; two writes (an assignment, then a removal) leave the file with the second set.
- `override_flush_waits_for_the_last_write`: flush returns only after a delayed write has landed.
- `failed_override_write_is_reported_and_rewritten_with_the_next_change` (I/O and core): a write
  to a path that cannot be written replies with the failure; the next reducer change emits the
  full current set again; a log line names the path.
- `overrides_round_trip_keeps_windows` (`signal_candidate_overrides_store.rs`): unassigned,
  assigned to no checkpoint and assigned to a sub-second instant all round-trip distinctly.
- `file_without_windows_loads_unassigned`: a file written by `814f609` loads every key, each
  unassigned. New assertion (the window does not exist before).
- `older_reader_ignores_the_window_field`: a test-local copy of the version-1 structs exactly as
  at `814f609` reads a new file and yields every key (EX8). Passes against today's structs by
  construction; it guards the field from becoming required.
- `hydrate_state_from_disk_reduces_exclusions_before_startup_replies` (`host_bootstrap.rs:929-976`):
  adapted to the payload; still pins the order.

CLI (batch runner tests, beside `crates/harvester_batch/src/runner/tests.rs:1290-1360`):

- `cli_checkpoint_change_ends_exclusions_in_the_same_command`: for `--set-checkpoint`,
  `--set-checkpoint-now` and `--clear-checkpoint`, an exclusion file holding one entry recorded at
  the old value and one recorded at the new value; after the command the file holds only the
  second, and the test-local version-1 reader (above) reads no ended key from it.
- `cli_same_checkpoint_keeps_the_exclusion_file`: setting the value it already has leaves the file
  byte-identical. Passes before.
- `cli_exclusion_write_failure_still_exits_0_and_says_so`: the checkpoint is written, stderr names
  the exclusion file.

Batch contract (`crates/harvester_batch/tests/archive_out_contract.rs`, writing
`.signal_candidate_overrides.ron` into the fixture's output folder before the run and reading it
after the process has exited):

- `failed_morning_export_keeps_the_exclusion_file`: mode `export-failure` (as in
  `worker_failure_is_export_failed_without_advancing_the_checkpoint`, `:1005-1019`); the entry is
  still in the file.
- `published_morning_ends_the_exclusion_file_entry`: mode `normal`; the file has no entries.
  Also mode `drop-success` (lost reply, as at `:1442-1453`).
- `batch_exit_drains_the_final_override_write`: a new fixture mode that delays the exclusion
  writer (through the same test hook) after a normal publication; the run exits only after the
  write, and the file read after exit has no entries.
- `completion_write_failure_keeps_the_exclusion_until_the_next_run_reconciles`: mode
  `completion-record-failure` (`:982-1003`) keeps the entry; a following run that reconciles the
  intent ends it. Also through `crash-ReplacedTarget` followed by a confirmed `nothing_new` run, as
  in `:700-738`, which isolates reconciliation from a new publication.
- `excluded_story_stays_out_of_the_retry`: first a control fixture run in mode `normal` without an
  exclusion proves the story is selected and published, and gives its signal key (read from the
  run's saved signal results; the canned provider derives `replay-event-{hash:08x}` and the score
  from the URL, so the key is not assumed). Then a fresh fixture with an exclusion for that key:
  run 1 in mode `export-failure`; remove the directory the mode created at the target
  (`archive_out_support/mod.rs:720-727`); run 2 in mode `normal`. Run 2's archive does not contain
  the story, and the exclusion file still holds the entry if no checkpoint move happened (for a
  single-article fixture, run 2 ends `nothing_new`). If the fixture article's hash gives a score
  below the selection threshold, the fixture adds or picks an article that is selected; the
  control run checks this.

Planted faults (each must fail the named tests, then be reverted): (1) restore clearing at submit;
`failed_checkpoint_export_keeps_exclusions` and the batch export-failure test fail. (2) End
exclusions on `ArchiveExportCompleted` instead of on the save reply;
`failed_checkpoint_save_keeps_exclusions` fails. (3) Record toggles with the in-memory
`briefing_since_utc` instead of the durable reference; the case of
`exclusion_added_during_an_export_ends_with_it` that toggles after `ArchiveExportCompleted` and
before the save reply fails deterministically. (4) Use the morning's `briefing_since_utc` as its
reference; `morning_compares_with_the_checkpoint_not_its_window_start` fails. (5) Skip the move on
the startup write; the reconciliation tests fail. (6) Keep ended entries in the file and only
ignore them; `published_morning_ends_the_exclusion_file_entry` fails. (7) Assign unassigned
entries the current value instead of the first-loaded one;
`exclusions_and_checkpoint_load_in_either_order` fails. (8) Let the desktop's failed load count as
"no checkpoint"; `unreadable_or_malformed_checkpoint_ends_nothing` fails. (9) Treat an invalid
date as "no checkpoint"; `invalid_checkpoint_date_ends_no_exclusion` fails. (10) Ignore
superseded save replies, or apply replies in arrival order; `superseded_checkpoint_save_still_ends_exclusions`
or `checkpoint_save_replies_apply_in_write_order` fails. (11) Write each persist on its own thread
again, or skip the flush; `override_writes_land_in_order` or `batch_exit_drains_the_final_override_write`
fails. (12) Leave the exclusion file alone in the CLI command;
`cli_checkpoint_change_ends_exclusions_in_the_same_command` fails.

Docs: `docs/Architecture.md` (`:757-758` "cleared by a checkpoint export" replaced by the lifetime
rule; `:361-365` the `begin_export` sentence replaced: a failed publication and `nothing_new` keep
exclusions; a short description of the file's optional `window` field, the ordered writer and the
older-build behaviour; the CLI checkpoint commands also end exclusions, next to `:272-277`);
`README.md` (one sentence near the checkpoint commands, `:214-218`: moving the checkpoint, by an
export, the desktop or these commands, ends manual exclusions made before the move);
`docs/EngineeringDiary.md` (bug fix); DecisionLog entry for Phase 2 once approved.
`docs/CorpusFormat.md`: no change (the file is internal state under `.*.ron`).
`docs/visual_design/VisualDesignSpec.md`: no change (no UI change). `docs/SourceReview.md`:
delete if Phase 1 has landed.

Timing tests: not on their measured path (the setup reduces checkpoint messages with an empty
set); the quiet-window run before the commit is still required.

Desktop IPC: schema 22 unchanged (EX9); the new and changed messages and effects are internal to
the reducer and I/O. No IPC probe. If an implementation finds it must add a snapshot field, that
is schema 23 and the probe, and it stops to ask first.

External testing recommended (light, Lars, after the commit): exclude a story in the desktop, run
Archive with "set checkpoint", and see the "Excluded" mark disappear only after the export has
finished; exclude another story and restart the desktop, and see it still excluded. A failed export
cannot be produced from outside without code.

Release note for the Orchestrator: safe in either order. An older morning build reads the new
file, ignores the field, applies every entry (all live, because every move path including the CLI
removes ended ones) and clears them all at its own submit, as it does today. Advancing the morning
branch past this phase brings the new lifetime to mornings. (The standing rule from
Plan.HonestOutcomes stands: never move the morning branch back below its Phase 5.)

#### 2026-12-22 implementation note

Phase 2 was implemented first against `814f609`. The retry test reads the
excluded key from a control run and keeps a second story eligible so the
first attempt reaches the injected write failure. A separate single-story
run checks `nothing_new`. The CLI tests fix the clock for SetNow. The store
remains version 1 and desktop IPC remains 22.

**2026-12-22 verification note.** Implemented by Codex GPT-6.3-Astra; reviewed by a separate Claude
Opus 5.5 agent: approve after fixes. It traced every checkpoint-moving path and found none that ends
an exclusion before the move is saved or lets one outlive a saved move, and no way for the lagging
morning build to apply an ended exclusion apart from the close-timing limit now under Unknowns.
Fixes applied by the primary: the approved Decision Log entry; a reducer test for the stale-file
rewrite after a failed exclusion write
(`failed_override_write_is_rewritten_by_a_checkpoint_save_that_ends_nothing`, which fails when the
stale check is removed); an unreadable window date now leaves only that entry unassigned instead of
discarding the whole file (`unreadable_window_date_leaves_only_that_entry_unassigned`); the
either-order load test now also covers the load between the checkpoint edit and its save reply. On
the final tree: `cargo test --workspace` without the seven timing tests, 1,955 passed, 0 failed,
1 ignored; both clippy checks (incl. `-p harvester_ui`), `cargo fmt --check` and `git diff --check`
clean. Timing tests, run once when the machine had been quiet for a minute (15:07:56, CPU 9 %):
`cargo test -p harvester_ui_bridge` 15:07-15:08, all six `host_drain_cost` tests and
`driver_flushes_the_trailing_snapshot_without_another_message` passed; no budget changed, no rerun.
Desktop IPC schema stays 22. **Phase 2 is fully green.**

## Resource needs

- Each phase: a build slot with `-j 2`, one full workspace test run before its commit without
  the seven timing tests, and those seven in a quiet window.
- Phase 1's commit waits for an Orchestrator step that advances the morning branch with it (UK8).
- No network, API keys, launchers, live model or GPU. No phase touches
  `C:\Users\larsp\src\harvester-morning`.
- No desktop format change in either phase, so no IPC probe.

## Unknowns (stated, not resolved here)

- How often real Brave results differ from an earlier result only in letter case, and how many
  per-poll slots the transition (UK5) will take. The Brave poll stats in the logs could tell
  after release; not scanned for this plan.
- How often near-identical case variants of one page (same article, different dynamic parts)
  will now both be downloaded and paid for; identical clean text costs nothing extra. The brief
  judged it rare because a site usually links one spelling.
- Accepted risk: a replayed, unconfirmed morning span can include a story whose exclusion ended
  at the previous publication (see "Settled by Claude"). Revisit if excluded stories show up in
  replays.
- A persistently failing exclusion write in a batch leaves ended entries in the file until the
  next start of a build with this phase; an older build starting first would apply them. Logged;
  no realistic cause known besides a read-only or full disk, which would break other saves too.
- The UI review (`docs/UIReview.md`, item 1) notes that the exclusion button promises more than a
  full-mode export honors. Unchanged here.

- **Closing the desktop right after a checkpoint export (Phase 2 review, 2026-12-22).** The close
  flush runs once when the window is asked to close. If the checkpoint save reply arrives after it,
  the exclusion write that ends the old window can be lost. The next start of a new build removes
  those entries, but a lagging morning build running first would apply them for one run. Same limit
  as results and runtime state; the window is very small. Accepted.

## Out of scope

- The UI review and any desktop wording.
- Migrating the Brave history; changing `archive_url_key`; stripping tracking parameters
  (`docs/FutureIdeas.md:1754-1771`).
- Tying exclusions to the per-target morning window start or to portfolio confirmation (see the
  accepted risk above).
- Repairing `%`-escape case differences at intake.
- Code that protects pending intake from an older build (UK8 makes it a release step instead,
  unless open question 1 is answered otherwise).

## Coupled documents

`docs/Architecture.md`, `README.md` (Phase 2 only), `docs/EngineeringDiary.md`,
`docs/DecisionLog.md` (one entry per phase, approved when the phase starts), `docs/FutureIdeas.md`
(Phase 1 note), `docs/SourceReview.md` (deleted by the second phase to land). Not affected:
`docs/CorpusFormat.md`, `docs/ArchiveExportFormat.md` (no result-line or archive change),
`docs/visual_design/VisualDesignSpec.md`, the launch scripts.

## Open questions

1. **When can Phase 1 reach the morning run?** Phase 1 is safe only if the morning branch takes
   it at the same time as the desktop (UK8): an older morning build can drop one of two
   case-distinct pending links for good. The morning branch is at `3b6f79b` and must first take
   Plan.HonestOutcomes Phases 4 and 5, which wait for the external AI_portfolio check. Options:
   (a) implement and review Phase 1 now, but commit it only when the Orchestrator can advance the
   morning branch with it in the same step; land Phase 2 first meanwhile. (b) Commit now and add
   transitional code: case variants that collide under the old rule are kept in a separate file
   an older build never touches, removed again once the morning branch has caught up. (c) Commit
   now and accept that a rare case-colliding pending pair can lose one link while the branches
   differ. **Recommendation: (a).** It needs no throwaway code and loses nothing; the cost is only
   that Phase 1 waits for a release that is already pending. **Settled: (a)** (Lars, 2026-12-22: "You decide"; see Decisions from Lars, item 4).

## Revision log

- **Revision 1 (2026-12-22):** first draft, from the design brief including its blindspot-pass
  section (option A for exclusion lifetime; intake follows the archive key except a trailing
  slash). Corrections to the brief found while verifying: a second test relies on path case
  collapsing (`snapshot_saves_never_started_downloads_as_pending_intake`); three tests, not one,
  choose submit as the reset point; the morning's `briefing_since_utc` is its window start, so the
  exclusion reference must be the stored checkpoint; a failed desktop checkpoint load is reduced as
  an empty checkpoint and must not end exclusions; old intake kept fragments and default ports,
  which the new key merges; the benchmark-only `forget_url` needs the legacy spelling; the store
  must not bump its version, because older builds discard other versions.
- **Revision 2 (2026-12-22):** applies the Codex review (seven issues, three recommendations) and
  the coordinator's answer to revision 1's open question.
  1. Older builds restoring pending intake drop one of two case-distinct links: new verified fact,
     UK8 release precondition, corrected release note ("not safe in either order"), planted fault
     5, and a new open question on timing (recommendation: commit Phase 1 only with the morning
     branch advance).
  2. Exclusion writes become ordered and drained, with failures reported to the reducer (EX11);
     tests for delayed writes, flush and an immediate batch exit; planted fault 11.
  3. CLI checkpoint commands end exclusions themselves under the output lock, with a shared pure
     function; tested with the version-1 reader after a CLI change; planted fault 12.
  4. A decodable checkpoint with an invalid date is flagged and treated as unknown; I/O-to-reducer
     test; planted fault 9.
  5. Checkpoint moves apply in write order, including superseded saves, through a write sequence
     taken under the checkpoint lock (EX12); the former "Unknowns" entry is removed; two tests and
     planted fault 10.
  6. The either-order test requires the same final state and persisted contents, not the same
     writes.
  7. The batch retry test removes the injected target directory before run 2, derives the signal
     key from a control run instead of assuming the cached key, and checks the story would
     otherwise be selected.
  Recommendations: planted fault 3 toggles between `ArchiveExportCompleted` and the save reply;
  the second phase's count includes the first phase's additions; no further documents or schema
  changes. Revision 1's open question (replayed spans) is settled by Claude as an accepted risk,
  listed under "Settled by Claude" and "Unknowns". Decision Log drafts shortened.
- **2026-12-22:** Phase 1 dropped by Lars (decision 5) after implementation and review; finding
  12 recorded as an accepted risk. `docs/SourceReview.md` deleted: all twelve findings are handled
  (1-2 Plan.DataLossGuards, 3, 4 and 6 Plan.SilentWorkLoss, 5, 7, 8 and 11 Plan.FalseSuccess, 9
  Plan.HonestOutcomes, 10 Phase 2 here, 12 accepted).
