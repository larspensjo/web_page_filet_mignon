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

it("measures pending button text while omitting its disabled control from focus checks", () => {
	document.body.innerHTML = `
		<main style="background-color: rgb(255,255,255)">
			<button disabled data-pending style="color:rgb(120,120,120)">Opening…</button>
			<button disabled>Archive…</button>
		</main>
	`;
	vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
		DOMRect.fromRect({ width: 10, height: 10 }),
	] as unknown as DOMRectList);

	expect(checks.textContrast("normal")).toEqual([
		{
			name: "normal text · Opening…",
			passed: false,
			detail: { ratio: 4.42, minimum: 4.5 },
		},
	]);
	expect(checks.contrastTargets()).toHaveLength(0);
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

it("composites text alpha with its parent's opacity before checking contrast", () => {
	document.body.innerHTML = `
		<main style="background-color: rgb(0,0,0)">
			<div style="opacity: 0.5">
				<span class="translucent" style="color: rgba(255,255,255,0.5)">Faded text</span>
			</div>
		</main>
	`;
	vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
		DOMRect.fromRect({ width: 10, height: 10 }),
	] as unknown as DOMRectList);

	expect(checks.textContrast("normal")).toContainEqual({
		name: "normal text · translucent",
		passed: false,
		detail: { ratio: 2.02, minimum: 4.5 },
	});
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

it("checks a forced-colors selection edge with one row and requires Highlight", () => {
	document.body.innerHTML = `
		<style>
			:root { color-scheme: dark; }
			.job-row {
				border-inline-start-width: 3px;
				border-inline-start-style: solid;
				border-inline-start-color: Canvas;
			}
			.job-row[aria-pressed=true] { border-inline-start-color: #c96442; }
		</style>
		<style id="forced-selection">
			.job-row[aria-pressed=true] { border-inline-start-color: Highlight; }
		</style>
		<button class="job-row" aria-pressed="true">Article</button>
	`;
	const edge = () =>
		checks.forcedColors().find(({ name }) => name.includes("Highlight edge"));
	expect(edge()?.passed).toBe(true);
	expect(document.querySelector(".job-row")).toHaveAttribute(
		"aria-pressed",
		"true",
	);

	const unselected = document.createElement("button");
	unselected.className = "job-row";
	unselected.setAttribute("aria-pressed", "false");
	document.body.append(unselected);
	const quietEdge = () =>
		checks
			.forcedColors()
			.find(({ name }) => name.includes("Unselected row edges"));
	expect(quietEdge()?.passed).toBe(true);
	unselected.style.borderInlineStartColor = "white";
	expect(quietEdge()?.passed).toBe(false);

	document.getElementById("forced-selection")?.remove();
	expect(edge()?.passed).toBe(false);
	expect(document.querySelector(".job-row")).toHaveAttribute(
		"aria-pressed",
		"true",
	);
});

it("checks Run comparison hover and focus independently for both options", () => {
	document.body.innerHTML = `
		<div class="run-comparison">
			<section data-run-palette="a">
				<button data-state="Normal" style="background-color:#c96442">Run</button>
				<button data-state="Hover" style="--accent-hover:#d97757; background-color:#d97757">Run</button>
				<button data-state="Keyboard focus" style="outline-style:solid; outline-width:2px">Run</button>
			</section>
			<section data-run-palette="b">
				<button data-state="Normal" style="background-color:#a9502f">Run</button>
				<button data-state="Hover" style="--accent-hover:#b05837; background-color:#b05837">Run</button>
				<button data-state="Keyboard focus" style="outline-style:solid; outline-width:2px">Run</button>
			</section>
		</div>
	`;
	expect(checks.runComparisonStates().map(({ passed }) => passed)).toEqual([
		true,
		true,
		true,
		true,
	]);

	const aHover = document.querySelector<HTMLElement>(
		'[data-run-palette="a"] [data-state="Hover"]',
	);
	const bFocus = document.querySelector<HTMLElement>(
		'[data-run-palette="b"] [data-state="Keyboard focus"]',
	);
	if (!aHover || !bFocus) throw new Error("Missing test buttons");
	aHover.style.backgroundColor = "#c96442";
	bFocus.style.outlineStyle = "none";
	expect(checks.runComparisonStates().map(({ passed }) => passed)).toEqual([
		false,
		true,
		true,
		false,
	]);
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
