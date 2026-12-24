# Visual Design Spec

This document defines the target visual system for the Harvester desktop UI. It is the single authoritative reference for both design principles and concrete implementation values.

The design tokens are implemented as CSS custom properties in
`frontend/src/styles/tokens.css`, and the UI is rendered in a Tauri window.

The target aesthetic is a contemporary, dense expert-tool: calm, restrained, highly scannable, and optimized for long working sessions on a warm dark theme.

## Design Intent

- Preserve information density without making the interface feel cramped.
- Use typography, spacing, and tone to create hierarchy before adding borders.
- Keep the UI dark with warm-toned neutrals throughout.
- Make the active task, selected item, and primary action obvious within a few seconds.

## Core Principles

### 1. Calm density

The application should feel capable and data-rich, not sparse. Dense does not mean noisy. Every visible element must earn its emphasis.

### 2. One accent system

Use one primary accent color for selection, active tabs, progress, and primary actions. Use one reserved warning color only for destructive or high-attention states.

### 3. Hierarchy through type and spacing

Favor contrast in size, weight, spacing, and tone over decorative framing. If two elements are different in importance, that difference should be visible immediately.

### 4. Flat, not ornamental

Do not use raised bevels, recessed grooves, glow effects, or strong simulated lighting. Depth should come from tone and layout, not from skeuomorphic shadow tricks.

## Color System

All neutrals carry warm yellow-brown undertones. No cool blue-grays anywhere in the palette. Avoid pure black (`#000000`) and pure white (`#ffffff`).

### Surfaces

| Token | Hex | Role |
|-------|-----|------|
| Base Dark | `#141413` | App background |
| Surface | `#1e1e1c` | Panel backgrounds |
| Surface Raised | `#30302e` | Reading pane, elevated containers |
| Surface Overlay | `#3d3d3a` | Tooltips, dropdowns, popovers |
| Selection Fill | `#402c24` | Selected article rows, including hover |
| Priority Top Fill | `#5a372a` | P5 badge |

Adjacent surfaces should differ subtly but clearly. Use tonal steps to separate header, list pane, and reading pane without relying on heavy borders.

### Text

| Token | Hex | Role |
|-------|-----|------|
| Text Primary | `#faf9f5` | Headings, row titles, primary content |
| Text Secondary | `#b0aea5` | Body text, descriptions |
| Text Tertiary | `#87867f` | Metadata, timestamps, muted labels and placeholders on Base Dark and Surface |
| Text Disabled | `#5e5d59` | Disabled controls only |
| Text Success | `#a9c995` | Confirmation that the archive was written |
| Text Warning | `#f29488` | Warning text and the invalid filename outline |
| Text on Accent | `#141413` | Primary button text |

Use Text Secondary for muted information on Surface Raised and Surface Overlay, including
reader markers, dialog notes and badge labels.

### Accent

| Token | Hex | Role |
|-------|-----|------|
| Accent Primary | `#c96442` | Selection edge, primary button fill, progress |
| Accent Hover | `#d97757` | Primary button hover fill |
| Accent Warning | `#b53333` | Stop and failure fills, progress and notice borders |
| Accent Text | `#e08a6c` | Links, active scope, working archive status and advisory notes |
| Accent Text Hover | `#ec9f82` | Link hover, focus and press |

Routine headers should not use warning colors. Status indicators should become vivid only when they require attention. Secondary semantic colors are allowed sparingly where they materially improve scan speed, such as priority levels in triage.

### Borders and Rings

| Token | Hex | Role |
|-------|-----|------|
| Border Default | `#30302e` | Standard panel and card borders |
| Border Subtle | `#2a2a28` | Faint separators where needed |
| Border Control | `#807f79` | Search, dialog input and Archive button borders |
| Priority High Ring | `#69564d` | Decorative 1 px inset ring on the neutral P4 badge |
| Ring Focus | `#e08a6c` | Keyboard focus outline |
| Ring Subtle | `#3d3d3a` | Hover ring on secondary controls |

Use a 2 px outline with space between the ring and the control fill. Use an inset outline on
article rows so the list frame leaves the ring visible. Use the native dark scrollbar through
`color-scheme: dark`. In forced colors, keep the focus outline and the selection edge in
`Highlight`, blend unselected row edges into `Canvas`, and underline the active scope in
`ButtonText`.

### Contrast pairs

The minimums follow WCAG 2.2 AA. Ratios are shown rounded to two decimals. The test compares
unrounded values, and the browser check measures composited colors in the rendered states.

| Foreground | Background | Minimum | Ratio | Where |
|---|---|---:|---:|---|
| `--text-primary` | `--base-dark` | 4.5 | 17.50:1 | Application title and input values |
| `--text-primary` | `--surface` | 4.5 | 15.85:1 | Run and list headings, completion notice, unselected row titles |
| `--text-primary` | `--surface-raised` | 4.5 | 12.55:1 | Blocking and bootstrap text, dialog and reader headings, summary headings |
| `--text-primary` | `--surface-overlay` | 4.5 | 10.34:1 | Hovered or pressed row titles, neutral score and priority badges |
| `--text-primary` | `--selection-fill` | 4.5 | 12.43:1 | Selected row titles, tier, date and retry labels, including hover |
| `--text-primary` | `--priority-top-fill` | 4.5 | 9.89:1 | P5 badge in the list and reader |
| `--text-primary` | `--accent-warning` | 4.5 | 5.72:1 | Stop button and failed pills, including selected rows |
| `--text-secondary` | `--base-dark` | 4.5 | 8.29:1 | Header secondary and ghost actions, quota attention label |
| `--text-secondary` | `--surface` | 4.5 | 7.51:1 | Disclosure, Resume, Dismiss, inactive scope, Clear, stage and activity text, unselected row labels |
| `--text-secondary` | `--surface-raised` | 4.5 | 5.95:1 | Hovered or pressed Archive and disclosure, dialog facts and notes, dialog labels and ghost actions, reader text, date, token count, visibility, empty state, markers, exclusion and tag buttons |
| `--text-secondary` | `--surface-overlay` | 4.5 | 4.90:1 | Hovered or pressed ghost actions, Resume, exclusion and tag buttons, hovered or pressed row labels and dates, neutral pills, Opening… and Stopping… |
| `--text-tertiary` | `--base-dark` | 4.5 | 5.04:1 | Key and checkpoint status, meter labels and detail, input placeholders |
| `--text-tertiary` | `--surface` | 4.5 | 4.57:1 | Run state, list hints, empty list, stage and activity metadata, normal row dates, reprocess notices |
| `--text-success` | `--base-dark` | 4.5 | 10.07:1 | Completed archive notice |
| `--text-warning` | `--base-dark` | 4.5 | 8.22:1 | Key warning, quota warning and failed archive notice |
| `--text-warning` | `--surface` | 4.5 | 7.45:1 | Stage failure counts, run notices and runtime warnings |
| `--text-on-accent` | `--accent-primary` | 4.5 | 4.73:1 | Run and dialog submit in normal and keyboard focus states |
| `--text-on-accent` | `--accent-hover` | 4.5 | 5.90:1 | Run and dialog submit on hover and mouse press |
| `--accent-text` | `--base-dark` | 4.5 | 7.04:1 | Working archive notice |
| `--accent-text` | `--surface` | 4.5 | 6.38:1 | Underlined active scope |
| `--accent-text` | `--surface-raised` | 4.5 | 5.05:1 | Source and summary links, archive advisory notes |
| `--accent-text-hover` | `--surface-raised` | 4.5 | 6.20:1 | Hovered or keyboard-focused source and summary links |
| `--text-disabled` | `--surface-overlay` | Exempt | 1.65:1 | Disabled buttons |
| `--text-disabled` | `--surface-raised` | Exempt | 2.01:1 | Disabled dialog checkbox labels |
| `--ring-focus` | `--base-dark` | 3 | 7.04:1 | Header focus outlines |
| `--ring-focus` | `--surface` | 3 | 6.38:1 | Run and list controls and Run details focus outlines |
| `--ring-focus` | `--surface-raised` | 3 | 5.05:1 | Reader and dialog focus outlines |
| `--ring-focus` | `--surface-overlay` | 3 | 4.16:1 | Inset focus outline on hovered rows |
| `--ring-focus` | `--selection-fill` | 3 | 5.00:1 | Inset focus outline on selected rows, including hover |
| `--accent-primary` | `--surface` | 3 | 4.28:1 | Selection edge against the list surface |
| `--accent-primary` | `--selection-fill` | 3 | 3.36:1 | Selection edge against the selected row fill |
| `--accent-primary` | `--surface-raised` | 3 | 3.39:1 | Native checked checkbox accent against dialog |
| `--priority-high-ring` | `--surface-overlay` | Decorative | 1.58:1 | Decorative P4 ring against the neutral badge fill |
| `--border-control` | `--base-dark` | 3 | 4.59:1 | Search and dialog input borders against their fill, Archive outline against the header |
| `--border-control` | `--surface` | 3 | 4.16:1 | Search input border against list pane |
| `--border-control` | `--surface-raised` | 3 | 3.29:1 | Dialog input and textarea borders against dialog, Archive outline against its hover fill |
| `--text-warning` | `--base-dark` | 3 | 8.22:1 | Invalid filename border against field fill |
| `--text-warning` | `--surface-raised` | 3 | 5.90:1 | Invalid filename border against dialog |

The render-only Run comparison also shows Text Primary `#faf9f5` on `#a9502f`
(5.14:1) and its hover fill `#b05837` (4.64:1). Option B uses the same focus and
disabled treatments as option A.

## Depth and Elevation

Depth comes from tonal differences and ring shadows, not drop shadows or skeuomorphic effects.

| Level | Treatment | Use |
|-------|-----------|-----|
| Flat | No border or shadow | Base Dark background areas |
| Contained | `1px solid` Border Default | Standard panels, cards |
| Focus | `2px solid` Ring Focus outline | Keyboard focus |
| Whisper | `rgba(0,0,0,0.15) 0px 4px 16px` | Elevated overlays, dropdowns |

Do not use inset shadows, glow effects, or heavy drop shadows.

## Typography

Typography should carry a large share of the visual hierarchy.

### Font family

- UI controls, headings, and reading text: a clean contemporary sans-serif such as Inter, Segoe UI, or system-ui.
- Monospaced type: only where tabular alignment or fixed-width data genuinely benefits from it.

### Type scale

| Role | Size | Weight | Line Height | Color Token |
|------|------|--------|-------------|-------------|
| Page Title | 24px | 600 | 1.25 | Text Primary |
| Section Title | 18px | 600 | 1.30 | Text Primary |
| Row Title | 14px | 500 | 1.25 | Text Primary |
| Body | 14px | 400 | 1.50 | Text Secondary |
| Metadata | 12px | 400 | 1.40 | Text Tertiary on Base Dark or Surface, Text Secondary on lighter surfaces |
| Label / Badge | 11px | 500 | 1.25 | varies |

### Guidance

- Use off-white (Text Primary) rather than pure white for body text.
- Reserve bold weight for actual hierarchy, not for routine labels.
- Increase line height in reading views to 1.50 or above.
- Keep long-form reading width controlled to roughly 50 to 75 characters.

## Surfaces and Separation

Major layout regions should be separated primarily through spacing and tonal contrast.

Use:

- Different surface tokens between header, list pane, and reading pane.
- Thin dividers only where panel boundaries are otherwise unclear.
- Interior padding to create breathing room inside panes.

Avoid:

- Heavy box outlines around every region.
- Inset or engraved panel effects.
- Multiple nested frames inside a single pane.

## Tabs

Tabs should be visually light and immediately legible.

Use:

- Flat tab styling.
- Underline the active scope and use Accent Text.
- Use Text Secondary for inactive scopes.

Avoid:

- Heavy boxed tabs.
- 3D tab treatments.
- Multiple competing active indicators.

## Buttons and Actions

Buttons should clearly express priority and intent.

### Button hierarchy

| Variant | Background | Text | Border | Radius |
|---------|-----------|------|--------|--------|
| Primary | Accent Primary | Text on Accent | none | 6px |
| Secondary | transparent | Text Secondary | `1px solid` Border Control for Archive, Border Default for Resume | 6px |
| Ghost | transparent, Surface Overlay on hover or press | Text Secondary | none | 6px |
| Destructive | Accent Warning | Text Primary | none | 6px |

### Guidance

- Establish one clear primary action per context and visually demote the rest.
- Run is the primary action in the workspace. Archive is outlined and uses Text Disabled
  and Surface Overlay when disabled. Its title carries the reason supplied by the view.
- The disabled “Opening…” and “Stopping…” buttons describe work in progress in Text Secondary
  on Surface Overlay.
- The submit button is the primary action inside each dialog.
- Add spacing between bottom-bar actions and visually separate destructive actions from constructive ones.
- Support clear visual treatment for default, hover, focus, active, selected, and disabled states.
- State changes should be visible through tone, accent, or fill changes rather than through heavy animation or dramatic shadow shifts.

### Desktop run surface

- Run is the single Accent Primary action. Process unfinished is a secondary outlined action.
- Stop stays visually separate and uses Accent Warning. While in-flight work drains, it is disabled
  and reads “Stopping…”.
- Pipeline stages may be active together and remain separate rows. A stage with an open total has
  no ETA; when it has no admitted work it reads “Waiting for articles.”
- Bars show remaining new work; work resolved as reused at admission is excluded from their
  length and count text. Results that appear only after admission remain new work. While
  Stopping, bars are empty, statuses are plain labels with no ETA, and counts show new work
  done (Loading articles keeps its full count).
- On article rows, the bar compares queue sizes on one shared scale while the text gives that
  stage's own “N of M to do” fraction. They carry different information by design.
- During a run the panel shows, by default, a compact block of six hairline bars in stage-table
  order with a chevron beside it, in place of a “Running” label. It has no text and no tooltip,
  and it keeps the header row height at both wide and narrow widths.
- Compact bar length is the same remaining new work, on the same scales as the table, and is
  empty while Stopping.
- Each compact track carries the stage's state, so an empty fill still informs. Failures or
  Failed give a warning tint, Active gives a subtle accent tint, and Pending with no work is dim.
  Loading articles is a track-only bar under the same rule.
- The block and chevron are one disclosure button (“Show run details” / “Hide run details”)
  that expands the stage table and activity feed in the shared Run details region below
  the controls. Notices scroll with the expanded table and feed. In the compact layout,
  notices use their natural height. New runtime-state and AI warnings scroll into view during
  expansion without moving focus. If a focused disclosure, Dismiss button, or scroll region
  disappears, move focus to the Run heading so a later Enter or Space cannot start work.
  At 960 × 720 or larger, Run, Stop, the disclosure, the selected headline and at least one
  article row stay visible.
  The compact bars are decorative, and the table's meters provide the per-stage values.
- The expanded or compact choice lasts for the app session and carries over between runs.
  Each launch starts compact.
- A large reprocess notice is muted run-surface text, not a modal or confirmation step.
- The run-finished notice uses the primary accent border. When AI work was stopped by the
  run budget or the provider, it reads "Run stopped early", takes the Accent Warning border,
  and adds the reason and next step as a warning-coloured detail line.
- Failed sources also give the notice the Accent Warning border and a warning-coloured
  detail line summarizing them; the headline stays "Run finished".
- When the download limit holds URLs for the next Full run, the notice adds a secondary-text
  detail line with the count and keeps its usual headline and border treatment.
- The existing `ai_unavailable_message` is visible below the Run controls. API-key and ordinary AI-unavailable notices use muted status text. A saved-result store refusal uses Text Warning, names its file, explains the reason and recovery action, and leaves intake available.
- A session with runtime saving withheld shows a Text Warning line below the Run
  controls. The notice names the saved history file and gives the reason and recovery action.
  Run, Resume, Add URLs and Archive are disabled and their titles give the reason. Ctrl+L
  also respects the intake restriction. An active run can finish if saving is withheld
  during the session.

### Archive export dialog

- Use the `modal-facts` list for article counts, the current checkpoint, and export estimates.
- Open with **Move the checkpoint: later desktop exports leave out everything before now.**
  unchecked. Place the morning archive statement above the checkbox using the muted `modal-note`
  style and associate it with the checkbox as its description.
- When a loaded morning record has a confirmed start, show "Ticking the box does not change
  where the morning brief starts: its next archive starts at \<date and time, local> or later."
  The timestamp gives a lower bound because the desktop cannot see AI_portfolio's processed mark.
- When no loaded morning record has a confirmed start, show "No morning archive has been made
  yet. The first one starts where the last processed archive ended, or at the checkpoint if there
  is none, so ticking the box below may move where it starts."
- Both notes end with “If you tick it, every "Left out of next brief" choice ends once the moved
  checkpoint is saved; without it they stay.”
- Label the mode checkbox “Export only the scored selection”. The submit button reads “Export 5
  selected articles” in scored mode and “Export full archive (12 articles)” in full mode, using the
  counts from the pinned selections.
- If the scored mode has exclusions, say “The scored selection skips 2 articles above the threshold
  that you left out.” If full mode includes left-out stories, say “The full export ignores
  "Left out of next brief": 1 exported article contains a story you left out.” Use each mode's own
  count and omit the mode note when that count is zero.
- For an empty settled selection, give the reason and follow it with “Exporting the full archive
  instead (12 articles).” The reasons are exclusions, no score reaching the threshold, or “No
  article in this export has a score.” If the failed-article count is positive, use “No article in
  this export has a score: scoring failed for 3.” When scoring is unavailable in the dialog,
  use “No article has been scored yet. Exporting the full archive (12 articles).” Omit the
  full-archive sentence for an empty archive. Keep the full-mode exclusion note when its count
  is positive.

## Dialogs

- Archive and Add URLs use a labelled native modal dialog. While it is open, the background is
  inert and Tab and Shift+Tab cycle through enabled controls inside it.
- Archive opens on the output filename and Add URLs opens on the URL field. Cancel, Close and
  Escape return focus to the opener when it is still available. Focus otherwise goes to the
  selected article row, or to the Articles heading if the selected row is absent.
- Export dismisses Archive and sends focus directly to that list fallback. Add URLs stays open
  after a submission and returns focus to the URL field.
- Escape closes the dialog and keeps the article search. With the dialog closed, Escape can clear
  the search. The dim backdrop keeps pointer interaction inside the dialog.
- The raised dialog surface stays centered and scrolls inside its available height. Its scrollbar
  uses the native dark theme. In forced colors the dialog edge and its buttons keep a visible outline.
- If a live update disables the focused control, focus moves to the first enabled control in the
  dialog.

## Links

Links should feel clearly interactive without introducing a second accent system or adding visual noise to dense reading surfaces.

### Link styling

| State | Color | Decoration | Notes |
|-------|-------|------------|-------|
| Default, standalone and metadata | Accent Text | none | Source link below the headline |
| Default, in summary prose | Accent Text | solid underline | Identifies the action independently of color |
| Hover | Accent Text Hover | underline | Keep the layout steady |
| Focus | Accent Text Hover | underline + focus ring | Ring Focus for keyboard focus |
| Active | Accent Text Hover | underline | Keep the pressed state subtle and flat |
| Unavailable marker | Text Secondary | none | Plain text with “(link unavailable)” or “(image unavailable)”. An image with no alt text reads “Image unavailable” |

### Guidance

- Use links for lightweight navigation actions embedded in content or metadata, not for primary workflow actions.
- Prefer link-styled controls near the content they act on, such as an article source line at the top of the reading pane.
- In reading surfaces, reserve underlines for hover and focus on standalone actions. Keep links in summary prose underlined so color alone never identifies them.
- In the reader, pair Text Secondary labels with an Accent Text link target.
- Do not introduce a separate visited-link color unless the screen materially benefits from browsing history; the default system should preserve one accent language.

Avoid:

- Bright blue web-style links that break the warm palette.
- Underlining large volumes of body text by default.
- Styling primary actions as links when they should read as buttons.
- Adding icons, glow, or ornamental treatments unless they solve a real recognition problem.

## Lists and Triage Rows

Lists are scan surfaces, not paragraph surfaces.

Use:

- Compact row padding using `--space-compact` to keep the review list dense.
- Clear separation between row title and supporting metadata.
- Distinct visual treatment for priority and failure markers.
- Selection Fill and a 3 px Accent Primary leading edge for the selected row.

Recommended row structure:

- Priority badge followed by the title in the common title column. P1 through P3 use the
  neutral fill, P4 adds a quiet 1 px Priority High Ring to that fill, and P5 uses Priority Top
  Fill. The text on each badge states the priority.
- Title on its own line, wrapping to at most two lines.
- Fetched time on one muted line beneath the title. Failure pills use Text Primary on
  Accent Warning. Exclusion pills and the Put back button use the neutral palette.
- Show Stopped for cancelled downloads and Held for deferred downloads in Text Secondary on job rows and in selected job details.
- Secondary metadata or tags only if they do not overwhelm scanning.
- The “Articles” heading gives the count for the current list. Use “articles” in desktop text and
  name what core confirms, such as “downloaded” for recorded successful downloads. Both time-based
  lists show the same count of recorded downloads without a fetch date when their time reference is
  known, regardless of search. Results omits the undated note.
- The heading, count, scope buttons, search and list hints stay above the scrolling rows.
  At 960 px the three scope buttons share one row. A new scope or search starts the list at the
  top. Selection keeps its scroll position, and rows added or removed above by ordinary updates
  leave the visible rows in place through the browser's scroll anchoring. Keyboard focus brings the
  entire row into view and the inset outline stays within the row.
- In Results, scored rows show the score, band and tier, including a real score of zero. An
  excluded result has a neutral “Left out” pill. Unscored rows show “Scoring…”, “Not scored yet –
  retries next run” when eligible, “Not scored” otherwise, or “Scoring failed”. The content failure
  gets a warning pill. Each row's accessible name includes the state.
- Results rows show up to three theme pills, with ellipses for themes too wide for the row.
  A neutral `+N` pill describes the additional themes without changing the row's accessible name.

Guidance:

- Use semantic color sparingly to accelerate triage by urgency.
- Prefer badges or pills over dense bracketed inline metadata.
- Move overflow detail such as long tag lists or URLs out of the default row view.
- Align row structure so titles start from a common visual column.

## Reading Pane

The reading pane should behave like an editorial surface inside a tool.

Use:

- Clear distinction between document title, section headings, and body text via the type scale.
- Comfortable line height (1.50+).
- Generous inner padding (16-24px).
- Constrained line length of 50 to 75 characters where possible.
- Surface Raised background to differentiate from adjacent list pane.

Avoid:

- Treating the reading pane as a raw data console unless the content truly requires it.
- Full-width text blocks with minimal margins.

On a scored article, offer “Leave out of next brief” or show “Left out of next brief” with a
neutral “Put back” button. Associate the visible lifetime explanation with “Put back”. For unscored
articles, show the scoring state in the reader, including the last reason for waiting or failure.
Use “Not scored yet – retries next run” when eligible for another run and “Not scored” otherwise,
in the list and reader.

The headline uses the full reader width. The next row shows the source link, fetched date and
token count. Dates and token counts wrap as whole items. A source that is wider than the reader
can wrap within its text, as can an unbroken headline, category or tag. The action row below
holds the retry marker, the exclusion control and its explanation when applicable.

The annotation band shows priority, category and up to three tags. The “+N more” button reveals
the rest and becomes “Show fewer”, keeping keyboard focus on the button. Selecting another
article restores the compact band and scrolls the reader to the top.

## Status Indicators and Progress

Status information should remain visible without dominating the screen.

Use:

- The header shows the archive picked count and the LLM-call budget.
- Muted default presentation using Text Tertiary.
- Show stored-key status on one header line in Text Tertiary, with Text Warning for missing or unreadable entries only. The line appears only when a launcher asked for stored keys.
- The archive meter reads “42 picked for the next brief” with no target or bar. Its hints are
  “Loading saved results…”, “Saved results unavailable”, “No scored articles yet”
  and “None picked yet”. A non-empty selection shows its estimated tokens. A positive backlog
  reads “still processing” while Active or Stopping and “unfinished” while Idle, except during
  loading or unavailability. During either, the meter reads “Picked for the next brief: –”.
  The Run idle line shows the recorded successful downloads, using “1 downloaded article”
  in the singular, and adds the picked count when saved results are available.
- The LLM-call budget uses Text Secondary for attention and Text Warning for danger and
  exhaustion. The corresponding fills use Accent Primary and Accent Warning.
- The archive notice uses Accent Text and a spinner while Working, Text Success for
  Done, and Text Warning for Failed. Done and Failed stay visible until the next Archive press.
- The compact run glance follows the same restraint: state shows as tinted tracks, with no
  glow and no animation.

Avoid:

- Bright status components competing with core content.
- Separate numeric and bar treatments that feel redundant.
- Glows, neon effects, or ornamental progress styling.

## Spacing System

Use a consistent spacing rhythm based on 4px increments.

| Increment | Use |
|-----------|-----|
| 4px | Tight internal gaps |
| 8px | Compact internal spacing |
| 12px | Row and control spacing |
| 16px | Standard pane padding |
| 24px | Major pane padding, section separation |

Dense interfaces still need breathing room at panel edges. Increase spacing around controls before increasing border strength.

When Run details are expanded, `--workspace-min-height` reserves space for the
article panes. At 960 × 720 the combined workspace fixture includes the fixed heading, scope
controls, search, both list notes and a full row inside the scroll region. The budget through
that row is 273 px, and 309 px in Results with long themes, measured in headless Edge. The
reserve is `22rem` (352 px at the default root font size).
Expanded Run details use at least 6rem (96 px). At 960 × 720 the region measured 144 px,
or 111 px with the page header on three lines. Below 960 × 720 the page may scroll.

Windows under 720 px high keep the same reserve with details collapsed. At 50rem wide or less the
panes stack in one column: the list gets at least 20rem, the reader at least 18rem, expanded Run
details at most 12rem, and the page scrolls.

The expanded region, including notices, is capped by `--run-details-max-height` at 31rem
(496 px). The previous expanded height was about 497 px when the feed was full.
Six stage rows with dividers took 275 px, the two 16 px gaps and Activity's top border
and padding took 49 px, the Activity heading and its gap took about 29 px, and the feed
was capped at 144 px.

## Border Radius

Use a restrained radius scale. Cap at 8px.

| Radius | Use |
|--------|-----|
| 2px | Inline badges, tiny elements |
| 4px | Standard buttons, inputs, small cards |
| 6px | Primary buttons, prominent controls |
| 8px | Cards, containers, panels |

Avoid large rounded treatments (12px+). The tool should feel precise, not playful.

## Quick Visual Checklist

When evaluating any screen, ask:

1. Is the active task obvious within two seconds?
2. Is there only one dominant accent system?
3. Are list rows scannable before they are fully read?
4. Does the reading surface support comfortable long-form reading?
5. Are status elements informative without stealing focus?
6. Are borders solving a real problem, or compensating for weak spacing and hierarchy?
7. Do all neutrals maintain warm undertones?

## Non-Goals

This design system should not drift toward:

- Neumorphism
- Heavy skeuomorphic depth
- Decorative glow effects
- Retro terminal aesthetics applied indiscriminately
- Bright multi-accent dashboards unless the screen is truly an operational monitoring view
- Cool blue-gray palettes

## Summary

The target UI should feel like a modern professional desktop tool: dense, serious, and efficient, but visually calm. The interface should communicate structure through typography, spacing, and restrained warm color, not through bevels, grooves, or excessive chrome.
