import aiUnavailable from "@fixtures/snapshots/ai_unavailable.json";
import archiveDone from "@fixtures/snapshots/archive_export_done.json";
import archiveFailed from "@fixtures/snapshots/archive_export_failed.json";
import archiveWorking from "@fixtures/snapshots/archive_export_working.json";
import exportUnavailable from "@fixtures/snapshots/export_unavailable_during_run.json";
import emptyCorpus from "@fixtures/snapshots/idle_empty_corpus.json";
import emptyOutputFolderStarted from "@fixtures/snapshots/idle_empty_output_folder_started.json";
import last24Hours from "@fixtures/snapshots/idle_last_24_hours.json";
import withCorpus from "@fixtures/snapshots/idle_with_corpus.json";
import withSelection from "@fixtures/snapshots/idle_with_selection.json";
import withStoredKeyStatus from "@fixtures/snapshots/idle_with_stored_key_status.json";
import overlappingActiveStages from "@fixtures/snapshots/overlapping_active_stages.json";
import reprocessNotice from "@fixtures/snapshots/reprocess_notice.json";
import runFinishedWithDownloadDeferral from "@fixtures/snapshots/run_finished_with_download_deferral.json";
import runFinishedWithNotice from "@fixtures/snapshots/run_finished_with_notice.json";
import runInProgressWithFailures from "@fixtures/snapshots/run_in_progress_with_failures.json";
import runInProgressWithReusedResults from "@fixtures/snapshots/run_in_progress_with_reused_results.json";
import stoppedWithUnfinishedWork from "@fixtures/snapshots/stopped_with_unfinished_work_export_enabled.json";
import stoppingWithInFlightWork from "@fixtures/snapshots/stopping_with_in_flight_work.json";
import unfinishedWorkAvailable from "@fixtures/snapshots/unfinished_work_available.json";
import showArchiveDialog from "@fixtures/ui_commands/show_archive_dialog.json";
import { invoke } from "@tauri-apps/api/core";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { JOBS_SEARCH_DEBOUNCE_MS } from "./constants";
import type {
	BodyResponse,
	JobListRowView,
	SelectedJobVisibility,
	SignalCandidateRow,
	SnapshotEnvelope,
} from "./ipc/types";
import { reviewSnapshots } from "./render/scenarios";

const listeners = new Map<string, (event: { payload: unknown }) => void>();
const corpus = withCorpus as unknown as SnapshotEnvelope;
const empty = emptyCorpus as unknown as SnapshotEnvelope;
const last24 = last24Hours as unknown as SnapshotEnvelope;
const selected = withSelection as unknown as SnapshotEnvelope;
const storedKeyStatus = withStoredKeyStatus as unknown as SnapshotEnvelope;
const reviewFixtures = [
	["idle empty corpus", emptyCorpus],
	["idle empty output folder started", emptyOutputFolderStarted],
	["idle last 24 hours", last24Hours],
	["idle with corpus", withCorpus],
	["run in progress with failures", runInProgressWithFailures],
	["run in progress with reused results", runInProgressWithReusedResults],
	["run finished with notice", runFinishedWithNotice],
	["AI unavailable", aiUnavailable],
	["idle with selection", withSelection],
	["idle with stored key status", withStoredKeyStatus],
	["overlapping active stages", overlappingActiveStages],
	["unfinished work available", unfinishedWorkAvailable],
	["stopping with in-flight work", stoppingWithInFlightWork],
	["stopped with unfinished work", stoppedWithUnfinishedWork],
	["export unavailable during run", exportUnavailable],
	["reprocess notice", reprocessNotice],
	...reviewSnapshots,
] as const;
const originalUrl = window.location.href;
let snapshot: SnapshotEnvelope | null = corpus;
let bodyResponses = new Map<string, BodyResponse | null>();

vi.mock("@tauri-apps/api/event", () => ({
	listen: vi.fn(
		async (name: string, callback: (event: { payload: unknown }) => void) => {
			listeners.set(name, callback);
			return () => listeners.delete(name);
		},
	),
}));
vi.mock("@tauri-apps/api/core", () => ({
	invoke: vi.fn(async (name: string, payload?: { key?: string }) => {
		if (name === "get_snapshot") return snapshot;
		if (name === "fetch_body") return bodyResponses.get(payload?.key ?? "");
		return undefined;
	}),
}));

async function renderLoaded() {
	render(<App />);
	await screen.findByRole("heading", { name: "Articles" });
	await waitFor(() => expect(listeners.has("harvester://snapshot")).toBe(true));
}

function intents() {
	return vi
		.mocked(invoke)
		.mock.calls.filter(([name]) => name === "dispatch_intent");
}

function emitSnapshot(next: SnapshotEnvelope) {
	const listener = listeners.get("harvester://snapshot");
	if (!listener) throw new Error("snapshot listener must be registered");
	act(() => listener({ payload: next }));
}

function candidateRow(
	overrides: Partial<SignalCandidateRow>,
): SignalCandidateRow {
	return {
		job_id: 1,
		url: "https://example.invalid/candidate",
		score: 88,
		score_band: "High",
		source_tier: "Tier1",
		gist_truncated: "Candidate gist",
		themes: [],
		dupes_count: 0,
		state_label: "Scored",
		signal_key: "signal-key",
		outcome: "Selected",
		...overrides,
	};
}

describe("job list", () => {
	afterEach(() => {
		cleanup();
		vi.useRealTimers();
	});
	beforeEach(() => {
		listeners.clear();
		snapshot = corpus;
		bodyResponses = new Map();
		vi.mocked(invoke).mockClear();
	});

	it("pins the desktop job-list contract in every bridge fixture", () => {
		for (const fixture of reviewFixtures.map(([, fixture]) => fixture)) {
			expect(fixture.view).not.toHaveProperty("jobs");
			expect(fixture.view.desktop_job_list).toMatchObject({
				mode: expect.any(String),
				query: expect.any(String),
				rows: expect.any(Array),
				scoped_count: expect.any(Number),
				visible_count: expect.any(Number),
				truncated: expect.any(Boolean),
				hidden_without_fetch_time: expect.any(Number),
			});
			for (const row of fixture.view.desktop_job_list.rows) {
				expect(row).toMatchObject({
					job_id: expect.any(Number),
					url: expect.any(String),
					fetched_utc: expect.anything(),
				});
			}
		}
	});

	it("pins the desktop IPC 23 snapshot in every bridge fixture", () => {
		const fields = [
			"job_count",
			"downloaded_article_count",
			"desktop_job_list",
			"last_paste_stats",
			"archive_meter",
			"archive_partial_coverage",
			"stop_finish_button",
			"signal_candidate_rows",
			"ai_unavailable_message",
			"key_status_line",
			"run_progress",
			"add_urls_enabled",
			"archive_enabled",
			"archive_disabled_reason",
			"archive_export_notice",
			"run_state",
			"run_completion_notice",
			"run_enabled",
			"run_disabled_reason",
			"runtime_state_unavailable_message",
			"resume_enabled",
			"resume_disabled_reason",
			"unfinished_work",
			"reprocess_notice",
			"checkpoint_status_message",
			"llm_quota",
			"right_pane",
		].sort();
		expect(fields).toHaveLength(27);
		for (const [, fixture] of reviewFixtures) {
			expect(Object.keys(fixture.view).sort()).toEqual(fields);
			expect(fixture.schema_version).toBe(23);
			expect(Object.keys(fixture.view.archive_meter).sort()).toEqual(
				[
					"selected_count",
					"token_estimate",
					"unsettled_count",
					"status",
				].sort(),
			);
			expect(Object.keys(fixture.view.right_pane)).toEqual([
				"summary_markdown",
			]);
		}
	});

	it("renders exactly the rows core sent", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [
						{
							...corpus.view.desktop_job_list.rows[0],
							is_since_checkpoint: false,
							url: "https://example.invalid/core-row",
						},
					],
				},
			},
		};
		await renderLoaded();
		expect(
			await screen.findByText("https://example.invalid/core-row"),
		).toBeInTheDocument();
		expect(
			screen.queryByText("https://example.invalid/fixture"),
		).not.toBeInTheDocument();
	});

	it("renders the idle corpus fixture in core priority order", async () => {
		snapshot = corpus;
		await renderLoaded();

		const renderedRows = Array.from(
			document.querySelectorAll(".job-list .job-row"),
		).map((row) => row.textContent);
		expect(renderedRows).toHaveLength(2);
		expect(renderedRows[0]).toContain(
			"https://example.invalid/higher-priority",
		);
		expect(renderedRows[1]).toContain("https://example.invalid/lower-priority");
	});

	it("shows a neutral state before the first snapshot arrives", async () => {
		snapshot = null;
		await renderLoaded();
		expect(screen.getByText("Loading articles…")).toBeInTheDocument();
		expect(screen.queryByText("No articles yet.")).not.toBeInTheDocument();
		expect(
			screen.queryByText("Nothing since the checkpoint."),
		).not.toBeInTheDocument();
		expect(screen.queryByText("No matches.")).not.toBeInTheDocument();
	});

	it("shows the exact stored-key line in the header", async () => {
		snapshot = storedKeyStatus;
		await renderLoaded();
		const line = screen.getByRole("banner").querySelector(".key-status");
		expect(line).toHaveTextContent(/^Keys: OpenAI found, Brave missing$/);
		// The fixture comes from the core, so this ties its wording to the warning style.
		expect(
			Array.from(
				line?.querySelectorAll(".key-status--warning") ?? [],
				(part) => part.textContent,
			),
		).toEqual(["Brave missing"]);
	});

	it("omits the stored-key line when it is null", async () => {
		await renderLoaded();
		await screen.findByText("https://example.invalid/higher-priority");
		expect(screen.getByRole("banner").querySelector(".key-status")).toBeNull();
	});

	it.each([
		["Keys: OpenAI found, Brave not requested", []],
		["Keys: OpenAI found, Brave missing", ["Brave missing"]],
		["Keys: OpenAI unreadable, Brave not requested", ["OpenAI unreadable"]],
		[
			"Keys: OpenAI missing, Brave unreadable",
			["OpenAI missing", "Brave unreadable"],
		],
	] as const)(
		"limits warning styling in %s",
		async (keyStatusLine, warnings) => {
			snapshot = {
				...corpus,
				view: { ...corpus.view, key_status_line: keyStatusLine },
			};
			await renderLoaded();
			const line = screen.getByRole("banner").querySelector(".key-status");
			expect(line).toHaveTextContent(keyStatusLine);
			expect(
				Array.from(
					line?.querySelectorAll(".key-status--warning") ?? [],
					(part) => part.textContent,
				),
			).toEqual(warnings);
		},
	);

	it.each([undefined, 42, false, {}])(
		"hides an invalid key status field and keeps the snapshot (%s)",
		async (keyStatusLine) => {
			const view: Record<string, unknown> = { ...corpus.view };
			if (keyStatusLine === undefined) delete view.key_status_line;
			else view.key_status_line = keyStatusLine;
			snapshot = { ...corpus, view } as SnapshotEnvelope;
			await renderLoaded();
			await screen.findByText("https://example.invalid/higher-priority");
			expect(
				screen.getByRole("banner").querySelector(".key-status"),
			).toBeNull();
		},
	);

	it("still displays schema-mismatch and fatal envelopes without a view", async () => {
		snapshot = {
			...corpus,
			schema_version: corpus.schema_version - 1,
			view: null,
		} as unknown as SnapshotEnvelope;
		render(<App />);
		await screen.findByText(/frontend bundle is out of date/);

		emitSnapshot({
			...corpus,
			generation: corpus.generation + 1,
			fatal_message: "Desktop driver stopped",
			view: null,
		} as unknown as SnapshotEnvelope);
		expect(screen.getByText("Desktop driver stopped")).toBeInTheDocument();
	});

	it("renders no job rows in Results mode and falls back to signal candidates", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "Results",
					rows: [],
				},
				signal_candidate_rows: [
					{
						job_id: 7,
						url: "https://example.invalid/candidate",
						score: 90,
						score_band: "High",
						source_tier: "Tier3",
						gist_truncated: "Candidate gist",
						themes: [],
						dupes_count: 0,
						state_label: "Scored",
						signal_key: "candidate",
						outcome: "Selected",
					},
				],
			},
		};
		await renderLoaded();
		expect(
			await screen.findByRole("button", {
				name: "Candidate gist, score 90, high, tier 3, selected",
			}),
		).toBeInTheDocument();
		expect(
			screen.queryByText("https://example.invalid/fixture"),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("textbox", { name: "Search articles" }),
		).not.toBeInTheDocument();
	});

	it.each([3, 4, 6])(
		"shows the first three of %i Results themes",
		async (count) => {
			const themes = Array.from({ length: count }, (_, index) =>
				`Theme ${index + 1}`.padEnd(32, "x"),
			);
			snapshot = {
				...corpus,
				view: {
					...corpus.view,
					desktop_job_list: {
						...corpus.view.desktop_job_list,
						mode: "Results",
					},
					signal_candidate_rows: [candidateRow({ job_id: 7, themes })],
				},
			};
			await renderLoaded();
			const row = screen.getByRole("button", {
				name: "Candidate gist, score 88, high, tier 1, selected",
			});
			for (const theme of themes.slice(0, 3))
				expect(within(row).getByText(theme)).toBeVisible();
			for (const theme of themes.slice(3))
				expect(within(row).queryByText(theme)).not.toBeInTheDocument();
			if (count > 3) {
				expect(within(row).getByText(`+${count - 3}`)).toBeVisible();
				expect(row).toHaveAccessibleDescription(`${count - 3} more themes`);
			} else {
				expect(row).not.toHaveAttribute("aria-describedby");
			}
		},
	);

	it("explains when Results mode has no candidates", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "Results",
					rows: [],
				},
				signal_candidate_rows: [],
			},
		};
		await renderLoaded();
		expect(screen.getByText("No result candidates.")).toBeInTheDocument();
	});

	it("renders the Last 24h fixture and its missing-fetch-time hint", async () => {
		snapshot = last24;
		await renderLoaded();

		expect(screen.getByRole("button", { name: "Last 24h" })).toHaveAttribute(
			"aria-pressed",
			"true",
		);
		expect(
			screen.getByRole("textbox", { name: "Search articles" }),
		).toBeInTheDocument();
		expect(
			Array.from(document.querySelectorAll(".job-list .job-row")).map(
				(row) => row.textContent,
			),
		).toEqual(
			last24.view.desktop_job_list.rows.map(({ url }) =>
				expect.stringContaining(url),
			),
		);
		expect(
			screen.getByText(
				"1 downloaded article has no fetch date, so time-based lists leave it out.",
			),
		).toBeInTheDocument();
	});

	it("uses the Last 24h empty state and preserves match precedence", async () => {
		snapshot = {
			...last24,
			view: {
				...last24.view,
				job_count: 1,
				desktop_job_list: {
					...last24.view.desktop_job_list,
					rows: [],
					query: "rust",
				},
			},
		};
		await renderLoaded();
		expect(screen.getByText("No matches.")).toBeInTheDocument();

		emitSnapshot({
			...snapshot,
			generation: snapshot.generation + 1,
			view: {
				...snapshot.view,
				desktop_job_list: {
					...snapshot.view.desktop_job_list,
					query: "",
				},
			},
		});
		expect(
			screen.getByText("Nothing fetched in the last 24 hours."),
		).toBeInTheDocument();
	});

	it("carries the search text between Since checkpoint and Last 24h", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					query: "rust",
				},
			},
		};
		await renderLoaded();
		await waitFor(() =>
			expect(
				screen.getByRole("textbox", { name: "Search articles" }),
			).toHaveValue("rust"),
		);

		fireEvent.click(screen.getByRole("button", { name: "Last 24h" }));
		emitSnapshot({
			...snapshot,
			generation: snapshot.generation + 1,
			view: {
				...snapshot.view,
				desktop_job_list: {
					...snapshot.view.desktop_job_list,
					mode: "Last24Hours",
				},
			},
		});
		expect(
			screen.getByRole("textbox", { name: "Search articles" }),
		).toHaveValue("rust");

		fireEvent.click(screen.getByRole("button", { name: "Since checkpoint" }));
		emitSnapshot({
			...snapshot,
			generation: snapshot.generation + 2,
			view: {
				...snapshot.view,
				desktop_job_list: {
					...snapshot.view.desktop_job_list,
					mode: "SinceCheckpoint",
				},
			},
		});
		expect(
			screen.getByRole("textbox", { name: "Search articles" }),
		).toHaveValue("rust");
	});

	it("shows the truncation hint with both counts", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					truncated: true,
					scoped_count: 400,
					visible_count: 12,
				},
			},
		};
		await renderLoaded();
		expect(screen.getByText("400 in this list")).toBeVisible();
		const hint = await screen.findByText("Showing the newest 12 of 400.");
		const heading = hint.closest(".job-list-heading");
		const rows = within(screen.getByRole("region", { name: "Articles" }))
			.getByRole("list")
			.closest(".job-list-scroll");
		expect(hint).toBeVisible();
		expect(heading).toContainElement(
			screen.getByRole("heading", { name: "Articles" }),
		);
		expect(heading).toContainElement(
			screen.getByRole("group", { name: "Article list" }),
		);
		expect(heading).toContainElement(
			screen.getByRole("textbox", { name: "Search articles" }),
		);
		expect(heading?.nextElementSibling).toBe(rows);
		expect(rows).toContainElement(screen.getAllByRole("listitem")[0]);
	});

	it("resets article-list scroll on a new scope or search and preserves it on selection and live updates", async () => {
		snapshot = selected;
		await renderLoaded();
		const rows = within(screen.getByRole("region", { name: "Articles" }))
			.getByRole("list")
			.closest<HTMLElement>(".job-list-scroll");
		if (!rows) throw new Error("Missing article list scroll region");
		const list = selected.view.desktop_job_list;
		const selection = list.selected_job;
		if (!selection) throw new Error("Missing selected article");
		const update = (generation: number, patch: Partial<typeof list>) =>
			emitSnapshot({
				...selected,
				generation,
				view: { ...selected.view, desktop_job_list: { ...list, ...patch } },
			});
		const generation = selected.generation;

		rows.scrollTop = 72;
		fireEvent.click(within(rows).getAllByRole("button")[0]);
		expect(rows.scrollTop).toBe(72);
		update(generation + 1, {
			selected_job: { ...selection, job_id: selection.job_id + 1 },
		});
		expect(rows.scrollTop).toBe(72);
		update(generation + 2, {});
		expect(rows.scrollTop).toBe(72);

		update(generation + 3, { query: "new search" });
		expect(rows.scrollTop).toBe(0);
		rows.scrollTop = 72;
		update(generation + 4, { query: "new search", mode: "Last24Hours" });
		expect(rows.scrollTop).toBe(0);
	});

	it("notes jobs hidden for a missing fetch time", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					hidden_without_fetch_time: 3,
				},
			},
		};
		await renderLoaded();
		expect(
			await screen.findByText(
				"3 downloaded articles have no fetch date, so time-based lists leave them out.",
			),
		).toBeInTheDocument();
	});

	it("dispatches SetJobsSearchQuery once after the debounce", async () => {
		await renderLoaded();
		vi.useFakeTimers();
		const input = screen.getByRole("textbox", { name: "Search articles" });
		fireEvent.change(input, { target: { value: "a" } });
		fireEvent.change(input, { target: { value: "ab" } });
		fireEvent.change(input, { target: { value: "abc" } });
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{ payload: { type: "SetJobsSearchQuery", payload: { text: "abc" } } },
			],
		]);
	});

	it("clearing the search cancels the pending query dispatch", async () => {
		await renderLoaded();
		vi.useFakeTimers();
		const input = screen.getByRole("textbox", { name: "Search articles" });
		fireEvent.change(input, { target: { value: "pending" } });
		fireEvent.change(input, { target: { value: "" } });
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toEqual([
			["dispatch_intent", { payload: { type: "ClearJobsSearch" } }],
		]);
		fireEvent.change(input, { target: { value: "pending" } });
		fireEvent.keyDown(input, { key: "Escape" });
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toHaveLength(2);
		expect(intents()).toEqual([
			["dispatch_intent", { payload: { type: "ClearJobsSearch" } }],
			["dispatch_intent", { payload: { type: "ClearJobsSearch" } }],
		]);
	});

	it("changing the list mode cancels the pending query dispatch", async () => {
		await renderLoaded();
		vi.useFakeTimers();
		fireEvent.change(screen.getByRole("textbox", { name: "Search articles" }), {
			target: { value: "pending" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Results" }));
		emitSnapshot({
			...corpus,
			generation: corpus.generation + 1,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "Results",
				},
			},
		});
		expect(
			screen.queryByRole("textbox", { name: "Search articles" }),
		).not.toBeInTheDocument();
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{ payload: { type: "SetJobListMode", payload: { mode: "Results" } } },
			],
		]);
	});

	it("does not keep an undispatched query across a mode change", async () => {
		await renderLoaded();
		vi.useFakeTimers();
		fireEvent.change(screen.getByRole("textbox", { name: "Search articles" }), {
			target: { value: "rust" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Results" }));
		emitSnapshot({
			...corpus,
			generation: corpus.generation + 1,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "Results",
				},
			},
		});
		expect(
			screen.queryByRole("textbox", { name: "Search articles" }),
		).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Since checkpoint" }));
		emitSnapshot({
			...corpus,
			generation: corpus.generation + 2,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "SinceCheckpoint",
					query: "",
				},
			},
		});
		expect(
			screen.getByRole("textbox", { name: "Search articles" }),
		).toHaveValue("");
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{ payload: { type: "SetJobListMode", payload: { mode: "Results" } } },
			],
			[
				"dispatch_intent",
				{
					payload: {
						type: "SetJobListMode",
						payload: { mode: "SinceCheckpoint" },
					},
				},
			],
		]);
	});

	it("unmounting cancels the pending query dispatch", async () => {
		await renderLoaded();
		vi.useFakeTimers();
		fireEvent.change(screen.getByRole("textbox", { name: "Search articles" }), {
			target: { value: "pending" },
		});
		cleanup();
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		expect(intents()).toEqual([]);
	});

	it("dispatches SetJobListMode from the three-mode selector", async () => {
		await renderLoaded();
		fireEvent.click(screen.getByRole("button", { name: "Last 24h" }));
		fireEvent.click(screen.getByRole("button", { name: "Since checkpoint" }));
		fireEvent.click(screen.getByRole("button", { name: "Results" }));
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{
					payload: {
						type: "SetJobListMode",
						payload: { mode: "Last24Hours" },
					},
				},
			],
			[
				"dispatch_intent",
				{
					payload: {
						type: "SetJobListMode",
						payload: { mode: "SinceCheckpoint" },
					},
				},
			],
			[
				"dispatch_intent",
				{ payload: { type: "SetJobListMode", payload: { mode: "Results" } } },
			],
		]);
	});

	it("dispatches SelectJob when a job row is clicked", async () => {
		await renderLoaded();
		const firstRow = corpus.view.desktop_job_list.rows[0];
		const rowButton = screen.getByText(firstRow.url).closest("button");
		if (!rowButton) throw new Error("fixture job must render as a button");
		fireEvent.click(rowButton);
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{
					payload: {
						type: "SelectJob",
						payload: { job_id: firstRow.job_id },
					},
				},
			],
		]);
	});

	it("renders failed job outcomes without passing an object to React", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [
						{
							...corpus.view.desktop_job_list.rows[0],
							has_summary: true,
							outcome: { Failed: { reason: "http 503" } },
						},
					],
				},
			},
		};
		await renderLoaded();
		const row = screen.getByText("Failed").closest("button");
		if (!row) throw new Error("failed fixture must render as a button");
		expect(within(row).getByText("Failed")).toBeInTheDocument();
		expect(within(row).queryByText("news")).not.toBeInTheDocument();
		expect(within(row).queryByText("42 tokens")).not.toBeInTheDocument();
		expect(screen.queryByText("Summary")).not.toBeInTheDocument();
		expect(screen.queryByText("Success")).not.toBeInTheDocument();
	});

	it.each([
		["Cancelled", "Stopped"],
		["Deferred", "Held"],
	] as const)("shows %s as quiet job metadata", async (outcome, marker) => {
		const [fixtureRow] =
			runFinishedWithDownloadDeferral.view.desktop_job_list.rows;
		if (
			fixtureRow.outcome !== "Deferred" ||
			fixtureRow.stage !== "Done" ||
			fixtureRow.origin !== "Direct"
		) {
			throw new Error("expected a settled deferral in the bridge fixture");
		}
		const deferredRow: JobListRowView = {
			...fixtureRow,
			outcome: fixtureRow.outcome,
			stage: fixtureRow.stage,
			origin: fixtureRow.origin,
		};
		const row =
			outcome === "Deferred" ? deferredRow : { ...deferredRow, outcome };
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...runFinishedWithDownloadDeferral.view.desktop_job_list,
					mode: "SinceCheckpoint",
					rows: [row],
					selected_job: { ...row, links: [], list_visibility: "Visible" },
				},
			},
		};

		await renderLoaded();

		const job = within(
			screen.getByRole("button", { name: new RegExp(row.url) }),
		);
		expect(job.queryByText(marker)).toBeInTheDocument();
		expect(job.queryByText("Failed")).not.toBeInTheDocument();

		const detail = within(screen.getByRole("region", { name: row.url }));
		expect(detail.queryByText(marker)).toBeInTheDocument();
		expect(detail.queryByText("Failed")).not.toBeInTheDocument();
	});

	it("keeps a long row title available for the two-line CSS clamp", async () => {
		const longTitle =
			"A deliberately long fixture title that should wrap across two lines before it is ellipsised";
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [
						{
							...corpus.view.desktop_job_list.rows[0],
							summary_title: longTitle,
						},
					],
				},
			},
		};
		await renderLoaded();

		const title = screen.getByText(longTitle);
		expect(title).toHaveClass("row-title");
		expect(title.textContent).toBe(longTitle);
	});

	it("formats fetched timestamps as readable metadata", async () => {
		const timestamp = "2023-11-14T22:13:20Z";
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [
						{
							...corpus.view.desktop_job_list.rows[0],
							fetched_utc: timestamp,
						},
					],
				},
			},
		};
		await renderLoaded();
		expect(screen.queryByText(timestamp)).not.toBeInTheDocument();
		const row = screen
			.getByText(corpus.view.desktop_job_list.rows[0].url)
			.closest("button");
		if (!row) throw new Error("timestamp fixture must render as a button");
		expect(within(row).getByText(/2023/)).toBeInTheDocument();
		expect(within(row).queryByText("news")).not.toBeInTheDocument();
		expect(within(row).queryByText("42 tokens")).not.toBeInTheDocument();
	});

	it("omits job-row metadata when no fetched time or failure exists", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [
						{
							...corpus.view.desktop_job_list.rows[0],
							fetched_utc: null,
							outcome: "Success",
						},
					],
				},
			},
		};
		await renderLoaded();
		const row = screen
			.getByText(corpus.view.desktop_job_list.rows[0].url)
			.closest("button");
		if (!row) throw new Error("metadata fixture must render as a button");
		expect(row.querySelector(".job-row-metadata")).toBeNull();
	});

	it("dispatches SelectJob when a Results candidate row is clicked", async () => {
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					mode: "Results",
					rows: [],
				},
				signal_candidate_rows: [
					{
						job_id: 7,
						url: "https://example.invalid/candidate",
						score: 90,
						score_band: "High",
						source_tier: "Tier3",
						gist_truncated: "Candidate gist",
						themes: [],
						dupes_count: 0,
						state_label: "Scored",
						signal_key: "candidate",
						outcome: null,
					},
				],
			},
		};
		await renderLoaded();
		fireEvent.click(
			await screen.findByRole("button", {
				name: "Candidate gist, score 90, high, tier 3",
			}),
		);
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{ payload: { type: "SelectJob", payload: { job_id: 7 } } },
			],
		]);
	});

	it("renders the selected job in the reading pane when it is outside the list scope", async () => {
		snapshot = selected;
		await renderLoaded();
		const selectedJob = selected.view.desktop_job_list.selected_job;
		if (!selectedJob) throw new Error("selection fixture must select a job");
		expect(selectedJob.list_visibility).toBe("OutsideScope");
		expect(
			selected.view.desktop_job_list.rows.map((row) => row.url),
		).not.toContain(selectedJob.url);
		expect(
			screen.getByRole("heading", { name: selectedJob.url }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", {
				name: "Open example.invalid in browser",
			}),
		).toBeInTheDocument();
		expect(
			screen.getByText("This article is not in this list."),
		).toBeInTheDocument();
	});

	it("opens the selected source through the payload-free core intent", async () => {
		snapshot = selected;
		await renderLoaded();
		fireEvent.click(
			screen.getByRole("button", {
				name: "Open example.invalid in browser",
			}),
		);
		expect(intents()).toContainEqual([
			"dispatch_intent",
			{ payload: { type: "OpenSelectedInBrowser" } },
		]);
	});

	it("explains each selected-job visibility reason", async () => {
		const selectedJob = selected.view.desktop_job_list.selected_job;
		if (!selectedJob) throw new Error("selection fixture must select a job");
		for (const [visibility, message] of Object.entries({
			Visible: "This article is in this list.",
			OutsideScope: "This article is not in this list.",
			QueryMismatch: "This article does not match the search.",
			Capped: "This article is beyond the newest rows shown.",
		}) as [SelectedJobVisibility, string][]) {
			snapshot = {
				...selected,
				view: {
					...selected.view,
					desktop_job_list: {
						...selected.view.desktop_job_list,
						selected_job: { ...selectedJob, list_visibility: visibility },
					},
				},
			};
			const rendered = render(<App />);
			if (visibility === "Visible") {
				expect(screen.queryByText(message)).not.toBeInTheDocument();
				expect(document.querySelector(".selection-visibility")).toBeNull();
			} else {
				expect(await screen.findByText(message)).toBeInTheDocument();
			}
			rendered.unmount();
		}
	});

	it("marks a row as selected only when core sends the selected job id", async () => {
		const selectedJob = selected.view.desktop_job_list.selected_job;
		if (!selectedJob) throw new Error("selection fixture must select a job");
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					selected_job: {
						...selectedJob,
						job_id: corpus.view.desktop_job_list.rows[0].job_id,
					},
				},
			},
		};
		await renderLoaded();
		expect(
			screen
				.getByText(corpus.view.desktop_job_list.rows[0].url)
				.closest("button"),
		).toHaveAttribute("aria-pressed", "true");
	});

	it.each(reviewFixtures)(
		"renders the review workspace for the %s fixture",
		async (_, fixture) => {
			snapshot = fixture as unknown as SnapshotEnvelope;
			await renderLoaded();
			expect(
				screen.getByRole("heading", { name: "Articles" }),
			).toBeInTheDocument();
			expect(document.querySelector(".reading-pane")).not.toBeNull();
		},
	);

	it("renders only body text from a matching body response and opens extracted links by index", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "<span>untrusted markup</span> **Rendered summary** [Fixture link](https://fixture.invalid/link)",
		});
		await renderLoaded();
		expect(await screen.findByText("Rendered summary")).toBeInTheDocument();
		expect(document.querySelector(".markdown-body span")).toBeNull();
		fireEvent.click(screen.getByRole("button", { name: "Fixture link" }));
		expect(intents()).toContainEqual([
			"dispatch_intent",
			{
				payload: {
					type: "OpenExtractedLink",
					payload: { job_id: 1, link_index: 0 },
				},
			},
		]);
	});

	it("keeps a non-matching leading summary heading", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "# A different summary\n\nSummary body",
		});
		await renderLoaded();
		expect(
			await screen.findByRole("heading", {
				name: "A different summary",
				level: 1,
			}),
		).toBeInTheDocument();
	});

	it("leaves a summary without a leading heading untouched", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "Summary body without a heading\n\n# Fixture summary",
		});
		await renderLoaded();
		expect(
			await screen.findByText("Summary body without a heading"),
		).toBeInTheDocument();
		expect(
			screen.getByRole("heading", { name: "Fixture summary", level: 1 }),
		).toBeInTheDocument();
	});

	it("renders an empty summary body without crashing", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "",
		});
		await renderLoaded();
		await waitFor(() =>
			expect(document.querySelector(".markdown-body")).not.toBeNull(),
		);
		expect(document.querySelector(".markdown-body h1")).toBeNull();
	});

	it("never renders remote Markdown images", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "![Remote image](https://fixture.invalid/image.png)",
		});
		await renderLoaded();
		expect(
			await screen.findByText("Remote image (image unavailable)"),
		).toBeInTheDocument();
		expect(document.querySelector(".markdown-body img")).toBeNull();
	});

	it("keeps a mismatched body response visibly stale until the next snapshot", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: "different-body-hash",
			text: "stale content",
		});
		await renderLoaded();
		expect(
			await screen.findByText("Article content changed; refreshing…"),
		).toBeInTheDocument();
		expect(screen.queryByText("stale content")).not.toBeInTheDocument();
	});

	it("treats a null response for a live body reference as unavailable", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, null);
		await renderLoaded();
		expect(
			await screen.findByText("Article content is unavailable."),
		).toBeInTheDocument();
		expect(
			screen.queryByText("Article content changed; refreshing…"),
		).not.toBeInTheDocument();
	});

	it("fetches only the summary and offers no raw-text mode", async () => {
		const rich = runFinishedWithNotice as unknown as SnapshotEnvelope;
		const reference = rich.view.right_pane.summary_markdown;
		if (!reference)
			throw new Error("finished-run fixture must contain a summary body ref");
		snapshot = rich;
		bodyResponses.set(reference.key, {
			content_hash: reference.content_hash,
			text: "Summary only",
		});
		await renderLoaded();
		await screen.findByText("Summary only");
		expect(
			vi.mocked(invoke).mock.calls.filter(([name]) => name === "fetch_body"),
		).toEqual([["fetch_body", { key: "SummaryMarkdown" }]]);
		expect(
			screen.queryByRole("button", { name: "Raw text" }),
		).not.toBeInTheDocument();
	});

	it("distinguishes an empty corpus, an empty scope and an empty search result", async () => {
		snapshot = empty;
		let rendered = render(<App />);
		expect(await screen.findByText("No articles yet.")).toBeInTheDocument();
		rendered.unmount();
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [],
					query: "",
				},
			},
		};
		rendered = render(<App />);
		expect(
			await screen.findByText("Nothing since the checkpoint."),
		).toBeInTheDocument();
		rendered.unmount();
		snapshot = {
			...corpus,
			view: {
				...corpus.view,
				desktop_job_list: {
					...corpus.view.desktop_job_list,
					rows: [],
					query: "query",
				},
			},
		};
		rendered = render(<App />);
		expect(await screen.findByText("No matches.")).toBeInTheDocument();
		rendered.unmount();
	});

	it("dispatches Run and Process unfinished through the restricted intent channel", async () => {
		snapshot = unfinishedWorkAvailable as unknown as SnapshotEnvelope;
		await renderLoaded();
		fireEvent.click(screen.getByRole("button", { name: "Run" }));
		fireEvent.click(
			screen.getByRole("button", { name: /Process unfinished \(/ }),
		);
		await waitFor(() =>
			expect(intents().map(([, arg]) => arg)).toEqual([
				{ payload: { type: "RunPipeline" } },
				{ payload: { type: "ResumeUnfinishedWork" } },
			]),
		);
	});
});

describe("modals and chrome", () => {
	afterEach(() => {
		cleanup();
		window.history.replaceState(null, "", originalUrl);
		vi.useRealTimers();
	});
	beforeEach(() => {
		listeners.clear();
		snapshot = corpus;
		bodyResponses = new Map();
		vi.mocked(invoke).mockClear();
	});

	async function renderWithCommands() {
		await renderLoaded();
		await waitFor(() =>
			expect(listeners.has("harvester://ui-command")).toBe(true),
		);
	}

	function emitUiCommand(payload: unknown) {
		const listener = listeners.get("harvester://ui-command");
		if (!listener) throw new Error("ui-command listener must be registered");
		act(() => listener({ payload }));
	}

	function escapeDialog(dialog: HTMLElement) {
		fireEvent.keyDown(document.activeElement ?? dialog, { key: "Escape" });
		const cancel = new Event("cancel", { cancelable: true });
		fireEvent(dialog, cancel);
		expect(cancel.defaultPrevented).toBe(true);
	}

	it("opens the archive modal from the channel-2 command and cancels on Escape", async () => {
		await renderWithCommands();
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		emitUiCommand(showArchiveDialog);
		const dialog = screen.getByRole("dialog", { name: "Archive export" });
		expect(within(dialog).getByText("2 in total")).toBeInTheDocument();
		escapeDialog(dialog);
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		await waitFor(() =>
			expect(screen.getByRole("button", { name: "Archive…" })).toHaveFocus(),
		);
		expect(intents()).toEqual([
			["dispatch_intent", { payload: { type: "CancelArchiveDialog" } }],
		]);
	});

	it("drops a malformed channel-2 payload without opening anything", async () => {
		await renderWithCommands();
		emitUiCommand({ Unknown: {} });
		emitUiCommand({ ShowArchiveDialog: { request_id: "nope" } });
		emitUiCommand({ ShowArchiveDialog: { request_id: 1 } });
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
	});

	it("submits the archive modal with the request id from the command", async () => {
		snapshot = {
			...selected,
			view: {
				...selected.view,
				desktop_job_list: {
					...selected.view.desktop_job_list,
					rows: corpus.view.desktop_job_list.rows,
				},
			},
		};
		await renderWithCommands();
		emitUiCommand(showArchiveDialog);
		const dialog = screen.getByRole<HTMLDialogElement>("dialog");
		const row = screen.getByRole("button", {
			pressed: true,
			name: /lower-priority/,
		});
		fireEvent.click(
			screen.getByRole("button", { name: "Export full archive (2 articles)" }),
		);
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		expect(dialog.open).toBe(false);
		fireEvent(dialog, new Event("close"));
		expect(screen.getByRole("button", { name: "Archive…" })).toBeEnabled();
		expect.soft(intents()).toEqual([
			[
				"dispatch_intent",
				{
					payload: {
						type: "SubmitArchiveDialog",
						payload: {
							request_id: 1,
							basename: "archive.md",
							set_checkpoint: false,
							use_summaries: true,
							use_signal_candidates: false,
						},
					},
				},
			],
		]);
		await waitFor(() => expect(row).toHaveFocus());
		emitSnapshot({
			...snapshot,
			generation: snapshot.generation + 1,
			view: { ...snapshot.view, archive_enabled: false },
		});
		expect(screen.getByRole("button", { name: "Archive…" })).toBeDisabled();
		expect(row).toHaveFocus();
	});

	it("asks core to open the archive dialog from the header button", async () => {
		await renderWithCommands();
		const archive = screen.getByRole("button", { name: "Archive…" });
		archive.focus();
		fireEvent.click(archive);
		expect(screen.getByRole("button", { name: "Opening…" })).toBeDisabled();
		archive.blur();
		expect(intents()).toEqual([
			["dispatch_intent", { payload: { type: "OpenArchiveDialog" } }],
		]);
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		emitUiCommand(showArchiveDialog);
		expect(
			screen.getByRole("dialog", { name: "Archive export" }),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(archive).toBeEnabled();
		await waitFor(() => expect(archive).toHaveFocus());
	});

	it("focuses the list heading after exporting when the selected row is absent", async () => {
		snapshot = selected;
		await renderWithCommands();
		emitUiCommand(showArchiveDialog);
		fireEvent.click(screen.getByRole("button", { name: /^Export/ }));
		const heading = screen.getByRole("heading", { name: "Articles" });
		expect(heading).toHaveAttribute("tabindex", "-1");
		await waitFor(() => expect(heading).toHaveFocus());
	});

	it("treats a native close without a cancel event as one Archive cancellation", async () => {
		await renderWithCommands();
		emitUiCommand(showArchiveDialog);
		const dialog = screen.getByRole<HTMLDialogElement>("dialog");
		act(() => dialog.close());
		fireEvent(dialog, new Event("close"));
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		await waitFor(() =>
			expect(screen.getByRole("button", { name: "Archive…" })).toHaveFocus(),
		);
		expect(intents()).toEqual([
			["dispatch_intent", { payload: { type: "CancelArchiveDialog" } }],
		]);
	});

	it("keeps focus inside Archive when a live update disables the focused Export", async () => {
		await renderWithCommands();
		emitUiCommand(showArchiveDialog);
		const submit = screen.getByRole("button", { name: /^Export/ });
		submit.focus();
		emitSnapshot({
			...corpus,
			generation: corpus.generation + 1,
			view: { ...corpus.view, archive_enabled: false },
		});
		expect(submit).toBeDisabled();
		expect(screen.getByLabelText("Output file")).toHaveFocus();
	});

	it("does not reopen Add URLs when intake becomes available again", async () => {
		await renderWithCommands();
		fireEvent.keyDown(window, { key: "l", ctrlKey: true });
		expect(screen.getByRole("dialog", { name: "Add URLs" })).toBeVisible();
		for (const [offset, add_urls_enabled] of [false, true].entries()) {
			emitSnapshot({
				...corpus,
				generation: corpus.generation + 1 + offset,
				view: { ...corpus.view, add_urls_enabled },
			});
			expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
		}
	});

	it("replaces an Archive request without canceling it or taking focus from the new dialog", async () => {
		await renderWithCommands();
		emitUiCommand(showArchiveDialog);
		const previous = screen.getByRole<HTMLDialogElement>("dialog");
		fireEvent.change(screen.getByLabelText("Output file"), {
			target: { value: "edited.md" },
		});
		emitUiCommand({
			ShowArchiveDialog: {
				...showArchiveDialog.ShowArchiveDialog,
				request_id: 2,
			},
		});
		expect(previous.open).toBe(false);
		const field = screen.getByLabelText("Output file");
		expect(field).toHaveValue("archive.md");
		await Promise.resolve();
		expect(field).toHaveFocus();
		expect(intents()).toEqual([]);
	});

	it.each(["fatal", "schema"] as const)(
		"closes Archive when the %s screen replaces the app",
		async (kind) => {
			await renderWithCommands();
			emitUiCommand(showArchiveDialog);
			const dialog = screen.getByRole<HTMLDialogElement>("dialog");
			emitSnapshot({
				...corpus,
				generation: corpus.generation + 1,
				...(kind === "fatal"
					? { fatal_message: "Desktop driver stopped" }
					: { schema_version: corpus.schema_version - 1 }),
			});
			expect(dialog.open).toBe(false);
			expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
			await waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
			expect(intents()).toEqual([]);
		},
	);

	it("clears Opening when the next snapshot does not open a dialog", async () => {
		await renderWithCommands();
		fireEvent.click(screen.getByRole("button", { name: "Archive…" }));
		expect(screen.getByRole("button", { name: "Opening…" })).toBeDisabled();
		emitSnapshot({ ...corpus, generation: corpus.generation + 1 });
		expect(screen.getByRole("button", { name: "Archive…" })).toBeEnabled();
	});

	it.each([
		["Working", archiveWorking, "Reading articles 4,000 of 17,981"],
		["Done", archiveDone, "archive.md written: 194 articles"],
		["Failed", archiveFailed, "Archive export failed: disk full"],
	] as const)(
		"renders the %s archive export notice next to Archive",
		async (kind, fixture, text) => {
			const working = kind === "Working";
			snapshot = fixture as unknown as SnapshotEnvelope;
			await renderWithCommands();
			const button = screen.getByRole("button", { name: "Archive…" });
			const status = screen.getByText(text).closest('[role="status"]');
			expect(status).toHaveAttribute("role", "status");
			expect(status).toHaveAttribute("title", text);
			expect(status).toHaveClass(
				`archive-export-notice--${kind.toLowerCase()}`,
			);
			expect(button.nextElementSibling).toBe(status);
			expect(button).toHaveProperty("disabled", working);
			expect(!!status?.querySelector(".archive-export-spinner")).toBe(working);
		},
	);

	it("gates Archive and its open dialog from the core export flag", async () => {
		for (const runFixture of [exportUnavailable, stoppingWithInFlightWork]) {
			snapshot = runFixture as unknown as SnapshotEnvelope;
			await renderWithCommands();
			expect(screen.getByRole("button", { name: "Archive…" })).toBeDisabled();
			emitUiCommand(showArchiveDialog);
			expect(screen.getByRole("button", { name: /^Export/ })).toBeDisabled();
			cleanup();
			listeners.clear();
		}

		snapshot = stoppedWithUnfinishedWork as unknown as SnapshotEnvelope;
		await renderWithCommands();
		expect(screen.getByRole("button", { name: "Archive…" })).toBeEnabled();
		expect(snapshot.view.archive_enabled).toBe(true);
		expect(snapshot.view.resume_enabled).toBe(true);
	});

	const noSaveReason = "Restart the Harvester to load saved history.";

	const noSaveSnapshot: SnapshotEnvelope = {
		...corpus,
		generation: corpus.generation + 1,
		view: {
			...corpus.view,
			add_urls_enabled: false,
			run_disabled_reason: noSaveReason,
			archive_enabled: false,
			archive_disabled_reason: noSaveReason,
		},
	};

	it("disables the Add URLs header button and shows why in a no-save session", async () => {
		snapshot = noSaveSnapshot;
		await renderWithCommands();
		const button = screen.getByRole("button", { name: "Add URLs" });
		expect(button).toBeDisabled();
		expect(button).toHaveAttribute("title", noSaveReason);
	});

	it("Ctrl+L does not open Add URLs when intake is disabled", async () => {
		await renderWithCommands();
		emitSnapshot(noSaveSnapshot);
		const shortcut = new KeyboardEvent("keydown", {
			key: "l",
			ctrlKey: true,
			cancelable: true,
		});
		fireEvent(window, shortcut);
		expect(shortcut.defaultPrevented).toBe(false);
		expect(
			screen.queryByRole("dialog", { name: "Add URLs" }),
		).not.toBeInTheDocument();
	});

	it("disables the Archive button and shows its reason in a no-save session", async () => {
		snapshot = noSaveSnapshot;
		await renderWithCommands();
		const button = screen.getByRole("button", { name: "Archive…" });
		expect(button).toHaveClass("archive-action");
		expect(button).toBeDisabled();
		expect(button).toHaveAttribute("title", noSaveReason);
	});

	it("Ctrl+L opens Add URLs, paste submits, Escape closes", async () => {
		await renderWithCommands();
		fireEvent.keyDown(window, { key: "l", ctrlKey: true });
		const dialog = screen.getByRole("dialog", { name: "Add URLs" });
		fireEvent.paste(within(dialog).getByRole("textbox"), {
			clipboardData: { getData: () => "https://pasted.invalid" },
		});
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{
					payload: {
						type: "SetUrlInput",
						payload: { text: "https://pasted.invalid" },
					},
				},
			],
			["dispatch_intent", { payload: { type: "SubmitUrls" } }],
		]);
		escapeDialog(dialog);
		expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
	});

	it.each(["button", "search", "body"] as const)(
		"returns Add URLs focus to its opener from %s",
		async (from) => {
			await renderWithCommands();
			const button = screen.getByRole("button", { name: "Add URLs" });
			const search = screen.getByRole("textbox", { name: "Search articles" });
			if (from === "button") {
				button.focus();
				fireEvent.click(button);
			} else {
				if (from === "search") search.focus();
				else expect(document.body).toHaveFocus();
				fireEvent.keyDown(window, { key: "l", ctrlKey: true });
			}
			fireEvent.click(screen.getByRole("button", { name: "Close" }));
			await waitFor(() =>
				expect(from === "search" ? search : button).toHaveFocus(),
			);
		},
	);

	it("restores focus without sending an intent when intake disables Add URLs", async () => {
		await renderWithCommands();
		const button = screen.getByRole("button", { name: "Add URLs" });
		button.focus();
		fireEvent.click(button);
		const dialog = screen.getByRole<HTMLDialogElement>("dialog");
		emitSnapshot(noSaveSnapshot);
		expect(dialog.open).toBe(false);
		expect(button).toBeDisabled();
		await waitFor(() =>
			expect(screen.getByRole("heading", { name: "Articles" })).toHaveFocus(),
		);
		expect(intents()).toEqual([]);
	});

	it("Ctrl+F focuses the search box locally without dispatching an intent", async () => {
		await renderWithCommands();
		const input = screen.getByRole("textbox", { name: "Search articles" });
		expect(document.activeElement).not.toBe(input);
		fireEvent.keyDown(window, { key: "f", ctrlKey: true });
		expect(intents()).toEqual([]);
		expect(document.activeElement).toBe(input);
	});

	it("ignores shortcuts while a modal is open", async () => {
		await renderWithCommands();
		fireEvent.keyDown(window, { key: "l", ctrlKey: true });
		const box = screen.getByRole("textbox", { name: "URLs to add" });
		expect(fireEvent.keyDown(box, { key: "l", ctrlKey: true })).toBe(true);
		expect(fireEvent.keyDown(box, { key: "f", ctrlKey: true })).toBe(true);
		expect(box).toHaveFocus();
		expect(intents()).toEqual([]);
		expect(screen.getByRole("dialog", { name: "Add URLs" })).toBeVisible();
	});

	it.each(["Archive export", "Add URLs"])(
		"keeps the active search on Escape from %s",
		async (title) => {
			await renderWithCommands();
			vi.useFakeTimers();
			const input = screen.getByRole("textbox", { name: "Search articles" });
			fireEvent.change(input, { target: { value: "rust" } });
			act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
			vi.useRealTimers();
			if (title === "Archive export") emitUiCommand(showArchiveDialog);
			else fireEvent.click(screen.getByRole("button", { name: "Add URLs" }));

			escapeDialog(screen.getByRole("dialog", { name: title }));
			expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
			expect(input).toHaveValue("rust");
			expect(intents().map(([, arg]) => arg)).toEqual([
				{ payload: { type: "SetJobsSearchQuery", payload: { text: "rust" } } },
				...(title === "Archive export"
					? [{ payload: { type: "CancelArchiveDialog" } }]
					: []),
			]);
			fireEvent.keyDown(window, { key: "Escape" });
			expect(input).toHaveValue("");
			expect(intents().at(-1)?.[1]).toEqual({
				payload: { type: "ClearJobsSearch" },
			});
		},
	);

	it("Escape outside a modal clears an active search", async () => {
		await renderWithCommands();
		vi.useFakeTimers();
		const input = screen.getByRole("textbox", { name: "Search articles" });
		fireEvent.change(input, { target: { value: "rust" } });
		act(() => vi.advanceTimersByTime(JOBS_SEARCH_DEBOUNCE_MS));
		fireEvent.keyDown(window, { key: "Escape" });
		expect(input).toHaveValue("");
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{ payload: { type: "SetJobsSearchQuery", payload: { text: "rust" } } },
			],
			["dispatch_intent", { payload: { type: "ClearJobsSearch" } }],
		]);
	});

	it("renders the archive article meter, quota meter and checkpoint status in the header", async () => {
		snapshot = {
			...corpus,
			view: { ...corpus.view, checkpoint_status_message: "Saving checkpoint…" },
		};
		await renderWithCommands();
		const header = document.querySelector("header") as HTMLElement;
		expect(
			within(header).getByText("0 picked for the next brief"),
		).toBeInTheDocument();
		expect(
			within(header).getByText("LLM calls 0 / unlimited"),
		).toBeInTheDocument();
		expect(within(header).getByRole("status")).toHaveTextContent(
			"Saving checkpoint…",
		);
	});

	it("toggles archive exclusion for the signal candidate of the selected job", async () => {
		const selectedJobId = selected.view.desktop_job_list.selected_job
			?.job_id as number;
		snapshot = {
			...selected,
			view: {
				...selected.view,
				signal_candidate_rows: [candidateRow({ job_id: selectedJobId })],
			},
		};
		await renderWithCommands();
		const toggle = screen.getByRole("button", {
			name: "Leave out of next brief",
		});
		fireEvent.click(toggle);
		expect(intents()).toEqual([
			[
				"dispatch_intent",
				{
					payload: {
						type: "ToggleSignalCandidateExclusion",
						payload: { signal_key: "signal-key" },
					},
				},
			],
		]);
		emitSnapshot({
			...snapshot,
			generation: snapshot.generation + 1,
			view: {
				...snapshot.view,
				signal_candidate_rows: [
					candidateRow({ job_id: selectedJobId, outcome: "Excluded" }),
				],
			},
		});
		expect(screen.getByText("Left out of next brief")).toBeVisible();
		const putBack = screen.getByRole("button", { name: "Put back" });
		expect(putBack).toHaveAccessibleDescription(
			"Lasts until the checkpoint moves: when a morning archive is published, a desktop export moves it, or you change it by hand. A related story can still be picked instead.",
		);
		fireEvent.click(putBack);
		expect(intents()).toHaveLength(2);
		expect(intents()[1]).toEqual(intents()[0]);
	});

	it("offers no exclusion toggle for a job without a scored candidate", async () => {
		snapshot = {
			...selected,
			view: {
				...selected.view,
				signal_candidate_rows: [candidateRow({ job_id: 999, signal_key: "" })],
			},
		};
		await renderWithCommands();
		expect(
			screen.queryByRole("button", {
				name: /Leave out of next brief|Put back/,
			}),
		).not.toBeInTheDocument();
	});
	it("shows the scoring state without a placeholder score, tier or band", async () => {
		const fixture = reviewSnapshots.find(
			([name]) => name === "review results score states",
		)?.[1];
		snapshot = fixture as unknown as SnapshotEnvelope;
		await renderLoaded();
		expect(screen.getByText("6 in this list")).toBeVisible();
		for (const { suffix, text, failed } of [
			{ suffix: "scoring", text: "Scoring…", failed: false },
			{
				suffix: "not scored yet, retries next run",
				text: "Not scored yet – retries next run",
				failed: false,
			},
			{ suffix: "scoring failed", text: "Scoring failed", failed: true },
		]) {
			const row = screen.getByRole("button", {
				name: new RegExp(`, ${suffix}$`),
			});
			expect(row).not.toHaveTextContent(/\b0\b|Tier3|Low/);
			expect(row.querySelector(".priority-badge")).toBeNull();
			expect(
				within(row).getByText(text).classList.contains("failure-marker"),
			).toBe(failed);
		}
		const base = snapshot;
		emitSnapshot({
			...base,
			generation: base.generation + 1,
			view: {
				...base.view,
				signal_candidate_rows: base.view.signal_candidate_rows.map((row) => {
					const label = row.state_label;
					return typeof label === "object" && "Waiting" in label
						? {
								...row,
								state_label: {
									Waiting: { ...label.Waiting, retries_next_run: false },
								},
							}
						: row;
				}),
			},
		});
		const waiting = screen.getByRole("button", {
			name: /system-scoring-failure, not scored$/,
		});
		expect(within(waiting).getByText("Not scored")).toBeVisible();
		const zero = screen.getByRole("button", {
			name: /completed zero score.*score 0, low, tier 1, below threshold/,
		});
		expect(within(zero).getByText("0")).toBeVisible();
		const leftOut = screen.getByRole("button", {
			name: /score 84, high, tier 1, left out of next brief$/,
		});
		expect(within(leftOut).getByText("Left out")).toBeVisible();
	});

	it.each([
		["Scoring", "Scoring…"],
		[
			{ Waiting: { reason: "connection lost", retries_next_run: true } },
			"Not scored yet – retries next run. Last attempt: connection lost",
		],
		[
			{ Waiting: { reason: "connection lost", retries_next_run: false } },
			"Not scored. Last attempt: connection lost",
		],
		[
			{ Failed: { reason: "invalid response" } },
			"Scoring failed: invalid response",
		],
	] as const)(
		"shows %j in the reader for the selected unscored article",
		async (state_label, text) => {
			const selectedJobId = selected.view.desktop_job_list.selected_job?.job_id;
			snapshot = {
				...selected,
				view: {
					...selected.view,
					signal_candidate_rows: [
						candidateRow({
							job_id: selectedJobId,
							signal_key: "",
							state_label,
							outcome: null,
						}),
					],
				},
			};
			await renderWithCommands();
			expect(screen.getByText(text)).toBeVisible();
			expect(
				screen.queryByRole("button", {
					name: /Leave out of next brief|Put back/,
				}),
			).toBeNull();
		},
	);

	it("starts the running panel compact outside probe mode", async () => {
		snapshot = overlappingActiveStages as unknown as SnapshotEnvelope;
		await renderLoaded();
		expect(
			await screen.findByRole("button", { name: "Show run details" }),
		).toHaveAttribute("aria-expanded", "false");
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
	});

	it("starts the running panel expanded on the probe page", async () => {
		window.history.replaceState(null, "", "/?probe=1");
		snapshot = overlappingActiveStages as unknown as SnapshotEnvelope;
		await renderLoaded();
		expect(
			await screen.findByRole("button", { name: "Hide run details" }),
		).toHaveAttribute("aria-expanded", "true");
		expect(
			screen.getByRole("list", { name: "Pipeline stages" }),
		).toBeInTheDocument();
		expect(screen.getByRole("region", { name: "Run" })).toHaveAttribute(
			"data-layout",
			"uncapped",
		);
	});
});
