# Engineering Diary

Purpose: durable project memory for AI-assisted development.

## How to use
- Add an entry when a noteworthy implementation lands.
- Add an entry for every bug fix, including lessons learned and prevention.
- Record settled commitments in `docs/DecisionLog.md`, not in this diary.
- Keep entries concise and reference concrete artifacts.
- New entries go to the end of the file.
- A plan in itself, or change thereof, isn't noteworthy. It is meta information, which doesn't mean anything unless the plan is implemented.
- The 308 existing entries are historical record and are not migrated, including existing `Type: Decision` entries.

## Entry Template

## YYYY-MM-DD - Short title
Type: Implementation | Bug Fix
Context: Why this change happened.
Change: What was implemented/changed.
Lessons Learned: (required for Bug Fix)
Prevention: (required for Bug Fix)
Refs: path/to/file.rs, test_name, commit abc1234

## 2026-02-17 - Diary initialized
Type: Decision
Context: Need persistent memory across AI-assisted sessions.
Change: Added explicit diary workflow in AGENTS.md and created this file.
Refs: AGENTS.md, docs/EngineeringDiary.md

## 2026-01-21 - Plan.Main.md

Type: Implementation
Period: 2026-01-21 to 2026-02-13
StartCommit: `a6dd12da`
Context: UDF loop: PlatformEvent -> Msg -> update(state,msg) -> effects -> render(state)-> PlatformCommands. update() is pure. Encapsulation: no “getters” that expose internal struct state broadly; expose capabilities (methods) and small immutable snapshots when needed (e.g., JobRowView). Prefer pub(crate) over pub. Use module facades to keep internals private. * Determinism for logic/tests: deterministic IDs, ordering (BTreeMap/sorted vectors), stable file naming, stable export format. * Finishing intake policy (locked 2026-01-21): SessionState::Finishing keeps the intake closed; drop/ignore paste or start-style messages while draining. Auto-resume from Finishing/Finished is deferred and must be feature-flagged if added later.
Refs: docs/Plan.Main.md

## 2026-01-21 - Plan.Dropbox.md

Type: Implementation
Period: 2026-01-21 to 2026-02-08
StartCommit: `5fe6d2d6`
Context: Goal: make pasted URLs immediately enqueue jobs, restart a finished/idle session automatically, and clear the input box to support rapid paste -> alt-tab flow. Keep the app runnable after every step; each step lists what to expect and how to QA.
Refs: docs/Plan.Dropbox.md

## 2026-01-25 - Plan.ExtractLinksAndCleanMarkdown.md

Type: Implementation
Period: 2026-01-25 to 2026-02-08
StartCommit: `e09719c8`
Context: Reduce output Markdown size by removing bulky URLs (especially share/related links and <img> tags). Extract and keep links in runtime state for future features (tree expansion, link browsing, "download next"). Persist extracted links in the app's saved state (.harvester_state.ron) so they are restored when loading state from the output folder. Keep long-term "main text only" in mind with a clean architecture that can later host additional reducers (boilerplate removal, nav pruning, etc.).
Refs: docs/Plan.ExtractLinksAndCleanMarkdown.md

## 2026-01-27 - Plan.LinksTreeViewMarkers.md

Type: Implementation
Period: 2026-01-27 to 2026-02-08
StartCommit: `a9ce3cf9`
Context: Expose extracted links under each downloaded page/job node in the TreeView, so the user can quickly browse and decide what to download next.
Refs: docs/Plan.LinksTreeViewMarkers.md

## 2026-01-29 - Plan.BarSplitter.md

Type: Implementation
Period: 2026-01-29 to 2026-02-08
StartCommit: `eabee907`
Context: Add a draggable vertical splitter bar between the left panels (PANEL_INPUT + PANEL_JOBS) and the preview panel (PANEL_PREVIEW). Users can drag the splitter to resize the total left width. PANEL_INPUT and PANEL_JOBS resize proportionally; left_panel_width is the sum of both columns (default 600 = 320 + 280).
Refs: docs/Plan.BarSplitter.md

## 2026-02-07 - Plan.Phase0.SecurityPosture.md

Type: Implementation
Period: 2026-02-07 to 2026-02-08
StartCommit: `ba51d068`
Context: The project is transitioning from a manual URL-download tool into an automated RSS + LLM curation pipeline. Phase 0 establishes security foundations before LLM integration begins (Phase 1+). The codebase has a clean Elm-like architecture (pure reducer + declarative effects + async engine), which provides natural insertion points for security enforcement.
Refs: docs/Plan.Phase0.SecurityPosture.md

## 2026-02-08 - Plan.Phase1.LlmFoundation.md

Type: Implementation
Period: 2026-02-08 to 2026-02-08
StartCommit: `4adc0321`
Context: Provider-agnostic LLM abstraction — a trait-based design that supports OpenAI, Anthropic, and Google, with one concrete implementation (OpenAI) to validate the design. Versioned prompt registry — compile-time prompt templates with version tracking, A/B testing support, and injection-resistant document delimiting. Typed DTO outputs with strict validation — structured result types for triage, summary, and briefing, validated fail-closed before any state change. Cost tracking and quota enforcement — per-session limits on LLM calls, tokens, and dollar cost, preventing denial-of-wallet. Replay/evaluation harness — persist every LLM call (input hash, prompt metadata, raw output, validated result) for offline prompt iteration without re-calling the API. Elm-architecture integration — new Msg, Effect, and result variants that route LLM requests through the existing effect system, keeping reducers pure.
Refs: docs/Plan.Phase1.LlmFoundation.md

## 2026-02-08 - Plan.Phase2.ContentPreparation.md

Type: Implementation
Period: 2026-02-08 to 2026-02-09
StartCommit: `be13081f`
Context: Deterministic clean text derivation — a pure pipeline that transforms raw downloaded markdown (with frontmatter, boilerplate, inconsistent formatting) into clean, hashable text with provenance metadata
Refs: docs/Plan.Phase2.ContentPreparation.md

## 2026-02-09 - Plan.Phase3.ExecutiveBriefing.md

Type: Implementation
Period: 2026-02-09 to 2026-02-10
StartCommit: `cec08a29`
Context: Manual-trigger briefing generation
Refs: docs/Plan.Phase3.ExecutiveBriefing.md

## 2026-02-10 - Plan.Phase4.TriageRanking.md

Type: Implementation
Period: 2026-02-10 to 2026-02-10
StartCommit: `6f1e3527`
Context: The Phase 1 LLM foundation already includes TriageResult DTO, PromptId::ArticleTriage, validate_triage(), and LlmConfig::triage_model routing — all ready to use.
Refs: docs/Plan.Phase4.TriageRanking.md

## 2026-02-10 - Plan.Phase5.AutomatedSources.md

Type: Implementation
Period: 2026-02-10 to 2026-02-11
StartCommit: `27403957`
Context: Manual URL pasting doesn't scale for daily briefing workflows - Users want automated intake from trusted sources without full RSS complexity - Establishes foundation for Phase 6 (RSS) by creating pluggable source registry
Refs: docs/Plan.Phase5.AutomatedSources.md

## 2026-02-11 - Plan.Phase6.RssIngestion.md

Type: Implementation
Period: 2026-02-11 to 2026-02-12
StartCommit: `aac326bc`
Context: RSS feeds are the natural scalable intake for content curation (the project's name includes "RSS") - Title/description metadata from feeds enables future "RSS-first triage" (pre-filter before download)
Refs: docs/Plan.Phase6.RssIngestion.md

## 2026-02-11 - Plan.DynamicPromptContext.md

Type: Implementation
Period: 2026-02-11 to 2026-02-11
StartCommit: `494f1b06`
Context: Decouple frequently-changing analyst context (holdings, themes, exclusions) from versioned prompt templates by loading context variables from TOML files on disk and injecting them through the existing but unused context: Vec<(String, String)> plumbing that already runs end-to-end:
Refs: docs/Plan.DynamicPromptContext.md

## 2026-02-12 - Plan.FetchRobustness.md

Type: Implementation
Period: 2026-02-12 to 2026-02-12
StartCommit: `f2b43bf2`
Context: The RSS article downloader has a ~25% failure rate (10 failures out of ~40 jobs across two runs). All failures are HTTP 403 or 401 errors from specific sites:
Refs: docs/Plan.FetchRobustness.md

## 2026-02-12 - Plan.SummaryReuse.md

Type: Implementation
Period: 2026-02-12 to 2026-02-12
StartCommit: `39f5c092`
Context: Current behavior recomputes all article summaries each time the user clicks Generate Briefing, even when most articles were already summarized in a previous run. This increases latency and cost.
Refs: docs/Plan.SummaryReuse.md

## 2026-02-12 - Plan.MarkdownPreviewPane.md

Type: Implementation
Period: 2026-02-12 to 2026-02-12
StartCommit: `021070d4`
Context: Add a preview pane that displays a job's extracted Markdown so the user can: Assess extraction quality — judge whether the download pipeline effectively captured relevant text. Decide keep/skip — quickly determine if a page's content is interesting or should be discarded. Monitor in-progress jobs — see partial content during slow downloads to decide whether to wait for more.
Refs: docs/Plan.MarkdownPreviewPane.md

## 2026-02-12 - Plan.SummaryCacheReuse.MetadataIndependence.md

Type: Implementation
Period: 2026-02-12 to 2026-02-13
StartCommit: `e0cf0c81`
Context: Summary cache lookup fails during Generate Briefing even when inputs are unchanged. Cache entries are stored, but lookups return key unavailable because lookup-time prompt_version and model_id are missing.
Refs: docs/Plan.SummaryCacheReuse.MetadataIndependence.md

## 2026-02-13 - Plan.ConcurrentLlmProcessing.md

Type: Implementation
Period: 2026-02-13 to 2026-02-13
StartCommit: `643dd755`
Context: Triage and briefing currently process article-level LLM requests largely in serial order, which makes end-to-end latency grow roughly linearly with article count. The dominant cost is remote API wait time, not local CPU.
Refs: docs/Plan.ConcurrentLlmProcessing.md

## 2026-02-13 - Plan.MarkdownRenderingImplementation.md

Type: Implementation
Period: 2026-02-13 to 2026-02-13
StartCommit: `7d80a542`
Context: Implement robust markdown rendering in the preview pane using native Win32 Rich Edit, while preserving unidirectional data flow and keeping reducers pure.
Refs: docs/Plan.MarkdownRenderingImplementation.md

## 2026-02-14 - Plan.Step6.PromptLab.TemplateDrafts.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: Implement Prompt Tuning Workflow B (Template Drafts) so Prompt Lab can edit prompt templates safely at runtime, validate them before dispatch, run with draft templates without touching production defaults, and save drafts as explicit file-based versions.
Refs: docs/Plan.Step6.PromptLab.TemplateDrafts.md

## 2026-02-14 - Plan.Step4.PromptLab.MinimalUiManualUrlWorkflow.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: Goal: Add a first usable Prompt Lab UI in the manual URL workflow using existing CommanDuctUI primitives, while preserving UDF boundaries and production workflow isolation.
Refs: docs/Plan.Step4.PromptLab.MinimalUiManualUrlWorkflow.md

## 2026-02-14 - Plan.Step7.PromptLab.CompareModeCheapEnoughSelectionLoop.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: - Implement Step 7 from docs/Plan.Rough.PromptLab.TriageSummaryBriefing.md: run multiple (prompt_version, model, context, template) candidates against one fixed input snapshot and support deterministic "cheap-enough" winner selection. - Preserve existing Unidirectional Data Flow: Msg -> update (pure) -> State -> View, all IO in Effect handlers. - Prompt Lab state must remain isolated from production triage/briefing state mutation.
Refs: docs/Plan.Step7.PromptLab.CompareModeCheapEnoughSelectionLoop.md

## 2026-02-14 - Plan.Step1.PromptLab.DomainSlice.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: Introduce a robust, isolated Prompt Lab domain in harvester_core so Prompt Lab actions and LLM runs can be modeled and tested end-to-end in UDF, without changing existing triage/briefing behavior.
Refs: docs/Plan.Step1.PromptLab.DomainSlice.md

## 2026-02-14 - Plan.Step2.PromptLab.RunMetadataContract.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: _Last updated: 2026-02-15_
Refs: docs/Plan.Step2.PromptLab.RunMetadataContract.md

## 2026-04-27 - Summary preview source link
Type: Implementation
Context: Replace the redundant footer browser action with an inline source link in the Summary preview metadata row while keeping browser opening on the existing Msg::OpenInBrowserClicked path.
Change: Added a generic CommanDuctUI LinkButton style plus text-alignment support, then rewired harvester_app preview layout/render/routing so the source domain renders as a link-styled button and the footer no longer owns an Open in Browser action.
Refs: src/CommanDuctUI/src/styling_primitives.rs, src/CommanDuctUI/src/controls/button_handler.rs, crates/harvester_app/src/platform/ui/render_preview.rs, crates/harvester_app/src/platform/app.rs

## 2026-02-14 - Plan.Step3.PromptLab.PerRunOverrides.md

Type: Implementation
Period: 2026-02-14 to 2026-02-15
StartCommit: `7904f581`
Context: Goal: Allow every Prompt Lab run to choose prompt version and model independently of stage defaults while keeping the UDF pipeline pure and traceable.
Refs: docs/Plan.Step3.PromptLab.PerRunOverrides.md

## 2026-02-15 - Plan.TriageResultPersistence.md

Type: Implementation
Period: 2026-02-15 to 2026-02-15
StartCommit: `b5618412`
Context: Persist triage outcomes so that after app restart, identical articles can reuse prior triage results and skip repeated LLM triage work.
Refs: docs/Plan.TriageResultPersistence.md

## 2026-02-15 - Plan.BriefingDependsOnTriage.md

Type: Implementation
Period: 2026-02-15 to 2026-02-15
StartCommit: `cdc79794`
Context: This plan changes the briefing workflow so briefing input is always triage-filtered first.
Refs: docs/Plan.BriefingDependsOnTriage.md

## 2026-02-15 - Plan.Step5.PromptLab.PromptTuningWorkflow.md

Type: Implementation
Period: 2026-02-15 to 2026-02-15
StartCommit: `bdbd0a99`
Context: Implement Step 5 from docs/Plan.Rough.PromptLab.TriageSummaryBriefing.md: Prompt tuning workflow A for context editing in Prompt Lab.
Refs: docs/Plan.Step5.PromptLab.PromptTuningWorkflow.md

## 2026-02-15 - Plan.PreTriageManualFiltering.md

Type: Implementation
Period: 2026-02-15 to 2026-02-15
StartCommit: `e46ac6df`
Context: Add a manual-assisted filter gate before LLM triage to reduce low-signal articles (video shells, tiny pages, boilerplate-heavy stubs) while keeping operator override and strict UDF flow.
Refs: docs/Plan.PreTriageManualFiltering.md

## 2026-02-15 - Plan.BriefingPreviewPresentationUpgrade.md

Type: Implementation
Period: 2026-02-15 to 2026-02-15
StartCommit: `de739947`
Context: Improve briefing readability and presentation in the preview pane while preserving the unidirectional data flow architecture and keeping rendering robust on the existing Win32 text control.
Refs: docs/Plan.BriefingPreviewPresentationUpgrade.md

## 2026-02-16 - Plan.PreviewBestAvailableInfo.md

Type: Implementation
Period: 2026-02-16 to 2026-02-16
StartCommit: `4e6c0178`
Context: When a user selects a job, the preview pane should always show the best available information in strict priority order:
Refs: docs/Plan.PreviewBestAvailableInfo.md

## 2026-02-16 - Plan.ComboBoxAndRadioButton.md

Type: Implementation
Period: 2026-02-16 to 2026-02-17
StartCommit: `9b87e5b8`
Context: Implement support for Combobox and radio button
Refs: docs/Plan.ComboBoxAndRadioButton.md

## 2026-02-16 - Plan.ComboBoxModelSelectorHardening.md

Type: Implementation
Period: 2026-02-16 to 2026-02-17
StartCommit: `07923490`
Context: Make Prompt Lab model selection reliably visible and usable across lifecycle transitions and Win32 layout/theming edge cases, with clear diagnostics and regression tests.
Refs: docs/Plan.ComboBoxModelSelectorHardening.md

## 2026-02-18 - Unified persistence paths
Type: Bug Fix
Context: `harvester_batch` was saving caches/state with `.json` names while `harvester_app` expected `.ron`, so the GUI never picked up batch-generated caches.
Change: Updated `RuntimePaths` to produce `.ron` files, removed the app-local cache persistence modules, and redirected the UI to `harvester_io`’s load/save APIs; added regression tests to ensure the same path is used end-to-end.
Lessons Learned: Allowing multiple codepaths to own file naming leads to silent divergence of persisted data.
Prevention: Centralize filenames/formats in `harvester_io::RuntimePaths` and cover the shared persistence API with regression tests.
Refs: crates/harvester_io/src/runtime_paths.rs, crates/harvester_app/src/platform/app.rs, cargo test -p harvester_io runtime_paths::tests

## 2026-02-18 - Fix workspace crate coverage in project stats
Type: Bug Fix
Context: `scripts/project-stats.ps1` hard-coded four crates, so newly added workspace crates were omitted from the Rust section and totals.
Change: Replaced hard-coded crate enumeration with workspace-driven discovery from root `Cargo.toml`, fixed crate-level `tests/` lookup to use each crate root, and added a Pester regression test that compares reported crates with `cargo metadata`.
Lessons Learned: Hard-coded project topology in reporting tooling quickly drifts from workspace reality and silently under-reports.
Prevention: Derive crate inventory from workspace metadata and keep a regression test that cross-checks script output against `cargo metadata`.
Refs: scripts/project-stats.ps1, scripts/tests/project-stats.Tests.ps1

## 2026-02-18 - Per-model LLM token usage visibility in app and batch
Type: Implementation
Context: Operators need session-scoped visibility into LLM token usage by resolved model in both GUI and headless batch flows, using the existing `Msg::LlmCompleted` pipeline without introducing side-channels.
Change: `harvester_core` gained a reducer-owned per-model usage ledger (`BTreeMap<String,(u64,u64)>` in `AppState`, updated in `update()` for `CacheStatus::Miss` completions only, exposed via `AppViewModel.llm_usage_by_model`). `harvester_batch` prints compact per-model lines after each cycle row. `harvester_app` extends the footer status bar with the same snapshot. No local accumulators in either binary.
Refs: crates/harvester_core/src/state.rs, crates/harvester_core/src/update.rs, crates/harvester_core/src/view_model.rs, crates/harvester_core/tests/llm_usage.rs, crates/harvester_batch/src/runner.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-02-18 - Token usage display architecture decision
Type: Decision
Context: A draft plan for per-model token usage proposed binary-local accumulators and render-state mutation, which conflicts with the project's unidirectional data flow constraints and risks inconsistent behavior.
Change: Locked direction to reducer-owned per-model usage tracking in `harvester_core`, consumed read-only by both `harvester_app` and `harvester_batch`; replay cache hits are excluded from session consumption totals to avoid overcounting.
Refs: docs/Plan.TokenUsageDisplay.md, crates/harvester_core/src/update.rs, crates/harvester_engine/src/llm/handle.rs

## 2026-02-19 - Prompt Lab templates section layout collapse/width fix
Type: Bug Fix
Context: In Prompt Lab advanced mode with Templates open, the template toggle button label was truncated and a stray white template input field could remain visible even when the template editor was not opened.
Change: Updated `harvester_app` Prompt Lab layout to compute visibility from a canonical predicate set and use the same `show_template_editor_rows` condition for both panel height and row sizing. Introduced shared Prompt Lab layout size constants and a reusable collapsed-row helper for zero-height top-docked sections. Added reducer-side state normalization in `harvester_core::PromptLabState` so `template_editor_open` cannot remain true when Prompt Lab is hidden, advanced mode is disabled, or the template section is closed.
Lessons Learned: In docked Win32 layouts, every conditional branch must explicitly size hidden rows; relying on previous layout state causes stale controls to leak into the visible UI.
Prevention: Derive layout visibility from one canonical state predicate set, enforce Prompt Lab visibility invariants in reducer-owned state transitions, and maintain matrix-style layout tests that cover toggle combinations rather than single happy paths.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_core/src/prompt_lab.rs

## 2026-02-20 - Prompt Lab section toggles migrated from RadioButton to CheckBox
Type: Implementation
Context: Prompt Lab section controls (`Compare`, `Context`, `Templates`, `Run details`) were implemented as `BS_AUTORADIOBUTTON` controls even though they are independent booleans. This semantic mismatch repeatedly caused dark-theme regressions when new button-like controls were added, because the split between creation-time dark-mode enablement and style-application-time classic rendering was easy to miss.
Change: `commanductui` gained a new `CheckBox` control type.
Refs: src/CommanDuctUI/src/types.rs, src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/src/controls/checkbox_handler.rs, src/CommanDuctUI/src/controls/paint_router.rs, crates/harvester_app/src/platform/ui/constants.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/app.rs

## 2026-02-20 - Render function section extraction and diff helper consolidation
Type: Implementation
Context: `harvester_app` UI rendering had grown into a single oversized `render` function with long, repetitive `tree_state` change-detection chains, making it harder to reason about and safely extend.
Change: Refactored `harvester_app` render orchestration into section-level functions (`layout`, `status`, `token progress`, `main controls`, `prompt lab`, `preview`) and introduced a shared `emit_if_changed` helper for repeated state-diff patterns while preserving command emission behavior and ordering.
Refs: crates/harvester_app/src/platform/ui/render.rs

## 2026-02-21 - Harvester batch launcher design hardening
Type: Decision
Context: The initial launcher design conflicted with the requirement that ENTER runs immediately, mixed side effects into reducer responsibilities, and relied on fragile command-string and stderr parsing patterns that would reduce robustness.
Change: Updated the launcher design to enforce UDF with explicit effect requests, argv-based command execution, startup capability probing for checkpoint flags, dynamic layout sizing, and in-scope Pester coverage for reducer/render/effects.
Evidence: Reviewed against `crates/harvester_batch/src/cli.rs` and updated `docs/plans/Design.harvester-batch-tui-launcher.md`.
Refs: docs/plans/Design.harvester-batch-tui-launcher.md, crates/harvester_batch/src/cli.rs, ministry-of-future-plans/browser/Input.psm1

## 2026-02-21 - Delta briefing design hardening
Type: Decision
Context: The initial delta-briefing draft captured the core idea but left key robustness gaps around prompt variable injection, render-size control, and centralized path ownership, which could cause noisy prompts and long-term maintenance drift.
Change: Revised the design to use reducer-owned history with capped retention, explicit load/save effects, dedicated extra template variables for `previous_briefings`, rendered-size safeguards, and a `RuntimePaths`-owned history path.
Evidence: Cross-checked against current briefing orchestration and LLM rendering flow, then updated `docs/plans/Design.delta-briefing-design.md`.
Refs: docs/plans/Design.delta-briefing-design.md, crates/harvester_core/src/update.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_io/src/runtime_paths.rs

## 2026-02-21 - Delta briefing implementation plan hardening
Type: Decision
Context: The initial delta-briefing implementation plan contained several brittle implementation details (context-variable duplication risk, incomplete prompt-size safeguards, and fragmented path ownership) that could cause regressions during coding.
Change: Rewrote the plan to align with current reducer/effect/LLM plumbing, added explicit `extra_template_vars` and rendered-size guard requirements, centralized history path ownership in `RuntimePaths`, expanded regression tests, and added backlog status guidance for `FI-Storage-BriefingHistory-0001`.
Evidence: Updated `docs/plans/Plan.delta-briefing.md` after source cross-check with `harvester_core`, `harvester_io`, and `harvester_engine`.
Refs: docs/plans/Plan.delta-briefing.md, crates/harvester_core/src/update.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_io/src/runtime_paths.rs, docs/FutureIdeas.md

## 2026-02-21 - Harvester batch TUI launcher implementation
Type: Implementation
Period: 2026-02-21
Context: Implement a PowerShell TUI launcher (Elm/Redux UDF) for `harvester_batch`: key input → action → pure reducer → effects → follow-up actions. Fully covered by Pester 5 unit tests across all layers.
Change: Six modules shipped: `Data.psm1` (action/param defs), `Reducer.psm1` (pure state management), `Effects.psm1` (IO/process calls), `Input.psm1` (key mapper wrapping submodule), `Render.psm1` (frame-diff rendering), `Start-HarvesterBatch.ps1` (main loop). 140 Pester tests.
Key bugs fixed during implementation: (1) Pester 5 BeforeAll/Describe scope isolation — helpers need `function script:Name` inside `BeforeAll`. (2) `Import-Module -Global` required inside modules to expose dependencies to global scope. (3) `Set-StrictMode -Version Latest` + `ConvertFrom-Json` — must use `$json.PSObject.Properties['Key']` not dot notation for undefined properties. (4) Pester `-ModuleName` in `Mock` must match the .psm1 filename, not a logical alias. (5) `[Console]::CursorVisible` throws in headless environments — wrap in `try/catch`. (6) PowerShell `-ne` is case-insensitive by default — use `-cne` in frame-diff comparisons. (7) `List[object[]]::Add()` fails when pipeline-enumerated output is passed — use `List[object]` instead.
Refs: scripts/harvester_launcher/, scripts/tests/HarvesterLauncher.Tests.ps1, scripts/Start-HarvesterBatch.ps1, docs/plans/Plan.harvester-batch-tui-launcher.md

## 2026-02-21 - Pester 5 module scoping in PowerShell TUI tests
Type: Bug Fix
Context: While implementing the harvester_batch TUI launcher, Pester tests were failing with `CommandNotFoundException` for functions that should have been in scope after `Import-Module` calls in `BeforeAll`.
Change: Two fixes applied: (1) `Import-Module` inside a module's own script body imports as a *nested module*, scoping exported functions to the parent module only — not to the global session. Fixed by adding `-Global` to `Reducer.psm1`'s `Import-Module Data.psm1` call so Data's functions are always in global scope. (2) Functions defined at `Describe` scope (outside `BeforeAll`) are not accessible from `It` blocks in Pester 5 due to discovery-vs-execution phase isolation. Fixed by moving helper functions into `BeforeAll` with `function script:FuncName { ... }` so they're in the test script's scope and accessible from all `It` blocks.
Lessons Learned: Pester 5 runs `Describe` body code during discovery (before module imports run), so helper functions defined there cannot call imported cmdlets. `It` blocks run in a child scope that does not inherit from the `Describe` discovery scope. Module-internal `Import-Module` without `-Global` creates a nested module visible only within that module.
Prevention: Always define test helper functions inside `BeforeAll` using `function script:Name`. When a module requires another module's exports to be globally accessible (e.g., because tests import them independently), use `Import-Module <path> -Force -Global` inside the depending module.
Refs: scripts/harvester_launcher/Reducer.psm1, scripts/tests/HarvesterLauncher.Tests.ps1

## 2026-02-24 - Trends and tabs: design and implementation planning
Type: Decision
Context: The right-pane preview area had grown into a single overloaded surface handling four
distinct responsibilities: selected-article preview, briefing preview, Prompt Lab output override,

## 2026-04-02 - Footer operation progress bar
Type: Implementation
Context: Polling previously exposed only a disabled button, and triage/summary progress lived only in status text. The UI needed one shared, compact progress surface for the active operation without breaking the reducer-owned state model or footer height.
Change: Added reducer-owned `OperationProgress` projection in `AppViewModel`, tracked poll totals/completions in `SourceStateIndex` via new `Msg::PollStarted { total }`, auto-switched to `PollStats` when polling completed, and rendered a collapsible footer label + progress bar using the existing diff-based layout/render pipeline.
Refs: crates/harvester_core/src/source_state.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/update.rs, crates/harvester_io/src/effect_runner.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs
and future content types. Separately, there was no way to see how coverage of companies,
technologies, products, or themes was evolving across the archive over time. The user requested
a tab system to give each content type its own surface, plus an entity trend chart that the LLM
populates automatically from summaries (no hard-coded keyword lists).
Change: Produced `docs/plans/Design.trends-and-tabs.md` (brainstormed, reviewed, and hardened
against current source) and `docs/plans/Plan.trends-and-tabs.md` (five-slice implementation plan).
Key design decisions locked: content-area tabs using existing RadioButton-row pattern; entity
extraction added to summary prompt V4 (companies, technologies, products); themes reuse existing
triage tags; entity sidecar index `.entity_index.ron` with race-safe serialized upsert lane;
rebuild from markdown scan + cache join; GDI+ chart control deferred to Slice 5 with text/table
view in Slice 4.
Refs: docs/plans/Design.trends-and-tabs.md, docs/plans/Plan.trends-and-tabs.md

## 2026-02-24 - Harvester batch launcher TUI rendering fixes for Windows console
Type: Bug Fix
Context: `Start-HarvesterBatch.ps1` rendered malformed borders and shifted rows in some Windows terminals due to console encoding defaults, a wide/ambiguous selection glyph, and unbounded preview text pushing pane borders.
Change: Updated the PowerShell harvester launcher TUI (`scripts/harvester_launcher` + startup script) to force UTF-8 console output, render explicit top borders in both panes, use a narrow selection marker glyph, clamp right-pane preview text before padding, and raise layout minimum height to account for the added border row. Added Pester regression tests for top borders, marker glyph choice, preview border preservation, and min-height sizing.
Evidence: `Invoke-Pester scripts/tests/HarvesterLauncher.Tests.ps1`
Lessons Learned: Console TUI layout correctness depends on three separate invariants at once (encoding, glyph display width, and explicit string truncation); fixing only one can leave visually similar border corruption.
Prevention: Keep renderer regression tests that assert pane border characters and preview-row right borders under long input, and treat non-ASCII TUI glyphs as width-sensitive choices (prefer known narrow glyphs).
Refs: scripts/Start-HarvesterBatch.ps1, scripts/harvester_launcher/Render.psm1, scripts/harvester_launcher/Reducer.psm1, scripts/tests/HarvesterLauncher.Tests.ps1

## 2026-02-24 - Harvester launcher checkpoint show strict-mode optional property fix
Type: Bug Fix
Context: Choosing `Show current checkpoint` in `scripts/Start-HarvesterBatch.ps1` crashed before running the command because the effect dispatcher assumed every `RunCheckpointCommand` effect object carried a `CustomDate` property.
Change: Hardened the launcher effects dispatcher to read `CustomDate` as an optional field for both hashtable and PSCustomObject effects, defaulting to an empty string for non-date checkpoint actions. Added a Pester regression test that exercises the `cp-show` path through `Invoke-LauncherEffects`.
Evidence: `Invoke-Pester -Path scripts/tests/HarvesterLauncher.Tests.ps1 -CI` (141 passed).
Lessons Learned: Under `Set-StrictMode -Version Latest`, dot-accessing a missing property/key in heterogeneous effect payloads is a runtime error; optional effect fields must be read via explicit existence checks at the effect boundary.
Prevention: Treat effect payloads as versioned/partial contracts, centralize optional-field extraction in dispatcher code, and add dispatcher-level tests for action variants that intentionally omit optional fields.
Refs: scripts/harvester_launcher/Effects.psm1, scripts/tests/HarvesterLauncher.Tests.ps1

## 2026-02-24 - Briefing coverage window injected into aggregate briefing prompt and preview
Type: Implementation
Context: Time-limited briefing checkpoints filter article inputs, but the generated briefing did not explicitly tell the recipient what period was covered, making it easy to misread an intentionally filtered briefing as all-time coverage.
Change: `harvester_core` now snapshots a per-run briefing coverage window label from the active checkpoint, passes it to aggregate briefing requests as a `briefing_time_window` extra template variable, and includes the same label in briefing preview session metadata. `harvester_engine` adds aggregate briefing prompt `v6` (set active) so the coverage window is rendered and the model is instructed to mention it in the executive summary without mutating `v5` semantics.
Evidence: `cargo test -p harvester_core aggregate_briefing_effect_includes_checkpoint_time_window_extra_var -- --nocapture`; `cargo test -p harvester_core briefing_format_preview_includes_coverage_window_when_present -- --nocapture`; `cargo test -p harvester_engine aggregate_briefing_active_version_is_v6 -- --nocapture`; `cargo test -p harvester_engine v6_system_template_contains_briefing_time_window_slot -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_core/src/briefing.rs, crates/harvester_core/src/update.rs, crates/harvester_engine/src/llm/prompts/briefing.rs, crates/harvester_engine/src/llm/prompts/mod.rs

## 2026-02-25 - Preview tab ghost square from multiple Fill panels
Type: Bug Fix
Context: After adding preview tabs, a persistent small white square appeared at the top-left of the preview pane. The artifact remained even with no selected job, indicating a hidden control/layout issue rather than header text content.
Change: Updated `harvester_app` tab-panel layout rules so only the active preview tab panel uses `DockStyle::Fill`; inactive tab panels now collapse with zero-height `Top` docking. Added a layout regression test that enforces exactly one Fill tab panel under `PANEL_PREVIEW`.
Evidence: `cargo test -p harvester_app preview_tab_panels_use_single_fill_rule -- --nocapture`
Lessons Learned: A UI layout workaround that depends on unsupported toolkit semantics (multiple sibling Fill docks with “collapsed” sizes) can fail as visual artifacts far from the feature code.
Prevention: Encode toolkit layout constraints directly in app layout builders (one Fill child per parent) and add tests that assert structural layout invariants, not only resulting sizes.
Refs: crates/harvester_app/src/platform/ui/layout.rs, preview_tab_panels_use_single_fill_rule

## 2026-02-25 - CommanDuctUI hard-fails invalid multi-Fill layouts
Type: Bug Fix
Context: The preview-tab artifact exposed that `CommanDuctUI` accepted unsupported layouts with multiple sibling `DockStyle::Fill` rules, logged a warning, and proceeded with degraded rendering instead of failing at the boundary.
Change: `commanductui` now validates `DefineLayout` rules and returns a hard error when any parent has more than one `DockStyle::Fill` child. Added unit tests for both rejection and valid one-Fill-per-parent layouts, and released the submodule as `0.4.1`.
Evidence: `cargo test --manifest-path src/CommanDuctUI/Cargo.toml define_layout_validation -- --nocapture`
Lessons Learned: Silent degradation in foundational UI infrastructure obscures the true fault domain and turns contract violations into expensive visual debugging.
Prevention: Treat layout rule sets as validated input contracts at `DefineLayout` boundaries and prefer explicit errors over best-effort behavior for unsupported docking combinations.
Refs: src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/src/command_executor.rs, src/CommanDuctUI/Cargo.toml, src/CommanDuctUI/CHANGELOG.md

## 2026-02-25 - Briefing loader URL alias matching for redirected/mobile variants
Type: Bug Fix
Context: `engine.log` showed repeated `[briefing-loader] selected url missing from corpus` warnings during startup because persisted briefing selections used URL variants (e.g., `www`/`m`/`edition`, `http` vs `https`, query-tagged URLs, and Cisco newsroom path variants) that did not exactly match archived markdown frontmatter URLs.
Change: Hardened `harvester_engine` briefing URL lookup alias generation to match across host-prefix variants (`www.`, `eu.`, `m.`, `edition.`), `http`/`https` scheme variants, query/no-query forms, and the Cisco `newsroom.cisco.com/content/r/...` to `/c/r/...` path shape. Added integration tests covering each matching case and cleaned an unrelated unused import warning in `harvester_io`.
Evidence: `cargo test -p harvester_engine --test briefing_loader_integration filtered_loader_matches`; `cargo build`
Lessons Learned: URL equality in cross-stage pipelines is a contract boundary, not a string-compare detail; if one stage stores fetched/canonicalized URLs while another stores selected/source URLs, alias matching must explicitly model common transformations.
Prevention: Keep URL-lookup normalization/aliasing centralized in the briefing loader and add regression tests for every new real-world mismatch observed in logs before adjusting warning policy.
Refs: crates/harvester_engine/src/briefing.rs, crates/harvester_engine/tests/briefing_loader_integration.rs, crates/harvester_io/src/effect_runner.rs

## 2026-02-25 - Block interstitial pages from entering the article archive
Type: Bug Fix
Context: Some fetches were succeeding technically but landing on consent/captcha/interstitial pages (e.g., Yahoo consent and site captcha challenge endpoints). Those pages were exported as markdown and later caused briefing-loader corpus mismatches and noisy warnings when selected article URLs no longer matched archived interstitial URLs.
Change: Added a pure blocker-page classifier in `harvester_engine` (URL and narrow content heuristics) and invoked it in `run_job` before export so interstitial pages fail with `FailureKind::BlockedContent` instead of being written to the archive or persisted as completed jobs. Added unit tests for Yahoo consent, captcha challenge URLs, content-based verification pages, and a false-positive regression case.
Evidence: `cargo test -p harvester_engine blocker_page -- --nocapture`; `cargo build`
Lessons Learned: “Successful HTTP fetch” is not the same as “valid article acquisition”; pipelines need an explicit post-fetch content validity gate before persistence, especially when redirects can land on interstitial products.
Prevention: Keep interstitial detection as a centralized pure classifier with real-world regression fixtures and extend it from observed logs before adding ad hoc per-site exceptions downstream.
Refs: crates/harvester_engine/src/blocker_page.rs, crates/harvester_engine/src/engine.rs, crates/harvester_engine/src/types.rs

## 2026-02-25 - Prompt Lab advanced tab mode ignored legacy visibility flag
Type: Bug Fix
Context: After moving Prompt Lab into its own right-pane tab, clicking `Advanced` selected the radio button but did not reveal advanced sections because the layout still gated Prompt Lab visibility on the old left-panel `prompt_lab.visible` flag.
Change: Updated `harvester_app` Prompt Lab layout rendering to treat Prompt Lab as visible when the active tab is `PromptLab`, independent of the legacy visibility flag. Added a render regression test that asserts advanced layout rows expand when the Prompt Lab tab is active even if `prompt_lab.visible` is false.
Evidence: `cargo test -p harvester_app prompt_lab_tab_advanced_layout_does_not_depend_on_legacy_visible_flag -- --nocapture`
Lessons Learned: UI refactors that relocate a feature can leave hidden gating booleans behind; duplicated “visibility” concepts must be re-derived from the new owner state (here: active tab) instead of preserved by coincidence.
Prevention: When migrating a panel into a tab/surface, audit render and layout code for all legacy visibility predicates and add regression tests that intentionally keep old flags false while the new navigation state is active.
Refs: crates/harvester_app/src/platform/ui/render.rs, prompt_lab_tab_advanced_layout_does_not_depend_on_legacy_visible_flag

## 2026-02-25 - Generate Briefing now switches directly to Briefing tab
Type: Bug Fix
Context: After introducing right-pane tabs, clicking `Generate Briefing` left the UI on the default `Summary` tab even though the briefing workflow had started, which made the user manually switch tabs to follow briefing progress/output.
Change: Updated `harvester_core` reducer handling for `Msg::GenerateBriefingClicked` to select `AppTab::Briefing` immediately before starting briefing orchestration. Extended the reducer test to assert the tab switch alongside the existing emitted effects and briefing phase transition.
Evidence: `cargo test -p harvester_core generate_briefing_emits_load_effect -- --nocapture`
Lessons Learned: Feature actions that previously relied on a single shared preview surface need explicit navigation updates after tabbed UI refactors; preserving old side effects alone is not enough to preserve user-visible flow.
Prevention: For tabbed surfaces, add reducer tests that assert both domain state changes and `active_tab` transitions for primary workflow entry actions (e.g., Generate Briefing, Prompt Lab open).
Refs: crates/harvester_core/src/update.rs, generate_briefing_emits_load_effect

## 2026-02-25 - Button-like controls missing dark theme style — recurring pattern
Type: Bug Fix
Context: Trends category radio buttons (BUTTON_TREND_COMPANIES/TECHNOLOGIES/PRODUCTS/THEMES) appeared with light/white backgrounds because they were created via `CreateRadioButton` but never assigned `StyleId::RadioButton` via `ApplyStyleToControl`. Two Prompt Lab source buttons (BTN_SOURCE_FROM_TRIAGE, BTN_SOURCE_TYPE_URL) were also found unstyled when the regression test ran. Without a style, `handle_wm_ctlcolorbtn` returns `None` and Windows falls back to system-default (light) colors. The same pattern had silently affected other controls in earlier slices.
Change: Added `ApplyStyleToControl` for the four trend category buttons and two source buttons. Added `every_button_like_control_has_a_style_applied` unit test in `layout.rs` that collects all `CreateButton`/`CreateRadioButton`/`CreateCheckBox` control IDs and asserts each has a corresponding `ApplyStyleToControl` command — the test fails at CI time the moment a new button is added without styling.
Lessons Learned: `initial_commands()` in layout.rs has a two-step, spatially separated pattern: control creation (~line 170) and style application (~line 2100), far apart in the same file. There is nothing in the type system to enforce the pairing. The omission is silent at compile time and only visible as a visual regression at runtime on Windows.
Prevention: `every_button_like_control_has_a_style_applied` test in `crates/harvester_app/src/platform/ui/layout.rs` now acts as the guard. Any future `CreateButton`/`CreateRadioButton`/`CreateCheckBox` without a matching `ApplyStyleToControl` will fail this test immediately.
Refs: crates/harvester_app/src/platform/ui/layout.rs, every_button_like_control_has_a_style_applied

## 2026-02-25 - Summary tab no longer falls back to briefing/shared preview content
Type: Bug Fix
Context: After switching to the Briefing tab during briefing generation, returning to the Summary tab with no selected article could display briefing output because Summary still fell back to the legacy shared `preview_text` content path.
Change: Updated `harvester_app` summary-tab rendering to use only `right_pane.summary_markdown` and show an explicit empty-state message when no article is selected. Added a render regression test that prevents briefing text from leaking into the Summary viewer in the no-selection case.
Evidence: `cargo test -p harvester_app summary_tab_without_selected_article_shows_empty_state_not_briefing_preview -- --nocapture`
Lessons Learned: Tab migrations require strict ownership of displayed content; retaining generic fallback content paths inside tab renderers reintroduces cross-tab leakage when selection state is absent.
Prevention: For each tab renderer, define a tab-specific empty state and add tests that set conflicting legacy preview fields to ensure tab content is sourced only from the tab’s view model fields.
Refs: crates/harvester_app/src/platform/ui/render.rs, summary_tab_without_selected_article_shows_empty_state_not_briefing_preview

## 2026-02-26 - Prompt Lab moved to left panel tab bar
Type: Implementation
Context: Prompt Lab occupied a right-pane tab alongside Triage/Summary/Briefing/Trends. This meant the user could not view lab configuration and lab results simultaneously, and lab results (`output_json`) had no viewer at all. Moving Prompt Lab to the left panel gives the user side-by-side config+result visibility by routing lab output into the existing right-pane viewers.
Change: Added `LeftTab { JobList, PromptLab }` enum and `LeftPaneView` to `harvester_core`. Left panel now has a tab bar with two tabs; right panel drops the PromptLab entry. When `left_tab == PromptLab` the right-pane viewers show lab results instead of production content. Auto-switch after lab run completion routes the right pane to the matching content tab. Affected subsystems: `harvester_core`, `harvester_app`.
Evidence: `cargo nextest run` — 850/850 passed; `cargo clippy --workspace --all-targets -- -D warnings` — clean.
Refs: crates/harvester_core/src/tabs.rs, crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/app.rs

## 2026-06-11 - Custom TabBar widget replacing radio-button tab bars
Type: Implementation
Context: The three tab bars (right-pane tabs, left-pane tabs, trend-category selector) were built from Win32 panels + radio buttons, which gave no hover feedback, no accent underline, and no easy styling. A custom TabBar widget was needed to provide a polished native look consistent with the dark theme.
Change: Added custom `HarvesterTabBarControl` Win32 WndProc widget in `commanductui` (v0.7.0). Implements hover fill, 3 px accent underline for the active tab, and 40 %-blended inactive text color. Introduced `ControlKind::TabBar`, `StyleId::TabBar`/`TabBarAccent`, `AppEvent::TabBarSelectionChanged`, and four new `PlatformCommand` variants (`CreateTabBar`, `SetTabBarItems`, `SetTabBarSelection`, `SetTabBarStyle`). Added `from_index`/`to_index` conversion methods to `AppTab`, `LeftTab`, `TrendCategory` in `harvester_core`. Migrated all three tab-bar sites in `harvester_app` to use the new widget; removed dead radio-button panel/button constants. Affected subsystems: `commanductui`, `harvester_core`, `harvester_app`.
Evidence: `cargo nextest run` — all tests pass; `cargo clippy --workspace --all-targets -- -D warnings` — clean.
Refs: src/CommanDuctUI/src/controls/tab_bar_handler.rs, crates/harvester_core/src/tabs.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/app.rs

## 2026-06-11 - Bug: tab click did not trigger content change
Type: Bug Fix
Context: After the TabBar widget was introduced, clicking a tab visually updated the selection (accent line moved) but the content pane did not change. Programmatic switches (e.g., auto-switch after briefing generation) worked correctly.
Change: Fixed `tab_bar_handler` to send `WM_APP_TAB_SELECTED` to the root ancestor window (`GetAncestor(hwnd, GA_ROOT)`) instead of the direct parent (`GetParent`). The tab bars are grandchildren of the main window (nested inside panel HWNDs), so the direct parent is a plain panel whose WndProc calls `DefWindowProcW` and silently drops the unrecognised message.
Evidence: Clicking tabs now dispatches `AppEvent::TabBarSelectionChanged` and switches content correctly.
Lessons Learned: Custom controls that send `WM_APP_*` notifications must target the root-ancestor window, not the immediate parent, when they may be nested inside intermediate panels. `GetParent` is only safe when the control is a direct child of the main window (as the splitter is).
Prevention: When adding a new custom WndProc control that raises a `WM_APP_*` notification, always use `GetAncestor(hwnd, GA_ROOT)` as the message target.
Refs: src/CommanDuctUI/src/controls/tab_bar_handler.rs, commit 155031f

## 2026-02-26 - Coalesced pre-triage refreshes during source polling
Type: Implementation
Context: `Poll Sources` enqueues many jobs in quick succession, and each `JobDone` previously triggered a full pre-triage article reload (`LoadArticlesForTriage`) that reloaded persisted completed jobs and re-ran `content_prep` across the corpus. This produced repeated expensive work and made polling feel much slower than the RSS fetch itself.
Change: Added a serialized, debounced pre-triage refresh worker in `harvester_io` that coalesces repeated `LoadArticlesForTriage` requests and runs only the latest refresh request per burst. Added timing logs for source polling and article-loading effects (`briefing`, `briefing-prereq`, and pre-triage refresh) to expose elapsed time and coalescing behavior. Affected subsystems: `harvester_io`.
Evidence: `cargo build`; `cargo test -p harvester_io drain_latest_triage_refresh_requests_keeps_latest_batch -- --nocapture`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_io/src/effect_runner.rs, drain_latest_triage_refresh_requests_keeps_latest_batch

## 2026-02-27 - Reducer-owned pre-triage refresh coordinator
Type: Implementation
Context: The IO-layer debounce worker from 2026-02-26 coalesced bursts within a 300 ms window, but the reducer still dispatched one `LoadArticlesForTriage` effect per `JobDone`. Spaced job completions (e.g. after a `Poll Sources` run) therefore produced multiple sequential refreshes. The debounce worker also held the only guard against stale results arriving out of order.
Change: Replaced per-`JobDone` dispatch with a reducer-owned `PreTriageRefreshCoordinator` state machine. Demand is recorded on `JobDone`/`RestoreCompletedJobs` and dispatched from `Msg::Tick` (75 ms cadence) after a configurable quiet window: `QUIET_TICKS_NORMAL=4` (~300 ms) for single job completions, `QUIET_TICKS_AFTER_POLL=16` (~1200 ms) after a poll burst. Poll-burst gating blocks dispatch until `poll_sources_ended && jobs_in_flight==0`. `MAX_WAIT_TICKS=80` (~6 s) prevents starvation. Added `request_id: u64` to `Effect::LoadArticlesForTriage`, `Msg::TriageArticlesLoaded`, and `Msg::TriageArticlesLoadFailed`; the reducer silently discards results whose ID does not match the current in-flight request. Background refresh failures no longer poison the active triage session. Removed the interim IO-layer debounce worker; `LoadArticlesForTriage` now spawns a direct IO thread per dispatch. Affected subsystems: `harvester_core`, `harvester_io`.
Evidence: `cargo nextest run` — 437+ tests pass; `cargo clippy --all-targets -- -D warnings` — clean on `harvester_core`, `harvester_io`, `harvester_batch`.
Refs: crates/harvester_core/src/pre_triage_coordinator.rs, crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs, crates/harvester_io/src/effect_runner.rs, docs/plans/Plan.pretriage-refresh-coordinator.md

## 2026-02-27 - Batched app-loop post-processing and async latest-wins persistence
Type: Implementation
Context: Pre-triage load IO was already fast, but user-visible readiness lagged because the app thread still did burst-multiplied post-processing (`state.view()`/render work and repeated refresh URL snapshots) plus synchronous persistence writes.
Change: `harvester_app` now drains and reduces messages in batches, then performs one post-processing pass per batch: one render for dirty batches, one input-clear command, and one pre-triage refresh evaluation action with a single completed-URL snapshot. `harvester_core` now records refresh-evaluation intent on `JobDone`/`RestoreCompletedJobs` and schedules coordinator refresh from `Msg::EvaluatePreTriageRefresh`, removing per-message URL snapshot cloning from the reducer hot path. Added `harvester_io::PersistenceWorker`, a bounded latest-wins worker (`Mutex<Option<_>> + Condvar`) with debounce + max-flush interval and atomic writes via `persist_runtime_state`; app-thread synchronous state writes were removed. Scope check: `harvester_batch` has an independent dispatch loop, so batch-parity handling was added there by draining message bursts and applying a single refresh evaluation per drained batch.
Evidence: `cargo build`; `cargo test -p harvester_io persistence_worker -- --nocapture`; `cargo test -p harvester_core multiple_job_dones_within_quiet_window_emit_exactly_one_triage_load -- --nocapture`; `cargo test -p harvester_core restore_completed_jobs_schedules_and_dispatches_after_quiet_window -- --nocapture`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_app/src/platform/app.rs, crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/msg.rs, crates/harvester_batch/src/runner.rs, crates/harvester_io/src/persistence_worker.rs, crates/harvester_io/src/persistence.rs

## 2026-03-01 - Archive action now exports triage-filtered archive.md
Type: Implementation
Context: `Archive` previously triggered engine `export.txt` for all markdown files, which did not match briefing/triage workflows. The feature needed to export only triage-eligible articles (priority > cutoff), preserve briefing checkpoint filtering, and keep deterministic triage ordering.
Change: `harvester_core` now emits `Effect::ArchiveRequested { ordered_urls, since_utc }` from reducer state (`briefing_triage_policy`, triage session, briefing checkpoint). `harvester_io` handles this effect by spawning a dedicated archive writer that calls new `harvester_engine::build_triage_archive`, writing `archive.md` with delimiter blocks plus full raw markdown documents ordered by triage priority (via reducer-provided URL order). Affected subsystems: `harvester_core`, `harvester_engine`, `harvester_io`.
Evidence: `cargo test -p harvester_core`; `cargo test -p harvester_engine output`; `cargo test -p harvester_io archive_requested_writes_archive_markdown_for_selected_urls`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_core/src/effect.rs, crates/harvester_core/src/update.rs, crates/harvester_engine/src/export.rs, crates/harvester_engine/tests/output.rs, crates/harvester_io/src/effect_runner.rs, crates/harvester_core/tests/update_behaviour.rs

## 2026-03-01 - Clarified updater prompt as text-return contract
Type: Decision
Context: The updater prompt wording implied direct file overwrite, which could trigger tool-write behavior in CLI agents despite this script being designed as a text-return pipeline with local atomic writes.
Change: Refined the updater contract in the plan-review loop prompt to explicitly require returned Markdown text and forbid file edits/permission requests. This aligns model behavior with script ownership of writes.
Evidence: `scripts/Invoke-PlanReviewLoop.ps1` syntax parse check passed (`Parser::ParseFile` returned OK).
Refs: scripts/Invoke-PlanReviewLoop.ps1

## 2026-04-09 - harvester_core state module split
Type: Implementation
Context: `crates/harvester_core/src/state.rs` had grown past 5,000 lines and mixed reducer-owned state, link helpers, view-building logic, and tests into one file, which made navigation and safe refactoring harder.
Change: Converted `state.rs` into a directory module and extracted focused submodules for job state, UI state, indirect-link handling, pure link helpers, view building, and state tests while preserving the existing `AppState` API and crate-internal import surface.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/job_state.rs, crates/harvester_core/src/state/ui_state.rs, crates/harvester_core/src/state/indirect_links.rs, crates/harvester_core/src/state/link_helpers.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs

## 2026-03-01 - Claude plan loop isolation and UTF-8 CLI encoding
Type: Decision
Context: Plan-review loop runs should be deterministic and not inherit prior Claude session state, and generated markdown had mojibake (`ΓÇö`) from an encoding mismatch in the CLI capture path.
Change: Defaulted Claude CLI args to `--no-session-persistence` in the loop and set process native-command encoding to UTF-8 (`Console` input/output plus `$OutputEncoding`) before invoking model CLIs.
Evidence: `scripts/Invoke-PlanReviewLoop.ps1` syntax parse check passed (`Parser::ParseFile` returned OK).
Refs: scripts/Invoke-PlanReviewLoop.ps1

## 2026-03-01 - Updater prompt now requires independent validation of review claims
Type: Decision
Context: Review outputs can include incorrect or out-of-scope suggestions, and blindly applying them degrades plan quality.
Change: Strengthened the plan-updater prompt contract to require claim-by-claim validation against the current plan and source code, apply only correct/relevant suggestions, and document rejected suggestions with rationale in `Notes`.
Evidence: `scripts/Invoke-PlanReviewLoop.ps1` syntax parse check passed (`Parser::ParseFile` returned OK).
Refs: scripts/Invoke-PlanReviewLoop.ps1

## 2026-03-02 - Since Checkpoint Tab
Type: Implementation
Context: Users needed a way to see only articles fetched since the last briefing checkpoint without scrolling through older jobs. Archive and Briefing already had this filter; the UI had no equivalent.
Change: Added a new `SinceCheckpoint` left-pane tab. Threaded `fetched_utc` from the engine through `JobOutcome` → `Msg::JobDone` → `JobState` → `JobRowView`. Persisted via `PersistedJob` for restart correctness. Fixed reducer tab-selection logic that was overriding any non-PromptLab tab to `JobList` by splitting `close_prompt_lab()` into `close_prompt_lab_internals()` (tab-selection concern) and `set_left_tab()`. Extracted shared `passes_since_filter_dt` / `passes_since_filter_str` helpers into `harvester_engine/src/since_filter.rs` to keep semantics consistent across Archive, Briefing, and the new tab while respecting the crate dependency graph.
Inclusion semantics: Since Checkpoint intentionally includes in-flight and failed jobs (fetched_utc = None → include by default), unlike Archive/Briefing which only see completed on-disk articles. This gives users visibility into work in progress.
Evidence: `cargo build --all-targets` clean. 280 harvester_core tests pass (1 pre-existing failure in `poll_burst_waits_for_engine_jobs_to_drain_before_dispatching` unrelated to this change). 95 harvester_engine, 59 harvester_io, 0 harvester_app lib test failures. `cargo clippy --all-targets -- -D warnings` clean.
Lessons Learned: `JobState` constructors exist in multiple inline test functions scattered across state.rs — track all callsites when extending a struct. The `close_prompt_lab()` function conflated two concerns (tab selection + lab state); splitting them made `Msg::LeftTabSelected` correctly handle any tab without side-effect overrides.
Refs: crates/harvester_engine/src/since_filter.rs, crates/harvester_core/src/tabs.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/update.rs, crates/harvester_app/src/platform/ui/render.rs, docs/plans/Plan.since-checkpoint-tab-design.md

## 2026-03-03 - PromptLab URL resolve now avoids corpus-wide content prep
Type: Bug Fix
Context: Selecting a single article triggered `ResolvePromptLabInputFromUrl`, but the loader path performed a full archive scan and `content_prep` derivation for every markdown file before filtering to one URL. This produced large INFO bursts and unnecessary work/latency for a single click.
Change: Added a single-URL fast path in `harvester_engine` filtered loading: when exactly one URL is requested, the loader now scans markdown frontmatter in deterministic order, resolves URL aliases, and derives content only for the first matching article instead of deriving all articles. Multi-URL behavior remains unchanged. Affected subsystems: `harvester_engine`, `harvester_io`.
Evidence: `cargo test -p harvester_engine filtered_loader_single_selection_ignores_unrelated_invalid_markdown -- --nocapture`; `cargo test -p harvester_io resolve_effect_success_emits_ok_msg -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Reusing a bulk-oriented data path for single-item interactions can silently turn O(1)-intent UI actions into O(N)-workload side effects, which then look like "log noise" but are real compute amplification.
Prevention: Add explicit single-item code paths (or indexed lookups) for URL-targeted workflows and require tests that include unrelated malformed corpus entries so single-item resolve remains isolated from archive-wide scanning failures.
Refs: crates/harvester_engine, crates/harvester_io, filtered_loader_single_selection_ignores_unrelated_invalid_markdown

## 2026-03-03 - Left-tab jobs/triage reorganization completion pass
Type: Implementation
Context: The Jobs/Triage left-tab IA plan had landed partially, but key operator-facing pieces were still missing: a reducer-wired scope toggle in the jobs pane, explicit tab/scope event coverage, and integration-style burst safety coverage for tab/scope switches.
Change: Completed the missing slice across `harvester_app` and `harvester_core`: added a `Since checkpoint only` jobs-pane checkbox control wired to `Msg::JobListScopeSet { scope }`, synchronized checkbox render state from `job_list_scope`, added neutral jobs-header placeholder messaging for empty triage/review conditions, and added new app/layout/render/core integration tests for left-tab mapping, scope events, jobs-pane visibility on all job-oriented tabs, and burst updates with tab/scope switching.
Evidence: `cargo build`; `cargo test -p harvester_app`; `cargo test -p harvester_core --test left_tab_scope_integration`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_app/src/platform/ui/constants.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_core/tests/left_tab_scope_integration.rs, docs/plans/Plan.left-tabs-jobs-triage-reorganization.md

## 2026-03-03 - CommanDuctUI layout/checkbox hardening
Type: Implementation
Context: A visible UI regression risk remained in any app using CommanDuctUI with docked header rows: layout rules could silently accept invalid dock sizing, and checkbox rows relied on fixed pixel heights that were brittle under DPI/font scaling.
Change: Hardened `commanductui` by validating docked edge rules (`Top/Bottom/Left/Right`) require non-negative `fixed_size`, added DPI-aware minimum checkbox height helpers, and enforced minimum native checkbox height in layout application for `ControlKind::CheckBox`. Added regression tests for header+checkbox+fill non-overlap and new validation failure cases. Bumped submodule version to `0.7.2` and updated its changelog.
Evidence: `cargo test -p commanductui`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Refs: src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/src/controls/checkbox_handler.rs, src/CommanDuctUI/Cargo.toml, src/CommanDuctUI/CHANGELOG.md

## 2026-03-04 - Token progress now respects Since checkpoint scope
Type: Bug Fix
Context: The jobs-pane `Since checkpoint only` scope correctly filtered visible rows, but the top token progress bar continued to use all-time totals, which made the scoped view misleading and inconsistent with operator intent.
Change: Updated `harvester_app` token-progress rendering to compute the numerator from scope-filtered jobs when `JobListScope::SinceCheckpoint` is active, while preserving all-time behavior for `JobListScope::All`. Added a render regression test that asserts both label text and progress bar position use only since-checkpoint token totals in scoped mode.
Evidence: `cargo test -p harvester_app token_progress_uses_since_checkpoint_scope_total_when_enabled -- --nocapture`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Scope toggles that filter rows should also drive summary metrics in the same surface, otherwise the UI can present internally inconsistent state even when each piece is individually correct.
Prevention: For each new scope/filter control, add explicit render tests for aggregate labels and progress indicators (not only row visibility) so scoped metrics regressions are caught early.
Refs: crates/harvester_app/src/platform/ui/render.rs, token_progress_uses_since_checkpoint_scope_total_when_enabled

## 2026-03-05 - Batch loop tick injection and output simplification
Type: Bug Fix
Context: `harvester_batch` cycles were settling with pre-triage/triage/summary counters at zero because the dispatch loop never emitted `Msg::Tick`, so reducer-owned pre-triage refresh dispatch never ran.
Change: Updated `harvester_batch` dispatch loop to emit cadence-guarded ticks (75 ms) before AI orchestration, skip same-iteration settlement when orchestration enqueues a follow-up action, and block settlement during active pre-triage work phases (`LoadingArticles`, `Reviewing`). AI orchestration/ticks are now enabled only when `OPENAI_API_KEY` is present and non-empty, preventing no-LLM runs from stalling in triage orchestration and restoring regular cycle completion/output cadence. Simplified cycle output to `Jobs(new/done/fail)`, `Triage(ok/fail)`, and `Summaries(ok/fail)`, and changed final summary to a single line including total new articles.
Evidence: `cargo test -p harvester_batch`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Batch/headless loops that rely on reducer-owned time coordination must inject periodic ticks explicitly; omitting the tick path silently disables downstream pipelines even when all other orchestration code is present.
Prevention: Add a batch-runner checklist item and regression tests that verify `Action -> Tick -> Effect -> Action` loops execute under headless dispatch (including orchestration handoff settlement behavior).
Refs: crates/harvester_batch/src/runner.rs, runner::tests::test_dispatch_loop_ticks_drive_pretriage_from_restore_signal

## 2026-03-06 - Article click defaults to triage when summary is missing
Type: Bug Fix
Context: Clicking an article always switched the right pane to the Summary tab, which produced an empty/placeholder summary view for unsummarized articles even when triage details existed.
Change: Updated `harvester_core` selection reducer behavior to choose the right-pane tab by selected-article summary availability: `Summary` when a completed summary exists, otherwise `Triage`. Added reducer tests for both no-summary and summary-present paths.
Evidence: `cargo test -p harvester_core job_selected_without_summary_selects_triage_tab_and_requests_resolve`; `cargo test -p harvester_core job_selected_with_summary_selects_summary_tab`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Selection actions that imply view focus should derive from content availability in reducer state, not fixed tab defaults, to avoid empty-first UX paths.
Prevention: For each selection-driven tab switch, add paired reducer tests that assert behavior for both data-present and data-missing states.
Refs: crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs

## 2026-03-06 - Launcher tests shifted from constant literals to behavior checks
Type: Decision
Context: Launcher Pester tests contained many assertions that hard-coded configuration literals (default values/counts), causing maintenance churn without improving confidence in runtime behavior.
Change: Updated the launcher test strategy to focus on behavior/data flow (state to argv/effects, clamping, and value propagation) and removed constant-only assertions from the data/default sections.
Evidence: `Invoke-Pester -Path scripts/tests/HarvesterLauncher.Tests.ps1` (130 passed).
Refs: scripts/tests/HarvesterLauncher.Tests.ps1

## 2026-03-07 - Triage click now opens Triage Results tab
Type: Bug Fix
Context: Clicking `Triage articles` from the Jobs tab could leave the left pane on `Jobs`, making it unclear that triage mode is a global workflow transition and not only a background operation.
Change: Updated `harvester_core` reducer handling for `Msg::TriageClicked` to select `LeftTab::TriageResults` once triage preconditions are satisfied (before metadata-load fallback), and added a reducer test that locks the Jobs -> Triage Results transition when triage starts.
Evidence: `cargo test -p harvester_core triage_clicked_switches_to_triage_results_tab_when_triage_can_start -- --nocapture`; `cargo test -p harvester_core --test left_tab_scope_integration -- --nocapture`; `cargo clippy --all-targets -- -D warnings`; `cargo build` attempted but blocked by locked `target/debug/harvester_app.exe` (os error 5).
Lessons Learned: Workflow-trigger actions should explicitly drive companion navigation state in the same reducer path; otherwise users can end up in a view that contradicts the active mode.
Prevention: Add reducer tests for every workflow entry action asserting both effect dispatch and expected pane/tab focus transitions.
Refs: crates/harvester_core/src/update.rs, update::tests::triage_clicked_switches_to_triage_results_tab_when_triage_can_start

## 2026-03-07 - Prompt Lab briefing runs now use history snapshot without mutating history
Type: Bug Fix
Context: Prompt Lab A/B testing for aggregate briefings needs prompt parity with production (`previous_briefings`/time-window guidance) while remaining state-isolated so one candidate run does not alter inputs for subsequent candidates.
Change: Updated `harvester_core` Prompt Lab aggregate-briefing dispatch to inject `previous_briefings` and `briefing_time_window` as read-only `extra_template_vars` snapshots, and added reducer tests proving Prompt Lab aggregate completion does not emit `SaveBriefingHistory` nor mutate briefing history state.
Evidence: `cargo test -p harvester_core prompt_lab_aggregate_request_includes_previous_briefings_extra_var -- --nocapture`; `cargo test -p harvester_core prompt_lab_aggregate_completion_does_not_update_history -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: A/B labs must mirror production prompt inputs via explicit snapshot injection; otherwise quality comparisons are confounded by prompt mismatch rather than model/prompt differences.
Prevention: For each Prompt Lab stage, add explicit parity tests asserting required production template vars are present and isolation tests asserting no workflow-state mutations (history/checkpoints) on completion.
Refs: crates/harvester_core/src/update.rs, update::tests::prompt_lab_aggregate_request_includes_previous_briefings_extra_var

## 2026-03-07 - Jobs toolbar now defaults to checkpoint scope and co-locates token bar
Type: Implementation
Context: Operators requested a safer default for job scope and a denser top layout so `Since checkpoint` and token usage are visible in one row without scanning multiple header bands.
Change: Updated `harvester_core` default `JobListScope` to `SinceCheckpoint`, set the UI toggle initial state to enabled, and moved token text/progress controls into the same top toolbar row in `harvester_app` layout rules. Added layout/default regression tests to lock these contracts.
Evidence: `cargo test -p harvester_core job_list_scope_set_to_since_checkpoint_updates_state -- --nocapture`; `cargo test -p harvester_core job_list_scope_set_same_value_is_noop -- --nocapture`; `cargo test -p harvester_app toolbar_contains_scope_and_token_controls_on_same_row -- --nocapture`; `cargo test -p harvester_app new_controls_created_in_initial_commands -- --nocapture`; `cargo build` blocked by locked `target/debug/harvester_app.exe` (os error 5); `cargo clippy --all-targets -- -D warnings` currently fails in `src/CommanDuctUI/src/controls/toggle_switch_handler.rs` on pre-existing `clippy::too_many_arguments`.
Refs: crates/harvester_core/src/tabs.rs, crates/harvester_core/src/update.rs, crates/harvester_app/src/platform/ui/layout.rs

## 2026-03-07 - Batch single-shot mode for one poll/triage/persist cycle
Type: Implementation
Context: Scheduled/manual batch runs needed a one-off mode that executes exactly one full cycle (poll, triage orchestration, persistence) and exits without entering the continuous loop.
Change: Added `--single-shot` in `harvester_batch` CLI (conflicting with `--dry-run`), made the batch loop terminate after the first settled cycle when enabled, and added a dedicated launcher TUI action (`Run single-shot (one cycle)`) that forwards `--single-shot` while omitting continuous-mode-only `--poll-interval`.
Evidence: `cargo test -p harvester_batch`; `Invoke-Pester -Path scripts/tests/HarvesterLauncher.Tests.ps1`; `cargo build`; `cargo clippy --all-targets -- -D warnings` still fails on pre-existing `clippy::too_many_arguments` in `src/CommanDuctUI/src/controls/toggle_switch_handler.rs`.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/main.rs, scripts/Start-HarvesterBatch.ps1, scripts/harvester_launcher/Reducer.psm1

## 2026-03-07 - All batch runs now start with a fresh engine.log file
Type: Decision
Context: Operators want each `harvester_batch` invocation to be inspectable in isolation instead of appending onto previous runs and obscuring current-run behavior.
Change: Updated `harvester_batch` startup to truncate `engine.log` before logger initialization for every batch invocation, not only `--single-shot`.
Evidence: `cargo build`.
Refs: crates/harvester_batch/src/main.rs

## 2026-03-07 - Partial batch outcomes no longer return nonzero exit status
Type: Decision
Context: Batch runs can complete useful work while still having some per-job failures; treating that as process failure caused `cargo run` to report an error even when the run completed normally.
Change: Updated `harvester_batch` exit-code policy so `PARTIAL` outcomes return `0`, while nonzero exit remains reserved for total/fatal failure.
Evidence: `cargo test -p harvester_batch`; `cargo build`.
Refs: crates/harvester_batch/src/runner.rs

## 2026-03-08 - Launcher import mode now prompts for input folder
Type: Implementation
Context: The batch launcher exposed import-mode flags in the right pane, but launching `Import saved webpages` still relied on a prefilled `Import dir` value instead of asking for the folder at the moment the import run started.
Change: Updated the PowerShell launcher reducer/effects flow so import activation requests an interactive folder prompt, validates the selected directory, and only then exits the TUI and launches `harvester_batch` in import mode. Added Pester coverage for the prompt effect and the new reducer transition.
Evidence: `Invoke-Pester -Path scripts/tests/HarvesterLauncher.Tests.ps1`; `cargo clippy --workspace --all-targets -- -D warnings`.
Refs: scripts/Start-HarvesterBatch.ps1, scripts/harvester_launcher/Reducer.psm1, scripts/harvester_launcher/Effects.psm1, scripts/tests/HarvesterLauncher.Tests.ps1

## 2026-03-08 - Imported articles now persist into app-visible completed jobs
Type: Bug Fix
Context: Import mode wrote archive markdown files successfully, but `harvester_app` restores its Jobs list from `.harvester_state.ron`. Because import mode never projected imported archive refs into completed-job snapshots, articles imported after a checkpoint were absent from the app and from the `Since checkpoint` view after restart.
Change: Updated `harvester_core` import completion to register imported archive refs as successful completed jobs with `fetched_utc`, and updated `harvester_batch` import-mode shutdown to merge those imported snapshots with the previously persisted completed jobs before writing state.
Evidence: `cargo test -p harvester_core import_completion_projects_imported_entries_into_completed_jobs_snapshot -- --nocapture`; `cargo test -p harvester_batch import_mode_persistence_merge_preserves_existing_jobs_and_appends_imports -- --nocapture`; `cargo clippy --workspace --all-targets -- -D warnings`.
Lessons Learned: Archive persistence and app-visible state persistence are separate contracts; any feature that writes new corpus entries must explicitly update both paths or the UI will silently diverge from disk contents.
Prevention: Add a persistence-focused regression test for every non-poll ingestion path asserting that newly created archive entries appear in `CompletedJobSnapshot` output and survive app restart through `.harvester_state.ron`.
Refs: crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs, crates/harvester_batch/src/runner.rs

## 2026-03-09 - Briefing output now uses top stories on gpt-5-mini
Type: Implementation
Context: The aggregate briefing needed to stay concise at the top while becoming more operationally useful below the summary. The previous `themes` section was too abstract for day-to-day review compared with a ranked list of concrete stories.
Change: Added a new aggregate briefing prompt version that keeps the executive summary but returns up to five ranked `top_stories` with a 150-word cap per story, updated the validation/render/history pipeline to use that schema while remaining compatible with older `themes` outputs/history, and set the default briefing model to `gpt-5-mini` in both app and batch flows.
Evidence: `cargo test -p harvester_engine`; `cargo test -p harvester_core`; `cargo test -p harvester_io`; `cargo test -p harvester_batch`; `cargo check -p harvester_app`; `cargo clippy --all-targets -- -D warnings`; `cargo build` still blocked by locked `target/debug/harvester_app.exe` (os error 5).
Refs: crates/harvester_engine/src/llm/prompts/briefing.rs, crates/harvester_engine/src/llm/validation.rs, crates/harvester_core/src/briefing.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_batch/src/runner.rs

## 2026-03-09 - Briefing failures now surface in the UI and nano is the default dev model
Type: Bug Fix
Context: A requested aggregate briefing could fail at the provider layer and leave the Briefing pane blank, which looked like an empty successful run instead of an error. During prompt and UI iteration, the default briefing model also needed to be cheaper than `gpt-5-mini`.
Change: Updated `harvester_core` briefing state/rendering so aggregate briefing failures surface an explicit failure message in both progress text and preview markdown, added reducer coverage that successful aggregate briefing completions contribute model token usage to the status bar view data, and switched the default briefing model in `harvester_app` and `harvester_batch` to `gpt-5-nano`.
Evidence: `cargo test -p harvester_core`; `cargo test -p harvester_io`; `cargo test -p harvester_batch`; `cargo check -p harvester_app`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: For async LLM features, "no content" is not a safe fallback UI state because transport failures become indistinguishable from valid empty results unless the reducer preserves failure information.
Prevention: Add flow-level tests for both success and failure branches of each LLM-backed feature, including assertions on user-visible status text and usage accounting rather than only internal completion state.
Refs: crates/harvester_core/src/briefing.rs, crates/harvester_core/src/update.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_batch/src/runner.rs

## 2026-03-11 - Resize responsiveness restored without blanking the jobs tree
Type: Bug Fix
Context: Dragging the main window border or pane splitter became nearly unresponsive after the TreeView selection-styling update, especially with real job data loaded. Early redraw-suspension mitigations improved throughput but caused blank-pane artifacts, which showed the true fix required separating geometry work from paint-time data costs rather than freezing the control.
Change: Updated `harvester_app` to keep live TreeView redraw enabled during resize while preserving erase suppression in `commanductui`, kept the lighter geometry-only render path for resize batches, and updated `harvester_core`/`harvester_app` so TreeView marker lookup reads pre-triage state directly from `AppState` instead of rebuilding the full view model during paint. Added unit coverage for the live-drag policy and for the direct marker-state lookup path.
Evidence: `cargo test` in `src/CommanDuctUI`; `cargo test -p harvester_core job_filter_status_reads_pre_triage_state_without_building_view -- --nocapture`; `cargo test -p harvester_app tree_item_marker_updates_with_link_state -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Interactive resize regressions can come from ordinary read-only helpers if they are invoked inside native paint loops; the right fix is usually to narrow the hot-path query, not to hide the cost by suspending redraw.
Prevention: Treat paint and custom-draw callbacks as performance-sensitive APIs, reject `view()` construction or broad collection scans in those paths during review, and validate resize behavior with realistic loaded data instead of empty-state fixtures.
Refs: crates/harvester_core/src/state.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/render.rs, src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/CHANGELOG.md, state::tests::job_filter_status_reads_pre_triage_state_without_building_view

## 2026-03-11 - HTML-to-markdown cleanup hardening
Type: Implementation
Context: Large fetched and imported articles were carrying site chrome (nav, social widgets, newsletter blocks, recirculation cards, hydration payloads, CSS-in-JS) into markdown, wasting tokens and degrading preview, triage, and briefing quality. The prior extractor simply picked the first `<article>` or fell back to `<body>`, with no DOM pruning and no post-conversion cleanup. Fetch, import, and linked-page download paths each used different extractors and converters, causing divergent quality.
Change: Introduced a shared `content_extraction` module in `harvester_engine` with a full extraction pipeline: typed DOM prune policy, scored candidate selection (article/main/content classes with semantic bonus over body), DOM-pruned markdown conversion via an extended `LinkExtractingConverter`, block-oriented markdown cleanup, retention safeguards with pre-cleanup fallback, and per-stage diagnostics. Unified fetch (`engine.rs`), import (`import.rs`), and linked-page download (`effect_helpers.rs`) through one `ExtractionPipeline`. Import now uses `LinkExtractingConverter` instead of `Html2MdConverter`, eliminating converter divergence.
Evidence: 1038 tests pass; `cargo clippy --all-targets -- -D warnings` clean. 7 new integration fixture tests in `crates/harvester_engine/tests/extraction_pipeline_integration.rs` covering clean article preservation, nav/footer chrome exclusion, newsletter DOM-prune removal, CSS payload suppression, long-article non-regression, diagnostics integrity, and determinism.
Refs: harvester_engine::content_extraction, harvester_engine::links, harvester_engine::engine, harvester_engine::import, harvester_io::effect_helpers, extraction_pipeline_integration (test suite)

## 2026-03-11 - Remove --import-action and --trusted-manual-selection flags
Type: Implementation
Context: The `--import-action` flag (values: `import-only`, `summaries`, `briefing`) and `--trusted-manual-selection` were never used beyond `import-only`. Dead options added cognitive overhead to the CLI and the launcher TUI right-pane.
Change: Removed both CLI flags and all downstream infrastructure: `ImportActionArg` enum, `ImportAction` core enum, `action`/`trusted_manual_selection` fields from `ImportSessionState` and `Msg::ImportSavedWebpagesRequested`, the trusted-gate and action-dispatch block in the completed-import handler, `RunImportedCorpusSummaries`/`RunImportedCorpusBriefing` effect variants and their runner handlers, and the `TrustedManualSel`/`ImportAction` rows from the PowerShell launcher TUI. Affected crates: harvester_batch, harvester_core, harvester_io, harvester_launcher (PowerShell).
Evidence: 1012 tests pass; `cargo clippy --all-targets -- -D warnings` clean.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_core/src/import_session.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/effect.rs, crates/harvester_io/src/effect_runner.rs, scripts/harvester_launcher/Data.psm1, scripts/harvester_launcher/Reducer.psm1

## 2026-03-13 - LLM auto-retry and cached-token observability
Type: Implementation
Context: AggregateBriefing call timed out at 60s, wasting all prior summary work. No retry logic existed. OpenAI prompt caching discount was not being tracked or applied to internal cost estimates. gpt-5-nano had no pricing entry so cost tracking was a silent no-op for the main briefing path.
Change: harvester_engine LLM subsystem — retry loop (MAX_ATTEMPTS=2, 1-based logging) in shared worker; HTTP timeout raised to 120s; gpt-5-nano added to default pricing registry; ModelPricing::new now accepts dollars per million tokens; TokenUsage extended with cached_input_tokens (clamped at builder); OpenAI response parsing extracts prompt_tokens_details.cached_tokens; exact 50% cached-token discount in pricing (ceil / 2_000_000); both [llm-run] log lines emit cached_input_tokens={}; LlmRunMetadata carries the field for replay/observability.
Evidence: 1055 tests pass; cargo clippy --all-targets -- -D warnings clean. 17 new tests across llm_types, llm_pricing, llm_openai, llm_handle (including retry_under_concurrency_pressure), llm_replay.
Refs: harvester_engine::llm::types, harvester_engine::llm::pricing, harvester_engine::llm::providers::openai, harvester_engine::llm::run_metadata, harvester_engine::llm::handle, commit 5fd83c7

## 2026-03-22 - Manual triage now respects the briefing checkpoint window
Type: Bug Fix
Context: After polling a small batch of new URLs, clicking `Triage` still prepared and triaged the full historical corpus because the pre-triage refresh path rebuilt from all completed-job URLs without carrying the active briefing checkpoint filter. This made manual triage inconsistent with Archive, Briefing, and the `Since checkpoint` UI scope.
Change: Threaded `briefing_since_utc` through `Effect::LoadArticlesForTriage` and into `harvester_io`'s pre-triage article loader so manual triage/pre-triage refresh now loads only articles on or after the active checkpoint. Added reducer and IO regression tests to lock the checkpoint-filtered dispatch and filtered load behavior.
Evidence: `cargo test -p harvester_core pre_triage_refresh_dispatch_includes_briefing_checkpoint_since_utc -- --nocapture`; `cargo test -p harvester_io load_articles_for_triage_respects_since_utc_filter -- --nocapture`.
Lessons Learned: Reusing a shared corpus-refresh pipeline is not enough if one workflow silently drops a governing filter parameter; temporal scope must be carried explicitly through every effect boundary that reconstructs article sets.
Prevention: For every feature that depends on the briefing checkpoint, add parity tests across Archive, Briefing, pre-triage refresh, and manual Triage so all paths prove they apply the same `since_utc` semantics.
Refs: crates/harvester_core/src/effect.rs, crates/harvester_core/src/update.rs, crates/harvester_io/src/effect_runner.rs, update::tests::pre_triage_refresh_dispatch_includes_briefing_checkpoint_since_utc, effect_runner::tests::load_articles_for_triage_respects_since_utc_filter

## 2026-03-22 - Archive export now confirms naming before writing
Type: Implementation
Context: Archive exports needed an explicit confirmation step so users could choose the output basename, see whether it already exists, and decide whether the briefing checkpoint should advance only after a successful export. The old flow exported immediately with a date-derived filename, which made overwrite intent and completion timing too implicit.
Change: Updated `harvester_engine`, `harvester_core`, `harvester_io`, `harvester_app`, and `CommanDuctUI` so archive export now flows through a request-id gated modal dialog, live basename validation, overwrite detection, and explicit submit/completion/failure messages. Added the generic form dialog primitive to `CommanDuctUI`, threaded archive basenames through engine export, and bumped the toolkit version/changelog.
Evidence: `cargo build`; `cargo test -p harvester_core archive_ -- --nocapture`; `cargo test -p harvester_io archive_requested_writes_archive_markdown_for_selected_urls -- --nocapture`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_core/src/update.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/effect.rs, crates/harvester_engine/src/export.rs, crates/harvester_io/src/effect_runner.rs, crates/harvester_app/src/platform/app.rs, src/CommanDuctUI/src/types.rs, src/CommanDuctUI/src/controls/dialog_handler.rs

## 2026-03-22 - Archive dialog now follows ready pre-triage selection
Type: Bug Fix
Context: After a checkpoint-scoped pre-triage refresh, the jobs pane and token bar correctly reflected the current ready corpus, but archive export still counted URLs from the older `TriageSession`. That made the archive dialog claim there were no matching URLs even when pre-triage had already prepared includable articles.
Change: Updated `harvester_core` archive dialog open/submit handling to prefer `PreTriageSession::resolved_included_urls()` whenever pre-triage is ready, falling back to triage-policy results only when no ready pre-triage corpus exists. Added reducer regression tests covering both dialog article counts and submitted archive URL selection.
Evidence: `cargo test -p harvester_core archive_clicked_uses_ready_pre_triage_urls_for_article_count -- --nocapture`; `cargo test -p harvester_core archive_dialog_submitted_uses_ready_pre_triage_urls -- --nocapture`.
Lessons Learned: When two workflows render from adjacent but different state slices, any action that claims to operate on the visible corpus must be bound to the same authoritative slice as the UI, or it will drift into stale-session behavior.
Prevention: Add explicit parity tests for every corpus-derived action path so dialog counts, button enablement, and emitted effects all prove they use the same state source as the visible jobs/pre-triage UI.
Refs: crates/harvester_core/src/update.rs, update::tests::archive_clicked_uses_ready_pre_triage_urls_for_article_count, update::tests::archive_dialog_submitted_uses_ready_pre_triage_urls

## 2026-03-22 - Unify current working corpus selection
Type: Implementation
Context: Multiple workflows needed the answer to "what article set is current right now?", but that answer was derivable from adjacent state slices (PreTriageSession, TriageSession, checkpoint-scoped job views). The prior archive bug (dialog showed ready pre-triage corpus while action used stale triage data) exposed the weakness: two plausible answers could coexist silently, with divergence only discovered at runtime.
Change: harvester_core — introduced CurrentWorkingCorpus selector with explicit source enum (PreTriageReady > PreTriageReviewing > TriageComplete > Unavailable), stable FNV-1a fingerprint, and AppState::current_working_corpus() entry point. Archive actions migrated to use the selector with pinned dialog-open snapshot to eliminate the open/submit TOCTOU race. All other corpus-derived call sites audited and either migrated or documented as intentional exceptions. Parity tests added to prove UI-facing counts and emitted effect payloads agree. Observability logs added at selector and action dispatch boundaries.
Evidence: 389 harvester_core tests pass; all 11 plan test cases covered across working_corpus.rs and update.rs; `cargo clippy --all-targets -- -D warnings` clean.
Refs: harvester_core::working_corpus, harvester_core::state, harvester_core::update, working_corpus::tests::pre_triage_ready_wins_over_stale_triage, update::tests::parity_a_pre_triage_ready_corpus_count_dialog_count_urls_match, update::tests::refresh_between_open_and_submit_uses_pinned_snapshot, commit 561428b..046d61b

## 2026-03-22 - Archive exports triage-only; warns when pre-triage articles are excluded
Type: Bug Fix + Implementation
Context: After introducing the CurrentWorkingCorpus selector, ArchiveClicked used current_working_corpus() which returns PreTriageReady articles when available. This was wrong: pre-triage articles have not been through triage and should not be exported. Scenario: 5 triaged articles from a previous session + poll sources → Archive dialog showed the pre-triage articles, not the 5 triaged ones.
Change: harvester_core — added CurrentWorkingCorpus::select_for_archive (triage-only, ignores pre-triage entirely) and AppState::archive_corpus(). ArchiveClicked now uses archive_corpus(); pending_pre_triage_count computed from pre_triage().resolved_included_urls().len() unconditionally. harvester_app — warning row shown in archive dialog when pending_pre_triage_count > 0: "N articles await triage and are not included in this export."
Evidence: 1089 tests pass; cargo clippy --all-targets -- -D warnings clean.
Lessons Learned: current_working_corpus() is the right selector for the triage workflow (what to work on next), but archive has different semantics (what has been curated). Sharing one selector for both obscured the difference and silently exported un-triaged articles.
Prevention: When adding a new corpus-derived action, explicitly ask whether it should use the live working corpus or a domain-specific subset. Archive = triage-only is now enforced by a separate selector rather than relying on source-enum checks at call sites.
Refs: harvester_core::working_corpus::select_for_archive, harvester_core::state::archive_corpus, update::tests::archive_clicked_with_triage_complete_and_pre_triage_ready_sets_pending_count, update::tests::archive_clicked_with_only_pre_triage_ready_has_zero_article_count, commits 87818c9..8e21f7e

## 2026-03-22 - Centralize production OpenAI model IDs and move defaults to GPT-5.4
Type: Implementation
Context: Production model names had started to drift across app, batch, IO, and test helper code, which made pricing changes and default-model upgrades riskier than they should be. The undotted GPT-5 aliases also no longer matched the intended published GPT-5.4 family names.
Change: harvester_engine, harvester_app, harvester_batch, harvester_io, harvester_core — added shared OpenAI model-name constants in `harvester_engine::llm`, switched production/default model selection to those constants, and moved the GPT-5 defaults from undotted aliases to `gpt-5.4-*`. Intentional raw fixture strings in compatibility/provider tests were left literal where the test is about parsing external model identifiers.
Evidence: `cargo build`; `cargo test -p harvester_engine --test llm_pricing`; `cargo test -p harvester_core --test llm_usage`; `cargo test -p harvester_io build_local_model_catalog_uses_effective_models_with_dedup_and_sort -- --nocapture`; `cargo test -p harvester_app status_bar_includes_llm_usage_segment -- --nocapture`; `cargo clippy --all-targets -- -D warnings`.
Refs: harvester_engine::llm::mod, harvester_engine::llm::pricing, harvester_app::platform::app, harvester_batch::runner, harvester_io::effect_runner

## 2026-03-23 - Consume pre-triage when manual triage starts
Type: Bug Fix
Context: Manual triage could start from `PreTriageReady` while leaving the pre-triage session
in the same action-ready state afterward. That stale state forced archive-warning logic to
subtract URLs already present in triage and left the working-corpus selector vulnerable to
reporting an already-consumed pre-triage corpus as current.
Change: harvester_core — manual triage start now atomically consumes pre-triage articles and
resets the session to Idle via `consume_ready_pre_triage_articles_for_triage()`. Archive
pending-count logic simplified to rely on this invariant instead of set subtraction.
Evidence: Tests: triage_clicked_consumes_ready_pre_triage_into_triage_session,
triage_clicked_sets_current_working_corpus_to_unavailable_until_triage_completes,
archive_clicked_after_triage_start_has_zero_pending_pre_triage_count,
pre_triage_refresh_after_triage_start_repopulates_pre_triage_without_mutating_active_triage,
consume_ready_pre_triage_articles_for_triage_rejects_non_ready_phase,
consume_ready_pre_triage_articles_for_triage_returns_articles_and_resets_to_idle.
cargo build, cargo clippy --all-targets -- -D warnings passed.
Lessons Learned: Lifecycle handoff bugs are best fixed at the producer/consumer boundary;
downstream subtraction logic hides the symptom but leaves the state model inconsistent.
Prevention: Introduce domain-level consume/reset helpers for workflow handoffs and require
parity tests for every selector that reads corpus state after such transitions.
Refs: harvester_core::state, harvester_core::update, harvester_core::working_corpus

## 2026-03-24 - Briefing top-story body paragraphs need explicit list-item paragraph handling
Type: Bug Fix
Context: The briefing viewer rendered each top-story headline in bold but collapsed the following body paragraph onto the same visual line, reducing scanability in the highest-value section of the briefing.
Change: harvester_app — updated RichEdit markdown-to-RTF conversion so loose paragraphs inside ordered and unordered list items preserve list-item indentation while forcing later paragraphs onto their own line. Added a renderer regression test for the `1. **Headline**` plus body layout.
Evidence: `cargo test -p harvester_app loose_ordered_list_item_body_starts_on_new_paragraph -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Lessons Learned: Markdown list rendering cannot rely on list markers alone; once generated content uses loose list items, the renderer also needs item-local paragraph state to keep structure readable.
Prevention: Keep regression tests for every markdown shape emitted by app-generated views, especially ordered-list items with multiple paragraphs and mixed emphasis.
Refs: harvester_app::platform::ui::markdown_to_rtf, loose_ordered_list_item_body_starts_on_new_paragraph

## 2026-03-24 - Persist window size across launches
Type: Implementation
Context: The main window opened at hardcoded 960x720 every launch, requiring manual resize each session.
Change: Persist outer window dimensions in `.harvester_state.ron` via two new `Option<i32>` fields. Save triggers on `WM_EXITSIZEMOVE` (once per drag, not continuous `WM_SIZE`). Restore at startup with a minimum-size guard (both dimensions must be >= 960x720). Fixed `persist_runtime_state` to carry forward window size fields so job/override saves don't clobber persisted dimensions. CommanDuctUI 0.9.0 adds `AppEvent::WindowResizeCompleted` with outer dimensions from `GetWindowRect`.
Refs: harvester_io::persistence::{load_window_size, persist_window_size}, CommanDuctUI 0.9.0 CHANGELOG, docs/superpowers/specs/2026-03-24-persist-window-size-design.md

## 2026-03-25 - Remove duplicate archive overwrite warning
Type: Bug Fix
Context: The archive export dialog showed the overwrite warning twice when the default output file already existed, once as a top-level note and again as the filename field's live warning.
Change: harvester_app — removed the redundant top-level archive dialog warning and renamed the File menu action to `Archive...` so the UI better signals that opening the dialog does not immediately export.
Evidence: `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Refs: harvester_app::platform::app, harvester_app::platform::ui::layout

## 2026-03-25 - TreeView selection accent restored
Type: Bug Fix
Context: The jobs tree still defined `TreeViewSelectionAccent`, but the blue left-edge accent was no longer visible for selected rows.
Change: Fixed CommanDuctUI TreeView post-paint selection accent drawing to resolve the selected row from the caret item after pre-paint suppresses the native selected state; added regression coverage for the accent draw decision and updated the CommanDuctUI changelog/version.
Lessons Learned: When custom draw mutates native state flags to suppress default rendering, later paint stages cannot safely reuse those flags as the source of truth.
Prevention: Keep draw-stage decisions in small pure helpers and add tests around the selection/accent gating logic whenever TreeView custom draw changes.
Refs: src/CommanDuctUI/src/controls/treeview_handler.rs, src/CommanDuctUI/CHANGELOG.md, docs/EngineeringDiary.md

## 2026-03-25 - TreeView keyboard selection updates preview
Type: Bug Fix
Context: Arrow-key navigation moved the TreeView selection, but only mouse clicks emitted the selection event that updates the preview pane.
Change: Routed user-driven TreeView selection changes through `TVN_SELCHANGEDW` and removed duplicate label-click selection dispatch from `NM_CLICK`, so mouse and keyboard navigation now share the same selection event path.
Lessons Learned: If equivalent user interactions travel through different Win32 notifications, UI behavior will drift unless the app chooses one authoritative event path.
Prevention: Prefer native selection-changed notifications over hit-test click inference for controls that support keyboard navigation, and keep mouse-only handlers focused on non-selection interactions such as checkbox toggles.
Refs: src/CommanDuctUI/src/controls/treeview_handler.rs, src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/CHANGELOG.md

## 2026-03-25 - Briefing tab header no longer leaks selected article metadata
Type: Bug Fix
Context: The preview header kept showing the last selected tree item while the Briefing tab displayed aggregate briefing content, which conflicted with the actual pane content.
Change: Added a mode-scoped preview header text override so the Briefing tab now renders an aggregate header (`Executive Briefing | N articles | scope | status`) while article-specific headers remain on Triage and Summary.
Lessons Learned: Shared chrome above a multi-mode pane must be driven by the visible mode, not by preserved selection context from another mode.
Prevention: When a pane can override selected-item content, expose explicit header text in the view model instead of implicitly deriving all headers from selection.
Refs: crates/harvester_core/src/state.rs, crates/harvester_core/src/view_model.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-03-25 - Trends tab high-value pass
Type: Implementation
Context: Trends chart lacked axis labels, showed 10 undifferentiated lines, and ranked by stale total counts. Implemented Plan.TrendsHighValuePass.md.
Change: (A) CommanDuctUI 0.10.0 — ChartLineData gains end_label/emphasis; ChartDataPacket gains show_x/y_axis_labels + show_end_labels; chart_handler renders axis tick labels with measured left margin and stride-skipped x labels. (B) CommanDuctUI 0.10.1 — place_end_labels helper with deterministic y-spread and x/y clamping; Secondary lines muted via mute_color + 1px pen; single-point series drawn as dots; legend replaced by endpoint labels when show_end_labels=true. (C) harvester_core — recency score = latest*100 + prev1*40 + prev2*20 + total (u64); compute_category_trend sorted by score desc, display_label asc tie-break. (D) harvester_app layout — static "Top 5 products by recent activity, last 13 weeks" label above chart.
Refs: src/CommanDuctUI/src/controls/chart_handler.rs, src/CommanDuctUI/src/types.rs, crates/harvester_core/src/trends.rs, crates/harvester_app/src/platform/ui/render.rs, docs/plans/Plan.TrendsHighValuePass.md

## 2026-03-27 - Checkpoint persistence now has explicit success/failure acknowledgments
Type: Bug Fix
Context: Archive export and other checkpoint updates changed the reducer-owned in-memory checkpoint immediately, while the disk write still happened asynchronously without an acknowledgment. That allowed split-brain state: the UI could show a new checkpoint even if persistence failed, leaving restart behavior inconsistent with the live app.
Change: Added request-scoped checkpoint save acknowledgments from `harvester_io` back into the reducer, tracked a single pending checkpoint save in `harvester_core`, cleared the pending state only on matching success, and reverted the in-memory checkpoint plus surfaced a status-bar error on matching failure. Added reducer and IO regression tests for success, failure, and stale-ack handling.
Lessons Learned: For persisted workflow state, optimistic reducer updates need a correlated completion protocol; otherwise success and failure can no longer be reasoned about from state alone.
Prevention: Treat async persistence that affects user-visible workflow scope as a request/ack state machine with correlation ids, stale-ack tests, and explicit rollback behavior on failure.
Evidence: `cargo test -p harvester_core briefing_checkpoint_save -- --nocapture`; `cargo test -p harvester_io save_briefing_checkpoint_dispatches -- --nocapture`; `cargo build`; `cargo clippy --all-targets -- -D warnings`.
Refs: crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/effect.rs, crates/harvester_io/src/effect_runner.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-03-30 - Brave Search News API integration (feature/brave-slice-a)
Type: Implementation
Context: Pipeline was passive (RSS/file/curated). Added Brave News API as an active source type so it can hunt by query, not only consume feeds.
Change: New `SourceType::BraveNews(BraveNewsSourceConfig)` slots into the existing poll loop. Pure parse in `harvester_engine::brave_poll`; HTTP fetch and API-key resolution in `harvester_io::effect_helpers`. Two dedup layers: `BraveSeenSet` (cross-cycle, URL-keyed, bounded FIFO eviction) in `harvester_engine` for Brave-specific dedup; `AppState.ingest_urls` (in-session) for reducer-level dedup. `BravePollContext` struct groups the 4+ mutable args to `handle_brave_source_poll` to stay within clippy's argument-count limit. Brave metadata (title, description, age) persisted in a sidecar store (`.brave_metadata.ron`) for future triage/preview. Per-source poll stats (`parsed → dedup-filtered → emitted`) added to dry-run and `--single-shot` stdout, grouped by source type. `SourcePollStat` recorded by reducer after `ingest_urls` so `emitted` reflects actual enqueued count. `normalize_url_for_dedupe` moved to `harvester_engine::brave_seen_set` (canonical home); `harvester_core` re-exports it to avoid circular dependency. `reqwest::blocking` does not support `.query()` without additional feature flags — use `Url::query_pairs_mut()` to build query strings manually. Lock behavior improved: stale-lock error now printed to stderr (was log-only); Ctrl-C removes the lock file and exits immediately via signal handler.
Refs: crates/harvester_engine/src/brave_poll.rs, crates/harvester_engine/src/brave_seen_set.rs, crates/harvester_io/src/effect_helpers.rs, crates/harvester_io/src/seen_set_store.rs, crates/harvester_core/src/source_state.rs, crates/harvester_batch/src/lock.rs, crates/harvester_core/tests/brave_integration.rs, docs/plans/Plan.BraveSearchIntegration.md

## 2026-03-31 - Poll stats viewer now emits markdown-shaped sections
Type: Bug Fix
Context: The Poll Stats tab rendered one dense paragraph because the RichEdit markdown path treats single newlines as soft wraps, so the formatter's plain newline-separated output lost its intended line breaks.
Change: Updated the shared poll-stats formatter to emit markdown headings, blank lines, bold summary lines, and bullet rows per source; added formatter regression tests for the sectioned output.
Lessons Learned: When a view is rendered through markdown, formatter output must encode structure with markdown paragraphs/lists instead of relying on raw newline placement.
Prevention: Add formatter-level regression tests for every app-owned markdown shape and treat single-line newline joins as suspicious in markdown-backed panes.
Refs: crates/harvester_core/src/poll_stats_fmt.rs, poll_stats_fmt::tests::formats_groups_as_markdown_sections_and_bullets

## 2026-03-31 - Headings after lists now force a new paragraph in RichEdit markdown
Type: Bug Fix
Context: In the Poll Stats tab, the next section heading could attach to the final bullet line because the markdown-to-RTF converter ended lists without emitting a paragraph break.
Change: Updated list-end handling in the RichEdit markdown renderer to emit `\\par` after a list and added a regression test for a heading immediately following bullet items; refreshed the renderer snapshot accordingly.
Lessons Learned: Block-level markdown boundaries need explicit paragraph termination in the RTF layer or unrelated sections can visually merge despite correct markdown input.
Prevention: Keep renderer regression tests for adjacent block shapes such as list-to-heading and list-to-paragraph transitions, not only isolated element snapshots.
Refs: crates/harvester_app/src/platform/ui/markdown_to_rtf.rs, platform::ui::markdown_to_rtf::tests::heading_after_list_starts_on_new_paragraph

## 2026-03-31 - Rewrite engine tests toward typed contracts instead of serialization details
Type: Bug Fix
Context: Chunk 4 unit-test review found several `harvester_engine` tests asserting exact hash literals, prompt collection markers, browser-header strings, and raw manifest JSON substrings. Those tests failed under harmless refactors because they were pinned to representations rather than behavior.
Change: Reworked the affected tests to assert cleaned-content removal and hash determinism, collection selection via unique article bodies and prefix retention, browser-header semantics instead of exact q-values, and manifest fields via parsed JSON.
Lessons Learned: Tests that observe behavior through serialized intermediates drift toward implementation locks unless the representation is itself a public compatibility boundary.
Prevention: Prefer typed assertions and semantic fixtures; when representation format must be locked, isolate that in a narrow formatting test with an explicit compatibility rationale.
Refs: crates/harvester_engine/tests/content_prep_integration.rs, crates/harvester_engine/tests/briefing_loader_integration.rs, crates/harvester_engine/tests/fetch.rs, crates/harvester_engine/tests/output.rs, docs/plans/Findings.UnitTestReviewChunk4.md

## 2026-03-31 - Relax helper-heavy engine tests to stable behavioral contracts
Type: Bug Fix
Context: Chunk 5 unit-test review found several `harvester_engine` tests asserting detector label strings, prompt wrapper text, selector score/tie-break internals, and upstream parser wording. Those checks created churn under safe heuristic refactors without protecting user-visible behavior.
Change: Reworked the affected tests to assert boilerplate removal plus recorded detection, prepared-collection article count/content ordering, candidate-selection outcomes and fallback behavior, and RSS parse failure category with non-empty context rather than dependency-specific wording.
Lessons Learned: The root cause was asserting whichever internal diagnostic was easiest to read from helper tests instead of first choosing the narrowest stable contract. Heuristic modules are especially prone to this because labels, scores, and selector order feel observable while still being tuning details.
Prevention: Use correctness by construction for tests by separating stable outcomes from diagnostics: expose typed outcomes/variants for durable contracts, keep diagnostic strings and numeric scores as optional observability, and require each heuristic test to answer "would this still pass after safe tuning with identical extraction output?" before locking an assertion.
Refs: crates/harvester_engine/src/content_prep/boilerplate.rs, crates/harvester_engine/src/content_prep/budget.rs, crates/harvester_engine/src/content_extraction/candidate_select.rs, crates/harvester_engine/src/rss_parse.rs, docs/plans/Findings.UnitTestReviewChunk5.md

## 2026-03-31 - Candidate selection now separates contract from diagnostics
Type: Implementation
Context: Follow-up to the Chunk 5 test review. `candidate_select` returned one struct mixing durable selection facts with tuning diagnostics, which made both production code and tests treat heuristic score details like part of the contract.
Change: Introduced `CandidateSelection` and `CandidateSelectionDiagnostics` in `candidate_select`, with `SelectedCandidate` bundling the DOM element plus the split data. The stable contract now answers "what kind of container was selected?" and "was body fallback used?" while the numeric score remains diagnostic-only. `ExtractionPipeline` was updated to consume the split result and still populate extraction diagnostics/logging.
Refs: crates/harvester_engine/src/content_extraction/candidate_select.rs, crates/harvester_engine/src/content_extraction/pipeline.rs

## 2026-03-31 - Rework LLM tests around stable contracts instead of shipped revisions and catalog snapshots
Type: Bug Fix
Context: Chunk 6 unit-test review found LLM tests asserting exact prompt revision counts, prompt wording, current OpenAI model ids, and default price-table literals. Those checks created churn under safe prompt/catalog updates and also exposed a validation gap: aggregate briefing template validation did not include the runtime vars for `previous_briefings` and `briefing_time_window`.
Change: Reworked the affected `harvester_engine` tests to assert registry consistency, active-latest prompt behavior, older-version accessibility, schema/variable validation, and provider category filtering with synthetic ids. Extended `validate_template()` synthetic aggregate-briefing vars so built-in briefing prompts validate through the same contract used by Prompt Lab.
Lessons Learned: The root cause was letting mutable policy data and copy revisions masquerade as unit contracts. When tests observe whichever literal is easiest to assert, prompt/version churn and provider catalog churn become false regressions.
Prevention: Use correctness by construction for prompt/catalog tests by separating stable contracts from mutable data: validate built-in prompts through one shared template-validation boundary with all supported runtime vars, express default-registry tests in terms of repo-owned defaults and exported aliases, and use synthetic fixtures for provider category rules instead of live catalog names.
Refs: crates/harvester_engine/tests/llm_pricing.rs, crates/harvester_engine/tests/llm_prompt.rs, crates/harvester_engine/tests/llm_openai.rs, crates/harvester_engine/src/llm/prompts/briefing.rs, crates/harvester_engine/src/llm/prompts/mod.rs, crates/harvester_engine/src/llm/template_validation.rs, docs/plans/Findings.UnitTestReviewChunk6.md

## 2026-03-31 - Blocked-page detection now uses typed blocker kinds
Type: Implementation
Context: `blocker_page` exposed free-form reason strings as its primary result, which made wording look like the contract even though the durable fact is the blocker class.
Change: Replaced `Option<String>` with `Option<BlockedPageKind>` in `blocker_page`, implemented `Display` for log/user text, updated engine handling to format the enum into `FailureKind::BlockedContent`, and added regression coverage for generic consent and captcha-content cases.
Refs: crates/harvester_engine/src/blocker_page.rs, crates/harvester_engine/src/engine.rs

## 2026-03-31 - Rewrite chunk 7 tests around boundary semantics instead of formatting details
Type: Bug Fix
Context: Chunk 7 unit-test review found IO, UI, and batch tests asserting serializer details, exact copy, and log-string wording that could change under safe refactors without any behavioral regression.
Change: Reworked the affected tests to assert prompt save round-trips, archive export completion plus selected-document inclusion/exclusion, markdown viewer structure via minimal RTF markers, UI state changes via rendered control semantics, and batch log helpers via compaction/truncation behavior rather than exact phrasing.
Lessons Learned: The root cause was treating the easiest observable string as the contract instead of first choosing the narrowest stable boundary; once tests lock raw representations, harmless formatting drift looks like a correctness failure.
Prevention: Use correctness by construction in tests by preferring typed round-trip loads, request/ack messages, and semantic render helpers over raw file substrings or full snapshots; if a format string is truly a contract, isolate it in one compatibility-focused test and document why it is stable.
Refs: crates/harvester_io/src/effect_runner.rs, crates/harvester_app/src/platform/ui/markdown_to_rtf.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_batch/src/runner.rs, docs/plans/Findings.UnitTestReviewChunk7.md

## 2026-03-31 - Rework CommanDuctUI tests around generic infrastructure contracts
Type: Bug Fix
Context: Chunk 8 unit-test review found `CommanDuctUI` tests encoding Harvester-flavored menu fixtures, exact diagnostic wording, and default palette literals even though the framework contracts are generic action routing, layout invariant rejection, control identification, and dark-theme-safe defaults.
Change: Replaced app-shaped menu ids/labels with neutral semantic fixtures, relaxed layout and HWND-description assertions to invariant-level metadata, and rewrote the default tab-bar palette test to verify dark-background, readable-text, and blue-accent semantics instead of pinned channel constants.
Lessons Learned: The root cause was test data and assertions being chosen for convenience from the hosting app and current debug strings, rather than being derived from the framework invariants first. Infrastructure tests drift toward accidental product coupling unless fixtures and checks are intentionally generic.
Prevention: Use correctness by construction for infrastructure tests by giving generic modules generic fixture builders, asserting typed invariants or invariant-bearing fields before display text, and isolating any true formatting-compatibility requirement in a narrowly named test with an explicit rationale.
Refs: src/CommanDuctUI/src/controls/menu_handler.rs, src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/src/app.rs, src/CommanDuctUI/src/controls/tab_bar_handler.rs, docs/plans/Findings.UnitTestReviewChunk8.md

## 2026-03-31 - Rework chunk 9 PowerShell/TUI tests toward semantic boundaries
Type: Bug Fix
Context: Chunk 9 unit-test review found launcher and browser TUI tests pinning current status words, checkpoint action ids, selection glyphs, helper serialization strings, and empty-state copy even though the durable contracts are reducer/effect behavior, visible selection, layout shape, and user-supplied render data.
Change: Relaxed the affected Pester tests to assert runtime state transitions, effect emission, forwarded custom dates, visible selection markers, command-preview/checkpoint values derived from state, and non-empty empty-state rendering instead of current copy or helper string formats.
Lessons Learned: The root cause was using whichever string or glyph was easiest to observe from a TUI test, which turned transient presentation and internal dispatch ids into accidental contracts.
Prevention: Use correctness by construction for these suites by deriving expectations from reducer-owned state and source-of-truth data tables, adding semantic helper assertions for visible selection/empty states, and only locking exact text or ids when they are intentional public protocols.
Refs: scripts/tests/HarvesterLauncher.Tests.ps1, ministry-of-future-plans/tests/Render.Tests.ps1, docs/plans/Findings.UnitTestReviewChunk9.md

## 2026-04-02 - AI unavailable UX for triage and briefing
Type: Bug Fix
Context: Starting the app without OPENAI_API_KEY left the UI in a misleading dead-end where triage could not run but Triage Results still looked like a normal empty state.
Change: Added explicit reducer-owned AI availability state, fed startup missing-key and metadata-derived no-model signals into it, disabled triage/briefing actions from the view model, surfaced a warning in the status bar, and changed triage/briefing empty-state behavior to show configuration-aware messaging.
Lessons Learned: Configuration blockers need first-class reducer state rather than being inferred from logs or scattered metadata checks in render.
Prevention: Keep operator-visible availability reasons in core state and require render tests for blocked-action copy and warning severity when adding new feature gates.
Refs: crates/harvester_core/src/state.rs, crates/harvester_core/src/update.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-02 - Deferred triage-results resorting to stop tree flicker
Type: Bug Fix
Context: While triage was running, the Triage Results left-pane view kept reordering rows by priority as each result arrived. That changed TreeView sibling order on nearly every update, so the current render path fell back to full `PopulateTreeView`, visibly clearing and rebuilding the pane mid-run.
Change: Updated `harvester_app` tree rendering so Triage Results keeps stable job order while triage is in flight and only applies priority sorting after triage settles. Added render regression tests covering stable in-flight order and in-place text updates without full repopulation.
Lessons Learned: When a UI control lacks cheap item reordering, continuously changing sort order turns innocuous data updates into full-structure repaints and visible flicker.
Prevention: Treat in-flight list ordering as a rendering contract; for TreeView-backed surfaces, prefer stable order during streaming updates and add tests that fail if progress-only updates emit `PopulateTreeView`.
Refs: crates/harvester_app/src/platform/ui/render.rs

## 2026-04-02 - Removed tiny job tree status dots
Type: Bug Fix
Context: Jobs in the treeview showed very small colored markers for review and exclusion states. The markers were visually ambiguous and looked like dead pixels while the row text already carried the same state.
Change: Stopped assigning tree-item markers to job rows and kept markers only for link download state, where compact color cues still add signal.
Lessons Learned: Tiny unlabeled status markers can read as rendering defects rather than useful feedback when the row already includes explicit text.
Prevention: Prefer text for job-level state in tree rows and add focused UI regression tests before introducing compact markers.
Refs: crates/harvester_app/src/platform/app.rs, docs/EngineeringDiary.md

## 2026-04-03 - Warm dark visual redesign foundation
Type: Implementation
Context: The UI redesign shifted Harvester from a cool blue-gray palette to warm neutrals with a terracotta accent while preserving the existing Win32/CommanDuctUI architecture.
Change: Reworked `harvester_app` theme definitions, inline tab/toggle colors, reading-pane RTF typography, chart palette, and pane spacing. Added `StatusMeter`, `SectionTitle`, `PrimaryButton`, and `DestructiveButton` to CommanDuctUI so token usage, section headers, and button hierarchy can be styled semantically instead of overloading existing roles. Updated CommanDuctUI chart/dialog hardcoded colors to match the host theme; those surfaces remain hardcoded because the current infrastructure style model does not yet theme owner-drawn chart paint or modal dialog template rendering. Kept the redesign within Win32 constraints by using tonal contrast, typography, and margins instead of unsupported radius, shadow, hover, or alpha effects.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/markdown_to_rtf.rs, crates/harvester_app/src/platform/ui/render.rs, src/CommanDuctUI/src/styling_primitives.rs, src/CommanDuctUI/src/controls/chart_handler.rs, src/CommanDuctUI/src/controls/dialog_handler.rs

## 2026-04-03 - Screenshot follow-up pass for scan hierarchy and editorial reading
Type: Implementation
Context: The first warm-palette pass still left the jobs list too URL-dominant, the footer actions too visually even, and the reading pane too much like a utility block.
Change: Reworked jobs rows to lead with a short title or compact host/path label and push status/source/size metadata into a quieter trailing segment. Tuned the layout/theme layer to demote secondary buttons, soften section labels, widen viewer spacing, and quiet the splitter/footer chrome. Updated the markdown-to-RTF renderer to use softer body text, fixed editorial indents, stronger heading contrast, and roomier paragraph/list spacing. Added render and RTF regression tests for the new row-compaction and reading-surface contracts.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/markdown_to_rtf.rs

## 2026-04-03 - Triage results rows now scan by priority, title, and source
Type: Implementation
Context: Screenshot review showed the Triage Results tab still reading like a dense tag dump, with long tag lists pushing the title and source out of the scan path.
Change: Reformatted Triage Results rows to `P# · Category · title/slug · host · compact tags`, deriving a readable title from the URL slug when no summary title exists and collapsing long tag sets to two visible tags plus a remainder count. Updated render regression tests to lock the new in-place update and row-shape behavior.
Refs: crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Triage preview now reads like an editorial note
Type: Implementation
Context: After the results list was cleaned up, the right-hand Triage pane still surfaced raw diagnostics first, with inline category/priority/tags text and a header crowded by low-value document metrics.
Change: Reformatted triage preview content into a short markdown document with a title, a single compact tag line, and `Why It Matters`, reused that formatter for Prompt Lab triage previews, and simplified the preview header to emphasize source plus state instead of tokens/bytes/headings. Updated preview, state, and render tests to lock the new reading-surface contract.
Refs: crates/harvester_core/src/preview.rs, crates/harvester_core/src/state.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Token budget meter no longer dominates the header
Type: Implementation
Context: After the list and reading-surface cleanup, the top token budget strip had become the loudest element in the UI, competing with active tabs, selection, and primary actions.
Change: Reduced the toolbar height, capped the token meter width to a short fixed measure, compacted the count label, and kept the bar on muted styling until the budget is actually exhausted. Updated layout and render regression tests to lock the fixed-width meter, compact label copy, and muted-below-limit styling.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Triage hierarchy now leads with the article subject
Type: Implementation
Context: After the token strip was quieted, the remaining scan problem was triage hierarchy: both the results rows and the right-hand Triage pane still led with category/priority metadata instead of the article topic.
Change: Reformatted Triage Results rows to `P# Category: Title — host · tags` so the title is the sentence focus, and updated triage previews to use the article source title when available, with URL-slug fallback before showing category/priority metadata. Added regression coverage for row copy, preview headings, and source-title fallback behavior.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_core/src/preview.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/triage.rs

## 2026-04-03 - Triage priority dots anchored to the text lane
Type: Implementation
Context: The Triage Results marker plan needed a stable geometry pass after the earlier tiny-dot regression, and priority markers had to stay out of the Jobs and Triage Review tabs.
Change: Reworked CommanDuctUI TreeView marker placement to anchor from the label lane rather than a fixed offset, increased the dot size, and warmed the shared palette. Harvester now reads triage priority directly from reducer state for `TriageResults` job rows only, with regression tests covering the marker mapping and tab gating.
Refs: src/CommanDuctUI/src/controls/treeview_handler.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_core/src/state.rs

## 2026-04-03 - TreeView marker lane no longer needs a checkbox underneath
Type: Bug Fix
Context: The new triage priority dots and link-status markers were visually colliding with the TreeView checkbox lane everywhere except interactive pre-triage review.
Change: Added `CheckState::Hidden` to CommanDuctUI so tree rows can reserve the state-image lane without rendering a checkbox, taught the handler to ignore clicks on hidden rows, and switched Harvester job/link rows outside `TriageReview` to that blank-lane mode. Also resized markers from the text height so the dot reads as intentional UI.
Refs: src/CommanDuctUI/src/types.rs, src/CommanDuctUI/src/controls/treeview_handler.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Hidden TreeView rows now keep a real marker lane
Type: Bug Fix
Context: Hiding the checkbox glyph by removing the state image entirely caused triage dots to slide left onto the expand button instead of occupying a clean lane.
Change: `CheckState::Hidden` rows now keep the TreeView state-image slot for layout, and CommanDuctUI erases the checkbox glyph in postpaint so the reserved gap remains available for markers.
Refs: src/CommanDuctUI/src/controls/treeview_handler.rs

## 2026-04-03 - Header hierarchy split into title and metadata rows
Type: Implementation
Context: The left pane collection title and the right selected-item strip were still competing with viewer content and with each other.
Change: Split the left job header into stable title/meta controls, demoted the right strip into source/status metadata, and kept page-level overrides only for briefing and poll-stats views.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/view_model.rs

## 2026-04-03 - Left pane header no longer repeats the tab name
Type: Bug Fix
Context: The new split header still duplicated the active left tab name below the tab bar, which made the hierarchy flatter rather than clearer.
Change: Collapsed the left title row and left only the contextual meta line under the tab bar so the tab itself carries the collection name.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Triage rows now lead with the article title
Type: Implementation
Context: Screenshot review showed the Triage Results list still scanning as metadata-first because `P# category` led each row while the title and host were pushed later in the line.
Change: Reworked the row formatter so Triage Results now leads with the article title or slug, followed by compact triage metadata (`P# category`, host, tags). Kept the change in `render.rs` and updated render tests to lock the new title-first ordering and no-triage placeholder copy.
Refs: crates/harvester_app/src/platform/ui/render.rs

## 2026-04-03 - Secondary footer actions and readers now recede more cleanly
Type: Implementation
Context: After the row-hierarchy pass, the remaining screenshot gap was footer competition and a reading pane that still felt too wide and utility-like.
Change: Added a semantic `SecondaryButton` style in CommanDuctUI so Harvester could demote `Triage Articles`, `Poll Sources`, and `Open in Browser` without muting every generic button. Follow-up screenshot review also changed disabled button painting to mute the fill itself, made `Stop / Finish` neutral by default and destructive only while a session is actually running, and increased the footer row height so the primary action no longer reads like a short chip. Tightened footer grouping, softened footer text and splitter chrome, widened preview-side margins, and increased RichEdit indents and spacing so long-form panes read more like editorial documents.
Refs: src/CommanDuctUI/src/styling_primitives.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/markdown_to_rtf.rs

## 2026-04-04 - Trends header no longer leaks selected-article source text
Type: Bug Fix
Context: The right-pane header split left `Trends` on the selected-article fallback path, so a host like `epochai.substack.com` could appear above the trends tabs even though the chart is collection-level data.
Change: Routed `AppTab::Trends` through a page-level preview header override, hid the selected-article metadata row for that tab, and added state regression coverage locking the trends header behavior.
Refs: crates/harvester_core/src/state.rs

## 2026-04-05 - Left pane now routes through the owner-drawn listbox slice
Type: Implementation
Context: The first migration slice from `Plan.OwnerDrawnListboxDesign.md` replaced the old left-pane tree path for the job-oriented tabs with the new structured owner-drawn listbox flow, while Prompt Lab remained on its separate panel path.
Change: Wired the Harvester left pane to populate and select through the new listbox commands, including per-row badge/title/metadata descriptors and badge-column sizing for Jobs, Triage Review, and Triage Results.
Refs: docs/plans/Plan.OwnerDrawnListboxDesign.md, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/layout.rs

## 2026-04-05 - Indirect-link polling stage button and UI visibility
Type: Implementation
Context: Stage gating requires a visible footer action for the new indirect-link collection feature, and the button must reuse the secondary footer styling when the indirect pool is empty/enabled so the warm theme stays consistent.
Change: Added the layout rule, style application, and footer enablement hook for `Poll Indirect Links`, wired the button into the event handler/render pipeline, and extended the view model status line so the readiness text (collecting/ready/empty) appears alongside session metadata.
Refs: docs/visual_design/VisualDesignSpec.md, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_core/src/update.rs, crates/harvester_core/src/state.rs, crates/harvester_core/src/view_model.rs

## 2026-04-05 - Indirect-link polling now drops navigation/share noise before enqueue
Type: Bug Fix
Context: Field testing showed `Poll Indirect Links` ballooning into large low-signal batches dominated by site chrome, social share URLs, legal pages, and redirect wrappers.
Change: Filtered indirect links upstream in reducer state collection, switched pool-local dedupe to normalized URLs, and added regression tests covering noise rejection and normalized duplicate suppression.
Refs: crates/harvester_core/src/state.rs, engine.log

## 2026-04-05 - Indirect-link polling UI hidden pending redesign
Type: Bug Fix
Context: Fresh-start polling still surfaced large low-signal indirect link pools, so the footer action and status copy encouraged expensive noisy follow-up runs.
Change: Removed the `Poll Indirect Links` footer button from layout/rendering and stopped showing indirect-link counts in the footer, while leaving the underlying code path commented and intact for a future redesign.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-06 - Owner-drawn listbox now claims focus and dialog-navigation keys
Type: Bug Fix
Context: The new left-pane owner-drawn listbox selected rows on mouse click but did not reliably react to arrow/page navigation because the custom child window was not taking focus on click and did not advertise that it wanted dialog-managed navigation keys.
Change: On `WM_LBUTTONDOWN`, the listbox now calls `SetFocus(hwnd)` before hit-testing, and `WM_GETDLGCODE` returns `DLGC_WANTARROWS | DLGC_WANTCHARS` so Up/Down/Page/Home/End and future character shortcuts route to the control.
Refs: src/CommanDuctUI/src/controls/listbox_handler.rs, docs/plans/Plan.OwnerDrawnListboxDesign.md

## 2026-04-06 - Treeview marker geometry test now matches centered 14px marker
Type: Bug Fix
Context: `cargo nextest run` started failing after the treeview marker sizing logic clamped markers to the current 14px maximum, but one unit test still asserted the older 12px geometry.
Change: Updated the `tree_item_marker_rect_anchors_before_text_lane` expectation to the centered 14px rect produced by the live layout math.
Refs: src/CommanDuctUI/src/controls/treeview_handler.rs

## 2026-04-06 - Render tests now assert list-box output and explicit left-pane header input
Type: Bug Fix
Context: Several `harvester_app` render tests were still expecting `PopulateTreeView` commands and implicit header-copy derivation after the left-pane renderer switched to `PopulateListBox` while keeping tree helpers only for marker/link hierarchy logic.
Change: Rebased the stale assertions onto `PopulateListBox` and `build_job_tree` where appropriate, and seeded `left_pane_header` explicitly in tests that validate header meta copy.
Refs: crates/harvester_app/src/platform/ui/render.rs

## 2026-04-06 - Listbox footer and keyboard exclude path moved fully onto the new control
Type: Bug Fix
Context: The owner-drawn left-pane listbox still lacked the indirect-link footer action, the footer status copy, and the `X` shortcut plumbing needed to replace the old tree checkbox flow.
Change: Restored the `Poll Indirect Links` footer button and footer status summary, added structured badges for triage rows, and routed listbox key presses through a generic `ListBoxItemKeyDown` event so Harvester can toggle pre-triage include/exclude from the selected row.
Refs: crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, src/CommanDuctUI/src/controls/listbox_handler.rs

## 2026-04-07 - Triage can start from interactive review
Type: Bug Fix
Context: Pressing `X` in Triage Review could move pre-triage from `ReadyToTriage` to `Reviewing`, which disabled the `Triage Articles` button even though unresolved review rows are tentatively included.
Change: Allowed triage start and pre-triage handoff from both `Reviewing` and `ReadyToTriage` when at least one article is currently included. Added a regression test for the `X`-then-`Triage Articles` path.
Refs: crates/harvester_core/src/state.rs, crates/harvester_core/src/update.rs

## 2026-04-07 - Pre-triage phase now derives from lifecycle plus entries
Type: Hardening
Context: `Reviewing` and `ReadyToTriage` were stored as mutable pre-triage phases, allowing load and manual-decision paths to drift into different readiness interpretations.
Change: Replaced the stored phase with a smaller internal lifecycle (`Idle`, `LoadingArticles`, `Loaded`, `Failed`) and made `phase()` derive `Reviewing` vs `ReadyToTriage` from the current entries. Updated tests to assert that review-verdict articles derive `Reviewing` immediately.
Refs: crates/harvester_core/src/pre_triage_filter.rs, crates/harvester_core/src/update.rs, crates/harvester_core/src/working_corpus.rs, crates/harvester_core/tests/pre_triage_filter.rs

## 2026-04-08 - Jobs list selection now uses warm listbox palette tokens
Type: Bug Fix
Context: The left-pane Jobs UI had moved from the old TreeView to the owner-drawn ListBox, but the control still painted from a legacy cool blue-gray fallback palette instead of the visual-spec warm accent system.
Change: Added `ListBoxSelectionAccent`, wired the Jobs list to the listbox-specific style IDs, and taught `CommanDuctUI` list boxes to consume the host palette so the selected row fill and left accent bar match the shared warm accent token.
Refs: crates/harvester_app/src/platform/ui/layout.rs, src/CommanDuctUI/src/controls/listbox_handler.rs, src/CommanDuctUI/src/styling_primitives.rs

## 2026-04-08 - Listbox hover repaint no longer invalidates the full client
Type: Bug Fix
Context: Moving the mouse across article rows repainted the entire owner-drawn listbox on each hover transition, producing a visible flicker/flash along the left edge.
Change: Narrowed hover invalidation to only the previous and current row rectangles in `CommanDuctUI`'s listbox handler and added a row-geometry regression test.
Refs: src/CommanDuctUI/src/controls/listbox_handler.rs

## 2026-04-08 - Startup now emits a deterministic first layout
Type: Bug Fix
Context: `harvester_app` could show a malformed first frame because the initial render reused default render-cache values, started from the default window width, and enqueued startup metadata twice.
Change: Forced the first render to emit `DefineLayout`, seeded app state with the restored startup width before the first view snapshot, and removed the duplicate `LoadLlmMetadata` bootstrap enqueue. Added a render regression test for the default first frame.
Refs: crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-08 - Startup preparation and reveal ordering now have app-layer helpers
Type: Refactor
Context: `run_app()` still mixed synchronous startup state seeding, startup hydration scheduling, first-view assembly, and reveal sequencing in one brittle block with repeated `take/update/restore` patterns.
Change: Extracted `prepare_startup_state()` and `assemble_startup_commands()` in `harvester_app` so synchronous startup reads as one explicit sequence before the first `view()` snapshot, and added app-layer tests that lock the render-before-reveal contract plus the single `LoadLlmMetadata` startup scheduling invariant.
Refs: crates/harvester_app/src/platform/app.rs, docs/plans/Plan.StartupRefactor.md

## 2026-04-08 - Prompt Lab update handlers moved into a sub-module
Type: Refactor
Context: Task 2 of `Plan.RefactorUpdateIntoModules` split the largest self-contained branch set out of `harvester_core::update`, but the Prompt Lab reducer arms and run-dispatch helpers were still embedded in `update/mod.rs`.
Change: Moved the Prompt Lab match-arm bodies plus run/template helpers into `update/prompt_lab.rs`, left `update()` as a forwarding table for `Msg::PromptLab*`, and updated reducer tests to call the moved helper through the new sub-module.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/prompt_lab.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Briefing orchestration moved behind an update sub-module
Type: Refactor
Context: Task 3 of `Plan.RefactorUpdateIntoModules` moved briefing-specific reducer branches out of `harvester_core::update`, but the summary orchestration and checkpoint handlers were still mixed into `update/mod.rs`.
Change: Extracted briefing click/load/checkpoint handlers plus the briefing-step orchestration helpers into `update/briefing.rs`, left shared summary-cache helpers in `update/mod.rs`, and rewired existing triage/LLM paths to call the new sub-module boundary.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/briefing.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Triage refresh and triage-run orchestration moved into an update sub-module
Type: Refactor
Context: Task 4 of `Plan.RefactorUpdateIntoModules` moved the triage-specific reducer work out of `harvester_core::update`, but the pre-triage refresh coordinator, triage dispatch loop, and cache-run logging were still embedded in `update/mod.rs`.
Change: Extracted the triage/pre-triage message handlers plus `dispatch_pre_triage_if_due()` and `dispatch_next_triage_step()` into `update/triage.rs`, kept `update/mod.rs` as the routing table, and made the briefing module call the triage dispatcher through the explicit sub-module boundary instead of `super::*`.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/update/briefing.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Archive, polling, and import reducer branches moved behind update sub-modules
Type: Refactor
Context: Tasks 5, 6, and 8 of `Plan.RefactorUpdateIntoModules` still left archive-dialog flow, source polling, and saved-webpage import handling embedded in `harvester_core::update/mod.rs`, making the dispatcher harder to scan.
Change: Extracted the archive handlers into `update/archive.rs`, source-poll handlers into `update/polling.rs`, and saved-webpage import handlers into `update/import.rs`; kept `update/mod.rs` as a forwarding table and moved `is_safe_archive_basename()` with the archive flow so the helper stays local to the domain.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/update/polling.rs, crates/harvester_core/src/update/import.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - LLM completion routing moved behind an update sub-module
Type: Refactor
Context: Task 7 of `Plan.RefactorUpdateIntoModules` still left the cross-domain `Msg::LlmCompleted` branch inline in `harvester_core::update/mod.rs`, even after briefing, triage, and Prompt Lab had their own extracted orchestration modules.
Change: Extracted the full `Msg::LlmCompleted` flow into `update/llm_completed.rs`, split it into summary, triage, aggregate-briefing, and prompt-lab completion helpers, and kept `update/mod.rs` as a forwarding table that only delegates completion routing.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/llm_completed.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Footer workflow order now matches Poll -> Triage -> Briefing
Type: Bug Fix
Context: The footer action row presented the main workflow out of sequence, and `Poll Indirect Links` had been re-enabled despite the earlier decision to keep that path disabled pending redesign.
Change: Reordered the footer buttons to `Poll Sources`, `Run Triage`, then `Generate Briefing`, and forced `Poll Indirect Links` to stay disabled in the renderer while leaving the underlying indirect-link pipeline intact. Added layout/render regression coverage for the workflow order and disabled state.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-08 - Indirect-link footer affordance hidden again pending redesign
Type: Bug Fix
Context: Even while disabled, the visible `Poll Indirect Links` footer control and readiness copy still advertised a dormant workflow stage and suggested a supported next step.
Change: Removed the `Poll Indirect Links` footer button from layout/rendering again, dropped the indirect-link footer status copy, and removed the app-layer button handler while keeping the indirect-link pipeline code intact behind the UI boundary.
Refs: crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-08 - Update reducer tests moved out of mod.rs
Type: Refactor
Context: `harvester_core::update::mod.rs` still embedded two large unit-test modules, which made the wrapper file much longer and harder to scan even after the reducer branches had been extracted into sub-modules.
Change: Replaced the in-file test blocks with `#[cfg(test)] mod tests;`, moved the main reducer unit tests into `update/tests/mod.rs`, and moved the import/polling-specific reducer tests into `update/tests/import_tests.rs` while keeping them under `src/update/` so they still exercise private reducer helpers.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/import_tests.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Update helper clusters moved out of mod.rs
Type: Refactor
Context: After the reducer branch extraction and test move, `harvester_core::update::mod.rs` still owned pasted-URL parsing plus the shared summary-cache helper/logging functions, so the wrapper file still mixed dispatch with domain helper logic.
Change: Moved URL parsing into `update/url_input.rs`, moved the shared summary-cache warmup/key/logging helpers into `update/summary_cache_support.rs`, and updated briefing, triage, LLM-completion, and reducer-test code to import those helpers explicitly instead of relying on `mod.rs` imports leaking through `super::*`.
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/url_input.rs, crates/harvester_core/src/update/summary_cache_support.rs, crates/harvester_core/src/update/briefing.rs, crates/harvester_core/src/update/llm_completed.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/update/tests/mod.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-08 - Update submodules now compile with explicit imports
Type: Bug Fix
Context: After removing `super::*` from the `harvester_core::update` submodules, the reducer stopped compiling because those files had been relying on names imported only in `update/mod.rs`.
Change: Added explicit imports for reducer macros, state/effect types, tabs, and prompt-lab/LLM identifiers in the affected `update/*` files, and replaced `ToOwned`-style snapshot cloning with direct `str::to_owned` calls where needed.
Lessons Learned: `super::*` hid real module dependencies and let submodules compile only because `mod.rs` happened to import the right names.
Prevention: Keep `update` submodules on explicit imports so future extractions fail locally and visibly instead of depending on parent-module import leakage.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/update/briefing.rs, crates/harvester_core/src/update/import.rs, crates/harvester_core/src/update/llm_completed.rs, crates/harvester_core/src/update/polling.rs, crates/harvester_core/src/update/prompt_lab.rs, crates/harvester_core/src/update/triage.rs

## 2026-04-09 - state mod.rs follow-up extraction
Type: Refactor
Context: The first `harvester_core::state` split left `state/mod.rs` above the rough target size, with cache metadata and briefing orchestration still mixed into the wrapper.
Change: Moved summary/triage cache metadata and metrics into `state/cache_state.rs`, moved briefing orchestration into `state/briefing_orchestration.rs`, and kept `state/mod.rs` focused on `AppState`, core job/session state, and the remaining transitions. The follow-up brought `state/mod.rs` down to 1792 lines.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/cache_state.rs, crates/harvester_core/src/state/briefing_orchestration.rs

## 2026-04-10 - Archive checkpoint export avoids stale list selection
Type: Bug Fix
Context: Exporting an archive with "set checkpoint" enabled could move the selected job outside the active Since Checkpoint list scope, then the renderer still asked CommanDuctUI to select the filtered-out list item and logged an invalid handle error.
Change: Derived list-box items and selected item together in a render model so selection commands are emitted only for items present in the populated list, and added a render regression test for a filtered selected job.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_tests.rs, engine.log

## 2026-04-10 - render.rs Steps 1+2 — extract tests, delete legacy tree-view code
Type: Refactor
Context: `render.rs` had reached 4,783 lines housing five responsibility clusters: render orchestration, legacy tree-view code (dead since the owner-drawn listbox migration), viewer-shaping helpers, tests, and active section renderers. `Plan.RenderRsRefactor.md` called for nine extraction steps; Steps 1 and 2 tackled the two lowest-risk chunks first.
Change: Step 1 — moved the entire inline `#[cfg(test)]` block (~2,230 lines) into a sibling file `render_tests.rs` and wired it back via `#[cfg(test)] #[path = "render_tests.rs"] mod tests;` at the end of `render.rs`. Step 2 — deleted all legacy tree-view symbols: `TreeStructureItem`, `TreeSnapshot`, `TreeRenderState` fields (`initialized`, `structure`, `text_by_id`, `check_state_by_id`), `append_tree_commands`, `build_job_tree`, `build_link_children`, `JobRowPresentation`, `job_row_check_policy`, `job_row_style_policy`, `format_job_row_legacy`, `format_job_row_triage_review`, `format_job_row_triage_results`, `stage_label`, `format_preview_context`, `normalize_windows_newlines`, `shape_for_viewer` plus sub-helpers, `truncate_for_viewer`, `VIEWER_TRUNCATE_MARKER`, and a cluster of now-dead display-label helpers. Removed 398 matching test lines from `render_tests.rs`. Fixed a clippy orphan doc comment and scope-adjusted `PreviewContextView`/`PreviewHeaderView` imports in the test file. Result: `render.rs` 4,783 → 1,977 lines; `render_tests.rs` 2,228 → 1,831 lines; 1,249 tests pass; `cargo clippy --workspace --all-targets -- -D warnings` clean.
Lessons Learned: PowerShell `[System.IO.File]::WriteAllLines` silently truncated files to 0 bytes in this terminal session on every attempt. Python (`python script.py`) was the only reliable large-file mutation path in this workspace.
Prevention: For large Rust file deletions (> ~100 lines), prefer a Python helper script over PowerShell file-write patterns; keep the script in `scripts/` temporarily and delete after validation.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_tests.rs, docs/plans/Plan.RenderRsRefactor.md, commit 0bbdcd8 (Step 1)

## 2026-04-10 - Footer archive action and polling emphasis
Type: UI Change
Context: The app footer still treated briefing as the primary action and kept Archive plus Prompt Lab entry points in the File menu.
Change: Made `Poll sources` the footer primary action, demoted `Generate Briefing`, added an `Archive` footer button at the end of the row, and removed the File menu entries for Archive and Prompt Lab while keeping Add URL in the menu.
Refs: crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/constants.rs

## 2026-04-10 - Preview and scope metadata subdued
Type: UI Change
Context: The left scope/count line and right preview source domain painted as high-contrast text on dark strips, making useful metadata compete with tabs and reading content.
Change: Added generic `StyleId::MetadataText` in CommanDuctUI, applied it to scope/source metadata labels, labeled preview source text as `Source: ...`, and toned down the checkpoint toggle active palette.
Refs: src/CommanDuctUI/src/styling_primitives.rs, crates/harvester_app/src/platform/ui/layout.rs, crates/harvester_app/src/platform/ui/render.rs, docs/visual_design/VisualDesignSpec.md

## 2026-04-10 - render.rs Steps 3–5 — extract render_text, render_list_box, render_controls
Type: Refactor
Context: Following Steps 1+2, `render.rs` was still 2,000 lines. The next three lowest-risk extractions targeted pure text helpers (no platform side effects), list-box building (row labels, badges, sort policy), and generic control section renderers (status, progress, button enablement).
Change: Created three sibling modules under `platform/ui/`: `render_text.rs` (144 lines) — pure format helpers: `format_compact_tokens`, `compact_url_label`, `title_case_label`, `domain_from_url`, `truncate_with_ellipsis`, `format_compact_bytes`, `strip_leading_h1`, `truncate_markdown_for_preview`, `MAX_VIEWER_CHARS`. `render_list_box.rs` (294 lines) — `ListBoxRenderModel`, `append_list_box_commands`, `build_list_box_items`, `build_list_box_item`, badge/style helpers, row-label helpers, `compute_list_box_badge_column_width`. `render_controls.rs` (353 lines) — `render_status_section`, `render_operation_progress_section`, `render_token_progress_section`, `render_main_controls_section`, `render_tab_bar_section`, `render_left_tab_bar_section`, `format_left_pane_header_meta`, `format_llm_usage_status`. Made `emit_if_changed` and `TreeRenderState` fields `pub(super)` so sibling modules can access them. Added `render_tests.rs` explicit imports for moved types. Declared the three new modules as `mod` (not `pub mod`) in `platform/ui/mod.rs`. Result: `render.rs` 2,000 → 1,245 lines; 1,250 tests pass; clippy clean; `cargo fmt` clean.
Lessons Learned: Extracting a function that was inside an `impl` block (here `ListBoxRenderModel::from_view`) with a generic AST brace-counter produced a duplicate impl when the script also separately extracted the bare `from_view` marker; the fixup required deleting the trailing duplicate. Python scrip logic must extract `impl` blocks as whole units rather than individual methods inside them.
Prevention: When writing extraction scripts, prefer extracting the enclosing `impl` block rather than individual methods, and add an overlap/duplicate check before writing output files.
Refs: crates/harvester_app/src/platform/ui/render_text.rs, crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_tests.rs, docs/plans/Plan.RenderRsRefactor.md

## 2026-04-10 - render.rs Step 6 — split TreeRenderState into focused sub-structs
Type: Refactor
Context: `TreeRenderState` held ~70 flat fields mixing layout invalidation cache, control state, Prompt Lab state, and preview text cache. This made it harder to see which fields each section function owned, and blocked clean extraction in Steps 7 and 8.
Change: Split `TreeRenderState` into four focused sub-structs: `LayoutRenderState` (13 fields: layout invalidation flags, active tab, left tab, Prompt Lab section-open booleans), `ControlsRenderState` (18 fields: status label, progress bars, button enable/disable), `PromptLabRenderState` (39 fields: Prompt Lab control state and model-selector cache), `PreviewRenderState` (8 fields: viewer text cache). `TreeRenderState` now holds four `pub(super)` fields (`layout`, `controls`, `prompt_lab`, `preview`). Applied `#[derive(Default)]` to the three all-`Option`/bool sub-structs; wrote an explicit Default for `LayoutRenderState` because `prev_left_panel_width` uses `DEFAULT_JOBS_PANEL_WIDTH` and `prev_active_tab` uses `AppTab::Summary`. Updated 94 access sites in `render.rs` and 18 in `render_controls.rs` via a Python substitution script. One test in `render_tests.rs` accessed `tree_state.prev_preview_text` directly and was updated to `tree_state.preview.prev_preview_text`. Result: `render.rs` 1,245 → 1,234 lines; 140 tests pass; clippy clean; `cargo fmt` clean.
Lessons Learned: `pub(super)` in a child module equals `pub(in parent_module)` and is accessible by all siblings of that child, so sub-struct fields can remain `pub(super)` without needing promotion to `pub(crate)`. Tests that inspect internal cache state directly (rather than checking emitted commands) must be updated when fields are moved to sub-structs; one such test surfaced here.
Prevention: Keep direct `tree_state.prev_*` field reads in tests minimal; prefer asserting on the command output instead.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/ui/render_tests.rs, docs/plans/Plan.RenderRsRefactor.md

## 2026-04-10 - render.rs Steps 7–9 — extract render_prompt_lab, render_preview, final cleanup
Type: Refactor
Context: After the sub-struct split, `render.rs` still owned the two largest production sections — `render_prompt_lab_section` (~533 lines) and `render_preview_section` (~225 lines) plus `build_chart_data` (~62 lines) and two Prompt Lab text helpers (~70 lines).
Change: Step 7 — Created `render_prompt_lab.rs` (632 lines): `render_prompt_lab_section`, `prompt_lab_status_text`, `prompt_lab_metadata_text`, `model_to_combo_index`, `combo_index_to_model`. Kept both combo helpers `pub(crate)` since `combo_index_to_model` is called from `platform/app.rs` (external to the render split); re-exported `combo_index_to_model` from `render.rs` as `pub(crate) use` for backward compatibility. Removed `PromptLabStage`, `engine_info` imports from `render.rs` (moved to their new home). Step 8 — Created `render_preview.rs` (299 lines): `render_preview_section`, `build_chart_data`, `SUMMARY_EMPTY_STATE_MARKDOWN`. Removed `ChartDataPacket/ChartLineData/ChartLineEmphasis`, `convert_markdown_to_rtf/RTF_TRUNCATE_MARKER`, `strip_leading_h1/truncate_markdown_for_preview`, `TrendsTabView`, and `engine_warn` imports from `render.rs`. Step 9 — No additional dead helpers found; clippy-clean build with no `#[allow(dead_code)]` annotations confirmed the step was already complete. Added explicit imports in `render_tests.rs` for `SUMMARY_EMPTY_STATE_MARKDOWN` (from `render_preview`), `ChartLineEmphasis` (from `commanductui`), `constants::*` (from sibling module), `RTF_TRUNCATE_MARKER` (from `markdown_to_rtf`), and `PromptLabStage` (from `harvester_core`) after prior `use super::*` wildcards stopped bringing them in via `render.rs`. Result: `render.rs` 1,234 → 313 lines; `render_prompt_lab.rs` 632 lines; `render_preview.rs` 299 lines; 1,250 workspace tests pass; clippy clean; `cargo fmt` clean.
Lessons Learned: `pub(crate) use` in render.rs lets submodule-extracted functions remain at their original public call site without moving all callers; the re-export pattern is cleaner than keeping a forwarding wrapper. Test files that import via `use super::*` silently depend on every import in the parent module; each time a parent import is removed after extraction, the test file needs explicit imports for the displaced symbols. Checking external `pub(crate)` usage before moving a function prevents unexpected caller breakage.
Prevention: Before moving a `pub(crate)` function to a submodule, run a workspace-wide grep for callers outside the current module. After running an extraction script, check for `use super::*` in any test file that compiles through the module and add explicit imports for symbols no longer brought in by the parent.
Refs: crates/harvester_app/src/platform/ui/render_prompt_lab.rs, crates/harvester_app/src/platform/ui/render_preview.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_tests.rs, docs/plans/Plan.RenderRsRefactor.md

## 2026-04-10 — Visual spec polish (priority badges + tag chips)
Closed three VisualDesignSpec gaps in the reading and list panes:
- `triage_priority_style` now spans the 1-5 triage scale (render_list_box.rs).
- `BadgePriorityLow` warmed to the spec's Surface Overlay neutral (layout.rs).
- Triage preview tags render as shaded chips via new inline-code RTF shading
  (markdown_to_rtf.rs + preview.rs).
See docs/visual_design/Plan.visual-spec-ui-polish.md for the full rationale.

## 2026-04-10 - Split pre-triage refresh tests out of update/tests/mod.rs
Type: Refactor
Context: `crates/harvester_core/src/update/tests/mod.rs` had grown past 4,000 lines, which conflicted with the repo goal of keeping `mod.rs` files as thin wrappers.
Change: Moved the pre-triage refresh and poll-burst test slice into `crates/harvester_core/src/update/tests/pre_triage_refresh_tests.rs`, leaving `mod.rs` as shared fixtures plus child-module declarations. Kept the shared helper setup in `mod.rs` for now because earlier update tests still depend on it.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/pre_triage_refresh_tests.rs

## 2026-04-10 - Split Prompt Lab tests out of update/tests/mod.rs
Type: Refactor
Context: After the pre-triage extraction, `crates/harvester_core/src/update/tests/mod.rs` still mixed a large Prompt Lab reducer suite with briefing, archive, and shared fixture code.
Change: Moved the contiguous Prompt Lab reducer, routing, override, and compare-batch tests into `crates/harvester_core/src/update/tests/prompt_lab_tests.rs`. Left shared helpers like `prepare_type_url_snapshot` and `dispatch_lab_run` in `mod.rs` because later Prompt Lab aggregate-history tests still depend on them.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/prompt_lab_tests.rs

## 2026-04-10 - Split archive and checkpoint tests out of update/tests/mod.rs
Type: Refactor
Context: `crates/harvester_core/src/update/tests/mod.rs` still bundled archive dialog, checkpoint persistence, pinned corpus, and pre-triage handoff tests into the main module after the earlier test extractions.
Change: Moved the archive-focused reducer and integration slice into `crates/harvester_core/src/update/tests/archive_tests.rs`, including archive-only helpers for completing triage requests and building `TriageComplete` state. Kept `prime_llm_metadata` in `mod.rs` because an earlier AI-availability test still uses it.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/archive_tests.rs

## 2026-04-11 - Extract shared update test fixtures into support.rs
Type: Refactor
Context: After the feature-slice extractions, `crates/harvester_core/src/update/tests/mod.rs` still carried the shared briefing, triage, Prompt Lab, and pre-triage fixture helpers, so the file was smaller but not yet a thin wrapper.
Change: Moved the shared helper surface into `crates/harvester_core/src/update/tests/support.rs` and rewired `mod.rs` plus the extracted child modules to use that support module instead of local helper definitions. Result: `mod.rs` dropped to 1,358 lines and now contains mostly direct tests plus submodule declarations.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/support.rs

## 2026-04-11 - Split triage reducer tests out of update/tests/mod.rs
Type: Refactor
Context: After the support extraction, `crates/harvester_core/src/update/tests/mod.rs` still kept the largest remaining cohesive reducer slice: triage dispatch, concurrency-limit, quota-failure, and briefing/triage blocking tests.
Change: Moved that cluster into `crates/harvester_core/src/update/tests/triage_tests.rs` and left `mod.rs` focused on briefing-history, entity-index, and smaller state/UI reducer tests. Result: `mod.rs` dropped again to 1,233 lines.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/triage_tests.rs

## 2026-04-11 - Finish update/tests/mod.rs wrapper conversion
Type: Refactor
Context: `crates/harvester_core/src/update/tests/mod.rs` still mixed briefing-history, entity-index, and UI/state reducer tests after the earlier feature-slice extractions, so it was smaller but still not acting like a wrapper.
Change: Moved the remaining briefing-history and aggregate-request assertions into `crates/harvester_core/src/update/tests/briefing_history_tests.rs`, the trend/entity-index reducer tests into `crates/harvester_core/src/update/tests/entity_index_tests.rs`, and the LeftTab / JobListScope / AI-availability reducer tests into `crates/harvester_core/src/update/tests/ui_state_tests.rs`. Result: `mod.rs` dropped to 503 lines and now mainly holds the early briefing/cache/browser tests plus child-module declarations.
Refs: crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/briefing_history_tests.rs, crates/harvester_core/src/update/tests/ui_state_tests.rs

## 2026-04-12 - Stop button now follows active work, not stale running session
Type: Bug Fix
Context: After triage settled, the footer still rendered `Stop / Finish` as an active destructive button because the UI keyed off `SessionState::Running`, which can outlive actual in-flight work.
Change: Added a dedicated `stop_button_enabled` view-model flag derived from active batch/triage/briefing/import work, switched footer rendering to use that flag for both style and enabled state, and widened `BUTTON_STOP` to match the standard footer button width.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/ui/layout.rs

## 2026-04-12 - Stop button gating now comes from one reducer-owned capability
Type: Refactor
Context: The earlier footer fix still left `Stop / Finish` with split authority: rendering used a view-model boolean while `Msg::StopFinishClicked` still accepted clicks based on `SessionState::Running`. That allowed UI and reducer legality to drift.
Change: Introduced typed `StopFinishButtonState` plus `AppState::stop_finish_button_state()`. Both view-building and reducer click handling now consume that single selector, so enabled state, destructive styling, and emitted `Effect::StopFinish` policy stay in lockstep.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/view_model.rs

## 2026-04-13 - layout.rs converted to directory module; theme extracted to theme.rs
Type: Implementation
Context: `crates/harvester_app/src/platform/ui/layout.rs` had grown to ~4000 lines, mixing control creation, layout rules, dark-theme style definitions, style application, and tests. The file was hard to navigate and would grow further with each new UI feature.
Change: Converted `layout.rs` into a `layout/` directory module. Extracted `define_dark_theme_styles` and `apply_dark_theme` (~1060 lines) into `layout/theme.rs` as `pub(super)` functions; `layout/mod.rs` declares `mod theme;` and calls them via `theme::`. Dropped `ControlStyle` from `mod.rs` production imports (only used in `theme.rs`); added `use commanductui::StyleId` inside the `#[cfg(test)]` block where it is actually needed. All 147 `harvester_app` tests pass; `cargo clippy --workspace --all-targets -- -D warnings` clean.
Refs: crates/harvester_app/src/platform/ui/layout/mod.rs, crates/harvester_app/src/platform/ui/layout/theme.rs

## 2026-04-13 - Control creation extracted from layout/mod.rs to layout/init.rs
Type: Implementation
Context: Continuing the layout module split. After extracting theme code, `initial_commands` still held ~750 lines of `PlatformCommand::Create*` calls inside `layout/mod.rs`, making the orchestration flow hard to see at a glance.
Change: Extracted all `Create*` control commands into `layout/init.rs` as `pub(super) fn create_controls(window_id, commands)`. `initial_commands` in `layout/mod.rs` becomes a thin four-step orchestrator: `theme::define_dark_theme_styles` → `init::create_controls` → `theme::apply_dark_theme` → `build_layout_command`. `init.rs` calls no theme functions (avoids `pub(super)` sibling-visibility issue). Imports in `mod.rs` shrank (`LabelClass`, `MenuItemConfig`, `SplitterOrientation`, `Color`, `FontDescription`, `FontWeight`, `DEFAULT_JOBS_PANEL_WIDTH` removed from production imports; remaining test usages of `Color` handled via explicit `use commanductui::Color` in the test block). All 147 tests pass; clippy clean.
Refs: crates/harvester_app/src/platform/ui/layout/mod.rs, crates/harvester_app/src/platform/ui/layout/init.rs

## 2026-04-13 - Layout tests extracted to layout/tests.rs
Type: Implementation
Context: Continuing the layout module split. After extracting theme and init code, the inline `#[cfg(test)] mod tests { … }` block (~1210 lines) was still embedded in `layout/mod.rs`, keeping the wrapper file at ~2430 lines.
Change: Moved the test block into `layout/tests.rs` (de-indented inner content, stripped the outer `mod tests { }` wrapper). `layout/mod.rs` now declares the module via `#[cfg(test)] #[path = "tests.rs"] mod tests;`. `mod.rs` is now ~10 lines shorter than 1220 lines; `tests.rs` holds all 1210 test lines. All 147 tests pass; clippy clean.
Refs: crates/harvester_app/src/platform/ui/layout/mod.rs, crates/harvester_app/src/platform/ui/layout/tests.rs

## 2026-04-13 - build_layout_rules extracted to layout/rules.rs; mod.rs reduced to thin wrapper
Type: Implementation
Context: After extracting theme, init, and tests, `layout/mod.rs` still held ~1078 lines for `build_layout_rules` plus its helpers (`PromptLabVisibility`, `compute_prompt_lab_visibility`, `collapsed_top_rule`) and 10 layout constants. This was the last large production chunk preventing `mod.rs` from being a true thin wrapper.
Change: Extracted all of the above into `layout/rules.rs` as `pub(super) fn build_layout_rules` (and `pub(super)` constants). `layout/mod.rs` now holds only the two public structs (`PromptLabLayoutConfig`, `LayoutConfig`), `pub fn initial_commands`, and `pub(crate) fn build_layout_command` — 86 lines total. `LayoutConfig` stays in `mod.rs` so tests importing `use super::*` can reach it without extra indirection. `tests.rs` had explicit imports added for `DockStyle`, `LayoutRule`, `ControlId`, the 10 layout constants (from `super::rules`), and the control-ID constants (from `super::super::constants::*`). All 147 tests pass; clippy clean.
Refs: crates/harvester_app/src/platform/ui/layout/mod.rs, crates/harvester_app/src/platform/ui/layout/rules.rs, crates/harvester_app/src/platform/ui/layout/tests.rs

## 2026-04-13 - effect_runner.rs split into module directory
Type: Implementation
Context: `crates/harvester_io/src/effect_runner.rs` had grown to ~2,280 lines mixing the `EffectRunner` struct/constructors, a ~1,000-line `execute_effect` match, source-polling logic, free worker functions, and tests into one file.
Change: Converted `effect_runner.rs` into a directory module and extracted four focused submodules: `dispatch.rs` (`impl EffectRunner { fn execute_effect() }` — the full effect match), `poll.rs` (`impl EffectRunner { fn execute_poll_all_sources() }`), `worker.rs` (`EntityIndexWorkerMsg`, `run_entity_index_worker`, `run_triage_refresh_load`), and `tests.rs` (all 20 tests with explicit imports per repo convention). `mod.rs` retains only the struct definition, constructors, `enqueue`, `Drop`, `spawn_event_loop`, `validate_effect`, and `reject_effect` (~350 lines). All 75 `harvester_io` tests pass; clippy clean.
Refs: crates/harvester_io/src/effect_runner/mod.rs, crates/harvester_io/src/effect_runner/dispatch.rs, crates/harvester_io/src/effect_runner/poll.rs, crates/harvester_io/src/effect_runner/worker.rs, crates/harvester_io/src/effect_runner/tests.rs

## 2026-04-14 - harvester_batch single-shot no longer hangs in pre-triage reviewing
Type: Bug Fix
Context: `cargo run -p harvester_batch -- --single-shot` could stall after `[pre-triage-refresh-coord] apply request_id=...` because batch settlement treated `PreTriagePhase::Reviewing` as unfinished even when no more automatic work was possible.
Change: Batch settling now only blocks on pre-triage loads, not review-only state, and batch AI orchestration can dispatch `TriageClicked` from `Reviewing` as well as `ReadyToTriage`. Added runner regression tests for both behaviors.
Refs: crates/harvester_batch/src/runner.rs, engine.log

## 2026-04-14 - batch workflow and pre-triage actionability moved into reducer-owned selectors
Type: Refactor
Context: Batch runner, reducer, UI, and working-corpus comments were re-deriving workflow legality from raw phase fields, which let `Reviewing` drift into contradictory meanings across modules.
Change: Added reducer-owned selectors `AppState::pre_triage_actionability()`, `can_start_triage_from_pre_triage()`, `batch_next_action()`, and `batch_status()`, plus exported enums for those concepts. `harvester_batch` now consumes those selectors instead of matching on raw phases, and triage/UI start conditions route through the same core legality check. Updated state tests and aligned working-corpus docs to treat `Reviewing` as a display phase with separate actionability.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/tests.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/working_corpus.rs, crates/harvester_batch/src/runner.rs

## 2026-04-11 - Add Phase 2 smart-query layer to harvester_mcp
Type: Feature
Context: Phase 1 exposed deterministic MCP tools, but the server still treated `--agent-model` and `--context-budget` as inert configuration and had no single tool for question-driven retrieval and synthesis.
Change: Added `query_knowledge_base` to `harvester_mcp` plus a dedicated smart-query engine that uses the Harvester OpenAI provider for query expansion, candidate scoring, and digest assembly. The server now degrades to regex/entity-based raw results when the cheap-model path is unavailable and trims the final response to the configured context budget.
Refs: crates/harvester_mcp/src/main.rs, crates/harvester_mcp/src/smart_query.rs, README.md

## 2026-04-12 - GPT-5 smart-query requests now use max_completion_tokens
Type: Bug Fix
Context: Phase 2 smart queries reached OpenAI but fell back immediately because the shared OpenAI provider still serialized `max_tokens`, which GPT-5.4 models reject on `/chat/completions`.
Change: Updated the OpenAI request serializer to emit `max_completion_tokens` for GPT-5 and o-series models while preserving `max_tokens` for older chat models. Added regression coverage for both serialization paths.
Refs: crates/harvester_engine/src/llm/providers/openai.rs, crates/harvester_engine/tests/llm_openai.rs

## 2026-04-12 - Add reusable PowerShell 7 smoke test for harvester_mcp
Type: Tooling
Context: The original here-string Phase 2 smoke test could close stdin before `query_knowledge_base` finished, which made longer smart-query runs look like they only returned the `initialize` response.
Change: Added `scripts/Test-HarvesterMcpSmoke.ps1`, a PowerShell 7 stdio harness that keeps `harvester_mcp` alive, sends the MCP initialize and `query_knowledge_base` requests, and prints the parsed tool payload for a query passed as an argument.
Refs: scripts/Test-HarvesterMcpSmoke.ps1

## 2026-04-12 - Make OpenAI chat parsing tolerate modern message shapes
Type: Bug Fix
Context: Phase 2 digest assembly could reach OpenAI and score articles successfully, then still fall back because the shared chat parser only accepted non-empty string `message.content` and collapsed newer response variants into `choice missing content`.
Change: Updated the OpenAI chat parser to accept content-part arrays, surface assistant refusals explicitly, and annotate empty/truncated responses with the finish reason. Also raised the smart-query digest completion budget to reduce empty visible responses from GPT-5 reasoning models.
Refs: crates/harvester_engine/src/llm/providers/openai.rs, crates/harvester_engine/tests/llm_openai.rs, crates/harvester_mcp/src/smart_query.rs

## 2026-04-12 - Add structured smart-query fallback reasons to MCP logs
Type: Tooling
Context: `mcp.log` kept historical Phase 2 fallbacks, but the warning lines only contained free-form error text, which made it harder to distinguish network outages from parser defects or provider compatibility issues.
Change: Added a per-process startup session marker to `harvester_mcp` logs and changed smart-query fallback warnings to emit structured `fallback_reason=...` codes alongside the detailed error text.
Refs: crates/harvester_mcp/src/main.rs, crates/harvester_mcp/src/smart_query.rs

## 2026-04-12 - Cap and rank smart-query candidates before LLM scoring
Type: Performance
Context: The Phase 2 smart-query path already limited regex expansion count, but a broad pattern like `security` could still match a large share of a real corpus and trigger one scoring call per candidate article.
Change: Added deterministic pre-scoring ranking that prefers title hits, entity hits, and stronger pattern coverage; capped the scored candidate set to 25 articles; and logged regex/entity/unique/capped candidate counts before LLM scoring. Added a regression test for the cap and deterministic ordering.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-12 - Make smart-query citations deterministic
Type: Bug Fix
Context: On larger corpora, the digest model sometimes shortened bracketed filename citations in the final synthesis even when the ranked articles were correct.
Change: The digest prompt now uses stable citation IDs like `[C1]`, and the server rewrites those IDs back to exact filenames before returning the MCP response. Added regression coverage for the rewrite path.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-12 - Feed persisted triage priority into smart-query candidate ranking
Type: Retrieval
Context: `query_knowledge_base` was ranking candidates only from live regex/entity signals even though the harvester pipeline had already persisted article triage assessments in `.triage_cache.ron`.
Change: Loaded the triage cache in `harvester_mcp`, joined entries to article URLs through `entity_index.content_hash`, and incorporated triage priority into deterministic pre-scoring ranking. Candidate-selection logs now report how many selected articles had triage metadata, and a regression test verifies higher triage priority wins when other signals are similar.
Refs: crates/harvester_mcp/src/main.rs, crates/harvester_mcp/src/smart_query.rs

## 2026-04-12 - Keep smart-query alive when expansion LLM truncates
Type: Bug Fix
Context: Conceptual questions could fail before candidate collection because the GPT-5 expansion call occasionally returned no visible content with `finish_reason=length`, which forced a full raw fallback and let poor heuristic regexes dominate retrieval.
Change: Expansion now retries once with a larger token budget on empty-length responses, and if it still fails, smart-query falls back to heuristic expansion while continuing through candidate scoring and digest assembly. Tightened the heuristic term filter to ignore prompt-scaffolding words and added demand-growth infrastructure patterns for supply-side AI questions.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-13 - Use a stronger model and larger caps for query expansion
Type: Reliability
Context: Real-corpus conceptual prompts were still hitting `finish_reason=length` during the expansion step because `harvester_mcp` was driving expansion through `gpt-5.4-nano` with a 250/400 token cap, even when the rest of the smart-query pipeline succeeded.
Change: Smart-query expansion now upgrades the default `gpt-5.4-nano` agent model to `gpt-5.4-mini` for expansion requests only, raises the expansion caps to 400/700 output tokens, and logs the expansion model plus per-call token budget. Added regression coverage for the model override and retry limits.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-13 - Shift smart-query tests toward public response contracts
Type: Testing
Context: The smart-query test module had accumulated helper-level assertions against candidate selection, heuristic pattern text, citation rewriting, and exact provider request shapes, which made the suite more coupled to implementation details than to externally visible behavior.
Change: Replaced those helper-focused checks with `query(...)`-level tests that assert user-visible outcomes: smart-mode responses on broad corpora, graceful heuristic-expansion recovery for conceptual prompts, ranked relevant articles, warnings, and final citation-bearing synthesis.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-14 - Add priority gating, broad-query early exit, and MCP log rotation
Type: Retrieval
Context: Large-corpus `query_knowledge_base` runs were still spending time and tokens on very broad candidate sets, and the existing append-only `mcp.log` made tuning passes harder to compare. The desired behavior was to treat untriaged and priority-1 articles as ineligible, return quickly when a query remained too broad after that filter, and keep only the latest run in `mcp.log` while preserving a few recent archives.
Change: Smart-query now filters out untriaged articles and triage priority `<= 1` before breadth evaluation, lowers the scoring cap from 25 to 10, and returns `mode="too_broad"` with deterministic diagnostics (`candidate_count`, filtered counts, top companies/themes, sample titles, refinement suggestions) unless `allow_broad=true`. Added CLI tuning flags for scoring cap, broad-query threshold, and minimum triage priority, plus simple log rotation that keeps the latest run in `mcp.log` and shifts previous runs to `mcp.log.1`, `.2`, `.3`.
Refs: crates/harvester_mcp/src/main.rs, crates/harvester_mcp/src/smart_query.rs

## 2026-04-14 - Log triage-tag frequency stats for broad-query evaluation
Type: Diagnostics
Context: Before deciding whether triage tags should be surfaced to MCP clients, we wanted evidence from real corpora about which tags are common enough to be useful and which are too generic or too rare.
Change: Smart-query now counts triage tags across the eligible candidate set before the scoring cap, sorts them by article frequency, and logs the ranked counts as diagnostic-only `triage tag stats` in `mcp.log`.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-14 - Add mid-band and query-overlap tag diagnostics
Type: Diagnostics
Context: Raw top-tag frequency was useful, but real-corpus evaluation showed that the most informative refinement candidates often sit in the middle of the frequency range or overlap directly with the query vocabulary rather than appearing at the absolute top of the tag histogram.
Change: Extended smart-query logging with `triage tag mid-band stats` for tags whose counts fall in a configurable-looking middle range and `triage tag query-overlap stats` for tags whose tokens overlap the current query terms. This remains log-only for evaluation and does not change the MCP response.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-14 - Extend expansion with focus terms and phrases for tag diagnostics
Type: Retrieval
Context: Query-overlap tag diagnostics based on raw token splitting were promising but still noisy because the server had no structured notion of which query terms or phrases were actually central to the user’s intent.
Change: Extended the smart-query expansion schema with `focus_terms` and `focus_phrases`, added heuristic fallbacks for both when expansion is unavailable, logged the extracted focus fields, and switched tag-overlap diagnostics to rank phrase matches above single-term matches using the expansion output instead of plain query tokenization.
Refs: crates/harvester_mcp/src/smart_query.rs

## 2026-04-14 - Add MCP launcher and shared-output setup docs
Type: Tooling
Context: Using `harvester_mcp` from Codex or Claude across multiple worktrees is awkward if clients are pointed directly at a single binary path instead of a stable launcher that can target the active workspace and a shared corpus.
Change: Added `scripts/Start-HarvesterMcp.ps1` as a stdio-safe launcher that prefers `target\debug\harvester_mcp.exe` and falls back to `cargo run`, and expanded `README.md` with general repo usage plus recommended MCP registration patterns for shared-output workflows.
Refs: scripts/Start-HarvesterMcp.ps1, README.md

## 2026-04-14 - Add initial Claude project skill for Harvester MCP research
Type: Tooling
Context: Real Claude testing showed the MCP server is usable, but the client benefits from a lightweight project-specific workflow cue for when to use `harvester-mcp`, how to react to `too_broad`, and when to fall back to raw MCP tools.
Change: Added `.claude/skills/harvester-mcp-research/SKILL.md` and a matching note in `CLAUDE.md` so project-local Claude sessions prefer the local corpus and the `harvester-mcp` workflow for research-oriented prompts.
Refs: .claude/skills/harvester-mcp-research/SKILL.md, CLAUDE.md

## 2026-04-14 - Improve too-broad guidance and shrink raw search payloads
Type: Retrieval
Context: Real Claude MCP sessions showed two practical issues: `too_broad` suggestions were too generic for comparative or relationship queries, and raw `search_articles` responses could become unnecessarily large when snippets included long paragraphs or frontmatter noise.
Change: Made `too_broad` suggestions query-shape aware by distinguishing comparative-company and relationship queries and using focus-aware overlap tags for more relevant narrowing hints. Also made `search_articles` return compact snippets by default, added a `snippet_chars` parameter, filtered obvious frontmatter lines from snippets, and logged result counts alongside payload size.
Refs: crates/harvester_mcp/src/smart_query.rs, crates/harvester_mcp/src/main.rs

## 2026-04-14 - Tighten Claude skill boundary around MCP-first corpus research
Type: Tooling
Context: Real Claude testing showed the MCP server was available and healthy, but Claude sometimes treated `listMcpResources` as a capability check and fell back to reading `output/*.md` directly instead of using the MCP tools.
Change: Strengthened the project skill and `CLAUDE.md` instructions so corpus-research prompts use `harvester-mcp` tools first, treat the server as tools-only, avoid direct `output/*.md` inspection unless MCP fails, and explain briefly when leaving the MCP path.
Refs: .claude/skills/harvester-mcp-research/SKILL.md, CLAUDE.md

## 2026-04-14 - Advertise MCP tool capability so Claude can discover harvester-mcp tools
Type: Integration
Context: Claude's `/mcp` UI showed `harvester-mcp` as connected but with `Capabilities: none`, which meant the client attached to the server but did not expose any of its tool handlers in the deferred tool registry.
Change: Updated `HarvesterMcpServer::get_info()` to advertise MCP tool capability explicitly via `ServerCapabilities::builder().enable_tools().build()` instead of the default empty capability set.
Refs: crates/harvester_mcp/src/main.rs

## 2026-04-15 - Require co-occurrence before smart-query candidate admission
Type: Retrieval
Context: Smart-query candidate admission still let broad single-signal matches through, especially on saturated company topics and two-entity relationship prompts.
Change: Added a query-shape-aware admission gate in `candidates.rs` that requires entity-scoped queries to match both the company/entity and a non-entity focus dimension, and relationship queries to match both entities plus a narrowing dimension before scoring. Added regression tests covering single-entity and two-entity filtering behavior.
Refs: crates/harvester_mcp/src/smart_query/candidates.rs, crates/harvester_mcp/src/smart_query/mod.rs, docs/SmartQueryCandidateFilteringChecklist.md

## 2026-04-15 - Add deterministic admission scoring, focus boosts, and snippet-quality penalties
Type: Retrieval
Context: Real Claude/MCP runs still let weak contract and rivalry candidates into pre-scoring because co-occurrence alone did not rank or reject low-signal tails strongly enough, and imported boilerplate snippets could survive into the candidate set.
Change: Added a minimum deterministic admission score in `candidates.rs`, promoted `focus_terms` and `focus_phrases` into real ranking and broad-query admission signals, expanded heuristic focus-phrase coverage for relationship/infrastructure queries, and penalized or discarded low-signal snippet evidence using shared snippet-cleanup helpers now reused by both smart-query candidate building and `search_articles`. Added regression tests for weak-tail filtering, exact focus-phrase preference, and boilerplate-snippet rejection.
Refs: crates/harvester_mcp/src/smart_query/candidates.rs, crates/harvester_mcp/src/smart_query/expansion.rs, crates/harvester_mcp/src/smart_query/heuristics.rs, crates/harvester_mcp/src/smart_query/mod.rs, crates/harvester_mcp/src/tools.rs, crates/harvester_mcp/src/util.rs, docs/SmartQueryCandidateFilteringChecklist.md

## 2026-04-15 - Fix dependency-upgrade compatibility for `chardetng`, `sha2`, and `toml`
Type: Maintenance
Context: Workspace dependency bumps exposed API changes in `chardetng` 1.0 and `sha2` 0.11, plus Cargo warning noise from a `toml` requirement that included ignored semver metadata.
Change: Updated HTML decoding to use explicit `chardetng` detection enums, switched summary-cache hashing to manual byte-to-hex encoding compatible with `sha2` 0.11 output types, added a regression test for unlabeled UTF-8 detector fallback, and removed ignored `toml` semver metadata from the workspace dependency requirement.
Refs: crates/harvester_engine/src/decode.rs, crates/harvester_engine/tests/extract_convert.rs, crates/harvester_core/src/summary_cache.rs, Cargo.toml

## 2026-04-16 - Startup pre-triage footer progress and clearer blocked-state copy
Type: Implementation
Context: Restored completed jobs trigger a real pre-triage corpus rebuild at startup, but the footer previously looked idle and the disabled `Triage` action did not explain why the app was still busy.
Change: Reused the existing footer operation-progress slot for `PreTriagePhase::LoadingArticles`, added reducer-owned load context for startup vs refresh reason plus saved-article count, and updated the triage progress and blocked text so startup loading explicitly explains that the triage set is being prepared from saved articles.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/state/tests.rs, crates/harvester_core/src/update/tests/pre_triage_refresh_tests.rs

 ## 2026-04-16 - Missing API key now surfaces as a persistent setup warning
 Type: Bug Fix
 Context: `OPENAI_API_KEY` missing at startup only surfaced in the footer, which made triage and briefing look quietly broken instead of visibly blocked on setup.
 Change: Added a reducer-owned inline warning banner view for the `MissingApiKey` case, inserted a persistent warning strip below the right-pane tab bar, and rewrote triage/briefing empty states to use setup-required copy only when the API key is missing while preserving generic copy for other blocked reasons.
 Lessons Learned: Configuration prerequisites need both a global persistent signal and feature-local blocked-state copy; relying on footer status alone is too easy to miss.
 Prevention: Keep setup blockers in core view data, gate high-visibility UI from explicit availability reasons, and add paired state/layout/render tests whenever a disabled workflow gets new explanatory chrome.
 Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/rules.rs, crates/harvester_app/src/platform/ui/layout/theme.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_preview.rs
Refs: crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/llm_completed.rs, docs/plans/Plan.RefactorUpdateIntoModules.md

## 2026-04-16 - Pre-triage scan progress in footer
Type: Implementation
Context: Startup pre-triage refresh could spend noticeable time scanning saved articles while the footer only showed a static placeholder, making the app look idle before Triage became available.
Change: Added reducer-owned pre-triage load progress, a new `Msg::TriageArticlesLoadProgress` message, engine scan callbacks, throttled worker progress emission, and footer mapping from live `files_scanned/files_total` counts while preserving existing non-progress loader call sites.
Refs: crates/harvester_core/src/msg.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_engine/src/briefing.rs, crates/harvester_io/src/effect_runner/worker.rs, filtered_loader_with_progress_reports_scan_progress

## 2026-04-17 - Remove dead `matched_urls` pre-triage progress field
Type: Maintenance
Context: The startup pre-triage progress pipeline still carried `matched_urls`, but nothing derived behavior or rendering from it; it was only forwarded from engine scan callbacks into reducer state.
Change: Removed `matched_urls` from `ArticleScanProgress`, `Msg::TriageArticlesLoadProgress`, reducer/state plumbing, footer progress accessors, and the related state/update tests so the pre-triage progress shape now carries only scan counts plus request identity.
Refs: crates/harvester_engine/src/briefing.rs, crates/harvester_io/src/effect_runner/worker.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs, crates/harvester_core/src/update/tests/pre_triage_refresh_tests.rs

## 2026-04-19 - Adapt Harvester UI to CommanDuctUI v2 typed IDs
Type: Maintenance
Context: Upgrading `CommanDuctUI` to v2.0.1 tightened its typed ID API, replacing direct tuple-style construction and field access with constructor/accessor methods.
Change: Updated Harvester UI event handling, list/tree item ID helpers, and UI regression tests to use `::new()` and `.raw()` for `MenuActionId`, `ListBoxItemId`, and `TreeItemId`, and bumped the submodule and lockfile to the new `commanductui` version.
Refs: Cargo.lock, src/CommanDuctUI, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/constants.rs, crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_tests.rs, crates/harvester_app/src/platform/ui/tree_item_ids.rs

## 2026-04-21 - Add structured broad-query diagnostics to `harvester_mcp`
Type: Retrieval
Context: Returning `mode="too_broad"` was useful, but clients still lacked deterministic detail about whether the breadth came from low-priority noise, weak focus-term coverage, or a genuinely large surviving high-confidence set.
Change: Added a `breadth_diagnostics` object to smart-query `too_broad` responses with filter breakdown counts, priority-band counts, match-signal counts, and counted focus/company/theme/tag facets drawn from the eligible pre-scoring candidate set. Added a contract test that asserts the diagnostics for a broad infrastructure query.
Refs: crates/harvester_mcp/src/smart_query/types.rs, crates/harvester_mcp/src/smart_query/candidates.rs, crates/harvester_mcp/src/smart_query/digest.rs, crates/harvester_mcp/src/smart_query/mod.rs

## 2026-04-21 - Fix stale Claude MCP workspace path
Type: Bug Fix
Context: Claude showed `harvester-mcp` as failed with `Connection closed` because the workspace-local `.mcp.json` still pointed `-ProjectRoot` at a deleted `.worktrees\mcp-server` checkout, so `Start-HarvesterMcp.ps1` failed before the server could start.
Change: Updated `.mcp.json` to use an absolute launcher path and the live repository root as `-ProjectRoot`, then verified the exact Claude-style `pwsh` command by completing MCP initialize and a `list_articles` tool call.
Refs: .mcp.json, scripts/Start-HarvesterMcp.ps1

## 2026-04-23 - Shift summary and briefing prompts from thesis confirmation to signal detection
Type: Retrieval
Context: The active article-summary and aggregate-briefing prompts were still framed around the `Long Infrastructure, Short Services` portfolio thesis, which risked suppressing new business-level signals and over-weighting thesis-confirming evidence.
Change: Updated the prompt context files to emphasize business-significant change detection, major product/platform updates, and thesis-challenging evidence. Added `SUMMARY_PROMPT_V5` and `BRIEFING_PROMPT_V8` with neutral signal-detection instructions, made article summaries consume prompt context as background rather than ignoring it, and switched the active defaults to the new versions so cache keys and prompt metadata roll forward cleanly.
Refs: contexts/article_summary.toml, contexts/aggregate_briefing.toml, crates/harvester_engine/src/llm/prompts/summary.rs, crates/harvester_engine/src/llm/prompts/briefing.rs, crates/harvester_engine/src/llm/prompts/mod.rs

## 2026-04-23 - Add bounded batch refresh for stale article summaries
Type: Retrieval
Context: After moving the active summary prompt to V5, the archive still contained many older summary cache entries. `harvester_mcp` would keep using those older summaries until newer ones existed for the same content hash, but there was no cost-controlled way to roll the cache forward gradually.
Change: Added `harvester_batch --refresh-stale-summaries-limit N`, which scans the archive, finds content hashes missing the current summary prompt/model/context cache key, refreshes only the first `N` unique hashes, and persists both the summary cache and entity index. Also added a direct `-RefreshStaleSummariesLimit` shortcut to `scripts/Start-HarvesterBatch.ps1` for bounded refresh runs without entering the launcher TUI.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/main.rs, crates/harvester_io/src/lib.rs, scripts/Start-HarvesterBatch.ps1

## 2026-04-23 - Persist summary refresh reports and treat partial success as success
Type: Retrieval
Context: A bounded summary refresh run could complete useful work but still exit `1` if a minority of articles failed validation, and there was no persisted report showing progress, failure reasons, or estimated LLM cost for the batch.
Change: Changed stale-summary refresh exit handling so mixed success/failure returns `0` while total failure still returns non-zero, persisted a JSON report for each run under `output/summary_refresh_reports/` plus `output/.summary_refresh_last.json`, and added pricing fallback for dated model variants so estimated costs work for model names like `gpt-5.4-mini-2026-03-17`.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_engine/src/llm/pricing.rs

## 2026-04-24 - Shift triage scoring to required signal-admission context
Type: Retrieval
Context: Article triage still used thesis-weighted scoring and did not consume the editable `ArticleTriage` context, while summary and briefing prompts had already moved to neutral business-signal detection. The context loader also degraded to empty context when files were missing, which would allow paid triage calls without the scoring policy.
Change: Updated `article_triage.toml` to neutral AI-focused business-signal selection guidance, added and activated `TRIAGE_PROMPT_V4`, shortened the Rust prompt so it owns only the invariant frame and JSON contract, made `article_triage.toml` a required prompt context, preserved successfully loaded sibling contexts when triage context loading fails, and kept triage metadata unready while the required context is unavailable.
Refs: contexts/article_triage.toml, crates/harvester_engine/src/llm/prompts/triage.rs, crates/harvester_engine/src/llm/prompts/mod.rs, crates/harvester_io/src/effect_runner/dispatch.rs, crates/harvester_core/src/update/mod.rs

## 2026-04-24 - Reuse shared article-summary preview formatter
Type: Bug Fix
Context: Selected article summaries in the right pane duplicated markdown formatting and rendered `Key Points` as bold body text instead of the shared section heading, making the summary hierarchy flatter.
Change: Routed `AppState::build_right_pane_view` through `preview::format_summary_for_preview` and added a regression assertion for the `## Key Points` heading.
Lessons Learned: Keeping preview markdown in one formatter prevents subtle UI drift between summary display paths.
Prevention: Prefer shared pure preview formatters whenever view builders expose markdown for renderer consumption.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs

## 2026-04-24 - Align wrapped markdown list text in Rich Edit previews
Type: Bug Fix
Context: Markdown bullets in summary and briefing previews could wrap back toward the marker column because the RTF renderer emitted a hanging indent without an explicit text tab stop.
Change: Added an explicit list text tab stop, widened the hanging indent so markers sit near the body margin, and covered unordered and loose ordered list RTF shapes with regression assertions.
Lessons Learned: Rich Edit needs the marker position and text tab stop specified together for stable wrapped list alignment.
Prevention: List rendering tests should assert paragraph geometry controls, not just marker text.
Refs: crates/harvester_app/src/platform/ui/markdown_to_rtf.rs

## 2026-04-25 - Add summary archive toggle
Type: Feature
Context: Archive exports were always full-article concatenations, which made downstream LLM analysis consume far more context than needed when cached article summaries were available.
Change: Added an archive dialog "Use summaries" checkbox plus full/summary token estimates. Summary mode emits flat records with `content: summary`, `content: full`, or `content: full-truncated`; legacy mode still preserves each article's original YAML frontmatter and body. Summary maps are built in the reducer from triage URL to content-hash linkage, and exporter/reducer URL lookup now shares `harvester_engine::archive_url_key`.
Lessons Learned: The archive format now intentionally has two header shapes, so consumers must accept both. The token estimate helper reads `JobState::tokens`, so pruned jobs and imported articles without jobs can underreport archive size.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_engine/src/export.rs, crates/harvester_app/src/platform/app.rs

## 2026-04-26 - Add summarize-only footer action
Type: Feature
Context: The reducer already had a summary-only workflow via `PrepareSummariesClicked`, but the desktop UI only exposed full briefing generation.
Change: Added a `Summarize` footer button between `Run Triage` and `Generate Briefing`, wired it to `PrepareSummariesClicked`, and guarded summary-only starts when AI is unavailable.
Refs: crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_core/src/update/briefing.rs

## 2026-04-26 - Bound summary entity extraction
Type: Bug Fix
Context: Article summary responses could fail validation when the model returned more than 15 companies, technologies, or products, even though the prompt did not state that limit.
Change: Added `SUMMARY_PROMPT_V6` with explicit per-category entity limits, activated it for summary cache keys, and changed summary validation to accept up to 100 raw entity items before deduplicating and clamping stored entity arrays to 15 items.
Refs: crates/harvester_engine/src/llm/prompts/summary.rs, crates/harvester_engine/src/llm/prompts/mod.rs, crates/harvester_engine/src/llm/validation.rs

## 2026-04-26 - Extract bottom button UI group
Type: Refactor
Context: Footer action button metadata and behavior were spread across creation, layout, theme, render, and event routing files.
Change: Added `ui/groups/bottom_buttons.rs` to own Harvester bottom-button descriptors, creation commands, layout rules, initial styles, dynamic enablement, and click routing without changing CommanDuctUI.
Lessons Learned: Group Harvester UI regions in the app adapter while keeping generic infrastructure generic.
Refs: crates/harvester_app/src/platform/ui/groups/bottom_buttons.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/app.rs

## 2026-04-26 - Extract Prompt Lab action control group
Type: Refactor
Context: Prompt Lab action controls repeated static UI facts across creation, theme, event routing, and render-state code.
Change: Added `ui/groups/prompt_lab_actions.rs` to own action descriptors, creation, initial styles, click/toggle routing, and dynamic enabled/checked rendering without changing CommanDuctUI.
Lessons Learned: Action groups work best when descriptors hold static UI facts and dynamic render logic stays explicit.
Refs: crates/harvester_app/src/platform/ui/groups/prompt_lab_actions.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/theme.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/render.rs

## 2026-04-26 - Extract Prompt Lab section toggle group
Type: Refactor
Context: `docs/plans/Plan.PromptLabSectionTogglesGroup.md` called for moving the four Prompt Lab section expand/collapse checkbox descriptors out of scattered init/theme/routing/render sites.
Change: Added `ui/groups/prompt_lab_sections.rs` to own section checkbox metadata, creation, style application, toggle routing, and checked-state render caching while leaving layout-rule recomputation state in the layout renderer.
Refs: crates/harvester_app/src/platform/ui/groups/prompt_lab_sections.rs, crates/harvester_app/src/platform/ui/render_tests.rs::prompt_lab_section_checkbox_states_reflect_view_state

## 2026-04-27 - Triage Results rows now collapse to a single line
Type: Bug Fix
Context: Screenshot review showed the Triage Results list spending a full second line on tag counts that were not helping scan speed, so the pane fit fewer articles per viewport than necessary.
Change: Stopped emitting tag-count metadata for Triage Results rows, then replaced the initial `CommanDuctUI` metadata-based compact-row heuristic with an explicit generic `SetListBoxRowDensity` contract so Harvester requests compact rows directly. Added regression coverage for both the Harvester command emission and the toolkit density-to-height mapping.
Refs: crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_tests.rs, src/CommanDuctUI/src/types.rs, src/CommanDuctUI/src/controls/listbox_handler.rs

## 2026-04-28 - Token meter follows summary archive size
Type: Bug Fix
Context: The archive dialog defaulted to `Use summaries` and showed a lower summary archive estimate, but the main-window token meter still summed full article tokens.
Change: Added cached summary token counts to job row view data and changed the header token meter to prefer summary tokens with full article tokens as fallback. Summary lookup now uses pre-triage article hashes as well as completed triage hashes, so restored startup jobs do not require rerunning triage before the meter updates. Also replaced a CommanDuctUI hover sentinel with `std::ptr::dangling_mut()` so strict clippy checks pass.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/pre_triage_filter.rs, crates/harvester_app/src/platform/ui/render_controls.rs, src/CommanDuctUI/src/controls/button_handler.rs

## 2026-04-29 - Stop footer button margin order
Type: Bug Fix
Context: During `Poll Sources`, `Stop / Finish` rendered as a short strip because its footer descriptor put left/right spacing in `LayoutRule`'s top/bottom margin slots.
Change: Corrected the Stop button descriptor to use `(top, right, bottom, left)` margin order, named the shared vertical footer-button margin, and tightened the footer alignment test to assert that source of truth.
Refs: crates/harvester_app/src/platform/ui/groups/bottom_buttons.rs, crates/harvester_app/src/platform/ui/layout/tests.rs

## 2026-05-08 - Add local OpenAI provider kit crate
Type: Refactor
Context: Reusable OpenAI client code lived inside `harvester_engine`, which made it hard to reuse from other Rust projects without taking Harvester-specific orchestration, prompt, pricing, replay, and UI dependencies.
Change: Added `crates/openai_provider_kit` as a workspace crate owning the LLM request/response/error types, provider trait, OpenAI provider, test-support mocks, and OpenAI protocol tests. Harvester now depends on that crate and keeps its old `llm::{types,provider,providers,mock_provider}` paths as compatibility re-export shims.
Refs: crates/openai_provider_kit, crates/harvester_engine/src/llm/types.rs, crates/harvester_engine/src/llm/provider.rs, crates/harvester_engine/src/llm/providers/openai.rs, crates/harvester_engine/src/llm/mock_provider.rs

## 2026-05-08 - Prepare OpenAI provider kit for repository split
Type: Implementation
Context: The local OpenAI provider kit needs enough standalone package metadata and documentation to be split into `rs-openai-provider-kit` without carrying Harvester-specific instructions.
Change: Added crate README, changelog, MIT license, simple chat example, publication metadata, and a future GitHub Actions CI workflow under the crate subtree.
Refs: crates/openai_provider_kit/README.md, crates/openai_provider_kit/CHANGELOG.md, crates/openai_provider_kit/examples/simple_chat.rs, crates/openai_provider_kit/.github/workflows/ci.yml

## 2026-05-10 - Power & energy thread in triage/summary/briefing contexts
Type: Decision
Context: Corpus research surfaced AI power supply as the binding constraint of the build-out (Goldman ~10 GW/yr US shortfall through 2028; ERCOT 175 GW of requests vs 24 GW realistic; AWS already foregoing revenue per Jassy). GW-level commitments (Anthropic-AWS 5 GW, Broadcom ~10 GW across 6 customers, AMD 6 GW each to OpenAI/Meta) are now first-class commercial obligations comparable to dollar contracts, but the existing prompts only mentioned "power" inside generic supply-constraint language so power-specific signals were not consistently lifted or tagged for longitudinal tracking.
Change: Bumped `contexts/article_triage.toml` to v3 with an explicit POWER & ENERGY ADMISSION block (GW commitments, supply-gap forecasts, hyperscaler-as-utility moves, behind-the-meter, stranded-chip risk) and a stable sub-tag taxonomy (gigawatt-commitment, gas-turbine, smr-nuclear, nuclear-restart, fuel-cell, behind-the-meter, off-grid-datacenter, ppa-deal, interconnection-queue, hyperscaler-utility, power-equipment-oem, stranded-capacity-risk, ercot, virginia-grid). Bumped `contexts/article_summary.toml` to v3 with a power-posture signal, a power-capacity business question, and an entity-normalization watchlist for utility/OEM canonical names (GE Vernova, Bloom Energy, Constellation, Vistra, Talen, Brookfield Renewable, NuScale, BWX Technologies, Cameco, TerraPower, Intersect Power, Pacifico, ERCOT, Diamondback, etc.). Bumped `contexts/aggregate_briefing.toml` to v3 with a power story type and a "bottleneck tracing" editorial priority. Frozen prompt versions (TRIAGE_PROMPT_V4, SUMMARY_PROMPT_V6) are unchanged; they pick up the revised context via `{{context}}` automatically.
Refs: contexts/article_triage.toml, contexts/article_summary.toml, contexts/aggregate_briefing.toml

## 2026-05-10 - Watchlist Brave sources for tracked companies
Type: Decision
Context: 56 tracked companies (mirrored from a separate watchlist project) rarely surfaced in the existing broad Brave queries because high-volume topics consumed all result slots. Per-source `count` is a hard quota, so a single mega-OR query would let frequent names crowd out rare ones (Fermi America, Project Prometheus, Sophia Space, Ineffable Intelligence, etc.) — defeating the watchlist's purpose.
Change: Added 10 grouped `BraveNews` entries (`brave-watch-*`) to `sources.ron`, partitioning the 56 names by theme and frequency tier so rare names compete only against peers of similar signal density. Each group gets `count: 10`; rare-tier and space groups use `freshness: pw`, active groups use `pd`. Generic-name companies are disambiguated inline (`Lambda Labs`, `Saab AB`, `Kratos Defense`, `Cohere AI`, `Quadric.io`, `Starcloud`). `sources.ron` is gitignored as user-local config; the spec and plan are the durable artifacts.
Refs: docs/plans/2026-05-10-brave-watchlist-search-design.md, docs/plans/2026-05-10-brave-watchlist-search-plan.md

## 2026-05-10 - Surface LLM session quota
Type: Feature
Context: Prompt context changes can invalidate triage and summary caches, causing the internal LLM call cap to be consumed before follow-on AI workflows start.
Change: Added core LLM quota state/view helpers, propagated authoritative worker usage snapshots through `LlmEvent::UsageUpdated`, configured quota limits at app startup, rendered an always-visible footer LLM call meter, and prepended Poll Stats quota-risk warnings from latest emitted URL counts.
Lessons Learned: Keep quota totals authoritative from the enforcing worker; per-model metadata usage remains a separate rendering breakdown.
Refs: crates/harvester_core/src/llm_quota_view.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_io/src/effect_helpers.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_core/src/poll_stats_fmt.rs

## 2026-05-10 - Harvester batch refresh-stale-summaries stdout progress
Type: Implementation
Context: `harvester_batch --refresh-stale-summaries-limit N` gave no interactive progress feedback, so operators had to tail `engine.log` while refreshes were running.
Change: Added `crates/harvester_batch/src/progress.rs` with a TTY-gated `ProgressReporter`, then wired it additively into `run_refresh_stale_summaries_mode`. Interactive runs now show startup fields, a rewriting status line, sticky failure rows, and a final report-path summary; redirected scheduled runs remain silent.
Refs: crates/harvester_batch/src/progress.rs, crates/harvester_batch/src/runner.rs, docs/plans/Plan.HarvesterBatchRefreshProgress.md

## 2026-05-13 - Raise default LLM session call quota
Type: Change
Context: The default internal LLM session call cap was too low for current poll and AI workflow volume.
Change: Increased `LlmQuotas::default().max_calls_per_session` from 100 to 150 and added a contract test for the new default.
Refs: crates/harvester_engine/src/llm/quota.rs, crates/harvester_engine/tests/llm_quota.rs

## 2026-05-15 - Jobs tab quick-search core contract
Type: Implementation
Context: The Jobs tab search needs one reducer-owned query and one derived visibility contract so header counts, rendered rows, and keyboard first-match behavior cannot drift.
Change: Added `jobs_search_query` to core UI state, reducer messages for query changes/clear/focus, and `LeftPaneView` fields for the filtered job IDs, first visible job, and selected-job visibility. The view builder now scopes jobs once, applies the search predicate to that scoped slice, and leaves `view.jobs` unfiltered for preview/right-pane consumers.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_core/src/update/tests/ui_state_tests.rs, crates/harvester_core/src/state/tests.rs

## 2026-05-16 - Jobs tab quick-search render contract
Type: Implementation
Context: After core started deriving the Jobs tab visible set, app render needed to consume that contract instead of re-deriving Jobs visibility from raw rows.
Change: Changed Jobs list rendering to follow `LeftPaneView::visible_jobs_after_filter`, kept non-Jobs tabs on their existing scope-specific filtering, and added render-state text sync for the future Jobs search input without emitting an initial empty command before the control exists.
Refs: crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_tests.rs

## 2026-05-16 - Jobs tab quick-search keyboard focus contract
Type: Implementation
Context: Quick search needs keyboard ownership across the platform boundary: Ctrl+F should focus the search input, Esc should clear and return to the list, and Enter should move to the first visible job when the current selection is filtered out.
Change: Added CommanDuctUI edit-key and focus commands, created the Jobs search input with layout/theme coverage, wired the Harvester File/Find accelerator and Jobs search key handling through reducer messages, and queued focus commands after state/render processing so they observe the derived Jobs visibility view.
Refs: src/CommanDuctUI/src/types.rs, src/CommanDuctUI/src/window_common.rs, src/CommanDuctUI/src/command_executor.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/rules.rs

## 2026-05-18 - Poll pipeline footer progress
Type: Implementation
Context: The footer progress bar went idle after source scanning even when poll-spawned article downloads and candidate refresh work were still active, and summary counts were duplicated in the main status label.
Change: Added reducer-owned poll pipeline job tracking, centralized operation progress selection for view and layout, moved summary/triage counts exclusively to the operation progress area, renamed background candidate refresh labels, and replaced triage-result sorting suppression with an explicit view-model boolean.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/ui/render_list_box.rs, docs/plans/Plan.PollPipelineAndSummaryProgressUx.md

## 2026-05-23 - Parallel article loading and warning hygiene
Type: Implementation
Context: Polling refreshes repeatedly scanned thousands of archived markdown files and logged expected web failures as warnings, making `engine.log` noisy.
Change: Parallelized article scan/content-prep work while preserving deterministic package ordering and serialized progress callbacks. Downgraded expected fetch failures and extraction retention fallback logs so WARN is reserved for actionable job/source problems.
Refs: crates/harvester_engine/src/briefing.rs, crates/harvester_engine/src/fetch.rs, crates/harvester_engine/src/content_extraction/pipeline.rs, crates/harvester_io/src/effect_runner/mod.rs

## 2026-05-23 - Batch summary concurrency default
Type: Implementation
Context: Summary refresh and batch poll workflows needed more default LLM parallelism for article summaries.
Change: Doubled the `harvester_batch --llm-concurrency` default from 6 to 12 and raised the launcher/CLI clamp to 12 so the default is effective.
Refs: crates/harvester_batch/src/cli.rs, scripts/harvester_launcher/Data.psm1, scripts/harvester_launcher/Effects.psm1
## 2026-05-25 - Signal candidate contract foundation
Type: Implementation
Context: Phase 1 of `Plan.SignalCandidateScoring.md` needed the type-level and prompt-contract pieces before reducer or UI orchestration can safely call the new stage.
Change: Added `PromptId::ArticleSignalCandidate`, the v1 prompt/context contract, DTO validation, model fallback to summary/default, chained cache-key primitives, on-disk cache/override boundary DTOs, and pure `SignalCandidateSelection::compute` tests.
Refs: crates/harvester_engine/src/llm/prompts/article_signal_candidate.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/signal_candidate_cache.rs, crates/harvester_io/src/signal_candidate_cache_store.rs

## 2026-05-25 - Signal candidate reducer orchestration
Type: Implementation
Context: Phase 2 of `Plan.SignalCandidateScoring.md` needed reducer-owned session, startup hydration, persistence wiring, and review cleanup so signal scoring can run without ad hoc UI or batch logic.
Change: Added signal-candidate session/cache/override state to `AppState`, routed `LlmCompleted` signal-candidate results through a dedicated reducer, re-enqueued eligible articles after summary hydration, persisted cache and override stores through `EffectRunner`, and loaded both stores during app and batch startup. Review fixes keep signal input snapshots only for live LLM requests, zero token counts on signal cache reuse, add O(1) signal request-id lookup, parse RFC3339 timestamps when choosing the latest summary cache key, and cover these paths with regression tests.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/update/signal_candidate.rs, crates/harvester_core/src/update/llm_completed.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/update/tests/signal_candidate_tests.rs, crates/harvester_io/src/effect_runner/dispatch.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_batch/src/runner.rs

## 2026-05-26 - Signal candidate archive integration
Type: Implementation
Context: Phase 3 of `Plan.SignalCandidateScoring.md` needed the archive dialog to export either the full triage corpus or a pinned signal-candidate snapshot without drifting when background scoring continues.
Change: Added `SignalCandidateArchiveSelection` and dialog-default logic, pinned the candidate snapshot at archive-open time, threaded the new dialog fields through `Effect`, `Msg`, the reducer, and the app bridge, and cleared manual signal-candidate overrides at archive checkpoint after persisting the empty set. Review follow-up made the success notice informational, logged full-corpus fingerprints before candidate substitution, honored explicitly enabled empty candidate exports, skipped no-op override persistence, and made the snapshot fingerprint include selected candidate result content.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/update/tests/archive_tests.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_io/src/effect_runner/dispatch.rs

## 2026-05-26 - Signal candidate results sub-mode UI
Type: Implementation
Context: Phase 4 of `Plan.SignalCandidateScoring.md` needed a dedicated results sub-mode so triage rows and scored signal candidates can share the same tab without mixing their layouts or preview behavior.
Change: Added `ResultsSubMode` to core state and reducer messages, built signal-candidate rows and preview view-models from reducer-owned session state, added the results sub-tab and preview panel controls to the app UI, switched the job tree markers and list rendering to respect the active results sub-mode, and updated the layout/render plumbing so the signal preview panel expands and collapses cleanly. Review follow-up compacted non-completed signal-candidate URLs correctly, simplified duplicate-cluster preview ordering, and replaced the linear job lookup with an indexed map while keeping the same UI behavior.
Refs: crates/harvester_core/src/tabs.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/rules.rs, crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_preview.rs

## 2026-05-26 - Batch signal-candidate settings
Type: Implementation
Context: Added batch-side overrides for signal-candidate selection so the CLI can tune the archive export set without changing reducer defaults.
Change: Added `--signal-candidate-threshold` and `--signal-candidate-cap` to `harvester_batch`, threaded both through batch startup defaults, and surfaced them in `Start-HarvesterBatch.ps1` for the direct refresh path.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/main.rs, scripts/Start-HarvesterBatch.ps1, cli::tests::signal_candidate_threshold_parses, runner::tests::apply_signal_candidate_selection_settings_uses_defaults_and_overrides

## 2026-05-26 - Owner-drawn listbox startup repaint
Type: Bug Fix
Context: Harvester startup could show an empty Jobs list even though the status bar reported restored jobs and the selected scope was active.
Change: Fixed the Results sub-mode row creation parent so it matches the layout parent under `PANEL_JOBS`; the previous mismatch caused the Win32 deferred-position batch for Jobs children to leave the header, search input, and owner-drawn listbox at their create-time `10x10` rectangles. Applied the dark `PanelBackground` style to the Results sub-mode row so the now-visible container does not paint white. Added regressions for restored checkpoint-visible jobs, creation/layout parent consistency, and dark panel styling.
Lessons Learned: A correct state/view model can still present as empty when a control is created under a different parent than its layout rule, because one mismatched HWND can prevent a deferred layout batch from moving sibling controls.
Prevention: When adding nested controls, test that creation parent and layout parent match for controls participating in the same docked region.
Refs: crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/theme.rs, crates/harvester_app/src/platform/ui/layout/tests.rs, crates/harvester_core/src/state/tests.rs, results_submode_row_creation_parent_matches_layout_parent, all_tab_panels_receive_panel_background_dark_theme_style, restored_jobs_after_checkpoint_remain_visible_in_jobs_tab

## 2026-05-27 - Signal-candidate cache keyed by dated model variant
Type: Bug Fix
Context: After three Summarize restarts a 111-article corpus still failed to complete; each session exhausted the 150-call LLM quota even though the `.signal_candidate_cache.ron` already held 132 entries on startup. Investigation showed only 2 cache hits for ~100 enqueued URLs and that every stored entry's `model_id` was the dated provider variant (`gpt-5.4-mini-2026-03-17`), while `try_enqueue` looked up using the canonical alias (`gpt-5.4-mini`) — so the cache was effectively write-only across sessions.
Change: `SignalCandidateInputSnapshot` now owns `prompt_version` and `model_id`, populated from `active_version_for`/`effective_model_for` inside `build_input_snapshot`. Both `try_enqueue` and `persist_signal_candidate_result` derive the cache key exclusively from the snapshot, so the lookup key and the store key cannot drift. The completion handler now only consults the provider-returned `prompt_version`/`model_id` to log a `[signal-cache] completion metadata differs by model variant ...` line (compatible variant) or a warn-level mismatch — mirroring the existing summary-cache pattern. Added a regression test that completes a signal-candidate run with a dated variant, hydrates a fresh state with the persisted cache, and asserts zero new `RequestLlmCompletion` effects.
Lessons Learned: Provider responses echo back a dated model variant string, but Harvester's caches are keyed by the canonical alias. Any cache that includes `model_id` in its key must capture the canonical value at request-enqueue time and reuse it at store time; never write store-side keys from `LlmResultKind::Success.model_id` directly. The summary cache already solved this via run-frozen metadata; the signal-candidate cache missed the pattern.
Prevention: Cache snapshots for LLM-backed work should be self-describing — they own every field in their cache key, including prompt version and canonical model id. Use provider-returned metadata only for diagnostic logging, never for key construction.
Refs: crates/harvester_core/src/update/signal_candidate.rs, crates/harvester_core/src/update/tests/signal_candidate_tests.rs::signal_candidate_persisted_with_dated_model_variant_is_cache_hit_after_reload

## 2026-05-30 - Removed signal-candidate hard cap; updated dialog copy
Type: Implementation
Context: The hard count cap on archive candidate selection was an artificial ceiling that conflicted with the stated goal of threshold + dedup selection. The `--signal-candidate-cap` batch flag and its associated state were also vestigial. Dialog copy in app.rs still described the old "after dedup + cap" behavior after the cap was removed.
Change: Removed `DEFAULT_SELECTION_CAP`, the `cap` field from `SelectionPolicy` and `SignalCandidateArchiveSelection`, the `signal_candidate_cap` state field with its getter/setter, and the `reps.truncate(policy.cap)` call from `compute`. Removed `--signal-candidate-cap` from the batch CLI and `$SignalCandidateCap` from `Start-HarvesterBatch.ps1`. Updated the dialog notice string in `app.rs` from "after dedup + cap" to "threshold + dedup". The regression test `selection_keeps_all_clusters_without_cap` locks the no-truncation invariant.
Refs: crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/main.rs, scripts/Start-HarvesterBatch.ps1, crates/harvester_app/src/platform/app.rs, selection_keeps_all_clusters_without_cap

## 2026-05-30 - Signal-candidate outcome view model
Type: Implementation
Context: The Results -> Signals list previously showed scored signal candidates without indicating whether each article would enter the archive, be cut by deduplication, fall below threshold, or be excluded by a manual override. That made the archive selection hard to audit from the view model alone.
Change: Added `SignalCandidateOutcome` to the public core view model and classified completed rows as `Selected`, `Deduplicated`, `BelowThreshold`, or `Excluded` using the same threshold, dedup, active prompt-version override policy as archive selection. Deduplicated rows carry the kept representative gist, in-progress and failed rows keep `outcome: None`, and signal rows now sort by outcome before score and URL. Regression tests cover selected/dedup/below-threshold classification, exclusion classification, kept-gist propagation, and selected -> dedup -> below-threshold ordering.
Refs: crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs, crates/harvester_core/src/lib.rs, outcome_classifies_selected_dedup_and_below_threshold, outcome_marks_excluded_clusters, rows_order_selected_then_dedup_then_below_threshold

## 2026-05-31 - Split core `AppState` accessors into sibling state modules
Type: Implementation
Context: `crates/harvester_core/src/state/mod.rs` had accumulated large accessor clusters for LLM bookkeeping, prompt context and prompt-lab state, AI availability, and signal-candidate cache/session access.
Change: Moved those clusters into `state/llm.rs`, `state/prompt.rs`, `state/ai_availability.rs`, and `state/signal_candidate_access.rs` as separate inherent `impl AppState` blocks. Kept `mod.rs` focused on definitions and left the later source-poll/UI folds for their own phases.
Lessons Learned: When a module split crosses child-module boundaries, the first build usually exposes duplicate method definitions before it exposes visibility issues. Move the methods and delete the original copies in the same change, then rerun the full build/test/lint gate before continuing.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/llm.rs, crates/harvester_core/src/state/prompt.rs, crates/harvester_core/src/state/ai_availability.rs, crates/harvester_core/src/state/signal_candidate_access.rs

## 2026-05-30 - Signal-candidate header outcome totals
Type: Implementation
Context: The Results -> Signals header still summarized the list as a raw candidate count, which did not explain the selection split or prove that the label ignored `JobListScope`.
Change: Added a private `SignalOutcomeCounts` tally in `state/view_builder.rs`, threaded the corpus-wide outcome counts into the left-pane header builder, and changed the Signals label to report `Selected`, `Dup`, `Low`, and optional `Excl` totals from the whole corpus. Added a regression test that compares `JobListScope::All` with `SinceCheckpoint` and asserts the header label stays identical.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs, signals_header_reports_whole_corpus_outcome_counts

## 2026-05-30 - Locked disabled listbox row selection
Type: Implementation
Context: CommanDuctUI's owner-drawn list box needed an explicit contract that muted rows remain reachable by click and keyboard navigation, so hosts can de-emphasize rows without making them uninspectable.
Change: Extracted the pure `next_navigation_index` helper from `listbox_handler.rs` and added contract tests that cover click-hit disabled rows and keyboard navigation landing on disabled rows. Documented `ListBoxItemDescriptor::enabled` as selectable-when-disabled behavior rather than a hard interaction gate.
Refs: src/CommanDuctUI/src/controls/listbox_handler.rs, src/CommanDuctUI/src/types.rs, disabled_rows_remain_hit_testable_for_selection, keyboard_navigation_lands_on_disabled_rows

## 2026-05-30 - Removed obsolete results sub-mode row
Type: Bug Fix
Context: The Results tab showed a blank, misrendered strip under the header because the triage/signal sub-mode tab bar had a container row but no matching layout rule. The control was no longer needed for the current UI flow.
Change: Removed the `PANEL_RESULTS_SUBMODE_ROW` container and `TAB_BAR_RESULTS_SUBMODE` control from startup creation, layout rules, render-time tab selection, and dark-theme registration. The Results list now renders directly under the header without a dead intermediate row.
Lessons Learned: A visually empty docked region is often a missing layout rule rather than a paint bug. If a control is not functionally needed, remove the whole creation/layout/render path instead of leaving an orphaned container behind.
Refs: crates/harvester_app/src/platform/ui/constants.rs, crates/harvester_app/src/platform/ui/layout/init.rs, crates/harvester_app/src/platform/ui/layout/rules.rs, crates/harvester_app/src/platform/ui/layout/theme.rs, crates/harvester_app/src/platform/ui/layout/tests.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_app/src/platform/app.rs

## 2026-05-30 - Removed results sub-mode state
Type: Cleanup
Context: After removing the Results sub-mode selector from the UI, the core still carried a hidden `ResultsSubMode` state path that could no longer be reached by normal app interaction.
Change: Removed `ResultsSubMode`, `Msg::SetResultsSubMode`, the `results_sub_mode` state/view-model field, and the reducer/render/list-box branches that switched between triage and signal Results modes. Results now always uses the triage-results header, ordering, and row marker behavior. Deleted tests that only covered the removed hidden mode.
Lessons Learned: UI removal should be followed by a state/API sweep; otherwise unreachable modes remain as maintenance debt and can mislead future feature work.
Refs: crates/harvester_core/src/tabs.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/mod.rs, crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/ui/render_list_box.rs

## 2026-05-30 - Restored Results badges on triage completion
Type: Bug Fix
Context: The Results tab still needed a manual Summarize click before ARCH/DUP/LOW badges appeared, even when summary and signal-candidate caches were already restored from disk.
Change: Added cache-backed summary lookup to the core view path, then wired `try_enqueue` into both triage-completion and triage cache-hit handling so signal-candidate scoring is triggered as soon as triage settles, regardless of whether the triage result came from cache. Added targeted logs around the triage cache-hit branch and signal dispatch so `engine.log` now shows whether summary data was available when triage completed and whether signal enqueue ran.
Lessons Learned: Downstream stages that depend on a completed upstream session must be re-evaluated at the completion transition, not only during cache hydration. Otherwise cache order can hide the real cause of missing UI state.
Prevention: Keep logs at the upstream completion boundary and the downstream enqueue boundary, and assert the cache-only startup path in tests.
Refs: crates/harvester_core/src/update/llm_completed.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/signal_candidate.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/tests/signal_candidate_tests.rs

## 2026-05-31 - Split `platform/app.rs` into sibling modules
Type: Implementation
Context: `crates/harvester_app/src/platform/app.rs` had grown into a large platform-entry file that mixed startup orchestration, archive-dialog construction, and UI-state provisioning with the entrypoint and event handling code.
Change: Moved the startup cluster into `crates/harvester_app/src/platform/app/startup.rs`, the archive-dialog helpers into `crates/harvester_app/src/platform/app/archive_dialog.rs`, and the UI state provider into `crates/harvester_app/src/platform/app/ui_state.rs`. Updated `app.rs` to import those helpers explicitly, widened `SharedState.state` to `pub(super)` for the sibling UI-state module, and added the extracted startup/UI-state imports to `app/tests.rs`.
Lessons Learned: When a child test module depends on helpers that move to sibling modules, `use super::*;` is no longer enough. The imported tests need explicit sibling-module `use` lines, and the parent needs to own only the shared data and entrypoint glue.
Refs: crates/harvester_app/src/platform/app.rs, crates/harvester_app/src/platform/app/startup.rs, crates/harvester_app/src/platform/app/archive_dialog.rs, crates/harvester_app/src/platform/app/ui_state.rs, crates/harvester_app/src/platform/app/tests.rs

## 2026-05-31 - Continued `state/mod.rs` split-through of accessor clusters
Type: Implementation
Context: `crates/harvester_core/src/state/mod.rs` still carried several accessor clusters that were better owned by sibling modules, but the move had to preserve test-only parent imports for `state/tests.rs`.
Change: Split phases 6 through 10 into `state/pre_triage_access.rs`, `state/source_poll.rs`, `state/batch.rs`, `state/job_access.rs`, and `state/ingest.rs`. Kept the parent module as the namespace hub for helpers still needed by sibling modules and tests, including `preview`, `PreviewContentKind`, `JobFilterStatus`, `IndirectLink`, `OperationProgress`, `PreviewQuality`, and the shared link-formatting helpers.
Lessons Learned: When sibling modules consume items through `super::*`, the parent import list becomes part of the test contract. If a helper is still needed by tests or a sibling `impl`, keep it in the parent namespace even if `mod.rs` no longer uses it directly.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/state/ingest.rs, crates/harvester_core/src/state/job_access.rs, crates/harvester_core/src/state/pre_triage_access.rs, crates/harvester_core/src/state/source_poll.rs

## 2026-05-31 - Folded state UI accessors into `ui_state.rs`
Type: Implementation
Context: The final accessor cluster in `state/mod.rs` still mixed UI/session/input behavior into the module root after the earlier state split phases.
Change: Moved `AppState`'s dirty/session/input/layout/tab/trend accessors into the existing `crates/harvester_core/src/state/ui_state.rs` sibling module and removed the duplicate block from `mod.rs`.
Refs: crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/ui_state.rs, cargo test -p harvester_core

## 2026-06-02 - Added shared archive selection accessors
Type: Implementation
Context: The archive dialog snapshot builder was re-deriving the signal-candidate selection inline, which made the archive export list and future briefing consumer easy to drift apart.
Change: Added `ArchiveSelectionSource` and `ArchiveFinalSelection`, extracted `AppState::signal_candidate_selection()` and `AppState::archive_final_selection()` in `state/signal_candidate_access.rs`, and routed the archive snapshot builder through the shared selection compute. Added archive tests covering threshold/order and the three archive-final-selection outcomes.
Refs: crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/signal_candidate_access.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/update/tests/archive_tests.rs, crates/harvester_core/src/lib.rs

## 2026-06-03 - Added briefing readiness accessors and summary-failure lookup
Type: Implementation
Context: Phase 2 of the briefing/archive alignment needed pure readiness predicates so later briefing entry points can gate on settled corpus state instead of recomputing ad hoc checks.
Change: Added `BriefingSession::summary_failed_for_url()`, `AppState::summaries_can_start()`, and `AppState::briefing_generate_readiness()` with a shared `BriefingGenerateReadiness` return type re-exported from `state/mod.rs`. Added regression tests for the empty, summary-not-settled, signal-scoring-in-progress, and failed-summary-ready branches, plus the briefing-session failure lookup itself.
Refs: crates/harvester_core/src/briefing.rs, crates/harvester_core/src/state/mod.rs, crates/harvester_core/src/state/signal_candidate_access.rs, crates/harvester_core/src/update/tests/archive_tests.rs

## 2026-06-03 - Rewired briefing entry points to use archive-final selection
Type: Implementation
Context: Phase 3 of the briefing/archive alignment had to switch the GUI entry points from the old prereq triage loop to the shared archive-final selector without breaking the remaining legacy tests.
Change: Replaced the briefing entry-point prereq path with a shared direct-load helper that arms orchestration, starts the summary cache run, enters `LoadingArticles`, and emits `LoadArticlesForBriefing` from `archive_final_selection()`. `PrepareSummariesClicked` now loads the archive corpus directly with skip-aggregate set, `GenerateBriefingClicked` fails defensively when readiness is unmet, and the shared test fixtures now derive cache keys from the live state so cache-hit regressions stay honest.
Lessons Learned: Cache-hit tests need to build their keys from the live reducer state, not from duplicated literals. Once the entry point changes, any helper that used to "accidentally" line up with request IDs or prompt metadata needs to be rewritten around state-derived values.
Refs: crates/harvester_core/src/update/briefing.rs, crates/harvester_core/src/update/tests/support.rs, crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/briefing_history_tests.rs, crates/harvester_core/src/update/tests/signal_candidate_tests.rs, crates/harvester_core/src/update/tests/triage_tests.rs

## 2026-06-03 - Split briefing button enablement by workflow stage
Type: Implementation
Context: Phase 4 of the briefing/archive alignment needed the GUI to gate Generate and Summarize independently instead of reusing one briefing-ready flag for both buttons.
Change: Replaced `AppViewModel::briefing_can_start` with `briefing_generate_enabled` and `summaries_can_start`, composed them in `state/view_builder.rs` from the corpus-readiness predicates plus the existing session and AI gates, and rewired the footer buttons so Generate Briefing follows the settled-archive readiness while Summarize follows the base-corpus readiness. Added reducer-level and render-level regression tests covering the disabled and enabled states, the active-briefing guard, and AI-unavailable behavior.
Refs: crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/ui_state.rs, crates/harvester_core/src/update/tests/ui_state_tests.rs, crates/harvester_core/tests/triage_orchestration.rs, crates/harvester_app/src/platform/ui/groups/bottom_buttons.rs, crates/harvester_app/src/platform/ui/render_tests.rs

## 2026-06-03 - Removed the briefing prereq/self-triage pipeline
Type: Cleanup
Context: Phase 5 of the briefing/archive alignment only needed to delete the dead prereq path left behind after the direct-load rewrite in Phase 3. The old prereq effect/message/handler chain was no longer reachable, but it still compiled and kept a now-empty orchestration request path alive.
Change: Removed `LoadArticlesForBriefingPrereq`, `BriefingPrereq*` messages, the prereq handler cluster, the triage-settlement hook, and the vestigial `requested`/`prereq_articles` orchestration state. Also removed `CorpusFingerprint`, `WaitingForTriage`, and the now-unused `briefing_orchestration_requested`/`clear_briefing_orchestration_request` wrappers, while preserving the live triage policy and skip-aggregate state used by batch flow and briefing entry points.
Lessons Learned: Once an entry point is rewired to clear its own orchestration request immediately, the older settlement callback can become unreachable even if the surrounding state still compiles. The last cleanup pass should be a dead-symbol sweep plus package-wide linting, not another behavior change.
Refs: crates/harvester_core/src/effect.rs, crates/harvester_core/src/msg.rs, crates/harvester_core/src/update/briefing.rs, crates/harvester_core/src/update/mod.rs, crates/harvester_core/src/update/triage.rs, crates/harvester_core/src/state/briefing_orchestration.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/signal_candidate_access.rs, crates/harvester_core/src/briefing.rs, crates/harvester_core/src/lib.rs, crates/harvester_io/src/effect_runner/dispatch.rs, crates/harvester_io/src/effect_runner/tests.rs, crates/harvester_batch/src/runner.rs, crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/update/tests/support.rs

## 2026-06-04 - Added one-phase AI cycle orchestration
Type: Implementation
Context: The repeated plan-review, implementation, staged-review, and plan-completion workflow was manual and easy to run inconsistently across models.
Change: Added `scripts/Invoke-PlanPhaseCycle.ps1` plus prompt templates and a structured review JSON schema under `scripts/prompts/`. The script runs one named phase through the Claude/Codex cycle, requires a clean start, stops on review-requested manual feedback, keeps review artifacts unstaged, stages the final plan, and prints a suggested commit message without committing.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/prompts/phase-cycle-review.schema.json, scripts/prompts/phase-cycle-elaborate-plan.md, scripts/prompts/phase-cycle-review-plan.md, scripts/prompts/phase-cycle-apply-plan-review.md, scripts/prompts/phase-cycle-implement-phase.md, scripts/prompts/phase-cycle-review-staged.md, scripts/prompts/phase-cycle-apply-staged-review.md, scripts/prompts/phase-cycle-complete-plan.md

## 2026-06-05 - Hardened phase-cycle orchestration feedback
Type: Implementation
Context: Code review of the phase-cycle script identified CLI integration assumptions, git diff robustness risks, and the need for structured status from non-review AI steps.
Change: Added CLI help preflight checks, separated git stdout from stderr for data-producing commands, forced `core.quotepath=false` in git calls, improved dirty-worktree recovery guidance, removed redundant artifact unstaging, and added structured step-result JSON artifacts for implementation, staged-review fix, and plan-completion steps.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/prompts/phase-cycle-step-result.schema.json, scripts/prompts/phase-cycle-implement-phase.md, scripts/prompts/phase-cycle-apply-staged-review.md, scripts/prompts/phase-cycle-complete-plan.md

## 2026-06-05 - Suppressed verifier noise in poll logs
Type: Bug Fix
Context: A Poll sources run showed `ERROR` records from `rustls_platform_verifier` for a Brave-discovered article whose certificate was not valid for the requested host, even though the fetcher correctly mapped the article fetch to a non-actionable network failure.
Change: Added a narrow logger target ignore for `rustls_platform_verifier` in the app logger and shared `engine_logging` initializers so fetch failures remain visible through Harvester's own mapped URL/context logs without raw verifier errors dominating `engine.log`.
Lessons Learned: Third-party crate log targets can bypass internal severity policy; logger filters should preserve Harvester-owned context while suppressing duplicate low-actionability detail.
Prevention: Keep external noisy targets filtered at logger initialization and rely on fetch/reducer failure mapping for user-facing diagnostics.
Refs: crates/harvester_app/src/platform/logging.rs, crates/engine_logging/src/lib.rs, engine.log

## 2026-06-05 - Phase cycle script prompt roots
Type: Bug Fix
Context: Running `scripts/Invoke-PlanPhaseCycle.ps1` from another Git repository made the script look for bundled prompt schemas under the target repository's `scripts/prompts` folder.
Change: Default prompt resources now resolve relative to the script directory while `-RepoRoot` still defaults to the caller's current repository.
Lessons Learned: Tooling scripts that operate on external repositories need separate concepts for target workspace paths and script-owned resource paths.
Prevention: Keep bundled templates and schemas anchored to `$PSScriptRoot`; only target artifacts such as plans and logs should default under `-RepoRoot`.
Refs: scripts/Invoke-PlanPhaseCycle.ps1

## 2026-06-05 - Phase cycle Codex write sandbox
Type: Bug Fix
Context: A Codex implementation step could edit files but failed every shell command with `windows sandbox: spawn setup refresh`, preventing cargo verification and git staging.
Change: Switched the Codex implementation and staged-review-fix phases from `workspace-write` to `danger-full-access`; plan review remains read-only.
Lessons Learned: On Windows, Codex filesystem writes and spawned shell commands can fail independently under `workspace-write`, so automation that requires `cargo` and `git add` needs a sandbox mode that can actually spawn commands.
Prevention: Keep write-phase sandboxing aligned with the script contract: if a step must verify and stage before reporting success, the selected sandbox must support shell command execution.
Refs: scripts/Invoke-PlanPhaseCycle.ps1

## 2026-06-05 - Preserve detailed phase plans in the six-step cycle
Type: Bug Fix
Context: The phase-cycle completion step compacted the selected phase before staging the final plan, so the committed implementation could lose the detailed reviewed plan that guided the code change. Keeping a separate completion step also added latency and model cost.
Change: Moved prior-phase compaction into the Step 1 preparation prompt, removed Step 7, moved commit-message generation into the Step 6 staged-review-fix JSON result, and staged the current detailed plan directly after Step 6.
Lessons Learned: Plan compaction timing is part of traceability; the implementation commit should include the reviewed detailed plan that the agent implemented from.
Prevention: Keep compaction in the next-cycle preparation step, and keep same-cycle completion limited to staging the detailed plan plus implementation.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/prompts/phase-cycle-elaborate-plan.md, scripts/prompts/phase-cycle-apply-staged-review.md, scripts/prompts/phase-cycle-step-result.schema.json

## 2026-06-05 - Require phase-cycle commit message field
Type: Bug Fix
Context: `Invoke-PlanPhaseCycle.ps1` failed before phase implementation because Codex rejected the step-result output schema. The schema had `additionalProperties: false` and a `suggested_commit_message` property, but the top-level `required` array did not include that property.
Change: Added `suggested_commit_message` to the required fields in `scripts/prompts/phase-cycle-step-result.schema.json` and clarified that phase-implementation prompts should emit an empty string when no commit message applies.
Lessons Learned: Structured-output schemas used with Codex must keep `properties` and `required` synchronized when additional properties are disabled; otherwise the API rejects the request before any agent work starts.
Prevention: When adding an optional-looking field to a strict output schema, make it required and encode absence as an empty string or nullable value according to the provider's supported schema contract.
Refs: scripts/prompts/phase-cycle-step-result.schema.json, scripts/prompts/phase-cycle-implement-phase.md

## 2026-06-06 - Phase cycle skips low-value AI handoffs
Type: Implementation
Context: Some phase-cycle handoffs were spending model calls on low-value no-op work: applying plan-review feedback when only low/nit notes existed, and running staged-review fixes when the review had no actionable findings beyond nits.
Change: Added structured review skip gates to `Invoke-PlanPhaseCycle.ps1`: Step 3 now skips when the plan review has no blocker/high/medium findings, while Step 6 skips when the staged review has no blocker/high/medium/low findings and writes a synthetic step-result artifact using the implementation commit message. The staged-review prompt now tells the reviewer not to run or request tests/formatting, assuming Step 4 handled verification.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/prompts/phase-cycle-review-staged.md

## 2026-06-07 - Phase cycle Codex plan review sandbox
Type: Bug Fix
Context: A Codex plan-review step in an external repository failed every shell command during read-only sandbox startup, so the review had to rely on supplied prompt text instead of repository inspection.
Change: Made the Codex plan-review sandbox configurable and defaulted it to `danger-full-access`; added a worktree-status guard that ignores only the generated review artifact and fails if plan review mutates any other tracked or untracked repository file.
Lessons Learned: On Windows, even read-only Codex sandboxing can fail before commands start; review-only behavior should be enforced by post-step invariants when the sandbox backend is unreliable.
Prevention: Keep review steps mutation-guarded when they use a sandbox mode broad enough to support shell command execution.
Refs: scripts/Invoke-PlanPhaseCycle.ps1

## 2026-06-07 - Phase cycle JSON extraction skips prose braces
Type: Bug Fix
Context: A Claude staged-review response started with prose that mentioned a Rust type snippet, `Turn { index: usize, assistant_response: String }`, before emitting valid review JSON. The phase-cycle parser's fallback sliced from the first `{` in the whole response to the last `}`, producing invalid JSON and aborting Step 5.
Change: Replaced the first-brace/last-brace fallback in `ConvertFrom-AgentJson` with a balanced-object scanner that tests each complete object candidate and returns the first valid JSON object.
Lessons Learned: Agent-output recovery code must treat arbitrary prose and code snippets as hostile to delimiter-based extraction; braces outside JSON are common in review explanations.
Prevention: Parse direct/fenced JSON first, then recover by scanning balanced object candidates instead of assuming the first brace belongs to the structured payload.
Refs: scripts/Invoke-PlanPhaseCycle.ps1

## 2026-06-09 - Triage badge column alignment with empty placeholder
Type: Bug Fix
Context: After running Triage, the colored signal-outcome badges (ARCH/DUP/LOW/EXCL) appeared only on resolved rows, causing the priority (P1-P5) column to shift left on unresolved rows. The user wanted a consistent empty column instead.
Change: In `build_list_box_item_with_signal_outcome`, when there is no signal outcome for a `TriageResults` row, an empty-text badge placeholder is now inserted at position 0 so the priority badge stays in column 1. In CommanDuctUI's `draw_badges`, empty-text badges skip pill rendering and act purely as column spacers.
Lessons Learned: When rendering table columns via index-positioned badges, every row must occupy every column slot regardless of whether a value exists — otherwise variable-length badge vectors cause horizontal drift.
Prevention: Always insert a placeholder (even empty) at fixed column positions when a value may be absent; lean on the rendering layer to skip invisible slots.
Refs: crates/harvester_app/src/platform/ui/render_list_box.rs, src/CommanDuctUI/src/controls/listbox_handler.rs

## 2026-06-09 - Phase cycle skip-planning resume path
Type: Implementation + Bug Fix
Context: `Invoke-PlanPhaseCycle.ps1` could stop before implementation when plan review required manual feedback, but rerunning always repeated the planning and plan-review steps. Early skip-mode testing also exposed brittle dirty-path matching across repositories and a git porcelain parsing bug caused by trimming leading status-column spaces.
Change: Added `-SkipPlanning` to jump directly to Step 4 using the current plan as-is, allowing only the target plan and generated cycle artifacts to be dirty and writing a synthetic skipped plan-review artifact for the Step 4 prompt. Normalized allowed paths and git status paths through one case-insensitive git-path key, reused that matching for unstaging allowed startup files, preserved leading whitespace in command output so `git status --porcelain=v1` remains parseable, and added `-Verbose` diagnostics plus `-PreflightOnly` for non-mutating start-condition checks.
Refs: scripts/Invoke-PlanPhaseCycle.ps1

## 2026-06-09 - Phase cycle multi-line, phase-aware commit message
Type: Implementation
Context: The cycle's final "Suggested git commit message" was a single subject line taken from the Step 6 staged-review-fix agent, so it described the applied review fixes (e.g. "Harden realtime voice relay diagnostics") rather than the phase, and never named the phase the commit belonged to.
Change: Added a required `commit_body` field to the step-result schema. The implement-phase and apply-staged-review prompts now ask for a `suggested_commit_message` subject that summarizes the whole staged change for the phase plus a short multi-line `commit_body` that names the phase. The script composes the two via a pure `Join-CommitMessage` helper (subject + blank line + body, falling back to subject-only when the body is empty), carries the body through `New-SkippedStagedReviewFixResult` on the Step-6-skipped path, and logs only the clean subject line while the full message is printed and stored in the step-result artifact.
Lessons Learned: A commit message authored by the last fix-focused agent inherits that agent's narrow framing; the deterministic context (phase name) is better supplied to the prompt and reused than inferred. The cycle script self-executes on load, so there is no clean dot-source seam for a Pester unit test yet.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/prompts/phase-cycle-step-result.schema.json, scripts/prompts/phase-cycle-implement-phase.md, scripts/prompts/phase-cycle-apply-staged-review.md

## 2026-06-13 - Large summary warning reduction
Type: Bug Fix
Context: A large summary run produced avoidable warnings when model outputs exceeded local prose-field limits by a small amount, and the default 250-call session quota could be exhausted before large runs completed.
Change: Truncated over-limit article summaries and signal draft gists at validation time, and raised the default per-session LLM call cap to 1,000 while retaining token and cost caps.
Lessons Learned: Hard-failing slightly oversized generated prose loses useful results and creates noisy warnings; quotas should align with the fan-out behavior of summary plus signal scoring.
Prevention: Keep regression tests for prose-field truncation and the default call cap so future validation/quota changes preserve large-run behavior.
Refs: crates/harvester_engine/src/llm/validation.rs, crates/harvester_engine/src/llm/quota.rs, crates/harvester_engine/tests/llm_validation.rs, crates/harvester_engine/tests/llm_quota.rs

## 2026-06-14 - Canonical signal duplicate clusters
Type: Bug Fix
Context: A full article cycle surfaced multiple P5 rows about the same Anthropic Fable/Mythos access restriction because signal-candidate dedupe grouped only by exact LLM-emitted `signal_key`.
Change: Added deterministic canonicalization for model access restriction/export-control signal keys before signal-candidate selection, duplicate counts, preview duplicate lists, and manual exclusions. Existing cached results now collapse when their slugs describe the same actor-level model access restriction event.
Lessons Learned: LLM-generated slugs are useful labels but not stable enough to be the sole duplicate key for high-impact story clusters; reducer-side normalization should guard known wording variance.
Prevention: Keep regression tests using the observed Anthropic slug variants and a release/pricing guard case so access-restriction dedupe does not sweep unrelated product-launch stories into the same cluster.
Refs: crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests.rs

## 2026-06-29 - Multi-step briefing stream UI wiring
Type: Implementation
Context: Phase 4 of `Plan.MultiStepBriefingStream.md` needed the already-added streaming reducer state to surface in the desktop UI: Generate should restart an active stream, and `Next item` should append one synthesized story at a time.
Change: Added `next_item_enabled` to `AppViewModel`, changed the Generate gate to `BriefingSession::can_generate()`, and added a `Next item` footer button routed to `Msg::NextBriefingItemClicked` with dynamic enablement. The stream uses a frozen full-base-corpus snapshot including duplicates, not `archive_final_selection`. The cache-prefix invariant remains enforced by the shared `BRIEFING_STREAM_SYSTEM_PREFIX`, the byte-identical rendered-system test, and deterministic prompt-context ordering; first-Generate dispatch waits for prompt context/template/model hydration before resuming.
Refs: crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/tests/briefing_stream_tests.rs, crates/harvester_app/src/platform/ui/groups/bottom_buttons.rs, crates/harvester_app/src/platform/ui/render_tests.rs, docs/plans/Plan.MultiStepBriefingStream.md

## 2026-07-05 - Phase-cycle agents default to high reasoning
Type: Implementation
Context: `Invoke-PlanPhaseCycle.ps1` already used high Codex reasoning for review/fix steps, but implementation defaulted to medium and Claude model calls did not receive an effort setting.
Change: Added Claude `-Reasoning` support in `AgentCli` by mapping it to `claude --effort`, changed the phase-cycle defaults so Claude and all Codex steps use `high`, and preflight now checks Claude advertises `--effort`.
Refs: scripts/Invoke-PlanPhaseCycle.ps1, scripts/lib/AgentCli.psm1, scripts/tests/AgentCli.Tests.ps1

## 2026-07-06 - Preserve Rust shrink gate failures
Type: Bug Fix
Context: `Invoke-RustFileShrink.ps1` restored the worktree when the post-extraction `cargo fmt`/`cargo clippy` gate failed, which discarded the failed candidate edits needed for diagnosis.
Change: Gate failures now halt the shrink loop without restoring the checkpoint, leave the failed candidate changes in the worktree, and log/warn that the edits were preserved. Other failed editable steps still restore to the last checkpoint.
Lessons Learned: Verification failures are different from malformed tool output; the edited tree is the primary debugging artifact.
Prevention: Added a Pester regression test that mocks a Clippy gate failure and asserts `Restore-ShrinkCheckpoint` is not invoked.
Refs: scripts/Invoke-RustFileShrink.ps1, scripts/tests/InvokeRustFileShrink.Tests.ps1

## 2026-07-06 - Suppress AgentCli import verb warning
Type: Bug Fix
Context: `Invoke-RustFileShrink.ps1` imported `AgentCli.psm1` without disabling PowerShell command name checks, so users saw an unapproved-verb warning for shared helper exports even though the warning was not relevant to running the shrink command.
Change: Added `-DisableNameChecking` to the shrink script's `Import-Module` call, matching the existing phase-cycle import behavior, and applied the same suppression to the remaining script/test `AgentCli` imports.
Lessons Learned: Shared PowerShell helper modules may intentionally export internal automation verbs that are not user-facing command names; script entry points should suppress name-check noise at import boundaries when the warning does not help the caller.
Prevention: Use `Import-Module ... -DisableNameChecking` for `AgentCli.psm1` imports from automation scripts unless the import is specifically validating public cmdlet discoverability.
Refs: scripts/Invoke-RustFileShrink.ps1, scripts/Invoke-PlanReviewLoop.ps1, scripts/tests/AgentCli.Tests.ps1, scripts/tests/InvokeRustFileShrink.Tests.ps1, scripts/lib/AgentCli.psm1

## 2026-07-09 - Versioned corpus output contract
Type: Implementation
Context: External applications need to read the Harvester output folder without reverse-engineering private cache and state files.
Change: Added generated `harvester-corpus.json` with `schema_version`, centralized corpus manifest constants/writer in `harvester_engine`, refreshed the marker from article/export write paths, and documented the public Markdown article layout plus schema maintenance workflow.
Refs: crates/harvester_engine/src/corpus_manifest.rs, crates/harvester_engine/src/engine.rs, crates/harvester_engine/src/export.rs, crates/harvester_engine/src/import.rs, crates/harvester_io/src/effect_helpers.rs, docs/CorpusFormat.md, README.md, Agents.md

## 2026-07-10 - Archive counts show 0 at startup until triage re-runs
Type: Bug Fix
Context: On launch the top-right "N filtered · N raw" meter showed "0 filtered · 0 raw" even with 115 restored jobs and a fully populated persisted triage cache. Correct counts only appeared after clicking Run Triage. Root cause: the archive counts derive from `archive_corpus()`, which read only the in-memory `TriageSession`; that session reaches `Complete` solely via an interactive triage run, so the persisted triage cache loaded at startup was never reflected in the counts.
Change: `archive_corpus()` now falls back to a display-only, cache-derived corpus when the live `TriageSession` is not `Complete`. `cache_derived_archive_urls()` joins the actionable pre-triage corpus to the persisted triage cache (via `try_reuse_triage`, so prompt-version/model/context keys match) and returns the ranked URLs of every article that has a current-key cache hit. Two field-driven refinements over the first cut: (1) it accepts both `ReadyToTriage` and the tentative `Reviewing` set — mirroring `can_start_triage_from_pre_triage` — because real corpora with borderline-length articles sit in `Reviewing`, not `ReadyToTriage`; (2) it counts the covered subset under *partial* coverage instead of requiring full coverage, because the on-disk triage cache holds entries under mixed prompt versions/models (v3+v4, gpt-5.4-nano/gpt-4o-mini), so newly-polled or version-superseded articles legitimately miss and must not collapse the whole count to zero. The projection is read-only — it never mutates `TriageSession` — so batch orchestration (`batch_next_action`, which reads the live session) still dispatches its triage step, and the signal-candidate hydration sweep (keyed off completed-job URLs + live triage priority, not `archive_corpus`) is unaffected; briefing/summaries stay gated on `triage().phase() == Complete`. Ranking is shared with the live path via new `TriageSelectionPolicy::rank_eligible`.
Lessons Learned: A single struct (`TriageSession`) was doing double duty as both the live workflow driver and the source of a persisted-state display metric. Deriving the display metric directly from persisted inputs — rather than mutating the load-bearing session to reconstruct it — keeps the fix from leaking into the batch pipeline. Just as important: the first cut's preconditions (`ReadyToTriage` only, full cache coverage) looked reasonable in tests but were wrong against real data — the persisted `.triage_cache.ron` and the app's `engine.log` were the evidence that revealed the actual pre-triage phase and mixed cache keys. Check real persisted state before assuming a startup precondition holds.
Prevention: Added reducer tests asserting (a) startup counts derive from the triage cache without a triage run, (b) the live `TriageSession` stays `Idle` and `batch_next_action` still returns `DispatchTriage` (batch-safety guard), (c) partial coverage counts the triaged subset, and (d) counts populate while pre-triage is `Reviewing`.
Refs: crates/harvester_core/src/state/batch.rs (archive_corpus, cache_derived_archive_urls), crates/harvester_core/src/briefing.rs (rank_eligible), crates/harvester_core/src/working_corpus.rs (triage_complete_from_urls), crates/harvester_core/src/update/tests/archive_tests.rs (archive_counts_derive_from_triage_cache_at_startup_without_running_triage, cache_derived_archive_counts_do_not_mutate_the_live_triage_session, cache_derived_archive_corpus_counts_the_covered_subset_under_partial_coverage, cache_derived_archive_counts_populate_while_pre_triage_is_reviewing)

## 2026-07-11 - Keep the source registry with corpus backups
Type: Implementation
Context: The user-maintained `sources.ron` lived at the repository root, so backups of the output directory omitted the configuration needed to reproduce ingestion.
Change: Renamed the default registry to `output/.sources.ron`, centralized its output-relative path in `harvester_io`, made the batch default follow `--output-dir`, updated the desktop app and launcher defaults, and documented the private sidecar. Explicit `--sources` paths remain supported.
Refs: crates/harvester_io/src/runtime_paths.rs, crates/harvester_batch/src/cli.rs, crates/harvester_app/src/platform/effects.rs, scripts/harvester_launcher/Data.psm1, docs/CorpusFormat.md, README.md

## 2026-07-12 - Separate archive display counts from the action corpus
Type: Bug Fix
Context: The 2026-07-10 startup-count fix routed persisted triage-cache estimates through `CurrentWorkingCorpus`, which let a display-only projection look actionable to archive, briefing, and signal-candidate paths.
Change: Added the distinct `ArchiveDisplayCounts` read-model with cache-coverage provenance, restricted its accessor to `crate::state`, restored `archive_corpus()` to live-triage-only, deleted `triage_complete_from_urls`, and gated signal-candidate export before live triage. Added the partial-coverage indicator and unified content-hash resolution across archive token estimates and cached summary lookup.
Lessons Learned: A display metric derived from persisted state must live in a type that no action path can name; it must not be smuggled through the action corpus type. Reverting one accessor is insufficient—sibling export paths such as signal candidates need the same live-triage policy audit.
Prevention: Keep the distinct triage-cache-coverage, archive-eligibility, and summary-coverage axes explicit in types, names, and regression tests. The deleted constructor, distinct display type, restricted accessor, live-only corpus, and signal gate provide a by-construction boundary.
Refs: crates/harvester_core/src/archive_display.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_app/src/platform/ui/render_controls.rs, crates/harvester_core/src/update/tests/archive_tests.rs, crates/harvester_app/src/platform/ui/render_tests.rs, 2026-07-10 archive-count entry

## 2026-07-15 - Surface OpenAI provider refusal modes
Type: Bug Fix
Context: OpenAI uses HTTP 429 for both transient rate limiting and `insufficient_quota`. Silent per-article failures made a fully refused run look complete; during the incident, 232 doomed calls were made while the raw article count stayed at 58.
Change: Classified 429 bodies in `openai_provider_kit` 0.2.0, carried a typed `QuotaOrigin` so provider credits and the internal session budget remain distinct, stopped summary and triage batches after 3 consecutive provider rate-limit refusals (queued articles fail while in-flight calls settle), and surfaced a `ProviderAlert` through the existing `InlineWarningView` slot. The alert clears when the next LLM run starts.
Lessons Learned: When a provider multiplexes distinct failure modes onto one status code, preserve the discriminating detail at the lowest layer—upper layers cannot recover it. Global alert state mutated from completion events must be gated on request ownership, or late completions from a stopped run corrupt the next run's state.
Prevention: Added provider-mapping, quota-origin, threshold, reducer ownership, stale-completion, run-start clearing, and banner-priority regression tests.
Refs: crates/openai_provider_kit/src/openai.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_io/src/effect_helpers.rs, crates/harvester_core/src/state/provider_alert.rs, crates/harvester_core/src/update/tests/provider_alert_tests.rs

## 2026-07-17 - Results-list hover repaint suppression
Type: Bug Fix
Context: Results-row hover transitions could visibly flicker because the generic native control painted directly to the window, and full application renders repeatedly sent unchanged list commands.
Change: Integrated CommanDuctUI 2.3.3's atomic buffered list paint path and added `ListBoxRenderState` host diffing for row density, descriptors, and supported selected IDs. Unchanged renders emit no list commands; a selection changing from `Some` to `None` intentionally retains the existing native highlight until a clear-selection API is designed.
Lessons Learned: Native-control idempotency is a necessary safety net, while render-layer diffs prevent needless platform work before it reaches the control.
Prevention: Keep list render-state inputs separate, derive badge-column width only when emitting changed descriptors, and preserve the explicit retained-highlight test until public API semantics change.
Refs: crates/harvester_app/src/platform/ui/render.rs, crates/harvester_app/src/platform/ui/render_list_box.rs, crates/harvester_app/src/platform/ui/render_tests.rs, src/CommanDuctUI

## 2026-07-19 - Durable deferred OpenAI Batch collection
Type: Implementation
Context: Scheduled article triage, summaries, and signal-candidate scoring need the Batch API discount without allowing paid work, template drift, or asynchronous completion to escape the reducer-owned workflow.
Change: Added `DeferredToBatch` settlement and a runner-driven re-arm epoch, froze cache-key inputs plus rendered prompts in `.batch_manifest.ron`, and used reserve-before-create/attach-after-create persistence with startup `list_batches` reconciliation. Completed JSONL is snapshotted to the manifest before `BatchResultsCollected` writes validated caches; the normal next-cycle cache-hit path performs post-processing once. Per-line errors retry through Batch twice before synchronous fallback; batch output also produces replay audit records and discounted usage/cost reporting. Shutdown intentionally leaves paid remote batches running for a later collection cycle.
Lessons Learned: An asynchronous external stage inside a settle-until-quiescent loop needs both an explicit non-terminal outcome and a cross-cycle re-dispatch epoch. Freeze both cache-key inputs and rendered prompts at submission because disk-loaded templates and contexts can drift. Create-time ordering alone cannot prove non-creation, so the provider must reconcile reservations.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/batch_coordinator.rs, crates/harvester_batch/src/batch_manifest.rs, crates/harvester_core/src/batch.rs

## 2026-07-19 - Make deferred Batch submission genuinely quiescent
Type: Bug Fix
Context: Review found a circular flush gate: diverted requests remained reducer-in-flight, but the runner waited for full settlement before sending the deferral replies that would settle them. Re-arm effects also bypassed diversion and could pay synchronously for already-submitted work.
Change: Defined batch quiescence as an idle inbox with no newly queued effects and no pending LLM request outside the coordinator buffer; routed every pre-loop reduction through the same diversion boundary. Added quota-backed submission budgets, stage chunking, paginated reconciliation, persisted-cache re-read confirmation, durable failure counters with failed-batch pruning, direct signal replay, and idempotent audit/cost recording.
Lessons Learned: A buffered asynchronous boundary must subtract its own reservations from in-flight accounting before deciding to flush. Durable snapshots are not persistence acknowledgements: destructive removal must verify the destination store, and replay side effects need their own stable idempotency key.
Prevention: Reducer, coordinator, manifest, crash/restart, pagination, budget, chunking, worker-parity, quiescence, signal replay, and discounted-cost regression tests now cover the submit-to-collect loop.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/batch_coordinator.rs, crates/harvester_batch/src/batch_manifest.rs, crates/harvester_core/src/update/batch_results.rs, crates/harvester_core/src/update/tests/batch_api_tests.rs, crates/harvester_engine/src/llm/handle.rs

## 2026-07-19 - Drain Batch API work in the initiating run
Type: Implementation
Context: Batch API runs previously settled after submission and left users to guess when remote work completed; a later polling cycle could also mix new articles with deferred results.
Change: Added a five-minute, interruptible Batch API drain loop that status-peeks pending manifest batches, logs non-fatal lookup failures, and launches the existing collect/re-arm cycle when remote work becomes terminal or reconciliation needs retrying. Batch cycles after intake suppress source polling, and wait output reports OpenAI request progress plus per-stage deferred counts. Unchanged collect cycles back off and exit with a warning after the second consecutive no-progress attempt. Ctrl+C now reaches every mode through one shared graceful-shutdown flag while retaining the process lock; a second signal hard-exits with code 130.
Lessons Learned: A status-only drain needs both a retry clock and a progress invariant: terminal provider state does not imply successful collection, and durable reservations may temporarily have no remote batch ID. Signal handlers must request shutdown without releasing ownership guards before stateful work actually stops.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/batch_coordinator.rs, crates/harvester_batch/src/progress.rs, crates/harvester_batch/src/runner/tests.rs

## 2026-07-24 - Harden continuous Batch progress output contracts
Type: Bug Fix
Context: Review of the continuous Batch progress integration found untested plain-output throttling, bailout details, persistent terminal lifecycle, and local retry shutdown timing. A second Ctrl+C also wrote a cursor-show escape sequence even when output was redirected.
Change: Added injected-clock and captured-writer runner tests for minute heartbeats, phase-transition flushes, one terminal surface across collection passes, remaining-stage bailout output, and the 500 ms local retry shutdown bound. The immediate-exit cursor restore now uses the same stdout/stderr interactivity gate as the progress surface, and displayed next-check time derives from the provider wait interval constant.
Lessons Learned: Terminal cleanup is part of the output contract and must be gated by the same capability decision as terminal rendering. Time-based presentation behavior needs observable tests at both sides of each throttle boundary.
Prevention: Keep live progress clock/writer seams injectable, assert redirected output bytes directly, and derive presentation deadlines from the scheduling constant rather than a duplicated duration.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/runner/tests.rs, plain_progress_throttles_steady_heartbeats_and_flushes_each_phase_transition, immediate_exit_cursor_restore_emits_control_bytes_only_for_interactive_output

## 2026-07-24 - Continuous Batch progress observability
Type: Feature
Context: A Batch API run can span local dispatch, remote provider work, durable collection, and cache replay. Restored lifetime totals, provider-only counts, UTC-only display times, and repeated cycle output made that single invocation hard to follow reliably.
Change: Added a runner-scoped progress projection that measures intake from run baselines and keeps maximum discovered downstream denominators. It derives signal progress from the reducer's current state map, groups provider peeks by typed `StageKind` while preserving manifest labels at the persistence boundary, and combines provider completion with local settlement using the larger of local and submitted totals. The renderer consumes only the pure snapshot: terminal and plain append-only output remain separate, and an injected `ProgressClock` supplies deterministic monotonic scheduling plus local display time. Operator-facing wall times are local with offsets while manifests, audit data, and logs stay UTC; realized cost is labeled `this run` because it belongs to one invocation.
Lessons Learned: Remote completion and local settlement are distinct truths. Showing their scopes explicitly (including unsubmitted and locally remaining work) avoids inventing certainty while deferred work is replayed. A synthetic overall percentage would still be misleading because downstream totals emerge dynamically; exact per-stage progress is the durable operator contract.
Refs: crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_batch/src/progress.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/batch_coordinator.rs, crates/harvester_batch/src/batch_manifest.rs

## 2026-07-29 - Drain-only Batch collection and terminal-batch salvage
Type: Feature
Context: A `--single-shot --batch-api` run stays alive until every submitted batch settles, which can mean many hours. There was no way to reconnect to an interrupted run and collect only what OpenAI had already finished, and the only alternative — cancelling the batches — silently discarded output the provider had already produced and billed.
Change: Added `--drain`, which implies the Batch API runtime, never polls sources, reconciles and collects whatever the provider has finished, replays it into the caches, and exits reporting the batches still pending. Drain also suppresses AI orchestration and prunes confirmed snapshots before exiting, because it has no next cycle to run the persisted-cache confirmation. Cancelled, expired, and failed batches now download their output before any entry is released: salvaged results are snapshotted as usual and the requests the provider never returned are marked line errors so they are released for a later attempt and stop blocking manifest pruning. A transport failure during salvage retains the batch for retry rather than discarding paid output.
Lessons Learned: The reducer's deferred counters cannot terminate a drain. They live only in memory, so a fresh process starts at zero and the existing `deferred_total == 0` exit would have declared success while batches were still live; `.batch_manifest.ron` is the only durable record of outstanding work. "Do not poll" is also not sufficient for "create no new work": restoring completed jobs feeds the pre-triage session, so orchestration would have dispatched triage over the whole corpus and submitted fresh batches without any poll taking place. Separately, a terminal lifecycle is not the same as an empty result — cancelled and expired batches still carry billed output, so releasing entries before downloading throws away work the user already paid for.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/batch_coordinator.rs, scripts/Start-HarvesterBatch.ps1, cancelled_batch_salvages_paid_output_and_releases_unreturned_requests, drain_makes_the_first_cycle_collect_only_so_no_sources_are_polled

## 2026-08-01 - Shrink extraction runs on Codex
Type: Decision
Context: `Invoke-RustFileShrink.ps1` used claude for both loop steps: recommend (read-only, `--permission-mode plan`) and extract (editing, `--permission-mode acceptEdits`). The extraction step is the mechanical half of the loop — move a named candidate, rewire `mod`/`use`, satisfy an authoritative `cargo fmt` + clippy gate — and is better served by the Codex CLI, matching how `Invoke-PlanPhaseCycle.ps1` already splits planning/review from implementation.
Change: The extract step now calls `Invoke-Cli -Tool 'codex'` with `-Sandbox danger-full-access` and a new `-ExtractReasoning` knob (default `high`); `-ExtractModel` defaults to `gpt-5.6-luna`. Preflight asserts the `codex` CLI exists and that `codex exec --help` advertises the flags the call depends on, so a CLI drift fails before any AI step runs. Recommendation stays on claude in `plan` mode. The prompt (`scripts/prompts/shrink-extract.md`) needed no change — it was already written model-agnostically ("You are a senior Rust engineer"), and the script's safety envelope (path allowlist, size guard, checkpoint restore, cargo gate) is tool-independent, so swapping the executor touched only the invocation.
Lessons Learned: Keeping prompts free of "you are <model>" framing and keeping verification in the calling script rather than trusting the agent's self-reported status made the executor swap a two-line change. Preflighting the specific CLI flags a script depends on is what makes a second CLI safe to add — the failure surfaces at startup instead of mid-iteration with half-applied Rust edits.
Refs: scripts/Invoke-RustFileShrink.ps1, scripts/tests/InvokeRustFileShrink.Tests.ps1 (recommends with claude (read-only) and extracts with codex (full access), preflights the codex exec flags it depends on)

## 2026-08-01 - Shrink path allowlist rejected Rust 2018 module files
Type: Bug Fix
Context: `Invoke-RustFileShrink.ps1` halted with "unexpected changed paths (iter 1): gfx/src/renderer.rs" on a target of `gfx/src/renderer/frame_render.rs`. The extraction was correct — declaring the new module requires editing the file that owns the `renderer` module — but `Test-ShrinkPathAllowed` only recognized module wiring under the names `mod.rs`, `lib.rs`, and `main.rs`. In the Rust 2018 layout a directory `foo/` is declared by a *sibling* `foo.rs`, not `foo/mod.rs`, so the legitimate wiring edit looked like an out-of-scope file and the run restored the checkpoint, discarding the completed extraction.
Change: `Test-ShrinkPathAllowed` now also allows a changed `.rs` file whose path-minus-extension is an ancestor directory of the target or destination (`gfx/src/renderer.rs` owns `gfx/src/renderer/`). The match is anchored on a full directory segment, so `gfx/src/render.rs` is still rejected for a target under `gfx/src/renderer/`.
Lessons Learned: A path allowlist encoded one of Rust's two module-file conventions as if it were the only one. Enumerating filenames (`mod.rs`, `lib.rs`, `main.rs`) does not express the actual rule — "the file that declares this directory as a module" — and the 2018 form has no fixed name to enumerate. The failure was also expensive rather than merely annoying: this guard's halt path restores the checkpoint, so a false positive throws away a full extraction the agent already paid to produce.
Prevention: Added `Test-ShrinkPathAllowed` cases for the module file of the target's own directory, the module file of a higher ancestor directory, an unrelated sibling `.rs` in the same directory (still rejected), and a module file whose name is a prefix of an ancestor segment (still rejected). Verified the pre-fix function returns `False` for the reported path and the fixed one returns `True`.
Refs: scripts/Invoke-RustFileShrink.ps1 (Test-ShrinkPathAllowed), scripts/tests/InvokeRustFileShrink.Tests.ps1

## 2026-08-01 - Shrink never discards a halted candidate
Type: Decision
Context: `Invoke-RustFileShrink.ps1` auto-reverted the worktree to the last staged checkpoint on four of its five halt paths (extract CLI failure, non-success extract status, no size reduction, unexpected changed paths); only the cargo-gate failure kept its edits. The Rust 2018 module-file false positive made the cost concrete: a correct, completed extraction was destroyed by a guard that had misjudged legitimate module wiring, leaving nothing to diagnose and requiring a paid re-run.
Change: Removed `Restore-ShrinkCheckpoint` entirely. Every halt now leaves the candidate's edits in the worktree, logs why, and the exit block prints both the inspection commands and the exact rollback (`Get-ShrinkDiscardCommand`, still artifact-preserving) for the operator to run deliberately. The final `Assert-NoPartiallyStagedFiles` is skipped when a candidate's changes were kept, because index-vs-worktree divergence is then the intended state — asserting it would have converted a diagnosable halt into an exception whenever a prior iteration had already staged a checkpoint (a latent bug on the pre-existing gate-failure path, which set the same flag).
Lessons Learned: An automatic rollback is only safe when the trigger is certain. These triggers are heuristics — a path allowlist, an agent's self-reported status, a line-count comparison — and a heuristic that destroys work on a false positive is strictly worse than one that halts and explains, since the operator can always run the rollback but cannot recover a discarded extraction. Also: an invariant assertion in an exit path must account for the states the exit path deliberately creates.
Refs: scripts/Invoke-RustFileShrink.ps1 (Get-ShrinkDiscardCommand, Write-ShrinkFailedCandidateNotice), scripts/tests/InvokeRustFileShrink.Tests.ps1 (Describe 'Invoke-RustFileShrinkMain never discards a failed candidate')

## 2026-08-15 - Remove the corpus server
Type: Decision
Context: The corpus server was the only component needing a long-lived key-bearing process, while agents can read the harvested corpus directly.
Change: Removed the corpus server as a workspace member, along with its launchers, project configuration, and agent skill. Corpus research guidance now tells agents to grep the article Markdown files directly and identifies `output/harvester-corpus.json` as a layout and schema-version marker rather than an article index.
Evidence: The remaining corpus files are directly readable from each worktree's `output/` folder, and the SmartQuery checklist is marked obsolete because its unchecked work targeted the removed server.
Refs: crates/harvester_mcp/, scripts/Start-HarvesterMcp.ps1, scripts/Test-HarvesterMcpSmoke.ps1, .mcp.json, .agents/skills/harvester-mcp-research/, Cargo.toml, README.md, Agents.md, docs/SmartQueryCandidateFilteringChecklist.md, .claude/settings.local.json

## 2026-08-16 - Fixed-policy SecretStore launch boundary
Type: Implementation
Context: The batch TUI was removed because the Harvester launch policy is fixed and should be easy to audit. Harvested article content flows into agent context, while environment variables are inherited downward, so vault retrieval must require a SecretStore password typed into a session the user started.
Change: Replaced the TUI with two argument-free scripts: one for `harvester_app` and one for `harvester_batch`, each encoding its fixed package, runtime arguments, and scoped SecretStore environment map. The intended boundary is that vault secrets are never added to an environment an LLM coding agent controls or can spawn. The user accepts two residual risks: an agent can modify launcher, helper, or application source that the user later runs with real keys, because code changes are reviewable and reviewed while inheritance is invisible and automatic; and persistent Windows User-scope or Machine-scope key variables defeat the guarantee. This user deliberately keeps `BRAVE_SEARCH_API_KEY` and `OPENAI_API_KEY` at User scope for other applications, so the launchers warn rather than refuse and pass those inherited values to `cargo build` and the child process. The one deliberate exception is exactly one token per agent, the token used to authenticate to its own model provider because there is nowhere else for it to live.
Evidence: `scripts/tests/HarvesterLaunch.Tests.ps1` covers scoped maps, inherited-key warnings, and launcher exit-code channels; the profile repository's `Tests/SecretLaunch.Tests.ps1` suite covers exact secret maps and child exit-code preservation; `Invoke-Pester -Path .\scripts\tests -CI` run plainly from the repository root reports 92 passed, 0 failed, and 0 skipped.
Refs: scripts/Start-HarvesterApp.ps1, scripts/Start-HarvesterBatch.ps1, scripts/lib/HarvesterLaunch.psm1, scripts/tests/HarvesterLaunch.Tests.ps1, SecretLaunch module, Tests/SecretLaunch.Tests.ps1, Invoke-WithSecretMap, Invoke-ClaudeDeepSeek, Invoke-ClaudeKimi, docs/ThreatModel.md

## 2026-08-16 - Stop over-injecting the agent credential
Type: Bug Fix
Context: `Invoke-ClaudeDeepSeek` handed the Claude Code process every secret in the store instead of only the token needed for its model-provider authentication.
Change: Scoped `Invoke-ClaudeDeepSeek` to an explicit one-secret map through `Invoke-WithSecretMap`; the child now receives exactly one token.
Lessons Learned: A convenience path that defaults to the whole secret registry turns an ordinary wrapper into a credential-disclosure boundary. The consumer's required environment name must be selected at the call site.
Prevention: Keep secret lists explicit, make the no-secret default empty, and test each wrapper's child environment as an exact map rather than checking only for the presence of its expected token.
Refs: SecretLaunch module, Invoke-ClaudeDeepSeek, Invoke-WithSecretMap

## 2026-08-16 - Preserve distinct child exit codes
Type: Bug Fix
Context: `$PSNativeCommandUseErrorActionPreference` caused every non-zero native child exit to be treated as an error and flattened to exit code `1`.
Change: Preserved `Stop` for cmdlet failures while preventing the native-command preference from converting distinct child exit codes into a catch-path failure code.
Lessons Learned: PowerShell's error preference and native process exit status are separate channels; combining them destroys the child program's diagnostic contract.
Prevention: Keep the native-command preference explicit around the invocation and test several distinct non-zero child exit codes, not only success versus failure.
Refs: SecretLaunch module, Invoke-WithSecretMap

## 2026-08-16 - Keep exit codes off the success stream
Type: Bug Fix
Context: Returning an exit code on the success stream mixed it with runtime stdout, so callers could receive an array of application output and a number instead of one status.
Change: Kept runtime stdout visible while reporting the child exit code through the dedicated out-parameter and interactive exit-code channel.
Lessons Learned: A process status is control data, not pipeline output; putting it on the success stream makes ordinary application output change the caller's exit behavior.
Prevention: Keep the module contract free of success-stream exit codes, require the explicit exit-code out-parameter, and test noisy stdout with a distinct non-zero status.
Refs: SecretLaunch module, Invoke-WithSecretMap, Invoke-ClaudeDeepSeek, Invoke-ClaudeKimi

## 2026-08-17 - Batch lock survives its owner's death
Type: Bug Fix
Context: Pressing Ctrl+C twice during a batch run left `.harvester_batch.lock` in the output folder, and every later run then failed with "Another batch run is already active" naming a process that no longer existed. The second signal exits immediately by design, so the RAII guard's `Drop` never ran, and acquisition decided purely on the lock file existing rather than on anyone holding it. The advertised remedy, `--force-unlock`, is unreachable from the argument-free launchers, so the only way out was deleting the file by hand.
Change: Acquisition now holds the lock file open for the run's lifetime and lets the operating system own the exclusion. On Windows the handle is opened delete-on-close with a share mode that denies write access, so a second run is refused by a sharing violation while the first is alive, and Windows removes the file whenever the owning process ends — including terminations that run no destructor. A lock file found without a holder is reclaimed with a warning naming the departed run instead of blocking. `--force-unlock`, the ownership-token check that stops a stale guard deleting a newer lock, and the diagnostic identifying the live holder all keep their behavior. Platforms without delete-on-close keep the previous create-then-exist semantics behind a `cfg`.
Lessons Learned: A lock whose release depends on a destructor is only as reliable as the process's exit path, and this program deliberately has an exit path that skips destructors. File existence answers "did someone start" — not "is someone still running" — so a crash-safety property must come from something the kernel maintains, not from cleanup code the owner has to reach. The cost also landed entirely on the operator: the recovery the error message named had been designed out of the launchers, so the failure was unrecoverable without knowing the internals.
Prevention: Regression tests cover a lock file left behind by a departed run being reclaimed without `--force-unlock`, a live holder still being refused with its pid in the message, and the file disappearing when the handle closes with no guard involved — the same mechanism that fires at process termination.
Refs: crates/harvester_batch/src/lock.rs, lock_left_by_a_departed_run_is_reclaimed_without_force, lock_held_by_a_live_run_is_still_refused_with_holder_identity, closing_the_handle_removes_the_lock_file_without_a_guard

## 2026-08-21 - Batch startup no longer parses the whole replay corpus
Type: Bug Fix
Context: Launching `harvester_batch` in batch-api mode sat silent for over three minutes between the SecretStore password prompt and the first dashboard frame. `engine.log` timestamps placed the gap inside `build_effect_runner`: `BatchRuntime::new` built its duplicate-replay index by opening and JSON-parsing every file in `output/llm_results` (22,071 files, 329 MB) just to collect the request ids of already-persisted batch replay lines. The cost grows with corpus history, and no progress UI existed yet because `LiveBatchProgress` is constructed only after bootstrap, so the whole startup was invisible.
Change: The index is now built from the directory listing alone. Replay filenames already begin with the sanitized request id (`{sanitized_id}--{hash8}[-{n}].json`), so a new engine helper `replay_filename_request_id` extracts it without touching file contents, and `sanitize_replay_request_id` lets the dedup probe/insert use the same form. Startup drops from minutes to sub-second and stays flat as the corpus grows. Additionally, an interactive launch now prints a one-line startup notice ("Harvester batch · starting (mode) · loading state and caches") before state hydration, so the remaining seconds of hydration are announced instead of silent.
Lessons Learned: An O(entire-history) scan on the startup path is a time bomb: it was invisible when the corpus was small and became a multi-minute hang at 22k records. When a filename already encodes the identity a scan is recovering by parsing content, the directory listing is the index. Also, feedback gaps compound diagnosis: because the progress display was created after bootstrap, the slowest phase of the program was precisely the one with no output — timestamped logs (`engine.log`) were what localized the gap to a single function.
Prevention: Regression test writes unparseable content into correctly named replay files and asserts the index still finds them — proving the index reads no file contents. Filename-grammar round-trip tests (ids containing `--`, collision suffixes, sanitized ids, non-record files) pin the extraction against `persist_replay_record`'s naming.
Refs: crates/harvester_engine/src/llm/replay.rs, crates/harvester_batch/src/runner/batch_runtime.rs, crates/harvester_batch/src/runner/reporting.rs, replay_line_index_is_built_from_filenames_without_reading_contents, replay_filename_request_id_roundtrips_persisted_filenames, startup_notice_names_mode_and_hydration_work

## 2026-08-31 - Extract shared host bootstrap and run lock
Type: Implementation
Context: Batch and the frozen legacy app duplicated LLM bootstrap, state hydration, and pre-triage refresh-loop code, while the batch-only lock could not safely identify a GUI holder.
Change: Moved the parameterized run lock and shared host bootstrap into `harvester_io`; preserved each host's model default and host-owned behavior; removed the duplicate metadata enqueue from both batch entry paths; stopped hydrating pre-triage manual overrides; and added the GUI startup lock with a native failure message box.
Refs: crates/harvester_io/src/host_bootstrap.rs, crates/harvester_io/src/run_lock.rs, crates/harvester_batch/src/runner/bootstrap.rs, crates/harvester_app/src/platform/app.rs, docs/DecisionLog.md

## 2026-09-03 - Desktop IPC core and bridge contract
Type: Implementation
Context: Phase 1b establishes the desktop-facing reducer vocabulary without creating a window or introducing Node to root Cargo commands.
Change: Added deterministic observed ticks, serializable reducer and view contracts, desktop navigation state and `UiIntent`; created the Tauri-free `harvester_ui_bridge` core-thread driver with fail-closed decoding, host-effect partitioning, persistence handoff, coalesced full-view snapshots with out-of-band body retrieval, and confined static assets. Review hardening added autonomous trailing-snapshot flushing, stale-pending eviction, complete intent mapping coverage, validated priority decoding, owned-state bootstrap pumping, initial host ticking, and leading-slash asset normalization. The root default build surface now includes the bridge but deliberately excludes the future window crate.
Refs: Cargo.toml, crates/harvester_core/src/msg.rs, crates/harvester_core/src/view_model.rs, crates/harvester_core/src/ui_intent.rs, crates/harvester_io/src/persistence_worker.rs, crates/harvester_ui_bridge/src/driver.rs, crates/harvester_ui_bridge/src/snapshot.rs, crates/harvester_ui_bridge/src/ipc.rs, frontend/src/ipc/schemaVersion.ts

## 2026-09-04 - Tauri desktop vertical slice and IPC throughput gate
Type: Implementation
Context: Phase 1c introduces the disk-served desktop window, constrained IPC surface, live job-list slice, launcher policy, and a measured frontend-to-host throughput gate without adding Node to root Cargo commands.
Change: Added the non-default `harvester_ui` Tauri host, confined `harvester://` asset serving, lock-before-window handling, core-thread driver wiring, persistence and resize flow, and the React/Vite job-list slice with `PollSources`. The desktop host persists logical inner dimensions in a separate optional state field until phase 7 removes the legacy host's outer-size field. The bridge owns contract fixtures and Tauri-free probe construction/statistics; probe mode measures page acknowledgements, animation frames, CSP enforcement, and host-side backlog. The final probe run (after anchoring measurement to the first acknowledgement and acking every generation) measured p95/max emit-to-ack latency of 97/236 ms (thresholds <100/<400), p95/max backlog of 2/3 generations (<=2/<=10), 0.058% slow frames (<=2%), CSP cross-origin fetch rejection, and a successful invoke round trip; the next run measured 101/266 ms and failed the p95 threshold by 1 ms, and a third measured 94/235 ms and passed, with otherwise identical results, so the gate is marginal at ~107 KB envelopes at 20/s in the dev profile; the fallbacks the plan names were deliberately not applied and the choice is recorded as an open finding in the plan's 1c status. Envelope p50/p95 was 107544/107544 bytes; it excludes the phase-2 activity feed and must be re-measured when that feed exists.
Refs: crates/harvester_ui/src/host.rs, crates/harvester_ui/src/probe/report.rs, crates/harvester_ui_bridge/src/probe.rs, crates/harvester_ui_bridge/fixtures/snapshots/, frontend/src/, scripts/lib/HarvesterLaunch.psm1

## 2026-09-04 - Desktop job list honours checkpoint scope
Type: Bug Fix
Context: A human comparison found that the Tauri page rendered all 9 475 projected jobs instead of the 110 rows in the default *Since checkpoint* scope shown by the Win32 app.
Change: Added a pure page-side `JobListMode` derivation, scoped-empty messaging, fixture contract assertions, and rendered regression coverage for SinceCheckpoint, All, Results, and missing modes. Kept all 300 synthetic probe rows in the default scope so the throughput measurement continues to exercise list rendering.
Lessons Learned: The Win32 Jobs tab preserves the order of `visible_jobs_after_filter`, which is derived from `view.jobs`; it does not apply the `sort_by` used only by the TriageResults branch. A frontend fallback can silently hide a renamed projected field, so checked-in bridge fixtures must pin runtime field names and value types as well as TypeScript shapes.
Prevention: Assert `job_list_mode` and `is_since_checkpoint` directly on both bridge fixtures, cover every current and fallback list mode through rendered behavior, and keep probe data inside the default scope when scope filtering changes.
Refs: frontend/src/App.tsx, frontend/src/App.test.tsx (pins job-list scope fields in both bridge fixtures, renders the snapshot rows according to its job list mode), frontend/src/ipc/types.ts, crates/harvester_ui_bridge/src/probe.rs

## 2026-09-05 - Phase 1c throughput gate re-measured green, cause unexplained
Type: Measurement
Context: The phase-1c gate was recorded as marginal on three consecutive runs that straddled the p95 latency threshold (97/236, 101/266 fail-by-1ms, 94/235 ms; backlog p95/max 2/3), and no fallback was applied because the plan requires a red gate to be raised rather than routed around. The job-list scope filter changed the probe's synthetic rows to `is_since_checkpoint: true` so the probe keeps rendering all 300 rows under the default `SinceCheckpoint` mode, which prompted a re-measurement.
Change: Three further consecutive runs on 2026-09-05 measured p95/max latency 17/22, 19/24 and 18/30 ms against the same <100/<400 limits, backlog p95/max 1/1 in all three, slow frames 0.028/0.000/0.028%, CSP cross-origin fetch rejected and invoke round trip succeeded in all three, envelope p50/p95 107244 bytes. The 300-byte drop from 107544 is exactly 300 rows times the one character between `false` and `true`, which independently confirms the synthetic payload still carries all 300 rows. No fallback was applied and none is needed at this payload size; the plan's 1c status records both measurements rather than replacing the first.
Lessons Learned: A 5-6x latency improvement appeared with no change to the work being measured - the same 300 rows are rebuilt per frame before and after - so it cannot be attributed to the scope filter. The two unconfirmed candidates are that the original baseline was taken while the machine ran concurrent agent tasks and cargo builds, and that the auto-updating WebView2 runtime changed underneath (these runs report 152.0.4191.62; the baseline's runtime version was not recorded). A performance baseline taken on a machine busy with other agent work is not a baseline, and an environment version that auto-updates must be captured with the numbers or the delta becomes unattributable after the fact.
Prevention: Record `webview2_runtime_version` alongside any future throughput baseline, take baselines on an otherwise idle machine, and prefer three consecutive runs over one. Phase 2 must re-measure at the real corpus size per Open Question 6 rather than assume this headroom persists.
Refs: docs/plans/Plan.TauriDesktopUi.md (Phase 1c status), crates/harvester_ui_bridge/src/probe.rs, crates/harvester_ui/src/probe/report.rs, .local/probe/ipc-report.json

## 2026-09-06 - Desktop job-list projection, bounded delivery measurements, and drain gate
Type: Implementation
Context: The desktop snapshot sent 9,475 full job rows (about 3.4 MB) to render about 110 rows, while the old page-side filter duplicated core behaviour and the earlier probe did not exercise production-shaped rows or host drain work.
Change: Retired desktop `All` in favour of SinceCheckpoint (default) and Results. Core now owns the desktop projection and search: it scopes, searches, then caps to 400 newest rows by `fetched_utc` descending (`None` last), `job_id` descending on ties, and emits the chosen rows in ascending `job_id`, so search can reach every in-scope article. `SelectedJobVisibility` replaces a boolean that would have lied in two of four cases: capped selections and Results candidates. The bridge strips `/jobs` and `/left_pane/visible_jobs_after_filter`, and projects at coalescer flush. The typed probe runs TypicalScope, CappedNoCheckpoint, PopulatedResults, and SelectedJobMaxLinks in per-case page sessions; its window-per-case implementation is the safety decision in Decision Log (2026-09-06, "IPC probe isolates each measurement case in its own window"). Payload inventory update (phase 2): every probe now carries six stage records and a realistic full activity feed filled to `ACTIVITY_FEED_CAPACITY`, which is also the structural maximum; each failure/skip reason is capped at 200 Unicode characters. Measured entries average ~245 bytes, not the ~150 the plan assumed. The operator-run probe measured gated envelope p95 of 124,187 B (typical-scope) and 267,729 B (capped-no-checkpoint) at capacity 200, and 87,935 B and 231,327 B at capacity 50; the feed's contribution is therefore ~49 KB at 200 and ~12 KB at 50.
Measurements: Two matching probe runs passed overall. In the dev-profile report, typical-scope (gated; 110 rows, 24 candidates, 20 links) measured 75,129 B p95 envelope, 10/16 ms p95/max latency, 1/1 generation p95/max backlog, and 2,680 frames with 0.075% slow. Capped-no-checkpoint (gated; 400 rows) measured 218,471 B, 26/31 ms, 1/1 generations, and 2,701 frames with 0% slow. Populated-results (ungated; 750 candidates) measured 298,629 B, 32/36 ms, 1/1 generations, and 600 frames with 0% slow. Selected-job-max-links (ungated; 5,000 links) measured 1,172,844 B, 126/136 ms, 1/1 generations, and 600 frames with 0% slow. The gated cases met the 400 KiB p95-envelope target. WebView2 runtime versions were 152.0.4191.62 and 152.0.4191.66 across the two runs with unchanged numbers. The ungated cases ran 10 s (600 frames), versus 45 s (about 2,700 frames) for gated cases, so their percentages must always be quoted with frame counts.
Host drain: At 9,475 jobs, 37,931 links, and 9,475 summary-cache entries in the dev profile, normal/search was 339/328 ms before remedies (an earlier run was 379/371 ms), versus 91/93 ms in release. Merging three enrichment passes reduced it to 314 ms; splitting `view()` so the desktop driver never builds `view.jobs` to about 61 ms; select-then-enrich to about 57 ms; correcting the fixture to production scale and removing a per-entry SHA-256 to 27/26 ms; borrowing rather than cloning summary lookup to 24/21 ms; and finally 19/17 ms. `HOST_DRAIN_BUDGET_MS` is 40: identical code measured 17–24 ms across runs on one machine and about 1.5x slower on another, so 20 ms would flap regardless of code quality while 40 ms remains inside one 75 ms tick. Phase 2 now seeds the accumulator through a real poll/download lifecycle before restoring the 9,475-job corpus; assertions pin six stage records, `run_active = true`, and the full 200-row activity feed. The final populated-payload run measured 17/16 ms normal/search, still within budget (an earlier run in the same verification measured 20/19 ms).
Verification: Verified the two-mode, core-filtered, capped projection; the scoped desktop IPC boundary; the per-case typed probe and gated representative envelopes; and the host drain budget. End-to-end keystroke-to-repaint remains UNVERIFIED: 250 ms p95 is a target. A valid measurement must correlate the input timestamp with the specific snapshot whose query matches, end at a post-commit `useLayoutEffect` plus `requestAnimationFrame` checkpoint, include queue and coalescer delay, and collect about 100 scripted keystroke-to-repaint pairs including input while an envelope is pending.
Lessons Learned: A performance fixture smaller than production in any dimension measures something else: the drain gate passed twice with 110 summary-cache entries while production had 8,317, hiding about 130 ms per drain; the same error had already occurred with links. Removing bytes from the wire does not remove the work that produced them: the bridge serialised all 9,475 jobs before stripping them, shrinking the envelope 16x while host cost did not move. A diagnostic that cannot say where it stalled costs more than the logging would have: three debugging rounds preceded asset-request logging that answered the navigation question in one run.
Refs: commits 5335ee1, e8b8da8, 77cba9a; crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_ui_bridge/src/snapshot.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs, crates/harvester_ui_bridge/src/probe.rs, crates/harvester_ui/src/probe/, .local/probe/ipc-report.json, docs/DecisionLog.md, docs/ThreatModel.md

## 2026-09-07 - Batch settlement waits for signal scoring
Type: Bug Fix
Context: `batch_status()` omitted signal-candidate pending and in-flight work, allowing a batch cycle to settle while signal scoring still populated Results.
Change: Added the shared `pipeline_activity()` completion query, used it from `batch_status()`, and made the desktop merged run use the same reducer-owned lifecycle. Desktop payloads now include six accumulated stage records and a bounded activity feed. The host drain test, re-seeded to carry a populated `RunProgress` rather than the empty default it first measured, reports 19/18 ms normal/search against the unchanged 40 ms budget. The operator ran the display-bound probe: at the proposed capacity of 200 it failed `latency_ms_p95 < 100` on two consecutive runs, and at 50 it passes — see the 2026-09-08 entry below.
Lessons Learned: Completion is a cross-host contract, not a host-loop convenience; a stage started asynchronously from another completion must be represented in the common settlement query.
Prevention: `deferred_only_signal_work_is_settled` pins the deferred exception, and GUI/batch terminal-state parity coverage compares `PipelineActivity` directly after both paths process the same populated input.
Refs: crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/state/run_progress.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs

## 2026-09-08 - Activity feed capacity settled by probe measurement
Type: Implementation
Context: Phase 2 shipped `ACTIVITY_FEED_CAPACITY = 200` as the plan proposed. The plan required the operator-run IPC probe to decide the number, with an explicit pre-authorized fallback: if the feed dominates snapshot cost, lower it to 50 and record the measurement, never raise it.
Change: Lowered the constant to 50 after the probe failed its gate at 200. Two consecutive runs at 200 measured typical-scope 125/319 then 115/290 ms and capped-no-checkpoint 160/340 then 148/263 ms p95/max emit-to-ack latency against the `latency_ms_p95 < 100` budget, backlog p95 2 in both gated cases, envelope p95 124,187 B and 267,729 B. The phase-1d baseline on the same WebView2 runtime (152.0.4191.66) was 10/16 and 26/31 ms with backlog 1/1. Two consecutive runs at 50 pass: 13/17 then 14/20 ms and 35/53 then 34/46 ms, backlog 1/1 in all four gated cases, envelope p95 87,935 B and 231,327 B; the two ungated cases also pass at 311,485 B and 1,185,700 B. Host drain improved from 24/23 ms to 19/18 ms. Every code reference to the cap was already symbolic, so the change was one constant.
Lessons Learned: The regression's signature identified its own mechanism. Every case gained almost exactly the same ~105 ms, including selected-job-max-links whose 1.2 MB envelope dwarfs the ~49 KB the feed added - a constant offset independent of payload size is queue backlog, not serialization cost. At 20 emissions/s the 50 ms spacing times a two-generation backlog reproduces the offset arithmetically. Reading the delta's shape before reaching for a cause turned "the payload got bigger" into a specific, checkable claim. Second lesson: a per-entry size estimate carried in a plan is a guess until something measures it - 245 bytes against an assumed 150 is a 63% error, and it is the product of that error with the entry count that broke the gate.
Prevention: The capacity now carries a comment naming the measurement and the decision entry, so a future reader cannot restore 200 without meeting the evidence bar. `synthetic_run_progress` fills the probe feed to `ACTIVITY_FEED_CAPACITY` symbolically and `probe.rs` asserts both six stages and a full feed, so the payload cannot silently revert to the empty default that made the first drain re-measurement meaningless. Any future request for deeper history must change the delivery shape - the feed is re-sent in full on every snapshot - rather than the constant.
Refs: crates/harvester_core/src/run_progress.rs, crates/harvester_ui_bridge/src/probe.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs, docs/DecisionLog.md (2026-09-08), docs/plans/Plan.TauriDesktopUi.md (The bounded activity feed; Open Question 2)

## 2026-09-08 - Review workspace uses reducer-owned bodies and selection
Type: Implementation
Context: The desktop slice had a functional job list, but its selected article lived after all list rows and body text was not yet rendered through the snapshot body protocol.
Change: Split the React review workspace into job-list and reading-pane components. Rows render core-owned selection, triage labels and restrained metadata; the summary-only reading pane fetches one summary by `BodyRef` hash, exposes distinct body-race and unavailable states, disables raw Markdown HTML and remote images, and resolves body links exclusively by core-owned job/link indices. Its source line opens the selected article externally through the payload-free core intent. Extended reducer-driven bridge fixtures to the six snapshot-expressible review states; archive-modal coverage remains for phase 6's channel-2 `UiCommand` payload because dialog visibility is not snapshot state.
Refs: frontend/src/components/JobList.tsx, frontend/src/components/ReadingPane.tsx, frontend/src/ipc/body.ts, crates/harvester_ui_bridge/src/fixtures.rs, crates/harvester_ui_bridge/fixtures/snapshots/

## 2026-09-09 - Desktop run surface renders reducer-owned progress
Type: Bug Fix
Context: Phase 4 adds the user-facing run experience on top of the reducer-owned six-stage progress accumulator, bounded activity feed, merged run driver, and completion notice.
Change: Added the Tauri run surface with idle summary, stage bars and failure counts, live bounded activity rendering, per-active-stage frontend ETA arithmetic, projected-state action gating, and dismissible completion banner. Corrected poll-only runs so settled source and download work make their reducer-owned progress terminal, and made an accepted stop freeze progress even when the merged pipeline driver is idle. Extended the mid-run bridge fixture and added reducer coverage proving triage and selection execute their legacy navigation while leaving the new desktop workspace view unchanged.
Lessons Learned: A run created by one entry point but only ever settled by another never reaches its terminal state; accumulator completion must cover every accepted entry point independently of an optional orchestration driver.
Prevention: Reducer walks now pin both a poll-only run through `AllSourcesPollEnded` and an accepted stop while `PipelineRunPhase::Idle`, while navigation regressions assert both that the legacy jump happened and the desktop workspace stayed fixed.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/App.tsx, crates/harvester_ui_bridge/src/fixtures.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/tests/ui_state_tests.rs, docs/DecisionLog.md

## 2026-09-09 - Desktop job rows prioritize triage signals
Type: Implementation
Context: Review of the phase-4 desktop workspace found that job rows followed selection order, consumed too much vertical space, and hid most titles behind one-line truncation.
Change: Ordered the capped core-owned desktop projection by triage priority with unrated rows last while preserving its recency-based membership and triage-time stable order. Condensed each row to a two-line title plus one quiet metadata line, removed routine Summary/Success markers while retaining a failure marker, widened the list pane, and enabled two-line title clamping.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/tests/mod.rs, frontend/src/components/JobList.tsx, frontend/src/styles/workspace.css, frontend/src/App.test.tsx

## 2026-09-09 - Desktop review workspace removes redundant display content
Type: Implementation
Context: A review of the phase-4 desktop workspace found that the reading pane repeated the document title, common-case list visibility was self-evident, and job rows repeated metadata that remains available in the reading pane.
Change: Suppressed only a matching first summary heading at the Markdown parser-node level, without rewriting body text, and kept the summary body protocol and corpus content unchanged. Rendered selection visibility explanations only for non-visible selections and reduced job-row metadata to the fetched time plus the existing failure-only marker, omitting the metadata wrapper when neither exists. Preserved the priority badge, two-line title, Results candidate metadata and selected-state contrast, including the warning-colored failure marker, and reading-pane annotation details.
Refs: frontend/src/components/ReadingPane.tsx, frontend/src/components/JobList.tsx, frontend/src/components/jobPresentation.ts, frontend/src/App.test.tsx, docs/visual_design/VisualDesignSpec.md, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-10 - Compact desktop run stage rows
Type: Implementation
Context: The expanded run surface used three visual lines per stage, making a live poll harder to scan.
Change: Rendered each stage as one shared-column grid row with a bounded progress bar and moved the existing per-active-stage ETA or honest fallback into the row's right-hand status column. The count and bar remain intentionally paired: the count omits the denominator, so only the bar conveys the completed fraction of the total. Removed the separate ETA block while preserving stage counts, failure emphasis, muted skips, activity-feed bounding, and run actions.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/components/RunSurface.test.tsx, frontend/src/styles/workspace.css, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-10 - Keep wave-fed scoring active until settlement
Type: Bug Fix
Context: Live triage showed ScoringSignals as Done while later summary completions were still enqueueing more signal candidates.
Change: Kept scoring counts reducer-accumulated while the stage is Active and moved its Done transition into `settle_run`, after the run driver has both no next batch action and settled shared pipeline activity. This leaves deferred work non-blocking without allowing a later rearm to enqueue into a Done stage. Settlement now terminalizes every residual active stage with the same backstop as Stop. Added reducer walks covering a cached summary that enqueues scoring during triage, a later summary-fed scoring wave, deferred rearming, final accumulated counts, and a stop while scoring is active; retained the clarified run-finished banner as an article-scoring count.
Lessons Learned: A stage fed in waves by upstream stages cannot treat an empty queue or `pipeline_activity().is_settled()` alone as completion. The activity query describes current non-deferred work; the run driver's separate `batch_next_action() == BatchNextAction::None` guard and terminal settlement transition establish that no planned upstream dispatch remains. Deferring the stage transition until settlement also preserves the deferred-rearm exception without a Done-to-Active regression.
Prevention: Keep reducer tests that complete cached-summary scoring before summaries are dispatched, require ScoringSignals to remain Active through later summary and deferred-rearm waves, verify its final accumulated counts, and assert all stages are non-Active after both settlement and a midway scoring stop.
Refs: crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/pipeline_run/tests.rs, frontend/src/components/RunSurface.tsx, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-10 - Preserve UTF-8 output from Harvester launchers
Type: Bug Fix
Context: Starting the desktop UI through its launcher rendered Vite's UTF-8 build symbols as mojibake because the PowerShell host console used an OEM code page.
Change: Added a private, non-exported UTF-8 process-encoding helper to the shared Harvester launcher path, before build and child-process execution, with a non-fatal guard for redirected or non-console hosts. Added regression coverage for invocation and continued launch after an encoding failure.
Lessons Learned: A PowerShell host that is not in UTF-8 mangles child-process output; the fix belongs at the launcher rather than in each tool.
Prevention: Keep console encoding initialization at the common launcher boundary and test that cosmetic setup failures do not block the requested build and launch.
Refs: scripts/lib/HarvesterLaunch.psm1, scripts/tests/HarvesterLaunch.Tests.ps1

## 2026-09-11 - Desktop UI phase 6: modals and chrome
Type: Implementation
Context: Plan.TauriDesktopUi phase 6. The desktop window had no way to archive, add URLs, or see budget state, and the channel-2 `harvester://ui-command` event was only logged.
Change: Added a `useUiCommand` hook that decodes `UiCommand::ShowArchiveDialog` fail-closed and opens the archive modal; the modal shows the request counts, token estimates, signal-candidate default and notices, the partial-coverage line from the snapshot, an overwrite warning for the default file, and submits `SubmitArchiveDialog` carrying the request id while the host stamps `submitted_at`. The signal-candidate checkbox is disabled when core reports zero settled candidates, because submitting with it on would pin an empty selection and export nothing. Added the Add URLs modal (paste submits immediately via `SetUrlInput` then `SubmitUrls`; typed text submits on Add or Ctrl+Enter; core paste statistics are shown only after a submission from the modal). Added window-level Ctrl+L, Ctrl+F (dispatch `RevealJobsSearch`, then focus the search box locally once it exists) and Escape (close the open modal, else clear an active search; the search box no longer handles Escape itself, which removed a double `ClearJobsSearch`). Added the archive token meter and LLM quota meter to the header per the spec, muted by default and escalating at 80 and 100 percent or on the quota severity, plus an exclude-from-archive toggle in the reading pane for the selected job's scored candidate and an Excluded marker on Results rows. Open-in-browser needed no change: both intents already reach `TauriPlatformHandler::open_url` through the effect runner. A reducer-generated channel-2 fixture pins the modal payload.
Lessons Learned: A window keydown handler and an input keydown handler both firing for the same key is easy to miss in a test that counts dispatches; keep one owner per shortcut.
Refs: frontend/src/ipc/uiCommand.ts, frontend/src/components/ArchiveModal.tsx, frontend/src/components/AddUrlModal.tsx, frontend/src/components/StatusMeters.tsx, frontend/src/App.tsx, crates/harvester_ui_bridge/src/fixtures.rs, crates/harvester_ui_bridge/fixtures/ui_commands/show_archive_dialog.json

## 2026-09-15 - Harvester app icon from SVG source
Type: Implementation
Context: The desktop host shipped a 32 px, 16-colour placeholder `.ico`, so the window and taskbar showed a generic blob. The identity plan had chosen a funnel-and-pages metaphor but no mark existed.
Change: Drew the mark directly as SVG (`harvester-mark.svg`, a `currentColor` mono variant, and `harvester-icon.svg` on a dark tile), added `render.py` that rasterizes the tile with headless Edge and uses Pillow to write the 16 to 1024 px PNG ladder plus a seven-layer `.ico`, copying the Tauri icon set into `crates/harvester_ui/icons/`. The exe embeds the new icon through the existing `tauri-build` bundle-icon path; verified by extracting the resource from the rebuilt binary.
Lessons Learned: A build script that prints any `rerun-if-changed` makes Cargo watch only those paths. The host's script watched the lockfile alone, so a replaced `icon.ico` produced a "Finished" build with the old executable and old icon. Check the output timestamp before trusting a resource change.
Prevention: `build.rs` now declares `icons/icon.ico` as a rerun trigger.
Refs: assets/identity/source/render.py, assets/identity/source/identity-sheet.md, crates/harvester_ui/build.rs, crates/harvester_ui/icons/icon.ico

## 2026-09-16 - Phase 7 retirement run 1
Type: Implementation
Context: The Tauri desktop host had replaced the legacy desktop host, but the old host, its UI submodule, and its launch/statistics surfaces were still part of the repository's build and launch contracts.
Change: Removed the retired host from the workspace and VS Code configurations, removed its launch policy and script, narrowed launcher tests to Batch and Ui, removed submodule accounting from project statistics, and updated the architecture, threat model, README, and agent guidance for the supported Tauri host. The submodule directory remains until the user removes its git index entry.
Lessons Learned: A host retirement must be checked across workspace membership, default membership, launch policy, editor tasks, and reporting code; removing only the source crate leaves stale operational contracts behind.
Refs: Cargo.toml, scripts/lib/HarvesterLaunch.psm1, scripts/project-stats.ps1, docs/plans/Plan.TauriDesktopUi.md

## 2026-09-17 - Phase 7 retirement run 2
Type: Implementation
Context: The Tauri desktop host no longer needed the Win32 layout, tab navigation, full-corpus job view, or briefing body UI surfaces retained during coexistence.
Change: Removed those Win32-only core and IPC fields, retained the compiled briefing domain workflow, made the desktop job list the sole projection, removed summary-heading compensation, and regenerated the versioned snapshot fixtures.
Refs: crates/harvester_core/src/view_model.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_ui_bridge/src/snapshot.rs, frontend/src/components/ReadingPane.tsx

## 2026-09-18 - Phase 7 retirement run 3
Type: Implementation
Context: Prompt Lab and saved manual pre-triage decisions had no remaining UI
entry point, while prompt/context files and automatic filtering remain runtime
requirements.
Change: Deleted Prompt Lab and manual-override persistence, retained runtime
prompt metadata and context loading, added legacy-state tolerance coverage, and
removed the final snapshot strip path.
Refs: crates/harvester_core, crates/harvester_io/src/persistence.rs,
crates/harvester_ui_bridge/src/snapshot.rs

## 2026-09-18 - Phase 7 retirement run 4
Type: Implementation
Context: Desktop persistence still bypassed the shared effect boundary, and the
final desktop payload retained fields with no frontend consumer.
Change: Moved runtime snapshots into reducer-emitted effects serviced by the
runner's injected persistence sink, preserving newest-wins coalescing and
shutdown flush where the runner is dropped. Dry-run injects a no-op sink and
remains write-free. Removed the driver capture path, dead reducer-side loader
progress state, unused desktop headers and list metadata, unreachable manual
filter statuses and label, and the duplicate desktop view entry point. Retained
the throttled loader-progress message that drives the Loading articles progress
bar and ETA. Bumped IPC schema version and regenerated snapshot fixtures.
Refs: crates/harvester_core/src/effect.rs,
crates/harvester_io/src/effect_runner/, crates/harvester_ui_bridge/src/driver.rs,
docs/plans/Plan.TauriDesktopUi.md

## 2026-09-19 - Schema 2 archive exports and empty-export scan fix
Type: Bug Fix
Context: Downstream archive readers need the scraper's existing triage and
signal judgments without reparsing article bodies. A zero-document export under
a custom basename was later scanned as an article and failed with
`MissingFrontmatter`.
Change: Added canonical schema-2 archive blocks, escaped body markers,
provenance-aware annotations, and an in-file line-offset index including the
zero-document artifact signature.
Lessons Learned: Generated artifacts need a content signature even when their
normal payload is empty; filename-only exclusion is insufficient for custom
names.
Prevention: Keep index-only archives in shared exact-byte fixtures and verify a
subsequent corpus export excludes them by signature.
Refs: crates/harvester_engine/src/export.rs,
crates/harvester_engine/tests/output.rs,
crates/harvester_core/src/update/archive.rs, docs/ArchiveExportFormat.md

## 2026-09-20 - Archive selection coverage counters
Type: Implementation
Context: The portfolio needs to see how much of a bounded export window the
scraper held back, including articles without a loaded triage result.
Change: Added submit-time triage priority snapshots and bounded-export index
counters derived from the exporter-owned, filtered and canonicalized document
map. Added byte-exact bounded-export coverage and invariant/zero-export tests,
including distinct per-priority counts and the manual-exclusion reducer path.
Coverage is included in the completion log; corrupt cached priorities are
warned with their URL and retained in the `unavailable` invariant bucket.
Refs: crates/harvester_engine/src/export.rs,
crates/harvester_engine/tests/output.rs,
crates/harvester_core/src/triage.rs,
crates/harvester_core/src/update/archive.rs,
crates/harvester_io/src/effect_runner/dispatch.rs,
docs/ArchiveExportFormat.md


## 2026-09-23 - Incremental corpus preparation and in-memory summary hand-off
Type: Implementation
Context: Repeated intake refreshes and summary starts reread and prepared the same corpus,
including aggregate collection text that article triage did not use.
Change: Added a process-lifetime metadata scan index in the effect runner, download-ordered
window deltas with per-article preparation budgets, verdict-preserving pre-triage merges,
and refresh-aware settlement. Summaries now use triage-session text. Processing starts
load configuration once and re-prepare mismatched budgets before model dispatch; following
summaries reuse the snapshot. Effective template overlays participate in budget calculation.
Existing full-list tests use the full-window delta adapter; asynchronous configuration
fixtures complete the new handshake without deleting tests. The budget test
`triage_loader_respects_triage_budget` was migrated to
`triage_loader_respects_shared_summary_budget`. Run progress remains accumulated
in the reducer, including summary starts that no longer receive a disk-load message.
Refs: crates/harvester_engine/src/briefing/corpus_index.rs,
crates/harvester_core/src/update/processing.rs,
crates/harvester_core/src/update/tests/delta_tests.rs,
crates/harvester_engine/tests/corpus_scan_index.rs,
crates/harvester_io/src/effect_runner/tests.rs

Review follow-up: The index now selects the first filename match for each requested URL,
returns those matches in download order, and parallelizes cold reads and re-preparation.
The reducer waits for queued refresh demand and pending processing starts before dispatch,
preserves completed sessions on start failures, and accepts a missing ArticleTriage context
for standalone summaries. Context and overlay handlers, plus configuration fixtures, now
share their implementations. Index reset is requested atomically so the host does not wait
for a scan. Regression coverage includes duplicate URLs, pending refresh, completed-session
preservation, standalone summary configuration, and corpus-clear reset. The engine order test
is now `scan_tracks_new_changed_deleted_files_and_requested_order_excluding_archives`.
Prepared text remains in pre-triage after hand-off, leaving three copies where two
previously existed; sharing that text is a possible memory-use follow-up.

## 2026-09-23 - Shared model dispatch and current-key scoring
Type: Bug Fix
Context: Independent triage and summary limits plus unbounded scoring could exceed the
worker capacity. Scoring could also consume a historical summary or retain a score after
its upstream input changed.
Change: Added one reducer scheduler with scoring, summary, then triage priority and
admission order within each stage. Cache hits consume no request slot. The synchronous
budget and worker share an engine cap of 10; desktop still defaults to 3 and batch now
defaults to 10. Batch API buffering uses a separate session-call allowance, with both
settings logged as `[model-budget]`. Scoring admits pending work only with current-key
triage and summary results, retains an input digest, and replaces changed Completed or Failed
entries while refusing same-digest re-admission. Pending inputs update without another count;
in-flight and deferred entries keep their original request until it settles. Session-call
quota exhaustion halts dispatch for the process and leaves a visible restart warning.
Provider credit exhaustion and the existing consecutive-rate-limit threshold halt the
current run, then reset at the next explicit triage or summaries start. All halts fail
pending entries across all three stages; stale completions from replaced sessions do not halt.
Lessons Learned: A downstream queue needs both upstream provenance and its own admission
identity. Free slots must be allocated centrally, including after cache replay. Count
outstanding request IDs; preserving an in-flight score lets its paid result reach the cache.
Prevention: Added emitted-effect regressions for shared capacity, priority, admission order,
cache completion, historical-key rejection, changed terminal/in-flight scores, provider
halts and restart semantics, stale quota completions, view settlement after score replacement,
and deferred allowance separation. The renamed test
`changed_in_flight_score_settles_and_caches_old_request_before_readmission` replaces
`changed_in_flight_score_keeps_its_slot_until_old_completion_arrives`; the renamed
`scoring_uses_run_frozen_triage_key_after_live_metadata_changes` replaces
`scoring_rejects_triage_from_an_old_key`; and
`current_summary_key_uses_current_metadata_instead_of_historical_timestamp` replaces
`summary_cache_key_for_url_uses_parsed_rfc3339_order`. Existing tests were migrated, with no test files
or coverage removed. The renamed CLI test `llm_concurrency_defaults_to_worker_cap` replaces
`llm_concurrency_defaults_to_doubled_summary_parallelism`; completed-triage fixtures now
seed their current cache identity, and pipeline progress tests respect the shared slot.
The launch scripts still pass no concurrency setting and were left unchanged; Pester is
reserved for the coordinator. No live model calls, UI/IPC edits, or corpus changes.
Verification: `cargo build --offline`; `cargo test --offline -p harvester_engine
-p harvester_core -p harvester_io -p harvester_batch -p harvester_ui_bridge`
(engine 457 passed, 1 ignored; core 625; IO 106; batch 193; UI bridge 27);
`cargo clippy --offline --all-targets -- -D warnings`; and `cargo fmt` passed.
Final test totals: engine 458 (457 passed, existing `real_corpus_dry_run` ignored),
core 622 passed (baseline 610), IO 106 passed, batch 193 passed (baseline 191),
UI bridge 27 passed. No required Rust checks remain outstanding.
Refs: crates/harvester_core/src/update/model_dispatch.rs,
crates/harvester_core/src/update/model_dispatch_tests.rs,
crates/harvester_core/src/update/signal_candidate.rs,
crates/harvester_batch/src/runner/bootstrap.rs,
crates/harvester_batch/src/cli.rs, docs/Architecture.md

## 2026-09-24 - Identity-based unfinished-work summary
Type: Implementation
Context: Pipeline overlap needs completeness to survive window reloads and distinguish current-key results from stale or missing stage work.
Change: Added reducer-computed per-stage verdicts and a stored per-identity aggregate, call estimates, and the pure strict-threshold reprocess-notice evaluator. The reducer refreshes an article identity on completion, plus any identity affected by cache eviction, and rebuilds after metadata, cache hydration, window, or broad session changes; mutator revisions also catch briefing-owned quota halts and restored sessions. The classifier and dispatch share key builders, with per-pass context hashes and indexed triage aliases. Pending entries remain in progress even with a stale key snapshot; admitted work is excluded from `articles_with_work`. The retained notice test is `state::unfinished_work::tests::reprocess_notice_uses_strict_article_and_quota_thresholds`.
Verification: An included 10,450-member host-drain fixture with triage and summary caches measures article-completion reducer cost under the 40 ms budget and prints the prompt-version full-pass cost. The two existing host-drain tests remain unchanged. An explicitly ignored test prints the production-scale view cost and fails the 40 ms gate when run; this view-build cost predates the completeness summary and is an open, separately reviewed step before further pipeline work.
Refs: crates/harvester_core/src/state/unfinished_work.rs, crates/harvester_core/src/update/tests/unfinished_work_tests.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs, docs/Architecture.md

## 2026-09-25 - Reduce production-scale desktop view cost
Type: Bug Fix
Context: The original 10,450-article included-window fixture had no restored jobs or loaded triage session. A review scratch harness measured 19 ms for that jobless case, 172 ms after restoring 10,450 token-bearing jobs, and 555 ms with those jobs and a live triage session. Parallel test runs had also ranged from 20 to 47 ms even for the jobless case. The fixed host-drain budget remains 40 ms.
Change: Reused the live archive corpus for display, switched pre-triage coverage to borrowed iteration, and used the triage cache's current-metadata priority aliases. Added a reducer-maintained cache-derived archive score index refreshed after global input-revision changes and by content hash on triage cache writes and evictions. Triage and pre-triage sessions index URL lookups; jobs store their canonical archive URL key; a reducer-maintained job-token index preserves later-job precedence. The view and archive dialog use the same token-estimate helper. Empty-query job selection skips summary lookup, repeated filter-phase checks are hoisted, and the view reuses archive corpus and summary coverage for readiness checks. The two existing drain fixtures remain; the enabled included-window fixture now restores all 10,450 completed jobs, with loaded Triaging and Complete variants. Timing tests serialize with each other to remove test-file contention.
Lessons Learned: A jobless fixture hid canonical URL work, and an empty triage session hid linear per-URL scans. The original 18 ms result was not representative of restored production state. Archive scores and token identities need reducer-owned updates so view construction remains a read.
Prevention: Compare stored indexes against from-scratch job, triage, filter, cache, and archive computations after restore, replacement, manual decisions, and cache writes. Keep committed IPC fixtures unchanged and report the spread across repeated dev-profile timing runs rather than one best result.
Verification: Three final dev-profile runs of all six serialized host-drain tests passed with no ignores. View-build + comparison + projection totals in run order were 16/20/16 ms for the included window, 13/17/18 ms for loaded Triaging, and 19/22/22 ms for loaded Complete. The Complete median was 22 ms, above the 20 ms target but well below the fixed 40 ms budget; an earlier pre-final run reached 30 ms, so timing spread remains material. The two existing 9,475-job cases were 16/13/14 ms normal and 11/13/12 ms search. The article-completion reducer medians were 812/1012/818 microseconds; the prompt-version full passes took 493999/629959/623979 microseconds. `cargo build --offline`, `cargo test --offline -p harvester_core -p harvester_ui_bridge` (core 647, bridge 31; zero ignored), `cargo test --offline -p harvester_io -p harvester_batch` (IO 106, batch 193), `cargo clippy --offline --all-targets -- -D warnings`, and `cargo fmt` passed. Committed IPC fixtures passed unchanged.
Refs: crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/state/batch.rs, crates/harvester_core/src/triage.rs, crates/harvester_core/src/pre_triage_filter.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs

## 2026-09-25 - Reducer-owned waves, admission and run scopes
Type: Implementation
Context: Downloads and article-model stages need to overlap while retries, cached results and deferred replay retain consistent ownership.
Change: Added process-lifetime keyed sessions, identity-based per-run admission, bounded waves, downstream release markers and replay origins. Full, Resume and Continue scopes arm dispatch, freeze configuration once per run and settle automatically without host advance messages. Progress counts admitted cache hits, grows with waves and exposes total_is_final through IPC schema 10. Startup hydration leaves scoring unadmitted. Wave releases and initial reprocessing notices use engine_logging rather than the 50-entry activity feed. Pure collect-only batch cycles now request Continue before rearming, the sole batch-host migration brought forward; collect-only replay and empty-cycle tests cover automatic Terminal and later-cycle isolation.
Verification: Reducer walks cover three download bursts, 12/12/6 admission, independent stale-key and failure retries, non-blocking deferred replay, configuration reuse, hydration and monotonic progress. GUI/batch parity remains covered. Production-scale tests retain the 40 ms threshold. Indexed pending queues, identity indexes and changed-wave tracking replace repeated full-session scans; timing and size defaults are unchanged. View fixtures retain a genuinely open poll so active-run assertions remain meaningful with automatic settlement.
Final checks: cargo build, both all-target Clippy checks with warnings denied, cargo fmt, and frontend check/build/fmt passed offline or without dependency installation. The four-crate Rust suite passed 989 tests (581 core, 106 IO, 195 batch, 25 bridge unit tests; integrations: brave 2, desktop job-list mode 2, jobs 11, LLM usage 10, noop 1, persistence 3, pre-triage filter 11, reducer behaviour 14, triage orchestration 22, host drain cost 6), with zero failures or ignored tests. Frontend: 82 tests in six files. One earlier run hit the existing persistence debounce timing test while checks overlapped; the isolated full rerun passed without changing that test. Frontend test literals only gained total_is_final; controls were unchanged.
Test migrations: changed_digest_updates_pending_without_replacing_scoring_or_deferred -> changed_digest_preserves_pending_scoring_and_deferred_admission; load_progress_activates_loading_stage_with_intermediate_counts -> load_progress_counts_admission_instead_of_directory_scans; deferred_signal_rearm_does_not_enqueue_into_a_done_stage -> deferred_signal_rearm_starts_a_new_continue_run; rerun_resets_six_pending_stages_with_a_new_run_id_and_ignores_stale_sessions -> rerun_counts_current_cache_hits_under_a_new_run_id; advance_pulses_do_not_satisfy_the_post_dispatch_message_guard -> advance_pulses_cannot_overtake_configuration_or_article_loading; observation_counts_use_current_rearmed_epoch_not_historical_counters -> observation_counts_include_accumulated_rearmed_members; signal_candidate_cache_loaded_sweeps_eligible_summary -> signal_candidate_cache_loaded_leaves_scoring_unadmitted_until_run; triage_cache_hydration_sweeps_signal_candidates_after_metadata_and_summary_restore -> triage_cache_hydration_waits_for_explicit_scoring_admission. Existing test files and parity assertions remain.
Refs: crates/harvester_core/src/pipeline_waves.rs, crates/harvester_core/src/update/waves.rs, crates/harvester_core/src/update/pipeline_run/tests.rs, crates/harvester_core/src/update/pipeline_run/wave_tests.rs, crates/harvester_core/tests/triage_orchestration.rs, crates/harvester_batch/src/runner/tests.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs, docs/Architecture.md

## 2026-09-25 - Review fixes for batch admission and pipeline settlement
Type: Bug Fix
Context: Continue armed Batch API intake before polling, Stop stranded never-dispatched work, and unarmed rearm could leave Pending entries with no dispatcher. Scoring also recorded waves for rejected duplicate enqueue attempts.
Change: Continue is requested only on pure collect-only cycles. Intake keeps its single post-download triage hand-off; `--drain` requests no run. Unarmed rearm leaves entries Deferred while remembering replay members. Accepted Stop withdraws Pending triage, summary and scoring entries without marking failures, then lets in-flight results settle and remain cached. Scoring records admission and its wave only after enqueue succeeds. Removed unused progress plumbing and made the batch shim use indexed triage identities and stored unfinished classes without cloning prepared articles. Progress counting uses borrowed identity keys.
Lessons Learned: Run arming affects intake scheduling before configuration returns. Settlement requires pending work to have a dispatcher; Stop and unarmed replay must never create an unreachable queue. A replay test must replay an actual member in a fresh admission scope to exercise release markers.
Prevention: Added batch intake and drain cycle tests, a three-article Stop reducer test, a duplicate-scoring Resume assertion, and a budget-one dispatch-order test. Rewrote `rerun_counts_current_cache_hits_under_a_new_run_id` as `rerun_counts_current_triage_and_summary_hits_without_readmitting_scoring`. Strengthened `deferred_triage_replays_once_and_does_not_block_completed_wave_members`; temporarily removing the summary release-marker guard made it fail, and restoring the guard made it pass. No test file was deleted.
Verification: Offline build, four-crate Rust suite (993 passing tests), both all-target Clippy checks and cargo fmt passed. No IPC shape or frontend file changed in this review.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/runner/tests.rs, crates/harvester_core/src/update/pipeline_run/wave_tests.rs, crates/harvester_core/src/update/model_dispatch.rs, crates/harvester_core/src/update/waves.rs, docs/Architecture.md

## 2026-09-25 - Mid-download run start no longer waits for downloads to end
Type: Bug Fix
Context: In desktop testing, pressing Run triage + summaries while downloads were arriving logged `[processing-start]` at once, but triage began only after the last download, 30 seconds later. The processing start waited for refresh demand to go idle, and every finished download records new demand, so the start was deferred until intake ended.
Change: A processing start now waits only for its configuration and for an in-flight article load. It admits the articles already held, and the queued refresh is served afterwards and admitted as later waves. The idle-demand wait dated from the one-shot hand-off, when a start consumed the article list once and a queued refresh would have been missed.
Lessons Learned: A wait on "no pending demand" is starvation-prone under a steady producer. The reducer walks used bursts with quiet gaps between them, so they never exposed the stall; a test must keep demand arriving while each load is in flight.
Prevention: Added `run_requested_during_continuous_downloads_starts_triage_before_downloads_end`, which failed before the change. Rewrote `batch_and_processing_start_wait_for_pending_refresh_and_configuration` as `processing_start_waits_for_configuration_but_not_queued_refresh`, and `summaries_wait_for_queued_refresh_before_preparation_or_dispatch` as `summaries_prepare_through_one_load_despite_queued_refresh`; both assert the new ordering, and the later refresh is still admitted.
Verification: cargo build, the four-crate Rust suite (994 passing tests), both all-target Clippy checks and cargo fmt passed.
Refs: crates/harvester_core/src/update/processing.rs, crates/harvester_core/src/update/pipeline_run/wave_tests.rs, crates/harvester_core/src/update/tests/delta_tests.rs

## 2026-09-26 - Entity-index upsert bursts no longer freeze the desktop host
Type: Bug Fix
Context: In desktop testing, the UI froze for 55 seconds right after a mid-download run start. `engine.log` showed the reducer's triage dispatch at 05:48:33 but the matching `[llm-dispatch]` at 05:49:28, with no reducer activity in between. The desktop driver executes effects on its own thread. The run start reused 163 cached triages and 143 cached summaries in one reducer step, and each emits `UpsertEntityIndexEntry`. The entity-index worker queue was a 256-slot `sync_channel`, and the worker loaded and rewrote the whole index per upsert: 1.2 s per cycle for the real 11 MB, 9,696-entry index in the dev profile. About 50 sends overflowed the queue and blocked the driver for roughly a minute. Before overlapping stages, triage and summary cache hits arrived in separate steps and stayed under the bound, so the per-upsert rewrite cost was hidden.
Change: The worker drains every queued upsert and applies the batch with one load, merge and atomic write, still serialized on its thread. The queue is an unbounded channel, so effect execution never waits on disk. Replaying the burst against a copy of the real index, handing off 306 upserts took 0.2 ms instead of about a minute, and all were on disk within 2 s instead of about 6 minutes.
Lessons Learned: A bounded channel between the host thread and a slow worker turns worker cost into UI latency once one reducer step emits more than the bound. When stages overlap, per-step effect counts grow with the window, so a bound that held for one stage at a time no longer does. The first suspects (reducer cost, view build) were ruled out by replaying the real caches and history read-only against the reducer; that replay took 0.5 s for the same step.
Prevention: Added `entity_index_worker_writes_a_queued_burst_once`: 300 queued upserts produce exactly one index write and all 300 entries. It did not compile against the old per-message worker, which reported no write count.
Verification: cargo build, the four-crate Rust suite (995 passing tests), both all-target Clippy checks and cargo fmt passed. A temporary read-only replay against the real `output/` files confirmed the timings above and was removed.
Refs: crates/harvester_io/src/effect_runner/worker.rs, crates/harvester_io/src/effect_runner/mod.rs, crates/harvester_io/src/effect_runner/tests.rs

## 2026-09-27 - Batch and import hosts use reducer-owned pipeline runs
Type: Implementation
Context: Pipeline sessions and wave admission were reducer-owned, but batch and import still chose stage order through legacy orchestration and a new-job gate. Batch API intake also needed a host-selected policy that waits for downloads before its one triage hand-off.
Change: Batch intake now requests Full and pumps PipelineRunAdvance; recurring batch keeps overlapping intake, Batch API waits for downloads and releases one intake wave, and collect-only passes request Continue before deferred rearm. Drain disables arming and exits after its collection pass. Import requests Resume after import completion. Both paths settle through batch_status(). Startup metadata and the restored window are reduced before the first batch cycle reports a known unfinished count; the host prints the reducer-recorded reprocess notice after initial admission. Missing or empty API keys mark batch and import AI unavailable before run requests, so keyless Full runs poll and terminate without model work. Empty included windows admit an empty wave without disarming later arrivals. Removed inferred stage arming, BatchNextAction, TriageClicked, PrepareSummariesClicked, require_new_jobs_since, and the orchestration helpers. Added fake transport coverage for three partial collection cycles and exactly-once replay release. Documented Intake-first dashboard precedence and regenerated the changed run-progress UI snapshots.
Test migrations: The ten import-only settlement tests `import_cycle_does_not_settle_while_triage_in_flight`, `import_cycle_does_not_settle_while_triage_pending`, `import_cycle_settles_when_all_phases_drained`, `should_settle_import_cycle_when_idle`, `should_not_settle_import_cycle_when_in_flight`, `should_not_settle_import_cycle_when_summaries_pending`, `should_settle_import_cycle_when_complete_and_no_pending`, `should_not_settle_import_cycle_when_pre_triage_loading`, `should_not_settle_import_cycle_when_pre_triage_reviewing`, and `should_not_settle_import_cycle_when_pre_triage_ready_to_triage` now use the import trigger tests `import_resume_waits_for_import_terminal_without_owning_stage_settlement` and `imported_articles_enter_resume_run_and_reach_summaries`, with shared stage settlement covered by `triage_loading_is_never_reported_as_settled`, `batch_status_is_running_when_pre_triage_load_is_in_flight`, `batch_status_is_running_when_summary_article_load_is_in_flight`, `unrequested_review_work_does_not_enter_a_stage_queue`, and deferred batch settlement tests. `test_orchestration_dispatch_skips_settlement_in_same_iteration` maps to `batch_api_collects_replays_and_releases_summary_waves_once_across_three_cycles`; `batch_api_intake_after_collection_waits_for_all_downloads_and_hands_off_once` was renamed `batch_api_intake_waits_for_downloads_and_hands_off_once`; `new_jobs_gate_is_disabled_for_batch_api_single_shot_mode` maps to `single_shot_cycle_processes_unfinished_work_without_new_jobs`; `test_should_run_ai_orchestration_when_enabled_without_new_jobs_gate` and `test_should_not_run_ai_orchestration_when_no_new_jobs_since_baseline` map to `recurring_cycle_retries_a_failed_article_without_new_jobs`; `test_should_run_ai_orchestration_when_new_jobs_arrived_since_baseline` maps to `recurring_staggered_downloads_dispatch_triage_and_settle_once` and `batch_api_intake_waits_for_downloads_and_hands_off_once`; `drain_rearms_without_requesting_a_run_or_model_work_and_settles` maps to `drain_with_restored_startup_work_issues_no_model_request_and_terminates`, now asserting rearm emits no model or configuration effect; `drain_never_orchestrates_so_no_new_batches_are_submitted` was migrated to `drain_bootstrap_disables_unarmed_intake_refreshes`; and `batch_next_action_dispatches_triage_from_reviewing` maps to `unrequested_review_work_does_not_enter_a_stage_queue`. The former Resume-only bodies of `recurring_cycle_retries_a_failed_article_without_new_jobs` and `single_shot_cycle_processes_unfinished_work_without_new_jobs` were replaced under the same names with Full runs through `run_dispatch_loop` and a fake model; `keyless_full_dispatch_loop_polls_and_settles_on_each_cycle` covers active-run advance and repeat intake.
The reducer tests `triage_clicked_consumes_reviewing_pre_triage_into_triage_session`, `triage_clicked_consumes_ready_pre_triage_into_triage_session`, `triage_clicked_sets_current_working_corpus_to_unavailable_until_triage_completes`, `triage_clicked_emits_load_effects`, and `triage_clicked_emits_load_effect` now exercise Resume through `resume_run_consumes_reviewing_pre_triage_into_triage_session`, `resume_run_consumes_ready_pre_triage_into_triage_session`, `resume_run_sets_current_working_corpus_to_unavailable_until_triage_completes`, `resume_run_without_loaded_articles_emits_no_model_effects`, and `resume_run_triages_prepared_article`. `triage_clicked_while_active_is_noop` maps to `duplicate_resume_request_joins_active_run_without_duplicate_dispatch`; `triage_clicked_during_run_keeps_desktop_workspace_stable_after_legacy_navigation` maps to `duplicate_resume_request_keeps_desktop_workspace_stable_during_run`; `job_selected_during_run_keeps_desktop_workspace_stable_after_legacy_navigation` was renamed `job_selection_during_run_preserves_the_current_workspace`; and `triage_and_briefing_can_interleave` maps to `resume_run_enters_the_pipeline_after_briefing_readiness_failure`. `standalone_summaries_reprepare_before_dispatch_and_reject_wrong_budget`, `processing_start_waits_for_configuration_but_not_queued_refresh`, and `summaries_prepare_through_one_load_despite_queued_refresh` were migrated to `resume_reprepares_before_summary_dispatch_and_rejects_wrong_budget`, `resume_run_loads_the_current_window_before_triage`, and `resume_run_triages_and_summarizes_the_current_window`. `legacy_run_settles_and_resume_retries_failure_without_host_advances` was renamed `resume_run_retries_failed_work_in_a_new_run`.
Verification: `cargo build --offline`; `cargo test --offline -p harvester_batch -p harvester_core -p harvester_io -p harvester_ui_bridge` (batch 193; core 587; core integrations: 2 brave, 2 desktop job-list, 11 jobs, 10 LLM usage, 1 noop, 3 persistence, 11 pre-triage filter, 14 reducer behavior, 22 triage orchestration; IO 107; bridge 25 unit and 6 host-drain tests); `cargo clippy --offline --all-targets -- -D warnings`; and `cargo --offline fmt`. The earlier host migration regenerated UI snapshots with `UPDATE_UI_FIXTURES=1 cargo test --offline -p harvester_ui_bridge`; these review fixes did not change fixtures and did not regenerate them. No launchers or live model calls were used.
Refs: crates/harvester_batch/src/runner.rs, crates/harvester_batch/src/runner/bootstrap.rs, crates/harvester_batch/src/runner/dispatch_loop.rs, crates/harvester_batch/src/runner/reporting.rs, crates/harvester_batch/src/runner/tests.rs, crates/harvester_batch/src/import_mode.rs, crates/harvester_core/src/pipeline_waves.rs, crates/harvester_core/src/state/run_progress.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/processing.rs, crates/harvester_ui_bridge/src/fixtures.rs, crates/harvester_ui_bridge/tests/host_drain_cost.rs, docs/Architecture.md, docs/DecisionLog.md, docs/Spec.briefing-archive-alignment.md

## 2026-09-27 - Stop drains pipeline work and export follows run state
Type: Implementation
Context: Stopping an overlapping run must retain work already in flight while preventing new downloads, model requests, and downstream releases. Export must not split an active run's window or be blocked by work left unfinished after it settles.
Change: Finish Stop now drains the current download and model requests, withdraws undispatched work without failing it, terminalizes the run after settlement, and returns the session to Idle. The engine accepts the next run with a fresh cancellation token. Core gates archive open and submit on Active or Stopping state and includes `archive_enabled` and `run_state` in the versioned desktop snapshot.
Verification: `cargo build --offline`; `cargo test --offline -p harvester_engine -p harvester_io -p harvester_core -p harvester_ui_bridge -p harvester_batch` passed. Per-crate counts from the final test run: engine 459 (1 ignored), IO 107, core 671, UI bridge 31, batch 193. Both `cargo clippy --offline --all-targets -- -D warnings` and `cargo clippy --offline -p harvester_ui --all-targets -- -D warnings` passed, as did `cargo fmt`. Frontend `npm run check` passed (82 tests), `npm run build` passed, and `npm run fmt` reported no changes. UI fixtures were regenerated with `UPDATE_UI_FIXTURES=1`; no launchers or live model calls were used.
Review fixes: Active runs with closed admission still refresh the pre-triage window after downloads; only Stop drains suppress ordinary refresh and new intake. The engine now rejects enqueues after Stop until `StartSession` sends Resume. Stopping counts started, unfinished downloads and pending refresh demand. Export gate messages clear at settlement without erasing checkpoint saves. The idle-with-corpus snapshot now stops before the last in-flight triage result and drains that successful result through the reducer, leaving no synthetic failed summary activity.
Test migration: `accepted_stop_while_scoring_is_active_leaves_no_stage_active` -> `accepted_stop_drains_an_in_flight_score_before_terminalizing_the_run`; `accepted_stop_freezes_poll_run_while_pipeline_driver_is_idle` -> `accepted_stop_during_poll_drains_the_poll_without_ingesting_its_urls`; `accepted_stop_during_triage_leaves_skipped_stages_pending_and_never_dispatches_summaries` -> `accepted_stop_during_triage_drains_before_terminalizing_skipped_stages`; `urls_pasted_ignored_while_finishing` -> `urls_pasted_again_after_stop_drain` (now covers both during and after drain); `archive_clicked_after_triage_start_has_zero_pending_pre_triage_count` -> `archive_clicked_after_triage_start_is_gated_while_run_active` (retains the pending-count assertion after settlement). `pre_triage_refresh_after_triage_start_repopulates_pre_triage_without_mutating_active_triage` and `triage_rerun_after_complete_reuses_cache_when_available` were restored to their active-run forms; `compatible_triage_cache_hit_exports_the_stored_model_id` was substantially reworked under the same name. No test file was removed.
Refs: crates/harvester_engine/src/engine.rs, crates/harvester_engine/tests/engine_stop.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/update/pipeline_run/wave_tests.rs, crates/harvester_core/src/update/tests/archive_tests.rs, crates/harvester_ui_bridge/src/ipc.rs, docs/Architecture.md, docs/DecisionLog.md

## 2026-09-27 - Desktop Run is the single primary pipeline action
Type: Implementation
Context: The desktop needed one full pipeline action and a clear way to process known unfinished work after a run or Stop drain. Run controls, stage progress and export availability must reflect reducer-owned state.
Change: Run now requests a Full run; Process unfinished sends a payload-free Resume intent gated by the stored unfinished-work summary and AI availability. Removed PollSources from the desktop intent vocabulary, versioned IPC as schema 12, and added reducer-generated fixtures for overlapping stages, unfinished work, Stop draining, export availability and the reprocess notice. Stage rows support overlapping work, open totals show Waiting for articles without ETA, and the reprocess notice stays inline. Archive actions follow core export availability.
Verification: `cargo build --offline`; serialized `cargo test --offline -j 1 -p harvester_core -p harvester_ui_bridge -p harvester_batch` passed (597 core unit tests, 78 core integration tests, 27 bridge unit tests, 6 host-drain tests, and 193 batch tests); both requested Clippy commands, `cargo --offline fmt`, frontend `npm run check` (95 tests), `npm run build`, and `npm run fmt` passed. Fixtures were regenerated with a single `UPDATE_UI_FIXTURES=1` bridge test run. An earlier concurrent run triggered host-drain timing failures under test-process load; the isolated host-drain check and serialized complete suite passed. The IPC probe was not run.
Test migrations: No test files were removed. RunSurface's three-action test was split into Run, Resume and active/Stopping cases; the active case retains Stop dispatch coverage, and the reprocess fixture case retains muted-row coverage. App's PollSources dispatch test became `dispatches Run and Process unfinished through the restricted intent channel`; core triage-start view assertions now check their scenario-specific state alongside the lifecycle matrix test `desktop_run_actions_follow_lifecycle_unfinished_work_and_ai_availability`.
Review fixes: The reprocess notice now disappears when a run becomes Terminal. Waiting stages remain Active without a start timestamp until work is admitted; stages with no work return to Pending during Stop. Successful completions during Stop update progress counters before terminal settlement. The desktop fixture shape test includes the six new snapshots, and the primary Run button uses the shared hover styling.
Refs: crates/harvester_core/src/ui_intent.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/view_model.rs, crates/harvester_ui_bridge/src/fixtures.rs, frontend/src/components/RunSurface.tsx, frontend/src/App.tsx, docs/Architecture.md, docs/DecisionLog.md

## 2026-09-28 - Keyless replay benchmark for simplification baseline
Type: Implementation
Context: Later simplification phases need a repeatable measure of reducer, persistence, and desktop snapshot costs, plus a fixture that protects existing on-disk state and paid results.
Change: Split the batch host into a library and thin CLI entry point and added a provider and effect-sink seam for the keyless replay benchmark. The batch harness shares the production single-shot cycle dispatch, progress boundary, and final state writes; the desktop harness uses desktop startup and real 75 ms ticks. The report covers completion time, reducer time by cheap message kind, state-clone time as its own bucket, effect counts, successful private-file writes including per-call model replay records, desktop driver iterations and phase times, view builds, snapshots, synchronous canned effect handling, and persisted RSS sources skipped when more than five have entries. The clone remains in the batch inbox path so its planned removal can be measured. Formatting full messages in the batch loop would have hidden that cost, so both hosts use a cheap message kind. Held article URLs are removed from seen sets only in the benchmark copy so the real poll filters can rediscover them. The synthetic carry-over fixture checks rewritten restored jobs and links, both window-size pairs, current and stale paid results, and product-filtered RSS and Brave seen sets. The three paid-result RON stores now serialize in sorted-key order; this owner-approved byte-order change makes cache-hit rewrites byte-identical and stabilizes fixture comparisons.
How to run: `cargo run --offline -p harvester_batch --example replay_bench -- --host batch` or `cargo run --offline -p harvester_batch --example replay_bench -- --host desktop`. Pass `--source-dir` to select a copyable output folder, `--work-dir` to choose the private copy location, `--reuse-copy` to reuse a marked benchmark copy, and `--llm-latency-ms 1500` to model provider delay. The default work folder is `.local/bench/<timestamp>`. The benchmark measures synchronous model calls, while the launcher normally uses `--batch-api`; it does not measure provider batch submission and collection.
Refs: crates/harvester_batch/examples/replay_bench.rs, crates/harvester_batch/examples/replay_support/mod.rs, crates/harvester_batch/tests/replay_bench.rs, crates/harvester_batch/tests/fixtures/carry_over, crates/harvester_io/src/triage_cache_store.rs, crates/harvester_io/src/summary_cache_store.rs, crates/harvester_io/src/signal_candidate_cache_store.rs


## 2026-09-28 - Save paid results as they arrive and refuse unsafe stores
Type: Bug Fix
Context: Triage and summaries were saved only at settlement. Corrupt RON loads
could become empty stores, and concurrent full-clone rewrites could finish in
reverse order and replace newer paid results. Capacity eviction discarded old
paid work.
Change: Shared unlimited result storage, reducer-emitted incremental saves and
one ordered coalescing sink replace these paths. JSONL migration preserves the
RON backup, verifies before publication, and recovers torn tails to sidecars.
Store failures disable AI with a visible filename and reason; CLI intake continues
and returns non-zero. Every cache reader, including Batch API confirmation and
summary refresh, reads the new store.
Lessons Learned: Persistence must follow each accepted paid result rather than
session settlement. An unreadable legacy store is an error, never an empty
success. Concurrent full snapshots can lose data even when each write is atomic.
Prevention: Regression tests cover early reducer effects, coalescing deadlines,
explicit and shutdown flushes, crash recovery, migration byte preservation,
retention beyond 10,000 entries, visible refusal and new-store confirmation.
Store readers share an in-process append lock so tail recovery in the same host
cannot truncate a live write. Import now loads saved triage results too; it can
reuse them and refuses an unreadable triage store instead of overwriting its RON
with only that import's results.
Refs: crates/harvester_io/src/result_store/tests.rs,
crates/harvester_io/src/result_sink.rs,
crates/harvester_batch/tests/result_store_refusal.rs

## 2026-09-29 - Poll limits leave un-emitted entries unseen
Type: Bug Fix
Context: RSS and Brave applied their per-poll caps after marking every newly returned entry seen, so entries past the cap disappeared from later polls.
Change: RSS and Brave now mark only emitted URL-bearing entries as seen. RSS entries without a URL remain marked seen, preserving the prior behavior, and the stale dead-code allowance on `poll_rss_source` is gone.
Lessons Learned: A poll cap is an intake boundary, so seen-state must match the entries actually handed to the reducer.
Prevention: Added limit-one, two-poll regressions for both seen sets and strengthened `poll_rss_source_applies_max_after_dedup` to assert the next entry is returned by the second poll.
Refs: crates/harvester_engine/src/rss_seen_set.rs, crates/harvester_engine/src/brave_seen_set.rs, crates/harvester_engine/src/source_poll.rs, crates/harvester_io/src/effect_helpers.rs

## 2026-09-29 - Stop preserves intake for the next Full run
Type: Bug Fix
Context: Poll workers persist seen-set changes before their completion message reaches the reducer. A poll finishing after Stop therefore lost its URLs, and queued downloads cancelled before starting were not present in the persisted successful-job list.
Change: The reducer captures late poll URLs and never-started queued downloads in a pending-intake list included in the existing runtime-persistence snapshot. Startup restores it; Full ingests the list before polling, while Resume leaves it pending.
Lessons Learned: Persisting source cursors before reducer intake needs an explicit recovery channel for results that arrive after intake closes. Stop-cancelled work needs the same durable path as late poll results.
Prevention: Regression walks cover Stop, persistence, simulated restart, Full ordering, Resume behavior, old state files, and queued downloads cancelled before their first progress event.
Refs: crates/harvester_core/src/effect.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/polling.rs, crates/harvester_io/src/persistence.rs, post_stop_poll_urls_persist_and_full_run_reingests_before_polling_after_restore, stop_preserves_downloads_that_were_queued_but_never_started

## 2026-09-29 - Desktop and command-line starts share one output lock
Type: Bug Fix
Context: Separate GUI and batch lock files let the two hosts enter the same output folder concurrently, risking overlapping persistence and corpus writes.
Change: Both hosts and the IPC probe now use `.harvester.lock`. Metadata identifies the host, and a refusal names the holder, PID, start time, and lock path. The desktop keeps its pre-window dialog, and the command-line path returns a non-zero failure with the same message.
Lessons Learned: Lock metadata is part of the user-facing conflict report; file existence alone does not identify whether or who is using the output folder.
Prevention: A two-direction public-contract test checks both host identities, holder details, and release when each guard is dropped. `--force-unlock` retains its override behavior.
Refs: crates/harvester_io/src/run_lock.rs, crates/harvester_batch/src/runner.rs, crates/harvester_ui/src/host.rs, desktop_and_command_line_share_lock_and_report_holder_both_directions

## 2026-09-30 - Pending intake respects completed download history
Type: Bug Fix
Context: A stopped run could preserve a queued URL while its worker completed successfully, or a late poll could return a URL already downloaded by another source. Clearing URL deduplication for every pending URL then downloaded it again.
Change: Full-run intake checks each pending URL against job history. Successful or non-cancelled failed jobs block replay; URLs with no job or only cancelled jobs can be retried. A success during Stop removes its URL from pending intake. Stop writes a runtime snapshot only when it adds pending intake, and batch cycle persistence writes the reducer's pending list.
Lessons Learned: A durable retry queue needs the job outcome as well as the source seen set. A queued reducer stage alone does not prove a worker never started.
Prevention: Reducer regressions cover a restored successful job, a stopped queued job retried once, and Stop without a pending-list change. The replay harness clears a copied briefing checkpoint so held articles retain their original fetch times and still enter the processing window.
Refs: crates/harvester_core/src/state/ingest.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_batch/examples/replay_support/mod.rs, crates/harvester_batch/tests/replay_bench.rs

## 2026-09-29 - Host AI availability rejects blank API keys consistently
Type: Bug Fix
Context: The desktop and command-line bootstraps made their own environment checks, and the OpenAI provider accepted whitespace-only keys as configured.
Change: `harvester_io::host_bootstrap` now owns the shared missing, empty, and whitespace key check used by both hosts. `OpenAiProvider::from_env` also rejects blank values while preserving the provider's existing error messages.
Lessons Learned: Availability policy belongs at the shared host boundary so both executables disable AI in the same state before they can schedule model work.
Prevention: Bootstrap regressions cover missing and blank values on the desktop and command-line paths; provider tests cover the empty-value error without reading an existing key.
Refs: crates/harvester_io/src/host_bootstrap.rs, crates/harvester_batch/src/runner/bootstrap.rs, crates/harvester_ui/src/host.rs, crates/openai_provider_kit/src/openai.rs

## 2026-09-30 - Keyless reconciliation of collected Batch API results
Type: Implementation
Context: A collected manifest snapshot can contain the only durable copy of a paid result. Batch API retirement required confirmation of every successful collected record in the append-only result stores.
Change: A temporary keyless reconciliation tool matched manifest-frozen keys against result-store JSONL, with nine temporary-folder regressions for validation, provenance and read-only behavior. The owner confirmed all 33 successful signal-candidate records with no missing, invalid or outstanding records. The tool and its tests were removed in the same phase after that check authorized retirement.
Refs: crates/harvester_io/src/result_store.rs, docs/plans/Plan.Simplification.md

## 2026-09-30 - Removing dry-run eliminates seen-state side effects (bug 1)
Type: Bug Fix
Context: The former dry-run polled sources and marked returned entries seen despite not downloading them.
Change: Removed dry-run and the other batch-only modes with the Batch API. Default command-line invocation now polls, downloads, processes synchronously and exits. The fixed launcher has no runtime arguments. The owner first confirmed every successful collected result through the temporary read-only reconciliation, then its example and support code were removed.
Lessons Learned: A preview that invokes a stateful poller cannot promise a read-only run. Collected does not mean persisted: confirm paid results by exact frozen keys before removing their recovery path.
Prevention: The real CLI regression runs with no flags in a temporary folder and verifies exactly one poll, terminal settlement, persistence and exit. The synchronous processing regression also verifies a successful triage result without a mode flag.
Refs: crates/harvester_batch/src/cli.rs, crates/harvester_batch/src/runner.rs, cli_with_no_flags_polls_one_cycle_persists_and_exits, default_cycle_processes_unfinished_work_without_new_jobs

## 2026-09-30 - Quiet downloads no longer exhaust an iteration cap (bug 8)
Type: Bug Fix
Context: Dispatch and browser-import loops counted 100 ms receive timeouts toward a 10,000-iteration cap, failing legitimate long-running work.
Change: Both loops use the shared 60-second monotonic no-progress watchdog. A received message or in-flight operation resets the idle deadline. Only a full period with neither condition fails, and engine_logging records the stuck pipeline/import operation and phase. Startup hydration uses the same watchdog.
Lessons Learned: Poll count measures loop scheduling, not progress; quiet active operations must be distinguished from pending work that cannot dispatch.
Prevention: Dispatch and import regressions survive 10,010 quiet in-flight iterations. Deterministic watchdog tests cover quiet downloads beyond the former elapsed cap, deadline reset by messages and a full idle duration after in-flight work ends. Preserved Stop, wave-overlap, ordering and synchronous-priority tests remain.
Refs: crates/harvester_batch/src/no_progress.rs, crates/harvester_batch/src/runner/dispatch_loop.rs, crates/harvester_batch/src/import_mode.rs, crates/harvester_core/src/state/run_progress.rs

## 2026-09-30 - Phase 4 review preserves synchronous contracts
Type: Bug Fix
Context: Batch API removal dropped mixed tests protecting the synchronous quota clamp and summary-wave barrier, and progress paints still supplied zero cost.
Change: Rewrote the mixed tests to pin the clamp and same-step release after every triage member settles. Progress paints and resumes now use the worker-reported synchronous session cost. Removed unused host runtime data, sender parameters and the single-variant wave policy; active-run admission still permits overlapping downloads. Restored released provider changelog history and recorded the breaking API removal in 0.4.0 without the unused multipart dependency feature.
Lessons Learned: Removing an execution path requires separating its feature-specific assertions from the shared contracts in mixed tests. Session usage must reach every progress refresh, including resumes after diagnostics.
Prevention: Regressions cover zero-budget dispatch, both clamp limits, a two-member triage barrier, dashboard and heartbeat costs, and quiet imports past the former iteration cap. The launch test keeps its executable-with-spaces assertion while expecting the fixed policy's empty argument list.
Refs: crates/harvester_core/src/update/model_dispatch_tests.rs, crates/harvester_core/src/update/pipeline_run/wave_tests.rs, crates/harvester_batch/src/runner/live_progress.rs, crates/harvester_batch/src/import_mode.rs, scripts/tests/HarvesterLaunch.Tests.ps1

## 2026-09-30 - Retire aggregate briefing, stale-summary refresh and concatenated export
Type: Implementation
Context: The owner retained article processing and archive export while retiring unused aggregate and command-line workflows.
Change: Removed aggregate/stream/history requests, stale-summary refresh, concatenated export, replay provider lookup and Prompt Lab overrides. Summary settlement retains paid results without issuing aggregate work. JSONL and RON migration skip retired prompt entries with a store/count warning. The corpus marker lists only archives; corpus schema 1 and IPC schema 12 remain. Live summary fixtures now enter through triage wave release, and manual pre-triage decisions live in fixture support. Existing disk artifacts are untouched.
Refs: crates/harvester_core/src/update/test_support.rs, crates/harvester_core/src/update/tests/summary_settlement_tests.rs, crates/harvester_io/tests/retired_summary_entries.rs, crates/harvester_engine/src/corpus_manifest.rs, docs/plans/Plan.Simplification.md

## 2026-09-30 - Preserve archive marker coverage and classify retired paid-result entries
Type: Bug Fix
Context: Review of the uncommitted feature removals found archive marker coverage lost with the concatenated exporter, and retired JSONL prompt entries misreported as malformed data.
Change: Retargeted the marker regression to archive writes and refreshes, shared unknown-prompt detection between RON and JSONL, and asserted aggregated retirement warnings separately from malformed-line diagnostics. Polling tests use Full Run; unreachable corpus-clear fixtures/tests and obsolete deprecation allowances are removed. Added elapsed formatting coverage and reconciled the test ledger.
Lessons Learned: Removing a feature's test can accidentally remove coverage of a surviving public output contract. Retired identifiers are an expected compatibility case, not malformed records.
Prevention: Test the surviving output-producing path and assert warning classification with file/count context. Track the linked-page chain and retired snapshot workaround for the later desktop cleanup.
Refs: crates/harvester_engine/tests/output.rs, crates/harvester_io/tests/retired_summary_entries.rs, docs/plans/Plan.Simplification.md

## 2026-09-30 - Desktop render contract and unused feature removal
Type: Implementation
Context: The supported page did not consume workspace/trends state, article previews or linked-page download controls, while entity-index updates still generated disk work after model results.
Change: Removed trends/entity-index state and I/O, linked-page completion and worker paths, indirect intake, preview payloads and legacy geometry effects. Audited all frontend consumers and bridge projection: the snapshot now exposes 23 top-level fields and one SummaryMarkdown body key under IPC 13. Regenerated all fixtures, including completion notices and AI unavailability, with full projection comparison. Selected links still resolve through core. Old downloaded paths still load, but runtime saves omit them; legacy geometry remains readable and desktop geometry stays distinct. Removed the unread provider-alert and token-total state, triage formatter and poll-quota warning. Search focus is frontend-local, with its IPC intent retired.
Refs: crates/harvester_core/src/view_model.rs; crates/harvester_ui_bridge/src/snapshot.rs; crates/harvester_ui_bridge/src/ipc.rs; crates/harvester_io/src/persistence.rs; removed_desktop_intents_fail_closed; desktop_snapshot_pins_only_rendered_fields; selected_job_keeps_extracted_links_after_completion; old_link_paths_load_but_runtime_saves_drop_them_and_preserve_geometry

## 2026-09-30 - Avoid whole-state compatibility work on every runtime save
Type: Bug Fix
Context: Carrying forward retired downloaded paths normalized every old and new link URL on every save, even when the old state contained no paths. Work grew with the whole runtime-state file.
Change: Removed path carry-forward. Runtime saves deserialize only pending intake and geometry settings, skipping the old completed-job collection without allocating its jobs or links. Existing path-bearing files remain readable; the next reducer snapshot drops their paths.
Lessons Learned: Compatibility reads should follow the surviving contract. Preserving ignored data can add seconds to routine saves when nested records trigger repeated parsing and allocations.
Prevention: Regressions load old paths and verify they disappear on runtime save, and save successfully over an incompatible old completed payload while preserving pending intake and desktop geometry.
Refs: crates/harvester_io/src/persistence.rs; old_link_paths_load_but_runtime_saves_drop_them_and_preserve_geometry; runtime_save_ignores_old_completed_payload_and_preserves_settings

## 2026-10-01 - Slim runtime persistence and lazy extracted links
Type: Implementation
Context: Whole link collections dominated runtime-state persistence after each successful download.
Change: Added a confined per-article JSON link store, a link-free persistence projection, reducer-emitted selection loading and download link writes. Startup migration preserves a byte-identical verified backup before publishing links and slim state. Interrupted writes retry idempotently; malformed link records are skipped with contextual logging. Both geometry pairs and pending intake survive. IPC 13 and archive bytes stay unchanged.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_io/src/article_links.rs, crates/harvester_io/src/effect_runner/tests.rs, crates/harvester_batch/tests/replay_bench.rs

## 2026-10-01 - Recover missing saved fetch times from corpus frontmatter
Type: Bug Fix
Context: The February saved-state data gap hid 22 jobs; the earlier corpus investigation found frontmatter fetch times for 9 and no article files for 13.
Change: Startup I/O recovers valid missing timestamps through CorpusScanIndex using canonical article identity. Unrecoverable jobs keep the existing hidden-count note, remain persisted and block duplicate URL intake. The checked-in carry-over fixture has two dated jobs and leaves 0 hidden; focused tests exercise recovery from 2 missing dates to 1.
Lessons Learned: Missing optional metadata in older state does not mean the downloaded work can be discarded. Recover from the durable article when available and retain the URL identity when it is not.
Prevention: Startup regression tests cover frontmatter recovery, hidden counts, restart survival and duplicate-intake blocking for jobs without article files.
Refs: crates/harvester_engine/src/briefing/corpus_index.rs, crates/harvester_io/src/host_bootstrap.rs, startup_recovers_frontmatter_fetch_time_and_lowers_hidden_count, job_without_article_stays_hidden_survives_restart_and_blocks_redownload

## 2026-10-01 - Preserve restored state without trapping runtime saves
Type: Bug Fix
Context: Backup mismatch and parse failure blocked every later runtime save; unrecoverable dates repeated a full content scan at every startup. Late empty link replies could erase session links.
Change: Preserve unique dated byte-identical backups and return one-line notices through reducer messages and the existing rendered status. Persist one-time frontmatter-only recovery through PersistRuntimeState. Skip empty link writes, merge restored links, ignore failed/stale-empty replies, and gate geometry migration. Queue normal link publications on the persistence worker before their runtime snapshots.
Lessons Learned: A preserved backup is evidence of one source version, not a permanent veto on future versions. Recovery needs a persisted completion marker even when some records cannot be repaired. Empty asynchronous results cannot safely replace newer resident data.
Prevention: Regressions cover restores, corruption, backup preservation and notices, empty writes, recovery on second startup, link reply races and geometry migration gating. Keep fixture byte comparisons and reducer/effect assertions alongside disk tests.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_io/src/host_bootstrap.rs, crates/harvester_io/src/persistence_worker.rs, crates/harvester_core/tests/persistence.rs, crates/harvester_engine/src/briefing/corpus_index.rs

## 2026-10-02 - Restore phase 7 save speed and drain quota-limited replays
Type: Bug Fix
Context: Desktop verification found 102–112 second slim-state saves, minute-long completion stalls and a replay stuck with nine requests left.
Change: Consume discarded completed jobs through typed RON deserialization (measured saves fall from 86–94 seconds to 0.48–0.55 seconds on 11,262 records). Avoid no-op scheduler mutations that repeatedly invalidate the entire unfinished-work aggregate. Enqueue paid-result flush fences rather than waiting on the host loop; rejected model effects return terminal completion messages. Release the quota tracker before rejection reporting reacquires it for usage: the first rejected request formerly deadlocked the remaining nine. Preserve the benchmark copy's historical checkpoint, lowering it only enough to admit held articles. Add worker/host timing logs and nine regression tests; replace one existing writer test's fixed startup sleep with publication acknowledgements without removing its assertions. Offline build, the full workspace suite (1,263 passed, two ignored), both Clippy gates and formatting pass.
Lessons Learned: A smaller file can deserialize much more slowly when an omitted field selects a generic parser path. Mutating accessors have invalidation costs even when the assigned value is unchanged. Completion reporting must never reacquire a held lock. A benchmark copy's processing window is part of its workload, not disposable setup state.
Prevention: A 12,000-job/link-file save test locks the backup and preserves recovery sentinels; occupied-slot and halted-dispatch ticks retain aggregate revisions; blocked persistence/result writers cannot hold up completion delivery; ten quota rejections report both completion and usage; the pipeline settles with unfinished articles. Both replay hosts preserve historical scope and source bytes. Full real-corpus copies finish in 8.21 seconds (desktop) and 21.33 seconds (batch); deliberately reopening historical work terminates at the 1,000-call quota in 78.79 seconds.
Refs: docs/plans/Plan.Simplification.md (phase 7 performance regression verification), crates/harvester_io/examples/runtime_save_bench.rs, crates/harvester_io/src/persistence.rs, crates/harvester_core/src/update/model_dispatch.rs, crates/harvester_engine/src/llm/handle.rs, crates/harvester_io/src/result_sink.rs, crates/harvester_batch/tests/replay_bench.rs

## 2026-10-03 - Desktop run-stage bars show remaining work this run actually does
Type: Implementation
Context: The owner's desktop run had about 25 new articles in a 158-article window, but the model-stage bars still used the full window total. The synthetic replay had no reused results, so it did not expose that inflation.
Change: Model-stage progress now excludes work settled without a model request at admission. The count carries the denominator because the bar compares queues across stages and no longer conveys the stage's own fraction; this reverses the reasoning in "Compact desktop run stage rows" from 2026-09-10. Reuse is resolved at admission so a reusable result does not wait behind queued work.
Lessons Learned:
- A remaining-work display must define what happens to withdrawn work, or Stop leaves the backlog large and the estimate counting forever.
- A progress denominator must say whose work it counts. Work satisfied from saved results belongs to an earlier run.
- Lazily applied cache hits queue behind slot-bound work, so instant reuse requires resolving it at admission.
- Replay tests need representative data, including reuse, to catch this.
- Counts recomputed from long-lived sessions lose members when sessions are pruned; per-run counters must accumulate identities themselves.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/components/RunSurface.test.tsx, crates/harvester_core/src/run_progress.rs, crates/harvester_core/src/update/waves.rs, crates/harvester_core/src/update/reuse.rs, crates/harvester_core/src/update/pipeline_run/reused_work_tests.rs

## 2026-10-03 - Restore saved desktop results and export without another run
Type: Bug Fix
Context: Simplification bug 6 left archive annotations, priority coverage and summary export dependent on live sessions. After restart, priorities, Results and reading summaries disappeared even though paid results were saved; Last 24h also lacked hashes before the checkpoint, and the tab/article selection was lost.
Change: Added one reducer-owned saved-results index over the display scope, fed by startup metadata and stores. Views and window-bound archive consumers share current-key results and stored model provenance; export bodies and estimates retain newest-any-key summary resolution. Startup loads overlays before metadata and supplies keyless model defaults. Slim optional fields remember tab and article, using the existing worker debounce and shutdown flush. Reading-pane wording distinguishes missing current summaries from unavailable AI through the existing snapshot field.
Lessons Learned: A completed session is processing history, not durable result availability. Current-key display and any-key export are distinct policies that must be explicit even when they share an index. A window-filtered metadata message cannot reconstruct Last 24h before the checkpoint. Startup tests must drive the host clock and deferred refresh as the desktop does.
Prevention: Regression tests hydrate without a run, cover stale/compatible keys and checkpoint/clock changes, compare actual archive bytes with a canned post-run export, exercise optional-field compatibility and close flush, and extend the unchanged carry-over fixture. Archive fixture hashes and the whole-root test count are reconciled in Phase 8 notes.
Refs: docs/plans/Plan.Simplification.md (Phase 8 notes), crates/harvester_core/src/update/tests/saved_results_tests.rs, crates/harvester_io/src/effect_runner/restart_tests.rs, crates/harvester_batch/tests/replay_bench.rs, frontend/src/components/ReadingPane.test.tsx

## 2026-10-04 - Align restart results with export window and avoid late navigation
Type: Bug Fix
Context: Phase 8 review found undated window articles missing from saved-result export inputs and startup selection restoration navigating after Run began, alongside duplicated rules and repeated index/view work.
Change: Follow corpus frontmatter window semantics, preserving undated selection, annotations, priorities and coverage while keeping undated jobs hidden. Discard pending selection restoration during a run. Share pre-triage inclusion and keyed/keyless model defaults/resolution; gate paid-session fixture adapters to tests. Compare new summaries against the prior newest timestamp, retaining store-order tie-breaking for equal/older writes; borrow metadata/scoring results, avoid redundant global-revision rebuilds and replace nested URL searches with a lookup. Standardize the reading-pane placeholder spelling and move restart tests beside their module.
Lessons Learned: Export coverage must derive window membership from the same source as the exporter, rather than job-list visibility. Deferred startup navigation loses its authority when a run starts. Hash-map iteration tie-breaking requires a fallback when a write is not strictly newer.
Prevention: Reducer regressions cover missing/malformed dates, late hydration and summary ties/growth/replacement. A host regression compares actual keyless defaults with keyed configuration using an in-memory provider. Manual-exclusion fixtures exercise the existing article-load reply rather than rebuilding directly.
Verification: Required offline build, full root suite (1,285 passed, two ignored), both Clippy gates and Rust formatting pass. Frontend check (117 passed), build and formatting pass. No prior test names disappeared; all seven archive fixture hashes are unchanged. GUI/probe checks were excluded by the task.
Refs: crates/harvester_core/src/update/tests/saved_results_tests.rs, crates/harvester_core/src/state/saved_results.rs, crates/harvester_io/src/effect_runner/tests.rs, docs/plans/Plan.Simplification.md (Phase 8 review fixes)

## 2026-10-04 - Compact command-line stage progress
Type: Implementation
Context: Scheduled runs need a readable progress surface that follows the same work counts as the desktop, without another host-owned stage projection.
Change: Replaced the dashboard and session-counter projection with a pure six-line formatter reading reducer-owned run-progress stages. The header keeps elapsed time, session cost and the Ctrl+C hint; five stage rows show remaining new work or done counts while stopping, failures and waiting statuses. Terminal I/O retains cursor recovery and redraws; plain output reports stage-status transitions, the start of stopping, changed forced updates and 60-second heartbeats, suppressing identical lines. Count-only changes wait for those updates. Removed verbose/ASCII options and their per-pass transcript. Renamed checkpoint options with hidden compatibility aliases and kept the checkpoint filename, poll summary, cycle-start notices and import reporter. Golden strings, real reducer transitions, cursor/heartbeat/session-cost tests and CLI integration assertions cover the new surface. Cost tests now exercise the real header formatter instead of a duplicate test-only implementation.
Verification: Offline build, batch tests (91 library plus six integration), whole-root tests (1,278 passed, two ignored), all-target Clippy with denied warnings, formatting and batch replay pass. The plan records benchmark measurements and the complete named test reconciliation. Terminal readability still merits a human morning-run check.
Refs: crates/harvester_batch/src/progress/block.rs, crates/harvester_batch/src/progress.rs, crates/harvester_batch/src/runner/live_progress.rs, crates/harvester_batch/src/runner/reporting.rs, crates/harvester_batch/src/cli.rs, docs/plans/Plan.Simplification.md

## 2026-10-04 - Bound redirected progress and avoid desktop view rebuilds
Type: Bug Fix
Context: Redirected output printed every count change and repeated forced frames, while each paint rebuilt the full desktop view just to read run progress. The stopping hint also omitted the second-interrupt hard exit and open intake hid Pending/Failed labels.
Change: Plain progress now compares a status-only signature, emits status transitions, the start of stopping, changed forced frames and 60-second heartbeats, and suppresses identical lines. Added read-only AppState::run_progress_view(), using the existing RunProgress::view; the desktop view embeds the same accessor output. The stopping header describes the immediate second-interrupt exit; only Active article stages can show Waiting for articles. Normalized the five review-flagged working files to LF.
Lessons Learned: A small command-line display should request only its needed snapshot. Progress logs should track status transitions rather than item counts, and forced paints still need duplicate suppression.
Prevention: Regression tests cover count throttling and heartbeat freshness, duplicate forced/resume/final paints, immediate stopping, status-only signatures including Waiting, Pending/Failed golden strings, the stopping hint, Unicode display-width clipping at 20 columns with the last column reserved, and accessor equality with the embedded desktop snapshot. Added four batch tests and one core test; the plan lists every name and reconciles the HEAD inventory.
Verification: Required offline build, full root suite (1,278 passed, two ignored), all-target Clippy with denied warnings, cargo fmt and fmt --check passed. The requested keyless batch replay completed in 14.022 s against the recorded 14.096 s baseline, with 18 progress lines and no identical consecutive repeats. It made 98 canned model calls versus the baseline's 102, so this is not an identical-work timing comparison; the cause of that call-count difference remains unestablished. No provider or scheduling policy was changed. The earlier 14.096 -> 16.879 s regression was attributable to full desktop view construction during paints; the shared small accessor removes that work.
Refs: crates/harvester_core/src/state/run_progress.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_batch/src/runner/live_progress.rs, crates/harvester_batch/src/progress/block.rs, crates/harvester_batch/src/progress.rs, docs/plans/Plan.Simplification.md, .local/bench/20261004-183351/report.json

## 2026-10-07 - Desktop archive meter counts selected saved results
Type: Implementation
Context: The meter switched from the triage set to the selection when scoring settled, producing a roughly 300-to-110 jump, and token counting did not answer the owner's question.
Change: Added an article-count meter over the selected saved results with no fallback, a reducer-owned startup-readiness record, manual exclusions held as reducer state, and IPC 15.
Lessons Learned:
- A display that falls back to a broader population when its own data is missing produces spikes; showing zero with a hint is more honest.
- Startup projections need one readiness record with explicit pending, empty and failed outcomes, not per-consumer flag checks.
- "Loaded" is not "resolved": the corpus scan arrives before pre-triage, and unresolved pre-triage defaults to included.
Refs: docs/plans/Plan.ArchiveCountMeter.md, crates/harvester_core/src/update/tests/mod.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_core/src/update/tests/archive_meter_tests.rs, exclusions_survive_scoring_session_changes, override_fingerprint_is_unchanged_for_the_same_set, idle_meter_count_equals_dialog_default_export_count, startup_message_orders_never_over_count, excluded_scored_article_is_not_counted_between_scan_and_pre_triage, selection_restore_waits_for_initial_pre_triage_resolution, empty_output_folder_startup_reaches_ready_with_zero, prompt_context_failure_reads_unavailable_with_zero, meter_ignores_out_of_window_and_non_actionable_scores, mid_run_count_grows_monotonically_while_scoring_is_pending, selection_restores_after_refused_startup_result_store, selection_restores_after_missing_or_blank_startup_model, selection_restores_after_startup_prompt_context_failure, selection_restore_waits_for_every_pending_startup_input_even_after_failure, crates/harvester_io/src/host_bootstrap.rs, hydrate_empty_output_folder_records_empty_article_window, hydrate_state_from_disk_reduces_exclusions_before_startup_replies

## 2026-10-07 - Archive redundancy benchmark review fixes
Type: Bug Fix
Context: The selected-index benchmark omitted seven smaller-family retellings, its document-membership test lived in an example that cargo test did not run, and shared empty-text hashes appeared as copy candidates.
Change: Added six report-only pairs and doc 23 to the Australia incident-reporting family after checking fixture titles/slugs and the harvested articles; deliberately updated the identity-grouping snapshot. Moved header-only membership parsing and its test into the pure report module. The corpus report lists empty clean text separately as an extraction failure, and the plan records that it must never fold. Shared artifact-filtered filename ordering between exporter and metadata scanner without changing export parsing; clarified and tested that only the scanner accepts missing fetch dates.
Lessons Learned: A shared hash can identify extraction failure rather than syndicated content. Read-only measurements must state their tolerance differences from production readers, and overlapping rollup families cannot be summed as independent retellings.
Prevention: Keep membership checks in the crate test suite, pin per-family measurements in the golden snapshot, and verify shared path changes against the existing byte-exact export fixtures.
Verification: Offline build, core tests (581 passed), engine tests (416 passed, one existing ignored), both read-only examples, all-target Clippy with denied warnings, and cargo fmt passed. The grouping report matches the golden snapshot at 197 groups; the corpus report confirms 584 articles and all 197 exported documents, with empty text x16 separate from interstitial x3 and YouTube boilerplate x2. Existing archive-export fixture bytes are unchanged.
Refs: crates/harvester_core/src/signal_key_merge/report.rs, crates/harvester_core/tests/signal_key_merge_golden.rs, crates/harvester_core/examples/archive_redundancy_report.rs, crates/harvester_engine/tests/archive_window_metadata.rs, crates/harvester_engine/tests/output.rs

## 2026-10-11 - Align archive parsing and fold diagnostics
Type: Bug Fix
Context: Fold-enabled exports silently changed malformed-article handling while the archive-window metadata scan counted articles the exporter could not parse; canonical representative URLs also missed saved raw-URL signal keys in submit logs.
Change: Both archive readers share the same parse-and-log exclusion rule, independent of a fold report. Present but malformed fetch dates remain included, and unavailable representatives retain surviving-member promotion. Submit diagnostics resolve the selected raw URL before reading its signal key. Updated format examples and restored the four flagged Rust files to LF.
Lessons Learned: Optional observability data must not govern the export population. Canonical group identities need an explicit mapping back to raw storage keys for accurate diagnostics.
Prevention: Migrated the metadata regression and added bounded public-export coverage for missing and empty required fields, absent frontmatter, both fold-report paths, promotion and the coverage/fold-count invariants. Retained direct LF sanitising coverage because line-based frontmatter cannot carry LF in a parsed title.
Verification: Offline build, crate tests (core 585, engine 424 with one existing ignored, I/O 154), all-target Clippy with denied warnings, cargo fmt and fmt --check passed. All seven original export fixtures remain byte-identical. The desktop host_drain_cost checks are flaky against their 40 ms budget on this machine, independent of this change: three runs on the change failed once, three runs on the previous commit failed twice (different production-scale cases each time). A later full workspace run passed (1,326 tests). No performance code or budget was changed.
Refs: crates/harvester_engine/src/export.rs, crates/harvester_engine/src/briefing.rs, crates/harvester_engine/tests/archive_window_metadata.rs, crates/harvester_core/src/update/archive.rs, docs/ArchiveExportFormat.md

## 2026-10-11 - Deterministic same-event archive grouping
Type: Implementation
Context: Distinct scoring slugs kept repeated coverage of one event in the archive despite exact-key collapse.
Change: Added pure slug normalization, compound/alias folding, class-specific object thresholds, explicit period/year/version vetoes and complete-linkage grouping in byte-sorted lead buckets. Reconciled alias and event noise in one scoped table, preserving older access-restriction prefixes. Activated the golden merge targets and deliberately replaced its reviewed snapshot; added 158 paired vocabulary coverage witnesses and regressions for representative election, per-key exclusions, merged view rows and pinned export membership. Migrated the pending-scoring meter test and proved that an early arriving key can regroup 3 groups into 2 while meter/dialog/export counts agree. Review refined dotted generations, generation-before-size, letter-suffixed versions and short fiscal markers; singular sale is ordinary object evidence and period words never lead. The structural name rule split the required Vistra family, so Astera Labs, Trade Desk and Palo Alto Networks use explicit compounds instead. Golden expectations now pin eleven real cache pairs plus compatible marker/amount forms; the cache remains read-only. Added identical-content folding in both export modes, excluding empty clean text. Review restored per-canonical-key dupes_count (group size minus one), retained final-representative outcomes and logged removed copies separately from corpus size. Centralized the empty-text digest beside its producer and reset permutation inputs independently.
Measurements: The committed fixture measures 197 -> 150 groups (47 fewer, 23.9%; Vistra 13 -> 1, Foxconn 9 -> 1, Reflection 9 -> 5, Amazon 10 -> 6, FTC 5 -> 1); all requested targets met, none lowered. The 2026-10-11 read-only benchmark measures 129 -> 105 groups (24 fewer, 18.6%; previously 104): the corrected grammar separates its 2028 revenue target from FY31, while Vistra's 4-2-billion and 4-2b slugs still merge. Fourteen document-based separation cases, 33 key-only cases (15 marker vetoes), ten synthetic merge targets and 158 paired vocabulary witnesses pass. These are selected-index measurements, not counterfactual exports. The 2026-10-11 content-hash remeasurement found the same 584 window articles and three shared-hash groups: empty text x16, verification interstitial x3 and YouTube boilerplate x2. The two non-empty candidate groups were extraction failures, with zero real syndicated copies; empty text is excluded. The historical 197-document export had zero shared-hash groups. The later 129-document archive had no overlap with that window and zero exported duplicate groups, so it does not remeasure the original export.
Lessons Learned: Establish fold observability before pruning. Complete linkage prevents chained evidence from joining different stories; explicit markers and per-class thresholds protect their boundaries. Version and fiscal-marker grammar must cover the slugs the scoring model writes. Coverage witnesses guard vocabulary presence but do not prove that every generated boundary isolates its entry. Set-dependent grouping makes truthful live counts non-monotonic, while the dialog pin keeps one export consistent. Alias compatibility can share a vocabulary table without turning alias-only prefixes into event noise; the alias itself also skips ai/new/the/doe/says when choosing its actor. Shared regulator/country leads remain a documented over-merge class; the sparse probe separation witness does not resolve richer shared evidence. Export membership and key membership answer different questions: content twins in other key groups do not enlarge a row count, and count labels must identify their population.
Prevention: Migrated the content-twin regression, extended the merged-key regression to below-threshold rows and added an engine digest-contract test; no existing test was deleted.
Verification: Same-event grouping: offline build, golden tests (4 passed), core suite (600 passed), full workspace suite (1,341 passed, two existing ignored), all-target clippy with denied warnings, cargo fmt and fmt --check passed. Core 585 -> 598 -> 600 after review, engine 424 unchanged (one ignored), I/O 154 unchanged; no existing test removed. Both review workspace runs passed all six host_drain_cost timing checks. The final additional Palo Alto name-evidence guard passed in the golden and core reruns. During grouping verification, neither the read-only cache nor either archive was written, and output/archive.md was not read. Final content-fold and review-fix verification: cargo build, full workspace tests (1,350 passed, two existing ignored), all-target clippy with denied warnings and cargo fmt --check passed; crate suites passed with core 608, engine 425 (one ignored), I/O 154. No output file was written; no launcher or live LLM API was used.
Refs: crates/harvester_core/src/signal_key_merge.rs, crates/harvester_core/tests/signal_key_merge_golden.rs, crates/harvester_core/tests/fixtures/signal_key_merge/rule-table-cases.json, crates/harvester_core/src/update/tests/archive_meter_tests.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/tests/signal_candidate_tests.rs, crates/harvester_core/src/signal_candidate.rs, crates/harvester_engine/src/llm/replay.rs, docs/Architecture.md

## 2026-10-12 - Download and run timing at the host boundary
Type: Implementation
Context: Run throughput needed a keyless baseline before changing scheduling or provider policy.
Change: Added per-job step timings on every engine completion, optional provider headroom in model metadata, and a shared host-boundary run timeline with per-stage request and wave-release summaries. Both host loops observe reducer results; core exposes existing identifiers, settlement and wave membership through read-only accessors. Added configurable synthetic model concurrency to replay_bench and a local-stub download benchmark. Scheduling, retry policy, launch policy and article/marker generation remain unchanged.
Lessons Learned: Read individual releases from the wave ledger because one reducer step can release several waves. Completion timing reconstructs download execution intervals without adding progress events. Preserve missing headroom as unknown, and ignore malformed headers independently. Stop can settle in one reducer step; read its settled status even when the resulting phase is Idle. Associate download hand-offs with the observed run so late completions cannot contaminate the next run.
Refs: crates/harvester_io/src/run_timeline.rs, crates/harvester_engine/src/engine/timing_tests.rs, crates/harvester_engine/tests/job_timing.rs, crates/harvester_engine/examples/download_bench.rs, crates/openai_provider_kit/tests/openai.rs

## 2026-10-12 - Keep timing diagnostics independent of execution
Type: Bug Fix
Context: Review found Windows socket inheritance could crash the local download benchmark before its report, and diagnostic locks and outcome inference could disrupt or mislabel runs.
Change: Set accepted stub sockets to blocking mode, tolerate client resets and thread faults, and report before returning benchmark failures. Recover poisoned timeline locks and send poll completion before measuring it. Log flat headroom and failure labels, truncate job URLs, and stamp job completion once. Derive stopped and provider-halted outcomes from existing state through read-only accessors, preserve the original duplicate dispatch timestamp, and remove clock-resolution assumptions for instantaneous fetch/decode stubs.
Lessons Learned: Accepted sockets can inherit nonblocking mode on Windows. Diagnostics must not prevent functional completion messages; a click name is not evidence the reducer accepted it. Same-step stopped settlement leaves no completion notice, whereas normal settlement creates one.
Prevention: Retain regression coverage for poisoned poll/download forwarding and rejected model completion, ignored Stop clicks, provider halt from real reducer results, duplicate dispatch duration, and terminal batch dispatch-loop summaries. Repeat the local benchmark on Windows.
Follow-up: Capture 429 response headroom during rate-limit retry work: the current public `LlmError::RateLimited { retry_after_secs }` has no additive metadata slot. Interrupted batch runs still exit on Ctrl-C without a terminal timing summary; shutdown behaviour is unchanged.
Verification: `cargo build --offline`, the requested six-crate offline test suite (1,383 passed, two existing ignored), both offline all-target Clippy checks with warnings denied, and `cargo fmt` passed. The subsequent added real-state settlement test and extended ignored-Stop test passed with all 14 timeline tests. Three default local download benchmark runs reported wall_ms=679/680/677, max_concurrency=1, failures=0, attempts=12 and bytes=98304. These are synthetic sequential baselines, not live-run throughput evidence. No launcher, live provider, IPC probe or full workspace test was run.
Refs: crates/harvester_engine/examples/download_bench.rs, crates/harvester_engine/src/engine/timing_tests.rs, crates/harvester_io/src/run_timeline/tests.rs, crates/harvester_io/src/effect_runner/tests.rs, crates/harvester_batch/src/runner/tests.rs

## 2026-10-13 - Faster model throughput with measured run timing and rate-limit adaptation
Type: Implementation
Context: Model stages dominated desktop run time; measurement and rate-limit safeguards
preceded raising the desktop default budget from 3 to 10, matching the command-line host.
Change: Added per-job timing, provider headroom and a shared `RunTimeline` in `harvester_io`.
Both hosts log `[run-timing]` and `[run-timing-waves]` in `engine.log`; the reducer gains no
clock. Worker-side rate-limit retry permits at most three retries, honours Retry-After up
to 20 s, otherwise waits 2/4/8 s with jitter, and keeps the in-flight request alive during
Stop. The reducer-owned effective cap halves on pressure (floor 1), rises by 1 after ten
consecutive clean completions and resets to the configured budget each run. Halting counts only
exhausted retries; stage priority and once-per-stage admission remain unchanged.
Measurements: The 2026-10-13 desktop checkpoint took 137 s versus about 214 s before,
with more new articles (108 versus about 89). Downloads are now the critical path: one at a time,
112 s summed fetch time and the last download at 119 s. The model tail was 18 s versus
about 150 s; 299 model requests had zero failures, no model rate limits or retries and
no cap changes. Synthetic `replay_bench` at 2500 ms model latency fell from 83.2 s to
33.1 s as concurrency rose from 3 to 10; it measures model-stage scaling only.
Follow-up: The owner deferred parallel downloads with a per-site cap on 2026-10-13;
the estimated resulting run time is 50-65 s, unverified. Per-download host-cost work
(double runtime snapshots, the 20 ms engine-event poll and host-loop `EnqueueUrl` DNS)
was dropped: reducer `JobDone` took 1.8 s, `FetchOutcomeClassified` 1.9 s and `EnqueueUrl`
hand-off 4.6 s per run, under about 10 s total, partly overlapping other work.
Lessons Learned: Measure before optimizing: the measurements moved the critical path
from model stages to downloads. Reducer-owned admission preserves stage priority where
a worker-side gate would not.
Verification: The implementation hand-offs record passing keyless builds, relevant tests,
Clippy and formatting, plus a passing desktop IPC probe after the budget change. This
documentation close-out was checked against architecture and code; no builds or tests
were run. Full workspace `cargo test` remains for when parallel-download work resumes.
Refs: commits c5cf29d, 89b7aa1, d4f14de; docs/plans/Plan.FasterRuns.md;
crates/harvester_io/src/run_timeline.rs, crates/harvester_io/src/effect_runner/mod.rs,
crates/harvester_io/src/host_bootstrap.rs, crates/harvester_engine/src/engine.rs,
crates/harvester_engine/src/llm/handle.rs, crates/harvester_core/src/state/llm.rs,
crates/harvester_core/src/update/model_dispatch.rs,
crates/harvester_core/src/update/llm_completed.rs,
crates/harvester_batch/examples/replay_bench.rs

## 2026-10-15 - Archive diagnostics and visible completion through the list filter
Type: Bug Fix
Context: An export accepted 157 selected articles but produced neither a new archive nor
a checkpoint, with no completion or failure in the log. The owner waited over a minute
before closing the app. A separate corpus-only export and the owner's retry with
diagnostics succeeded; the original intermittent failure remains unconfirmed.
Change: Added bounded export phase/progress logs, worker and result-delivery logs, and
checkpoint write logs. Early export returns and unwinding report the phase and last
article path. After an archive's matching checkpoint save succeeds, select and persist
the Since checkpoint list mode, so a Last 24h view no longer obscures completion.
Lessons Learned: Dismissing the export dialog only submits work; unchanged list contents
do not establish export success or failure. Record boundaries across both file export
and checkpoint persistence before attributing a silent failure to app shutdown.
Prevention: Reducer regressions cover successful empty-list projection and persisted mode,
plus export failure, checkpoint failure, superseded saves and checkpoint-free exports.
Verification: Keyless offline default and desktop builds passed, along with 120 core
archive tests, 28 exporter tests, two I/O archive tests, the desktop list integration
test, both all-target Clippy checks with warnings denied, and formatting. The desktop
executable was rebuilt for the owner's retry; no live API call or launcher was run.
The owner subsequently confirmed a successful export and deferred further investigation
until the failure recurs.
Refs: crates/harvester_core/src/update/tests/archive_tests.rs;
crates/harvester_engine/src/export.rs; crates/harvester_io/src/effect_runner/dispatch.rs

## 2026-10-18 - Compact run glance with a disclosure for run details
Type: Implementation
Context: The desktop Run panel's stage table and 50-entry activity feed pushed the
workspace down for the whole run. The owner wanted a calm one-row default with the
detail one click away.
Change: During a run the panel header shows six decorative hairline bars and a chevron
inside one disclosure button. The bars use the table's remaining-work percentages and
the shared stage-state rule for their track colour, and Loading is a track-only bar.
The details region stays mounted as an empty `hidden` element while collapsed. The ETA
clock runs only while expanded and refreshes in a layout effect on expansion. A shared
probe-mode helper starts the probe page expanded.
Lessons Learned: Compact markup must not reuse the full view's `data-stage` and
`.stage-*` hooks. It sits earlier in DOM order, so first-match test helpers would
silently bind to it. The probe page must keep the heavy view on by default, pinned by an
App test, or the frame gate quietly measures less while still passing. A disclosure that
keeps a stable empty `hidden` region lets `aria-controls` resolve without rendering the
hidden content. When a track colour encodes state, the table and the compact bars need
one rule. `--muted` must still apply to a zero-total Pending stage in warning, so the
rule is split into a precedence function plus a shared muted predicate.
Verification: Frontend check (162 tests), build and format passed. Every baseline
RunSurface test title remains. The keyless IPC probe passed, with gated cases flat
against the pre-change baseline and identical envelope sizes. The owner approved the
compact glance and its tints by eye.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/components/RunSurface.test.tsx,
frontend/src/ipc/probeMode.ts, frontend/src/App.test.tsx, frontend/src/styles/workspace.css;
commits 59f9780, ad8c1bc

## 2026-10-24 - Reset the download URL cap at each run start
Type: Bug Fix
Context: A long-running desktop session failed 52 downloads with "quota exceeded: max urls per session (500) reached". The engine worker's URL counter lived as long as the process, so it summed all runs since launch.
Change: Renamed `SessionQuotas` to `RunQuotas` (`max_urls_per_run`), added `QuotaTracker::reset` and an `EngineCommand::ResetRunQuota` reached through `EngineHandle::reset_run_quota`. `handle_pipeline_requested` emits `Effect::ResetDownloadQuota` ahead of the run's other effects when it begins a new run; the effect runner forwards it to the engine. The engine logs `[download-quota] run quota reset previous_urls=N`. Removed the never-enforced byte and token limits.
Lessons Learned: "Session" in a long-lived desktop host means process lifetime unless something resets it; a quota needs an explicit boundary that matches its purpose. Here the boundary was already in the reducer (run begin), so the reset goes through an effect, not engine-side guessing such as idle detection.
Prevention: `reset_starts_a_new_run_allowance` (tracker), `run_quota_reset_admits_urls_after_exhaustion` (engine end to end), and `unarmed_full_run_settles_and_next_full_polls_again` now pins one reset per new run and none for a request during an active run.
Refs: crates/harvester_engine/src/quota.rs, crates/harvester_engine/src/engine.rs, crates/harvester_engine/tests/quota.rs, crates/harvester_engine/tests/job_timing.rs, crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_core/src/update/pipeline_run/tests.rs

## 2026-10-24 - Archive export looked dead while scanning a cold corpus
Type: Bug Fix
Context: Pressing Archive and submitting the dialog appeared to do nothing. The log showed both attempts stalled in the `collect-files` phase, which took about 1 s on 15 and 19 Oct. On 2026-10-24, the first read of each of 13,906 article files cost about 6 ms. Opening a file without reading it stayed fast, and repeat reads within about a minute were fast, which points to per-file scanning on first read (likely Defender; this needs admin access to confirm). A cold scan took 89-94 s. The UI gave no feedback, and the still-enabled button let a second export start.
Change: Core records the in-flight export request (`begin_archive_export` / `finish_archive_export`). The view disables Archive and shows "Exporting archive..." while it runs. A click during an export is ignored with an `[archive-gate] ... reason=export-in-flight` warning. Failure shows "Archive export failed: <reason>" until the next open. In the engine, `ordered_archive_window_paths` now excludes artifacts by name only; `read_archive_window_doc` skips renamed exports by their leading marker, so each article is read once per scan instead of twice.
Lessons Learned: The single-read change does not shorten a cold scan: measured on the real corpus, the window scan still took 94 s cold and 1.3 s warm, because the old second read hit a warm cache. Per-file first-read cost dominates, so the effective lever is reading fewer files (only the archive window), not reading each file once. Measure the hypothesis on real data before promising a speed-up. Separately, any background action that can take more than a second needs a visible in-flight state in the reducer.
Prevention: `archive_export_in_flight_disables_archive_and_shows_progress_until_completion` and `archive_export_failure_reenables_archive_and_reports_reason_until_next_open`. The existing renamed-artifact cases in `archive_window_metadata.rs` and `triage_archive_zero_documents_matches_fixture_and_is_excluded_from_next_export` pin the moved exclusion.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/view_builder.rs, crates/harvester_core/src/update/tests/archive_tests.rs, crates/harvester_engine/src/export.rs

## 2026-10-30 - Runs silently skipped AI work after the session token budget ran out
Type: Bug Fix
Context: With the desktop app open for several days, the third daily run exhausted the 2M-input-token LLM session quota. Later runs downloaded articles but dispatched no model requests; the core's `SessionQuota` halt failed every admitted article immediately, and the run still settled as "completed" with a normal "Run finished" notice. The user suspected the OpenAI API.
Change: LLM quotas became per-run (`LlmQuotaTracker::reset_usage`, `LlmCommand::ResetUsage`, driven by the renamed `ResetRunQuotas` effect). Run start clears all model-dispatch halts and zeroes the displayed usage. `RunCompletionNotice` gained `ai_stopped_message`, logged as `[run-terminal] outcome=ai_halted`, and the desktop renders it as "Run stopped early" with a warning border. New snapshot fixture `run_stopped_by_ai_budget`.
Lessons Learned: A guard that refuses work must surface at the level the user looks at (the run outcome), not only in per-article failure reasons and logs. Architecture.md promised a "restart warning" that no code produced; stale safety documentation hid the gap.
Prevention: `run_budget_halt_is_reported_and_cleared_by_the_next_run`, `run_quota_halt_resets_when_the_next_run_starts`, `reset_usage_starts_a_fresh_run_allowance`, `reset_usage_clears_totals_and_reopens_every_limit`, and the RunSurface "stopped early" test.
Refs: crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_engine/src/llm/handle.rs, frontend/src/components/RunSurface.tsx; DecisionLog 2026-10-30

## 2026-10-30 - Runs reported success while every Brave source failed
Type: Bug Fix
Context: The Brave Search API started returning 402 Payment Required mid-run. All 23 Brave sources failed in that and later runs, but the run settled as `outcome=completed` with a normal "Run finished" notice; failures were only `[source-poll]` log warnings and a failed count on the Scanning sources stage, which the compact run view hides.
Change: `RunProgress` keeps each failed source with its error; `RunCompletionNotice.source_failure_message` summarizes them grouped by error; the desktop shows it as a warning detail line. Brave HTTP errors now name the action (402 plan and billing, 401/403 API key). New snapshot fixture `run_finished_with_source_failures`; IPC 17.
Lessons Learned: Same lesson as the AI-budget halt the same day: any degradation that loses intake or processing must reach the run outcome, not only the log. A per-stage failure count is not enough when the stage view is collapsed by default.
Prevention: `failed_sources_are_summarized_on_the_run_notice`, `run_without_source_failures_has_no_source_message`, `fetch_maps_402_to_billing_hint`, and the RunSurface failed-sources test.
Refs: crates/harvester_core/src/run_progress.rs, crates/harvester_io/src/effect_helpers.rs, frontend/src/components/RunSurface.tsx; DecisionLog 2026-10-30

## 2026-10-30 - Brave searches limited to once per 20 hours per source
Type: Implementation
Context: Brave Search API usage exceeded the free $5 monthly credit. A per-source analysis of 29 runs showed same-day repeat runs (feature testing) were the main multiplier, and "past week" sources returned 63-79% already-seen URLs.
Change: New `BraveSearchLog` (engine) persisted as `.brave_search_log.ron` (io). `handle_brave_source_poll` skips a source searched within 20 hours and emits the new `Msg::SourcePollSkipped`; the reducer records it as a `SourcePollStat` with `skipped: Some(reason)`, run progress counts it as scanned, and the poll summary prints "skipped (...)". A search is recorded once Brave returns HTTP success. `HARVESTER_FORCE_BRAVE_SEARCH` overrides. The sources file was also edited by hand (outside git): six weak sources merged into three and every Brave `count` raised to 50, which costs nothing because Brave bills per request; backup at `output/.sources.ron.bak-2026-10-30`.
Refs: crates/harvester_engine/src/brave_search_log.rs, handle_brave_poll_skips_source_searched_recently, forced_brave_poll_ignores_a_recent_search, handle_brave_poll_fails_with_missing_env_var, skipped_sources_count_as_scanned_not_failed, skipped_sources_are_counted_and_show_their_reason; DecisionLog 2026-10-30

## 2026-11-05 - Bound idle desktop view rebuilds
Type: Bug Fix
Context: The always-on 75 ms UI tick caused an unconditional full view rebuild, using about 60% of a core while idle.
Change: Tick-only driver iterations with no effects now rebuild at most once per second; other iterations retain immediate view updates.
Lessons Learned: An inexpensive clock message can become costly when it repeatedly triggers an expensive derived view.
Prevention: Keep time-sensitive view refreshes at the host boundary and count actual view builds in driver regression tests.
Refs: crates/harvester_ui_bridge/src/driver.rs, clock_only_ticks_refresh_at_most_once_per_second, non_tick_message_always_builds_a_view, tick_with_reducer_effect_always_builds_a_view, first_clock_only_iteration_builds_a_view, ticks_during_active_pipeline_always_build_a_view, tick_with_pre_triage_refresh_always_builds_a_view; DecisionLog 2026-11-05

## 2026-11-26 - Archive export read the corpus before applying the checkpoint
Type: Bug Fix
Context: The reported export spent 93 seconds reading and parsing 17,981 root Markdown files to find 662 articles in the checkpoint window. The header had a faint working message and no completion notice.
Change: The archive worker snapshots root scan hints, verifies each candidate fingerprint, and reports checked-file progress. The desktop shows immediate opening feedback and keeps the archive result visible across checkpoint saves. Dialog timing logs share a request ID from the click gate through bridge delivery.
Lessons Learned: Filtering after a full read preserves coverage but pays the first-read cost for every file. Moving a filter ahead of I/O requires proof for each file and the same parsed date and cutoff as the full read.
Prevention: Byte comparisons after adds, rewrites and deletes, the fingerprint fault check and a temporary-corpus benchmark cover the fast path. The tests cover a length change with the original modification time restored and verify that a triage load leads to actual skips on export. Reducer tests cover request gating, and reducer-generated snapshots exercise notice rendering across the IPC boundary.
Refs: crates/harvester_engine/tests/archive_export_read_hints.rs, crates/harvester_engine/examples/archive_read_hints_benchmark.rs, crates/harvester_io/src/effect_runner/tests.rs, crates/harvester_core/src/update/tests/archive_export_progress_tests.rs, frontend/src/App.test.tsx

## 2026-11-27 - Stored keys for both launch policies
Type: Implementation
Context: The batch and desktop launchers need to start unattended under the owner's Windows account.
Change: Both launchers request stored keys and both hosts read them during runtime startup. The batch reports credential status and the poll worker reports legacy Brave key fields while retaining every supported source.
Lessons Learned: Integration tests run production binaries, so a unit-test stub alone cannot guard credential access. RON bare strings require explicit compatibility when a field also accepts `Some` or `None`.
Refs: docs/plans/Plan.MorningBatchRun.md, real_batch_binary_without_launch_flag_never_reads_credentials, raw_entry_capture_handles_production_shape_and_skips_unknown_types

## 2026-11-27 - Keyless startup and launcher review fixes
Type: Bug Fix
Context: The launcher test could run a real build, keyless startup reported an unsuccessful credential lookup, and Brave refusals could flood poll notices.
Change: The launcher resolves its default build by name. Keyless startup reports that no lookup was requested, and recent Brave sources still skip. Brave refusal details are scrubbed, flattened and capped at 200 characters.
Lessons Learned: Capturing a PowerShell function body bypasses command mocks. Status and polling order need to reflect whether a lookup or search was attempted.
Prevention: The launcher tests guard Cargo with a shim and pin the executable path, process environment and empty argument handling. The batch binary test checks keyless status, and poll tests cover recent searches plus refusal text in both notices and logs.
Refs: scripts/tests/HarvesterLaunch.Tests.ps1, crates/harvester_batch/tests/stored_keys.rs, crates/harvester_io/src/effect_helpers.rs

## 2026-11-27 - Morning archive publication and window review fixes
Type: Bug Fix
Context: Phase 4 review found that Windows replacement could fail with a default reader open, housekeeping could block publication, and fold and metadata selection could disagree with the archive window.
Change: Both publication paths share a replacing rename with bounded permission retries. Stale-file deletion and kept-copy reuse tolerate individual filesystem failures. The reducer filters fold members before promotion, and the metadata scan uses the same half-open bounds as export.
Lessons Learned: On Windows, clear the staging file's temporary attribute before moving its name, and keep cleanup armed until replacement succeeds. Apply window bounds to election members as well as representatives before generating archive annotations.
Prevention: Windows tests hold readers across replacement and cover attributes, failed retry cleanup, and housekeeping failures. Reducer and metadata tests cover election order, empty groups, and the window boundaries.
Refs: crates/harvester_engine/src/persist.rs, crates/harvester_io/src/archive_publication_tests.rs, crates/harvester_core/src/update/tests/archive_dialog_submit_tests.rs, crates/harvester_engine/tests/archive_window_metadata.rs

## 2026-11-27 - Morning archive window and gate
Type: Implementation
Context: The morning brief needs to replay unconfirmed fetched windows and recover when publication outlives the checkpoint write.
Change: The reducer joins target observation and checkpoint hydration, reconciles the intent against the trailing index, and waits for a durable window before intake. The gate uses current-run facts, the shared signal selection, and per-target failure streaks. Desktop checkpoint writes retain the portfolio map.
Lessons Learned: The confirmable publication bound and the desktop checkpoint have separate owners. Saved publication intent bridges a crash between replacing the target and saving the checkpoint. Individual failure provenance matters because a quota halt can leave genuine failures and skipped articles in the same batch.
Refs: crates/harvester_core/src/morning_archive.rs, crates/harvester_core/src/update/morning.rs, crates/harvester_io/src/archive_observation.rs, docs/plans/Plan.MorningBatchRun.md

## 2026-11-27 - Checkpoint recovery and morning gate review
Type: Bug Fix
Context: An undecodable portfolio record blocked checkpoint resets, while the effect runner treated an I/O read failure as an empty checkpoint.
Change: Read-only loads recover the desktop checkpoint when possible. Writes move malformed bytes to a dated backup before applying edits. A morning with a checkpoint I/O read failure stops before intake. The gate reports every failed stage for an excused article, including whether other backlog still blocks publication.
Lessons Learned: A parse failure permits preserving the original bytes and recovering individual fields. An I/O failure leaves the durable record unknown and must prevent reseeding. Apply the production checkpoint merge in simulations that exercise crash recovery.
Prevention: Regression tests cover CLI resets, backup-name collisions, transient read failures, late morning configuration, scored summary excusal, and multiple failures on a blocked morning.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_core/src/update/tests/morning_archive_tests.rs

## 2026-11-27 - Batch archive output contract
Type: Implementation
Context: An unattended batch needs a stable outcome when it publishes an archive, skips an empty selection, or loses the worker reply.
Change: The batch host configures the archive window before hydration replies, waits for the reducer's publication and checkpoint outcome, and emits one final result line after flushing and persisting. Lost replies use the target's validated index and kept-file details recorded during publication. A results flush failure preserves an earlier export reason. The contract child uses a canned provider, a marked temporary corpus, and synthetic prompt contexts.
Lessons Learned: A matching archive bound can attest publication only when it differs from the previous target's bound. Successive runs in the same second wait for distinct request bounds. Recovery must wait while a worker can still replace the target, even when one publication step outlasts the watchdog. Substituting the provider leaves the real configuration loader in place. A temporary fixture without the required triage context reports `saved_results_unavailable`. The unavailable-readiness case removes that context, and unexpected exits include the child's engine log.
Refs: crates/harvester_batch/src/runner/archive.rs, crates/harvester_batch/tests/archive_out_contract.rs, crates/harvester_batch/tests/archive_out_support/mod.rs, docs/ArchiveExportFormat.md

## 2026-11-27 - Desktop archive checkpoint opt-in
Type: Implementation
Context: Desktop exports can update the checkpoint before the first morning archive. Once confirmed, the portfolio start advances through the processed sidecar.
Change: The archive dialog puts the approved morning archive wording above the unchecked checkpoint box. The reducer selects the latest confirmed record from checkpoint hydration, and the dialog shows that timestamp in local time. Desktop IPC 19 carries the timestamp in the channel-2 dialog command.
Lessons Learned: A populated channel-2 fixture exercises the confirmed-date path across the reducer and the modal. Unconfirmed records use the first-run wording because the morning run still needs to seed a start. A fixed-zone test covers the local date rolling back across midnight.
Refs: crates/harvester_core/src/update/tests/archive_dialog_submit_tests.rs, crates/harvester_ui_bridge/src/fixtures.rs, frontend/src/components/ArchiveModal.test.tsx

## 2026-11-27 - Explicit release branch for the morning batch
Type: Implementation
Context: The unattended morning batch uses stored keys and needs a deliberate release step when work on local main advances.
Change: The launcher validates and builds the fetched morning tip. The advance command checks ancestry and updates the ref with its expected old value. Both launcher and batch result lines append the known checkout commit.
Lessons Learned: Check the fetched commit against the validated release tip before merging. Use the verified checkout hash for child process metadata and validate it at the formatter boundary before reporting it.
Refs: scripts/lib/HarvesterLaunch.psm1, scripts/Advance-MorningBranch.ps1, scripts/tests/HarvesterMorningLaunch.Tests.ps1, crates/harvester_batch/src/archive_result.rs

## 2026-11-27 - Archive target could vanish during replacement
Type: Bug Fix
Context: `AtomicFileWriter` removed the target before renaming the new file into place, so a crash or kill between the two steps left no `archive.md` for AI_portfolio, and tempfile's replacing rename (`MoveFileExW`) refused while any reader held the target open.
Change: Writers now replace by one rename that tolerates open readers (`std::fs::rename`), with bounded permission retries; a kept-aside copy is written and synced before the replacement, so the target name always holds a complete old or new file.
Lessons Learned: "Write temp, remove target, rename" is not atomic on Windows, and a library's persist call may not use the primitive its documentation suggests. Test publication with a reader holding the target open and with a process exit after each step.
Prevention: Windows tests hold a reader across replacement; contract tests kill the batch after each publication step and check both names and their contents.
Refs: crates/harvester_engine/src/persist.rs, crates/harvester_io/src/archive_publication.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-11-27 - A consumer's "processed" mark can be cleared by a later run
Type: Implementation
Context: AI_portfolio writes `archive.md.processed` after processing an archive, but its `-SkipHarvest` mode rewrites the same file with `until_utc: null`. Reading the morning window start only from that mark would lose the last confirmed end.
Change: The Harvester keeps its own per-target record of the confirmed start in `.briefing_checkpoint.ron`; the mark may only move it forward, never past the last published archive, and a null, older, future, missing or unreadable mark changes nothing.
Lessons Learned: Treat another repository's status file as a signal that can only advance your own durable state, never as the state itself, and keep a positive confirmation separate from "file exists".
Refs: crates/harvester_core/src/morning_archive.rs, docs/ArchiveExportFormat.md, docs/plans/Plan.MorningBatchRun.md

## 2026-11-27 - Morning archive blocked by articles the pipeline never loaded
Type: Bug Fix
Context: The first morning run started with zero unfinished work and later blocked on three saved articles absent from the pipeline's window.
Change: The morning gate handles run-level failures. Result line version 2 names articles missing required results and the stage of any recorded failure. Failure results carry an empty omission array. The per-target checkpoint retains omissions through empty mornings and unconfirmed replays, prunes dated entries when the confirmed window passes them, and ignores old strikes. The morning run logs each omitted URL and reason and prints and logs failed source IDs.
Lessons Learned: Saved results can include files intake never loaded, so a publication gate cannot assume a missing result has a task that can finish it. Published archives and durably recorded empty mornings settle their omissions. Omissions from a failed publication can still be re-evaluated on retry.
Prevention: Reducer and batch tests cover the zero-work mismatch, failed writes and replay. The formatter fixtures pin the consumer-visible bytes, and a checkpoint regression checks pruning across 32 confirmed mornings. A timestamp regression checks that omission dating follows archive-window parsing.
Refs: crates/harvester_core/src/update/tests/morning_archive_tests.rs, crates/harvester_batch/tests/archive_out_contract.rs, crates/harvester_batch/tests/fixtures/result_line/, crates/harvester_io/src/morning_archive_tests.rs, docs/ArchiveExportFormat.md

## 2026-11-27 - Desktop snapshot error screens need no view
Type: Bug Fix
Context: Testing the stored-key IPC field exposed a render crash when a fatal snapshot supplied a null view.
Change: The header tolerates a null view before rendering the fatal or schema-mismatch screen.
Lessons Learned: Check envelope-level errors before requiring fields from a renderable view.
Prevention: The frontend regression exercises both error screens with a null view and separately checks rejection of malformed current-schema views.
Refs: frontend/src/ipc/useSnapshot.ts, frontend/src/App.tsx, frontend/src/App.test.tsx

## 2026-11-28 - Redirected articles missing from pre-triage
Type: Bug Fix
Context: Completed jobs kept the requested URL, while article frontmatter recorded the final URL after redirects. The pre-triage join silently dropped articles when the two URLs differed, and the morning result reported them as `not_finished`.
Change: Persist the final URL on completed jobs when it differs from the requested URL. Match by exact URL, query-preserving alias, a unique exact fetch instant, then query-stripped alias. Prefer in-window files within a URL lookup. One warning per affected load names up to 20 unmatched jobs in the window or without a fetch time and separately counts unmatched jobs outside the window and jobs whose file was already matched. Based on the November 28 read-only count, the first morning run after the fix processes only newly matched articles inside its window, estimated at three. A whole-corpus run would cost about $1–3 at November 28 prices.
Lessons Learned: A join on a derived identifier must be tested with redirects. Publisher query parameters can distinguish articles served from the same path.
Prevention: Scanner tests cover the DigiTimes redirect, query variants, timestamp priority and uniqueness, file claims across matching steps, window boundaries and warning counts. The reducer test verifies triage and morning export with an older legacy match outside the window. Runtime state tests cover legacy records, redirects and downloads whose URL stayed the same.
Refs: crates/harvester_engine/tests/corpus_scan_index.rs, crates/harvester_core/src/update/tests/morning_archive_tests.rs, crates/harvester_io/src/persistence.rs

## 2026-12-13 - Require consumer confirmation before replacing a morning archive
Type: Bug Fix
Context: A desktop checkpoint at or after a morning archive's end could seed the next window and cause an unprocessed archive to be replaced without a kept copy.
Change: The per-target record keeps the window start and consumer evidence separately. The publisher accepts the reducer's disposition, whose replacement case carries a confirmation proof. Migration keeps the previous archive on the first publication for an existing record, and recovery credits only a publication started under confirmation tracking.
Lessons Learned: One timestamp served as both the start of a window and proof that the consumer processed it. A second public disposition at the write boundary could bypass a safeguard in window resolution. The earlier plan's replacement mechanism also contradicted its consumer-confirmation promise.
Prevention: Trace safety promises through the public write boundary and the persisted record. Give each proposed planted fault a direct assertion, such as the kept bytes after real effect dispatch or the tracking flag after recovery of an older intent.
Refs: crates/harvester_core/src/morning_archive.rs, crates/harvester_io/src/archive_publication.rs, crates/harvester_io/src/morning_archive_tests.rs, crates/harvester_core/src/update/tests/morning_archive_tests.rs

## 2026-12-17 - Protect damaged checkpoints at startup and at save
Type: Bug Fix
Context: A morning run treated an undecodable record map as empty, and a later save could move the damaged checkpoint aside and rebuild it from one target's record.
Change: The loader reports damage explicitly. The morning run stops on that reply, and each portfolio save refuses a damaged checkpoint. Desktop edits still keep the damaged bytes and show the backup name.
Lessons Learned: A startup check cannot protect a file that changes while a run is in progress. A synthetic save failure checks the caller's response but leaves the writer's recovery policy untested.
Prevention: The contract host changes the actual checkpoint before intent and completion writes and checks the resulting status and preserved bytes.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-17 - Keep checkpoint recovery visible after a save or status change
Type: Bug Fix
Context: A temporary export status could erase the damage warning. A save acknowledgement superseded by a newer edit or a write failure after recovery could hide the kept copy. The CLI only logged recovery to a file.
Change: Keep a desktop session notice beneath transient statuses. Report the kept path after a recovery acknowledgement or a subsequent write failure. Send CLI recovery notices and read warnings to stderr while preserving checkpoint stdout and exit codes.
Lessons Learned: Moving the damaged file is a durable result of its own. Save tracking can discard an older acknowledgement for state updates and still report the file move.
Prevention: Regressions cover export status clearing, overlapping saves, a real replacement failure after the move, and stdout and stderr from the batch binary.
Refs: crates/harvester_core/src/update/briefing.rs, crates/harvester_io/src/persistence.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-17 - Protect saved history after a startup read failure
Type: Bug Fix
Context: A temporary Windows lock made several startup reads return empty defaults. After the lock cleared, a full snapshot could erase completed jobs and pending URLs.
Change: One startup read grants the writer only for missing, loaded or safely backed-up state. Migration retries use the retained original. Worker, geometry and batch saves share that authority. Import keeps its history base outside the processing window and emits recovery and merged saves through the reducer.
Lessons Learned: A loader that falls back to empty can turn a temporary read failure into permanent loss when coupled to a full-snapshot writer. Migration was a second writer, and an ordinary slim save could discard links before migration finished.
Prevention: Require a writer capability at publication. Test the real lock, release it before flushing, compare bytes and restart. Inject read, backup and migration failures and verify that the independent blacklist still works.
Change or remove the file between the startup read and hydration to catch direct filesystem reads that bypass an injected reader's call counter.
Refs: crates/harvester_io/src/persistence.rs, crates/harvester_io/src/host_bootstrap.rs, crates/harvester_batch/src/import_mode.rs, unreadable_start_never_overwrites_runtime_state, failed_migration_refuses_every_publication_until_retry_succeeds

## 2026-12-18 - Keep history restored after startup
Type: Bug Fix
Context: A sync or backup tool could restore the history file after Harvester had started from an empty snapshot.
Change: The first save creates the file only if its path is free. If a file is already there, all saves for that session are refused and the writer sends one notice.
Lessons Learned: A missing file at startup grants permission to create it. Checking for existence before an ordinary replacement still leaves a race.
Prevention: Use an atomic create that refuses an occupied path. Restore history between startup and the first save, compare the bytes after each write attempt, and verify that the refusal lasts even if the file disappears again.
Refs: crates/harvester_io/src/persistence.rs, missing_runtime_state_refuses_saves_after_history_reappears, missing_runtime_state_worker_notifies_reducer_once_when_history_reappears

## 2026-12-18 - Refusing work when runtime saving is withheld
Type: Bug Fix
Context: A protected history file could still leave a session fetching, accepting URLs or exporting without a durable history.
Change: The desktop reducer gates new work when saving is withheld, and the desktop warning explains which controls are disabled. Plain batch and import exit 1 when runtime saving is withheld, including when it reappears before the first save.
Lessons Learned: A restart-only write refusal and a migration that retries have different effects on which actions the user can take. Carry the distinction from the writer to the reducer in the notification type. A settled work loop can still receive a refusal during shutdown.
Prevention: Reducer tests exercise the guarded intents and the two writer outcomes. CLI tests cover unreadable history at startup, and batch host tests exercise a first-save refusal before dispatch and during final persistence.
Refs: crates/harvester_core/src/state/startup_readiness.rs, crates/harvester_io/src/persistence.rs, crates/harvester_batch/tests/result_store_refusal.rs, crates/harvester_batch/src/runner/tests.rs

## 2026-12-18 - Protect the domain block list at startup
Type: Bug Fix
Context: A parse error discarded the list with no backup. A temporary read error could also clear the list when the next flush ran after the lock released.
Change: A startup read grants the writer shared by the persistence worker and batch final save. A damaged list requires a verified dated backup. Read and backup failures leave the original intact and show an advisory. The first save also preserves a file restored since an absent start, and a blank file counts as missing (BL5).
Lessons Learned: An empty in-memory list can be safe to use while a full-snapshot save from it would erase bytes on disk. A successful read of a blank file carries different evidence from an absent path.
Prevention: Compare the original bytes after a Windows lock clears and after an injected read failure, exercise both save paths, and require a verified backup before recovery grants a writer.
Refs: crates/harvester_io/src/blacklist_store.rs, unreadable_blacklist_never_overwritten, unparseable_blacklist_without_verified_backup_reports_recovery_failure, missing_blacklist_never_overwrites_a_file_that_appears

## 2026-12-18 - Gate morning publication when history cannot be saved
Type: Bug Fix
Context: A morning run with an unreadable history could poll and publish an archive from an incomplete history.
Change: The morning host skips polling when startup withholds saving. The publication gate and the intent-save acknowledgement report `runtime_state_unreadable` when they know about a refusal. A refusal after publication starts leaves the result intact.
Lessons Learned: The work loop can settle while a persistence notice is queued. The pre-gate drain delivers every waiting message, so the gate also sees late facts such as a result-store failure.
Prevention: `morning_refusal_after_loop_settles_before_gate_fails` exercises the drain, and `refusal_between_gate_and_publication_does_not_publish` exercises the acknowledgement re-check.
Refs: crates/harvester_batch/src/runner/archive.rs, crates/harvester_core/src/update/morning.rs, no_save_morning_leaves_target_untouched, morning_refusal_before_gate_fails_with_runtime_state_unreadable, morning_refusal_after_loop_settles_before_gate_fails, refusal_between_gate_and_publication_does_not_publish, morning_refusal_after_publication_keeps_the_result

## 2026-12-18 - Keep waiting downloads across exits and drain plain batch interrupts
Type: Bug Fix
Context: Sources had marked queued URLs seen before a download started. Plain Ctrl+C skipped Stop, and Tauri could exit with a runtime write still pending.
Change: Each snapshot appends waiting URLs to pending intake. Stop saves them once, so cancellations skip redundant captures. Desktop close waits up to 10 seconds for the runtime save, then warns and proceeds. The first plain interrupt drains when Stop is available. A watchdog stall during that drain prints the final summary and exits 130. Other fatal dispatch errors retain exit code 2.
Lessons Learned: A dirty view does not imply a save effect. A worker that flushes on drop needs an explicit flush when the framework exits the process.
Prevention: Check reducer snapshots and restart order, interrupt through the host adapter, exercise hard exit in a child process, and reload desktop state before dropping the runner.
Refs: crates/harvester_core/src/effect.rs, crates/harvester_batch/src/runner/interrupt_tests.rs, crates/harvester_io/src/persistence_worker.rs, desktop_close_mid_run_keeps_queued_downloads

## 2026-12-18 - Keep articles eligible after a refused AI key
Type: Bug Fix
Context: A refused key looked like a series of failed articles. The morning record excluded those URLs even after a working retry scored them.
Change: HTTP 401 and 403 stop new model requests. The morning gate fails before recording omissions or publishing. The completion notice asks the user to check the key and start another run.
Lessons Learned: Successful processing on retry can hide a permanent selection failure. Verify what the retry actually publishes.
Prevention: Compare the target, sidecar and checkpoint bytes after the refusal, then require the retry to export the article. Keep isolated validation failures in the omission list.
Refs: crates/harvester_io/src/effect_helpers.rs, crates/harvester_core/src/update/llm_completed.rs, crates/harvester_core/src/morning_archive.rs, refused_key_keeps_the_article_for_export_on_the_next_run, isolated_validation_failure_is_left_out_and_named

## 2026-12-19 - Keep downloads held by the run limit
Type: Bug Fix
Context: The download engine refused queued URLs after the run allowance was used. Sources had already marked them seen, so recording the refusals as failures lost those URLs.
Change: A typed deferral settles each refused job and puts its URL into pending intake. The next Full run takes pending URLs before polling. Batch output, run logs and the desktop notice report the held count.
Lessons Learned: A refusal before a fetch can settle a run without producing a fetch outcome. Only live job history exercises the typed re-admission filter because runtime snapshots keep successful history.
Prevention: Drive two one-download batch runs through a restart, check the same-session retry separately, and check both completion orders between source polling and the last deferred job.
Refs: crates/harvester_core/src/update/pipeline_run.rs, crates/harvester_io/src/effect_runner/mod.rs, two_full_runs_download_distinct_urls_across_restart, held_url_is_retried_before_polling_again_in_the_same_session

## 2026-12-19 - Distinguish held and stopped downloads
Type: Bug Fix
Context: Cancelled and deferred downloads looked like queued jobs on the desktop, and an unexpected deferral after progress left the run waiting.
Change: Rows and selected job details show Stopped or Held. The desktop and batch explain that held URLs wait for the next Full run. A deferral after progress settles the job and warns with its ID and URL, while keeping it out of pending intake.
Lessons Learned: Share the wording for retry across hosts and count only URLs actually held by the cap in that message. An already-started job may have written a file before reporting a terminal outcome.
Prevention: Type-check the deferral fixture used by the desktop test, assert both marker variants, and check both arrival orders for cancellations and deferrals while stopping.
Refs: frontend/src/App.test.tsx, stop_settles_mixed_cancellation_and_deferral_in_either_order, deferral_after_download_started_settles_without_retrying

## 2026-12-19 - Report a missing or unreadable source list when it blocks a run
Type: Bug Fix
Context: A damaged source list produced a zero-source scan that could publish an archive and advance the morning checkpoint.
Change: Polling retries read errors and reports a typed registry outcome. The morning gate blocks publication for an unreadable or missing list. Desktop and plain batch report the problem in their completion output when it counts as a failure.
Lessons Learned: A zero-source scan can be intentional. The poll state needs the original loading outcome so each host can interpret a missing file using the configuration in effect at completion.
Prevention: Tests cover both message orders, registry retries, the desktop warning, and a byte-exact morning result with the target, sidecar and checkpoint preserved.
Refs: crates/harvester_io/src/source_loader.rs, crates/harvester_core/src/morning_archive.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-19 - Account for missing articles before morning publication
Type: Bug Fix
Context: An untitled article could disappear without an omission, or leave an index-only archive that advanced the checkpoint.
Change: Preparation reports selections with no document or promoted member. The reducer saves those omissions before publication and preserves the old archive and checkpoint when none survive.
Lessons Learned: The target index proves which window was published but cannot reconstruct missing URLs. Recovery needs the omissions in the durable intent before the rename.
Prevention: Compare target and sidecar bytes after an empty preparation and a lost preparation reply. Exercise a lost publication reply and restart after a failed completion save.
Refs: crates/harvester_core/src/update/morning.rs, crates/harvester_engine/src/export.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-19 - Keep locked articles eligible for the next morning
Type: Bug Fix
Context: A temporary read error could permanently exclude an article. Quiet preparation could also trigger a lost-reply failure while the worker was still running.
Change: Retry morning reads except for missing files and invalid UTF-8. Fail the export if retries run out. Track preparation from dispatch through worker exit.
Lessons Learned: A temporary lock gives no evidence that a document is missing. Progress messages alone cannot distinguish a slow worker from a lost reply.
Prevention: Inject read errors and delays, hold a prepared reply past the watchdog deadline, and verify recovery when the worker exits without replying.
Refs: crates/harvester_engine/src/export.rs, crates/harvester_io/src/effect_runner/archive_progress.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-20 - Count and keep model responses that cross a run limit
Type: Bug Fix
Context: The worker discarded paid responses and understated the run's cost when a response exceeded a token or cost limit.
Change: Charge completed calls before checking limits. Keep their results and refuse later reservations. Forward the usage and halt to the reducer before the completion can settle the run.
Lessons Learned: The last response can cross a limit without any subsequent request to reveal the halt. Even ordered usage snapshots can arrive after the next run starts, so check their reset generation before applying totals or a halt.
Prevention: Deliver an old halt marker while new articles are pending. Gate two mock responses independently, check replay and totals, and cross the limit on the morning run's final score. Verify the result reports the full cost and leaves the checkpoint unchanged.
Refs: crates/harvester_engine/src/llm/quota.rs, crates/harvester_engine/tests/llm_handle.rs, crates/harvester_io/src/effect_runner/mod.rs, crates/harvester_core/src/update/tests/provider_alert_tests.rs, crates/harvester_batch/tests/archive_out_contract.rs

## 2026-12-20 - Count only this run's work in the plain batch
Type: Bug Fix
Context: A saved download or reused triage result could turn two failed downloads into exit 0. The summary also called queued URLs new articles.
Change: Use run progress for the outcome and summary, subtracting reused model results. Keep the job-count difference only for queued URLs.
Lessons Learned: Reloading a window can mark old results complete again after startup. Subtracting startup totals still credits that work to the current run.
Prevention: Compare the same failures with and without saved history, then repeat after a mock triage run. Check the exit code and printed stage counts together.
Refs: crates/harvester_batch/src/runner/dispatch_loop.rs, crates/harvester_batch/src/runner/reporting.rs, restored_success_does_not_hide_total_failure, reused_triage_does_not_hide_total_failure

## 2026-12-20 - Preserve full article URLs through import and export
Type: Bug Fix
Context: Two files with URLs that differed after character 500 shared one stored URL and exported as one document. A browser comment could also lose the URL at a hyphen or the scan boundary.
Change: Both writers quote the full URL. The importer searches the first 2,048 raw bytes for the marker and decodes only the URL, even when it extends beyond that prefix.
Lessons Learned: Distinct filenames can hide a collision in the metadata that readers use to identify articles.
Prevention: Select by the original job URL and export pairs read back from disk through the download, canonical link and browser comment paths. Check the document count and both URLs.
Refs: crates/harvester_engine/tests/long_urls.rs, crates/harvester_engine/tests/frontmatter_security.rs, scanner_finds_a_long_url_article_by_its_job_url

## 2026-12-21 - Explain plain batches that failed before producing results
Type: Bug Fix
Context: A batch could exit 0 with no queued URLs when every source failed or processing stopped before producing a result.
Change: The classifier and summary read the same reducer-owned failures. Only runs admitted with AI record a first processing error, including a failed article-list read after startup.
Lessons Learned: Zero stage counts can mean that work never started. Download-only runs also refresh articles, so a failed read alone cannot establish that processing failed.
Prevention: Check exit codes and summary text together. Fail a refresh both without AI and after AI startup. Exercise idle AI runs, provider halts, a new run after failure, partial poll failure and a successful pending download alongside failed polls.
Refs: crates/harvester_core/src/state/run_progress.rs, crates/harvester_batch/src/runner/tests/outcomes.rs, processing_failure_belongs_to_one_run

## 2026-12-22 - Keep unfinished articles when the AI worker or processing fails
Type: Bug Fix
Context: Worker loss could strand requests indefinitely. Failed configuration and later article reads both saved unfinished articles as morning omissions.
Change: Drain worker replies before settling unanswered requests, preserve charged usage and block publication on worker loss or processing failure. Bound model silence in batch processing.
Lessons Learned: A failed send says nothing about replies still in transit. A successful startup check says nothing about later article loads.
Prevention: Exercise queued successes, panic accounting, tracker poisoning and both processing failures. Compare publication files byte for byte and retry the same article on a healthy run.
Refs: crates/harvester_engine/src/llm/handle.rs, worker_death_is_announced_after_queued_replies, worker_dies_mid_run_and_next_run_exports_carried_article, processing_start_failure_records_nothing

## 2026-12-22 - Keep connection failures out of permanent morning omissions
Type: Bug Fix
Context: A temporary provider outage could permanently exclude every affected article, even after service recovered.
Change: Classify failures before reducing replies. Stop new requests on the third system failure without a success and show only a short cause label. Hold an otherwise publishable morning while any stage of an article is waiting during its first week.
Lessons Learned: Triage startup can be skipped. Reset both failure counters at run creation. Rounding the export bound can age an article past a week early, so use the request instant.
Prevention: Test both sides of the seven-day cutoff, partial stage recovery, an empty first wave and healthy retries after isolated HTTP 501 and repeated HTTP 503 failures. Compare archive, sidecar and checkpoint bytes across each failure. Check notices for provider bodies and test key scrubbing through `complete()` with a malformed HTTP 200 reply.
Refs: crates/harvester_core/src/update/morning.rs, failure_cause_table, isolated_http_501_holds_the_morning_back, three_http_503_failures_halt_and_retry_the_next_morning

## 2026-12-22 - Carry waiting articles across confirmed morning windows
Type: Implementation
Context: One temporary failure held back the whole morning. Moving the window without remembering that URL would lose the article.
Change: Persist waits with the publication intent or empty result. Apply the same lower-bound exception to loads, selection and export. Keep the first published bound through replay until confirmation or a named omission. Under option A, ordinary selection omissions count in coverage and leave the waiting list on completion without entering `left_out`. Name a missing saved article `article_unavailable`.
Lessons Learned: A saved result can be recent enough for the desktop while outside the morning window. A confirmed undated carry needs a durable exclusion. A pruned article never reaches selection, so check the waiting list against saved results.
Prevention: Exercise two confirmed windows, supersession, lost replies, failed completion saves, refreshed loads, fold membership and the exact seven-day cutoff. Check coverage and replay after a low priority or manual exclusion, rollback on intent mismatch and retirement after pruning.
Refs: crates/harvester_core/src/morning_archive.rs, carried_membership_spans_every_layer, waiting_article_reaches_next_confirmed_archive, unconfirmed_carried_article_replays_in_superseding_archive, carried_article_below_cutoff_counts_only_in_coverage, pruned_waiting_article_is_named_once_and_retired

## 2026-12-22 - Keep manual exclusions through failed exports
Type: Bug Fix
Context: Submitting a checkpoint export cleared exclusions before the archive or checkpoint was saved. Retrying a failed publication could include a story removed by hand.
Change: Record the durable checkpoint with each exclusion. Prune after successful moves, including recovery and CLI edits. Order and drain whole-file writes.
Lessons Learned: The desktop can show an optimistic date and the morning can start earlier than the shared checkpoint. Neither value establishes a durable move. An older reader applies every key left on disk.
Prevention: Check a real retry against a control archive, delayed writes at process exit, reversed save replies, startup recovery and a version 1 reader after CLI edits.
Refs: crates/harvester_core/src/update/signal_candidate.rs, crates/harvester_io/src/effect_runner/overrides.rs, excluded_story_stays_out_of_the_retry, checkpoint_save_replies_apply_in_write_order

## 2026-12-22 - Record where links come from and keep every morning archive
Type: Implementation
Context: An audit could not tell why important stories were never found. Skipped links were only written to a log that each batch start empties, and the next morning replaced the archive. (Plan.NewsCoverage phases 1 and 2)
Change: Every host appends each offered link and its outcome to a private monthly record. The reducer returns intake, download and readability outcomes as one effect; the poll worker writes offers directly; a thread of its own owns the file. Each published morning archive is copied to a private history folder. A read-only report joins both per source and day. A poll limit of zero now leaves no memory for feeds either, so it can serve as trial mode.
Lessons Learned: Items without an address were marked as seen even at limit zero. The archive's `tokens` field counts the original article, so growth must be measured on the archive text. One refusing feed is not a failed run; an unreadable source list is. Two archives can share a window end, so match copies to runs in order.
Prevention: Planted faults cover the dropped blocked outcome, a failing writer, reused run names, trial memory and a wrong archive copy. A batch test follows shared, redirected, refused and held-over links through two runs.
Refs: crates/harvester_io/src/source_log.rs, crates/harvester_core/src/activity_record.rs, crates/harvester_io/src/archive_history.rs, scripts/Show-SourceReport.ps1, every_link_has_a_complete_path_across_two_runs, trial_feed_poll_leaves_no_memory_even_for_items_without_an_address

## 2026-12-22 - Old feed items never enter as new, and searches have a monthly ceiling
Type: Implementation
Context: A feed's per-run limit was filled in feed order, so on quiet days it was refilled with old items that then looked freshly published. The 20-hour rule bounds each search but not the month.
Change: Feeds got an age limit (7 days by default), newest-first selection and a permanent starting point saved at the first real poll. An age limit alone only delays a new feed's backlog by a day, because everything inside the window is still unseen on the next poll. The Brave search log counts accepted requests per month and stops trials at 850 and all searches at 1,000.
Refs: docs/plans/Plan.NewsCoverage.md Phase 3, crates/harvester_engine/src/rss_seen_set.rs, crates/harvester_engine/src/brave_search_log.rs

## 2026-12-23 - A paid summary survives an empty name or a ninth key point
Type: Bug Fix
Context: One blank product name or a ninth key point made a whole paid summary fail, so the article was rated but never summarised or scored. It happened several times in a few days of runs. (Plan.NewsCoverage phase 4)
Change: Summary validation skips blank entity names and keeps the first eight key points, and logs what it dropped with the request. Wrong types, invalid JSON and missing fields still fail.
Lessons Learned: A strict check on model output should fail only when the result is unusable. A flaw that can be dropped without changing the meaning should be dropped and logged.
Prevention: Tests cover both repairs with exact counts, a number hidden after the eighth key point, and a missing summary.
Refs: crates/harvester_engine/src/llm/validation.rs, validate_summary_skips_empty_entity_names_and_keeps_the_rest, validate_summary_keeps_the_first_eight_key_points

## 2026-12-23 - The morning run builds main in place
Type: Implementation
Context: The hand-moved release branch fell 30 commits behind `main`, so finished fixes did not reach the morning brief.
Change: The morning launcher checks that its own repository is on `main` with no uncommitted code, builds there, repeats the check after the build and runs the result. The separate clone, the release-branch checks and `Advance-MorningBranch.ps1` are gone. Status runs with `--no-renames`, so code moved into `docs/` still counts as a code change.
Refs: scripts/lib/HarvesterLaunch.psm1, scripts/tests/HarvesterMorningLaunch.Tests.ps1, docs/Architecture.md

## 2026-12-23 - Source report covers desktop sessions and plain batches
Type: Implementation
Context: Counting only mornings delayed the coverage baseline even when Harvester ran on other days.
Change: The read-only report counts finished runs from every host and checks skipped searches against recorded readable answers. Saved growth uses covered days and reports how many saves fall outside them. Archive growth uses complete morning windows with stable non-trial sources and distinct starts. A missing kept copy leaves saved figures available.
Lessons Learned: Crediting an article only to its first archive undercounts growth when that archive is left out. Count articles across the chosen windows and exclude repeats from archives that ended before or at the window start.
Refs: docs/plans/Plan.NewsCoverage.md Phase 2b, scripts/Show-SourceReport.ps1, scripts/tests/Show-SourceReport.Tests.ps1

## 2026-12-23 - UI review render harness
Type: Implementation
Context: The desktop review needs repeatable screenshots and browser checks at both window sizes before any UI fixes.
Change: Reducer-generated scenarios cover score states, long metadata, expanded runs with short and full feeds, replay, corpus counts and archive defaults. A separate Vite entry renders the real app against a fake Tauri bridge and a fixed clock. A dependency-free Node driver uses CDP in installed headless Edge, with report-only layout, contrast and focus checks. It removes its isolated profile after shutdown.
Lessons Learned: The body response needs the current content hash, and a clickable summary link needs a recorded job link. An archive reply delivered before the browser renders can mask lost opener focus. A check must confirm it reached the state it measures, such as a list that actually scrolled or an enabled control that the dialog prevents from taking focus.
Refs: crates/harvester_ui_bridge/src/fixtures.rs, frontend/src/render/, frontend/scripts/render-ui.mjs, docs/plans/Plan.UIReview.md

## 2026-12-23 - Desktop scoring states and archive counts
Type: Bug Fix
Context: Results rendered a missing score as zero. The archive dialog called attempted scores “scored” and gave no mode-specific account of left-out stories. Other desktop counts described all jobs as articles.
Change: Results and the reader render scoring, waiting and failure separately. The archive dialog pins mode-specific exclusions, successful scores and failures in the current actionable window at the click. The full-archive labels give its folded count. A Waiting article outside the checkpoint window stops offering a next-run retry. The header shows the picked count and the idle line and undated note count recorded successful downloads.
Lessons Learned: A count from one export mode cannot describe another mode's membership. Full mode can include below-threshold exclusions and fold identical stories into one document.
Prevention: Reducer and fixture tests cover mode-specific counts, identical-content followers, pinned counts after state changes, attempts with no saved score, and the effect of moving the checkpoint on counts and retry text.
Refs: crates/harvester_core/src/update/archive.rs, crates/harvester_core/src/state/view_builder.rs, docs/plans/Plan.UIReview.md

## 2026-12-23 - Expanded Run details preserve the article workspace
Type: Bug Fix
Context: A full activity feed could move both article panes below the window.
Change: Run controls stay above one keyboard-scrollable region for notices, stages and activity. Expansion reserves space for the article panes and caps the Run region at the previous full-feed height. Collapsed notices keep their natural height. Results rows limit their visible themes, and new runtime-state and AI warnings scroll into view during expansion.
Lessons Learned: Both list hints and long Results themes can consume the space needed for a row. A disappearing focused control must move focus to the Run heading so residual Enter or Space input cannot activate a paid run.
Prevention: Unit tests check focus recovery, warning scroll behavior and Results theme counts. The render gate checks headline and row visibility, expanded height and the short-window completion notice across the affected layouts.
Refs: frontend/src/components/RunSurface.tsx, frontend/src/render/checks.ts, docs/plans/Plan.UIReview.md

## 2026-12-23 - Desktop contrast accounts for the surface behind each state
Type: Bug Fix
Context: The review missed eight failing text uses and low-contrast input borders. Changing the link and primary button text alone would leave pending stages, warning lines and nested pills hard to read.
Change: Added distinct tokens for text, fills and control borders. Run keeps the terracotta fill, Archive is outlined, and selection, scope and focus have visible indicators.
Lessons Learned: Measure the background under the glyph, including a pill's own fill inside a selected row. Measure input borders against both neighboring colors and focus outlines against the surface where the stroke is painted.
Prevention: The token test checks the documented pairs and the rendered checks enforce text, input border and focus contrast, including composited colors and forced-color selection cues.
Refs: frontend/src/styles/tokens.test.ts, frontend/src/render/checks.ts, docs/visual_design/VisualDesignSpec.md

## 2026-12-23 - Enabled ghost buttons keep neutral interaction colors
Type: Bug Fix
Context: The Edge contrast check caught an accent hover fill behind secondary text on ghost buttons. A one-row list also exposed the forced-colors check's dependency on a second row.
Change: Run and dialog submit opt into the primary fill. Ghost buttons use Surface Overlay on hover and press. Summary links stay underlined and unavailable links and images are labeled in words.
Lessons Learned: Measure the computed interaction style, including rules with higher specificity. In forced colors, verify the system Highlight edge on the selected row and verify that unselected edges blend into the list. A different edge color alone can leave every row visibly edged.
Prevention: The render check verifies each Run comparison hover and focus state before capture. Tests exercise a missing Highlight edge and missing comparison states.
Refs: frontend/src/styles/base.css, frontend/src/render/checks.test.ts, frontend/scripts/render-ui.mjs

## 2026-12-23 - Desktop dialogs keep keyboard focus
Type: Bug Fix
Context: The background could take focus while a dialog was open. Archive could lose focus when its opener was disabled during the async reply or after export.
Change: Native modal dialogs make the background inert and cycle keyboard focus internally. Cancel restores the opener when available. Export focuses the article list before the next snapshot disables Archive.
Lessons Learned: Escape reaches window key listeners before the native dialog emits cancel. jsdom 30 lacks showModal and close, so its shim models the open attribute and the close event.
Prevention: Frontend tests cover routing and focus restoration. The render harness checks native inertness, tab cycling, Escape, archive dismissal and forced-color dialog edges.
Refs: frontend/src/components/Modal.tsx, frontend/src/App.test.tsx, frontend/scripts/render-ui.mjs, docs/visual_design/VisualDesignSpec.md

## 2026-12-27 - GPT-6 Luna for article triage
Type: Implementation
Context: OpenAI retires GPT-5.4 nano on April 1, 2027. Luna defaults to medium reasoning and bills prompt cache writes separately.
Change: Both hosts use Luna for triage with reasoning off. Mini still summarizes and scores. The worker records cache writes and charges Luna reads, writes and ordinary input separately.
Lessons Learned: A model switch can change both output costs and which articles reach later stages. Compare scores on overlapping saved inputs when evaluating a change in spend.
Prevention: Keyless tests check the request body, stage models, distinct saved priorities, and billed usage through replay and run totals.
Refs: docs/plans/Plan.LunaTriage.md, crates/harvester_engine/tests/llm_handle.rs, crates/harvester_engine/tests/llm_pricing.rs
