import { contrastRatio, type Rgb } from "../styles/contrast";

type Finding = { name: string; passed: boolean; detail?: unknown };
const finding = (name: string, passed: boolean, detail?: unknown): Finding => ({
	name,
	passed,
	detail,
});
const one = <T extends HTMLElement = HTMLElement>(selector: string) =>
	document.querySelector<T>(selector);
const all = (selector: string, root: ParentNode = document) =>
	Array.from(root.querySelectorAll<HTMLElement>(selector));

function* ancestors(element: HTMLElement) {
	for (
		let parent = element.parentElement;
		parent;
		parent = parent.parentElement
	)
		yield parent;
}

function visible(element: HTMLElement | null) {
	if (
		!element?.getClientRects().length ||
		getComputedStyle(element).visibility !== "visible"
	)
		return false;
	const rect = element.getBoundingClientRect();
	if (!rect.width || !rect.height) return false;
	let { left, top, right, bottom } = rect;
	for (const parent of ancestors(element)) {
		const style = getComputedStyle(parent);
		const box = parent.getBoundingClientRect();
		if (style.overflowX !== "visible") {
			left = Math.max(left, box.left + parent.clientLeft);
			right = Math.min(
				right,
				box.left + parent.clientLeft + parent.clientWidth,
			);
		}
		if (style.overflowY !== "visible") {
			top = Math.max(top, box.top + parent.clientTop);
			bottom = Math.min(
				bottom,
				box.top + parent.clientTop + parent.clientHeight,
			);
		}
	}
	return (
		rect.left >= Math.max(0, left) - 1 &&
		rect.top >= Math.max(0, top) - 1 &&
		rect.right <= Math.min(innerWidth, right) + 1 &&
		rect.bottom <= Math.min(innerHeight, bottom) + 1
	);
}

function runArea(expanded: boolean) {
	const root = document.scrollingElement;
	const disclosure = one(".run-glance-toggle");
	const workspace = one(".workspace");
	const scroll = one(".job-list-scroll");
	const rows = scroll ? all(".job-row", scroll) : [];
	const firstRow = rows[0]?.getBoundingClientRect();
	const scrollBox = scroll?.getBoundingClientRect();
	const runBody = one(".run-body:not([hidden])");
	const bodyStyle = runBody && getComputedStyle(runBody);
	const bodyHeight = runBody?.getBoundingClientRect().height ?? 0;
	const bodyCap = Number.parseFloat(bodyStyle?.maxHeight ?? "");
	const activityList = one(".activity-list");
	const style = workspace && getComputedStyle(workspace);
	const paneHeight =
		style && workspace
			? Math.min(workspace.getBoundingClientRect().bottom, innerHeight) -
				Math.max(
					workspace.getBoundingClientRect().top +
						Number.parseFloat(style.paddingTop),
					0,
				) -
				Number.parseFloat(style.paddingBottom)
			: 0;
	return [
		finding("Run is visible", visible(one(".run-primary"))),
		finding("Stop is visible", visible(one(".run-stop"))),
		finding(
			"Collapse control is visible while active",
			expanded
				? disclosure?.getAttribute("aria-expanded") === "true" &&
						visible(disclosure)
				: !disclosure,
		),
		expanded
			? finding(
					"Expanded details scroll in one region below the Run controls",
					!!runBody &&
						runBody.tabIndex === 0 &&
						bodyStyle?.overflowY === "auto" &&
						!!activityList &&
						runBody.contains(activityList) &&
						getComputedStyle(activityList).overflowY === "visible" &&
						!runBody.contains(one(".run-surface-header")),
				)
			: finding("Idle run without notices has no scroll region", !runBody),
		...(expanded
			? [
					finding(
						"Run details region is at least 96 px tall",
						bodyHeight >= 96,
						bodyHeight,
					),
					finding(
						"Run details region fits within its cap",
						bodyHeight <= bodyCap + 1,
						{
							height: bodyHeight,
							cap: Number.isFinite(bodyCap) ? bodyCap : null,
						},
					),
				]
			: []),
		finding(
			"Selected headline is fully visible",
			visible(one("#reading-title")),
		),
		finding(
			"At least one list row is fully visible inside the list scroll region",
			!!scroll &&
				getComputedStyle(scroll).overflowY === "auto" &&
				rows.some(visible),
			{
				scrollRegionHeight: scroll?.clientHeight,
				firstRowHeight: firstRow?.height,
			},
		),
		finding(
			"Document does not scroll",
			!!root &&
				root.scrollHeight <= root.clientHeight &&
				root.scrollWidth <= root.clientWidth,
		),
		finding(
			"Visible pane height without workspace padding (px)",
			!!workspace,
			Math.round(Math.max(0, paneHeight)),
		),
		finding(
			"Workspace budget through the first complete list row (px)",
			!!workspace && !!firstRow,
			workspace && firstRow
				? {
						beforeFirstRow:
							firstRow.top - workspace.getBoundingClientRect().top,
						firstRowHeight: firstRow.height,
						beforeScrollRegion:
							scrollBox &&
							scrollBox.top - workspace.getBoundingClientRect().top,
						throughFirstRow:
							firstRow.bottom - workspace.getBoundingClientRect().top,
					}
				: undefined,
		),
	];
}

function collapsedRunNotice() {
	const region = one(".run-body:not([hidden])");
	return [
		finding(
			"Finished-run notice is fully visible",
			visible(one(".run-notice")),
		),
		finding("Dismiss is fully visible", visible(one(".run-notice button"))),
		finding(
			"Collapsed notice takes its natural height",
			!!region &&
				getComputedStyle(region).overflowY === "visible" &&
				!region.hasAttribute("tabindex"),
		),
	];
}

function narrowRunArea() {
	const root = document.scrollingElement;
	const surface = one(".run-surface")?.getBoundingClientRect();
	const body = one(".run-body:not([hidden])")?.getBoundingClientRect();
	const jobs = one(".job-pane")?.getBoundingClientRect();
	const reader = one(".reading-pane")?.getBoundingClientRect();
	const scroll = one(".job-list-scroll");
	const row = one(".job-list-scroll .job-row");
	return [
		finding(
			"Run details stay inside their panel in one column",
			!!surface &&
				!!body &&
				body.height >= 96 &&
				body.bottom <= surface.bottom - 1,
			{ details: body?.bottom, panel: surface?.bottom },
		),
		finding(
			"Panels stack without overlapping",
			!!surface &&
				!!jobs &&
				!!reader &&
				surface.bottom <= jobs.top &&
				jobs.bottom <= reader.top,
		),
		finding(
			"The list keeps room for a full row in one column",
			!!scroll && !!row && scroll.clientHeight >= row.offsetHeight,
			{ list: scroll?.clientHeight, row: row?.offsetHeight },
		),
		finding(
			"The page never scrolls sideways",
			!!root && root.scrollWidth <= root.clientWidth,
		),
	];
}

function textLines(item: HTMLElement) {
	const range = document.createRange();
	range.selectNodeContents(item);
	return new Set(
		Array.from(range.getClientRects(), ({ top }) => Math.round(top)),
	).size;
}

function metadata() {
	const header = one(".document-header");
	const meta = one(".document-meta");
	const source = meta?.querySelector<HTMLElement>(".source-link");
	const date = meta?.querySelector<HTMLElement>("time");
	const tokens = meta?.querySelector<HTMLElement>("span");
	const actions = one(".document-actions");
	const exclusion = actions?.querySelector<HTMLElement>(".exclusion-toggle");
	if (!header || !meta || !source || !date || !tokens || !actions || !exclusion)
		return [
			finding("Source, date, tokens and exclusion control are present", false),
		];

	const fields = [source, date, tokens, exclusion];
	const findings = [
		finding(
			"Title, metadata and actions are ordered within the header",
			header.firstElementChild?.id === "reading-title" &&
				header.firstElementChild.nextElementSibling === meta &&
				meta.nextElementSibling === actions &&
				meta.children[0] === source &&
				meta.children[1] === date &&
				meta.children[2] === tokens,
		),
		...fields.map((field) =>
			finding(
				`${field.textContent?.trim()} stays on one line`,
				textLines(field) === 1 && field.scrollWidth <= field.clientWidth,
			),
		),
	];
	const originalWidth = meta.style.maxWidth;
	try {
		// Force a wrap between fields even when all three fit in the viewport.
		const widest = Math.max(
			...[source, date, tokens].map(
				(item) => item.getBoundingClientRect().width,
			),
		);
		meta.style.maxWidth = `${Math.ceil(widest)}px`;
		findings.push(
			finding(
				"Date and tokens stay whole when the metadata row wraps",
				tokens.getBoundingClientRect().top >=
					source.getBoundingClientRect().bottom &&
					[date, tokens].every(
						(item) =>
							getComputedStyle(item).whiteSpace === "nowrap" &&
							textLines(item) === 1,
					),
			),
		);
	} finally {
		meta.style.maxWidth = originalWidth;
	}
	return findings;
}

function unbrokenText() {
	const pane = one(".reading-pane");
	const fields = all(
		"#reading-title, .source-link, .annotation-band .category-label, .annotation-band .pill",
	);
	return [
		finding(
			"Reader with an unbroken URL, category and tag fits horizontally",
			!!pane && pane.scrollWidth <= pane.clientWidth && fields.length === 4,
		),
		...fields.map((item) =>
			finding(`${item.id || item.className} wraps`, textLines(item) > 1),
		),
	];
}

function scopeControls(requireScroll: boolean) {
	const heading = one(".job-list-heading");
	const scroll = one(".job-list-scroll");
	const buttons = all(".mode-selector button");
	const search = one(".search-control input");
	const last = scroll && all(".job-row", scroll).at(-1);
	if (!scroll || !last || buttons.length !== 3 || !search)
		return [finding("Scope controls, search and list rows exist", false)];
	const original = scroll.scrollTop;
	const tops = buttons.map((button) =>
		Math.round(button.getBoundingClientRect().top),
	);
	try {
		scroll.scrollTop = scroll.scrollHeight;
		const pixels = scroll.scrollTop;
		return [
			finding(
				"Only the rows are inside the list scroll region",
				!!heading &&
					heading.nextElementSibling === scroll &&
					heading.contains(search) &&
					buttons.every((button) => heading.contains(button)) &&
					getComputedStyle(scroll).overflowY === "auto",
			),
			finding("Scope buttons share a row", new Set(tops).size === 1, { tops }),
			finding(
				"Scope buttons stay visible at the end of the list",
				buttons.every(visible),
			),
			finding("Search stays visible at the end of the list", visible(search)),
			finding(
				"Heading and hints stay visible at the end of the list",
				visible(heading),
			),
			finding("Last list row is visible", visible(last)),
			requireScroll
				? finding(
						"List scrolled to its end",
						pixels > 0 &&
							pixels >= scroll.scrollHeight - scroll.clientHeight - 1,
						{ pixels },
					)
				: finding(
						"The list cannot scroll farther down",
						scroll.scrollHeight - scroll.clientHeight - pixels <= 1,
						{ pixels },
					),
		];
	} finally {
		scroll.scrollTop = original;
	}
}

async function listAnchoring() {
	const scroll = one(".job-list-scroll");
	const list = scroll?.querySelector(".job-list");
	const first = list?.firstElementChild;
	const row = all(".job-list-scroll .job-list-item")[20];
	if (!scroll || !list || !first || !row)
		return [finding("A long list is present for the anchoring check", false)];
	const settle = () =>
		new Promise<void>((done) =>
			requestAnimationFrame(() => requestAnimationFrame(() => done())),
		);
	const original = scroll.scrollTop;
	scroll.scrollTop +=
		row.getBoundingClientRect().top - scroll.getBoundingClientRect().top;
	await settle();
	const before = row.getBoundingClientRect().top;
	const added = Array.from({ length: 3 }, () => first.cloneNode(true));
	list.prepend(...added);
	await settle();
	const moved = row.getBoundingClientRect().top - before;
	list.replaceChildren(
		...Array.from(list.children).filter((item) => !added.includes(item)),
	);
	scroll.scrollTop = original;
	await settle();
	return [
		finding(
			"Rows added above keep the visible rows in place",
			Math.abs(moved) <= 1,
			{ movedPixels: moved },
		),
	];
}

function focusedLastRow() {
	const last = all(".job-list-scroll .job-row").at(-1) ?? null;
	return [
		finding(
			"Tab reveals the last row fully and keeps its focus outline inside the row",
			!!last &&
				last.matches(":focus-visible") &&
				last === document.activeElement &&
				visible(last) &&
				getComputedStyle(last).outlineStyle === "solid" &&
				Number.parseFloat(getComputedStyle(last).outlineOffset) +
					Number.parseFloat(getComputedStyle(last).outlineWidth) <=
					0,
		),
	];
}

type Paint = { color: Rgb; alpha: number };
const canvas: Paint = { color: [1, 1, 1], alpha: 1 };

function paint(css: string): Paint {
	const srgb = css.match(/^color\(srgb\s+([^)]*)\)$/);
	const rgb = css.match(/^rgba?\(([^)]*)\)$/);
	const parts = (srgb?.[1] ?? rgb?.[1])?.trim().split(/[\s,/]+/);
	if (!parts || (parts.length !== 3 && parts.length !== 4))
		throw new Error(`Unsupported CSS color: ${css}`);
	const channel = (value: string, scale: number) =>
		value.endsWith("%")
			? Number.parseFloat(value) / 100
			: Number(value) / scale;
	const scale = srgb ? 1 : 255;
	return {
		color: [
			channel(parts[0], scale),
			channel(parts[1], scale),
			channel(parts[2], scale),
		],
		alpha: parts[3] === undefined ? 1 : channel(parts[3], 1),
	};
}

function over(front: Paint, behind: Paint): Paint {
	const transmitted = behind.alpha * (1 - front.alpha);
	const alpha = front.alpha + transmitted;
	if (!alpha) return front;
	const channel = (index: number) =>
		(front.color[index] * front.alpha + behind.color[index] * transmitted) /
		alpha;
	return { color: [channel(0), channel(1), channel(2)], alpha };
}

function pixel(element: Element | null, ink?: Paint): Rgb {
	let layer = ink;
	for (let current = element; current; current = current.parentElement) {
		const style = getComputedStyle(current);
		const fill = paint(style.backgroundColor);
		const group = layer ? over(layer, fill) : fill;
		layer = {
			color: group.color,
			alpha: group.alpha * Number(style.opacity || 1),
		};
	}
	return layer ? over(layer, canvas).color : canvas.color;
}

function contrast(
	label: string,
	foreground: string,
	surface: Element | null,
	minimum: number,
	opacity = 1,
) {
	const ink = paint(foreground);
	const ratio = contrastRatio(
		pixel(surface, { ...ink, alpha: ink.alpha * opacity }),
		pixel(surface),
	);
	return finding(label, ratio >= minimum, {
		ratio: Number(ratio.toFixed(2)),
		minimum,
	});
}

function itemName(item: HTMLElement) {
	if (item.matches(".job-row"))
		return item.getAttribute("aria-label") || "job-row";
	if (item instanceof HTMLInputElement && item.type === "checkbox")
		return item.labels?.[0]?.textContent?.trim() || "checkbox";
	if (item.matches("button, a[href]"))
		return (
			item.getAttribute("aria-label") ||
			item.textContent?.trim() ||
			item.className
		);
	return item.getAttribute("aria-label") || item.className || item.localName;
}

const contrastRoot = () => dialog() ?? one("main");

function canMeasure(item: HTMLElement) {
	if (
		!item.getClientRects().length ||
		item.closest(
			":disabled:not(button[data-pending]), [aria-disabled=true], [inert], .visually-hidden",
		) ||
		item instanceof SVGElement
	)
		return false;
	const label = item.closest("label");
	return (
		!label?.control?.matches(":disabled, [aria-disabled=true]") &&
		getComputedStyle(item).visibility === "visible"
	);
}

function contrastTargets() {
	const root = contrastRoot();
	if (!root) return [];
	const rowTypes = new Set<string>();
	return all(
		"button, input:not([type=hidden]), textarea, select, a[href], summary, [tabindex]:not([tabindex='-1'])",
		root,
	).filter((item) => {
		if (item.matches(":disabled") || !canMeasure(item)) return false;
		if (!item.matches(".job-row")) return true;
		// The descendant classes distinguish scored, failed, excluded and ordinary rows.
		const classes = new Set(
			all("[class]", item).map((child) => child.className),
		);
		const type = JSON.stringify([
			item.getAttribute("aria-pressed"),
			...classes,
		]);
		if (rowTypes.has(type)) return false;
		rowTypes.add(type);
		return true;
	});
}

function clippedRingEdges(item: HTMLElement, outset: number) {
	const edges = new Set<string>();
	if (outset <= 0) return [];
	const rect = item.getBoundingClientRect();
	for (const parent of ancestors(item)) {
		const { overflowX, overflowY } = getComputedStyle(parent);
		const box = parent.getBoundingClientRect();
		const left = box.left + parent.clientLeft;
		const top = box.top + parent.clientTop;
		// A scrolling pane may move when a row takes focus. Detect hard clipping.
		if (["hidden", "clip"].includes(overflowX)) {
			if (rect.left - outset < left - 0.1) edges.add("left");
			if (rect.right + outset > left + parent.clientWidth + 0.1)
				edges.add("right");
		}
		if (["hidden", "clip"].includes(overflowY)) {
			if (rect.top - outset < top - 0.1) edges.add("top");
			if (rect.bottom + outset > top + parent.clientHeight + 0.1)
				edges.add("bottom");
		}
	}
	return [...edges];
}

function focusFindings(item: HTMLElement, style: CSSStyleDeclaration) {
	const label = itemName(item);
	const name = `focus indicator · ${label}`;
	const width = Number.parseFloat(style.outlineWidth);
	const outline = !["none", "hidden"].includes(style.outlineStyle) && width > 0;
	const shadow = /(?:rgba?|color)\([^)]*\)/.exec(style.boxShadow);
	const ring = outline ? style.outlineColor : shadow?.[0];
	if (!ring) return [finding(name, false, "No visible outline or shadow")];
	// Compute bounds for outlines and the flat, uniform shadow used by the UI.
	const flatShadow =
		shadow &&
		style.boxShadow
			.replace(shadow[0], "")
			.trim()
			.match(/^0px 0px 0px (-?[\d.]+)px$/);
	const outset = outline
		? width + Number.parseFloat(style.outlineOffset)
		: flatShadow
			? Number(flatShadow[1])
			: 0;
	const inset = outline && Number.parseFloat(style.outlineOffset) < 0;
	const results = [contrast(name, ring, inset ? item : item.parentElement, 3)];
	const edges = clippedRingEdges(item, outset);
	if (edges.length)
		results.push(finding(`Focus ring clipped · ${label}`, false, { edges }));
	return results;
}

type ExpectedTarget = {
	selector: string;
	count?: number;
	text?: boolean;
	staticText?: boolean;
};
function textContrast(
	state: "normal" | "hover" | "focus" | "active" | "hover-focus",
	expected: readonly ExpectedTarget[] = [],
) {
	const root = contrastRoot();
	if (!root) return [finding("Rendered app exists", false)];
	const targets = contrastTargets();
	const items =
		state === "normal"
			? all("*", root)
			: Array.from(
					new Set(targets.flatMap((item) => [item, ...all("*", item)])),
				);
	const results = new Map<string, Finding>();
	const save = (finding: Finding) =>
		results.set(JSON.stringify(finding), finding);
	const measuredText = new Set<HTMLElement>();
	const targetSet = new Set(targets);
	for (const item of items) {
		if (!canMeasure(item)) continue;
		const style = getComputedStyle(item);
		const label = itemName(item);
		if (
			Array.from(item.childNodes).some(
				(node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
			)
		) {
			measuredText.add(item);
			const selected = item.closest("[aria-pressed=true]");
			save(
				contrast(
					`${selected ? "selected " : ""}${state} text · ${label}`,
					style.color,
					item,
					4.5,
				),
			);
		}
		if (item.matches("input:not([type=checkbox]), textarea")) {
			if (item.getAttribute("placeholder")) {
				const placeholder = getComputedStyle(item, "::placeholder");
				save(
					contrast(
						`${state} placeholder · ${label}`,
						placeholder.color,
						item,
						4.5,
						Number(placeholder.opacity || 1),
					),
				);
			}
			if (
				item instanceof HTMLInputElement ||
				item instanceof HTMLTextAreaElement
			) {
				if (item.value)
					save(
						contrast(`${state} field text · ${label}`, style.color, item, 4.5),
					);
			}
			const border = style.borderTopColor;
			save(
				contrast(
					`${state} input border against surrounding surface · ${label}`,
					border,
					item.parentElement,
					3,
				),
			);
			save(
				contrast(
					`${state} input border against field fill · ${label}`,
					border,
					item,
					3,
				),
			);
		}
		if (item.matches(".job-row[aria-pressed=true]")) {
			const edge = style.borderInlineStartColor;
			save(contrast(`${state} selection edge against fill`, edge, item, 3));
			save(
				contrast(
					`${state} selection edge against list`,
					edge,
					item.parentElement,
					3,
				),
			);
		}
		if ((state === "focus" || state === "hover-focus") && targetSet.has(item))
			focusFindings(item, style).forEach(save);
	}
	for (const { selector, count = 1, text, staticText } of expected) {
		if (staticText && state !== "normal") continue;
		const candidates = staticText ? [...measuredText] : targets;
		const measured = candidates.filter(
			(item) =>
				item.matches(selector) &&
				(!text ||
					measuredText.has(item) ||
					all("*", item).some((child) => measuredText.has(child))),
		);
		if (measured.length < count)
			save(
				finding(`Missing ${state} measurement · ${selector}`, false, {
					expected: count,
					measured: measured.length,
				}),
			);
	}
	return results.size
		? [...results.values()]
		: [finding(`No ${state} contrast measurements`, false)];
}

// Browsers give a focused button a Highlight border, so call this without focus.
function forcedColors() {
	const row = one(".job-row[aria-pressed=true]");
	const activeScope = one(".mode-selector [aria-pressed=true]");
	const sample = document.createElement("span");
	sample.style.borderInlineStartColor = "Highlight";
	sample.style.backgroundColor = "Canvas";
	document.body.append(sample);
	const {
		borderInlineStartColor: highlightColor,
		backgroundColor: canvasColor,
	} = getComputedStyle(sample);
	sample.remove();

	const edgeBlends = (item: HTMLElement) => {
		const edge = getComputedStyle(item).borderInlineStartColor;
		const list = item.closest(".job-pane") ?? document.body;
		return (
			edge === canvasColor || edge === getComputedStyle(list).backgroundColor
		);
	};

	let edgeVisible = false;
	if (row) {
		const {
			borderInlineStartColor,
			borderInlineStartWidth,
			borderInlineStartStyle,
		} = getComputedStyle(row);
		row.setAttribute("aria-pressed", "false");
		try {
			edgeVisible =
				!!highlightColor &&
				borderInlineStartColor === highlightColor &&
				borderInlineStartWidth === "3px" &&
				borderInlineStartStyle === "solid" &&
				edgeBlends(row);
		} finally {
			row.setAttribute("aria-pressed", "true");
		}
	}
	const visibleUnselectedEdge = all('.job-row[aria-pressed="false"]').find(
		(item) => !edgeBlends(item),
	);
	return [
		finding(
			"Selected row has a distinct Highlight edge in forced colors",
			edgeVisible,
		),
		finding(
			"Unselected row edges blend into the list in forced colors",
			!visibleUnselectedEdge,
			visibleUnselectedEdge && itemName(visibleUnselectedEdge),
		),
		finding(
			"Active scope is underlined in forced colors",
			!!activeScope &&
				getComputedStyle(activeScope).textDecorationLine.includes("underline"),
		),
	];
}

function forcedColorsFocus() {
	const row = one(".job-row[aria-pressed=true]");
	const focused = row && getComputedStyle(row);
	return [
		finding(
			"Selected row focus outline survives forced colors",
			!!focused &&
				focused.outlineStyle === "solid" &&
				Number.parseFloat(focused.outlineWidth) >= 2,
		),
	];
}

const dialog = () => one<HTMLDialogElement>("dialog[open]");
function resetDialogFocus() {
	dialog()
		?.querySelector<HTMLElement>(
			"input:not(:disabled), textarea:not(:disabled), button:not(:disabled)",
		)
		?.focus();
}

function showFullArchive() {
	const mode = all(".modal-check", dialog() ?? document)
		.find((label) =>
			label.textContent?.includes("Export only the scored selection"),
		)
		?.querySelector<HTMLInputElement>("input");
	if (!mode?.checked)
		throw new Error("Expected scored selection mode to be checked");
	mode.click();
}

function focusInside() {
	const active = document.activeElement;
	return (
		!!active && !!dialog()?.contains(active) && !active.matches(":disabled")
	);
}

function backgroundInert() {
	const active = document.activeElement;
	const run = one(".run-primary");
	if (!run || run.matches(":disabled, [aria-disabled=true]")) return false;
	run.focus();
	const passed = document.activeElement === active && focusInside();
	if (active instanceof HTMLElement) active.focus();
	return passed;
}

function dialogClosed(kind: string) {
	const opener =
		kind === "archive"
			? one(".archive-action")
			: all(".header-actions button").find(
					(button) => button.textContent?.trim() === "Add URLs",
				);
	return [
		finding("Escape closes the dialog", !dialog()),
		finding(
			"Focus returns to the opener",
			!!opener && document.activeElement === opener,
		),
		finding(
			"Escape preserves the search text",
			one<HTMLInputElement>(".search-control input")?.value === "regional",
		),
	];
}

function archiveExportFocus(archiveDisabled: boolean) {
	const archive = one<HTMLButtonElement>(".archive-action");
	const fallback = one(".job-row[aria-pressed=true]") ?? one("#jobs-title");
	return finding(
		archiveDisabled
			? "Focus stays on the fallback after the snapshot disables Archive"
			: "Export closes the dialog and focuses the fallback while Archive is still enabled",
		!dialog() &&
			!!archive &&
			archive.disabled === archiveDisabled &&
			!!fallback &&
			document.activeElement === fallback,
	);
}

function forcedColorsDialog() {
	const element = dialog();
	const style = element && getComputedStyle(element);
	return [
		finding(
			"Dialog edge is visible in forced colors",
			!!style &&
				style.borderTopStyle === "solid" &&
				Number.parseFloat(style.borderTopWidth) >= 1 &&
				style.borderTopColor !== style.backgroundColor,
		),
		...all(".modal-actions button", element ?? document).map((button) => {
			const { outlineStyle, outlineWidth, outlineColor, backgroundColor } =
				getComputedStyle(button);
			return finding(
				`Button outline is visible in forced colors · ${button.textContent?.trim()}`,
				outlineStyle === "solid" &&
					Number.parseFloat(outlineWidth) >= 1 &&
					outlineColor !== backgroundColor,
			);
		}),
	];
}

function archiveExportDisabledFocus() {
	return finding(
		"Focus stays inside when a live update disables the focused Export",
		!!one("dialog[open] .modal-actions button[type=submit]:disabled") &&
			focusInside(),
	);
}

export const checks = {
	runArea,
	collapsedRunNotice,
	narrowRunArea,
	metadata,
	unbrokenText,
	scopeControls,
	listAnchoring,
	focusedLastRow,
	textContrast,
	contrastTargets,
	forcedColors,
	forcedColorsFocus,
	focusInside,
	backgroundInert,
	dialogClosed,
	archiveExportFocus,
	archiveExportDisabledFocus,
	forcedColorsDialog,
	resetDialogFocus,
	showFullArchive,
};
