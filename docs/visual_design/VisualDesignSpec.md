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

Adjacent surfaces should differ subtly but clearly. Use tonal steps to separate header, list pane, and reading pane without relying on heavy borders.

### Text

| Token | Hex | Role |
|-------|-----|------|
| Text Primary | `#faf9f5` | Headings, row titles, primary content |
| Text Secondary | `#b0aea5` | Body text, descriptions |
| Text Tertiary | `#87867f` | Metadata, timestamps, muted labels |
| Text Disabled | `#5e5d59` | Disabled controls, placeholder text |
| Text Success | `#a9c995` | Confirmation that the archive was written |

### Accent

| Token | Hex | Role |
|-------|-----|------|
| Accent Primary | `#c96442` | Active tabs, selection, primary buttons, progress |
| Accent Hover | `#d97757` | Hover state for accent elements |
| Accent Warning | `#b53333` | Destructive actions, stop, high-risk states |

Routine headers should not use warning colors. Status indicators should become vivid only when they require attention. Secondary semantic colors are allowed sparingly where they materially improve scan speed, such as priority levels in triage.

### Borders and Rings

| Token | Hex | Role |
|-------|-----|------|
| Border Default | `#30302e` | Standard panel and card borders |
| Border Subtle | `#2a2a28` | Faint separators where needed |
| Ring Focus | `#c96442` | Focus ring on interactive elements |
| Ring Subtle | `#3d3d3a` | Hover ring on secondary controls |

## Depth and Elevation

Depth comes from tonal differences and ring shadows, not drop shadows or skeuomorphic effects.

| Level | Treatment | Use |
|-------|-----------|-----|
| Flat | No border or shadow | Base Dark background areas |
| Contained | `1px solid` Border Default | Standard panels, cards |
| Ring | `0px 0px 0px 1px` ring shadow | Interactive hover and focus states |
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
| Metadata | 12px | 400 | 1.40 | Text Tertiary |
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
- Active-state emphasis through underline, accent tint, or stronger text weight.
- Lower-contrast inactive tabs using Text Tertiary.

Avoid:

- Heavy boxed tabs.
- 3D tab treatments.
- Multiple competing active indicators.

## Buttons and Actions

Buttons should clearly express priority and intent.

### Button hierarchy

| Variant | Background | Text | Border | Radius |
|---------|-----------|------|--------|--------|
| Primary | Accent Primary | Text Primary | none | 6px |
| Secondary | transparent | Text Secondary | `1px solid` Border Default | 6px |
| Ghost | transparent | Text Secondary | none | 6px |
| Destructive | Accent Warning | Text Primary | none | 6px |

### Guidance

- Establish one clear primary action per context and visually demote the rest.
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
- The existing `ai_unavailable_message` is visible below the Run controls. API-key and ordinary AI-unavailable notices use muted status text. A saved-result store refusal uses the reserved warning red, names its file, explains the reason and recovery action, and leaves intake available.
- A session with runtime saving withheld shows a reserved warning-red line below the Run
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

## Links

Links should feel clearly interactive without introducing a second accent system or adding visual noise to dense reading surfaces.

### Link styling

| State | Color | Decoration | Notes |
|-------|-------|------------|-------|
| Default | `#c96442` | none | Use Accent Primary for standalone links and key metadata links |
| Hover | `#d97757` | underline | Hover should strengthen affordance without changing layout |
| Focus | `#d97757` | underline + focus ring | Use Ring Focus for keyboard focus |
| Active | `#d97757` | underline | Keep the pressed state subtle and flat |
| Disabled / Unavailable | `#5e5d59` | none | Use only when a link-shaped control cannot currently be activated |

### Guidance

- Use links for lightweight navigation actions embedded in content or metadata, not for primary workflow actions.
- Prefer link-styled controls near the content they act on, such as an article source line at the top of the reading pane.
- In reading surfaces, avoid persistent underlines by default; reserve underlines for hover and focus so text remains calm and scannable.
- In metadata-heavy areas, pair Text Tertiary labels with an Accent Primary link target rather than coloring the whole line.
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
- Strong selected-state styling using Accent Primary.

Recommended row structure:

- Priority badge with semantic color, followed by the title in the common title
  column.
- Title on its own line, wrapping to at most two lines.
- Fetched time on one quiet, muted line beneath the title, with a warning pill
  for failures.
- Show Stopped for cancelled downloads and Held for deferred downloads in Text Secondary on job rows and in selected job details.
- Secondary metadata or tags only if they do not overwhelm scanning.
- The “Articles” heading gives the count for the current list. Use “articles” in desktop text and
  name what core confirms, such as “downloaded” for recorded successful downloads. Both time-based
  lists show the same count of recorded downloads without a fetch date when their time reference is
  known, regardless of search. Results omits the undated note.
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

## Status Indicators and Progress

Status information should remain visible without dominating the screen.

Use:

- The header shows the archive picked count and the LLM-call budget.
- Muted default presentation using Text Tertiary.
- Show stored-key status on one header line in Text Tertiary, with Accent Warning for missing or unreadable entries only. The line appears only when a launcher asked for stored keys.
- The archive meter reads “42 picked for the next brief” with no target or bar. Its hints are
  “Loading saved results…”, “Saved results unavailable”, “No scored articles yet”
  and “None picked yet”. A non-empty selection shows its estimated tokens. A positive backlog
  reads “still processing” while Active or Stopping and “unfinished” while Idle, except during
  loading or unavailability. During either, the meter reads “Picked for the next brief: –”.
  The Run idle line shows the recorded successful downloads, using “1 downloaded article”
  in the singular, and adds the picked count when saved results are available.
- The LLM-call budget keeps its existing escalation to Accent Primary and Accent Warning.
- The archive notice uses the accent color and a spinner while Working, Text Success for
  Done, and Accent Warning for Failed. Done and Failed stay visible until the next Archive press.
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
article panes. At 960 × 720 the combined workspace fixture includes the scope controls,
search, both list notes and a two-line first row. The budget through that row is 318 px,
measured in headless Edge. The reserve is `22rem` (352 px at the default root font size).
Expanded Run details use at least 6rem (96 px). At 960 × 720 the region measured 144 px,
or 111 px with the page header on three lines. Below 960 × 720 the page may scroll.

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
