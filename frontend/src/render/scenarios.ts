import aiUnavailable from "@fixtures/snapshots/ai_unavailable.json";
import allFailed from "@fixtures/snapshots/archive_every_score_failed.json";
import archiveDone from "@fixtures/snapshots/archive_export_done.json";
import archiveFailed from "@fixtures/snapshots/archive_export_failed.json";
import archiveWorking from "@fixtures/snapshots/archive_export_working.json";
import excludedPair from "@fixtures/snapshots/archive_one_of_two_candidates_excluded.json";
import excludedOnly from "@fixtures/snapshots/archive_only_candidate_excluded.json";
import reprocessNotice from "@fixtures/snapshots/reprocess_notice.json";
import pendingStages from "@fixtures/snapshots/review_active_run_pending_stages.json";
import betweenRuns from "@fixtures/snapshots/review_between_runs_idle.json";
import combined from "@fixtures/snapshots/review_combined_workspace.json";
import failedReader from "@fixtures/snapshots/review_failed_reader.json";
import scoredCorpus from "@fixtures/snapshots/review_idle_scored_undated_corpus.json";
import longArticle from "@fixtures/snapshots/review_long_article.json";
import results from "@fixtures/snapshots/review_results_score_states.json";
import runOne from "@fixtures/snapshots/review_run_one_full_activity.json";
import shortFeed from "@fixtures/snapshots/review_run_two_activity_entries.json";
import runTwo from "@fixtures/snapshots/review_run_two_full_activity.json";
import waitingReader from "@fixtures/snapshots/review_waiting_reader.json";
import notice from "@fixtures/snapshots/run_finished_with_notice.json";
import sourceFailures from "@fixtures/snapshots/run_finished_with_source_failures.json";
import stoppedEarly from "@fixtures/snapshots/run_stopped_by_ai_budget.json";
import stopping from "@fixtures/snapshots/stopping_with_in_flight_work.json";
import allFailedCommand from "@fixtures/ui_commands/archive_every_score_failed.json";
import excludedPairCommand from "@fixtures/ui_commands/archive_one_of_two_candidates_excluded.json";
import excludedOnlyCommand from "@fixtures/ui_commands/archive_only_candidate_excluded.json";
import type { SnapshotEnvelope, UiCommand } from "../ipc/types";

type Expectation = { selector: string; text?: string };
export type Step = {
	name: string;
	snapshot: SnapshotEnvelope;
	expected: Expectation;
	expanded?: Expectation;
	contrast?: readonly string[];
	staticContrast?: readonly string[];
	openArchive?: boolean;
};
export type Scenario = {
	steps: readonly Step[];
	dialog?: "archive" | "add-urls";
	command?: UiCommand;
};

export const reviewSnapshots = [
	["review results score states", results],
	["review waiting reader", waitingReader],
	["review failed reader", failedReader],
	["review long article", longArticle],
	["review idle scored undated corpus", scoredCorpus],
	["review active run with pending stages", pendingStages],
	["review run one full activity", runOne],
	["review between runs idle", betweenRuns],
	["review run two full activity", runTwo],
	["review run with two activity entries", shortFeed],
	["review combined workspace", combined],
	["archive only candidate excluded", excludedOnly],
	["archive one of two candidates excluded", excludedPair],
	["archive every score failed", allFailed],
] as const;

function step(
	name: string,
	fixture:
		| (typeof reviewSnapshots)[number][1]
		| typeof notice
		| SnapshotEnvelope,
	expected: Expectation,
	expanded?: Expectation,
): Step {
	return {
		name,
		snapshot: fixture as unknown as SnapshotEnvelope,
		expected,
		expanded,
	};
}

const idle = { selector: ".run-state", text: "Idle" };
const active = { selector: ".run-glance-toggle" };
const firstRun = step("run-one", runOne, active, {
	selector: ".activity-url",
	text: "run-one-activity-",
});
const reader = step("long-article", longArticle, {
	selector: "#reading-title",
});
const readerView = reader.snapshot.view;
const readerArticle = readerView.desktop_job_list.selected_job;
const longWord = "regionalpowerreserve".repeat(12);
const unbrokenReader: SnapshotEnvelope = {
	...reader.snapshot,
	view: {
		...readerView,
		desktop_job_list: {
			...readerView.desktop_job_list,
			selected_job: readerArticle && {
				...readerArticle,
				url: `https://${"regionalpowerreserve.".repeat(7)}invalid/${longWord}`,
				summary_title: null,
				triage_annotation: {
					priority: 4,
					category: longWord,
					tags: [`tag-${longWord}`],
				},
			},
		},
	},
};
const combinedRun = combined as unknown as SnapshotEnvelope;
const scoredView = scoredCorpus.view as unknown as SnapshotEnvelope["view"];
const priorities: SnapshotEnvelope = {
	...scoredCorpus,
	view: {
		...scoredView,
		desktop_job_list: {
			...scoredView.desktop_job_list,
			rows: scoredView.desktop_job_list.rows.map((row, index, rows) =>
				(index === 1 || index === 2) && rows[0].triage_annotation
					? {
							...row,
							triage_annotation: {
								...rows[0].triage_annotation,
								priority: 5 - index,
							},
						}
					: row,
			),
		},
	},
};

const budgetView = stoppedEarly.view as unknown as SnapshotEnvelope["view"];
const failedSourcesView =
	sourceFailures.view as unknown as SnapshotEnvelope["view"];
const reprocessView =
	reprocessNotice.view as unknown as SnapshotEnvelope["view"];
const noticeLine = ".run-notice-detail--warning";
const quotaLabel = (tone: string) =>
	`[data-meter="llm-quota"].meter--${tone} .meter-label`;

const runAndStatus: Scenario = {
	steps: [
		{
			...step(
				"stopped-early",
				{
					...stoppedEarly,
					view: {
						...budgetView,
						checkpoint_status_message: "Saving checkpoint…",
						desktop_job_list: {
							...budgetView.desktop_job_list,
							query: "fixture",
						},
						llm_quota: {
							label: "LLM calls 80 / 100",
							severity: "Warning",
							percent: 80,
							limit: 100,
							used: 80,
						},
					},
				},
				{ selector: noticeLine, text: "AI budget for this run used up" },
			),
			openArchive: true,
			contrast: [".search-control .ghost-button"],
			staticContrast: [
				noticeLine,
				".checkpoint-status",
				quotaLabel("attention"),
				".archive-action:disabled[data-pending]",
			],
		},
		{
			...step(
				"source-failures",
				{
					...sourceFailures,
					view: {
						...failedSourcesView,
						ai_unavailable_message: aiUnavailable.view.ai_unavailable_message,
						llm_quota: {
							label: "LLM calls 95 / 100",
							severity: "Danger",
							percent: 95,
							limit: 100,
							used: 95,
						},
					},
				},
				{ selector: noticeLine, text: "1 of 2 sources failed" },
			),
			staticContrast: [
				noticeLine,
				quotaLabel("warning"),
				".run-reprocess-notice:not(.run-reprocess-notice--warning)",
			],
		},
		{
			...step("stopping", stopping as unknown as SnapshotEnvelope, {
				selector: ".run-stop:disabled[data-pending]",
				text: "Stopping…",
			}),
			staticContrast: [".run-stop:disabled[data-pending]"],
		},
		{
			...step(
				"runtime-and-reprocess",
				{
					...reprocessNotice,
					view: {
						...reprocessView,
						runtime_state_unavailable_message:
							"Saved history could not be opened. Restore it from backup and restart.",
						ai_unavailable_message:
							"AI features unavailable: saved results could not be opened: .summary_cache.ron.",
					},
				},
				{ selector: ".run-reprocess-notice", text: "This run is reprocessing" },
			),
			staticContrast: [
				".run-reprocess-notice--warning:nth-of-type(1)",
				".run-reprocess-notice--warning:nth-of-type(2)",
				".run-reprocess-notice:not(.run-reprocess-notice--warning)",
			],
		},
	],
};
const resultsView = (results as unknown as SnapshotEnvelope).view;
const expandedResults: SnapshotEnvelope = {
	...combinedRun,
	view: {
		...combinedRun.view,
		desktop_job_list: {
			...resultsView.desktop_job_list,
			selected_job: combinedRun.view.desktop_job_list.selected_job,
		},
		signal_candidate_rows: resultsView.signal_candidate_rows.map(
			(candidate, index) =>
				index === 0
					? {
							...candidate,
							themes: Array.from({ length: 6 }, (_, index) =>
								`Theme-${index + 1}-`.padEnd(32, "W"),
							),
						}
					: candidate,
		),
	},
};

export const scenarios: Record<string, Scenario> = {
	"run-and-status": runAndStatus,
	"archive-status": {
		steps: [
			step("working", archiveWorking as unknown as SnapshotEnvelope, {
				selector: ".archive-export-notice--working",
			}),
			step("done", archiveDone as unknown as SnapshotEnvelope, {
				selector: ".archive-export-notice--done",
			}),
			step("failed", archiveFailed as unknown as SnapshotEnvelope, {
				selector: ".archive-export-notice--failed",
			}),
		],
	},
	results: {
		steps: [
			step("results", results, { selector: ".job-row .excluded-marker" }),
			step("waiting-reader", waitingReader, {
				selector: ".reading-pane .selection-visibility",
				text: "Last attempt: Connection lost during scoring",
			}),
			step("failed-reader", failedReader, {
				selector: ".reading-pane .selection-visibility",
				text: "Scoring failed: validation: Scoring response omitted the evidence",
			}),
		],
	},
	"long-article": {
		steps: [
			{
				...reader,
				contrast: [".tag-toggle"],
				staticContrast: [".document-meta time", ".document-meta span"],
			},
		],
	},
	"unbroken-article": {
		steps: [
			step("unbroken-article", unbrokenReader, {
				selector: "#reading-title",
				text: longWord,
			}),
		],
	},
	"excluded-article": {
		steps: [
			{
				...step("excluded-article", excludedOnly, {
					selector: ".document-actions #exclusion-note",
					text: "Lasts until the checkpoint moves",
				}),
				contrast: [".exclusion-toggle--left-out"],
				staticContrast: ["#exclusion-note"],
			},
		],
	},
	"run-notice": {
		steps: [
			{
				...step("run-notice", notice, { selector: ".run-state", text: "Idle" }),
				contrast: [".run-notice button"],
			},
		],
	},
	"two-activity-entries": {
		steps: [
			step("two-activity-entries", shortFeed, active, {
				selector: ".activity-entry:nth-child(2):last-child",
			}),
		],
	},
	"full-activity": {
		steps: [
			step("full-activity", pendingStages, active, {
				selector: ".activity-entry:nth-child(50)",
			}),
		],
	},
	"run-sequence": {
		steps: [
			firstRun,
			step("idle", betweenRuns, idle),
			step("run-two", runTwo, active, {
				selector: ".activity-url",
				text: "run-two-activity-",
			}),
		],
	},
	"combined-workspace": {
		steps: [
			step(
				"combined-workspace",
				combined,
				{
					selector: ".job-list-heading > .list-hint",
					text: "Showing the newest 400",
				},
				{ selector: ".activity-entry:nth-child(50)" },
			),
		],
	},
	"expanded-results": {
		steps: [
			step(
				"expanded-results",
				expandedResults,
				{
					selector: ".job-list-item:first-child .candidate-theme-overflow",
					text: "+3",
				},
				{ selector: ".activity-entry:nth-child(50)" },
			),
		],
	},
	"idle-scored-undated": {
		steps: [
			{
				...step("idle-scored-undated", priorities, idle),
				staticContrast: [
					".job-list-item:nth-child(1) .priority-top",
					".job-list-item:nth-child(2) .priority-high",
					".job-list-item:nth-child(3) .priority-normal",
				],
			},
		],
	},
	"archive-only-excluded": {
		steps: [step("archive-only-excluded", excludedOnly, idle)],
		dialog: "archive",
		command: excludedOnlyCommand as UiCommand,
	},
	"archive-one-of-two-excluded": {
		steps: [step("archive-one-of-two-excluded", excludedPair, idle)],
		dialog: "archive",
		command: excludedPairCommand as UiCommand,
	},
	"archive-all-failed": {
		steps: [step("archive-all-failed", allFailed, idle)],
		dialog: "archive",
		command: allFailedCommand as UiCommand,
	},
	"add-urls": { steps: [reader], dialog: "add-urls" },
};

export function chooseScenario(name: string | null): Scenario {
	const key = name ?? "long-article";
	if (!Object.hasOwn(scenarios, key))
		throw new Error(`Unknown render scenario: ${key}`);
	return scenarios[key];
}

export function waitForDom(expectation: Expectation, description: string) {
	const matches = () =>
		[...document.querySelectorAll(expectation.selector)].some(
			(element) =>
				!element.closest("[hidden]") &&
				(!expectation.text || element.textContent?.includes(expectation.text)),
		);
	return new Promise<void>((resolve, reject) => {
		if (matches()) {
			resolve();
			return;
		}
		const observer = new MutationObserver(() => {
			if (!matches()) return;
			clearTimeout(timeout);
			observer.disconnect();
			resolve();
		});
		const timeout = setTimeout(() => {
			observer.disconnect();
			reject(
				new Error(
					`${description}: expected ${expectation.selector} ${expectation.text ?? ""}`,
				),
			);
		}, 1500);
		observer.observe(document.body, {
			childList: true,
			subtree: true,
			attributes: true,
			characterData: true,
		});
	});
}

export async function verifyStep(current: Step, expanded: boolean) {
	await waitForDom(current.expected, current.name);
	if (expanded && current.expanded)
		await waitForDom(current.expanded, current.name);
}
