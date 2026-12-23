import { afterEach, expect, it, vi } from "vitest";
import { checks } from "./checks";

afterEach(() => {
	document.body.replaceChildren();
	vi.restoreAllMocks();
});

it("measures enabled label text and exempts labels associated with disabled inputs", () => {
	document.body.innerHTML = `
		<main style="background-color: rgb(255,255,255); color: rgb(120,120,120)">
			<label><input type="checkbox" disabled><span class="disabled-inline">Disabled</span></label>
			<input id="disabled-box" type="checkbox" disabled>
			<label for="disabled-box" class="disabled-associated">Also disabled</label>
			<label><input type="checkbox"><span class="enabled-label">Enabled</span></label>
		</main>
	`;
	vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
		DOMRect.fromRect({ width: 10, height: 10 }),
	] as unknown as DOMRectList);

	expect(checks.textContrast("normal").map(({ name }) => name)).toEqual([
		"normal text · enabled-label",
	]);
});

it("reports an expected state missing even when other text was measured", () => {
	document.body.innerHTML = `
		<main style="background-color: rgb(255,255,255); color: rgb(0,0,0)">
			<button>Available</button>
		</main>
	`;
	vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
		DOMRect.fromRect({ width: 10, height: 10 }),
	] as unknown as DOMRectList);

	expect(
		checks.textContrast("hover", [
			{ selector: ".exclusion-toggle[aria-pressed=true]", text: true },
		]),
	).toEqual(
		expect.arrayContaining([
			expect.objectContaining({ name: "hover text · Available", passed: true }),
			expect.objectContaining({
				name: "Missing hover measurement · .exclusion-toggle[aria-pressed=true]",
				passed: false,
			}),
		]),
	);
});

it("requires an enabled background Run button to check inertness", () => {
	document.body.innerHTML = `
		<main><button class="run-primary" disabled>Run</button></main>
		<div role="dialog"><button>Close</button></div>
	`;
	checks.resetDialogFocus();
	expect(checks.focusInside()).toBe(true);
	expect(checks.backgroundInert()).toBe(false);
});

it("flags a clipped focus ring even when its surrounding contrast passes", () => {
	document.body.innerHTML = `
		<main style="background-color: rgb(255,255,255)">
			<div class="job-list" style="overflow-x: hidden">
				<button class="job-row" style="outline-width: 2px;
					outline-style: solid; outline-color: rgb(0,0,0); outline-offset: 0px;
					background-color: rgb(0,0,0); color: rgb(255,255,255)">Article</button>
			</div>
		</main>
	`;
	const list = document.querySelector<HTMLElement>(".job-list");
	const row = document.querySelector<HTMLElement>(".job-row");
	if (!list || !row) throw new Error("Missing test list");
	const box = DOMRect.fromRect({ width: 100, height: 20 });
	vi.spyOn(list, "clientWidth", "get").mockReturnValue(100);
	vi.spyOn(list, "getBoundingClientRect").mockReturnValue(box);
	vi.spyOn(row, "getBoundingClientRect").mockReturnValue(box);
	vi.spyOn(row, "getClientRects").mockReturnValue([
		box,
	] as unknown as DOMRectList);

	expect(checks.textContrast("focus")).toEqual(
		expect.arrayContaining([
			expect.objectContaining({
				name: "focus indicator · job-row",
				passed: true,
			}),
			expect.objectContaining({
				name: "Focus ring clipped · job-row",
				passed: false,
				detail: { edges: ["left", "right"] },
			}),
		]),
	);
});

it("requires the combined workspace list to scroll even if all rows fit", () => {
	document.body.innerHTML = `
		<section class="job-pane">
			<div class="mode-selector"><button>Since</button><button>Recent</button><button>Results</button></div>
			<label class="search-control"><input></label>
			<ul><li><button class="job-row">Article</button></li></ul>
		</section>
	`;
	expect(checks.scopeControls(true)).toContainEqual({
		name: "List scrolled to its end",
		passed: false,
		detail: { pixels: 0 },
	});
});
