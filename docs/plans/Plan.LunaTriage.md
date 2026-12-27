# Switch article triage to GPT-6 Luna

Lars approved replacing Nano after review found no blocker. One increment
covers desktop and batch at 4dfc81e. Keep GPT-5.4 mini for summaries and
scoring. Keep prompts, admission at priority 2, validators, quotas, launch
policy and saved records intact.

1. Use `gpt-6-luna` in the shared triage default and desktop fallback.
   Check the effective model map for both hosts and keyless startup.
   Use the existing model-specific keys so old Nano results stay available
   but cannot supply Luna priorities. Mini summaries remain reusable and
   changed priority or tags can require fresh scoring.
2. Keep Chat Completions JSON mode. Have Harvester explicitly request
   `reasoning_effort: "none"` for Luna triage to preserve Nano's behavior.
   Omit temperature, leave the production output limit unset, and serialize
   any supplied GPT-6 limit as `max_completion_tokens`. Verify the request
   on the wire offline and verify Mini requests stay unchanged.
3. Use OpenAI Standard rates per million tokens for Luna. Charge $0.10
   input, $0.01 cached, $0.125 per default cache write and $0.50 output.
   Above 272,000 input tokens double input rates and multiply output by 1.5.
   Count reported reads and writes once within total input. Default missing
   counts to zero on older records. Test cost through replay and run totals,
   retaining historical model support and existing non-Luna pricing behavior.
4. Require a keyless build, relevant Rust tests including restart/reuse,
   default and desktop Clippy with warnings denied, and formatting.
   Stop for unexpected model changes or inconsistent billing or reuse.
   Leave work uncommitted in a separate worktree.

OpenAI [Luna](https://developers.openai.com/api/docs/models/gpt-6-luna)
and [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)
checked 2026-12-27. No live calls, credentials or benchmark. Account access,
live JSON behavior and ranking quality remain unverified. Nano passed about
98% in December. After a normal run, compare overlapping saved scores by
content and matching prompt/context. Inspect drops from 2 or higher to 1,
especially borderline stories, before attributing lower costs to pricing.
