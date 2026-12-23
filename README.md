# web_page_filet_mignon
Serve your LLM the premium cut. `web_page_filet_mignon` is a Rust workspace
for collecting web pages, extracting clean text, triaging and summarizing
articles, and exposing the resulting corpus through batch and desktop tools.

You need an OpenAI API key, but the costs are intentionally kept low by pushing as much work as possible into deterministic processing.

The supported desktop experience is a Tauri window backed by the Rust core and
the built frontend. Deterministic processing keeps API use and costs bounded.

## Repository tour

- `crates/harvester_core` — domain state, reducer/update logic, pipeline
  messages, and view snapshots
- `crates/harvester_engine` — fetching, extraction, persistence, and LLM
  workflows
- `crates/harvester_io` — runtime paths, host bootstrap, run locking, and
  effect execution
- `crates/harvester_ui_bridge` — the restricted desktop IPC contract and
  snapshot projection
- `crates/harvester_ui` — the non-default Tauri desktop host
- `crates/harvester_batch` — batch-oriented ingestion and export host
- `crates/engine_logging` and `crates/openai_provider_kit` — shared workspace
  support crates
- `frontend/` — the separately built desktop frontend
- `scripts/` — launchers and supporting PowerShell utilities
- `docs/` — architecture, security, corpus format, plans, and engineering
  history

## Prerequisites

- Rust toolchain with `cargo`
- Node.js/npm for the desktop frontend
- Microsoft Edge WebView2 Evergreen Runtime for the Tauri desktop window
- PowerShell 7

## API keys

From PowerShell under the Windows account that will run Harvester, store each key
in Windows Credential Manager.

```powershell
cmdkey /generic:Harvester/OpenAI /user:harvester /pass
cmdkey /generic:Harvester/BraveSearch /user:harvester /pass
```

Each command prompts for the key value. Paste or type it at the prompt. Use
Harvester-specific keys with provider spending limits.

Both launchers ask Harvester to read the stored keys at startup. Starting either
binary directly without the launcher flag leaves it key-free. At startup the
batch prints the status of each credential, including the character count and
encoding for a found key. When a launcher asked for stored keys, the desktop
header shows a single line such as `Keys: OpenAI found, Brave missing`; each
key is `found`, `missing`, or `unreadable`. Started without the launcher flag,
the desktop shows no key line.

Every Brave source uses `Harvester/BraveSearch`. New entries in
`output/.sources.ron` omit `api_key_env`. Older entries still load, and the poll
worker logs the source IDs that carry an ignored key name once per run. If the
Brave key is missing, only Brave sources due for a search report a failure.
Recently searched Brave sources still skip, and other sources continue polling.

## Common Commands

Build the workspace:

```powershell
cargo build
```

Run the Tauri desktop UI:

```powershell
.\scripts\Start-HarvesterUi.ps1
```

Launch one command-line cycle (poll, download, synchronous processing, then exit):

```powershell
.\scripts\Start-HarvesterBatch.ps1
```

With no arguments, the batch launcher builds the working tree and supplies the
fixed stored-key flag. External scheduling starts a new process for each cycle. Run
`harvester_batch --help` for browser-page import and checkpoint commands.

The unattended morning run uses the local release branch `morning`.
Before the first run, create it at the commit on `main` whose full checks passed
and which the Orchestrator named in `advance morning to <hash>`. Use the same
command for each approved fast-forward. It prints the old and new commit hashes.

```powershell
.\scripts\Advance-MorningBranch.ps1 -Commit <hash>
```

Run the morning batch and write the portfolio archive:

```powershell
.\scripts\Start-HarvesterBatch.ps1 --archive-out C:\Users\larsp\src\AI_portfolio\archive.md
```

The launcher accepts only `--archive-out <absolute path>` or `--archive-out=<absolute path>`.
The target's parent directory must exist, and the target must be outside the batch
output directory. A morning run requires the stored OpenAI key. A missing Brave
key counts as a failed source and other sources still poll. The morning run
prints and logs the ID and reason for each failed source.

The launcher manages `C:\Users\larsp\src\harvester-morning` as a separate clone
of the local `morning` branch. Commits on `main` take effect in the morning run
when the release branch advances. The launcher creates the clone on the first
run and accepts only fast-forward updates. It uses `cargo build --locked` to
build the batch executable there, then runs it with the main repository's
output, sources, contexts, and prompts.

The launcher or batch executable ends each reported morning outcome with one
ASCII line in the form `HARVESTER_RESULT {json}` with `"v":2`. Exit codes are 0 for `exported`, 10 for
`nothing_new`, 20 for `cycle_failed`, 21 for `export_failed`, 22 for a held output
lock, 23 for `update_failed`, 24 for `build_failed`, and 2 for `usage_error`.
Exit 24 also covers an executable that the launcher cannot start.
The JSON includes the commit hash, archive path, window bounds, source and
article counts, and estimated OpenAI cost when available. The `left_out` array
names articles missing required results by URL, title and reason, even on a
`nothing_new` morning. A selected article with no readable document or
replacement from its folded group appears there as `article_unavailable`.
If none survive, the run reports `nothing_new` (exit 10) and preserves the
previous archive and checkpoint. Later mornings skip articles already reported
as left out for that target. If the AI provider refuses the API key (HTTP 401 or 403),
the run ends with `cycle_failed` (exit 20) and reason `ai_access_refused`.
It publishes nothing and records no new omissions. Check the key and start
another run to retry unfinished articles. A quota, provider-credit, or repeated rate-limit halt
gives `cycle_failed` with reason `quota_halted`.

Three connection or system failures without a successful article request
stop new AI requests for the run. The morning reports `cycle_failed` (exit 20)
with `ai_unavailable`. Try another run later.

An isolated connection or system failure lets other articles go through.
Before the result line, the batch prints how many articles are waiting and
lists their URLs. A waiting article can appear in a later morning archive
even if it predates that archive's start. It stays eligible for replay until
the portfolio confirms an archive containing it. If processing still fails
after seven days from fetch (or from the first wait for an undated article),
the run names it in `left_out`. A recovered article that falls below the
cutoff or is excluded counts toward archive coverage and leaves the waiting
list without appearing in `left_out`. If its saved article is gone, the run
names it as `article_unavailable`.
Content failures such as validation errors still appear in `left_out`.

If the AI worker stops, the morning run reports `cycle_failed` (exit 20) with
`ai_unavailable`. Restart Harvester to restore AI. If processing cannot load
its configuration or article list, even partway through a run, the reason is
`saved_results_unavailable`. Both failures preserve the previous archive,
sidecar and checkpoint and record no articles as left out. A healthy run
can retry them. After 15 minutes without a model reply while requests are
outstanding, the morning run ends `cycle_failed` (exit 20) with reason
`cycle_stalled`; an interrupted run reports `interrupted` instead.

A morning run whose saved history could not be read ends `cycle_failed`
(exit 20) with `runtime_state_unreadable` and
publishes nothing. A missing or unreadable source list also ends the morning run
with `cycle_failed` (exit 20) and reason `source_registry_unreadable`. The archive,
processed sidecar and checkpoint are preserved as they stood after startup
reconciliation. A valid empty source list can still publish articles already in
the corpus. The binary updates the checkpoint after publication.
Plain batch and saved-webpage import exit 1 if saved history cannot be read or
safely backed up. Both print the history notice to stdout before any source poll
or import.
See [Archive Export Format](docs/ArchiveExportFormat.md#batch-result-line).

Each cycle shows a compact progress block with elapsed time, cost so far, and
remaining work for source scanning, downloading, triage, summaries and scoring.
Counts match the desktop and exclude reused work; stopping shows work done.
Terminal output redraws in place; redirected output prints stage-status changes,
the start of stopping, changed forced updates and a 60-second heartbeat. Count-only
changes wait for the next update; identical lines are suppressed. The former
`--verbose-progress` and `--ascii-progress` options are removed.

The plain batch summary labels newly created jobs as **queued URLs**. It counts
downloads, triage, summaries and scoring completed or failed during this run.
The batch exits 1 if something failed and there was no new download or new
model result. Saved downloads, reused results and successful polls do not
count as new work. A poll failure counts only when at least one source was
scanned and every source failed. Processing that could not start or continue
and a halt in AI requests also count as failures. The summary groups source
errors and explains processing failures and AI halts, even if other work succeeded.

Mixed results, an idle run and a run with only held URLs exit 0. With no API
key or triage model at startup, the batch can still poll and download normally.
An unreadable source list, a missing list specified with `--sources`, a refused
result store or a failed final result save gives exit 1 even if work succeeded.

In a plain batch, press Ctrl+C once to prevent new downloads and AI requests.
Harvester lets work already running finish, saves the results and keeps late
source replies for the next Full run. If there is no active work, it returns
immediately. A second Ctrl+C exits immediately, even during shutdown. Both
interrupts use exit code 130. If the no-progress watchdog ends the drain,
Harvester reports the stall, prints the final summary and still exits 130.
Other fatal batch errors keep exit code 2.

Each runtime save keeps downloads still waiting to start. Closing the desktop
window waits up to 10 seconds for the latest runtime save. If that times
out, Harvester logs a warning and closes. After a timeout, a crash or a
second Ctrl+C, recovery starts from the last completed save. The next Full
run queues each waiting URL once before polling and skips saved successes.
Downloads already marked as started are excluded from retry, so a forced
exit can lose them. If a download started just after the saved state, a
retry can leave a second file.

Once a run starts 500 downloads, any remaining URLs wait for the next Full run.
Harvester queues those URLs before new discoveries and reports the count in the
batch summary and desktop run-finished notice. Held URLs do not count as failures.

Checkpoint commands are `--set-checkpoint <RFC3339>`, `--set-checkpoint-now`,
`--clear-checkpoint` and `--show-checkpoint`. The old `--set-briefing-since`,
`--set-briefing-since-now`, `--clear-briefing-since` and `--show-briefing-since`
spellings remain accepted as hidden aliases. The file remains
`.briefing_checkpoint.ron`. Manual exclusions last until an export, a desktop
edit or a checkpoint command saves a different checkpoint.

If an edit moves a damaged checkpoint aside, it reports the kept copy on
stderr. `--show-checkpoint` still prints the recovered date or `NONE` to
stdout. For a malformed file, stderr names the file and parse position and
explains that the morning run stops until the checkpoint is changed. For
an unreadable file, stderr reports the read error.

The launchers can start unattended under the Windows account that stored the
keys. Any process running as Lars, including an LLM coding agent, can now read
the entries directly without a human gate. The only remaining guard against
agents reading the entries is the `Agents.md` rule that agents never obtain
API keys. Agents use the key-free build and test paths. If either legacy key
environment variable is set at any scope, the launchers warn that Harvester
ignores it.

## Harvester Output

The Harvester tools operate on an `output/` directory containing harvested article markdown files plus derived caches such as:

- `harvester-corpus.json`
- `.sources.ron`
- `.summary_cache.ron`
- `.triage_cache.ron`
- `.source_log-YYYY-MM.jsonl`, which source offered each link and what became of it
- `.archive_history/`, a copy of every published morning archive

To see what each source contributed and how much the archive grew, run the
read-only report. Its help text describes the classes file.

```powershell
.\scripts\Show-SourceReport.ps1 -OutputDirectory output -From 2027-01-11 -To 2027-01-24 -Classes <file>
```

To check a new source list before using it, without polling anything:

```powershell
cargo run -p harvester_io --example check_sources -- <file>
```

`harvester-corpus.json` is the public corpus format marker for applications
that read the output folder directly. Its `schema_version` is the compatibility
signal for the article layout. External readers should treat root `*.md` files
and `linked/*.md` files as article records, and should treat hidden `.ron` files
as Harvester-internal state. See [docs/CorpusFormat.md](docs/CorpusFormat.md).
The editable source registry is stored as `output/.sources.ron` by default, so
backing up the output directory also preserves the configured web sources.

Settings that limit what a source brings:

- `max_urls_per_poll` on any source: links passed on per run. `Some(0)` is trial
  mode: the source is polled and recorded, but nothing is passed on or remembered.
  A trial search is still a paid request.
- `max_age_days` inside a feed's `Rss(...)`: older items never enter. Left out, it
  is 7. Example: `Rss(feed_url: "https://example.com/feed", max_age_days: Some(3))`.

A new feed starts at its first real run and never passes on its earlier history.
If a feed's address changes, give it a new `id` so that it starts afresh. Brave
searches stop at 1,000 accepted requests in a calendar month, and trial searches
at 850.

For day-to-day use across multiple worktrees, each worktree runs its own binaries against its own `output/` folder.

## Documentation

- [docs/ApplicationDescription.md](docs/ApplicationDescription.md)
- [docs/Architecture.md](docs/Architecture.md)
- [docs/CorpusFormat.md](docs/CorpusFormat.md)
- [docs/PromptContextFiles.md](docs/PromptContextFiles.md)
- [docs/ThreatModel.md](docs/ThreatModel.md)
