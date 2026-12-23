import fixture from "@fixtures/snapshots/idle_with_selection.json";
import longArticle from "@fixtures/snapshots/review_long_article.json";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useBody } from "../ipc/body";
import type { SnapshotEnvelope } from "../ipc/types";
import { ReadingPane } from "./ReadingPane";

vi.mock("../ipc/body", () => ({ useBody: vi.fn() }));
vi.mock("../ipc/intent", () => ({ dispatchIntent: vi.fn() }));
afterEach(cleanup);
const selected = (fixture as unknown as SnapshotEnvelope).view.desktop_job_list
	.selected_job;
function show(message?: string) {
	return render(
		<ReadingPane
			selected={selected}
			summary={null}
			aiUnavailableMessage={message}
			candidate={null}
			onToggleExclusion={vi.fn()}
		/>,
	);
}

it("distinguishes an unsummarised current settings article from unavailable AI", () => {
	vi.mocked(useBody).mockReturnValue({ kind: "unavailable" });
	const pane = show();
	expect(
		screen.getByText("Not summarized under the current settings."),
	).toBeInTheDocument();
	pane.unmount();
	show("AI unavailable — API key is missing.");
	expect(
		screen.getByText("AI unavailable — API key is missing."),
	).toBeInTheDocument();
	expect(
		screen.queryByText("Not summarized under the current settings."),
	).not.toBeInTheDocument();
});

it("shows a saved summary when AI is unavailable", () => {
	vi.mocked(useBody).mockReturnValue({
		kind: "ready",
		text: "Saved current summary",
	});
	show("AI unavailable — API key is missing.");
	expect(screen.getByText("Saved current summary")).toBeInTheDocument();
	expect(
		screen.queryByText("AI unavailable — API key is missing."),
	).not.toBeInTheDocument();
});

it("names unavailable summary links and images without repeating the fallback", () => {
	const url = selected?.links[0]?.url;
	if (!url) throw new Error("Missing test article link");
	vi.mocked(useBody).mockReturnValue({
		kind: "ready",
		text: `[Original](${url}) and [Supporting report](https://missing.invalid).

![Map](https://missing.invalid/map.png)

![Image unavailable](https://missing.invalid/photo.png)

![](https://missing.invalid/figure.png)`,
	});
	show();
	expect(screen.getByRole("button", { name: "Original" })).toBeInTheDocument();
	expect(
		screen.getByText("Supporting report (link unavailable)"),
	).toBeInTheDocument();
	expect(screen.getByText("Map (image unavailable)")).toBeInTheDocument();
	expect(screen.getAllByText("Image unavailable")).toHaveLength(2);
	expect(
		screen.queryByText("Image unavailable (image unavailable)"),
	).not.toBeInTheDocument();
});

const longView = (longArticle as unknown as SnapshotEnvelope).view;
const longSelection = longView.desktop_job_list.selected_job;
const longCandidate = longView.signal_candidate_rows[0];
const longPane = (article = longSelection) => (
	<ReadingPane
		selected={article}
		summary={null}
		candidate={longCandidate}
		onToggleExclusion={vi.fn()}
	/>
);

it("lays out the full title, source and plain metadata, then article actions", () => {
	vi.mocked(useBody).mockReturnValue({ kind: "unavailable" });
	const { container } = render(longPane());
	const title = screen.getByRole("heading", { level: 2 });
	const source = screen.getByRole("button", { name: /open review.invalid/i });
	const date = container.querySelector("time");
	const tokens = screen.getByText("42 tokens");
	const action = screen.getByRole("button", {
		name: "Leave out of next brief",
	});
	expect(title.parentElement?.firstElementChild).toBe(title);
	expect(title.nextElementSibling).toBe(source.parentElement);
	expect(Array.from(source.parentElement?.children ?? [])).toEqual([
		source,
		date,
		tokens,
	]);
	expect(source.parentElement?.nextElementSibling).toBe(action.parentElement);
});

it("keeps the first three tags visible and retains disclosure focus and state on live updates", () => {
	vi.mocked(useBody).mockReturnValue({ kind: "unavailable" });
	if (!longSelection?.triage_annotation)
		throw new Error("Missing long article tags");
	const { tags } = longSelection.triage_annotation;
	const { rerender } = render(longPane());
	const toggle = screen.getByRole("button", { name: "+9 more" });
	const readingPane = screen.getByRole("region");
	const extraTags = document.getElementById(
		toggle.getAttribute("aria-controls") ?? "",
	);
	expect(toggle).toHaveAttribute("aria-expanded", "false");
	expect(extraTags).not.toBeVisible();
	for (const tag of tags.slice(0, 3))
		expect(screen.getByText(tag)).toBeVisible();
	for (const tag of tags.slice(3)) expect(screen.queryByText(tag)).toBeNull();

	toggle.focus();
	fireEvent.click(toggle);
	expect(screen.getByRole("button", { name: "Show fewer" })).toBe(toggle);
	expect(toggle).toHaveFocus();
	expect(toggle).toHaveAttribute("aria-expanded", "true");
	for (const tag of tags) expect(screen.getByText(tag)).toBeVisible();

	readingPane.scrollTop = 90;
	rerender(longPane({ ...longSelection, tokens: 80 }));
	expect(toggle).toHaveAttribute("aria-expanded", "true");
	expect(readingPane.scrollTop).toBe(90);

	fireEvent.click(toggle);
	expect(toggle).toHaveAccessibleName("+9 more");
	expect(extraTags).not.toBeVisible();
	fireEvent.click(toggle);
	rerender(longPane({ ...longSelection, job_id: longSelection.job_id + 1 }));
	expect(screen.getByRole("button", { name: "+9 more" })).toHaveAttribute(
		"aria-expanded",
		"false",
	);
	expect(readingPane.scrollTop).toBe(0);
});

it.each([0, 3])("omits the tag disclosure with %i tags", (count) => {
	vi.mocked(useBody).mockReturnValue({ kind: "unavailable" });
	if (!longSelection?.triage_annotation)
		throw new Error("Missing long article tags");
	const { container } = render(
		longPane({
			...longSelection,
			triage_annotation: {
				...longSelection.triage_annotation,
				tags: longSelection.triage_annotation.tags.slice(0, count),
			},
		}),
	);
	expect(container.querySelector(".annotation-band button")).toBeNull();
	expect(container.querySelectorAll(".annotation-band .pill")).toHaveLength(
		count,
	);
});
