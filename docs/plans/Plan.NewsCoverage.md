# Plan: more of the important news reaches AI_portfolio

**Status (2026-12-27): Phases 1-4 and 2b are live. Phase 5's trial searches have run since 24 December and
are not yet judged. The baseline is being recorded.** No phase starts without its own go from Lars. Written from commit `814f609`; code references were read there.

This repository is public. The plan names public outlets and general industry terms only. Anything
that says what is owned, watched or believed stays in the private audit folder
(`C:\Users\larsp\harvester-audit-2026-12\audit\`).

## In plain language

**The problem.** AI_portfolio learns about the world mainly from the archive Harvester hands it. An
audit of 30 November to 13 December 2026 listed 67 must-see news events. Harvester delivered 34 of
them (51%) in time with the deciding fact. The other 33 were lost here:

| Where it was lost | Events |
|---|---|
| Never found | 18 |
| Found, but the download failed | 2 |
| Saved, but the AI summary left the fact out | 7 |
| Summarised, but not selected for the archive | 6 |

**The approach.** First record what every source brings. Then repair searches that return nothing,
add a few open news feeds and general theme searches, and measure for two weeks. Techmeme, a free
overview of the day's technology news, is the independent check during those weeks and becomes a
source afterwards if it would have helped. Fuller summaries come last.

**What to expect.** Not a jump to 100%. Of the 18 never-found events, the audit judged that 5 would
probably have passed the later steps too, 3 probably not, and 10 were unclear. Five more would have
meant 39 of 67 (58%).

**What Lars will notice**

- After Phases 1-4: nothing in the morning brief, apart from an occasional article that used to be
  left out. The groundwork is invisible.
- After Phase 7: more articles, at most about a third more, and more news on themes instead of
  company names.
- After Phase 8: a short report saying which new sources earned their place. The rest are removed.
- After Phase 9, from about mid-February: articles found through Techmeme, if Phase 8 shows that it
  would have added must-see events.
- After Phase 10: summaries that no longer stop mid-sentence and that keep more figures from long
  articles.

**What only Lars can do**

| Step | Phase |
|---|---|
| Approve the theme search phrases, word for word (done 2026-12-23; any new wording needs a new approval) | 5 |
| Edit the live source list `output\.sources.ron` (an agent prepares the exact file) | 5-9 |
| Start every live run: launchers, real searches and paid AI calls | all go-lives |
| Accept the keep/remove result | 8, 9 |
| Approve the decision-log texts (Phase 5's was approved 2026-12-23) | 3, 5, 9 |

Agents write code and tests, make keyless trials and
prepare files.

## The phases at a glance

| # | Outcome | Kind | Goes live by |
|---|---|---|---|
| 1 | Harvester records where every link came from and what became of it | code | merge to `main` |
| 2 | Every morning archive is kept, and a report shows what each source delivered | code, script | merge to `main` |
| 2b | The report counts desktop sessions as well as morning runs | script | merge to `main` |
| 3 | A feed can no longer pass old news off as new; searches have a monthly ceiling | code | merge to `main` |
| 3b | Only if days are skipped: searches look back over the gap | code | merge to `main` |
| 4 | A paid summary is no longer thrown away over a trivial flaw | code | merge to `main` |
| 5 | Silent searches are repaired; theme searches are tried out | source list | Lars |
| 6 | The feeds are chosen on evidence | keyless trial | trial entries only |
| 6b | Only if the trial shows the need: broad feeds are narrowed by headline words | code | merge to `main` |
| 7 | The chosen sources go live, then everything is frozen | source list | Lars |
| 8 | Two weeks are measured; sources that add nothing are removed | analysis | Lars |
| 9 | Only if Phase 8 shows a gain: Techmeme becomes a source | code, source list | merge to `main`, Lars |
| 10 | Summaries keep more facts and stop cutting points mid-sentence | code | merge to `main` |
| 11 | The summary change is checked and the plan is closed | analysis, docs | - |

Order rules:

- Before Phase 7 there must be a baseline of **at least seven covered days and two complete Luna archive
  windows** (all defined in Phase 2b). Desktop sessions count for the days, but only morning runs
  give archives. Trial sources do not disturb the baseline, because they pass nothing on.
- A phase is **live** when both the desktop app and the morning run are built from code that has it.
- **No new feed enters the live list, not even on trial, until Phase 3 is live in both
  kinds of run.**
- Phases 1-4, 3b and 6b go live before the measured weeks, Phases 9 and 10 after them.
- **Techmeme comes before the summaries.** Finding missed events has priority. The summary comparison
  then has Techmeme running both before and after, so the two changes cannot be confused.
- Phase 5's reading work can run at any time. Phase 6's keyless trial needs Phase 1's code, but not
  Phase 1 live.

**Calendar.** Lars starts the desktop app about two days out of three and a morning run about every
third day. The dates below follow from that. **L** is the first morning run that rates articles with
GPT-6 Luna, which came to `main` on 27 December (`fb69343`).

| Step | When |
|---|---|
| Baseline days are recorded | since 23 December, when the first desktop session with Phases 1 and 2 ran |
| Seven covered days | 29 December at the earliest; 23-27 December are covered |
| Kept archives of 23 and 25 December | rated by GPT-5.4 nano, so they do not count for the baseline |
| First Luna archive | L, expected 28-29 December. Its window starts on 25 December |
| Second Luna archive, which ends the baseline | about L + 3 days, so about 1 January |
| Trials (Phases 5 and 6) | alongside the baseline |
| New list and three settling runs, one of them a morning run | about 4 days more |
| Measured weeks | the next Monday, not before 11 January |

| Baseline ended and Phase 7's list ready | Measured weeks | Freeze ends |
|---|---|---|
| by 6 January | 11-24 January 2027 | 26-30 January |
| 7-13 January | 18-31 January | 2-6 February |
| later | one week later for each week | the same |

**11 January is the earliest start.** It also needs Phase 6 to be built and tried by then; otherwise
18 January is the one to expect. Techmeme follows the end of the freeze.

## Facts this plan rests on

Checked in the code and in the audit's private copy of the run log (three runs, 20-22 December).
Facts about Techmeme were checked on its site on 22 December.

**Searches that return nothing**

- `brave-watch-ai-labs` returned 0, 1 and 0 results. It asks for 14 names, past day only.
- A second search, for chip companies, also has 14 alternatives. It returned 0, 0 and 3 although it
  looks back a **week**. A third, about space, has 15 and returned the same 8 each time.
- No other enabled search has that many alternatives. The other week-long searches returned 27-50.
- So the number of alternatives is the leading suspect, and the past-day window alone is not a
  sufficient explanation. This is a pattern, not proof; Phase 5 tests it.
- Total query length does not fit: the longest of the three returned the most.

**Feeds that bring little**

- Of the five RSS feeds, only Google Alerts brought anything in those three runs. It returned 20
  items, all new, every time, so its own window is probably too short and it may be losing items.
- VentureBeat refused all three polls (HTTP 429). AI Business, Epoch AI and the NVIDIA blog had
  nothing new.

**Techmeme**

- Its feed holds 15 items covering about six hours, so one poll a day would miss most of the day. The
  dated daily page has to be read instead.
- Each item names the original publisher's address, separately from Techmeme's own. Techmeme's own
  link opens a page with 47 headlines, which is useless as an article.
- 7 of the 15 stories came from Bloomberg, the Financial Times and the New York Times, so many
  downloads will be refused.
- Its robots file closes these paths to all programs: `/r2/`, `/r/`, `/goto/`, `/gotos/`, `/igoto/`,
  `/igotos/`, `/do/`, `/search/`, `/timeline/`, `/track/` and `/*.jpg`. The feed is allowed.
- No terms of use were found, so nothing clearly permits or forbids automated reading.

**How often Harvester runs** (saved AI answers and articles, 20 November - 23 December)

- 33 of 34 days had a run. The exception was Sunday 13 December. An ordinary day's run saved 108-162
  articles, whichever kind it was.
- Since the first ordinary morning run on 29 November, morning runs came 2-5 days apart. All other days
  with a run were desktop sessions.
- Both kinds poll the same sources, share the same memory of seen links and 20-hour search clock, and
  download, rate, summarise and score in the same way. A morning archive also contains what the
  desktop sessions since the last confirmed archive brought in.
- Only a morning run publishes the archive that AI_portfolio reads and that Phase 2 keeps.
- The first desktop session with the record (23 December) agreed with its log for all 25 sources, and
  every link could be followed to its result.

**What the code does today**

- A poll takes the first N unseen items and leaves the rest eligible, so a long feed refills the
  limit with old items on quiet days (`crates/harvester_engine/src/rss_seen_set.rs:77-98`).
- The feed's date is parsed and then dropped (`source_poll.rs:136-140`). The AI scoring step's
  "Published" is the download time (`crates/harvester_core/src/update/signal_candidate.rs:418`).
- A limit of 0 means "fetch and count, pass nothing on". For searches it also marks nothing as seen.
  **For feeds it still marks items without an address as seen** (`rss_seen_set.rs:89-90`). Phase 1
  fixes that, and this plan then uses a limit of 0 as **trial mode**. A trial search is still a paid
  request and starts the search's own 20-hour clock.
- A search is skipped if the same source was searched less than 20 hours ago. That is not a limit per
  calendar day or month. Every request Brave accepts counts, even if the answer cannot be read, and
  a new source has its own clock (`brave_search_log.rs`, `effect_helpers.rs:797-811`).
- A link is marked as seen before the block list is checked, for searches as well as feeds
  (`crates/harvester_io/src/effect_helpers.rs:823-871`, `crates/harvester_core/src/state/ingest.rs:199-219`).
- Links left over from one run are taken in by the next, before it polls
  (`crates/harvester_core/src/update/pipeline_run.rs:187-201`).
- Harvester recognises a link by its lower-cased address, and an archived article by its address
  **after redirects**, with case kept (`brave_seen_set.rs:114`, `archive_url.rs:3`, `engine.rs:541`).
- Skipped links are only written to `engine.log`, which every batch start empties
  (`crates/harvester_batch/src/lib.rs:16`).
- The `tokens` field in the archive is the word count of the **original article**, even when the
  archive holds only its summary (`export.rs:588-622`, `token.rs`). It cannot show how the archive
  grows.
- Key points over 256 characters are **cut silently**, mid-word if need be, and the AI is never told
  the limit (`crates/harvester_engine/src/llm/validation.rs:123`, `prompts/summary.rs:144-196`).
- More than 8 key points, or one empty name in the company, technology or product list, makes the
  **whole paid summary fail** (`validation.rs:116`, `:176-180`). The empty-name case happened three
  times in the copied log. Such an article is rated but never summarised or scored.
- The AI input limit is 100,000 bytes (`crates/harvester_io/src/host_bootstrap.rs:342`). The long
  articles behind the audit's summary losses (18,000-25,000 characters) were well below it, so
  shortening the input did not cause those losses.
- AI requests always use the built-in prompt. A saved override in `prompts\` changes only the space
  reserved for the prompt when articles are shortened (`llm/handle.rs:984-1001`, `briefing.rs:362-379`).

**What goes live when**

- **The desktop app is built from the main checkout every time Lars starts it**
  (`scripts/lib/HarvesterLaunch.psm1:75`), so a merge to `main` is live there at once, and so are edits
  left uncommitted in that checkout. Its `run_start` line has no commit.
- The morning run will soon build the latest `main` directly (Lars, 2026-12-23). Until that switch it
  runs older code without the record. From then on a merge is live at the next morning run, and the
  commit in its `run_start` line shows which code ran.
- **An older morning build also forgets things.** When it saves, it drops the starting points of feeds
  and the month's search count. Therefore no trials and no new feeds before both kinds of run have
  Phase 3. An article it fetched has no recorded origin.
- The run reads `output\.sources.ron`, `contexts\`
  and `prompts\` from the main checkout (`scripts/lib/HarvesterLaunch.psm1:445-451`). Those files
  take effect at the next run. **No phase here edits `contexts\`.**
- Undoing code means a new reverting commit on `main`.

## Limits that hold in every phase

- **Growth.** What new and repaired sources add on top may be at most a third of what the unchanged
  sources bring in the same days. This holds for saved articles and for the archive, in documents and
  in words. Comparing the same days keeps the quiet holidays from distorting the result. The change
  against the baseline days (audit level about 135 saved articles a day, so about 180) is reported
  beside it. Measured as defined in Phase 2b.
- **Searches.** At most 28 enabled Brave searches in normal use, and up to 33 during the trial days.
  With one run a day that is about 868 requests in a 31-day month, against about 1,000 included. This
  is an estimate. The ceiling is the stopping rule from Phase 3: trials stop at 850 accepted
  requests in a calendar month, and all searches stop at 1,000.
- **Privacy.** The existing company-name searches already go to Brave and stay as they are. New theme
  searches use general industry terms only. Nothing about holdings, conditions or views goes to
  Brave, OpenAI, Techmeme or Codex. Work with the private folder is done by Claude only.
- **No live actions by agents.** No launchers, no `--use-stored-keys`, no Brave or OpenAI calls, no
  edits to the live source list.
- **Unchanged.** The score limit of 60, the run limits (500 downloads; 1,000 AI calls, 2M input and
  500k output tokens, $5) and the desktop user interface.
- **The record never stops a run.** If a record or an archive copy cannot be written, Harvester logs
  a warning and carries on.

### Every change to the live source list

1. The agent prepares the full new file and a plain list of differences in the private folder.
2. The agent checks that **exact file** with `cargo run -p harvester_io --example check_sources -- <file>`
   (added in Phase 1; it reads the list, polls nothing and prints every source and setting it
   understood). It is run on two builds, each in its own scratch worktree: the commit in use
   now, and the commit it would be rolled back to. A setting the older build ignores is named.
3. Lars makes a dated copy in the main checkout, for example
   `Copy-Item output\.sources.ron output\.sources.2026-12-28.ron`. Harvester never reads the copy.
4. Lars puts the new file in place, with no Harvester run in progress.
5. The date, time and copy name go into the change record at the end of this plan.

**Rollback:** copy the dated file back. This restores which sources are polled from the next run on.
It does **not** undo what has already happened: links marked as seen, downloads waiting for the next
run, saved articles, and sites added to the block list.

**When code is also undone, the source list goes first.** An older build silently ignores settings it
does not know, so it would poll a new feed without the age limit or the headline filter. Therefore
remove or disable the feeds that depend on a safeguard, let one run pass, and only then revert the
code.

### Checks for every code phase

From the repository root of the worktree in use:

```powershell
cargo build
cargo test -p <crate> <named tests>
cargo clippy --all-targets -- -D warnings
cargo fmt
cargo fmt --check
git diff --check
```

Before a commit, `cargo test --workspace` on the final tree. The timing tests
(`crates/harvester_ui_bridge/tests/host_drain_cost.rs` and
`driver_flushes_the_trailing_snapshot_without_another_message`) run separately with
`cargo test -p harvester_ui_bridge` in a quiet window arranged with the Orchestrator. While a plain
batch runs in the main checkout, build there with `cargo build --workspace --exclude harvester_batch`.
No phase changes the frontend or the desktop snapshot format, so no `npm` checks or IPC probe are
needed. If a phase does touch `crates/harvester_ui`, add
`cargo clippy -p harvester_ui --all-targets -- -D warnings`.

Commits need Lars's go and read `Plan.NewsCoverage Phase N: ...`. Before each merge to `main` the
changed code is reviewed, and existing tests may be updated but not dropped.

---

## Phase 1: record where every link came from and what became of it

**Outcome.** For any day it is possible to answer: which source offered this link, and was it passed
on, held back by the limit, already known, blocked, failed or saved? Today that cannot be answered.

**Design**

- A private monthly file `output\.source_log-YYYY-MM.jsonl`, one JSON object per line, only ever
  appended to. The name fits the existing private pattern `.*.jsonl`, so the public corpus format
  and its version stay as they are.
- Every line carries the time and a **run name** that is unique across restarts: the process start
  time, the process number and Harvester's own run number. The run number alone starts again at 1
  in every process.

| Line | Content |
|---|---|
| `run_start` | kind of run (`morning`, `plain` or `desktop`), commit when known, fingerprint of the contexts folder, and for each enabled source its id and a fingerprint of its settings |
| `poll` | source, trial or not, request (`accepted`, `refused`, `skipped`), answer (`read`, `unreadable`), reason, number returned, repeats, held back, passed on |
| `link` | source, address, title, the source's own publication and update dates, and `passed_on`, `held_back`, `repeat` or `trial` |
| `intake` | address, source or `left from an earlier run`, and `queued`, `already_known`, `blocked` or `waiting` |
| `download` | requested address, address after redirects, and `saved` (with word count), `failed` (with reason), `cancelled` or `deferred` |
| `text` | stored address, and `usable` or `excluded` with the reasons of Harvester's own filter before rating |
| `run_end` | finished, stopped or failed; for a morning run also the result status, reason, window start and end |

- **How lines are joined.** Each line with an address also carries the same lower-cased form that
  Harvester uses to recognise links. A download belongs to every source that offered that link
  earlier, also when the offer was in an earlier run. The address after redirects then leads to the
  stored article and the archive. If two different addresses share one lower-cased form, the credit
  is `unclear`.
- **A run without `run_end` is incomplete**, and the report treats it so.
- **Trial mode is made harmless.** With a limit of 0, a feed poll marks nothing as seen, including
  items without an address.
- Search repeats are listed, because all searches share one memory and a second search that found
  the same link would otherwise stay invisible. Feed repeats are only counted.
- Writing gets its own operation in the persistence sink, which the poll worker can also use. The
  no-write sink must implement it as "do nothing". Copying the existing link-storing operation
  would be wrong, because its default writes even there (`effect_runner/mod.rs:121-130`).
- The poll worker writes `poll` and `link` lines. The reducer decides `intake`, `download` and `text`
  and returns them as a new effect; it stays pure and the writer adds the time. The host writes
  `run_start` and `run_end`, the latter before the morning result line, which stays last on stdout.
- Existing messages, poll statistics and selection do not change. A failed write is logged with
  source and address.
- Expected size: about 1,000 lines per run, a few megabytes a month. Harvester never deletes the files.
- The read-only `check_sources` example is added here (see "Every change to the live source list").

**Tests**

- Engine: a feed and a search with more items than the limit report which were passed on and which
  were held back; a search repeat is listed; items carry both dates.
- Engine and I/O: a feed with and without addresses is polled with limit 0, its memory is saved and
  loaded again as after a restart, and the memory is unchanged. Must fail before the change.
- Core: one poll with a new, a known and a blocked address gives the three `intake` outcomes; a poll
  that ends after Stop gives `waiting`; saved, failed, cancelled and deferred downloads each give
  one outcome; an excluded article gives its reasons.
- I/O: an accepted search with an unreadable answer is recorded as accepted; lines from the worker
  and the reducer land in one readable file; a month change opens a new file; an unwritable file
  gives a warning and the run's articles are unaffected; the no-write sink creates nothing.
- Batch, keyless with a local test server: two sources sharing an address; a redirect; a download
  held over to a second run; two runs on one day with different run names. Every link has a complete
  path.
- Planted faults: drop the blocked outcome; let a failed write end the poll; reuse the run name
  after a restart. Each must fail a test.

The timing run is required, because download completion gains an effect.

**Go-live.** Merge to `main`. After the first morning run an agent reads the new file and checks
that its counts match that run's `[rss-poll]` and `[brave-poll]` log lines.
**Rollback.** Remove trial feeds from the live list, then revert on `main`. The files can stay.
**Docs.** Architecture (source record), CorpusFormat (private files), README (output list),
EngineeringDiary. No decision-log entry.

## Phase 2: keep every morning archive and report per source

**Outcome.** Past archives can be read later instead of being reconstructed, and one command shows
what each source contributed and how much the archive grew.

**Design: kept archives**

- After a morning archive is published, the worker that published it writes the same bytes to
  `output\.archive_history\<archive name>-<window end>.md`. Publishing comes first. A failed copy is
  only a warning and never changes the result line.
- The folder is listed as private state in `harvester-corpus.json`, together with
  `docs/CorpusFormat.md` and the manifest tests. That is a compatible addition, so
  `CORPUS_SCHEMA_VERSION` stays 1. Corpus scans read only the output root and `linked\`, so the
  copies are never taken for articles.

**Design: the report**

`scripts\Show-SourceReport.ps1 -OutputDirectory <path> -From <date> -To <date> -Classes <file>` only
reads.

- **Which sources are new.** A fingerprint shows that a source changed, but not why. The private
  classes file therefore says for each id: `unchanged`, `repaired` (and which search it replaces) or
  `new`. If the record shows that an "unchanged" source has other settings than in the baseline, the
  report calls its class `unknown`.
- **Per source:** offered, held back, blocked, failed, saved, saved with usable text, in an archive,
  and in an archive with no unchanged source having offered it. Offered but held back by an unchanged
  source is a group of its own, because it does not prove that the article would have arrived.
- **Archive size is measured on the kept archive itself.** The report counts words separated by
  spaces, the same rule Harvester uses, and characters, in each document block. It never adds up the
  `tokens` fields.
- **Searches:** requests Brave accepted and answers that could be read, separately, trials included,
  with the month's total.

**How days are counted.** See Phase 2b.

**Tests**

- I/O: published and copied bytes are identical; a copy failure still reports `exported`; publishing
  a replayed window adds a second copy; a failed publication leaves no copy.
- Engine: a scan and an export ignore the history folder; the manifest lists it.
- Existing byte-exact result-line fixtures pass unchanged.
- Pester, on made-up files: each outcome; a link offered by two sources; a download held over to the
  next run; a redirect; two runs on one day; a replayed archive; a skipped day; a run without
  `run_end`; a missing archive copy; a damaged line; a changed source marked as unchanged; a short
  summary of a long article, where archive size must follow the summary. Run with
  `pwsh -NoProfile -Command "Invoke-Pester scripts/tests"`.

**Go-live.** Merge to `main`, with Phase 1 if both are ready. Phase 1 does not wait for this phase.
**Rollback.** Revert on `main`. The kept archives stay.
**Docs.** ArchiveExportFormat (kept copy, private), CorpusFormat, Architecture, README, Diary.

## Phase 2b: the report counts both kinds of run

**Why.** With a morning run every third day, seven days that each have a morning run would take about
three weeks. Two of three days would be shown as skipped although Harvester ran.

**Can desktop sessions count? Yes, for everything except the archive.**

| Question | Desktop session | Morning run |
|---|---|---|
| Which source offered a link, and was it blocked, held back, downloaded or usable? | counts | counts |
| How many articles do new sources add? | counts | counts |
| Was the day searched, or was it skipped? | counts | counts |
| Trial results and settling runs | counts | counts |
| Was the article in the archive, and how much did the archive grow? | no, but its articles appear in the next morning archive | counts |
| Did AI_portfolio get the event in time? | no | counts |

**Rules**

- A **covered day** is a calendar day (Swedish time) with at least one finished run of any kind: `finished`
  for a desktop session or plain batch, `exported` or `nothing_new` for a morning run. Its searches must
  have been accepted, or skipped because a recorded run made them less than 20 hours before. Single
  failed sources are named but do not disqualify the day. A run in which every search failed does.
- A **day without a run** has no run of either kind. Days with missing or damaged records are `unknown`,
  never zero.
- An **archive window** runs from the start to the end of one kept archive. It is **complete** if the copy
  exists, no day in it is `unknown`, and every article in the archive that was fetched in the window has a
  recorded origin. A morning run on older code therefore makes its window incomplete.
- A **Luna archive window** is a complete window that passes two checks. Every document header in its archive
  names `gpt-6-luna` as `triage_model` (folded articles have no such line and are not checked). And no
  document already stood in an archive rated by another model: if AI_portfolio had not processed the archive
  before, a morning run publishes its waiting articles again without a new selection, but with the current
  model's name. The two baseline windows must both be Luna windows, because the rating decides which
  articles are summarised and feeds the score that selects the archive. Covered days do not depend on the
  rating, so days before the switch still count.
- If the rating model is changed again before the freeze, or Luna is taken back, Phase 7 waits until Lars has
  decided what the baseline should then be.
- An article counts once: for days and sources in the first archive that contains it, and for growth once
  over the windows that are compared.
- An archive made again from the same starting point, because AI_portfolio had not processed the first
  one, replaces it. The two count as one window.
- **Growth in saved articles** is taken over the last seven covered days.
- **Growth in the archive** is taken over the latest complete windows that together span at least seven
  days, usually two or three. What new sources added is divided by what unchanged sources brought in the
  same windows. A single archive is never judged alone, because its size mostly shows how many days it
  spans.
- A window that starts before a change of the source list and ends after it is left out of growth.

The report does not check the model. When the baseline is read, an agent makes both checks on the two kept
archives and runs the report twice: from 23 December for the covered days, and from the day of the first
Luna archive for the archives. Two windows are enough to end the baseline even if together they span fewer than
seven days. The report then gives no archive growth, but none is needed yet: no new source is live, so
growth is zero. What the baseline gives is documents and words per window and day.

**Change.** `scripts\Show-SourceReport.ps1` only. The record already holds what is needed, so days recorded
before this phase count too.

**Tests** (Pester, made-up files): a week with five desktop days and two morning runs gives seven covered
days and two windows; a stopped desktop session does not cover a day; a second run whose searches were
skipped by the 20-hour rule does; a run where every search failed does not; a window containing an
article without origin is incomplete; a three-day and a two-day archive give the same growth when new
sources add the same share; a window across a list change is left out. Existing tests are updated where
the rule changed, not dropped.

**Go-live.** Merge to `main` before the baseline is read. It does not affect any run.
**Rollback.** Revert on `main`. **Docs.** README (report), Diary.

## Phase 3: old news never enters as new, and searches have a ceiling

**Outcome.** A feed brings only recent items. A new feed never unloads its history, not on the second
day either. The month's searches cannot run past the included amount.

**Design: feeds**

- Feeds get an optional setting `max_age_days`. Left out, it is **7**, so the rule applies to every
  feed at once. Searches keep their own look-back setting.
- An item's date is its publication date, else its update date. Harvester keeps only items within
  the limit, takes the newest first, and then applies `max_urls_per_poll`. Items that are too old are
  counted, not marked as seen. A date in the future counts as now.
- **A permanent starting point.** The first successful real poll of a feed saves its time in the
  feed's memory, even if the feed was empty. Items dated more than 2 days before that point are
  **never** passed on, on any later day. Failed polls and trials do not set it.
- **Items without a date:** those present at the starting point are noted as seen and not passed on.
  A new undated item later is accepted, because it has appeared since.
- **Feeds that are already in use** have a memory but no starting point. They count as started, and
  only the age limit applies, so nothing changes for them. The same holds after a rollback, because
  an older build drops the starting point when it saves.
- A feed whose address changes gets a new id, so that it starts afresh.
- If the memory file is damaged, every feed is treated as new. A few items may be lost, which is
  better than a flood of old ones.
- `max_urls_per_poll: Some(0)` becomes the documented trial mode: everything within the age limit is
  recorded, nothing is passed on or marked as seen.

**Design: searches.** The search log also counts the requests Brave accepted in the current calendar
month (UTC). At 850, searches in trial mode are skipped for the rest of the month; at 1,000, all are.
The poll summary gives the reason, and a skipped search is not a failed source. The rule also holds
when the 20-hour rule is switched off by hand. Whether Brave's billing month is the calendar month
is not known.

**Decided here: the true publication date does not go to the scoring step now.** The age limit
removes the main risk. Passing the date on would make saved scores stale and change selection in the
same weeks as the sources. The date is in the record, so this can be decided later on evidence.

**Tests** (fixed clock; memory saved and loaded between polls)

- A 1,488-item feed with 3 recent items passes on 3 today and **none** on a quiet tomorrow.
- An item that is 4 days old at the first real poll is not passed on that day, the next day or later.
- An empty feed sets the starting point. If only old items appear the next day, none are passed on; a
  fresh item is.
- Limit 7 days: 6 days old passes, 8 days old does not, in a feed already in use. The default applies
  when the setting is absent.
- Oldest-first feeds still give the newest items. An Atom feed with only an update date is dated by it.
- Undated items: noted at the first poll; a new one passes at the second.
- A trial, a restart and then a real poll behave as a first poll. A failed poll sets no starting point.
- A memory file from an older build loads, and that feed is treated as in use.
- A source list with and without the new setting loads; a negative or zero age is refused with the
  source named.
- Searches: the count includes accepted but unreadable answers, survives a restart and starts again in
  a new month; at 850 only trials are skipped; at 1,000 all are, and the run does not fail.
- Planted faults: apply the number limit before the age limit; forget the starting point after the
  first poll. Each must fail a test.

**Go-live.** Merge to `main`. Check in the record of the next run that the five existing feeds
still pass on what they did before.
**Rollback.** First remove every feed added since, trials included. Then revert on `main`.
**Docs.** Architecture (source polling), README (source list settings), Diary, and these
decision-log drafts for Lars's approval:

> **2026-12-xx - Old feed items never enter as new**
> Decision: A feed item older than its source's age limit shall not enter a run, and an item from before a feed was first used shall never enter later. Never let a feed's history fill a run's limit.
> Context: On quiet days a feed's limit was refilled with old items, which then looked freshly published.

> **2026-12-xx - Brave searches stop at the included monthly amount**
> Decision: Harvester shall make at most 1,000 accepted Brave requests in a calendar month, and trial searches shall stop at 850. Never let a trial use up the searches the morning brief depends on.
> Context: The 20-hour rule limits each search, not the month, and more searches are being added.
> Consequences: Refines 2026-10-30 "Brave sources are searched at most once per 20 hours"; that entry is not edited.

## Phase 3b (only if the record shows a day without a run): searches look back over the gap

**Decision rule.** Decided when the baseline ends. If the record shows a day without a run of **either**
kind, this phase is built and goes live before Phase 7. If it shows none, it is dropped. Days with only
a desktop session are not skipped, because it makes the same searches. History suggests such gaps are
rare: one day in 34.

**Outcome.** After a skipped day, a past-day search also returns the day that was missed.

**Design.** When a past-day search was last accepted more than 28 hours ago, the request asks for
everything from that date until today, at most 7 days. It is still one request. The source settings
already describe such a date range (`source_config.rs:111-112`), but no enabled search is known to use
it, so Lars first runs one trial search with a range. The limit on passed-on links is multiplied by the
number of days covered, at most three times; otherwise the older news would be found and then held back.
A search without an earlier date looks back one day as now.

**Tests.** 24 hours: past day; 50 hours: a range and a larger limit; 20 days: 7 days; no earlier
search: past day; week-long searches unchanged; limit 0 stays 0.

**Go-live.** Merge to `main` after the baseline ends and before Phase 7, not earlier.
**Rollback.** Revert on `main`; no source list setting depends on it.
**Docs.** Architecture, README, Diary.

## Phase 4: a paid summary is not thrown away over a trivial flaw

**Outcome.** An article no longer disappears because the AI returned one empty name or a ninth point.

**Design.** Empty names are skipped. Key points beyond 8 are dropped, keeping the first 8. Both are
logged with the request. Other flaws still fail: invalid JSON, wrong types, a missing summary. The
prompt, the 256-character limit and all saved results stay as they are.

**Tests** (engine). A summary with an empty product name is accepted without it; ten points become
the first eight; a list holding a number still fails; a missing summary still fails. The first two
must fail before the change.

**Go-live.** Merge to `main` before the measured weeks.
**Rollback.** Revert on `main`.
**Docs.** Diary (bug fix with lesson). Architecture if it describes this rule.

## Phase 5: repair silent searches and try theme searches

**Outcome.** It is known which form of the silent searches returns results, they are repaired, and candidate theme
searches have shown what they would bring.

**Step 1: which remedy would have helped (Claude, private folder, no network).** For each of the 18
never-found events, note which remedy would have caught it: repaired search, higher limit, theme
search or feed. Also note whether it would then have passed rating, summary and scoring. Only the
totals go into this plan. Names go no further than the private folder.

Done 2026-12-23. An event can count under several remedies. "Fits" means that the outlet, the name or the
event's own headline matches; it is not proof that the search would have returned it.

| Remedy | Fits | Possible |
|---|---|---|
| Repaired search | 3 | 0 |
| Theme search, revised wording | 4 | 5 |
| Feed proposed in Phase 6 | 6 | 3 |
| Higher limit | 0 | 9 |

- **11 of 18 fit at least one of the first three remedies**, 4 more are possible, 2 could only have come
  through a higher limit, and 1 (a company filing) through none.
- Of the 11, 4 would probably have passed rating, summary and scoring. For 7 that is unclear.
- Higher limits cannot be judged for the audit period, because held-back links were not recorded then.
- Three of the theme events are known only from outlets that refuse downloads. A theme search helps
  there only if it finds another outlet.
- One feed event was an update of a page dated five weeks earlier. The seven-day age limit would drop it.

**Step 2: find the form that works.** Lars adds these to the live list **in trial mode** for three runs of
either kind, on different days.
The originals keep running.

| Trial | What it tests |
|---|---|
| `brave-watch-ai-labs` split into two searches of 7 names, past day | number of alternatives |
| The same 14 names in one search, past week | the past-day window |
| The other 14-name search split into two of 7, past week | whether the same split helps there |

**How to compare.** Use the number of results Brave **returned**, not the number of new links, since
an earlier search may already have found the same ones. Compare only searches made in the same run
whose answers could be read. Skipped, refused and unreadable searches are left out, and the trial
continues until three comparable runs exist.

If the halves return clearly more than the originals, that split works better and is used. If only the
past-week version does, the longer window is used. If all stay near zero, try single names in a second
round to test the wording. This shows which form works for these two searches. It does not prove why:
splitting also changes the length, the mix of names and the ranking. Cost: 5 extra requests a day.

The entries are ready in the private folder with instructions for adding and removing them
(2026-12-23). They only add to the live list, and Harvester's own list checker reads them as intended.
Lars adds them before a day's first run, so that originals and trials are searched in the same run.
On the morning of 23 December the two searches returned 0 and 2 results.

**Step 3: repair.** Replace each affected search with the form that worked. The space search is not part
of step 2, so it is split, after dropping spelling variants, only if its own trial of two halves also
returns clearly more in three comparable runs. That trial starts only if splitting helped in step 2, and
costs 2 extra requests a day (32 in all beside the other trials). If all three are split, that
makes 23 searches, which leaves room for five theme searches within the limit of 28.

**Step 4: theme searches in trial mode**, until **each** theme search has five answers that could be
read, on different days including three weekdays. Skipped, refused and unreadable searches do not count.
**Lars approved these five phrases, word for word, on 2026-12-23.** A phrase with any other wording needs
a new approval before use. The approval does not cover the searches in step 2.

| Id | Approved phrase |
|---|---|
| `brave-theme-chip-prices` | "memory prices" OR "DRAM prices" OR "NAND prices" OR "GPU prices" OR "GPU rental" |
| `brave-theme-data-center-power` | "data center" AND ("power grid" OR "grid connection" OR "grid operator" OR "electricity demand" OR "permitting") |
| `brave-theme-chip-rules` | "chip export controls" OR "chip exports" OR "chip tariffs" OR "Section 301" OR "AI legislation" |
| `brave-theme-ai-economics` | "AI spending" OR "AI adoption" OR "inference costs" OR "token prices" OR "open-weight models" |
| `brave-theme-ai-safety` | "frontier AI" OR "AI safety" OR "AI risk" |

All look back a week, because the past-day window is itself under suspicion in step 2. Cost: 5 extra
requests a day, so **10 with step 2, and 30 searches a day in all**.

**Why the first draft was changed.** It carried the wording of none of the four events that fit now. In
the 1,933 articles saved 30 November - 14 December, "semiconductor tariffs" never occurred and "AI pricing"
once, while "memory prices", "GPU rental" and "permitting" were common. The revised phrases occur in
about 4-14 saved articles a day each. The broadest is `ai-economics`, where a third scored 60 or more;
if it fills with commentary, propose a version without "AI adoption" to Lars. The wording was fitted to the audit's weeks, so only the trial
and the measured weeks can show what it brings.

After the trial, list the dated events in the recorded headlines that no **existing** source offered.
Commentary, stock tips and market-report sales pitches do not count. If an existing source could not be
read in a run, an event it might have offered is marked unclear and decides nothing alone. Judge the trial
sources of Phases 5 and 6 as a group, as in Phase 8: keep the smallest combination that still brings all
these events. Two trial sources that share an event are never both dropped because of each other. A
theme search that brings no such event is dropped.

**Step 5: higher limits.** The record now lists what the limits hold back. Propose a higher limit only
for a search whose held-back headlines include events that would count as must-see and that no other
source offered.

**Verify.** The record's `poll` and `link` lines give the figures, so no special tool is needed.
**Go-live.** Both trials need Phases 1 and 3 live in both kinds of run, for the record and the monthly
stopping rule.
The repaired and approved searches go live in Phase 7, not here.
**Rollback.** Remove the trial entries or restore the dated copy. Trials never affect the archive, but
the requests they used stay used.
**Human testing:** yes, all live searches are made by Lars's own runs.
**Docs.** Diary (which form worked, and what that does not prove), ThreatModel (what is sent to the
search provider). The decision-log entry "Theme searches use general industry terms only" was approved by
Lars and recorded on 2026-12-23.

## Phase 6: choose the feeds on evidence

**Outcome.** A short feed list, each with a limit, where the articles are known to download.

**Step 1: keyless trial (agent).** A plain batch run without stored keys, built from a worktree that
contains **Phase 1's code**, because earlier builds throw the feed's dates away. It has its own source
list and output folder in a scratch directory:

```powershell
cargo run -p harvester_batch -- --output-dir <scratch>\output --sources <scratch>\sources.ron
```

It polls feeds and downloads articles. It makes no AI calls and uses no Brave source. Use a limit of
8 per feed, one run a day for three days. Never run it from the main checkout, because each start
empties `engine.log` in the current folder. The scratch folder has its own block list, so refusals
do not affect real runs.

From the scratch folder's record, measure per feed: items a day, dated or not, saved share, and share
with usable text (Harvester's own filter). Read five articles per feed. A feed fails if under 70% of
its articles are saved with usable text.

| Feed | Starting proposal | Limit per run |
|---|---|---|
| TechCrunch | try | 6 |
| CNBC Technology | try | 6 |
| The Register | try | 5 |
| Tom's Hardware | try | 5 |
| BusinessKorea | try | 4 |
| Ars Technica | try | 3 |
| The Verge | try | 3 |
| OpenAI | try | 3 |
| Utility Dive | try | 3 |
| SpaceNews | try | 2 |
| DigiTimes | keyless trial only; may be too closed | decide after |
| Techmeme | not here; yardstick in Phase 8, then Phase 9 | - |
| Federal Register, export-control rules | not a source; yardstick only | - |
| Data Center Dynamics | leave out, refuses downloads | - |
| Electrek | leave out, mostly electric cars | - |

The proposed limits add up to 40. Together with repaired and theme searches, the added limits total
at most 60 passed-on links per run. At a normal saving rate that stays under 45 more articles a day.

Also test the existing feeds. If VentureBeat still refuses a plain request, disable it: it brings
nothing and makes every run look like a warning. If the newest item in AI Business is weeks old,
disable that too.

**Step 2: trial mode in the live list (Lars).** Only after Phase 3 is live. The feeds that
passed step 1 run with limit 0 for at least five runs of either kind on different days, together with
Phase 5's trials.

**Step 3: select.** From the record, count per feed the dated, relevant events that no current source
offered. Drop feeds with none, and choose among the rest together with Phase 5's trials, by the group rule
in its step 4. Compare the number of fresh items a day with the limit: if a feed
offers more than its limit, taking the newest few would miss most of it, and Phase 6b is needed.

**Go-live.** Trial entries only. **Rollback.** Remove them. **Docs.** None yet.

## Phase 6b (only if step 3 shows the need): narrow broad feeds by headline words

**Outcome.** A general technology feed spends its limit on relevant headlines, not on the newest ones.

**Design.** An optional setting `title_terms`: a list of words or phrases. An item passes if its
headline contains one, ignoring case and matching whole words. The check happens on this computer;
nothing is sent anywhere. Items filtered out are recorded as `filtered` with their headline, so the
words can be checked. An empty or absent list means no filtering, and a filtered item is not marked
as seen. The words are general industry terms and live in the source list, not in this repository.

**Tests.** Whole-word matching ("AI" does not match "said"); phrase matching; order age limit, words,
number limit; absent list changes nothing; filtered items appear in the record. The trial list used
to verify the phase must set the words, so the new path is exercised.

**Go-live.** Merge to `main`, then repeat Phase 6 step 2 with the words for at least three runs.
**Rollback.** Remove or disable every feed that uses the words. Only then revert on `main`. Reverting
first would let those feeds in unfiltered.
**Docs.** Architecture, README (source list settings), Diary.

## Phase 7: the chosen sources go live, then nothing changes

**Before.** Phases 1-4 (and 3b and 6b if built) are live; the baseline has at least seven
covered days and two complete Luna archive windows; Lars has approved the search phrases; at most 28 searches
are enabled.

**Steps**

1. The agent prepares the final list: repaired searches, approved theme searches, chosen feeds with
   their real limits, dead feeds disabled, trials removed. **All new and repaired sources stand last**,
   so that an unchanged source that finds the same link always claims it first. The agent also
   writes the private classes file, and a **reserve list** with lower limits for the new sources.
2. Lars switches the list as described under "Every change to the live source list".
3. **Three settling runs** follow, on different days, at least one of them a morning run. After each, an
   agent runs the source report and checks: saved
   articles for **every** new feed, not just a working poll; no old items; growth within the limit;
   no new site on the block list because of a feed.
4. Corrections are allowed during those three runs. After that, the list, code that affects
   selection, and contexts are **frozen** until Phase 8 lifts the freeze. Since every merge to `main`
   goes live, this covers **all** work in the repository, not just this plan: changes that affect
   polling, downloads, rating, summaries or archive selection wait on their own branches. Lars or the
   Orchestrator tells the other agents when the freeze starts and ends. Such changes may not lie
   uncommitted in the main checkout either, because the desktop app would be built with them. After
   each morning archive an agent checks what changed: by commit for morning runs, and by comparing
   run times with the history of `main` for desktop sessions, whose record has no commit. If a change
   that affects selection got in, the two weeks start again.

**If growth passes the limit during the freeze.** The report is read after each morning
archive. If saved articles or the archive are over a third, measured as in Phase 2b, Lars switches to the
reserve list, three new settling runs follow, and the two weeks start again from the next Monday. The
weeks are not patched together from two different lists. A single high day or archive is only noted.

**Rollback.** Restore the dated copy. The old sources are back at the next run, with the exceptions
listed under "Every change to the live source list".
**Human testing:** Lars reads the morning briefs in these days and says if they feel overloaded.
**Docs.** README if the settings description needs it. This plan's change record.

## Phase 8: measure two weeks and keep only what earns its place

**Outcome.** A report with one main number, a cleaned source list, and an answer about Techmeme.

**The weeks.** Fourteen days starting on a Monday, after the three settling runs and not before
11 January 2027, because the holiday weeks are unusual (see the calendar). They normally hold four to
seven morning archives. Days without a run are listed, and their events still count as they fall. If
there are more than two such days, the weeks are lengthened by the number above two. An unavoidable fix
during the weeks is recorded, and affected days are marked.

**The freeze lasts longer than the weeks.** An event counts as delivered if it is in the first archive
that ends at least 24 hours after it became public. So the freeze holds until a morning archive ends
at least 24 hours after the end of day fourteen: day sixteen at the earliest, and up to about day twenty
with a morning run every third day. A morning run on day sixteen ends it soonest. The rule for "in
time" is the same as in the audit, whose archives were also two to five days apart. The report also
gives the delay in days for each delivered event. The source
list changes only when the results below are settled.

**The event list.** Built as in the audit brief (`docs/plans/Brief.PortfolioNewsCoverage.md`, sections
2, 4 and 5): two Claude raters working separately, by date, without seeing Harvester's output.
Yardsticks are Techmeme's daily pages, the Federal Register, Wikipedia's current events and company
filings. None of them is a source during these weeks. BusinessKorea is a source, so Asia needs
another dated Asian outlet; if none is found, Asia is reported as not independently measured.

**Main number: must-see events delivered in time only because of a new or repaired source.** For each
delivered event, ask what the unchanged sources alone would have delivered:

| What the record shows | Result |
|---|---|
| An article with the fact, passed on by an unchanged source, is in the archive | does not count |
| Such an article was merged into the archived one, and its own summary has the fact | does not count |
| The merged article lacks the fact | counts |
| An unchanged source offered an article with the fact, but its limit held it back | unclear |
| No unchanged source offered any article with the fact | counts |
| Evidence is missing | unclear |

What was in an archive is **observed**. What would have been there is **inferred**, and is labelled so.
Unclear events are never settled by assumption: the main number is given as a lowest and a highest
value, and the lowest decides.

**Why not simply "51% before, X% after".** With about 67 events, only a jump of about 24 percentage
points could be told from chance. Delivering all 12 never-found events that open sites covered would
have added 18 points. If a before/after figure is shown at all, the old weeks are first re-scored with
only the event sources that are still allowed.

**Result**

| Must-see events only from new or repaired sources | Meaning |
|---|---|
| 3 or more, growth within the limit | success |
| 1 or 2 | partly; keep only the sources that brought them |
| 0 | restore the old list plus the repaired searches; look again at closed sites |

**Which sources stay.** Sources are judged as a group, not one by one. Otherwise two feeds that both
brought the same missed event would each look unnecessary, and both would be removed.

1. Take every event that counts, and list all new and repaired sources that brought it.
2. Keep the smallest combination of sources that still brings **all** of them.
3. If several combinations are equally small, keep the sources that brought most of these events, then
   those with the largest share of saved articles reaching the archive, then the fewest articles.
4. A repaired search is judged as part of the search it replaces, so splitting it does not count
   against it.

**Small sources get more time.** If a new source with at most one saved article a day would be removed,
the freeze continues without a gap for one extra two-week period, measured the same way. After that
the same rule applies. This happens before Phase 9, because Techmeme can only be the yardstick while
it is not a source.

**Would Techmeme have helped?** Count the must-see events that Harvester did not deliver in time but
that stood on Techmeme's daily page. For each, was at least one original link downloadable with
usable text and the deciding fact? This is tested after the freeze with keyless trial runs, as in
Phase 6 step 1, on **all** main headlines of the measured days, split over several runs. Links are
never followed for selected events only, because that would show which news matters. The figure is
somewhat favourable to Techmeme, because its pages also helped to build the event list.

**Also reported**

- What AI_portfolio recorded: fully, partly or not at all.
- Losses per step (found, downloaded, rated, summarised, selected), to see whether the loss moved. The audit's
  weeks were rated by GPT-5.4 nano, so a change in the rating and selection steps can come from Luna.
- Which step held back events that a new source did find.
- Articles, archive documents and archive words a day, accepted searches a month, Harvester cost and
  AI_portfolio session cost, each against the baseline, and per covered day. Archive and cost figures are
  compared only with baseline runs made with Luna, because its prices and ratings differ from GPT-5.4
  nano's. The first Luna run is left out of the cost, because it also rates and scores older articles again.
- Whether headline-only notes for closed sites are worth proposing.

**Tool and tests.** `Show-SourceReport.ps1` gains `-Events <file>`: a private file with the events, their
articles and whether each article has the fact (`yes`, `no`, `unknown`). The script works out the table
above and the combination to keep. It is built during the weeks and does not touch the morning run.
Pester, on made-up files: two new feeds with the same event keep exactly one; three sources with
overlapping events keep a combination that loses none; a merged article with and without the fact; a
link held back by an unchanged source; an unknown is never counted as certain; an event published
late on day fourteen.

**Go-live.** Lars switches to the cleaned list after the freeze and after he has accepted the result.
**Rollback.** Restore the dated copy.
**Privacy.** The report and the event files stay in the private folder. Only totals come here.
**Docs.** Diary (what worked), this plan's change record.

## Phase 9 (only if Phase 8 shows a gain): Techmeme becomes a source

**Decision by Lars (2026-12-22): yardstick first, then a source.** If at least one missed must-see event
was on Techmeme with a downloadable original, this phase goes ahead. If there was none, it is dropped
and Lars gets the figures. From about mid-February; two weeks later if a small source needs extra time.
The code may be written during the freeze, but stays on its own branch and is merged to `main` only after it.

**Outcome.** Once a day Harvester reads Techmeme's overview and fetches the original articles behind its
main headlines.

**Step 1: check the page (agent, keyless).** Save a few dated daily pages as test files. Confirm the form
of the address, that it is not among the closed paths, how the main headlines differ from "more" links,
and which time zone the page day follows. Look again for terms of use. If they forbid automated
reading, stop and tell Lars.

**Design**

- A new source type `TechmemeDaily`, with an address, `max_urls_per_poll` and trial mode like the others.
  A new type is needed because the feed covers only six hours and its links lead to Techmeme itself.
- **One page per day.** Each run reads the latest finished day that has not been read, at most three
  days back after skipped runs, with a pause between pages. A day counts as read only after a
  successful answer. No second request is made within 20 hours, trials included. This memory is a small private
  file under the existing pattern `.*.ron`.
- **Only main headlines, and only the publisher's own address.** "More" links are ignored. An item whose
  only address is a closed Techmeme path is recorded as `no_direct_link` and skipped. Harvester never
  requests such a path or a Techmeme page as an article.
- **Closed sites do not use up the limit.** The poll request carries the sites currently on the block
  list. Their headlines are recorded as `blocked` and skipped before the limit is applied, in the
  page's own order. The ordinary block-list check still follows.
- After that, links go through the ordinary download, rating, summary and selection. A refused article
  is lost, as for any other source. Headline-only notes remain out of scope.
- If the page cannot be read or no headlines are recognised, the source counts as failed for that run
  and says so. It never passes for a quiet day.
- The per-source record and report cover it like any other source.

**Growth.** It gets only the room left under the one-third limit after Phase 8: 8 links per run to start
with, never more than 12. If there is no room, a weaker new source is lowered first.

**Tests**

- Engine, on saved pages: main headlines with original addresses in page order; "more" links ignored;
  closed paths never returned; an unrecognised page is an error, not an empty list.
- I/O with a local test server: one page a day; a second run the same day makes no request; two skipped
  days read three pages with a pause; an error leaves the day unread; trial mode records without
  marking links as seen and still makes no second request within 20 hours.
- Core and batch: blocked sites do not use up the limit; an address another source already brought is
  `already_known`; the record shows the whole path.
- Loader: the new type loads, and a wrong address is refused with the source named. The current build
  skips the type with a warning and loads the rest (`source_loader.rs:119-139`).
- Planted fault: apply the limit before the block list. A test must fail.

**Go-live**

1. Merge to `main` after the freeze.
2. Lars adds Techmeme **last** in the list in trial mode for three runs of either kind, on
   different days. An agent compares the
   recorded headlines with the page.
3. Lars sets the real limit. Three settling runs follow, one of them a morning run, with the same checks
   as in Phase 7. Refused downloads are expected; new block-list entries that hurt another source are
   not.
4. After fourteen days it stays if at least one must-see event reached the archive only through it. Two
   Claude raters judge its archived articles, mixed with others and without knowing the source. This
   is a weaker check than Phase 8, because the independent yardstick is gone.

**Rollback.** Remove or disable the entry; one line in the source list is enough. The code can stay, or
be reverted afterwards.
**From now on Techmeme cannot be a yardstick.** A later measurement needs another daily overview.
**Human testing:** Lars says whether the brief feels overloaded.
**Docs.** Architecture (source types), README (source list settings and private files), ThreatModel (new
site read automatically), ApplicationDescription if it lists source types, CorpusFormat if private files
are named there, Diary, and this decision-log draft for approval:

> **2027-xx-xx - Techmeme is read once a day for its original links**
> Decision: Harvester shall read at most one Techmeme overview page per day covered and fetch only the publishers' own addresses from it. Never request the paths its robots file closes, and never count Techmeme as an independent yardstick while it is a source.
> Context: Its feed covers only six hours. It was the yardstick of the January 2027 measurement and showed events Harvester missed. No terms of use were found, so requests are kept to a minimum.

## Phase 10: summaries keep more facts

Goes live on its own, after Phase 9's fourteen days, or directly after Phase 8 if Phase 9 is dropped.

**Outcome.** Key points are complete sentences, and a long or multi-story article gives up its main
figures instead of only its first story.

**Step 1: choose the limits from saved answers (no paid calls).** Every AI answer is stored in full in
`output\llm_results\` before it is cut. A small read-only example program counts how long the points
really were, how many were cut, and how much longer the archive would have been with other limits.
Starting proposal: at most 10 points, a target of 240 characters and a hard limit of 320.

**Step 2: change the prompt and the check together**

- **Two different lengths, on purpose.** The prompt asks for at most **240** characters. The check accepts
  up to **320**, so a point that runs slightly over is kept whole. The number of points, 10, is the
  same in both. All three are named constants in one place.
- The prompt says: one fact per point, a complete sentence, with actor, figure and date. If the article
  covers several stories, give each important one its own point. Short articles need fewer points.
- A point over the hard limit ends at the last whole word with "...", never mid-word.
- The prompt becomes one constant, `SUMMARY_PROMPT`, version 7. Versions 1-6 are removed from the
  code, since git keeps the history. The test that requires old versions to stay registered changes
  for the summary prompt.
- **One prompt for both uses.** The space reserved when an article is shortened is worked out from the
  same built-in prompt that is sent. Today a saved override changes the reserved space but not the
  request. Whether saved overrides should exist at all is outside this plan.
- `contexts\article_summary.toml` is **not** edited, because that would take effect at once.

**What happens to articles that already have a summary**

| Article | What happens |
|---|---|
| New since the last confirmed archive | Normal: summarised once with the new prompt |
| Same window, already summarised, for example by an extra run the day before | Summarised and scored again. The old summary does **not** make it eligible for the morning archive |
| Waiting from an earlier morning, possibly older than the window | Also summarised and scored again |
| The new attempt fails because of the connection or system | Waits up to seven days, as today |
| The new attempt fails because of its content | Left out and named, even though an old summary exists |
| Outside the window and not waiting | Nothing. The old summary stays and can still fill a desktop export |
| The run reaches its AI limit | The run fails as a whole and publishes nothing, as today. Paid results are kept, and the next run continues |

Better summaries can also change scores and so the selection. To keep the extra work small, go live
right after a morning archive has been confirmed, with no articles waiting if possible. A desktop
app that is still open would go on summarising with the old prompt and pay for it separately, so Lars
closes it before the merge. Its next start builds the new code.

**Limits.** Average archive words per document, as measured by the Phase 2 report, rise by at most 10%,
and total growth including the new sources stays within a third. If step 1 shows more, use fewer or
shorter points.

**Tests**

- Engine: the **actual request** holds the target length and number from the constants; the target is
  below the hard limit; an over-long point ends at a whole word, also with multi-byte text; points of
  241-320 characters are untouched; an eleventh point is dropped; old saved summaries still load and
  still fill an export; the export fixtures stay valid.
- Engine, request and reserved space together: the longest article that preparation lets through fits
  the limit when rendered, with and without a saved override.
- Core: with only a version 6 summary, an article in the window is summarised and then scored again; one
  outside the window is not; a waiting article older than the window is redone; the score is not reused
  from the old summary.
- Batch, keyless with a scripted AI, through the morning path: the redone article is published with the
  new summary; a content failure is named in `left_out`; a connection failure waits; a run that reaches
  its AI limit publishes nothing, and the next run reuses the finished results.
- Planted faults: restore the mid-word cut; let an old summary satisfy the morning check. Each must fail
  a test.

**Go-live.** Check the size of the current window and the number of waiting articles, so that the
redone work fits the run's AI limits. Then merge to `main` and note the date.
**Rollback.** Revert the prompt and limits under the next version number, 8, so that saved results
are never confused, and merge that to `main`. Do not reuse 6 or 7. The same redoing happens once more.
**Human testing:** Lars compares a few summaries in the first two briefs.
**Docs.** ApplicationDescription if it describes summaries, Architecture (it says the reserved space
includes saved overrides), PromptContextFiles (it wrongly says `contexts\` is ignored by git), Diary. No
decision-log entry.

## Phase 11: check the summaries and close

**How quality is judged without paid calls by agents.** Lars's normal runs, of both kinds, produce the
summaries. Claude compares two sets of 40 long or multi-story articles, picked at random: one from the
last complete archive windows before go-live and one from the first after it, each spanning at least
seven days. No source changes in that time.

1. A reader sees only the article text and writes down its three most important facts or figures. The
   reader is not told which period it comes from.
2. A second reader checks which of those facts are in the saved summary.
3. Compare: share of facts kept, points cut off, archive words per document, and share of articles
   selected.

**Success:** the share of facts kept rises by at least 10 percentage points, no point ends mid-word,
and the growth limits hold. **Look again** if the share of selected articles changes by more than a
fifth. **Roll back** if fewer facts are kept than before.

Then update the affected standing documents, write the closing diary entry, record the final figures
as totals here, and mark the plan complete. The plan is done when the changes are live in the morning
run and the checks say what improved and what it cost.

---

## Decided by Lars

- Never-found events first, then summaries. Measured on other weeks than the audit's.
- Theme searches with general industry terms only, exact phrases approved by him. He approved the
  decision-log entry and the five phrases in Phase 5 on 2026-12-23.
- Techmeme: yardstick first, then a source if it would have added must-see events (2026-12-22).
- The morning run will build the latest `main` directly, so the plan has no branch-advance steps
  (2026-12-23).
- The baseline is seven days with any finished run plus two complete morning archives. Desktop sessions
  count for everything except the archive itself (Phase 2b, 2026-12-23). Both archives must be rated by
  GPT-6 Luna (2026-12-27).

## Settled by Claude (open to challenge)

- **At least 3 must-see events** that arrived only through new or repaired sources counts as success.
- **Overlapping sources:** the combination that keeps every gained event stays; between equals, the
  best-performing one.
- **Small sources** (at most one saved article a day) get one extra two-week period before removal.
- **The measured weeks** start no earlier than 11 January 2027, after the settling runs; 18 January if
  Phase 6 or the baseline is not ready in time.
- **The headline word filter** is built only if the trial shows the need.
- **BusinessKorea is a source; the Federal Register is a yardstick only.**
- **Days without any run** are decided from the baseline record. If there are any, searches look further
  back.
- **Growth of at most a third** is provisional. It is measured against what the unchanged sources bring in
  the same days. Passing it during the freeze restarts the weeks.
- **A hard stop at 1,000 searches a month**, and trials stop first. The alternative is to pay a little
  for more. In normal use it is never reached.
- **Techmeme before the summaries**, although it moves the fuller summaries back by about three weeks.
- **A record file instead of a richer log.** The run log is emptied at every start.
- **Trial mode instead of a test tool for live searches.** Keys are read only when a launcher asks, so
  a separate search tool would need a new launch policy.
- **No retry for refused articles.** The site would refuse again. Feeds that suffer from it are dropped.
- **Data Center Dynamics and similar closed sites stay out**, and headline-only notes are not planned.
- **About 7 alternatives per search** as a working guide, if splitting helps in Phase 5. It is not a proven
  limit, and each further search is tried before it is split.

## Open questions

None at present.

## Risks and unknowns

- **The date of the first Luna morning run is not known.** It sets when the baseline ends.
- **Luna is untested on real articles.** If it rates more strictly than GPT-5.4 nano, fewer articles pass.
  Nano's saved ratings remain, so the first Luna run is compared with them on the same articles before the
  baseline is accepted.
- **Few archives.** Two baseline windows and four to seven measured ones are enough to watch growth, but
  not to compare small differences in archive size.
- **The desktop app must be closed before a morning run**, because both lock the output folder.
- **An archive exported from the desktop app is not a morning archive** and is not kept. If one moves the
  starting point of the next morning archive, that window does not count.
- **Every merge to `main` goes live.** There is no longer a step between merged and live, so work outside
  this plan can change a baseline or measured day. The freeze rule in Phase 7 covers this.
- **The cause of the silent searches is not proven.** If splitting does not help, Phase 5 has a second
  round, and the affected names can move to feeds or other searches.
- **A small sample.** Three or five events are few. The report states the range and lists each event
  privately, so the judgement can be checked.
- **Techmeme's permission is unclear.** Its robots file allows the feed, but no terms of use were found.
  The plan keeps to about one request a day and stops if it is refused or told to stop. Its page can also
  change without notice, which shows up as a failed source.
- **Many Techmeme originals are on sites that refuse downloads.** The gain may be smaller than the headlines
  suggest. Phase 8 measures this before anything is built into the morning run.
- **Feeds change.** A site that downloads well today may refuse next month. The per-source report makes
  that visible.
- **Extra runs on the same day** poll the feeds again, so limits per run are not limits per day. The
  growth limit is therefore checked per day.
- **AI_portfolio's cost** (about $10-18 per archive) grows with the archive and is larger than
  Harvester's own ($0.75-1.05). This is the main reason for the one-third limit.
- **Google Alerts seems full at 20 items.** Splitting the alert in Lars's Google account might help. It
  is outside this plan but worth trying after Phase 11.

## Out of scope

The score limit of 60 (passing on everything from 40 would have added 577 articles to 822); telling
the rating AI about holdings or conditions; headline-only notes for closed sites; sending the true
publication date to scoring; whether saved prompt overrides should exist; the desktop user interface;
packing old articles (`docs/plans/Draft.ArticlePruning.md`).

## Documents that change with the work

| Document | Phases |
|---|---|
| `docs/Architecture.md` | 1, 2, 3, 3b, 6b, 9, 10 |
| `docs/CorpusFormat.md`; manifest and its tests in Phase 2 | 1, 2, 9 if needed |
| `docs/ArchiveExportFormat.md` | 2 |
| `README.md` | 1, 2, 2b, 3, 3b, 6b, 9 |
| `docs/ThreatModel.md` | 5, 9 |
| `docs/PromptContextFiles.md` | 10 |
| `docs/ApplicationDescription.md` | 9, 10 |
| `docs/EngineeringDiary.md` | every phase that lands code or a finding |
| `docs/DecisionLog.md` | 3, 5 and 9, each text after Lars's approval |

## Change record

Filled in as changes go live. General descriptions only; exact lists stay in the private folder.

| Date and time | Phase | What went live | Commit or source-list copy |
|---|---|---|---|
| 2026-12-23 06:47 | 1, 2 | Desktop app only: first session with the source record | `34cb7fc` |
