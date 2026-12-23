import allFailed from "@fixtures/snapshots/archive_every_score_failed.json";
import excludedPair from "@fixtures/snapshots/archive_one_of_two_candidates_excluded.json";
import excludedOnly from "@fixtures/snapshots/archive_only_candidate_excluded.json";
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
const combinedRun = combined as unknown as SnapshotEnvelope;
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
	"long-article": { steps: [reader] },
	"excluded-article": {
		steps: [
			{
				...step("excluded-article", excludedOnly, {
					selector: "#reading-title",
				}),
				contrast: [".exclusion-toggle--left-out"],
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
				{ selector: ".job-pane > .list-hint", text: "Showing the newest 400" },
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
		steps: [step("idle-scored-undated", scoredCorpus, idle)],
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
