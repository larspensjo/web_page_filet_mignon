# Harvester desktop UI review

12 December 2026 · Desktop revision `3b6f79b`

**Start with the archive wording.** A reader can exclude a story, see “Excluded from archive”, then export a file that contains it. The next priorities are making failed scores recognizable and keeping the article visible during a run.

The two-pane layout is worth keeping. In the supplied screenshot, aligned headlines and dates make the queue easy to scan. The repeated headline confirms which article is open. The warm surfaces, generous line spacing and clear **Key Points** heading make the summary comfortable to read. Preserve those strengths and the source link to the original article.

## What fits in the default window

These are local renders of the current UI with sample data at the [default 960 × 720 size](../crates/harvester_core/src/view_model.rs#L135). On the left, the reader is idle. On the right, the same article is selected with run details expanded and a full activity feed. Both panes have moved below the visible window.

[![Idle view with crowded article metadata beside an expanded run view with no visible job list or article](visual_design/UIReview-960x720.png)](visual_design/UIReview-960x720.png)

## High priority

### 1. The exclusion button promises more than the export honors

**Evidence from the export rules.** [Exclude from archive](../frontend/src/components/ReadingPane.tsx#L125) removes matching stories from the scored selection. The [full triage export](../crates/harvester_core/src/state/signal_candidate_access.rs#L201) ignores those exclusions. Excluding the last qualifying story can leave zero candidates and [make the full set the default](../crates/harvester_core/src/signal_candidate.rs#L725). The [dialog](../frontend/src/components/ArchiveModal.tsx#L52) then attributes the empty selection to the threshold, even if a high-scoring story was manually excluded.

**Recommendation.** Keep the existing export rules. Use “Exclude from scored selection” and offer “Undo exclusion”. When the full set is selected, say “This export can include stories you excluded from the scored selection.” Update the explanation and action together when the checkbox changes, for example “Export 5 selected articles” or “Export all 12 triaged articles”.

**Check.** Start with one eligible high-scoring article, exclude it and open Archive. Before confirming, a reader should be able to predict whether that story will appear. Repeat with two candidates and switch between export modes.

### 2. Results can turn a failed score into a poor rating

**Reproduced.** A story still being scored, a failed request and a real score of zero all displayed **0 · Tier3 · Low**. The [job list](../frontend/src/components/JobList.tsx#L79) displays placeholder values even though [the data distinguishes these states](../crates/harvester_core/src/state/view_builder.rs#L452). A reader can dismiss a promising story that never received a rating.

**Recommendation and check.** Show “Scoring…” or “Scoring failed” in place of the score, tier and band until a result exists. Make the failure reason available in the reader. Put all three cases side by side and confirm only the completed one shows a numeric zero. Include the state in each row’s accessible name.

### 3. Expanded run details can displace the entire workspace

**Measured.** With the key-status line shown, six stage rows and two activity entries left just 68 CSS pixels of each pane visible at 960 × 720. Twelve entries filled the activity area and left zero pixels of either pane visible. At 1280 × 800 the same feed left 96 pixels. The [run panel](../frontend/src/styles/workspace.css#L28) keeps its height as the panes shrink. Expansion persists between runs in the same session.

**Recommendation and check.** Keep the compact default. Cap the expanded area according to available height and let its details scroll together. Keep Stop and the collapse control in reach. At both sizes, expand during a run, fill the feed and start a second run. The selected headline and at least one job row should remain visible without scrolling the whole window.

## Everyday reading and navigation

### 4. The status area mixes the entire collection, the last day and the export window

**Visible in the screenshot.** “19935 articles”, “0 / 150 articles” and “Not scored yet” sit above a populated **Last 24h** list and a P5 summary. The [total counts jobs](../crates/harvester_core/src/state/view_builder.rs#L115), the list uses fetch time, and the [archive meter](../crates/harvester_core/src/state/archive_meter.rs) counts scored selections since the checkpoint. P5 is triage priority. These values can all be correct.

**Recommendation and check.** Try “19,935 jobs total”, “Archive selection · 0 / 150” and “No scores since checkpoint”. Keep 150 as a target. Label the list with its own count. The 13 undated jobs are [counted across all jobs](../crates/harvester_core/src/state/view_builder.rs#L241), so use “Time filters omit 13 undated jobs” without implying they belong to the last day. Switch scopes and verify the list changes while the archive count retains its meaning.

### 5. Metadata takes the space needed for the story

**Visible and measured.** Even in the wide screenshot, “Exclude from archive” and the date each break into three lines. Twelve tags precede the summary. At 960 × 720 the title reached four lines and tags occupied 107 pixels. Only 172 pixels remained for the summary, about eight lines.

**Recommendation and check.** Give the title the full [reader width](../frontend/src/styles/workspace.css#L588). Group the source, date and tokens below it. Let the exclusion button move as a unit. Show priority, category and three tags followed by a keyboard-accessible “+9 more” for this example. Retest the same title at both widths. Dates and actions should wrap between items, and every tag should remain accessible.

### 6. Important text loses contrast when selected

The summary itself reads well at **5.95:1**. The selected headline drops from **15.85:1** to **3.70:1** exactly when the reader is checking their choice. These ratios use the [CSS colors](../frontend/src/styles/tokens.css) and the [WCAG 2.2 AA benchmark of 4.5:1 for normal text](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html). Disabled controls are excluded.

| Text and background | Ratio | Suggested adjustment |
|---|---:|---|
| Selected row, active scope and primary buttons on orange | 3.70:1 | Dark text on orange gives 4.73:1. For selection, also try a subdued fill with a bright leading edge. |
| Source link on the reading pane | 3.39:1 | Lighten the link color. Even the current hover shade reaches only 4.24:1. |
| Tag, token and date text on gray chips | 2.98:1 | The existing secondary text color gives 4.90:1. |
| “Failed” in warning red on a gray chip | 1.81:1 | Use light text on a warning background, as on the P5 badge, at 5.72:1. |
| Search placeholder on the dark input | 2.80:1 | The existing tertiary text color gives 5.04:1. |

**Check.** Measure normal, hover, focus and selected states before updating the [visual specification](visual_design/VisualDesignSpec.md) and its matching tokens together. Keep the warm palette.

### 7. Dialog focus can reach controls behind the overlay

**Partly verified.** Archive opened with focus inside. The background Run button still accepted programmatic focus while the dialog was open. The [shared dialog](../frontend/src/components/Modal.tsx) handles Escape and focus restoration but leaves the background interactive to keyboard focus. Native Tab behavior still needs a desktop check.

**Recommendation and check.** Follow the [W3C modal dialog pattern](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/). In both Archive and Add URLs, Tab and Shift+Tab should cycle within the dialog and skip disabled actions. Escape should close the dialog and return focus to the opener.

## Visual polish

- **Reserve the strongest fill for Run.** Archive, the active scope and the selected job compete with it. Give Archive a secondary style and the active scope an underline. During a run, [Archive is disabled](../frontend/src/App.tsx#L198) yet retained the same orange fill in the render. Give it a visible disabled state.
- **Make priority easier to scan.** Every visible P4 and P5 badge in the screenshot uses the same warning red. Keep the labels and use a quieter treatment for P4. Reserve warning red for failures and Stop.
- **Keep search within reach.** Scrolling the list also scrolled away the scope controls and search. Let the rows scroll under a compact heading. At 960 pixels, keep Results with the other scopes. The bright scrollbar track in the supplied image also draws the eye between panes. Try native dark scrollbars and retain system high-contrast behavior.

## Review scope

I compared the supplied desktop screenshot with the [visual design spec](visual_design/VisualDesignSpec.md), [architecture](Architecture.md) and [recorded desktop decisions](DecisionLog.md). I rendered the current React components in headless Chrome at 960 × 720, 1280 × 800 and 1412 × 1280 CSS pixels using adapted [test fixtures](../crates/harvester_ui_bridge/fixtures), simulated desktop messages and sample content. The comparison above shows those renders. Native Tauri behavior, screen-reader output and actual export files were outside this check. No application changes were made.
