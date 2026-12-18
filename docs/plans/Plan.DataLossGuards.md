# Plan: data-loss guards (unreadable runtime state; unconfirmed morning archive)

Written 2026-12-13 from the design brief "two data-loss paths" (main at `3b6f79b`) and its
blindspot-pass answers of the same day. The source is `docs/SourceReview.md` findings 1 and 2.
That is Lars's untracked file: it is cited, never edited or committed.

Revised the same day after the Codex review. All nine issues and all advisory recommendations
are applied. The Orchestrator's answers to the first version's open questions are folded in:

- Q5 is decided: there is no stand-in reason. The morning-batch gating moves into the
  needs-Lars Phase 6.
- Q1-Q4 and Q6-Q10 are recorded as settled.

Planning only. Each phase, each Codex round and each build needs its own go from the
Orchestrator. No phase assumes a build slot. A full workspace test run (`cargo test --workspace`)
needs a quiet window from the Orchestrator. Changes stay uncommitted unless committing is
authorized.

Terms:

- **runtime state**: `<output>/.harvester_state.ron`, holding completed-job history, pending
  intake, view settings and geometry.
- **the checkpoint**: `<output>/.briefing_checkpoint.ron`, holding the desktop `since_utc` plus
  the per-target portfolio records.
- **the target**: the morning `--archive-out` file.
- **the sidecar**: AI_portfolio's `<target>.processed`.
- **a kept copy**: `<stem>-unprocessed-<stamp>.md`.
- **R, L, P**: in a record, R is the window start, L the last published `window_until_utc`, and P
  the publication intent.
- **a no-save session**: a session whose runtime state could not be read, or could not be
  recovered, at startup.

## Goal

Make two data-loss paths impossible by construction, not merely unlikely.

1. **Runtime state erased after a startup read error.** Every loader fails open to "empty", every
   save is a full snapshot from memory, and nothing records that memory was never hydrated. A file
   that is briefly unreadable at startup, for example because an outside program holds it
   exclusively, is later overwritten with an empty history and an empty pending list.
2. **An unconfirmed morning archive replaced without a kept copy.** One record field carries both
   "window start" (which may be seeded from the desktop checkpoint) and "consumer confirmed"
   (which needs sidecar evidence). A seeded start at or after the old archive's
   `window_until_utc` produces `Replace`, and publication then makes no kept copy. A malformed
   checkpoint reaches the same state by dropping every portfolio record.

Why now (S1): the morning run has been active since 2026-11-27, so (2) is a live risk. Article
pruning (`docs/plans/Draft.ArticlePruning.md`, "Job records keep packed URLs from being fetched
again" and its dedupe facts) will make the completed-job history the only guard against
re-fetching packed articles. After pruning, the history cannot be rebuilt from article
frontmatter, because the frontmatter is packed away. That raises the value of (1) and of the
optional last-good copy.

## Settled inputs (decisions; not reopened here)

Decided by the Orchestrator under Lars's delegation:

- **D1** Unreadable runtime state at startup: the session runs but never saves runtime state, and
  shows a visible notice. The notice text and the cost are stated below ("Notice text", "What a
  no-save session costs").
- **D2** `Replace` can be constructed only from sidecar (consumer) evidence. Every other case keeps
  the old archive aside. This restores DecisionLog 2026-11-27 "The morning feed has its own
  starting mark" ("only moves forward, and only when the portfolio step has confirmed an archive
  as processed"). The contradicting text is in `docs/plans/Plan.MorningBatchRun.md`, "Resolution"
  steps 3 and 5: the seed from the desktop checkpoint, and "Replace when R >= window_until_utc".
  A dated correction note is appended to that plan; its history is not rewritten.
- **D3** A malformed checkpoint must not silently drop portfolio records.
- **D4** Loaders return a typed outcome. Only a state that was actually read, or is genuinely
  missing, can produce a writer. Other fail-open loaders are listed, not fixed, unless the same
  type covers them for free.
- **D5** Each path gets a failing test first, seen failing before the fix. Each fix also gets
  planted-fault checks, each caught by its own named assertion.
- **D6** A last-good copy of runtime state is a new kind of kept file. It needs Lars. It is a
  separate, optional, last phase, and nothing else depends on it.
- **D7** Requirements text lands in the same commit as the code, with one testable promise per
  requirement.
- **D8** Plans, Codex rounds and builds each need a separate go. A full workspace test run needs a
  quiet window.
- **D9** Existing portfolio records count as unconfirmed once, as a one-time migration. The first
  morning publication under the new rule keeps the old archive aside. After that, confirmation
  comes from the sidecar as normal. **This makes exactly one extra `archive-unprocessed-<stamp>.md`
  per existing target, on purpose.**
- **D10** A morning batch with unreadable runtime state does not publish and ends as a failed
  cycle with a new reason value, `runtime_state_unreadable`, added to the reason table of
  `docs/ArchiveExportFormat.md`. **That needs Lars's own word**, because the result line is a
  format shared by two repos. It is Phase 6.
- **D11** Where it conflicts with D1's wording, D11 wins. A **parse** error stays on Lars's
  2026-10-01 path, and only an **I/O read failure** is "unreadable". The boundary is this
  DecisionLog entry, quoted:

  > **2026-10-01 - Runtime-state recovery keeps additional verified backups and continues
  > saving.** Decision: A restored state differing from the original pre-slim backup gets a
  > unique dated verified backup; an unparseable active file gets a dated verified backup before
  > default runtime state replaces it. Neither case permanently disables saving.

  So the load outcome is `Missing | Loaded | RecoveredAfterVerifiedBackup | Unreadable` (names
  indicative), and only `Unreadable` withholds the writer. A parse error whose backup cannot be
  verified is not a load outcome. It is a separate recovery failure (see "Recovery failure"),
  which also withholds the writer. The existing notice "`<reason>` preserved in `<backup>`;
  runtime saving continues." stays true, because it is shown only on the parse path.
- **D12** The `morning` branch and `C:\Users\larsp\src\harvester-morning` are Lars's alone. No agent
  step touches either. Until Lars advances `morning`, the morning run keeps its current behaviour,
  including both bugs. See "What Lars does to reach the morning run, in order".
- **Q5 (Orchestrator, 2026-12-13): no stand-in reason.** The morning-batch part of the no-save
  gating ships only with Phase 6, after Lars's word. Phases 1-3, the desktop gating, and the
  plain-batch and import gating go ahead without it. Until then, a morning run with unreadable
  runtime state keeps Phase 3's protection (it never saves runtime state), and its result reason
  is unchanged. What it then does, reports and costs is stated in "The morning run with
  unreadable runtime state before Phase 6".

Repository constraints that also bind:

- input -> action -> reducer -> state -> render, with pure reducers;
- `engine_logging`, with path and operation context;
- the archive export is a versioned contract (DecisionLog 2026-09-19);
- the checkpoint keeps older builds working (fields are only added);
- runtime-state saves are reducer-emitted (DecisionLog 2026-09-18; Architecture "Runtime-state
  persistence is a reducer-emitted `PersistRuntimeState` effect");
- `CORPUS_SCHEMA_VERSION` is bumped only when compatibility changes;
- agents never touch keys, launchers or `--use-stored-keys`.

## Settled by Claude (cheap to change; the Orchestrator agreed)

From the brief:

- **S1** Phase order: (b) first, then (a), then the optional last-good phase. The pruning note is
  under "Goal".
- **S2** The blacklist (`.domain_blacklist.ron`) joins the guard:
  - an I/O read failure withholds its writer;
  - a parse error gets a verified backup, and saving then continues;
  - a parse error whose backup fails is a recovery failure and withholds the writer.
- **S3** One hydration read yields one snapshot, and only that snapshot can construct the
  writer(s). Partial reads are tested. Import mode is covered by the same rule.
- **S4** Consumer confirmation is stored in the record only from a valid sidecar read, and is
  carried across runs. A later `until_utc: null` sidecar does not remove it. The seeded window
  start lives in its own field and never authorizes `Replace`.
- **S5** Mixed builds. The morning build (the older `morning` branch) and main share the
  checkpoint. A save by an older build drops unknown fields, so it must degrade to
  "unconfirmed", never to "confirmed". This is tested at the serialization level.
- **S6** The desktop archive dialog reads the portfolio record. It is among the touched files and
  tests.
- **S7** Cross-repo note to the AI_portfolio lane (below). The Orchestrator checks with that lane
  before the archive-confirmation change reaches `morning`. No cleanup rule is invented here.
- **S8** A no-save session states its full cost. Run is off in a no-save desktop session.

From the first version's open questions:

- **Q1 Retry policy:** 3 attempts, 250 ms and then 1 s apart, only for I/O errors other than
  NotFound. The worst-case startup delay is about 1.25 s.
- **Q2 Scope:** "never save" covers runtime state, plus the blacklist when its own read fails.
  The seen-sets, result caches, link store, checkpoint and overrides keep saving.
- **Q3 Gating:** a no-save desktop session turns off Run, Resume, Add URLs (including Ctrl+L) and
  Archive.
- **Q4 Malformed checkpoint in the morning:** the morning run stops with the existing
  `record_unreadable`, and the file is left untouched.
- **Q6** After the desktop moves a damaged checkpoint aside, the morning target starts again
  under the existing seed rule. Accepted.
- **Q7** Sidecar evidence is accepted only when it is not later than L (when L exists).
- **Q8** The desktop's pre-window geometry read is folded into the single startup read where the
  host order allows.
- **Q9** `persist_brave_metadata`'s fail-open read-modify-write is listed only.
- **Q10** Desktop IPC moves to 21.

## Unknowns (labelled; this plan does not resolve them)

- **U1: how often an outside process holds the state file exclusively.** The shared
  `.harvester.lock` (`run_lock.rs`) already stops desktop and batch from colliding, and Rust std
  opens files with full sharing, so it takes an outside exclusive opener (antivirus, backup/sync,
  indexer, editor). How often that happens is **unknown**. The retry policy is a guess sized for
  short scans, not a measurement. The per-attempt log line will provide data.
- **U2: whether a tool exists to rebuild completed-job history from article frontmatter.**
  `CorpusScanIndex::fetch_times` recovers fetch times only, and no full rebuild tool was found.
  This plan does not build one. After pruning, a rebuild is impossible for packed articles (S1).
  This is **unknown**.
- **U3: whether Lars's real morning target already has a portfolio record.** The record lives in
  the morning setup, which agents may not read. Lars checks it himself (step 2 of "What Lars
  does"). The answer decides whether D9's extra kept copy happens on his first morning (record
  present) or the target seeds fresh (no record). It is **unknown** to agents.

## Verified facts (2026-12-13, read from `3b6f79b`)

**Runtime-state loading and saving:**

- `load_runtime_hydration` (`crates/harvester_io/src/persistence.rs`) runs the migration, logs
  its error, and continues.
- `runtime_settings` maps any read or parse error to defaults. `load_completed_jobs` and
  `load_pending_intake` return empty `Vec`s on every non-NotFound error.
- `hydrate_state_from_disk` (`host_bootstrap.rs`) reads the file four times: migration, settings,
  jobs, and pending intake (the last outside the `RUNTIME_IO` lock).
- With default settings and empty jobs, hydration marks fetch-time recovery as done and sets
  `recovery_needs_persist`. `Msg::FetchTimeRecoveryCompleted` then emits `PersistRuntimeState`.
- The persistence worker (`persistence_worker.rs`) saves runtime state through
  `persist_snapshot_with_notices`. That function re-reads settings from disk, migrates when
  `links_in_store` is false, and then writes the reducer's jobs and pending list. The same flush
  writes the blacklist from the snapshot.
- While the file stays unreadable, the migration read fails and nothing is published. Once it is
  readable again, the writer publishes the empty lists.

**Migration is a writer:**

- `migrate_runtime_state` is exported from `harvester_io` (`lib.rs`). `migrate_with_notices`
  publishes link files, then replaces the active state file by rename.
- `PersistedJob.links` is `skip_serializing`. A normal save therefore drops any legacy links that
  migration has not yet moved to the link store.

**Other writers and their order:**

- `persist_desktop_window_size_with_notices` reads with `unwrap_or_default` for both content and
  parse, then writes the full state. Only the migration read before it shields it.
- The desktop host (`crates/harvester_ui/src/host.rs`, `prepare_state`) builds the effect runner
  and its `PersistenceWorker` **before** hydration. The batch (`runner/bootstrap.rs`,
  `prepare_runtime`) hydrates first, then builds the runner. The batch's final save
  (`runner.rs`, `persist_cycle_state`) writes runtime state and the blacklist directly.
- Import mode (`crates/harvester_batch/src/import_mode.rs`):
  - runs an un-hydrated `AppState` beside a full-snapshot `PersistenceWorker`;
  - persists startup recovery through a reducer effect built from a separately hydrated state,
    before the import (Architecture: "Import services recovery through the same reducer/effect
    path before processing arrivals");
  - then writes the merged jobs from the host with `persist_completed_jobs`.

  It is safe today only because import completion emits no `PersistRuntimeState`.

**Startup readiness:**

- `Msg::StartupHydrationRequested` resets every startup input to pending.
- `Msg::RestoreCompletedJobs` settles the article window: `Empty` for no jobs, or `Pending` plus
  a refresh request (`update/mod.rs`). Without that message the window stays pending, and the
  desktop shows "Loading saved results…".
- `InitialArticleWindowOutcome` is `Pending | LoadedAndResolved | Empty | Failed`.
- Result caches return `Result` and become `Msg::ResultStoreUnavailable`. That is the precedent for
  a typed unavailable store, and VisualDesignSpec describes how the refusal is rendered (reserved
  warning red; it names the file and gives the reason and the recovery action).

**What the history feeds:**

- The desktop job list is built from the completed jobs in state (`view_builder.rs`).
- The processing and archive window loads are built from completed-job URLs (`job_access.rs`,
  `triage_load_entries`).
- An empty history therefore means an empty list, an empty window and an empty selection. Phase 4
  re-verifies this before relying on it.

**Morning archive replacement:**

- `resolve_window` (`crates/harvester_core/src/morning_archive.rs`):
  - sets `since_utc = record.confirmed_until_utc.or(checkpoint_advance).or(desktop)`;
  - then sets `record.confirmed_until_utc = Some(since_utc)`, so a seeded start is persisted as if
    confirmed;
  - for a windowed archive, sets `confirmed = since_utc >= until`, which gives `Replace`.

  A valid sidecar also seeds or advances that same field. `PortfolioRecord::complete_publication`
  serves both a normal completion and the reconciliation of an outstanding P.
- **Two disposition types exist.** `harvester_io::archive_publication::PreviousArchiveDisposition`
  has a public `Replace { observed }` that needs only a file stamp. `publish_archive` is public.
  `effect_runner/dispatch.rs` (`publication_disposition`) converts the core type into the IO type.
  With `Replace` and an unchanged stamp, `publish_archive_impl` makes no kept copy.
- `PortfolioRecord` has no `deny_unknown_fields`, so older builds ignore added fields and drop them
  when they save.
- The desktop reads `confirmed_until_utc` in four places: `briefing_access.rs`
  (`latest_confirmed_portfolio_record`), `update/archive.rs` (`portfolio_start_utc`), a log line in
  `dispatch.rs`, and `harvester_ui_bridge/src/fixtures.rs`.

**Checkpoint reads and edits:**

- `load_checkpoint_record` maps `ReadCheckpoint::Malformed` to a record holding only the
  recovered `since_utc`. Only an I/O error becomes `Msg::BriefingCheckpointLoadFailed` and
  `BatchArchiveReason::RecordUnreadable`.
- `edit_checkpoint` serves both desktop edits (`save_briefing_checkpoint`) and every portfolio save
  (`save_portfolio_record`: startup, intent, completion, and the nothing-new save). On *every* such
  write it re-reads the file. If the file is malformed, it moves it aside to
  `.briefing_checkpoint.unreadable-<stamp>[-n].ron` and writes only what the edit supplies.
- The test `record_write_with_an_undecodable_map_keeps_the_recovered_since`
  (`harvester_io/src/morning_archive_tests.rs`) expects exactly this for a portfolio save.

**Blacklist:**

- `load_blacklist` returns an empty list on both read and parse errors, with no backup.
- `save_blacklist` writes the whole in-memory list on every worker flush and on the batch's final
  save.

**Corpus manifest:**

- The internal-state pattern `.*.ron` already covers every `.harvester_state.*.ron`,
  `.briefing_checkpoint.*.ron` and `.domain_blacklist.*.ron` name (`corpus_manifest.rs`).

**Desktop IPC:**

- Desktop IPC is version 20 (`harvester_ui_bridge/src/ipc.rs`, `frontend/src/ipc/schemaVersion.ts`).
- `harvester_ui_bridge/src/snapshot.rs`, `desktop_snapshot_pins_only_rendered_fields`, pins the
  exact view field set and its count, 22.
- The header shows `checkpoint_status_message`. That field prefers the checkpoint message over
  `runtime_state_notice`.
- Run uses `run_enabled`. Resume has `resume_disabled_reason`.
- The Add URLs button and its Ctrl+L shortcut live in `frontend/src/App.tsx` (the header and the
  `keydown` handler), outside `RunSurface`, and have no enabled flag.

## Requirements

Each line is one testable promise. Each phase maps its requirements to named tests. Durable
documents and code name the behaviour, never these IDs.

### Archive replacement (AR): Phase 1

- **AR1** A record keeps two separate facts. One is the window start, which may be seeded. The other
  is the latest consumer-confirmed `until`, which is set only from a valid sidecar read.
- **AR2** `Replace` is constructed in only two cases:
  - **windowed archive:** the record holds consumer evidence at or after the old archive's
    `window_until_utc`;
  - **legacy archive:** this run's sidecar confirms it by the existing `fetched_to` rule.

  A seeded window start, a reconciled publication (P) and the desktop checkpoint never construct
  `Replace`.
- **AR3** Consider an archive at the target with no record, no confirming sidecar, and a desktop
  checkpoint equal to or later than its `window_until_utc`. The old archive is kept aside, and
  after publication a kept copy with the old bytes exists.
- **AR4** A valid sidecar is recorded as evidence when it parses, is non-null, is not in the
  future and, when L exists, is not later than L. This holds whatever the sidecar's relation to the
  window start, so an equal or older sidecar can supply evidence the record lacked. Evidence only
  moves forward. A null, missing, unreadable, unparseable or future sidecar leaves recorded
  evidence unchanged.
- **AR5** Evidence recorded in one run authorizes `Replace` in a later run. That includes after a
  restart, and when that later run's sidecar is null (`-SkipHarvest`).
- **AR6** Some records count as unconfirmed for their first publication under this build: records
  written before this rule, records re-saved by an older build, and records whose outstanding P was
  started by an older build. That publication keeps the old archive aside. The one-time migration
  completes when a publication started under this rule is confirmed as published, whether by its
  completion save or by the next startup's reconciliation. It is never completed by a publication
  an older build started.
- **AR7** Take a complete checkpoint written by this build: two targets, evidence, an outstanding P
  and omission maps. It loads in the pre-change record shape. A desktop edit or a portfolio edit
  made through that old shape keeps every pre-existing field. It loses only the added fields, and
  the result loads here as unconfirmed, never as confirmed.
- **AR8** The desktop archive dialog shows the same start and statement as before for every record,
  including a seeded record without evidence.
- **AR9** The archive publisher accepts only the core disposition. Its replace branch holds the
  core's confirmation proof, and `harvester_io` has no second disposition type and no public
  replace without that proof.

### Checkpoint read and write (CK): Phase 2

- **CK1** The checkpoint load returns `Missing | Loaded | Malformed { recovered_since_utc,
  position } | Unreadable`.
- **CK2** A morning run whose checkpoint is malformed at startup ends `cycle_failed` with reason
  `record_unreadable` before polling. It writes no record and leaves the checkpoint and target
  bytes unchanged.
- **CK3** A malformed checkpoint holding portfolio records never leads to `Replace`.
- **CK4** A portfolio-record save (startup, intent, completion, nothing-new) that finds the
  checkpoint malformed or unreadable refuses. It writes nothing and moves nothing, so damage after
  startup can never discard other targets' records.
- **CK5** The desktop uses the recovered `since_utc` and shows a notice naming the damaged file. A
  later desktop checkpoint change moves the file aside, as today, and the notice names the kept
  copy.
- **CK6** (follow-up, approved by Lars 2026-12-18) A blank checkpoint file reads as `Missing` for
  every caller. Blank means no bytes, or only ASCII whitespace and NUL bytes after an optional
  UTF-8 BOM. Morning and desktop saves replace it without a kept copy, and the CLI shows no damage
  warning. A NUL-filled file is logged as a warning with its length, because its records were lost
  outside the Harvester. Any other invalid content stays `Malformed`.

### Runtime state (RS): Phase 3

- **RS1** Startup reads the runtime-state file once. Jobs, pending intake and view settings come
  from that one read.
- **RS2** The load gives `Missing | Loaded | RecoveredAfterVerifiedBackup | Unreadable`. An I/O
  failure other than NotFound is retried according to the retry policy, then gives `Unreadable`.
- **RS3** A parse error whose verified backup cannot be made is reported as a recovery failure that
  names the parse error and the backup error. It is distinct from `Unreadable`, and it also
  withholds the writer.
- **RS4** Runtime state can be written only through a writer. A writer is constructed only by the
  startup read, and only for `Missing`, `Loaded` or `RecoveredAfterVerifiedBackup`.
- **RS5** After an unreadable or unrecoverable start, nothing in that process writes the
  state file: not worker flushes, the geometry save, the batch final save, import, or migration. The
  original bytes stay unchanged. The next normal start restores every saved job and pending URL.
- **RS6** A parse error keeps the 2026-10-01 behaviour: a dated verified backup, and saving
  continues.
- **RS7** Migration runs only under the writer's authority, from the retained bytes of the one
  startup read. It never re-reads the active file. Until a required migration succeeds, the
  writer refuses every publication, including geometry. Each attempt first retries the migration
  from the retained bytes.
- **RS8** The geometry save never reads the state file. It writes the writer's held state with the
  new geometry.
- **RS9** The reducer receives the outcome as an action. Every host renders the notice text in
  "Notice text". The parse-path notice still ends "runtime saving continues.", and the no-save
  notices never do.
- **RS10** The no-save action settles the article-window startup input, so the desktop never stays
  on "Loading saved results…". The settled value keeps readiness unchanged, so the morning gate's
  outcome is unchanged until Phase 6 (see the open question). Independent stores, particularly the
  blacklist, still hydrate.
- **RS11** Import mode hydrates its history base (jobs, pending intake, view settings, recovery
  marker) from its own startup read, without admitting the old corpus to processing. Its runtime
  saves are reducer-emitted, including the recovery save before the import and the merged save
  after it. A restart after an import keeps existing and imported jobs, pending intake, view
  settings and the recovery marker.
- **RS12** (follow-up, approved by Lars 2026-12-18) After a `Missing` start, the writer's first
  publication creates the file only if the path is still free. If a file has appeared there, it
  stays byte-for-byte unchanged. Every later runtime-state write in that session is refused,
  geometry included, and one notice asks for a restart. After a successful first create, saves
  replace as usual.

### No-save session (NS): Phase 4

- **NS1** In a no-save desktop session, Run, Resume, Add URLs (button and Ctrl+L) and Archive are
  off, and each says why. The reducer refuses their intents and emits no poll, enqueue, processing
  or export effect.
- **NS2** A plain batch run in a no-save session prints the notice and exits 1 before polling.
- **NS3** Import mode in a no-save session prints the notice and exits 1 before importing.
- **NS4** (follow-up, approved 2026-12-18) If the runtime-state file appears before the first
  save after a `Missing` start, the desktop enters the same no-save session and shows the
  writer's restart notice. A run already in progress can finish. A migration refusal still
  retries each save and leaves the controls available.

### Blacklist (BL): Phase 5

- **BL1** The blacklist read gives the same four outcomes and the same recovery failure. Only
  `Unreadable` and a recovery failure withhold its writer.
- **BL2** After an unreadable or unrecoverable blacklist start, nothing writes
  `.domain_blacklist.ron`, and its bytes stay unchanged.
- **BL3** Startup keeps an unparseable blacklist as a dated verified backup, then uses the
  granted writer to replace the damaged file with an empty list. If the replacement fails,
  startup logs the failure and the first later save can replace the damaged file. An advisory
  names the backup and says the session starts with an empty list without gating any actions.
- **BL4** (follow-up, approved 2026-12-18) If the block list was absent at startup, the first save
  creates it only if the path is still free. If a file appeared there, keep its bytes unchanged
  and refuse block-list saves for the session. Log a warning and send at most one advisory notice.
- **BL5** (follow-up, approved 2026-12-18) A blank block list reads as `Missing`. Blank means no
  bytes or only ASCII whitespace and NUL bytes after an optional UTF-8 BOM. A NUL-filled file
  logs a warning with its length. The first save can replace the blank bytes read at startup.
  A changed file triggers the BL4 refusal.

### Morning run in a no-save session (MR): Phase 6, NEEDS LARS

- **MR1** A morning batch in a no-save session does not poll. It does not publish, and it leaves the
  target and sidecar untouched.
- **MR2** It ends `cycle_failed` (exit 20) with reason `runtime_state_unreadable`, and the reason
  table lists that reason.
- **MR3** (follow-up, approved 2026-12-18) If the runtime-state file appears before the first
  save after a `Missing` start and the host handles the refusal before the gate or before the
  intent acknowledgement releases publication, the morning run fails with `runtime_state_unreadable`
  and leaves the target and sidecar untouched. A refusal that reaches the host after publication
  has started leaves the published result intact, and batch prints the notice.

### Last-good copies (LG): Phase 7, NEEDS LARS, optional

- **LG1** Each runtime-state publish first writes the bytes of the generation it is about to
  replace to `.harvester_state.last-good.ron`. Those bytes are this writer's previous publish, or
  the startup read's bytes at the first publish.
- **LG2** The first publish of each session writes the startup read's bytes to
  `.harvester_state.session-start.ron`.
- **LG3** Both copies come from bytes this writer holds in memory and has verified, never from
  whatever file is currently at the path. A file replaced between hydration and publication never
  becomes a copy. The Harvester never reads either copy back.

## Design

### (b) Window start and consumer confirmation are separate facts

**Record shape** (`harvester_core::morning_archive::PortfolioRecord`):

| Rust field | On disk | Meaning | Written by |
|---|---|---|---|
| `window_start_utc` | `confirmed_until_utc` (name unchanged) | R, the morning window start; may be seeded | resolution, as today |
| `consumer_confirmed_until_utc` (new, `serde(default)`, skipped when `None`) | same | latest sidecar `until_utc` accepted as evidence (AR4) | resolution only, from a valid sidecar |
| `confirmation_tracked` (new, `serde(default)` = false) | same | the one-time migration is complete for this target | completion, or reconciliation of a P that this rule started |
| `pending_under_tracking` (new, `serde(default)` = false) | same | the outstanding P was started by this build under the new rule | the intent save; cleared with P |
| `last_archive_until_utc`, `pending_until_utc`, `left_out`, `pending_left_out` | unchanged | unchanged | unchanged |

The Rust field is renamed to say what it holds. The on-disk name stays `confirmed_until_utc` so
that the older morning build keeps reading the window start; otherwise it would lose R and seed
again. `docs/ArchiveExportFormat.md` and `docs/Architecture.md` state that the name is historical
and means the window start.

**Evidence (AR4, S4, Q7).** During resolution, a sidecar that passes `valid_until(now)` and is not
later than L (when L exists) sets
`consumer_confirmed_until_utc = max(existing, sidecar)`.

- This happens whether or not R moves. So an `Equal` or `Older` sidecar relative to R can supply
  evidence the record lacked.
- Seeding a new target from a valid sidecar also records evidence.
- The desktop seed, P reconciliation and `checkpoint_advance` never record evidence.
- A null or invalid sidecar changes nothing.

The existing record-equality tests (`null_`, `older_`, `equal_`, `missing_`, `unreadable_`,
`unparseable_`, `future_` and `sidecar_beyond_last_archive_preserves_record`) are rewritten. Each
asserts that the window start is unchanged and that evidence follows AR4. They no longer assert
that the whole record is equal.

**Disposition (AR2, D2), by construction.** The rule:

| Old archive | Disposition |
|---|---|
| absent | `None` |
| corrupt schema-2 archive | `KeepAside` |
| any archive, existing record with `confirmation_tracked == false` (D9, AR6) | `KeepAside` |
| windowed | `Replace` when `consumer_confirmed_until_utc >= window_until_utc`, otherwise `KeepAside` |
| legacy (schema 1, or schema 2 without window fields) | `Replace` when this run's sidecar is valid, non-null and not earlier than a parseable `fetched_to`, otherwise `KeepAside` (the existing rule) |

`previous_superseded` is unchanged.

The `Replace` variant is `PreviousArchiveDisposition::Replace { observed, confirmation:
ConsumerConfirmation }`. `ConsumerConfirmation` has a private field. Its only constructor is a
private function in `morning_archive.rs`, which takes the record's evidence or this run's
validated sidecar.

**One disposition type down to the publisher (AR9; review issue 1).**

- `harvester_io::archive_publication` drops its own `PreviousArchiveDisposition` and
  `ArchiveTargetObservation`. `publish_archive` and its internal variants take the core type and
  compare against the core `ArchiveFileStamp`.
- The converter `publication_disposition` in `effect_runner/dispatch.rs` is deleted. The publisher
  is passed the disposition it got.
- A changed stamp still upgrades `Replace` to `KeepAside`.
- Publication tests (`archive_publication_tests.rs`) and `harvester_batch/tests/replay_bench.rs`
  get a `Replace` only through `resolve_window` with a confirming sidecar, using a helper in each
  test module. There is no public constructor and no test-only feature.

**One-time migration across crashes (D9, AR6; review issue 2).**

- **Legacy record.** A record without `confirmation_tracked` is legacy. Resolution still records its
  evidence and computes R as today, but its disposition is `KeepAside`.
- **The intent save.** When the gate saves P for a publication, it also sets
  `pending_under_tracking = true`. This build always does so.
- **Completion and reconciliation.** `complete_publication` is split into
  `complete_publication(until, started_under_tracking)`, used by both normal completion and
  startup reconciliation of P. It sets `confirmation_tracked = true` only when
  `pending_under_tracking` was true. It then clears P and the flag. This gives the following cases:
  - Normal completion of this build's publication completes the migration.
  - A publication that succeeded but whose completion save failed is reconciled by the next
    startup from P plus the flag. The migration completes and is not repeated.
  - A P left by an older build (no flag) is reconciled without completing the migration. The next
    publication under this build keeps aside once.
  - An older build that re-saves the record drops all three new fields. The record is legacy again:
    one more kept copy, never a replace without evidence.
- **Runs that do not publish.** `nothing_new` and `cycle_failed` runs set no P, so they cannot
  complete the migration.
- **New records.** A record that this build creates for a new target starts with
  `confirmation_tracked = true`.

**Mixed builds (S5, AR7).** The new fields are flat scalars that the old struct ignores. The
serialization test uses a copy of the pre-change `PortfolioRecord` and `BriefingCheckpoint`
definitions as "the old build". It exercises both a desktop edit (`since_utc`) and a portfolio
edit through that shape. It asserts each new flag explicitly (`confirmation_tracked == false`,
`pending_under_tracking == false`, `consumer_confirmed_until_utc == None`), so a wrong default
cannot hide behind missing evidence.

Note for Lars: **the older morning executable itself still has the original seeded-replace bug**
until he advances `morning`. This plan makes its *saves* safe for the new build; it cannot change
the old binary.

**Desktop dialog (S6, AR8).** `latest_confirmed_portfolio_record` becomes
`latest_window_start_record` and reads `window_start_utc`. The text and the IPC payload
(`portfolio_start_utc`) are unchanged, because the dialog states where the next archive starts.

### (b) Malformed checkpoint

`load_checkpoint_record` returns `CheckpointRead::{Missing, Loaded(BriefingCheckpoint),
Malformed { recovered_since_utc, position }, Unreadable(String)}`. The load reply carries the
outcome. An I/O error keeps `Msg::BriefingCheckpointLoadFailed`.

**Two edit policies (CK4, CK5; review issue 3).** `edit_checkpoint` takes a policy:

- **`DesktopRecover`.** Used by `save_briefing_checkpoint` (desktop and CLI checkpoint commands).
  Behaviour is unchanged: a malformed file is moved aside, a notice names the kept copy, and the
  edit applies.
- **`PortfolioRefuse`.** Used by `save_portfolio_record`, for every morning save. A malformed or
  unreadable file gives `Err`, and nothing is written or moved. The existing reducer paths then
  apply:
  - a failed startup save gives `cycle_failed` `record_not_saved` before polling;
  - a failed intent save gives `export_failed` `record_not_saved`, with no publication;
  - a failed completion save after publication gives `exported` `checkpoint_not_saved`. The next
    startup then stops with `record_unreadable` while the file stays damaged.

The existing test `record_write_with_an_undecodable_map_keeps_the_recovered_since` is rewritten
as `portfolio_record_write_refuses_malformed_checkpoint_without_moving_it`.

**Morning at startup (CK2, CK3, Q4).** `Malformed` takes the same path as an I/O failure:
`cycle_failed`, reason `record_unreadable` (an existing token), before polling.

**Desktop notice (CK5).** The desktop uses the recovered `since_utc`, and the reducer sets this
notice (exact text fixed in Phase 2):

> The checkpoint file `.briefing_checkpoint.ron` is damaged (at `<position>`). The desktop uses its
> start date. The morning run stops until it is repaired. The next checkpoint change here keeps the
> damaged file as `.briefing_checkpoint.unreadable-<stamp>.ron` and starts the morning record anew.

After such a change, the morning run seeds the target again under the existing rule (Q6), and
with Phase 1 a fresh seed cannot replace an archive.

### (a) Typed runtime-state read, migration authority and the writer capability

**One read (RS1, S3).** `read_runtime_state(state_path, output, reader, retry) -> RuntimeStateRead`
runs under `RUNTIME_IO` throughout:

1. **Read.** It reads the bytes once, through an injectable reader (production: `fs::read`), with
   the retry policy. NotFound gives `Missing`. Any other I/O error that survives the retries gives
   `Unreadable { file, reason, attempts }`. Each attempt logs
   `[runtime-state] operation=read path=... attempt=n error=...`.
2. **Parse.** It parses the bytes once into `PersistedState`. A parse error takes the 2026-10-01
   path: a dated verified backup, then the default state, giving `RecoveredAfterVerifiedBackup`.
   If the backup cannot be made or verified, the function returns
   `Err(RuntimeStateRecoveryFailed { file, parse_error, backup_error })` instead of a load outcome
   (RS3; review issue 5).
3. **Retain.** It keeps the read bytes and their SHA-256 (the *retained original*) for the writer.
4. **Recover fetch times.** Fetch-time recovery is computed from the parsed jobs, as today.

The outcome carries one `RuntimeStateSnapshot`: jobs, pending intake, `fetch_time_recovery_done`,
list mode, selected article, legacy and desktop geometry, and `links_in_store`. It also carries the
backup notices.

**Migration authority (RS7; review issue 4).**

- `migrate_runtime_state` is removed from the public API. Its callers (`lib.rs` export, the
  `article_links.rs` tests, `replay_bench.rs`) move to the writer or to a test helper that goes
  through the writer.
- `migrate_with_notices` becomes private to the writer and takes the retained original bytes
  instead of reading the file.
- When the snapshot says `links_in_store == false`, the writer is born with `migration_pending`
  and attempts the migration once, inside `read_runtime_state`.
- If an attempt fails (a link write, a temporary file, or a rename), the writer keeps
  `migration_pending` and the retained original bytes. It refuses every publication, including
  geometry, with a logged reason. Each publication attempt first retries the migration from the
  retained bytes.
- This matters because a normal save drops legacy links that have not been migrated
  (`links` is `skip_serializing`).
- The active file is never replaced by anything except the migration's verified slim state or a
  publish made after a successful migration.

**The writer (RS4).**

- `RuntimeStateWriter` lives in `harvester_io::persistence` and has a private constructor, called
  only from `read_runtime_state` for `Missing`, `Loaded` and `RecoveredAfterVerifiedBackup`. It is
  shared as `Arc<RuntimeStateWriter>`.
- Behind a mutex it holds the last published or hydrated `PersistedState`, `migration_pending` and
  the retained original. No save reads the file again.
- `publish(&self, snapshot: &PersistenceSnapshot, notice)` builds the full state from the snapshot
  plus the held settings and writes it atomically (`atomic_runtime_write`, unchanged).
- `set_desktop_geometry(&self, w, h, notice)` updates the held state and writes it (RS8).

Every function that writes the state file today becomes a writer method or is removed:
`persist_completed_jobs`, `persist_runtime_state`, `try_persist_runtime_state`,
`try_persist_runtime_state_with_pending`, `persist_snapshot_with_notices`,
`persist_desktop_window_size*` and `migrate_runtime_state`. The fail-open public loaders
`load_completed_jobs` and `load_pending_intake` are removed too. Tests read through
`read_runtime_state` and a test helper that unwraps `Loaded`. **Tests are rewritten, never
deleted.** Each phase pins the test count.

**Entry points.**

| Entry point | Today | After |
|---|---|---|
| `hydrate_state_from_disk` (desktop and batch) | four reads, fail-open | Takes the one read result. On success it reduces `RestoreCompletedJobs`, `RestorePendingIntake`, `RestoreDesktopView` and the backup notices. On `Unreadable` or a recovery failure it reduces `Msg::RuntimeStateUnavailable` (RS10). The other stores hydrate in both cases. |
| Desktop `prepare_state` (`harvester_ui/src/host.rs`) | builds the worker before hydration | Reads first, then builds `PersistenceWorker::new(Option<Arc<RuntimeStateWriter>>, ...)`, then hydrates from the same read. |
| Desktop pre-window geometry (`host.rs` `load_desktop_window_size`) | a separate read that returns None on error (harmless) | Uses the startup read's geometry where the host order allows (Q8); otherwise stays as a harmless listed read. |
| Batch `prepare_runtime` and `RunnerBuilder` | hydrate, then build a worker with no capability | The read result is passed in. The builder gets `Option<Arc<RuntimeStateWriter>>`, and the batch keeps a clone for its final save. |
| Batch final save (`runner.rs` `persist_cycle_state`) | `try_persist_runtime_state_with_pending` re-reads settings | `writer.publish(&snapshot)`, or a logged skip when there is no writer. This host-captured save predates this plan and is kept as is. |
| Geometry effect (`effect_runner/dispatch.rs`) | read with `unwrap_or_default` | `writer.set_desktop_geometry`, or a logged skip. |
| Import mode (`import_mode.rs`) | un-hydrated state beside a full-snapshot worker; separate re-reads; host-written merged save | See "Import mode" below. |
| Test helpers (`host_bootstrap.rs` tests, `restart_tests.rs`, `effect_runner/tests.rs`, `persistence_worker.rs` tests, `article_links.rs` tests) | fail-open loads; `PersistenceWorker::new(path, ...)` | Typed read helper; the worker is built from a read. |
| `crates/harvester_batch/examples/replay_support/mod.rs`, `crates/harvester_batch/tests/replay_bench.rs`, `crates/harvester_io/examples/runtime_save_bench.rs` | fail-open load, persist and migrate | Typed read and the writer. |

**Import mode (RS11; review issue 7).**

- Import reads runtime state once and reduces a new `Msg::ImportHistoryRestored { snapshot }`.
  That message restores jobs, pending intake, view settings and the recovery marker into the
  import's `AppState`. It does **not** request the pre-triage refresh evaluation, so the old corpus
  is not admitted to processing, which keeps "import processes only arrivals".
- If recovery is needed, `Msg::FetchTimeRecoveryCompleted` emits `PersistRuntimeState` through the
  runner's worker, which holds import's writer. This happens before import arrivals are
  processed, as Architecture states.
- When the import settles, a new `Msg::ImportSettled` makes the reducer emit `PersistRuntimeState`
  for the merged state. The existing merge rule (`merge_completed_jobs_for_import`) moves into the
  reducer, and its tests are rewritten there.
- The host-written `persist_completed_jobs` call goes away. So do the separate pending-intake and
  blacklist re-reads.
- Phase 3 re-verifies that `RestoreCompletedJobs` was the only path that admitted restored jobs to
  processing in import mode. Import's existing "only arrivals" tests must stay green.

**Where the "never save" state lives, and why.** It lives in both places, with different jobs.

- **The guarantee** is the writer capability in `harvester_io`. That is where bytes are written,
  and where a type can make the write impossible. With no writer there is no write, whatever the
  reducer does.
- **The reducer** is told by an action:
  `Msg::RuntimeStateUnavailable { file, cause: Unreadable { reason } | RecoveryFailed { parse_error, backup_error } }`.
  It holds `RuntimeSaving::Withheld { .. }` in `AppState`. Rendering and gating are then pure
  functions of state and are tested as reducer behaviour.
- **The same action settles the article-window startup input (RS10; review issue 6).** It adds a
  new outcome, `InitialArticleWindowOutcome::Withheld`, so the desktop shows "Saved history
  unavailable" instead of "Loading saved results…". Readiness treats `Withheld` as settled, like
  `Empty`. That keeps the morning gate's outcome unchanged until Phase 6 (Q5 decision; see the open
  question).
- **The reducer keeps emitting `PersistRuntimeState`.** The same effect carries the blacklist,
  which has its own guard, and the I/O guard is the authority. A worker without a writer logs once
  per session at warn,
  `[persist] runtime state not saved this session path=<path> reason=<cause>`, and at debug for
  each skipped flush.

**Notice text (D1, RS9).** It is shown in the desktop header (Phase 3), and printed on batch stdout
at startup and in the final summary. `<file>` is the path relative to the output folder.

For an I/O failure (`<reason>` is the OS error text):

> Saved history could not be read: `<file>` (`<reason>`). This session does not save its history.
> Articles fetched now are kept on disk but are not added to the saved list; queued URLs and view
> settings are lost when you close. The file was not changed. Restart the Harvester; if this
> repeats, check whether another program (backup, antivirus, editor) has the file open.

For a recovery failure:

> Saved history is damaged and could not be backed up: `<file>` (`<backup_error>`). This session
> does not save its history, so the damaged file is not replaced. Articles fetched now are kept on
> disk but are not added to the saved list; queued URLs and view settings are lost when you close.
> Free disk space or fix folder permissions, then restart the Harvester.

In Phase 4, only the desktop warning adds "Run, Resume, Add URLs and Archive are off, because
without the saved list the Harvester could fetch articles again." This sentence appears whenever
the no-save session blocks those controls, including when the file reappears. In Phase 3 the
notice uses the existing
`runtime_state_notice` -> `checkpoint_status_message` route, with precedence changed so that it is
shown ahead of checkpoint messages. That means no IPC change in Phase 3.

**What a no-save session costs (stated for Lars).**

- **Not kept.** History entries are not kept for articles this session completes; the article
  files themselves are written and kept. Also lost: URLs queued for later (pending intake), view
  settings (list mode, selected article, window size) and the fetch-time recovery flag.
- **Orphaned articles.** Articles fetched in a no-save session are on disk but never enter the
  saved history. Later sessions do not list them, process them in a window, or dedupe against them,
  because there is no rebuild tool (U2).
- **Not visible.** The article list, processing window and archive selection are built from the
  history, so they are empty in that session.
- **Re-fetch risk.** It exists wherever fetching still runs: the desktop before Phase 4, and the
  morning run before Phase 6. Without the history, URLs that only the history remembered (that is,
  not covered by the RSS and Brave seen-sets) can be fetched again. They are written with a new
  `fetched_utc`, which is a lasting corpus write.
- **Still kept.** Paid AI results (result stores save on their own, DecisionLog 2026-09-28), the
  link store, the seen-sets, the checkpoint, overrides, and the blacklist unless its own read
  failed.
- **Not offered.** No in-session recovery: a file that becomes readable later is not merged (D1).
  Restarting is the remedy. A doctor/repair mode is the long-term remedy (user preference), and is
  not built here.

### (a) A no-save session does not fetch, queue or export (S8, Q3)

The reducer rules, keyed on `RuntimeSaving::Withheld`, apply while **no morning archive is
configured**. The morning path keeps its current behaviour until Phase 6 (Q5).

- **Run and Resume.** `PipelineRunRequested` (any scope) is refused with no effects.
  - `run_enabled` is false.
  - The new `run_disabled_reason` holds the notice's last sentence.
  - `resume_disabled_reason` holds the same sentence.
- **Add URLs.** `UrlsSubmitted` is refused, with no `EnqueueUrl`.
  - The new `add_urls_enabled` is false.
  - In `frontend/src/App.tsx`, the header button is disabled and given a title, and the Ctrl+L
    `keydown` handler does not open the dialog.
  - Reason: a submitted URL is fetched at once, and it cannot be deduped against the history.
- **Archive.** `archive_enabled` is false, the new `archive_disabled_reason` explains why (shown as
  the button title), and the open and submit intents are refused.
  - Reason: the window and selection are empty. An export would write an index-only archive, and a
    ticked checkpoint box would move the desktop checkpoint past unexported articles.
- **Reading.** Selection and the reading pane stay available, but the list is empty.
- **Plain batch.** After hydration the host prints the notice and exits 1 without polling. Exit 1 is
  an existing failure code.
- **Import.** The host prints the notice and exits 1 before importing.

The desktop view gains four fields: `add_urls_enabled`, `run_disabled_reason`,
`archive_disabled_reason` and `runtime_state_unavailable_message`.

- The message is rendered below the Run controls like the saved-result store refusal: reserved
  warning red, naming the file, with the reason and the recovery action.
- The header slot goes back to checkpoint messages.
- The snapshot field pin in `harvester_ui_bridge/src/snapshot.rs` moves from 22 to 26 fields.
- `IPC_SCHEMA_VERSION` moves from 20 to 21 (Q10).

### The morning run with unreadable runtime state before Phase 6 (Q5; stated so Lars can weigh it)

This covers Phases 3-5 on `morning` without Phase 6.

**What the run does:**

- Hydration is withheld, so the in-memory history is empty and **nothing writes the runtime-state
  file**. The file stays as it was, and the next normal start has the full history. That is the
  protection, and it holds from Phase 3.
- The run otherwise behaves as today:
  - It polls sources.
  - It fetches what the seen-sets do not exclude.
  - It processes a window built from this run's completed jobs only.
  - It resolves the window from the checkpoint as normal.
  - It publishes under the Phase 1 rule. The checkpoint (a separate file) saves as normal.

**What it reports:** the result line is unchanged in shape and reason.

- The status is `exported` (exit 0) or `nothing_new` (exit 10), with reason null.
- The no-save notice is on stdout and in `engine.log`.
- AI_portfolio sees nothing unusual.

**What it costs:**

- **Missing from that archive.** Articles fetched by other runs since the last confirmed archive
  are in the window by date but not in the empty history, so they are not selected. Once
  AI_portfolio confirms that archive, R moves past them, and they **never reach a later morning
  archive**. They stay on disk and in desktop lists.
- **Possible re-fetches into the window.** URLs that only the history remembered can be fetched
  again and written with a new `fetched_utc`. They then fall inside the window and can appear in
  the archive as new articles that duplicate older corpus files.
- **Orphaned by that run.** Articles the run itself fetches are written to disk but never added to
  the history (see "What a no-save session costs"). They are invisible to later sessions.

**Compared with today's morning build:** today the same start also **erases** the saved history and
pending list at the first save. Phases 3-5 without Phase 6 remove the erasure. Phase 6 removes the
silent partial archive.

### Blacklist (S2, Q2)

- `read_blacklist(path, reader, retry)` gives the same four outcomes, plus
  `Err(BlacklistRecoveryFailed { .. })` when a parse error's backup cannot be verified. It uses the
  same retry policy.
- A parse error keeps a verified dated backup as
  `.domain_blacklist.unreadable-<YYYYMMDDTHHMMSSZ>[-n].ron`, using the same move-without-replacing
  primitive as the checkpoint. Startup then publishes an empty list through the granted writer
  using the normal atomic replacement. If publication fails, startup logs the failure and the
  writer can replace the damaged file on the first later save. The backup stays in place.
- `BlacklistWriter` has a private constructor. The worker and the batch final save take
  `Option<Arc<BlacklistWriter>>`.
- An unavailable blacklist adds a short notice:

  > Domain block list could not be read: `.domain_blacklist.ron` (`<reason>`). This session does
  > not save it; the file was not changed.

  A recovery failure gets matching wording. After a successful backup, the advisory names the
  kept copy and explains that the session starts with an empty list, so blocked sites may be tried
  again. These notices leave actions available.

### Last-good copies (D6; NEEDS LARS; optional)

The exact files, when each is written, and the expected size are in Phase 7's "Question for Lars".

**Design principle (LG3; review issue 9).** The writer never copies the file currently at the
path. It writes copies from bytes it holds in memory and has verified:

- the **retained original** from the one startup read, with its SHA-256, which predates any
  migration;
- the **bytes of its own previous publish**, kept after each successful publish.

So a file replaced by another program between hydration and publication, or a migration that
rewrites the active file before the first normal publish, can never become a copy.

**How a copy is written.** Each copy uses `.<name>.tmp-<random>`, then `sync_all`, then a
replacing rename, all in the output folder. A failed copy is logged and does not block the state
publish (tolerance over refusal).

**Retention.** The names match `.*.ron` and do not start with the migration temporary prefixes,
so migration cleanup never removes them. The Harvester never reads them back. Restoring one is a
manual step today, and a doctor-mode step later.

## Other fail-open loaders (listed; not fixed here)

| Loader | Behaviour | Covered? |
|---|---|---|
| `seen_set_store.rs` `load_seen_set`, `load_brave_seen_set`, `load_brave_search_log` | A read or parse error gives an empty set or log; the next persist writes the in-memory set, so earlier entries are lost. | Not fixed. The consequence is re-fetch, not loss, and the guarded history still dedupes. `load_corrupt_file_returns_empty_set` pins the parse path. Candidate for the same type later. |
| `seen_set_store.rs` `persist_brave_metadata` | Read-modify-write: `unwrap_or_default` on parse, empty on any read error. It can erase up to 5,000 Brave metadata entries. | Not fixed (Q9). **Found during planning; not in the brief.** |
| `source_loader.rs` `load_sources` | An unreadable or unparseable registry gives an empty registry (SourceReview finding 5). | Separate item; waits. |
| `blacklist_store.rs` `load_blacklist` | Read and parse errors give an empty list, with no backup. | **Fixed in Phase 5.** |
| `persistence.rs` `load_desktop_window_size` | Returns None, so the window opens at the default size. | Harmless; folded into the startup read where possible (Q8). |
| `persistence.rs` geometry writer | Writes after a default read. | **Covered by Phase 3.** |
| `article_links.rs` `load_article_links` | A read or parse error gives an empty list. | Display only. Link files are written from download results, and the migration merge uses the typed `try_load_article_links`. Not fixed. |

## Phases

Each phase builds and tests on its own, starts with failing tests seen failing before the fix,
and leaves the tree working. Its commit carries the requirement text into the durable documents
it lists (D7).

- **Where to run.** Rust commands run from `C:\Users\larsp\src\web_page_filet_mignon`. Frontend
  commands run from `C:\Users\larsp\src\web_page_filet_mignon\frontend`.
- **Common checks** for every Rust phase: `cargo build`; the crate tests the phase names;
  `cargo clippy --all-targets -- -D warnings`; `cargo fmt`.
- **Phases touching `harvester_ui`** add `cargo clippy -p harvester_ui --all-targets -- -D
  warnings` and `cargo test -p harvester_ui`.
- **Full workspace run.** It is always `cargo test --workspace`, because plain `cargo test`
  excludes `harvester_ui` under the root default members. It needs an Orchestrator quiet window.
  Build the frontend first (`npm run build` in `frontend\`) if `harvester_ui` needs its assets.
- **A plain batch is running.** Build with `cargo build --workspace --exclude harvester_batch`.
- **Flaky test.** The driver snapshot test with a 20 ms timeout is known to be flaky under
  full-suite load. Rerun it once before blaming a change.

**Test-count pin.** Before each phase, record the count for each touched crate, for example with
`cargo test -p harvester_io -- --list 2>$null | Select-String ': test$' | Measure-Object`.
Repeat afterwards. The count only grows, except for rewrites the phase names.

**Planted faults (D5).** For each listed fault:

1. Apply it in a scratch change that is never committed.
2. Run the named test and confirm it fails with its own assertion message, quoted below.
3. Revert the scratch change.

The phase report quotes the failure line. Assertion messages describe the behaviour and never cite
plan IDs.

Commit headlines: `Plan.DataLossGuards phase <n>: <summary>`.

### Phase 0: Orchestrator gate (no compiler)

- Send the revised plan summary and the two Lars questions (Phases 6 and 7) to the Orchestrator.
- Send the cross-repo note (below) to the AI_portfolio lane through the Orchestrator. Its answer
  gates `morning`, not the Phase 1 build.
- Exit: answers are recorded here, and any change is applied before Phase 1.

### Phase 1: a seeded start never replaces an unconfirmed archive (AR1-AR9)

Independent of Lars's word. Live risk first (S1).

**Failing tests first.**

`harvester_core` (`update/tests/morning_archive_tests.rs`):

- `seeded_start_keeps_unconfirmed_archive_aside`. No record. Two sidecar cases: missing and null.
  Two desktop cases: checkpoint **equal to** and **later than** the old archive's
  `window_until_utc`. Expect `KeepAside`, and no evidence in the record. Message: "seeded window
  start authorized replacement".
- `valid_confirmation_permits_replacement`. A sidecar equal to `window_until_utc` gives `Replace`.
- `confirmation_survives_restart_after_seeding`. Run 1 seeds from the desktop and keeps aside.
  Run 2's sidecar confirms and the evidence is saved. Run 3's sidecar is null and still gives
  `Replace` (AR5).
- `null_sidecar_keeps_recorded_confirmation` (S4). Message: "null sidecar removed recorded
  confirmation".
- `equal_or_older_sidecar_supplies_missing_evidence` (AR4).
- `sidecar_beyond_last_archive_records_no_confirmation`.
- `future_or_unparseable_sidecar_records_no_confirmation`.
- Rewrite the record-equality tests listed under "Evidence" onto AR4.
- `reconciled_publication_is_not_confirmation`. Reconciling P sets L and advances the desktop
  checkpoint, but records no evidence and gives no `Replace`.
- `existing_record_keeps_aside_once_then_replaces_on_confirmation` (D9). A legacy record with a
  confirming sidecar keeps aside on the first publication. Its completion sets
  `confirmation_tracked`, and the next publication replaces. A `nothing_new` run in between does
  not complete the migration. Message: "record from before confirmation tracking was trusted".
- `migration_completes_when_completion_save_failed_and_startup_reconciles` (review issue 2).
- `older_build_intent_reconciled_does_not_complete_migration` (review issue 2).
- `older_build_strips_tracking_and_the_next_publication_keeps_aside_again` (review issue 2).
- `legacy_archive_replaces_only_on_sidecar_not_earlier_than_fetched_to` (the existing rule, kept).
- The W8 sequence test (`window_sequence_accounts_for_membership_export_uniqueness_and_selection`)
  gains a seeded start, a late confirmation and a crash between publication and completion. It
  asserts that every `Replace` had recorded evidence at or after the replaced archive's
  `window_until_utc`.

`harvester_core` (`update/tests/archive_dialog_submit_tests.rs`, S6):

- `dialog_reports_window_start_for_seeded_record_without_evidence` (AR8).
- Rewrite the existing dialog tests onto `window_start_utc`.

`harvester_io` (`src/morning_archive_tests.rs`):

- `full_checkpoint_round_trips_through_pre_change_shape` (AR7; advisory). Use a complete RON
  checkpoint: two targets, evidence, an outstanding P with `pending_under_tracking`, `left_out` and
  `pending_left_out`. It loads in the old shape. Then make a desktop `since_utc` edit and,
  separately, a portfolio edit through the old shape. Every pre-existing field must be preserved,
  only the three additions lost, and the reload here must show explicitly
  `confirmation_tracked == false`, `pending_under_tracking == false` and
  `consumer_confirmed_until_utc == None`. Resolution then gives `KeepAside`. Message: "an older
  build's save produced a confirmed record".
- `seeded_start_publication_keeps_old_bytes`, on real files, through the real effect dispatch.
  Set up an archive at the target with `window_until_utc` at or before the desktop `since_utc`, no
  record and no sidecar. Run `Effect::ArchiveRequested` through `EffectRunner`. Afterwards a kept
  copy exists, its bytes equal the old archive, and the outcome reports `previous_kept`.

`harvester_io` (`src/archive_publication_tests.rs`):

- Rewrite the existing `Replace` cases to get the disposition from `resolve_window` with a
  confirming sidecar.
- `changed_stamp_upgrades_confirmed_replace_to_keep_aside` (kept, on the core type).

`harvester_batch` contract host (`tests/archive_out_contract.rs`):

- `seeded_desktop_checkpoint_keeps_previous_archive` reproduces SourceReview finding 2: a schema-2
  archive ending 00:00 UTC, a desktop checkpoint at noon the same day, no record, no sidecar, one
  newer article. Expect a non-null `previous_kept`, and a kept copy holding the old bytes.
- The existing "processed target replaced" case gets a confirming sidecar. Its record fixture
  (`tests/archive_out_support/mod.rs`) gains `confirmation_tracked: true` where the case needs it.
- `tests/replay_bench.rs` gets its disposition the same way.

**Implementation.**

- Record fields, evidence rule, and the `ConsumerConfirmation` proof.
- One disposition type down to `publish_archive`: delete the IO enum and the converter in
  `dispatch.rs`.
- The intent flag, and the split `complete_publication`.
- Renames in `briefing_access.rs`, `update/archive.rs`, `update/morning.rs` and `dispatch.rs`, and in
  `harvester_ui_bridge/src/fixtures.rs`. The `update/morning.rs` log line gains `E=` (evidence),
  `tracked=` and `pending_tracked=`.

**Planted faults.**

1. Restore `confirmed = since_utc >= until`. Caught by `seeded_start_keeps_unconfirmed_archive_aside`
   ("seeded window start authorized replacement") and by the contract case.
2. Reintroduce a converter in `dispatch.rs` that maps a `KeepAside` with a matching stamp to an
   IO replace. Caught by `seeded_start_publication_keeps_old_bytes` ("seeded start publication left
   no kept copy").
3. Treat a missing `confirmation_tracked` as true. Caught by
   `existing_record_keeps_aside_once_then_replaces_on_confirmation`.
4. Complete the migration on any reconciliation. Caught by
   `older_build_intent_reconciled_does_not_complete_migration` ("publication started by an older
   build completed the migration").
5. Clear evidence on a null sidecar. Caught by `null_sidecar_keeps_recorded_confirmation`.
6. Default `confirmation_tracked` to true on deserialize. Caught by
   `full_checkpoint_round_trips_through_pre_change_shape`, through its explicit flag assertion.

**Documents in the same commit.**

- `docs/ArchiveExportFormat.md`:
  - a seeded start never confirms;
  - evidence and its persistence;
  - the historical on-disk name;
  - the one-time kept copy per existing target;
  - the migration is recorded only for publications this rule started.
- `docs/Architecture.md`: the morning window, the "window start" wording in the dialog, and one
  publisher disposition.
- `docs/plans/Plan.MorningBatchRun.md`: the **dated correction note** (D2), appended. It names
  "Resolution" steps 3 and 5 as contradicting DecisionLog 2026-11-27 and ArchiveExportFormat,
  states the corrected rule, and leaves the history above it as written.
- `docs/EngineeringDiary.md`:
  - one field carrying two meanings;
  - a second public type bypassing a safeguard;
  - a plan's mechanism contradicting its own promise;
  - planted faults.
- DecisionLog entry 1, proposed below and appended once decided.

**Checks.**

- The common checks.
- `cargo test -p harvester_core -p harvester_io -p harvester_batch -p harvester_ui_bridge`.
- `cargo test --workspace` (quiet window).
- Clippy for both the root and `-p harvester_ui`, because it shares core.
- No IPC probe: the payload is unchanged.
- External human testing: none. The first real morning after Lars advances `morning` is the
  observation.

Estimate: 45-65 min. Quiet window: yes.

**2026-12-13 — Phase 1 review corrections.**

- For planted fault 2, the compile error is the first line of defence. In a scratch change,
  first remove `#[non_exhaustive]` from the `Replace` variant and make
  `ConsumerConfirmation::from_evidence` `pub`. Then, in `effect_runner/dispatch.rs`, map a
  `KeepAside` disposition to `Replace` with a freshly read file stamp and a proof from the
  newly public constructor. The regression
  `seeded_start_publication_keeps_old_bytes` then fails with "seeded start publication left no
  kept copy". Only this mapping is a valid plant for fault 2.
- The Phase 1 premise about `crates/harvester_batch/tests/replay_bench.rs` was incorrect. At the
  pre-implementation HEAD (`c84ac2d`), it constructed no disposition and did not call
  `publish_archive`. The two-disposition entry in **Verified facts** describes the old publication
  path. Phase 1 removed the IO type and dispatch converter, and `replay_bench.rs` had no existing
  caller to migrate. Its new test resolves the disposition and publishes in both cases. A
  confirming sidecar permits replacement without a kept copy, and a null sidecar with no evidence
  keeps a copy containing the old bytes.
- First build run: three new Phase 1 tests failed. They were
  `confirmation_survives_restart_after_seeding`,
  `existing_record_keeps_aside_once_then_replaces_on_confirmation` and
  `migration_completes_when_completion_save_failed_and_startup_reconciles`.
  - **Cause, as established.** The cause was the fixture, not the code. The shared test helper
    built cached signal scores for articles fetched at 09:00 UTC. The tests then moved the
    articles' `fetched_utc` to the old archive's end (10:00 UTC). The score cache key includes
    that timestamp, so the saved-results lookup found no score. Selection was then empty, and the
    request saved "nothing new" instead of publishing.
  - **Boundary rule.** The code follows the written half-open window rule. It includes articles
    fetched at `since`.
  - **Fix.** The helper now takes the fetch time before building the cache. The default path is
    unchanged. No expected value moved, and each test still exercises the behaviour it is named
    for.
  - **Robustness.** Reading the code shows that the first real morning run after the release can
    select zero articles. In that case the old archive stays untouched, nothing is published or
    kept, and the migration stays pending. The one-time kept copy then happens on the first run
    that publishes.

### Phase 2: a malformed checkpoint stops the morning and is never discarded by a morning save (CK1-CK5)

Independent of Lars's word and of Phase 1. It comes after Phase 1 because both touch
`update/morning.rs`.

**Failing tests first.**

`harvester_io`, `persistence.rs` checkpoint tests:

- `malformed_checkpoint_read_is_typed`: the recovered `since_utc`, the position, and no silent
  `Loaded` with empty records.
- Rewrite `checkpoint_malformed_ron_returns_none` and `checkpoint_invalid_timestamp_returns_none`
  onto the typed read.

`harvester_io`, `morning_archive_tests.rs`:

- Rewrite `record_write_with_an_undecodable_map_keeps_the_recovered_since` as
  `portfolio_record_write_refuses_malformed_checkpoint_without_moving_it`. Expect `Err`, identical
  bytes, and no `.unreadable-` file. Message: "a morning save discarded a damaged checkpoint".
- `desktop_write_sets_checkpoint_and_preserves_unreadable_record_map_aside` stays green, and its
  acknowledgement now names the kept copy.

`harvester_core`:

- `malformed_checkpoint_stops_morning_without_replacing`: morning configured, a windowed archive
  observed, the desktop `since_utc` after `window_until_utc`, and a malformed load. Expect
  `cycle_failed`/`record_unreadable`, and no `SavePortfolioRecord`, no `ArchiveRequested` and no
  poll. Message: "malformed checkpoint was read as having no records".
- `malformed_checkpoint_sets_desktop_notice_and_keeps_since`: the exact text.

`harvester_batch` contract host:

- `malformed_checkpoint_with_records_never_replaces`. The checkpoint file holds two targets'
  records and has a syntax error, and there is an archive at the target. Expect `cycle_failed`
  `record_unreadable`, exit 20, identical target and checkpoint bytes, and no `.unreadable-` file.
- `checkpoint_damaged_before_intent_save_prevents_publication` (review issue 3). The file is
  corrupted between startup and the intent save, using the contract host's fault hook. Expect
  `export_failed` `record_not_saved`, the target untouched, checkpoint bytes unchanged, and the
  other target's record still in the damaged bytes.
- `checkpoint_damaged_before_completion_save_keeps_file_and_reports_checkpoint_not_saved`
  (review issue 3). The file is corrupted after publication, before the completion save. Expect
  `exported` `checkpoint_not_saved` and checkpoint bytes unchanged; the next contract-host run
  stops with `record_unreadable`.

**Planted faults.**

1. Route `Malformed` to `BriefingCheckpointLoaded` with only the recovered value. Caught by
   `malformed_checkpoint_stops_morning_without_replacing`.
2. Give `save_portfolio_record` the `DesktopRecover` policy. Caught by
   `portfolio_record_write_refuses_malformed_checkpoint_without_moving_it` and the intent-save
   contract case.

**Documents in the same commit.**

- `docs/ArchiveExportFormat.md`, checkpoint paragraph:
  - a malformed file stops morning startup with `record_unreadable`;
  - morning saves never move or rewrite a damaged file;
  - a desktop change keeps the file aside, and the target record then starts anew.
- `docs/Architecture.md`.
- DecisionLog entry 1 covers this.

**Checks.**

- The common checks.
- `cargo test -p harvester_core -p harvester_io -p harvester_batch`.
- Clippy for the root and `-p harvester_ui`.
- `cargo test --workspace` only if Phase 1's workspace run was not on the same day without other
  changes (quiet window).
- No IPC change.
- External human testing is optional, on a **scratch output folder** only.

Estimate: 30-40 min.

**2026-12-17 — Phase 2 test correction.** The contract host could return a
synthetic save error. Phase 2 adds test-only modes that damage the checkpoint
immediately before dispatching the intent or completion save, so both cases
exercise the real writer.

### Phase 3: an unreadable start never overwrites runtime state (RS1-RS11)

Independent of Lars's word and of Phases 1-2.

**Failing tests first.** The fixture has two completed jobs, one pending URL and a slim state.

`harvester_io`, `host_bootstrap.rs` tests, using the real `PersistenceWorker` and `EffectRunner`:

- `unreadable_start_never_overwrites_runtime_state` (`cfg(windows)`). This is the decision-5 test,
  and the scenario that SourceReview finding 1 reproduced. Steps:
  1. Hold the state file with `OpenOptions::new().read(true).share_mode(0)` during hydration.
  2. Release it.
  3. Reduce messages that emit `PersistRuntimeState` (startup recovery and a completed fetch).
  4. Run them through the worker and drop the runner.

  Then the bytes must be identical, and a second normal start must restore both jobs and the
  pending URL. Message: "unreadable start overwrote the runtime state file".
- `unreadable_start_injected_failure_never_overwrites`: the same, portable, with the injected
  reader.
- `startup_reads_runtime_state_once` and `partial_read_failure_keeps_jobs_and_pending_together`
  (S3). The injected reader succeeds once and fails on any second call. Expect exactly one read,
  and both jobs and pending back. Message: "runtime state read more than once at startup".
- `transient_read_failure_within_retries_loads_normally`.
- `persistent_read_failure_reports_unreadable_after_all_attempts`: the attempt count and log lines.
- `unreadable_start_settles_article_window_and_still_hydrates_blacklist` (RS10). The window input is
  `Withheld`, not `Pending`. A saved blacklist entry is present in state. The view does not show
  "Loading saved results…".
- `missing_state_grants_writer_and_first_save_creates_file`.

`harvester_io`, `persistence.rs` tests:

- `unparseable_original_is_backed_up_before_saves_resume`: existing, the D11 boundary. It stays
  green, and its notice still ends "runtime saving continues.".
- `unparseable_state_without_verified_backup_reports_recovery_failure` (RS3; review issue 5).
  Inject a backup failure. Expect `Err(RuntimeStateRecoveryFailed)` naming both errors, no writer,
  and identical bytes.
- `failed_migration_refuses_every_publication_until_retry_succeeds` (RS7; review issue 4). Use a
  legacy fixture with links, and an injected link-store write failure. A worker flush and a
  geometry save both refuse, and the bytes are unchanged. Clear the fault, and the next publish
  migrates from the retained bytes. Legacy links are then in the link store, and the state is slim.
- `migration_retry_uses_retained_bytes_not_a_reread`. Replace the active file with other content
  after hydration. The retry still migrates the retained bytes.
- `geometry_save_ignores_whatever_is_on_disk` (advisory). After hydration, overwrite the state file
  with valid content holding a sentinel job. A geometry save then writes the hydrated jobs and the
  new size, without the sentinel. This catches a reintroduced read by any path, not only through
  the injected reader. Message: "geometry save read the state file".
- `geometry_save_after_unreadable_start_keeps_bytes`.
- Rewrite the existing save and load tests onto the typed read and the writer, with the test count
  pinned.

`harvester_batch`:

- `batch_final_save_after_unreadable_start_keeps_bytes`: in-process `persist_cycle_state` without a
  writer.
- `import_recovery_save_is_reducer_emitted_before_arrivals`.
- `import_merged_save_keeps_pending_intake_view_settings_and_recovery_marker` (review issue 7). A
  restart after an import must show the existing and imported jobs, the pending URL, the list mode
  and selected article, and `fetch_time_recovery_done`.
- `import_does_not_admit_restored_history_to_processing`: the existing "only arrivals" behaviour,
  kept.

`harvester_core`:

- `runtime_state_unavailable_sets_notice`: the exact text for both causes.
- `runtime_state_withheld_notice_outranks_checkpoint_status`.
- `unavailable_start_reduces_no_restore_and_no_recovery_persist`.
- `withheld_article_window_counts_as_settled_for_readiness`. This pins the Q5 decision until
  Phase 6.

**Implementation.**

- `read_runtime_state` and `RuntimeStateRecoveryFailed`.
- `RuntimeStateWriter`, with migration authority and the retained original.
- The worker's optional writer.
- The desktop startup order, and the batch builder signature.
- The final save, and import's hydrated base plus the reducer-emitted merged save.
- The geometry effect.
- The reducer message, state and window outcome.
- The batch stdout notice lines.

**Planted faults.**

1. Map an I/O error to `Loaded` with defaults. Caught by
   `unreadable_start_never_overwrites_runtime_state`.
2. Reintroduce a separate pending-intake read. Caught by `startup_reads_runtime_state_once`.
3. Restore the geometry writer's `fs::read_to_string` with `unwrap_or_default`. Caught by
   `geometry_save_ignores_whatever_is_on_disk` ("geometry save read the state file").
4. Let `publish` proceed while `migration_pending`. Caught by
   `failed_migration_refuses_every_publication_until_retry_succeeds` ("publication dropped
   unmigrated legacy links").
5. Map a backup failure to `RecoveredAfterVerifiedBackup`. Caught by
   `unparseable_state_without_verified_backup_reports_recovery_failure`.
6. Treat a parse error as `Unreadable` (too broad). Caught by
   `unparseable_original_is_backed_up_before_saves_resume` ("parse error disabled saving").
7. Write import's merged save from the host with import-only defaults. Caught by
   `import_merged_save_keeps_pending_intake_view_settings_and_recovery_marker`.

**Documents in the same commit.**

- `docs/Architecture.md`:
  - the persistence section: startup read, migration authority, writer capability;
  - import's reducer-emitted saves, which replace the "host-written merged save" description;
  - the no-save session and its notice.
- `docs/CorpusFormat.md`: one sentence saying an unreadable or unrecoverable runtime state is left
  unchanged. No layout change; schema 1 is unchanged.
- `docs/EngineeringDiary.md`:
  - fail-open loaders combined with full-snapshot writers;
  - migration as a hidden second writer;
  - the capability type.
- DecisionLog entry 2, proposed and appended once decided.

**Checks.**

- The common checks.
- `cargo test -p harvester_io -p harvester_core -p harvester_batch`, and
  `cargo test -p harvester_ui`.
- Clippy for the root and `-p harvester_ui`.
- `cargo test --workspace` (quiet window).
- IPC probe: `cargo run -p harvester_ui -- --probe-ipc`. The desktop startup order changed. The
  probe needs a display and the GUI lock, takes about 150 s and writes
  `.local/probe/ipc-report.json`.
- External human testing: recommended after Phase 4, not here.

Estimate: 60-90 min plus the probe. Quiet window: yes.

**2026-12-17 — Phase 3 verification as committed; not yet fully green.**

- `cargo test --workspace -j 1` passed with 1,687 tests, 0 failed and 1 pre-existing ignore
  (`real_corpus_dry_run`), but seven load-sensitive tests were skipped because the machine was not
  quiet. Lars approved the split. The seven skipped tests have **not been run on this change**:
  - the six tests in `crates/harvester_ui_bridge/tests/host_drain_cost.rs`;
  - `driver_flushes_the_trailing_snapshot_without_another_message` in `harvester_ui_bridge`.
- Phase 3 counts as fully green only after those seven pass in a quiet window. The only Phase 3
  edit on their path is the view builder's choice of notice, which now checks whether saving is
  withheld before falling back to the existing order.
- IPC probe: not run. It never reaches the desktop startup code that Phase 3 changed. Three
  windowless `harvester_ui` host tests cover the startup order instead.

**2026-12-17 — Phase 3 fully green.** In a quiet window granted by the Orchestrator, one
`cargo test -p harvester_ui_bridge` run on `6000a89` (20:29–20:30) passed all seven tests listed
above: the driver trailing-snapshot test (lib, 37 passed) and all six `host_drain_cost` tests
(6 passed, 46 s). No budget was changed and nothing was rerun.

### Phase 4: a no-save session does not fetch, queue or export: desktop, plain batch, import (NS1-NS3)

Independent of Lars's word, and needs Phase 3. The morning path is deliberately excluded (Q5): it
moves to Phase 6.

**Failing tests first.**

`harvester_core`:

- `no_save_session_refuses_run_resume_add_urls_and_archive`. Expect none of these effects:
  `PollAllSources`, `EnqueueUrl`, `LoadProcessingConfiguration`, `OpenArchiveDialog`,
  `ArchiveRequested`. The view flags and the reason texts must be exact. Message: "no-save session
  started a fetch". This test also re-verifies the "Verified facts" claim that the list and window
  come from the history.
- `no_save_rules_do_not_apply_to_a_configured_morning_run`. This pins Q5 until Phase 6.

`harvester_batch`:

- `no_save_plain_batch_exits_before_polling`: exit 1, the notice on stdout, no poll attempted.
- `no_save_import_exits_before_importing`.

`harvester_ui_bridge`:

- Regenerate the channel and snapshot fixtures with `UPDATE_UI_FIXTURES=1`.
- `desktop_snapshot_pins_only_rendered_fields` (review issue 8): update the expected set with
  `add_urls_enabled`, `run_disabled_reason`, `archive_disabled_reason` and
  `runtime_state_unavailable_message`, and the count from 22 to 26.
- The IPC version test at 21.

Frontend:

- `App.test.tsx`:
  - the view field list;
  - the Add URLs header button is disabled and has a title;
  - **Ctrl+L does not open the Add URLs dialog when `add_urls_enabled` is false** (review
    issue 8);
  - the Archive button is disabled with `archive_disabled_reason` as its title.
- `RunSurface` tests: Run is disabled with `run_disabled_reason` as its title, Resume's title, and
  the warning line text.

**Planted faults.**

1. Let `PipelineRunRequested` through while withheld. Caught by
   `no_save_session_refuses_run_resume_add_urls_and_archive`.
2. Remove the `add_urls_enabled` check from the Ctrl+L handler. Caught by the Ctrl+L test in
   `App.test.tsx`.

**Implementation.**

- The reducer rules and the view fields.
- IPC 21, in `crates/harvester_ui_bridge/src/ipc.rs` and `frontend/src/ipc/schemaVersion.ts`.
- Frontend rendering in `App.tsx` (header button, shortcut, Archive title) and `RunSurface.tsx`.
  Follow `docs/visual_design/VisualDesignSpec.md`: reserved warning red as for the store refusal,
  and no new colours.
- The plain-batch and import host flows.

**Documents in the same commit.**

- `docs/visual_design/VisualDesignSpec.md`: the no-save line, and the disabled Run, Resume,
  Add URLs (including the shortcut) and Archive.
- `docs/Architecture.md`.
- README, if it lists batch exit codes.
- DecisionLog entry 2 covers this. Its consequences note IPC 21.

**Checks.**

- The common checks.
- `cargo test -p harvester_core -p harvester_batch -p harvester_ui_bridge`, and
  `cargo test -p harvester_ui`.
- From `frontend\`: `npm run check`, `npm run build`, `npm run fmt`.
- Clippy for the root and `-p harvester_ui`.
- `cargo test --workspace` (quiet window).
- The IPC probe (about 150 s).

**External human testing recommended** (Lars, once Phases 3 and 4 are in the working tree he
launches). **Do this only on a build that contains Phase 3. On today's build the same steps erase
the history.**

1. Back up first:
   `Copy-Item C:\Users\larsp\src\web_page_filet_mignon\output\.harvester_state.ron $env:TEMP\harvester_state.backup.ron`.
2. In one PowerShell window, hold the file:
   `$f = [System.IO.File]::Open('C:\Users\larsp\src\web_page_filet_mignon\output\.harvester_state.ron','Open','Read','None')`.
3. Start the desktop with the launcher.
4. Read the notice. Confirm that Run, Resume, Add URLs and Ctrl+L, and Archive are off, each with
   its explanation.
5. Close the desktop, then run `$f.Close()`.
6. Start the desktop again and confirm the article list is back.

Estimate: 45-65 min plus the probe. Quiet window: yes.

**2026-12-18 — Phase 4 verification as committed.** `cargo test --workspace` in a quiet
window (11:08–11:10) passed 1,710 tests, 0 failed, with all seven timing tests run. The IPC probe
(11:53–11:56) exited 0 with report `passed: true`: both gated cases and both ungated cases
passed. The frontend `npm run check` (192 tests) and `npm run build` passed. Not tried: a real
desktop start with the state file locked (the external human test above).

### Phase 5: the blacklist joins the guard (BL1-BL5; S2)

Independent of Lars's word. Needs Phase 3's writer infrastructure.

**Failing tests first.**

- `unreadable_blacklist_never_overwritten`: a Windows exclusive handle plus an injected variant,
  covering a worker flush and the batch final save.
- `unparseable_blacklist_keeps_verified_backup_and_saving_continues`.
- `unparseable_blacklist_without_verified_backup_reports_recovery_failure`.
- `missing_blacklist_grants_writer`.
- `blacklist_unavailable_sets_notice`.
- `missing_blacklist_never_overwrites_a_file_that_appears`.
- `blank_blacklist_reads_as_missing`.
- Rewrite `round_trips_through_disk` and `missing_file_yields_default` onto the typed read.
- Rewrite `blacklist_entry_survives_worker_shutdown` onto the writer.

**Planted faults.**

1. Map the blacklist I/O error to an empty `Loaded`. Caught by
   `unreadable_blacklist_never_overwritten` ("unreadable start overwrote the domain block list").
2. Map a failed backup to a recovered state. Caught by the recovery-failure test.

**Documents in the same commit.**

- `docs/CorpusFormat.md`: the `.domain_blacklist.unreadable-*.ron` backup name, which is covered by
  `.*.ron`. Add a name test in `corpus_manifest.rs`. No schema bump.
- `docs/Architecture.md`.
- `docs/EngineeringDiary.md`: **the blacklist bug fix** (advisory). A parse error used to erase the
  list with no backup, and an I/O error used to empty it on the next flush.
- DecisionLog entry 2 names the blacklist.

**Checks.**

- The common checks.
- `cargo test -p harvester_io -p harvester_core -p harvester_batch -p harvester_engine`.
- Clippy for the root and `-p harvester_ui`.
- `cargo test --workspace` only if none has run since Phase 4 on the same day (quiet window).

Estimate: 20-30 min.

**2026-12-18 — Phase 5 verification as committed.** `cargo test --workspace` (13:22–13:24)
passed 1,714 tests, 0 failed, with the seven timing tests skipped; the review found Phase 5 outside
their paths. In a quiet window granted by the Orchestrator, `cargo test -p harvester_ui_bridge`
(13:25) then passed all seven. Not tried: a real desktop start with a damaged or locked block list.

### Phase 6: NEEDS LARS. The morning run in a no-save session fails the cycle with `runtime_state_unreadable` (MR1-MR2; D10, Q5)

**Do not implement before Lars's own word.** It changes a result-line value that is shared with
AI_portfolio. Nothing else depends on it. Without it, the morning run behaves as described in "The
morning run with unreadable runtime state before Phase 6".

**Question for Lars.**

> May the morning result line gain the reason value **`runtime_state_unreadable`**?
>
> It is reported with status **`cycle_failed`** and exit code **20**. It is reported when the
> Harvester's saved history could not be read, or could not be safely recovered, at the start of a
> morning run. In that case the run fetches nothing, publishes nothing, and leaves `archive.md` and
> its processed mark untouched. The saved history file is left as it was, so a later run has
> everything back.
>
> Row 20 of the exit-code table in `docs/ArchiveExportFormat.md` would read (same columns: Exit code
> | Status | Effect):
>
> `| 20 | `cycle_failed` | A run-level failure held back publication. The ordered gate checks `interrupted`, `runtime_state_unreadable`, `result_store_unavailable`, `saved_results_unavailable`, `quota_halted`, then `total_failure` of source polls. |`
>
> If you say no, the morning run keeps publishing in that situation. It never saves the history,
> so nothing is erased. But the archive can miss articles that other runs fetched since the last
> confirmed archive, and it can include articles fetched again.

AI_portfolio's readers already accept unknown reason tokens. AI_portfolio confirms the meaning
before the value reaches `morning`.

**Failing tests first.**

- `harvester_core`:
  - `no_save_morning_fails_cycle_with_runtime_state_unreadable`. Check the gate order: after
    `interrupted`, before `result_store_unavailable`. Expect no `PollAllSources`, no
    `ArchiveRequested`, and the record and window resolution as normal.
  - `no_save_session_rules_apply_to_morning`, replacing Phase 4's pin.
- `harvester_batch` contract host:
  - `no_save_morning_leaves_target_untouched`: exit 20, the result-line reason, identical target
    and sidecar bytes, and `cost_usd` per the contract when the run never started work.
  - `recovery_failure_morning_reports_the_same_reason`.
- A byte-exact result-line fixture, `cycle_failed` with `runtime_state_unreadable`, under
  `crates/harvester_batch/tests/fixtures/result_line/`.

**Implementation.**

- `BatchArchiveReason::RuntimeStateUnreadable`.
- The gate fact `runtime_state_withheld`.
- The batch host skips the cycle once the window is ready and goes straight to the gate.
- Drop Phase 4's morning exception from the reducer rules.

**Planted fault.** Restore the Phase 4 exception for configured morning runs. Caught by
`no_save_morning_fails_cycle_with_runtime_state_unreadable` ("no-save morning run polled or
published").

**Documents in the same commit.**

- `docs/ArchiveExportFormat.md`: the row above, and the fixture list.
- `docs/Architecture.md`.
- DecisionLog entry 3.

**Checks.**

- The common checks.
- `cargo test -p harvester_core -p harvester_batch`.
- Clippy for the root and `-p harvester_ui`.
- `cargo test --workspace` (quiet window), because the reducer rules change for every host.

Estimate: 25-35 min.

**2026-12-13 — Lars's word on D10.** Lars answered "Task 11: A": the dedicated
`runtime_state_unreadable` reason, as proposed above. The DecisionLog entry (2026-12-13 "A morning
run whose saved history cannot be read publishes nothing") was appended in its own docs commit
ahead of the code, so this phase's commit no longer adds DecisionLog entry 3. Lars was shown three options:
allow the new reason; publish anyway without saving; reuse an existing reason. He was told that the
portfolio workflow accepts any reason value and would show "Harvest failed: cycle_failed,
runtime_state_unreadable." without a hint, and that until this phase ships a morning run with an
unreadable history still publishes but never saves. The entry does not cover changes in the
portfolio workflow, other exit-code changes, or the last-good copies. Phase 6 still needs
its own go from the Orchestrator, and needs Phase 3 (the typed startup read) and Phase 4 first.
Until it ships, the morning run behaves as described in "The morning run with unreadable runtime
state before Phase 6".

**2026-12-18 — Phase 6 verification as committed.** Lars gave the go directly. With the machine
checked quiet (no other build, CPU 11 %), `cargo test --workspace` (14:00–14:02) passed 1,728
tests, 0 failed, with all seven timing tests run. `-p harvester_ui` 13 passed; clippy for the root
and `-p harvester_ui` and fmt are clean. Not tried: a real morning run with an unreadable history
(agents never run launchers).

### Phase 7: NEEDS LARS, optional. Last-good runtime-state copies (LG1-LG3; D6)

**Do not implement before Lars's own word.** Every other phase is unchanged if he says no.

**Question for Lars.**

> May the Harvester keep two extra copies of its saved history?
>
> - **`C:\Users\larsp\src\web_page_filet_mignon\output\.harvester_state.last-good.ron`**
>   (in general `<output folder>\.harvester_state.last-good.ron`). It is the saved history as it
>   was just before the most recent save. It is written at **every** save of the saved history:
>   during runs that is up to about once every 2 seconds, and otherwise at each change. Each write
>   replaces the previous copy.
> - **`C:\Users\larsp\src\web_page_filet_mignon\output\.harvester_state.session-start.ron`**. It is
>   the saved history exactly as it was read when the Harvester (desktop, batch or import) last
>   started. It is written **once per session**, at the first save of that session, and replaces
>   the previous session's copy.
> - **Size.** Each copy is a byte-for-byte earlier version of `.harvester_state.ron`, so each is the
>   same size as that file at that moment. Together they use about twice the size of
>   `.harvester_state.ron`. *This is an estimate. Nobody has measured the real file. The codebase's
>   own scale test uses 12,000 jobs, which suggests a few MB, also unmeasured.* Every save during a
>   run writes about twice as much as today.
> - **Use.** Neither copy is ever read back automatically. They exist so that you, or a future
>   repair mode, can restore history by hand after something went wrong. Nothing appears in the
>   app.
> - **Your choices.**
>   - (a) Both files, as above.
>   - (b) Only the session-start copy. This is the cheapest: one write per session.
>   - (c) Neither.
>   - Writing the last-good copy less often (for example at most every 10 minutes) is also
>     possible.

**Failing tests first.**

- `publish_keeps_previous_generation_as_last_good`: the bytes equal this writer's previous publish.
- `first_publish_writes_startup_bytes_as_session_start_and_last_good`.
- `file_replaced_between_hydration_and_publish_is_never_copied` (review issue 9). Replace the active
  file after hydration. The first publish writes the *retained* startup bytes, and the replacement's
  bytes appear in neither copy. Message: "a file not verified by this writer became a kept copy".
- `startup_migration_does_not_change_the_session_start_copy`: the copy equals the pre-migration
  retained bytes.
- `no_session_start_copy_after_recovered_or_missing_start`. After `RecoveredAfterVerifiedBackup`
  the dated backup is the copy. After `Missing` there is nothing to keep.
- `copy_failure_is_logged_and_does_not_block_publish`.
- `migration_cleanup_never_removes_last_good`.
- The `corpus_manifest.rs` name test for both names.

**Planted fault.** Take the copy by reading or hard-linking the current file at the path. Caught by
`file_replaced_between_hydration_and_publish_is_never_copied`.

**Documents in the same commit.**

- `docs/CorpusFormat.md`: the two names, and that they are internal state matched by `.*.ron`. No
  schema bump, because article classification is unchanged.
- `docs/Architecture.md`.
- DecisionLog entry 4.

**Checks.**

- The common checks.
- `cargo test -p harvester_io -p harvester_engine`.
- Clippy for the root and `-p harvester_ui`.
- External human testing: Lars measures the sizes once:
  `Get-ChildItem C:\Users\larsp\src\web_page_filet_mignon\output\.harvester_state*.ron | Select-Object Name, Length`.

Estimate: 25-35 min.

## What Lars does to reach the morning run, in order

No agent step touches `morning` or `C:\Users\larsp\src\harvester-morning`. Until Lars advances
`morning`, the morning run keeps its current behaviour, including both bugs (D12).

1. **Answer the two Lars questions** (Phase 6 token, Phase 7 copies). Phases 1-5 wait for neither.
2. **Check unknown U3 yourself.** Do it read-only, with no Harvester running. The documented launch
   policy says the morning run uses `C:\Users\larsp\src\web_page_filet_mignon\output`. Run:
   `Select-String -Path C:\Users\larsp\src\web_page_filet_mignon\output\.briefing_checkpoint.ron -Pattern 'ai_portfolio'`.
   - A match means the first morning after step 5 keeps one extra copy (D9).
   - No match means the target seeds fresh, and its old archive is kept aside unless the sidecar
     confirms it.
3. **AI_portfolio check first.** Lars, or the Orchestrator on his word, has the AI_portfolio lane
   confirm the cross-repo note below.
4. **Orchestrator go for a release commit** on `main` containing Phases 1 and 2, with full checks
   green (`cargo test --workspace`, quiet window).
5. **Advance `morning`.** Lars, or the Orchestrator on Lars's word, runs this from
   `C:\Users\larsp\src\web_page_filet_mignon`:
   `.\scripts\Advance-MorningBranch.ps1 -Commit <hash>`.
   The next morning launch fast-forwards and rebuilds the morning checkout itself.
6. **First morning after the advance.** Expect `previous_kept` naming one
   `archive-unprocessed-<stamp>.md` in the AI_portfolio folder, and the new archive published. This
   copy is D9's (if step 2 found a record). It is expected, not a fault.
7. **Second morning.** Expect `previous_kept: null` when AI_portfolio processed the previous
   archive.
8. **Later, the runtime-state guard.** Advance `morning` to a commit containing Phase 3, and
   Phases 4-5 if ready, using steps 4-5 again.
   - This removes the erasure from the morning run.
   - Without Phase 6, an unreadable start still publishes an archive that can miss or repeat
     articles. See "The morning run with unreadable runtime state before Phase 6" for what it
     reports and costs.
   - If Lars approved Phase 6, include it after AI_portfolio confirms the token.
9. **If Lars approved Phase 7:** after the next run, measure the copies with the Phase 7 command.

## Cross-repo note for the AI_portfolio lane (S7)

1. **Replacement needs confirmation.** The morning run now replaces `archive.md` only when
   `archive.md.processed` has confirmed it. A seeded start or the desktop checkpoint never
   confirms. Expect `previous_kept` to be non-null whenever the previous archive was not confirmed.
2. **One extra kept copy.** One extra `archive-unprocessed-<stamp>.md` appears on the first
   publication after the release, even when the sidecar already confirms. This is a one-time
   migration.
3. **Cleanup.** Kept copies accumulate in the AI_portfolio folder. The Harvester has no cleanup
   rule and does not invent one. Does the lane want one, on its side or by asking the Harvester?
4. **`record_unreadable` widens.** That reason (exit 20) now also covers a damaged checkpoint file.
   A damaged file found during an intent save gives `export_failed` `record_not_saved`. After
   publication it gives `exported` `checkpoint_not_saved`.
5. **Mixed builds.** An older Harvester build that re-saves the record drops the new confirmation
   fields. The record then counts as unconfirmed: one more kept copy, never a lost archive.
6. **Possible new reason.** If Lars approves Phase 6, a later release reports
   `runtime_state_unreadable` (exit 20) when the Harvester's saved history could not be read.
   Until then, such a run reports as it does today.

## Coupled documents

| Document | Change | Phase |
|---|---|---|
| docs/ArchiveExportFormat.md | Seeded start never confirms; evidence; historical on-disk name; one-time kept copy; malformed checkpoint and morning saves; reason row 20 | 1, 2, 6 |
| docs/Architecture.md | Morning window and dialog wording; one publisher disposition; checkpoint edit policies; startup read, migration authority, writer capability; import's reducer-emitted saves; no-save session; blacklist; last-good copies | 1-7 |
| docs/plans/Plan.MorningBatchRun.md | Dated correction note, appended; history not rewritten | 1 |
| docs/CorpusFormat.md | Unreadable state left unchanged; blacklist backup name; last-good names; no schema bump | 3, 5, 7 |
| `harvester-corpus.json` generation and tests | No marker change (`.*.ron` covers every new name); name tests in `corpus_manifest.rs` | 5, 7 |
| docs/visual_design/VisualDesignSpec.md | No-save warning line; disabled Run, Resume, Add URLs (and Ctrl+L) and Archive | 4 |
| docs/EngineeringDiary.md | Archive-confirmation lesson; fail-open loader and migration lesson; blacklist bug fix | 1, 3, 5 |
| docs/DecisionLog.md | Entries below, appended when decided | 1-2, 3-5, 6, 7 |
| README.md | Batch exit-code note, if it lists them | 4 |
| Agents.md | No change | - |

No `CORPUS_SCHEMA_VERSION` bump, no `export_schema` change, and no result-line `v` change. Desktop
IPC moves from 20 to 21 in Phase 4.

## DecisionLog entries to propose

Lars or the Orchestrator decides. Entries 3 and 4 need Lars. Each is appended in the commit of the
behaviour it records, and is written without plan phase numbers.

1. **A morning archive is replaced only on the portfolio's own confirmation.**
   - The window start (seeded from the desktop checkpoint, from a sidecar, or after a recovered
     publication) and the portfolio's confirmation are separate facts. Only a valid processed mark
     recorded for the target authorizes replacement.
   - The publisher accepts only that confirmed disposition.
   - Records written before this rule, re-saved by an older build, or with a publication an older
     build started count as unconfirmed for their next publication.
   - A damaged checkpoint stops the morning run with `record_unreadable`. Morning saves never move
     or rewrite it.
   - Never: replace without recorded confirmation; let a null mark remove confirmation; discard a
     damaged checkpoint from a morning save.
   - Refines 2026-11-27 "The morning feed has its own starting mark", and records that
     docs/plans/Plan.MorningBatchRun.md's seeded-replacement rule contradicted it.
2. **Saved history that could not be read is never overwritten.**
   - If the runtime state, or the domain block list, cannot be read or safely recovered at startup
     after retries, the session saves none of that file and says so.
   - Migration and every save go through one writer that only a successful startup read creates.
     The writer never re-reads the file to build a save.
   - A desktop session without its history does not fetch, queue URLs or export, and a plain batch
     or import exits before working.
   - Parse errors with a verified backup keep 2026-10-01.
   - Consequences: desktop IPC 21. Import's saves are reducer-emitted.
   - Never: construct a runtime-state writer from anything but the startup read; publish while a
     required migration is pending.
   - Refines 2026-10-01 (states its boundary) and 2026-09-18 "Host persistence is a reducer-emitted
     effect".
3. **(Needs Lars) A morning run whose saved history could not be read fails the cycle with
   `runtime_state_unreadable`.** Refines the batch archive contract.
4. **(Needs Lars) Runtime state keeps a last-good copy and a session-start copy, written only from
   bytes the writer verified.** This is a new kind of kept file. Never read back automatically.

## Open questions

1. **How the no-save action settles the article-window startup input.** This arose from review
   issue 6 combined with the Q5 decision. Codex asked for it to be settled "as unavailable". Using
   the existing `Failed` would make the morning gate report `saved_results_unavailable` now: the
   stand-in reason the Orchestrator rejected.
   - The plan adds a `Withheld` outcome. The desktop renders it as unavailable, and readiness treats
     it as settled, so the morning outcome is unchanged until Phase 6.
   - *Recommendation:* keep `Withheld`. If the Orchestrator prefers `Failed`, Phase 3 changes the
     morning reason, and that would have to be put to Lars like Phase 6.

The settled items (Q1-Q10) and the two Lars questions are recorded above. No other question is
open.

## Needs Lars's own word

- **N1 (Phase 6):** a new result-line reason value, `runtime_state_unreadable`. See the "Question
  for Lars" block there.
- **N2 (Phase 7):** last-good copies. Options: two files, only the session-start copy, or neither.
  See the "Question for Lars" block there.

Phases 1-5 work unchanged whatever Lars answers to N1 and N2.
