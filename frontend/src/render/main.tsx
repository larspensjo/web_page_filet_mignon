import { createRoot } from "react-dom/client";
import { App } from "../App";
import { checks } from "./checks";
import { installBridge } from "./fakeTauri";
import { RunButtonComparison } from "./RunButtonComparison";
import { chooseScenario, scenarios, verifyStep, waitForDom } from "./scenarios";
import "./run-button-comparison.css";

const params = new URLSearchParams(location.search);
const scenario = chooseScenario(params.get("scenario"));
if (params.get("run-palette") === "b")
	document.documentElement.dataset.runPalette = "b";
// The reducer fixtures use 22:13:20 UTC. Keep elapsed time and ETA repeatable.
Date.now = () => Date.parse("2023-11-14T22:13:25Z");

const bridge = installBridge(scenario.steps[0].snapshot);
let index = 0;
const buttons = () => Array.from(document.querySelectorAll("button"));
const nextFrame = () =>
	new Promise<void>((ready) => requestAnimationFrame(() => ready()));
const opener = () =>
	buttons().find(
		(button) =>
			button.textContent?.trim() ===
			(scenario.dialog === "archive" ? "Archive…" : "Add URLs"),
	);

async function waitForArticle() {
	if (scenario.steps[index].snapshot.view.desktop_job_list.selected_job)
		await waitForDom(
			{ selector: ".markdown-body h2", text: "Key Points" },
			"selected summary",
		);
}

Object.assign(window, {
	__renderIntents: bridge.intents,
	__renderChecks: checks,
	__renderScenario: {
		names: Object.keys(scenarios),
		steps: scenario.steps.map((step) => step.name),
		dialog: scenario.dialog,
		expectedContrastTargets() {
			const step = scenario.steps[index];
			if (scenario.dialog === "archive")
				return [
					{ selector: ".modal-field input" },
					{
						selector: "input[type=checkbox]",
						count:
							(scenario.command?.ShowArchiveDialog.signal_candidate_count ??
								0) > 0
								? 3
								: 2,
					},
					{ selector: ".modal-actions button", text: true },
				];
			if (scenario.dialog === "add-urls")
				return [
					{ selector: "textarea" },
					{ selector: ".modal-actions button", text: true },
				];
			return [
				...(step.contrast ?? []).map((selector) => ({ selector, text: true })),
				...(step.staticContrast ?? []).map((selector) => ({
					selector,
					staticText: true,
				})),
				...(step.snapshot.view.desktop_job_list.selected_job?.links.length
					? [{ selector: ".markdown-link", text: true }]
					: []),
				...(scenario === scenarios["long-article"]
					? [".unavailable-link", ".unavailable-image"].map((selector) => ({
							selector,
							staticText: true,
						}))
					: []),
				...(scenario === scenarios["full-activity"]
					? ["name", "status", "count"].map((part) => ({
							selector: `.stage-row--muted .stage-${part}`,
							staticText: true,
						}))
					: []),
				...(step.snapshot.view.desktop_job_list.mode === "Results"
					? []
					: [{ selector: ".search-control input" }]),
			];
		},
		async ready() {
			if (params.has("compare-run")) {
				await waitForDom(
					{ selector: ".run-comparison .run-primary" },
					"Run comparison",
				);
				await document.fonts.ready;
				await nextFrame();
				return;
			}
			await verifyStep(scenario.steps[index], false);
			await waitForArticle();
			if (scenario.steps[index].expanded) {
				const disclosure =
					document.querySelector<HTMLButtonElement>(".run-glance-toggle");
				if (!disclosure) throw new Error("Missing run details control");
				disclosure.click();
				await verifyStep(scenario.steps[index], true);
			}
			if (scenario.steps[index].openArchive) {
				const button = document.querySelector<HTMLButtonElement>(
					".archive-action:enabled",
				);
				if (!button) throw new Error("Archive opener is unavailable");
				button.click();
				await waitForDom(
					{
						selector: ".archive-action:disabled[data-pending]",
						text: "Opening…",
					},
					"pending Archive opener",
				);
			}
			if (scenario.dialog) {
				const button = opener();
				if (!button || button.disabled)
					throw new Error("Dialog opener is unavailable");
				// Exercise Escape with a populated search box and let App handle the input.
				const search = document.querySelector<HTMLInputElement>(
					".search-control input",
				);
				if (search) {
					const setValue = Object.getOwnPropertyDescriptor(
						HTMLInputElement.prototype,
						"value",
					)?.set;
					setValue?.call(search, "regional");
					search.dispatchEvent(new Event("input", { bubbles: true }));
				}
				button.focus();
				button.click();
				if (scenario.command) {
					await waitForDom(
						{ selector: ".header-actions button:disabled", text: "Opening…" },
						"archive request",
					);
					// Let Edge process the disabled opener before the channel-2 reply.
					await nextFrame();
					await nextFrame();
					bridge.emitCommand(scenario.command);
				}
				await waitForDom({ selector: "[role=dialog], dialog[open]" }, "dialog");
			}
			await document.fonts.ready;
			await nextFrame();
		},
		async advance() {
			await verifyStep(scenario.steps[index], true);
			const next = scenario.steps[index + 1];
			if (!next) throw new Error("No next render step");
			bridge.emitSnapshot(next.snapshot);
			index++;
			await verifyStep(next, true);
			await waitForArticle();
		},
	},
});

const root = document.getElementById("root");
if (!root) throw new Error("Missing render root");
createRoot(root).render(
	params.has("compare-run") ? <RunButtonComparison /> : <App />,
);
