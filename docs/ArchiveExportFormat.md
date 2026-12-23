# Archive Export Format

`archive.md` is a generated interchange artifact, separate from the article
corpus schema. Schema 2 consists of ordered document blocks followed by one
trailing index. A rename or meaning change to an existing field requires an
`export_schema` bump; readers ignore unknown additive fields within schema 2.

An export covers the half-open fetch window `[since, until)`. A parseable date
at `since` is included, and a date at or after `until` falls into a later window.
An export without `since` has only the upper bound. `until` is the submission
time rounded up to a whole second. `since` keeps its exact instant, including
fractional seconds. The request builder and exporter use the same parsed-time
comparison. A malformed date in valid article frontmatter stays in the window.

A morning export also covers carried articles from that target's waiting
record. A document or folded member can therefore predate `window_since_utc`.
Its original fetch date is preserved, so `fetched_from` can precede the window.
The upper bound still applies. Desktop exports have no carry exception.

## Document block

Each block begins with `===== DOC START =====`. Its canonical header ends at
the first blank line, the body follows, and `===== DOC END =====` closes it.
The same header is written in every export mode; raw exports contain the
stripped full article body rather than copied article frontmatter.

| Field | Value | Source | When absent |
|---|---|---|---|
| `url`, `title`, `tokens`, `fetched_utc`, `filename` | Article identity fields | article frontmatter | never |
| `content` | `summary`, `full`, or `full-truncated` | exporter | never |
| `export_schema` | `2` | exporter constant | schema 1 only |
| `doc` | 1-based position in this archive | exporter | schema 1 only |
| `priority` | `1`–`5`, 5 highest | triage result | article not triaged |
| `tags` | Sorted compact JSON array, for example `["AI","chips"]`; `[]` is retained | triage result | article not triaged |
| `triage_model` | Model id from the stored triage cache key | triage cache key | provenance unavailable, or not triaged |
| `signal_key` | Signal-candidate event slug | signal-candidate result | article not scored |
| `signal_score` | `0`–`100`; zero is retained | signal-candidate result | article not scored |
| `themes` | Sorted compact JSON array; `[]` is retained | signal-candidate result | article not scored |
| `folded` | Compact JSON array of folded articles; `[]` is retained | reducer selection, titles from the exporter's window map | export carries no fold report |

Header fields appear in table order. Optional means unavailable, never empty:
a scalar is omitted only when no value exists, while computed zero and empty
collections are written. Triage status is inferred from `priority` alone;
`triage_model` may be absent for a triaged article. Signal status is inferred
from `signal_key` alone.

List fields are one-line JSON arrays. JSON escaping keeps commas, quotes, line
separators, and reserved marker text inside one element. Scalar header values
have CR, LF, U+0085, U+2028, and U+2029 removed. A scalar that would start with
`=====` is prefixed with one space.

`triage_model` records provenance, not current configuration. It is the
`model_id` of the cache key under which the exported triage result was stored:
the metadata snapshot's model for a fresh completion, and the matching stored
key's model for a compatible cache hit. It is omitted if no cache key was
stored. Reducers do not read replay files or current configuration to guess
attribution. Annotation values are read at dialog submit time for the document
selection pinned when the dialog opened.

Annotations and the submit-time priority snapshot come from saved current-key
results for the export window, including compatible dated model aliases.
They work immediately after restart without a processing run. Stale-key results
remain in their stores but supply neither annotations nor priorities. The priority
snapshot includes every window article with current-key triage, including manually
excluded and unselected articles, rather than only the pinned export selection.
The exporter's window membership uses parseable corpus frontmatter, matching
the archive-window metadata scan. An article file the exporter cannot parse
(no frontmatter, or an empty `url`, `title` or `fetched_utc`) is skipped with a
log entry and is outside `window_count`; it never fails the export. If it was
selected, the first surviving folded member replaces it; without a surviving
member the export holds one fewer document. Morning preparation also logs and
skips files that vanish after listing or contain invalid UTF-8. For other
file read errors, including sharing violations, it retries after 250 ms and
then after another second. If all three attempts fail, the run reports
`export_failed`, records no omissions and leaves the target and checkpoint
unchanged for the next run. Desktop export fails on the first read error.
Directory and publication errors can still fail the export. A present but malformed
`fetched_utc` (unparseable RFC3339) stays inside the window. Saved results can
still supply selection, annotations and priorities for undated articles even
though their jobs remain hidden from time-scoped lists without a valid job
fetch time.

In summary mode the body is the newest saved summary for the article's content
hash under any key, including a stale key; otherwise the exporter falls back to
the full article. Dialog and header summary-token estimates resolve the same
summary and count its output tokens, or full article tokens if none resolves.
Reading-pane summaries separately require a current key. The saved-results index
supplies content hashes for these lookups without requiring a live session.
These source changes preserve all field meanings and `export_schema: 2`.

The export deliberately excludes source tier, rationale, reasoning, draft
gist, and confidence.

When a fold report is supplied, every document writes `folded` after `themes`
(or after its last available annotation). Entries are sorted by reason, then URL,
with keys in the order `reason`, `url`, `title`, `signal_key`:

```text
folded: [{"reason":"identical_content","url":"https://b.example/x","title":"Same text elsewhere"},{"reason":"same_event","url":"https://c.example/y","title":"Another report","signal_key":"another-event-slug"}]
```

Reasons are `same_event` and `identical_content`. A member's title comes from
the exporter's own window map and uses scalar sanitising before JSON encoding;
when the URL is absent from that map, the title is omitted and the absence is
logged. An unscored member omits `signal_key`. Each slug is the article's own:
`same_event` does not imply equal `signal_key` values. A document without members
writes `folded: []`. An unavailable selected document is replaced, in its selected
position, by the first available article folded into it in election order.
At submit time the reducer filters both representatives and folded members
against the export window. An out-of-window representative gives its position
to the first in-window folded member in that same order.
The promoted article uses its own annotations and summary and lists the other
members with their original reasons. The promoted member represents the
selection, even if its own URL appears later in the selection. For an ordinary
group neither URL is reported as unavailable. If promotion removes a carried representative's
URL or the whole group is lost, the morning reports each missing carried
URL as `article_unavailable` so it cannot be mistaken for a published carry.
A group with no surviving member writes and counts
nothing in the archive. The morning result names the selected URL in that case.

## Body escaping and trust boundary

The exporter normalises CRLF and lone CR in bodies to LF. After any fallback
truncation, it prefixes one backslash to every body line which, after removing
leading backslashes and trailing whitespace, equals one of these reserved
markers:

- `===== DOC START =====`
- `===== DOC END =====`
- `===== ARCHIVE INDEX =====`
- `===== INDEX END =====`

Readers remove one leading backslash from a line that then reads as a reserved
marker. This rule is reversible for already-escaped lines and leaves a bare
Markdown setext underline (`=====`) untouched.

Only unescaped marker lines, header lines between `DOC START` and the first
blank line, and the trailing index are authoritative. Everything else is
article text even if it resembles headers or index rows. Readers must not infer
metadata from header-looking body lines.

## Trailing index

After the final document block and its blank line, schema 2 writes:

```text
===== ARCHIVE INDEX =====
export_schema: 2
doc_count: 2
fetched_from: 2026-09-07T04:11:09Z
fetched_to: 2026-09-11T09:40:51Z
window_count: 2
unexported_by_priority: {"5":0,"4":0,"3":0,"2":0,"1":0,"unavailable":0}
unexported_folded: {"same_event":0,"identical_content":0}
window_since_utc: 2026-09-07T04:11:08.123456Z
window_until_utc: 2026-09-12T07:00:00Z
doc | line | fetched_utc | priority | signal_key | title
1 | 1 | 2026-09-07T04:11:09Z | 4 | nvda-dmatrix-nvlink-fusion | d-Matrix joins NVLink Fusion
2 | 39 | 2026-09-11T09:40:51Z | - | - | Example without triage
===== INDEX END =====
```

Every new export includes `export_schema`, `doc_count`, `fetched_from`,
`fetched_to`, and `window_until_utc`. An export with a `since` bound also
includes `window_count`, `unexported_by_priority`, `window_since_utc`, and
`unexported_folded` when there is a fold report. Both window fields use RFC 3339
UTC with `Z` and include a fractional part only when it is nonzero. They
follow any coverage fields immediately before the column header. Older
schema-2 exports can lack both window fields.
The index header is a sequence of `name: value` lines
terminated by the column-header line. Readers must locate metadata keys by name
and skip unknown name-keyed lines; they must never parse the header by line
position.

The coverage fields begin immediately after `fetched_to`. `window_count` is
the number of canonical URLs in the exporter's document map after both fetch
bounds and URL deduplication, including articles under `linked/`, before the
selected documents are removed. Morning coverage includes each carried URL
with readable frontmatter once, including those older than the start.
An undated carry already confirmed by the consumer stays out. The upper
bound narrows this population by
excluding dates at or after `until`. An unparseable `fetched_utc` passes the
bounds. Linked pages are included in this population and usually increase
`unavailable` because they are outside triage.

`unexported_by_priority` is compact JSON with exactly these keys, in this order:
`5`, `4`, `3`, `2`, `1`, `unavailable`. Its values count the canonical URLs
remaining after the selection loop. The exporter looks those URLs up in the
submit-time triage priority snapshot. `unavailable` means the saved current-key results held no
usable priority from 1 through 5 for that URL; it does not mean that the article
was never triaged. An out-of-range cached priority is logged and counted as
`unavailable`. The invariant is `window_count = doc_count + sum(values)`.

With a `since` bound and a fold report, `unexported_folded` immediately follows
`unexported_by_priority`. It is compact JSON with keys in the order `same_event`,
`identical_content`. Each value counts distinct canonical URLs listed under that
reason in an exported document's `folded` field that remain in the window map
after the selection loop. The reasons are disjoint: each URL has one reason.
These counts overlap the priority buckets, and their sum is a subset of that
remainder, so `same_event + identical_content <= sum(unexported_by_priority)`.
The fold counts preserve the window invariant and use the same population.
Missing folded URLs are listed without titles but are outside the window and
are not counted.
Readers can cross-check these counts against the document headers.

Coverage is per export, not a cumulative held-back total. Repeating an export
without advancing the checkpoint reuses the same `since` bound, so documents
selected by the first export can be counted as unexported when they are not
selected by the second. Each request has its own `until` bound.

When there is no `since` bound, `window_since_utc` and the coverage fields are
omitted. `window_until_utc` is written even when the desktop checkpoint box is
unticked. Without a fold report, `folded` and `unexported_folded` are omitted.
The column-header line shown
above is part of the format. `line` is the 1-based line of that block's
unescaped `DOC START`.
The exporter writes only LF, including after normalising body CR and CRLF, so
readers count LF delimiters.

`-` marks an absent row value. `|` in index `fetched_utc` and `title` values is
replaced by `/` so it cannot create columns. The document header retains the
sanitised original value. Unparseable timestamps appear verbatim in index rows
and are excluded from bounds. `fetched_from` and `fetched_to` are the minimum
and maximum parseable RFC 3339 values; both are `-` when none parse.

For zero documents a desktop export contains only the index, with `doc_count: 0`,
`fetched_from` and `fetched_to` set to `-`, `window_until_utc`, the column header,
and no rows. With a `since` bound, the window start and coverage fields are also
included. The coverage counts account for the entire window. The leading index
marker identifies the file as an archive artifact under any basename.

### Reader validation

A reader accepts the index only when `export_schema` is supported,
`===== INDEX END =====` exists, the row count equals `doc_count`, document
numbers run from 1 through n, and each `line` points to an unescaped
`===== DOC START =====`. An unsupported version stops with a diagnostic.

A file whose last document block declares schema 2 but whose index is missing
or invalid is reported as corrupt or truncated, not silently treated as schema
1. A reader may rebuild offsets by scanning unescaped marker lines if it says
so. Blocks without `export_schema` use the legacy schema-1 recipe.

Golden and boundary-forgery fixture bytes are maintained at
`crates/harvester_engine/tests/fixtures/archive_export/` and marked byte-exact
in `.gitattributes` for downstream reader tests.
`schema2_folded_since.md` covers both reasons and missing-title accounting;
`schema2_folded_raw.md` covers fold headers without bounded index counts.

## Export targets and publication

Desktop exports take a basename within `output/`. The exporter also supports
an explicit external target path. In both cases, articles are read from the
corpus in `output/` and `harvester-corpus.json` is rewritten there.

Publication stages the new archive as `.<name>.tmp-<random>` in the target
directory and syncs it before a replacing rename. An existing target name
continues to refer to a complete file throughout replacement. On Windows,
replacement tolerates open readers that allow delete sharing. If a reader
blocks delete sharing and the rename returns permission denied, publication
retries up to four times at 50 ms intervals. A failed rename leaves the previous
target in place. NTFS metadata durability across power loss is outside the
contract.

Morning publication first saves the intended window and any known omissions.
That intent also saves new waits and provisional publication marks in
`pending_waiting` and stages the end of waits for ordinary selection omissions
in `pending_passed_over`. The worker prepares the archive in memory without touching
the target. If a document survives, Harvester saves the intent again with all unavailable URLs
and waits for acknowledgement before allowing the worker to replace the target.
A failed intent save prevents publication. If no document survives, Harvester
discards the preparation, clears the intent and records all omissions in one
write without advancing the checkpoint. Startup completes a pending intent
only if the target index matches its window end. Otherwise it clears that
intent and its provisional omissions, waits and retirements. A matching index, a normal
publication reply and recovery of a lost publication reply all commit the
same changes. Both forms of `nothing_new` save waits, retirements and omissions together.

For morning publication, replacing a windowed archive without a kept copy
requires recorded consumer confirmation at or after the archive's
`window_until_utc`. Replacing a legacy archive (schema 1, or schema 2 without a
window) requires this run's processed mark to have a parseable, non-null
`until_utc` at or before the current time. If `fetched_to` parses, the mark
must be at or after it. The last published window end only caps recorded
evidence.
An unconfirmed target, a corrupt archive, or a target whose length or
modification time has changed since it was observed is kept aside first.
The publisher reuses a readable identical kept copy when present. Otherwise it
copies the old archive to a temporary file and syncs it before renaming without
replacement. The first available kept name is
`<stem>-unprocessed-<YYYYMMDDTHHMMSSZ>.md`, followed by `-2`, `-3`, and
ascending suffixes before `.md` on a clash. The stamp comes from the previous
archive's `window_until_utc`, then `fetched_to`, then its file modification time.
The kept temporary file is `.<kept name>.tmp-<random>` in the same directory.
A failed kept copy leaves the old target in place. If replacing the target
fails after keeping the old archive, both names still hold the old bytes.
After interruption, the next publication attempts to remove matching temporary
files whose modification time is more than one hour old. It logs each removal
and continues if a stale file cannot be deleted.

After a morning archive replaces the target, Harvester writes the same bytes to
`output/.archive_history/<stem>-<YYYYMMDDTHHMMSS.mmmZ>.md`, stamped with the
window end, with `-2`, `-3` and so on if the name is taken. This copy is private
to Harvester and separate from the kept copy above. If it fails, Harvester logs
a warning and the result line is unchanged. A failed publication leaves no copy.

The portfolio consumer owns `<target>.processed`, for example
`archive.md.processed`. Its `until_utc`, `doc_count`, and `commit` describe an
archive the consumer processed. Harvester records a parseable, non-null
`until_utc` at or before the current time, and at or before the last published
window end if one is recorded. This evidence can be recorded even when the
window start stays put. It only moves forward and survives restarts.
A null, missing, unreadable, unparseable or future mark leaves saved evidence
in place. Harvester never writes the sidecar.

Harvester stores the desktop checkpoint and per-target portfolio records in
`.briefing_checkpoint.ron`. The historical field name `confirmed_until_utc`
holds the morning window start. The desktop checkpoint can seed that start,
which by itself provides no authority to replace an archive. Consumer evidence
is stored separately in `consumer_confirmed_until_utc`.

For an existing target with a record from before confirmation tracking, the
first publication under this rule deliberately produces one extra
`<stem>-unprocessed-<stamp>.md` kept copy of the previous archive, windowed or
legacy, even if its
processed mark already confirms it. The intent records whether the run started
publication under this rule (`pending_under_tracking`). The target finishes
migration (`confirmation_tracked`) when that publication completes, or when
startup reconciliation finds that publication at the target after a failed or
missed completion save. Runs that publish nothing and publication intents
from older builds leave migration pending. An older build can still read the
window start. If it saves the record, the added fields are dropped and the
next publication with the newer build keeps a copy again.

Each target's `waiting` map uses canonical URLs. It records the fetch time,
the first wait and the earliest published window end containing the article.
A later start alone cannot retire a wait. Replays keep the article until
consumer evidence reaches that end, including a late confirmation of a
superseded copy. A confirmed undated carry stays in `confirmed_undated`
because the date filter cannot prevent a repeat. Naming an article in
`left_out` ends its wait. Older records default to empty waiting lists.

**Do not downgrade.** A pre-Phase-5 build that saves the record drops
`waiting`, `pending_waiting`, `pending_passed_over` and `confirmed_undated`.
Waiting articles fetched before the window start are then lost without
being named. `main`, which the morning run builds, must never move back below
Phase 5 of docs/plans/Plan.HonestOutcomes.md.
Do not run a pre-Phase-5 desktop build on the same output folder while
any article waits.

Older per-target records with a `strikes` field
load with that field ignored.

- An empty checkpoint, including one with only ASCII whitespace or NUL bytes
  after an optional UTF-8 BOM, behaves like a missing file. Saves can replace
  it directly, and `--show-checkpoint` prints `NONE` without a damage warning.
- Malformed RON, an undecodable record, or an I/O read failure stops morning
  startup before polling with `cycle_failed`, reason `record_unreadable`,
  and exit code 20. The checkpoint and target stay in place.
- Morning saves refuse to move or rewrite a malformed or unreadable
  checkpoint. A failed startup or nothing-new save reports `cycle_failed`
  with `record_not_saved` and exits 20. A failed intent save prevents
  publication and reports `export_failed` with `record_not_saved`. A failed
  completion save reports `exported` with `checkpoint_not_saved`.
- The desktop uses the recovered `since_utc` when it can decode the date.
  A desktop checkpoint change or CLI checkpoint edit moves a malformed file to
  `.briefing_checkpoint.unreadable-<YYYYMMDDTHHMMSSZ>[-n].ron` before applying
  the edit. CLI edits report the kept copy on stderr. `--show-checkpoint`
  warns on stderr about malformed or unreadable checkpoints. The next
  morning run uses the existing seed rules for a target without a saved record.

## Batch result line

**Contract limits.** The result line is printed exactly once, as the last
stdout line. Within a result-line version (`v`), fields are never removed,
renamed, or reordered. New fields are only appended. Removing or renaming a
field requires a new `v`. Version 2 carries the articles the morning left out.
The published target always has complete archive bytes, and the desktop
checkpoint advances after publication. An unprocessed previous archive is
kept aside and is never a reason to refuse publication.

The morning launcher and the batch executable's `--archive-out` path report
their outcomes as a final stdout line beginning with `HARVESTER_RESULT ` followed
by an ASCII JSON object, encoded as UTF-8 without a BOM. Every result line uses
version 2, including launcher-generated argument, update (23), and build (24)
failures. All keys are present in this order.

| Key | Value |
| --- | --- |
| `v` | Result line version, currently 2 |
| `status` | Outcome from the exit-code table below |
| `articles` | Document count, or 0 when no archive was published |
| `path` | Published target path, or null |
| `previous_kept` | Kept-aside archive path, or null |
| `previous_superseded` | True when a kept archive's start is at or after the new start |
| `cost_usd` | This run's model cost estimate with six decimal places, or null if the run did not start |
| `cost_basis` | `openai_price_table`: a constant token meaning an estimate from a price table of this run's OpenAI requests; Brave Search requests are not included. A different token means a different basis. |
| `archive_schema` | Archive format version, currently 2 |
| `since_utc` | Resolved window start, or null before resolution |
| `until_utc` | Export window end, or null without an export request |
| `failed_sources` | Sources whose poll failed this run |
| `left_out_articles` | Exact length of `left_out`, with no cap |
| `left_out` | Array of objects with `url`, `title` (source title or null), and `reason`, in URL order. |
| `lock_holder` | Host, PID, and start time of the output lock holder when available, or null |
| `reason` | Fixed outcome token, or null for a clean result |
| `commit` | The full 40-hex commit hash, or null when unknown. The launcher reports the checkout's known HEAD on failures and passes the verified hash to the executable in `HARVESTER_MORNING_COMMIT`. The executable reports null when that variable is unset or invalid. |

Window timestamps use the same RFC 3339 UTC spelling as the archive index,
with a `Z` suffix and any fractional precision of the window start.
Consumers should accept unfamiliar reason tokens.

Only `exported` and `nothing_new` can carry omissions. All other statuses,
including `ai_access_refused` and `quota_halted` cycle failures and publication failures, have
`"left_out_articles":0,"left_out":[]`. The array is always present and
uses `[]` for zero items.

An in-window article is left out if it lacks current triage, a required
summary, or a required score. Pre-triage exclusions and articles below the
priority cutoff are ordinary selection omissions. A carried article passed
over by normal selection counts in `window_count` and its bucket of
`unexported_by_priority`. Its wait ends when publication completes or the
`nothing_new` record is saved. It never appears in `left_out`, even on replay.
A carry whose saved article is gone is named `article_unavailable`.
For missing processing results the `reason` is
`not_finished` when this run recorded no stage failure. Otherwise it is
`failed:` followed by the failed stages, joined with `+` in pipeline order
(`triage`, `summary`, `scoring`). Each failed stage appears once and the
prefix appears once, as in `failed:summary+scoring`.

A selected URL with no surviving document or promoted member has reason
`article_unavailable`. The exporter compares the selection with the documents
it could include. A file can be missing, malformed, outside the window or
stored under a different URL. This reason is independent of the index's
`unavailable` priority bucket.

A redo can re-evaluate articles in the pipeline. Provisional omissions
from a failed run or publication can be reported on that retry. Each URL
reported by an `exported` or `nothing_new` run is remembered for that target.
It stays out of later morning selections and is not listed again, including
after `nothing_new` or on an unconfirmed replay. Once the archive is confirmed
processed and the window start passes an article's fetch date, the date keeps it out of
the morning feed and the per-target record drops its URL. Undated omissions
remain recorded because they have no date by which to age out.

The morning run logs and prints each failed source before the result line.
The byte-exact [formatter fixtures](../crates/harvester_batch/tests/fixtures/result_line/)
cover `exported` with two omissions, `cycle_failed` with `ai_access_refused`,
`ai_unavailable`, `quota_halted`, `source_registry_unreadable` or
`runtime_state_unreadable`, and `nothing_new` with an omission. Each
file is one UTF-8 line with no BOM and a trailing LF.

For `exported`, a results flush failure supplies `results_not_saved` only when
the reason is still null. An earlier `checkpoint_not_saved` or `export_ack_lost`
reason takes precedence.

| Exit code | Status | Effect |
| --- | --- | --- |
| 0 | `exported` | Archive published. After a failed completion save, the next run reconciles the publication if it can read the saved intent. |
| 10 | `nothing_new` | The selection was empty or no selected document survived preparation. The target, sidecar and desktop checkpoint stay in place. The per-target record saves waits and marks any reported omissions as left out. |
| 20 | `cycle_failed` | A run-level failure held back publication. The ordered gate checks `interrupted`, `runtime_state_unreadable`, `result_store_unavailable`, `saved_results_unavailable`, `source_registry_unreadable`, `ai_access_refused`, `ai_unavailable`, `quota_halted`, then `total_failure` of source polls. |
| 21 | `export_failed` | The new archive was not published. A failed intent save reports `record_not_saved`. |
| 22 | `locked` | Another host holds the output folder lock. |
| 23 | `update_failed` | The morning launcher refused the Harvester folder. Reasons are `not_on_main`, `uncommitted_code` (documentation does not count), `changed_during_build`, and `checkout_unreadable`. |
| 24 | `build_failed` | The morning launcher could not build or start the executable. Reasons are `cargo_failed`, `binary_missing`, and `child_start_failed`. |
| 2 | `usage_error` | The arguments, stored OpenAI key or initial window are unusable. The launcher uses `invalid_arguments` or `invalid_archive_out` for argument refusals. |

A failed processing configuration reload or article-list load in any wave
gives `saved_results_unavailable` at the readiness check. A stopped AI worker
or other AI unavailability that passes the earlier checks gives `ai_unavailable`.
This includes a halt after three article requests end in connection or
system failures without an intervening success. Content failures neither
count toward that limit nor reset it.

An unsettled article with only system failures waits for its first seven days
from fetch, measured at the export request. Missing or invalid dates start the
clock at the first saved wait. Success clears only the recovered stage. Other
articles can publish. Waiting URLs are absent from `left_out`. The batch
prints and logs `1 article waits for a later morning` or
`N articles wait for a later morning` and the original URLs before the
unchanged result line. At seven days a still-failing article is named
`failed:<stages>`. A content failure is named immediately. A published
carry remains eligible for replay regardless of age.

If outstanding model requests receive neither a completion nor a usage update
for 15 minutes, processing ends with `cycle_stalled` before publication.
These failures leave `left_out` empty and preserve the archive, sidecar,
record and checkpoint as they stood after startup reconciliation.

A missing or unreadable source list yields `source_registry_unreadable`.
Publication and omission recording are skipped. The archive, processed sidecar
and checkpoint, including the per-target record, stay as they stood after
startup reconciliation. A valid list with zero sources can still publish
articles already in the corpus.

When the gate reaches the model halt check, a refused AI key (HTTP 401 or
403) gives `ai_access_refused` even if a run quota, provider credit limit
or repeated rate-limit or system failures halted dispatch first. The gate leaves the target, processed
sidecar, portfolio record and checkpoint as they stood after startup
reconciliation. It records no omissions. A later run can retry the unfinished
articles. Article content failures, including validation failures, still
appear in `left_out`.

A failed checkpoint load at startup reports `record_unreadable`. A failed
startup or nothing-new record save reports `record_not_saved`.

The morning launcher emits the lines for exit codes 23 and 24, and for its own
argument refusals. The batch executable keeps its existing exit codes.

An interrupt before the publish instruction prevents replacement, including
while preparing the archive or saving the updated intent. After that
instruction the first interrupt leaves publication in control of the outcome.
A second interrupt or an abrupt termination may leave
no result line. The next run reconciles the recorded intent against the
target's index. Under the tolerance-over-refusal preference, if the process dies
after publication but before printing the result line, the next startup retires
that run's omissions without their appearing in a brief. Completed publication
steps and both worker replies reset the acknowledgement watchdog. A lost
preparation reply gives `export_failed` with `export_ack_lost`. The target stays
untouched and the intent remains for startup reconciliation. Once publication
starts, the host waits while the worker can still replace the target. A lost
publication reply makes the host check the index and report `export_ack_lost`.
If the index matches, the saved omissions count just as on a normal reply.
Kept-aside paths are recorded when the copy becomes visible.
