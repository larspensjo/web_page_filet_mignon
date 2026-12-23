import aiUnavailable from "@fixtures/snapshots/ai_unavailable.json";
import exportUnavailable from "@fixtures/snapshots/export_unavailable_during_run.json";
import overlappingActiveStages from "@fixtures/snapshots/overlapping_active_stages.json";
import reprocessNotice from "@fixtures/snapshots/reprocess_notice.json";
import betweenRuns from "@fixtures/snapshots/review_between_runs_idle.json";
import runFinishedWithDownloadDeferral from "@fixtures/snapshots/run_finished_with_download_deferral.json";
import runFinishedWithNotice from "@fixtures/snapshots/run_finished_with_notice.json";
import runFinishedWithSourceFailures from "@fixtures/snapshots/run_finished_with_source_failures.json";
import runInProgressWithFailures from "@fixtures/snapshots/run_in_progress_with_failures.json";
import runInProgressWithReusedResults from "@fixtures/snapshots/run_in_progress_with_reused_results.json";
import runStoppedByAiBudget from "@fixtures/snapshots/run_stopped_by_ai_budget.json";
import stoppedWithUnfinishedWork from "@fixtures/snapshots/stopped_with_unfinished_work_export_enabled.json";
import stoppingWithInFlightWork from "@fixtures/snapshots/stopping_with_in_flight_work.json";
import unfinishedWorkAvailable from "@fixtures/snapshots/unfinished_work_available.json";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dispatchIntent } from "../ipc/intent";
import type { SnapshotEnvelope, StageProgress } from "../ipc/types";
import {
	estimateActiveStageEtas,
	newWork,
	presentStageRows,
	RunSurface,
	stageTrackState,
} from "./RunSurface";

vi.mock("../ipc/intent", () => ({ dispatchIntent: vi.fn() }));

const inProgress = runInProgressWithFailures as unknown as SnapshotEnvelope;
const reusedResults =
	runInProgressWithReusedResults as unknown as SnapshotEnvelope;
const finished = runFinishedWithNotice as unknown as SnapshotEnvelope;
const budgetStopped = runStoppedByAiBudget as unknown as SnapshotEnvelope;
const sourceFailures =
	runFinishedWithSourceFailures as unknown as SnapshotEnvelope;
const overlapping = overlappingActiveStages as unknown as SnapshotEnvelope;
const unfinished = unfinishedWorkAvailable as unknown as SnapshotEnvelope;
const stopping = stoppingWithInFlightWork as unknown as SnapshotEnvelope;
const stoppedUnfinished =
	stoppedWithUnfinishedWork as unknown as SnapshotEnvelope;
const exportBusy = exportUnavailable as unknown as SnapshotEnvelope;
const reprocess = reprocessNotice as unknown as SnapshotEnvelope;

type StageName = StageProgress["stage"];

function makeStages(
	overrides: Partial<Record<StageName, Partial<StageProgress>>> = {},
): StageProgress[] {
	return inProgress.view.run_progress.stages.map(({ stage }) => ({
		stage,
		status: "Pending",
		completed: 0,
		reused: 0,
		failed: 0,
		deferred: 0,
		total: 0,
		total_is_final: false,
		started_at_utc: null,
		ended_at_utc: null,
		...overrides[stage],
	}));
}

function viewWithStages(stages: StageProgress[]): SnapshotEnvelope["view"] {
	return {
		...inProgress.view,
		run_state: "Active",
		run_progress: { ...inProgress.view.run_progress, stages },
	};
}

function expandDetails() {
	fireEvent.click(screen.getByRole("button", { name: "Show run details" }));
	expect(
		screen.getByRole("button", { name: "Hide run details" }),
	).toHaveAttribute("aria-expanded", "true");
}

function renderExpanded(view: ReactElement) {
	const result = render(view);
	expandDetails();
	return result;
}

function expectSafeRunFocus() {
	const heading = screen.getByRole("heading", { name: "Run" });
	expect(heading).toHaveFocus();
	expect(heading).toHaveAttribute("tabindex", "-1");
	for (const key of ["Enter", " "]) {
		fireEvent.keyDown(heading, { key });
		fireEvent.keyUp(heading, { key });
	}
	expect(dispatchIntent).not.toHaveBeenCalledWith({ type: "RunPipeline" });
}

function stageRow(stage: StageName): HTMLElement {
	const row = document.querySelector<HTMLElement>(`[data-stage="${stage}"]`);
	expect(row).not.toBeNull();
	return row as HTMLElement;
}

function glanceBar(stage: StageName): HTMLElement {
	const bar = document.querySelector<HTMLElement>(
		`.run-glance-bar[data-glance-stage="${stage}"]`,
	);
	expect(bar).not.toBeNull();
	return bar as HTMLElement;
}

function meterPercent(meter: HTMLElement): number {
	return Number.parseFloat(meter.style.getPropertyValue("--stage-progress"));
}

function ownerRunEndStages(): StageProgress[] {
	return makeStages({
		ScanningSources: {
			status: "Done",
			total: 28,
			completed: 27,
			failed: 1,
			total_is_final: true,
		},
		DownloadingArticles: {
			status: "Done",
			total: 25,
			completed: 23,
			failed: 2,
			total_is_final: true,
		},
		LoadingArticles: {
			status: "Done",
			total: 158,
			completed: 158,
			total_is_final: true,
		},
		Triaging: {
			status: "Done",
			total: 158,
			reused: 127,
			completed: 152,
			total_is_final: true,
		},
		Summarizing: {
			status: "Done",
			total: 140,
			reused: 118,
			completed: 135,
			total_is_final: true,
		},
		ScoringSignals: {
			status: "Done",
			total: 135,
			reused: 110,
			completed: 135,
			total_is_final: true,
		},
	});
}

describe("RunSurface", () => {
	it("renders the AI unavailable message on the Run surface", () => {
		const snapshot = aiUnavailable as unknown as SnapshotEnvelope;
		const { rerender } = render(<RunSurface view={snapshot.view} />);
		expect(
			screen.getByText(snapshot.view.ai_unavailable_message as string),
		).toBeVisible();
		expect(
			screen.getByText(snapshot.view.ai_unavailable_message as string),
		).not.toHaveClass("run-reprocess-notice--warning");
		const refusal =
			"AI features unavailable: saved results could not be opened: .summary_cache.ron: parse RON failed. Restore the file from backup or move it aside, then restart.";
		rerender(
			<RunSurface
				view={{ ...snapshot.view, ai_unavailable_message: refusal }}
			/>,
		);
		expect(screen.getByText(refusal)).toBeVisible();
		expect(screen.getByText(refusal)).toHaveClass(
			"run-reprocess-notice--warning",
		);
	});
	afterEach(() => {
		cleanup();
		vi.clearAllMocks();
		vi.useRealTimers();
	});

	it("renders the six projected stages, failure counts and waiting stages", () => {
		renderExpanded(<RunSurface view={inProgress.view} />);

		expect(screen.getByText("Scanning sources")).toBeInTheDocument();
		expect(screen.getByText("Triaging")).toBeInTheDocument();
		expect(screen.getAllByText("Done")).toHaveLength(3);
		expect(screen.getByText("Estimating…")).toBeInTheDocument();
		expect(screen.getByText("0 of 2 to do · 1 failed")).toBeInTheDocument();
		expect(document.querySelectorAll(".stage-row")).toHaveLength(6);
		expect(screen.getAllByRole("meter")).toHaveLength(5);
		expect(document.querySelectorAll(".stage-bar-slot")).toHaveLength(1);
		expect(
			stageRow("LoadingArticles").querySelector(".stage-bar-slot"),
		).toHaveAttribute("aria-hidden", "true");
		expect(document.querySelector(".run-eta")).toBeNull();
		expect(
			document.querySelector('[data-stage="ScoringSignals"] .stage-status'),
		).toHaveTextContent("Waiting for articles");
	});

	it("shows remaining work rather than completed work, including in-flight items", () => {
		const stages = makeStages({
			Triaging: { status: "Active", total: 69, completed: 61 },
		});
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);
		const meter = screen.getByRole("meter", { name: "Triaging work to do" });
		expect(
			within(stageRow("Triaging")).getByText("8 of 69 to do"),
		).toBeVisible();
		expect(meter).toHaveAttribute("aria-valuemin", "0");
		expect(meter).toHaveAttribute("aria-valuenow", "8");
		expect(meter).toHaveAttribute("aria-valuetext", "8 of 69 to do");
		expect(
			presentStageRows(stages, false).find(
				(row) => row.stage.stage === "Triaging",
			),
		).toMatchObject({
			countText: "8 of 69 to do",
			bar: { remaining: 8, scale: 69 },
		});
	});

	it("shares the largest current article total as the scale even when that stage is Done", () => {
		const stages = makeStages({
			ScanningSources: { total: 999 },
			LoadingArticles: { total: 999, completed: 999 },
			DownloadingArticles: { status: "Done", total: 69, completed: 69 },
			Summarizing: { status: "Active", total: 22, completed: 15, failed: 3 },
		});
		const { rerender } = renderExpanded(
			<RunSurface view={viewWithStages(stages)} />,
		);
		const meter = screen.getByRole("meter", { name: "Summarizing work to do" });
		expect(
			within(stageRow("Summarizing")).getByText("4 of 22 to do · 3 failed"),
		).toBeVisible();
		expect(meter).toHaveAttribute("aria-valuenow", "4");
		expect(meter).toHaveAttribute("aria-valuetext", "4 of 22 to do · 3 failed");
		expect(meterPercent(meter)).toBeCloseTo(5.8, 1);
		for (const name of [
			"DownloadingArticles",
			"Triaging",
			"Summarizing",
			"ScoringSignals",
		] as const) {
			expect(within(stageRow(name)).getByRole("meter")).toHaveAttribute(
				"aria-valuemax",
				"69",
			);
		}
		// Any article stage can supply the scale, and a new snapshot replaces it.
		for (const name of [
			"DownloadingArticles",
			"Triaging",
			"Summarizing",
			"ScoringSignals",
		] as const) {
			rerender(
				<RunSurface
					view={viewWithStages(
						makeStages({
							[name]: { status: "Done", total: 100, completed: 100 },
						}),
					)}
				/>,
			);
			expect(
				within(stageRow("DownloadingArticles")).getByRole("meter"),
			).toHaveAttribute("aria-valuemax", "100");
		}
		rerender(
			<RunSurface
				view={viewWithStages(makeStages({ Triaging: { total: 10 } }))}
			/>,
		);
		expect(within(stageRow("Triaging")).getByRole("meter")).toHaveAttribute(
			"aria-valuemax",
			"10",
		);
	});

	it("scales Scanning sources against its own total independently of article totals", () => {
		const stages = makeStages({
			ScanningSources: { status: "Active", total: 12, completed: 8 },
			DownloadingArticles: { total: 69 },
		});
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);
		const meter = screen.getByRole("meter", {
			name: "Scanning sources work to do",
		});
		expect(
			within(stageRow("ScanningSources")).getByText("4 of 12 to do"),
		).toBeVisible();
		expect(meter).toHaveAttribute("aria-valuemax", "12");
		expect(meter).toHaveAttribute("aria-valuenow", "4");
		expect(meterPercent(meter)).toBeCloseTo(33.3, 1);
	});

	it("keeps Loading articles as a done count with an aria-hidden bar placeholder", () => {
		const stages = makeStages({
			LoadingArticles: { total: 69, completed: 69 },
		});
		const { rerender } = renderExpanded(
			<RunSurface view={viewWithStages(stages)} />,
		);
		const assertLoading = (count: string) => {
			const row = stageRow("LoadingArticles");
			expect(within(row).getByText(count)).toBeVisible();
			expect(within(row).queryByRole("meter")).toBeNull();
			expect(row.children[2]).toHaveClass("stage-bar-slot");
			expect(row.children[2]).toHaveAttribute("aria-hidden", "true");
			expect(row.children[3]).toHaveClass("stage-status");
		};
		assertLoading("69 done");
		expect(
			presentStageRows(stages, false).find(
				(row) => row.stage.stage === "LoadingArticles",
			)?.bar,
		).toBeNull();
		rerender(
			<RunSurface
				view={viewWithStages(
					makeStages({
						LoadingArticles: { status: "Failed", total: 1, failed: 1 },
					}),
				)}
			/>,
		);
		assertLoading("0 done · 1 failed");
	});

	it("shows zero-total Pending rows as muted with empty meters and 0 to do", () => {
		renderExpanded(<RunSurface view={viewWithStages(makeStages())} />);
		const row = stageRow("Triaging");
		expect(row).toHaveClass("stage-row--muted");
		expect(within(row).getByText("0 to do")).toBeVisible();
		const meter = within(row).getByRole("meter");
		expect(meter).toHaveAttribute("aria-valuenow", "0");
		expect(meter).toHaveAttribute("aria-valuemax", "0");
		expect(meterPercent(meter)).toBe(0);
	});

	it("keeps zero-total Pending rows muted and warning when failures override the compact track", () => {
		const stages = makeStages({
			Triaging: { status: "Pending", total: 0, failed: 1 },
		});
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);

		expect(stageRow("Triaging")).toHaveClass(
			"stage-row--muted",
			"stage-row--warning",
		);
		expect(glanceBar("Triaging")).toHaveAttribute("data-track", "warning");
	});

	it("shows the owner's run end state using only new work", () => {
		const stages = ownerRunEndStages();
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);
		const expectedRows = [
			["ScanningSources", "0 of 28 to do · 1 failed", 0],
			["DownloadingArticles", "0 of 25 to do · 2 failed", 0],
			["LoadingArticles", "158 done", null],
			["Triaging", "6 of 31 to do", 19.4],
			["Summarizing", "5 of 22 to do", 16.1],
			["ScoringSignals", "0 of 25 to do", 0],
		] as const;
		for (const [name, count, percent] of expectedRows) {
			const row = stageRow(name);
			expect(row.querySelector(".stage-count")).toHaveTextContent(
				new RegExp(`^${count}$`),
			);
			const meter = within(row).queryByRole("meter");
			if (percent === null) {
				expect(meter).toBeNull();
				continue;
			}
			expect(meter).not.toBeNull();
			expect(meter).toHaveAttribute("aria-valuetext", count);
			expect(Number(meterPercent(meter as HTMLElement).toFixed(1))).toBe(
				percent,
			);
		}
		for (const name of [
			"DownloadingArticles",
			"Triaging",
			"Summarizing",
			"ScoringSignals",
		] as const)
			expect(within(stageRow(name)).getByRole("meter")).toHaveAttribute(
				"aria-valuemax",
				"31",
			);
		expect(
			screen.getByRole("list", { name: "Pipeline stages" }),
		).not.toHaveTextContent(/reused/i);
	});

	it("shows an all-reused model stage as zero work without muting it", () => {
		const stages = makeStages({
			Summarizing: {
				status: "Active",
				total: 118,
				reused: 118,
				completed: 118,
			},
		});
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);
		const row = stageRow("Summarizing");
		const meter = within(row).getByRole("meter");
		expect(row.querySelector(".stage-count")).toHaveTextContent(/^0 to do$/);
		expect(row).not.toHaveClass("stage-row--muted");
		expect(meter).toHaveAttribute("aria-valuemax", "0");
		expect(meter).toHaveAttribute("aria-valuenow", "0");
		expect(meterPercent(meter)).toBe(0);
	});

	it("counts only new work while Stopping", () => {
		const stages = ownerRunEndStages();
		const view = viewWithStages(stages);
		renderExpanded(
			<RunSurface
				view={{ ...view, run_state: { Stopping: { in_flight: 1 } } }}
			/>,
		);
		const expectedCounts = [
			["ScanningSources", "27 done · 1 failed"],
			["DownloadingArticles", "23 done · 2 failed"],
			["LoadingArticles", "158 done"],
			["Triaging", "25 done"],
			["Summarizing", "17 done"],
			["ScoringSignals", "25 done"],
		] as const;
		for (const [name, count] of expectedCounts)
			expect(stageRow(name).querySelector(".stage-count")).toHaveTextContent(
				new RegExp(`^${count}$`),
			);
		for (const meter of screen.getAllByRole("meter")) {
			expect(meter).toHaveAttribute("aria-valuenow", "0");
			expect(meterPercent(meter)).toBe(0);
		}
	});

	it("estimates ETA from new work and shows Estimating when none has settled", () => {
		vi.useFakeTimers();
		vi.setSystemTime(new Date("2023-11-14T22:14:00Z"));
		const stages = makeStages({
			Triaging: {
				status: "Active",
				total: 40,
				reused: 30,
				completed: 35,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:13:10Z",
			},
		});
		expect(estimateActiveStageEtas(stages, "2023-11-14T22:14:00Z")).toEqual([
			{ stage: "Triaging", seconds: 50 },
		]);
		const { rerender } = renderExpanded(
			<RunSurface view={viewWithStages(stages)} />,
		);
		expect(
			stageRow("Triaging").querySelector(".stage-status"),
		).toHaveTextContent("about 50 sec left");

		const noNewWorkSettled = stages.map((stage) =>
			stage.stage === "Triaging" ? { ...stage, completed: 30 } : stage,
		);
		expect(
			estimateActiveStageEtas(noNewWorkSettled, "2023-11-14T22:14:00Z"),
		).toEqual([]);
		rerender(<RunSurface view={viewWithStages(noNewWorkSettled)} />);
		expect(
			stageRow("Triaging").querySelector(".stage-status"),
		).toHaveTextContent("Estimating…");
	});

	it("clamps new-work totals and completions at zero", () => {
		const stages = makeStages({
			Triaging: { total: 10, reused: 6, completed: 2 },
			Summarizing: { total: 2, reused: 5, completed: 3 },
		});
		const triaging = stages.find((stage) => stage.stage === "Triaging");
		const summarizing = stages.find((stage) => stage.stage === "Summarizing");
		expect(triaging).toBeDefined();
		expect(summarizing).toBeDefined();
		expect(newWork(triaging as StageProgress)).toEqual({ total: 4, done: 0 });
		expect(newWork(summarizing as StageProgress)).toEqual({
			total: 0,
			done: 0,
		});

		const { rerender } = renderExpanded(
			<RunSurface view={viewWithStages(stages)} />,
		);
		expect(
			stageRow("Triaging").querySelector(".stage-count"),
		).toHaveTextContent("4 of 4 to do");
		expect(
			stageRow("Summarizing").querySelector(".stage-count"),
		).toHaveTextContent(/^0 to do$/);
		const view = viewWithStages(stages);
		rerender(
			<RunSurface
				view={{ ...view, run_state: { Stopping: { in_flight: 1 } } }}
			/>,
		);
		expect(
			stageRow("Triaging").querySelector(".stage-count"),
		).toHaveTextContent(/^0 done$/);
		expect(
			stageRow("Summarizing").querySelector(".stage-count"),
		).toHaveTextContent(/^0 done$/);
	});

	it("renders exact new-work counts from the reused-results fixture", () => {
		renderExpanded(<RunSurface view={reusedResults.view} />);
		const expectedRows = [
			["ScanningSources", "0 to do", 0],
			["DownloadingArticles", "0 to do", 0],
			["LoadingArticles", "5 done", null],
			["Triaging", "4 of 4 to do", 100],
			["Summarizing", "0 to do", 0],
			["ScoringSignals", "0 to do", 0],
		] as const;
		for (const [name, count, percent] of expectedRows) {
			const row = stageRow(name);
			expect(row.querySelector(".stage-count")).toHaveTextContent(
				new RegExp(`^${count}$`),
			);
			const meter = within(row).queryByRole("meter");
			if (percent === null) {
				expect(meter).toBeNull();
				continue;
			}
			expect(meter).not.toBeNull();
			expect(meter).toHaveAttribute("aria-valuetext", count);
			expect(Number(meterPercent(meter as HTMLElement).toFixed(1))).toBe(
				percent,
			);
		}
	});

	it("replays admission, reuse, new work and Stop with snapshot-pure bars", () => {
		type ExpectedRow = readonly [
			name: StageName,
			count: string,
			percent: number | null,
		];
		const pressed = makeStages();
		const admittedWithReuse = makeStages({
			ScanningSources: {
				status: "Done",
				total: 28,
				completed: 27,
				failed: 1,
			},
			DownloadingArticles: { status: "Active", total: 25, completed: 5 },
			LoadingArticles: { status: "Active", total: 135, completed: 135 },
			Triaging: {
				status: "Active",
				total: 135,
				reused: 127,
				completed: 127,
			},
			Summarizing: {
				status: "Active",
				total: 118,
				reused: 118,
				completed: 118,
			},
			ScoringSignals: {
				status: "Active",
				total: 110,
				reused: 110,
				completed: 110,
			},
		});
		const ownerEnd = ownerRunEndStages();
		const stoppingRows: ExpectedRow[] = [
			["ScanningSources", "27 done · 1 failed", 0],
			["DownloadingArticles", "23 done · 2 failed", 0],
			["LoadingArticles", "158 done", null],
			["Triaging", "25 done", 0],
			["Summarizing", "17 done", 0],
			["ScoringSignals", "25 done", 0],
		];
		const steps: {
			stages: StageProgress[];
			rows: ExpectedRow[];
			stopping?: boolean;
		}[] = [
			{
				stages: pressed,
				rows: [
					["ScanningSources", "0 to do", 0],
					["DownloadingArticles", "0 to do", 0],
					["LoadingArticles", "0 done", null],
					["Triaging", "0 to do", 0],
					["Summarizing", "0 to do", 0],
					["ScoringSignals", "0 to do", 0],
				],
			},
			{
				stages: admittedWithReuse,
				rows: [
					["ScanningSources", "0 of 28 to do · 1 failed", 0],
					["DownloadingArticles", "20 of 25 to do", 80],
					["LoadingArticles", "135 done", null],
					["Triaging", "8 of 8 to do", 32],
					["Summarizing", "0 to do", 0],
					["ScoringSignals", "0 to do", 0],
				],
			},
			{
				stages: ownerEnd,
				rows: [
					["ScanningSources", "0 of 28 to do · 1 failed", 0],
					["DownloadingArticles", "0 of 25 to do · 2 failed", 0],
					["LoadingArticles", "158 done", null],
					["Triaging", "6 of 31 to do", 19.4],
					["Summarizing", "5 of 22 to do", 16.1],
					["ScoringSignals", "0 of 25 to do", 0],
				],
			},
			{
				stages: ownerEnd.map((stage) =>
					stage.stage === "Triaging"
						? {
								...stage,
								status: "Active",
								total_is_final: true,
								started_at_utc: "2023-11-14T22:13:20Z",
							}
						: stage,
				),
				rows: stoppingRows,
				stopping: true,
			},
		];
		const assertRows = (expected: ExpectedRow[]) => {
			expect(screen.getAllByRole("meter")).toHaveLength(5);
			for (const [name, count, percent] of expected) {
				const row = stageRow(name);
				expect(row.querySelector(".stage-count")).toHaveTextContent(count);
				const meter = within(row).queryByRole("meter");
				if (percent === null) {
					expect(meter).toBeNull();
					continue;
				}
				expect(meter).not.toBeNull();
				expect(meter).toHaveAttribute("aria-valuetext", count);
				expect(Number(meterPercent(meter as HTMLElement).toFixed(1))).toBe(
					percent,
				);
			}
		};
		const captureRows = () =>
			Array.from(document.querySelectorAll<HTMLElement>(".stage-row")).map(
				(row) => ({
					name: row.dataset.stage,
					count: row.querySelector(".stage-count")?.textContent,
					percent: row.querySelector<HTMLElement>(".stage-bar")
						? meterPercent(
								row.querySelector<HTMLElement>(".stage-bar") as HTMLElement,
							)
						: null,
				}),
			);
		const { rerender, unmount } = renderExpanded(
			<RunSurface view={viewWithStages(pressed)} />,
		);
		let ownerEndOutput: ReturnType<typeof captureRows> = [];
		for (const step of steps) {
			const view = viewWithStages(step.stages);
			rerender(
				<RunSurface
					view={
						step.stopping
							? { ...view, run_state: { Stopping: { in_flight: 1 } } }
							: view
					}
				/>,
			);
			assertRows(step.rows);
			if (step.stopping) {
				expect(
					stageRow("Triaging").querySelector(".stage-status"),
				).toHaveTextContent(/^In progress$/);
				for (const meter of screen.getAllByRole("meter"))
					expect(meter).toHaveAttribute("aria-valuenow", "0");
			} else if (step.stages === ownerEnd) {
				ownerEndOutput = captureRows();
			}
		}
		unmount();
		renderExpanded(<RunSurface view={viewWithStages(ownerEnd)} />);
		assertRows(steps[2].rows);
		expect(captureRows()).toEqual(ownerEndOutput);
	});

	it("floors remaining work at zero when completions and failures exceed the total", () => {
		const stages = makeStages({
			Triaging: { total: 4, completed: 3, failed: 2 },
		});
		renderExpanded(<RunSurface view={viewWithStages(stages)} />);
		const meter = screen.getByRole("meter", { name: "Triaging work to do" });
		expect(meter).toHaveAttribute("aria-valuenow", "0");
		expect(meter).toHaveAttribute("aria-valuetext", "0 of 4 to do · 2 failed");
		expect(meterPercent(meter)).toBe(0);
		expect(
			presentStageRows(stages, false).find(
				(row) => row.stage.stage === "Triaging",
			)?.bar,
		).toEqual({ remaining: 0, scale: 4, percent: 0 });
	});

	it("empties all Stopping meters and shows done counts as in-flight work drains", () => {
		const { rerender } = renderExpanded(<RunSurface view={stopping.view} />);
		const assertStopping = (stages: StageProgress[]) => {
			expect(screen.getAllByRole("meter")).toHaveLength(5);
			for (const meter of screen.getAllByRole("meter")) {
				expect(meter).toHaveAttribute("aria-valuenow", "0");
				expect(meterPercent(meter)).toBe(0);
			}
			for (const stage of stages) {
				const count = `${stage.completed} done${stage.failed > 0 ? ` · ${stage.failed} failed` : ""}`;
				expect(
					stageRow(stage.stage).querySelector(".stage-count"),
				).toHaveTextContent(new RegExp(`^${count}$`));
				const bar = within(stageRow(stage.stage)).queryByRole("meter");
				if (bar) expect(bar).toHaveAttribute("aria-valuetext", count);
			}
		};
		assertStopping(stopping.view.run_progress.stages);
		expect(
			stageRow("Triaging").querySelector(".stage-count"),
		).toHaveTextContent(/^0 done$/);
		const stages = stopping.view.run_progress.stages.map((stage) => ({
			...stage,
			completed: stage.stage === "Triaging" ? 1 : stage.completed,
			failed: stage.stage === "LoadingArticles" ? 1 : stage.failed,
		}));
		rerender(
			<RunSurface
				view={{
					...stopping.view,
					run_progress: { ...stopping.view.run_progress, stages },
				}}
			/>,
		);
		assertStopping(stages);
		expect(
			stageRow("Triaging").querySelector(".stage-count"),
		).toHaveTextContent(/^1 done$/);
	});

	it("uses plain stage statuses only while Stopping and preserves Active ETAs and fallbacks", () => {
		vi.useFakeTimers();
		vi.setSystemTime(new Date("2023-11-14T22:13:50Z"));
		const { rerender } = renderExpanded(<RunSurface view={stopping.view} />);
		expect(
			stageRow("Triaging").querySelector(".stage-status"),
		).toHaveTextContent(/^In progress$/);
		expect(screen.queryByText("Estimating…")).toBeNull();
		const stages = makeStages({
			ScanningSources: { status: "Done", total: 12, completed: 12 },
			DownloadingArticles: { status: "Active", total: 4, total_is_final: true },
			LoadingArticles: { status: "Failed", total: 1, failed: 1 },
			Triaging: {
				status: "Active",
				total: 4,
				completed: 2,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:13:20Z",
			},
			Summarizing: {
				status: "Active",
				total: 2,
				completed: 2,
				total_is_final: true,
			},
			ScoringSignals: { status: "Active" },
		});
		const activeView = viewWithStages(stages);
		rerender(<RunSurface view={activeView} />);
		const activeStatuses = [
			"Done",
			"Estimating…",
			"Failed",
			"about 30 sec left",
			"Finishing…",
			"Waiting for articles",
		];
		stages.forEach((stage, index) => {
			expect(
				stageRow(stage.stage).querySelector(".stage-status")?.textContent,
			).toBe(activeStatuses[index]);
		});
		rerender(
			<RunSurface
				view={{ ...activeView, run_state: { Stopping: { in_flight: 1 } } }}
			/>,
		);
		const stoppingStatuses = [
			"Done",
			"In progress",
			"Failed",
			"In progress",
			"In progress",
			"In progress",
		];
		stages.forEach((stage, index) => {
			expect(
				stageRow(stage.stage).querySelector(".stage-status")?.textContent,
			).toBe(stoppingStatuses[index]);
		});
		for (const text of [
			/about .* left/,
			"Estimating…",
			"Finishing…",
			"Waiting for articles",
		])
			expect(screen.queryByText(text)).toBeNull();
		rerender(<RunSurface view={activeView} />);
		stages.forEach((stage, index) => {
			expect(
				stageRow(stage.stage).querySelector(".stage-status")?.textContent,
			).toBe(activeStatuses[index]);
		});
	});

	it("retains warning styling for failures and Failed stages in Active and Stopping runs", () => {
		const stages = makeStages({
			Summarizing: { status: "Active", total: 22, completed: 15, failed: 3 },
			LoadingArticles: { status: "Failed", total: 1, failed: 1 },
			ScoringSignals: { status: "Failed", total: 1 },
		});
		const view = viewWithStages(stages);
		const { rerender } = renderExpanded(<RunSurface view={view} />);
		for (const run_state of [
			"Active",
			{ Stopping: { in_flight: 1 } },
		] as const) {
			rerender(<RunSurface view={{ ...view, run_state }} />);
			for (const name of [
				"Summarizing",
				"LoadingArticles",
				"ScoringSignals",
			] as const)
				expect(stageRow(name)).toHaveClass("stage-row--warning");
		}
	});

	it("replays arrival, draining, regrowth and Stop with snapshot-pure remaining bars", () => {
		const pressed = makeStages();
		const poll = makeStages({
			ScanningSources: { status: "Active", total: 12 },
		});
		const firstWave = makeStages({
			ScanningSources: { status: "Active", total: 12, completed: 8 },
			DownloadingArticles: { status: "Active", total: 30, completed: 10 },
			LoadingArticles: { status: "Active", total: 10, completed: 10 },
			Triaging: { status: "Active", total: 10 },
		});
		const backlog = makeStages({
			ScanningSources: { status: "Done", total: 12, completed: 12 },
			DownloadingArticles: { status: "Active", total: 69, completed: 40 },
			LoadingArticles: { status: "Active", total: 40, completed: 40 },
			Triaging: { status: "Active", total: 40, completed: 20 },
			Summarizing: { status: "Active", total: 15, completed: 10 },
			ScoringSignals: { status: "Active", total: 5, completed: 1 },
		});
		const drained = makeStages({
			ScanningSources: { status: "Done", total: 12, completed: 12 },
			DownloadingArticles: { status: "Done", total: 69, completed: 69 },
			LoadingArticles: { status: "Active", total: 69, completed: 69 },
			Triaging: { status: "Active", total: 69, completed: 61 },
			Summarizing: { status: "Active", total: 22, completed: 15, failed: 3 },
			ScoringSignals: { status: "Active", total: 5, completed: 5 },
		});
		const regrowth = drained.map((stage) =>
			stage.stage === "ScoringSignals"
				? { ...stage, total: 12, completed: 5 }
				: stage,
		);
		type ExpectedRow = [count: string, percent: number | null];
		const regrowthRows: ExpectedRow[] = [
			["0 of 12 to do", 0],
			["0 of 69 to do", 0],
			["69 done", null],
			["8 of 69 to do", 11.6],
			["4 of 22 to do · 3 failed", 5.8],
			["7 of 12 to do", 10.1],
		];
		const steps: {
			stages: StageProgress[];
			rows: ExpectedRow[];
			stopping?: boolean;
		}[] = [
			{
				stages: pressed,
				rows: [
					["0 to do", 0],
					["0 to do", 0],
					["0 done", null],
					["0 to do", 0],
					["0 to do", 0],
					["0 to do", 0],
				],
			},
			{
				stages: poll,
				rows: [
					["12 of 12 to do", 100],
					["0 to do", 0],
					["0 done", null],
					["0 to do", 0],
					["0 to do", 0],
					["0 to do", 0],
				],
			},
			{
				stages: firstWave,
				rows: [
					["4 of 12 to do", 33.3],
					["20 of 30 to do", 66.7],
					["10 done", null],
					["10 of 10 to do", 33.3],
					["0 to do", 0],
					["0 to do", 0],
				],
			},
			{
				stages: backlog,
				rows: [
					["0 of 12 to do", 0],
					["29 of 69 to do", 42.0],
					["40 done", null],
					["20 of 40 to do", 29.0],
					["5 of 15 to do", 7.2],
					["4 of 5 to do", 5.8],
				],
			},
			{
				stages: drained,
				rows: [
					["0 of 12 to do", 0],
					["0 of 69 to do", 0],
					["69 done", null],
					["8 of 69 to do", 11.6],
					["4 of 22 to do · 3 failed", 5.8],
					["0 of 5 to do", 0],
				],
			},
			{ stages: regrowth, rows: regrowthRows },
			{
				stages: regrowth.map((stage) => ({ ...stage, total_is_final: true })),
				stopping: true,
				rows: [
					["12 done", 0],
					["69 done", 0],
					["69 done", null],
					["61 done", 0],
					["15 done · 3 failed", 0],
					["5 done", 0],
				],
			},
		];
		const assertRows = (stages: StageProgress[], expected: ExpectedRow[]) => {
			expect(screen.getAllByRole("meter")).toHaveLength(5);
			expect(document.querySelectorAll(".stage-row")).toHaveLength(6);
			stages.forEach((stage, index) => {
				const row = stageRow(stage.stage);
				const [count, percent] = expected[index];
				expect(row.querySelector(".stage-count")?.textContent).toBe(count);
				const meter = within(row).queryByRole("meter");
				if (percent === null) {
					expect(meter).toBeNull();
					expect(row.children[2]).toHaveClass("stage-bar-slot");
				} else {
					expect(meter).not.toBeNull();
					expect(meter).toHaveAttribute("aria-valuetext", count);
					expect(Number(meterPercent(meter as HTMLElement).toFixed(1))).toBe(
						percent,
					);
				}
			});
		};
		const { rerender, unmount } = renderExpanded(
			<RunSurface view={viewWithStages(pressed)} />,
		);
		for (const step of steps) {
			const view = viewWithStages(step.stages);
			rerender(
				<RunSurface
					view={
						step.stopping
							? { ...view, run_state: { Stopping: { in_flight: 1 } } }
							: view
					}
				/>,
			);
			assertRows(step.stages, step.rows);
			if (step.stopping) {
				const statuses = [
					"Done",
					"Done",
					"In progress",
					"In progress",
					"In progress",
					"In progress",
				];
				step.stages.forEach((stage, index) => {
					expect(
						stageRow(stage.stage).querySelector(".stage-status")?.textContent,
					).toBe(statuses[index]);
				});
				for (const meter of screen.getAllByRole("meter"))
					expect(meter).toHaveAttribute("aria-valuenow", "0");
			}
		}
		unmount();
		renderExpanded(<RunSurface view={viewWithStages(regrowth)} />);
		assertRows(regrowth, regrowthRows);
	});

	it("marks a run that ended on its AI budget as stopped early", () => {
		render(<RunSurface view={budgetStopped.view} />);

		const notice = screen
			.getByText("Run stopped early - 0 articles scored")
			.closest(".run-notice");
		expect(notice).toHaveClass("run-notice--warning");
		expect(notice).toHaveTextContent(
			"AI budget for this run used up (too many LLM input tokens this run). Start another run to process the rest.",
		);
		expect(screen.queryByText(/^Run finished/)).not.toBeInTheDocument();
	});

	it("lists failed sources on the finished run notice as a warning", () => {
		render(<RunSurface view={sourceFailures.view} />);

		const notice = screen
			.getByText("Run finished - 1 article scored")
			.closest(".run-notice");
		expect(notice).toHaveClass("run-notice--warning");
		expect(notice).toHaveTextContent(
			"1 of 2 sources failed. fixture source failure: fixture-failed-source.",
		);
	});

	it("reports URLs held for the next Full run in the finished notice", () => {
		const held = runFinishedWithDownloadDeferral as unknown as SnapshotEnvelope;
		render(<RunSurface view={held.view} />);

		const notice = screen
			.getByText("Run finished - 0 articles scored")
			.closest(".run-notice");
		expect(notice).toHaveTextContent(
			"1 URL held for the next Full run because the download limit was reached.",
		);
		expect(notice).not.toHaveClass("run-notice--warning");
	});

	it("keeps an ordinary finished run notice free of warnings", () => {
		render(<RunSurface view={finished.view} />);

		const notice = screen
			.getByText("Run finished - 1 article scored")
			.closest(".run-notice");
		expect(notice).not.toHaveClass("run-notice--warning");
		expect(document.querySelector(".run-notice-detail")).toBeNull();
	});

	it("collapses to the projected idle summary when no run is active", () => {
		const view = {
			...finished.view,
			job_count: 20_000,
			downloaded_article_count: 19_935,
			archive_meter: {
				...finished.view.archive_meter,
				selected_count: 47,
				status: "Scored" as const,
			},
			run_completion_notice: null,
			run_progress: { stages: [], run_active: false, activity: [] },
		};
		render(<RunSurface view={view} />);

		expect(
			screen.getByText(
				"Idle · 19,935 downloaded articles · 47 picked for the next brief",
			),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Show run details" }),
		).not.toBeInTheDocument();
	});

	it.each(["Loading", "Unavailable"] as const)(
		"shows only the downloaded count while saved results are %s",
		(status) => {
			render(
				<RunSurface
					view={{
						...finished.view,
						downloaded_article_count: 1,
						archive_meter: { ...finished.view.archive_meter, status },
					}}
				/>,
			);
			expect(screen.getByText("Idle · 1 downloaded article")).toBeVisible();
			expect(screen.queryByText(/picked for the next brief/)).toBeNull();
		},
	);

	it("replaces the activity feed on successive snapshots without accumulating history", () => {
		const firstActivity = [1, 2].map((seq) => ({
			seq,
			url: `https://fixture.invalid/activity/${seq}`,
			title: null,
			stage: "Triaging" as const,
			outcome: "Succeeded" as const,
		}));
		const firstView = {
			...inProgress.view,
			run_progress: {
				...inProgress.view.run_progress,
				activity: firstActivity,
			},
		};
		const { rerender } = renderExpanded(<RunSurface view={firstView} />);
		expect(
			Array.from(
				document.querySelectorAll(".activity-url"),
				(entry) => entry.textContent,
			),
		).toEqual(firstActivity.map(({ url }) => url));

		const secondActivity = [
			{
				seq: 3,
				url: "https://fixture.invalid/activity/3",
				title: null,
				stage: "Triaging" as const,
				outcome: "Succeeded" as const,
			},
		];
		rerender(
			<RunSurface
				view={{
					...firstView,
					run_progress: {
						...firstView.run_progress,
						activity: secondActivity,
					},
				}}
			/>,
		);

		expect(document.querySelectorAll(".activity-entry")).toHaveLength(1);
		expect(
			screen.getByText("https://fixture.invalid/activity/3"),
		).toBeInTheDocument();
		expect(
			screen.queryByText("https://fixture.invalid/activity/2"),
		).not.toBeInTheDocument();
	});

	it("renders the persistent completion notice from the finished fixture", () => {
		render(<RunSurface view={finished.view} />);

		expect(
			screen.getByText("Run finished - 1 article scored"),
		).toBeInTheDocument();
		expect(screen.getByRole("button", { name: "Run" })).not.toBeDisabled();
		fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "DismissRunFinishedNotice",
		});
	});

	const noSaveReason = "Restart the Harvester to load saved history.";
	const noSaveNotice = `.harvester_state.ron could not be read. ${noSaveReason}`;
	const noSaveView = {
		...unfinished.view,
		run_enabled: false,
		run_disabled_reason: noSaveReason,
		resume_enabled: false,
		resume_disabled_reason: noSaveReason,
		runtime_state_unavailable_message: noSaveNotice,
	};

	it.each(["Run", /^Process unfinished/])(
		"disables %s and shows the no-save reason",
		(name) => {
			render(<RunSurface view={noSaveView} />);
			const button = screen.getByRole("button", { name });
			expect(button).toBeDisabled();
			expect(button).toHaveAttribute("title", noSaveReason);
		},
	);

	it("renders the no-save warning below the run controls", () => {
		render(<RunSurface view={noSaveView} />);
		const warning = screen.getByText(noSaveNotice);
		expect(warning).toHaveAttribute("role", "status");
		expect(warning).toHaveClass("run-reprocess-notice--warning");
		const region = screen.getByRole("region", { name: "Run details" });
		expect(region).toContainElement(warning);
		expect(region.previousElementSibling).toHaveClass("run-surface-header");
	});

	it("renders a single primary Run and sends a Full run intent", () => {
		render(<RunSurface view={finished.view} />);
		const run = screen.getByRole("button", { name: "Run" });
		expect(run).toHaveClass("run-primary");
		expect(run).toBeEnabled();
		expect(screen.queryByRole("button", { name: "Poll Sources" })).toBeNull();
		fireEvent.click(run);
		expect(dispatchIntent).toHaveBeenCalledWith({ type: "RunPipeline" });
	});

	it("renders the core unfinished count and sends a payload-free Resume intent", () => {
		render(<RunSurface view={unfinished.view} />);
		const summary = (
			unfinished.view.unfinished_work as {
				Known: { articles_with_work: number };
			}
		).Known;
		const resume = screen.getByRole("button", {
			name: `Process unfinished (${summary.articles_with_work})`,
		});
		expect(resume).toBeEnabled();
		fireEvent.click(resume);
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "ResumeUnfinishedWork",
		});
	});

	it("disables both run requests while active and reports Stopping… during a drain", () => {
		render(<RunSurface view={exportBusy.view} />);
		expect(screen.getByRole("button", { name: "Run" })).toBeDisabled();
		const stop = screen.getByRole("button", { name: "Stop" });
		expect(stop).toBeEnabled();
		fireEvent.click(stop);
		expect(dispatchIntent).toHaveBeenCalledWith({ type: "StopOrFinish" });
		expect(
			screen.getByRole("button", { name: /Process unfinished/ }),
		).toBeDisabled();
		cleanup();

		render(<RunSurface view={stopping.view} />);
		expect(screen.getByRole("button", { name: "Run" })).toBeDisabled();
		expect(screen.getByRole("button", { name: "Stopping…" })).toBeDisabled();
	});

	it("renders concurrent active rows and withholds ETAs while totals are open", () => {
		renderExpanded(<RunSurface view={overlapping.view} />);
		const openTotalRows = overlapping.view.run_progress.stages.filter(
			(stage) => stage.status === "Active" && !stage.total_is_final,
		);
		expect(openTotalRows.length).toBeGreaterThan(0);
		expect(
			document.querySelectorAll('.stage-row[data-status="Active"]').length,
		).toBeGreaterThanOrEqual(2);
		for (const stage of openTotalRows) {
			expect(
				document.querySelector(`[data-stage="${stage.stage}"] .stage-status`),
			).not.toHaveTextContent(/about .* left/);
		}
		expect(screen.getAllByText("Waiting for articles").length).toBeGreaterThan(
			0,
		);
	});

	it("keeps Run available after Stop when unfinished work remains", () => {
		render(<RunSurface view={stoppedUnfinished.view} />);
		expect(screen.getByRole("button", { name: "Run" })).toBeEnabled();
		expect(
			screen.getByRole("button", { name: /Process unfinished \(/ }),
		).toBeEnabled();
	});

	it("renders the reducer reprocess notice as a muted status", () => {
		renderExpanded(<RunSurface view={reprocess.view} />);
		expect(
			document.querySelector('.stage-row[data-stage="ScanningSources"]'),
		).toHaveClass("stage-row--muted");
		expect(screen.getByRole("status")).toHaveTextContent(
			/This run is reprocessing 151 unfinished articles/,
		);
		expect(document.querySelector(".run-reprocess-notice")).not.toHaveClass(
			"run-notice",
		);
	});

	it("computes ETA only from each active stage's own rate", () => {
		const stages: StageProgress[] = [
			{
				stage: "ScanningSources",
				status: "Done",
				completed: 100,
				reused: 0,
				failed: 0,
				deferred: 0,
				total: 100,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:10:00Z",
				ended_at_utc: "2023-11-14T22:12:00Z",
			},
			{
				stage: "Triaging",
				status: "Active",
				completed: 2,
				reused: 0,
				failed: 0,
				deferred: 0,
				total: 4,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:13:20Z",
				ended_at_utc: null,
			},
		];

		expect(estimateActiveStageEtas(stages, "2023-11-14T22:13:50Z")).toEqual([
			{ stage: "Triaging", seconds: 30 },
		]);
	});

	it("updates a stalled active-stage estimate without a new snapshot", () => {
		vi.useFakeTimers();
		vi.setSystemTime(new Date("2023-11-14T22:13:30Z"));
		const stages: StageProgress[] = [
			{
				stage: "Triaging",
				status: "Active",
				completed: 2,
				reused: 0,
				failed: 0,
				deferred: 0,
				total: 4,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:13:20Z",
				ended_at_utc: null,
			},
		];
		const view = {
			...inProgress.view,
			run_progress: { ...inProgress.view.run_progress, stages },
		};
		renderExpanded(<RunSurface view={view} />);
		expect(
			document.querySelector('[data-stage="Triaging"] .stage-status'),
		).toHaveTextContent("about 10 sec left");

		act(() => vi.advanceTimersByTime(5_000));

		expect(
			document.querySelector('[data-stage="Triaging"] .stage-status'),
		).toHaveTextContent("about 15 sec left");
	});

	it("reports an open zero-total stage as waiting for articles", () => {
		const stages = inProgress.view.run_progress.stages.map((stage) => ({
			...stage,
			status:
				stage.stage === "Triaging" ? ("Active" as const) : ("Done" as const),
			completed: stage.stage === "Triaging" ? 0 : stage.total,
			failed: 0,
			deferred: 0,
			total: stage.stage === "Triaging" ? 0 : stage.total,
			total_is_final: stage.stage === "Triaging" ? false : stage.total_is_final,
		}));
		const view = {
			...inProgress.view,
			run_progress: { ...inProgress.view.run_progress, stages },
		};

		renderExpanded(<RunSurface view={view} />);

		expect(
			document.querySelector('[data-stage="Triaging"] .stage-status'),
		).toHaveTextContent("Waiting for articles");
	});

	it("keeps the finishing fallback on an active stage with no remaining work", () => {
		const stages = inProgress.view.run_progress.stages.map((stage) => ({
			...stage,
			status:
				stage.stage === "Triaging" ? ("Active" as const) : ("Done" as const),
			completed: stage.total,
			total_is_final: true,
		}));
		const view = {
			...inProgress.view,
			run_progress: { ...inProgress.view.run_progress, stages },
		};

		renderExpanded(<RunSurface view={view} />);

		expect(screen.getByText("Finishing…")).toBeInTheDocument();
	});
	it("starts compact by default during a run with six decorative bars", () => {
		render(<RunSurface view={inProgress.view} />);
		const toggle = screen.getByRole("button", { name: "Show run details" });
		expect(toggle).toHaveAttribute("aria-expanded", "false");
		expect(toggle.textContent).toBe("");
		expect(toggle).not.toHaveAttribute("title");
		for (const text of ["Scanning sources", "Done", "Estimating…", "Running"])
			expect(screen.queryByText(text)).not.toBeInTheDocument();
		expect(
			document.querySelectorAll(".stage-count, .stage-status"),
		).toHaveLength(0);
		expect(screen.queryAllByRole("meter")).toHaveLength(0);
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
		expect(document.querySelector(".activity-feed")).toBeNull();
		const glance = toggle.querySelector(".run-glance");
		expect(glance).toHaveAttribute("aria-hidden", "true");
		const bars = Array.from(toggle.querySelectorAll("span.run-glance-bar"));
		expect(bars.map((bar) => bar.getAttribute("data-glance-stage"))).toEqual([
			"ScanningSources",
			"DownloadingArticles",
			"LoadingArticles",
			"Triaging",
			"Summarizing",
			"ScoringSignals",
		]);
		for (const bar of bars) {
			expect(bar.parentElement).toBe(glance);
			expect(bar.textContent).toBe("");
			expect(bar).not.toHaveAttribute("role");
			expect(bar).not.toHaveAttribute("title");
			expect(bar).not.toHaveAttribute("data-stage");
			expect(bar).not.toHaveClass("stage-row");
			expect(bar).not.toHaveClass("stage-bar");
			expect(bar).not.toHaveClass("stage-bar-slot");
		}
		expect(toggle.querySelector(".run-glance-chevron")).toHaveAttribute(
			"aria-hidden",
			"true",
		);
		const details = document.getElementById(
			toggle.getAttribute("aria-controls") as string,
		);
		expect(details).toHaveClass("run-details");
		expect(details).toHaveAttribute("hidden");
		expect(details).toBeEmptyDOMElement();
	});

	it("expands and collapses the stage table and activity feed with one disclosure", () => {
		render(<RunSurface view={inProgress.view} />);
		const toggle = screen.getByRole("button", { name: "Show run details" });
		expect(toggle.tagName).toBe("BUTTON");
		expect(toggle).toHaveAttribute("type", "button");
		toggle.focus();
		expect(toggle).toHaveFocus();
		const details = document.getElementById(
			toggle.getAttribute("aria-controls") as string,
		);
		expandDetails();
		expect(toggle).toHaveAccessibleName("Hide run details");
		expect(toggle.textContent).toBe("");
		expect(screen.queryByText("Running")).not.toBeInTheDocument();
		expect(details).not.toHaveAttribute("hidden");
		expect(document.querySelectorAll(".stage-row")).toHaveLength(6);
		expect(screen.getAllByRole("meter")).toHaveLength(5);
		expect(document.querySelectorAll(".activity-entry")).toHaveLength(
			inProgress.view.run_progress.activity.length,
		);
		expect(document.querySelector(".activity-feed")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Hide run details" }));
		expect(toggle).toHaveAccessibleName("Show run details");
		expect(toggle).toHaveAttribute("aria-expanded", "false");
		expect(
			document.getElementById(toggle.getAttribute("aria-controls") as string),
		).toBe(details);
		expect(details).toHaveAttribute("hidden");
		expect(details).toBeEmptyDOMElement();
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
		expect(screen.queryAllByRole("meter")).toHaveLength(0);
		expect(
			document.querySelectorAll(".stage-row, .activity-feed"),
		).toHaveLength(0);
	});

	it("expanded details share one labelled scroll region", () => {
		renderExpanded(<RunSurface view={inProgress.view} />);
		const region = screen.getByRole("region", { name: "Run details" });
		expect(region).toHaveAttribute("tabindex", "0");
		expect(
			within(region).getByRole("list", { name: "Pipeline stages" }),
		).toBeVisible();
		expect(
			within(region).getByRole("region", { name: "Activity" }),
		).toBeVisible();
		for (const name of ["Run", "Stop", "Hide run details"]) {
			expect(region).not.toContainElement(screen.getByRole("button", { name }));
		}

		region.focus();
		fireEvent.click(screen.getByRole("button", { name: "Hide run details" }));
		expect(region).not.toBeVisible();
		expect(region).not.toHaveAttribute("tabindex");
		expectSafeRunFocus();
	});

	it("focuses the Run heading when a run ends with the region focused", () => {
		const idle = betweenRuns as unknown as SnapshotEnvelope;
		const { rerender } = renderExpanded(<RunSurface view={inProgress.view} />);
		const region = screen.getByRole("region", { name: "Run details" });
		region.focus();
		rerender(<RunSurface view={idle.view} />);
		expect(region).not.toBeVisible();
		expect(region).not.toHaveAttribute("tabindex");
		expectSafeRunFocus();
	});

	it("focuses the Run heading when a run ends with the disclosure focused", () => {
		const { rerender } = renderExpanded(<RunSurface view={inProgress.view} />);
		screen.getByRole("button", { name: "Hide run details" }).focus();
		rerender(<RunSurface view={finished.view} />);
		expectSafeRunFocus();
	});

	it("notices scroll with the details and dismissal keeps focus in the Run header", () => {
		const { rerender } = renderExpanded(
			<RunSurface
				view={{
					...reprocess.view,
					run_completion_notice: finished.view.run_completion_notice,
					runtime_state_unavailable_message: "Runtime history unavailable",
					ai_unavailable_message: "AI unavailable",
				}}
			/>,
		);
		const region = screen.getByRole("region", { name: "Run details" });
		expect(
			within(region).getByRole("list", { name: "Pipeline stages" }),
		).toBeVisible();
		expect(within(region).getAllByRole("status")).toHaveLength(4);
		const dismiss = within(region).getByRole("button", { name: "Dismiss" });
		dismiss.focus();
		fireEvent.click(dismiss);
		expect(dispatchIntent).toHaveBeenLastCalledWith({
			type: "DismissRunFinishedNotice",
		});
		expect(dismiss).toHaveFocus();
		rerender(<RunSurface view={reprocess.view} />);
		expect(dismiss).not.toBeInTheDocument();
		expectSafeRunFocus();

		rerender(<RunSurface view={finished.view} />);
		const idleDismiss = screen.getByRole("button", { name: "Dismiss" });
		idleDismiss.focus();
		fireEvent.click(idleDismiss);
		const idle = betweenRuns as unknown as SnapshotEnvelope;
		rerender(<RunSurface view={idle.view} />);
		expectSafeRunFocus();
	});

	it.each([
		"runtime_state_unavailable_message",
		"ai_unavailable_message",
	] as const)(
		"scrolls to a new %s and preserves focus and subsequent scroll position",
		(warningField) => {
			const view = {
				...inProgress.view,
				runtime_state_unavailable_message: null,
				ai_unavailable_message: null,
			};
			const { rerender } = renderExpanded(<RunSurface view={view} />);
			const region = screen.getByRole("region", { name: "Run details" });
			region.focus();
			region.scrollTop = 90;
			rerender(<RunSurface view={{ ...view }} />);
			expect(region.scrollTop).toBe(90);

			const warned = { ...view, [warningField]: "Saved state unavailable" };
			rerender(<RunSurface view={warned} />);
			expect(region.scrollTop).toBe(0);
			expect(region).toHaveFocus();
			expect(within(region).getByText("Saved state unavailable")).toBeVisible();

			region.scrollTop = 60;
			rerender(<RunSurface view={{ ...warned }} />);
			expect(region.scrollTop).toBe(60);
			expect(region).toHaveFocus();
		},
	);

	it("uses the shared remaining-work percentages for compact fills and leaves Loading empty", () => {
		const stages = ownerRunEndStages();
		render(<RunSurface view={viewWithStages(stages)} />);
		const bars = Array.from(
			document.querySelectorAll<HTMLElement>(".run-glance-bar"),
		);
		const expected = [0, 0, null, 19.4, 16.1, 0];
		const rows = presentStageRows(stages, false);
		bars.forEach((bar, index) => {
			const percent = expected[index];
			if (percent === null) {
				expect(bar.style.getPropertyValue("--stage-progress")).toBe("");
			} else {
				expect(meterPercent(bar)).toBeCloseTo(percent, 1);
				expect(meterPercent(bar)).toBe(rows[index].bar?.percent);
			}
		});
	});

	it("keeps the compact disclosure while Stopping with every fill empty", () => {
		render(<RunSurface view={stopping.view} />);
		expect(
			screen.getByRole("button", { name: "Show run details" }),
		).toHaveAttribute("aria-expanded", "false");
		expect(screen.getByRole("button", { name: "Stopping…" })).toBeDisabled();
		const bars = document.querySelectorAll<HTMLElement>(".run-glance-bar");
		expect(bars).toHaveLength(6);
		for (const bar of bars)
			expect(bar.style.getPropertyValue("--stage-progress")).toBe(
				bar.dataset.glanceStage === "LoadingArticles" ? "" : "0%",
			);
	});

	it("keeps the disclosure choice between runs and resets it on a fresh mount", () => {
		const { rerender, unmount } = renderExpanded(
			<RunSurface view={inProgress.view} />,
		);
		rerender(<RunSurface view={finished.view} />);
		expect(
			screen.queryByRole("button", { name: /run details/ }),
		).not.toBeInTheDocument();
		rerender(<RunSurface view={inProgress.view} />);
		expect(
			screen.getByRole("button", { name: "Hide run details" }),
		).toHaveAttribute("aria-expanded", "true");
		expect(
			screen.getByRole("list", { name: "Pipeline stages" }),
		).toBeInTheDocument();
		unmount();
		render(<RunSurface view={inProgress.view} />);
		expect(
			screen.getByRole("button", { name: "Show run details" }),
		).toHaveAttribute("aria-expanded", "false");
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
	});

	it("starts expanded in probe mode and still allows collapse", () => {
		render(<RunSurface view={inProgress.view} probeMode />);
		const toggle = screen.getByRole("button", { name: "Hide run details" });
		expect(toggle).toHaveAttribute("aria-expanded", "true");
		expect(
			screen.getByRole("list", { name: "Pipeline stages" }),
		).toBeInTheDocument();
		fireEvent.click(toggle);
		expect(toggle).toHaveAccessibleName("Show run details");
		expect(toggle).toHaveAttribute("aria-expanded", "false");
		expect(
			screen.queryByRole("list", { name: "Pipeline stages" }),
		).not.toBeInTheDocument();
	});

	it("keeps reprocess and completion notices visible with compact details", () => {
		const { rerender } = render(<RunSurface view={reprocess.view} />);
		expect(screen.getByRole("status")).toHaveTextContent(
			"This run is reprocessing 151 unfinished articles (up to 453 model calls).",
		);
		expect(
			screen.getByRole("button", { name: "Show run details" }),
		).toHaveAttribute("aria-expanded", "false");
		expect(document.querySelector(".run-details")).toBeEmptyDOMElement();
		rerender(
			<RunSurface
				view={{
					...inProgress.view,
					run_completion_notice: finished.view.run_completion_notice,
				}}
			/>,
		);
		expect(screen.getByRole("status")).toHaveTextContent(
			"Run finished - 1 article scored",
		);
		expect(screen.getByRole("button", { name: "Dismiss" })).toBeVisible();
		expect(
			screen.getByRole("button", { name: "Show run details" }),
		).toHaveAttribute("aria-expanded", "false");
		expect(document.querySelector(".run-details")).toBeEmptyDOMElement();
	});

	it("shows current activity and refreshed ETA after a collapsed stretch", () => {
		vi.useFakeTimers();
		vi.setSystemTime(new Date("2023-11-14T22:13:30Z"));
		const stages = makeStages({
			Triaging: {
				status: "Active",
				total: 4,
				completed: 2,
				total_is_final: true,
				started_at_utc: "2023-11-14T22:13:20Z",
			},
		});
		const view = viewWithStages(stages);
		const firstActivity = [1, 2].map((seq) => ({
			seq,
			url: `https://fixture.invalid/old/${seq}`,
			title: null,
			stage: "Triaging" as const,
			outcome: "Succeeded" as const,
		}));
		const { rerender } = render(
			<RunSurface
				view={{
					...view,
					run_progress: { ...view.run_progress, activity: firstActivity },
				}}
			/>,
		);
		expandDetails();
		expect(
			stageRow("Triaging").querySelector(".stage-status"),
		).toHaveTextContent("about 10 sec left");
		expect(document.querySelectorAll(".activity-entry")).toHaveLength(2);
		fireEvent.click(screen.getByRole("button", { name: "Hide run details" }));
		const nextActivity = [
			{ ...firstActivity[0], seq: 3, url: "https://fixture.invalid/current/3" },
		];
		rerender(
			<RunSurface
				view={{
					...view,
					run_progress: { ...view.run_progress, activity: nextActivity },
				}}
			/>,
		);
		act(() => vi.advanceTimersByTime(5_500));
		expect(document.querySelector(".run-details")).toBeEmptyDOMElement();
		expandDetails();
		expect(
			stageRow("Triaging").querySelector(".stage-status"),
		).toHaveTextContent("about 16 sec left");
		expect(document.querySelectorAll(".activity-entry")).toHaveLength(1);
		expect(screen.getByText(nextActivity[0].url)).toBeVisible();
		for (const entry of firstActivity)
			expect(screen.queryByText(entry.url)).not.toBeInTheDocument();
	});

	it.each([
		["Failed without failures", { status: "Failed", failed: 0 }, "warning"],
		["Active with failures", { status: "Active", failed: 1 }, "warning"],
		["Active with an empty queue", { status: "Active" }, "active"],
		["zero-total Pending", { status: "Pending", total: 0 }, "muted"],
		["Pending with work", { status: "Pending", total: 1 }, "neutral"],
		["Done without failures", { status: "Done" }, "neutral"],
	] as const)("assigns the %s track state", (_name, override, expected) => {
		const stage = makeStages({ Triaging: override }).find(
			(candidate) => candidate.stage === "Triaging",
		);
		expect(stage).toBeDefined();
		expect(stageTrackState(stage as StageProgress)).toBe(expected);
	});

	it("shows warning tracks for failed stages with zero remaining work", () => {
		render(<RunSurface view={viewWithStages(ownerRunEndStages())} />);

		for (const name of ["ScanningSources", "DownloadingArticles"] as const) {
			expect(glanceBar(name)).toHaveAttribute("data-track", "warning");
			expect(meterPercent(glanceBar(name))).toBe(0);
		}
		for (const name of ["Triaging", "Summarizing", "ScoringSignals"] as const)
			expect(glanceBar(name)).toHaveAttribute("data-track", "neutral");
	});

	it("shows an active track for an all-reused model stage with zero fill", () => {
		const stages = makeStages({
			Summarizing: {
				status: "Active",
				total: 118,
				reused: 118,
				completed: 118,
			},
		});
		render(<RunSurface view={viewWithStages(stages)} />);

		const bar = glanceBar("Summarizing");
		expect(bar).toHaveAttribute("data-track", "active");
		expect(meterPercent(bar)).toBe(0);
	});

	it.each([
		["Active", { status: "Active" }, "active"],
		["Failed", { status: "Failed", failed: 1 }, "warning"],
		["Pending", { status: "Pending", total: 0 }, "muted"],
	] as const)(
		"uses a %s track for the track-only Loading bar",
		(_name, override, expected) => {
			const stages = makeStages({ LoadingArticles: override });
			render(<RunSurface view={viewWithStages(stages)} />);

			const bar = glanceBar("LoadingArticles");
			expect(bar).toHaveAttribute("data-track", expected);
			expect(bar).toHaveClass(`run-glance-bar--${expected}`);
			expect(bar.style.getPropertyValue("--stage-progress")).toBe("");
		},
	);

	it("keeps compact track states while Stopping empties every fill", () => {
		const stages = stopping.view.run_progress.stages.map((stage) =>
			stage.stage === "ScoringSignals"
				? { ...stage, status: "Failed" as const, failed: 1 }
				: stage,
		);
		const view = {
			...stopping.view,
			run_progress: { ...stopping.view.run_progress, stages },
		};
		render(<RunSurface view={view} />);

		expect(glanceBar("Triaging")).toHaveAttribute("data-track", "active");
		expect(glanceBar("ScoringSignals")).toHaveAttribute(
			"data-track",
			"warning",
		);
		const bars = document.querySelectorAll<HTMLElement>(".run-glance-bar");
		expect(bars).toHaveLength(6);
		for (const bar of bars)
			expect(bar.style.getPropertyValue("--stage-progress")).toBe(
				bar.dataset.glanceStage === "LoadingArticles" ? "" : "0%",
			);
	});
});
