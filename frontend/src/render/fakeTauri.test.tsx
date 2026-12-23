import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { App } from "../App";
import { installBridge } from "./fakeTauri";
import { chooseScenario, scenarios, verifyStep } from "./scenarios";

vi.mock("@tauri-apps/api/core", async () => ({
	invoke: (await import("./fakeTauri")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
	listen: (await import("./fakeTauri")).listen,
}));

afterEach(cleanup);

it("fake bridge serves the chosen scenario and records intents", async () => {
	const search = new URLSearchParams("scenario=archive-one-of-two-excluded");
	const scenario = chooseScenario(search.get("scenario"));
	const bridge = installBridge(scenario.steps[0].snapshot);
	render(<App />);
	const archive = await screen.findByRole("button", { name: "Archive…" });
	await verifyStep(scenario.steps[0], false);
	fireEvent.click(archive);
	expect(
		await screen.findByRole("button", { name: "Opening…" }),
	).toBeDisabled();
	if (!scenario.command) throw new Error("Missing archive command fixture");
	const command = scenario.command;
	act(() => bridge.emitCommand(command));
	const dialog = await screen.findByRole("dialog");
	expect(dialog).toHaveTextContent("Use signal-candidate selection");
	expect(
		screen.getByRole("checkbox", { name: "Use signal-candidate selection" }),
	).toBeChecked();
	fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
	expect(screen.queryByRole("dialog")).toBeNull();
	expect(bridge.intents).toEqual([
		{ type: "OpenArchiveDialog" },
		{ type: "CancelArchiveDialog" },
	]);
});

it("fake bridge stamps strictly increasing generations", async () => {
	const { steps } = chooseScenario("run-sequence");
	expect(steps.map(({ snapshot }) => snapshot.generation)).toEqual([1, 1, 1]);
	const bridge = installBridge(steps[0].snapshot);
	const answer = vi.spyOn(bridge, "answer");
	render(<App />);
	await verifyStep(steps[0], false);
	fireEvent.click(screen.getByRole("button", { name: "Show run details" }));
	await verifyStep(steps[0], true);
	const received = await answer.mock.results[0].value;
	expect(received).toMatchObject({ generation: 1 });
	for (const [index, step] of steps.slice(1).entries()) {
		let generation = 0;
		act(() => {
			generation = bridge.emitSnapshot(step.snapshot);
		});
		await verifyStep(step, true);
		expect(generation).toBe(index + 2);
	}
	expect(
		screen.getByRole("button", { name: "Hide run details" }),
	).toHaveAttribute("aria-expanded", "true");
});

it("fake bridge answers bodies with the served content hash", async () => {
	const snapshots = new Set(
		Object.values(scenarios).flatMap(({ steps }) =>
			steps.map(({ snapshot }) => snapshot),
		),
	);
	for (const snapshot of snapshots) {
		if (!snapshot.view.desktop_job_list.selected_job) continue;
		const bridge = installBridge(snapshot);
		const reference = snapshot.view.right_pane.summary_markdown;
		expect(reference).not.toBeNull();
		render(<App />);
		await screen.findByRole("heading", { name: "Key Points" });
		expect(
			screen.queryByText(/article content changed/i),
		).not.toBeInTheDocument();
		expect(
			await bridge.answer("fetch_body", { key: reference?.key }),
		).toMatchObject({ content_hash: reference?.content_hash });
		expect(await bridge.answer("fetch_body", { key: "missing" })).toBeNull();
		cleanup();
	}
});

it("renders an excluded selection and opens the reducer-recorded link without a dialog", async () => {
	const { steps } = chooseScenario("excluded-article");
	const snapshot = steps[0].snapshot;
	const bridge = installBridge(snapshot);
	render(<App />);
	expect(
		await screen.findByRole("button", { name: "Excluded from archive" }),
	).toHaveAttribute("aria-pressed", "true");
	expect(screen.queryByRole("dialog")).toBeNull();
	fireEvent.click(
		await screen.findByRole("button", { name: "original report" }),
	);
	const job = snapshot.view.desktop_job_list.selected_job;
	expect(bridge.intents).toContainEqual({
		type: "OpenExtractedLink",
		payload: { job_id: job?.job_id, link_index: job?.links[0].index },
	});
});
