// The render owns an isolated Edge profile. SIGINT and SIGTERM trigger cleanup.
// An abrupt Node termination can leave both the Edge process and its profile behind.
import { spawn } from "node:child_process";
import { once } from "node:events";
import {
	access,
	lstat,
	mkdir,
	mkdtemp,
	readFile,
	realpath,
	rm,
	writeFile,
} from "node:fs/promises";
import { createServer } from "node:http";
import {
	dirname,
	extname,
	isAbsolute,
	relative,
	resolve,
	sep,
} from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const script = fileURLToPath(import.meta.url);
const frontend = resolve(dirname(script), "..");
const workspace = resolve(frontend, "..");
const renderRoot = resolve(workspace, ".local/render");
const site = resolve(renderRoot, "site");
const profiles = resolve(renderRoot, "edge-profile");
const extraRenders = [
	{ width: 1412, height: 1280, scenario: "full-activity" },
	{ width: 1920, height: 1040, scenario: "full-activity" },
	{ width: 960, height: 700, scenario: "full-activity" },
	{ width: 960, height: 520, scenario: "run-notice" },
	{ width: 768, height: 900, scenario: "combined-workspace" },
];
const viewports = [
	[960, 720],
	[1280, 800],
	...extraRenders.map(({ width, height }) => [width, height]),
];

const checkGroups = {
	runArea: { name: "run area keeps the workspace visible", enforced: true },
	metadata: { name: "reader metadata wraps between items", enforced: true },
	scopeControls: { name: "scope controls stay in reach", enforced: true },
	textContrast: { name: "text contrast", enforced: true },
	dialogFocus: { name: "dialog focus stays inside", enforced: true },
};

export function checkRecord(group, findings) {
	const measured = findings.length
		? findings
		: [{ name: "Check returned no findings", passed: false }];
	return {
		...group,
		passed: measured.every(({ passed }) => passed),
		findings: measured,
	};
}

export function missingEnforcedGroups(groups, renders) {
	const recorded = new Set(
		renders.flatMap(({ checks }) => checks.map(({ name }) => name)),
	);
	return groups
		.filter(({ name, enforced }) => enforced && !recorded.has(name))
		.map(({ name }) => name);
}

function inside(parent, child) {
	const fromParent = relative(parent, child);
	return (
		fromParent !== "" &&
		!isAbsolute(fromParent) &&
		fromParent !== ".." &&
		!fromParent.startsWith(`..${sep}`)
	);
}

export function outputDirectory(option) {
	const output = option ? resolve(option) : resolve(renderRoot, "baseline");
	if (
		!inside(renderRoot, output) ||
		[site, profiles].some(
			(reserved) =>
				relative(reserved, output) === "" || inside(reserved, output),
		)
	)
		throw new Error(
			"--out must be a folder inside .local/render outside site and edge-profile",
		);
	return output;
}

async function makeLocalFolder(path) {
	let parent = workspace;
	for (const part of relative(workspace, path).split(sep)) {
		parent = resolve(parent, part);
		await mkdir(parent).catch((error) => {
			if (error.code !== "EEXIST") throw error;
		});
		if (!(await lstat(parent)).isDirectory())
			throw new Error(`Render folder must be a local directory: ${parent}`);
	}
}

async function removeProfile(profile) {
	const resolved = await realpath(profile);
	if (
		relative(dirname(profile), profiles) !== "" ||
		relative(profile, resolved) !== "" ||
		!(await lstat(profile)).isDirectory()
	)
		throw new Error(
			`Refusing to remove unexpected Edge profile path: ${profile}`,
		);
	await rm(profile, { recursive: true });
}

async function browserExecutable() {
	const override = process.env.HARVESTER_RENDER_BROWSER;
	const candidates = override
		? [resolve(override)]
		: [
				process.env["ProgramFiles(x86)"],
				process.env.ProgramFiles,
				process.env.LOCALAPPDATA,
			]
				.filter(Boolean)
				.map((base) => resolve(base, "Microsoft/Edge/Application/msedge.exe"));
	for (const candidate of candidates) {
		if (
			await access(candidate).then(
				() => true,
				() => false,
			)
		)
			return candidate;
	}
	throw new Error(
		"Microsoft Edge was not found. Set HARVESTER_RENDER_BROWSER to msedge.exe.",
	);
}

function childExit(child) {
	return new Promise((resolveExit) => {
		child.once("exit", (code, signal) => resolveExit({ code, signal }));
		child.once("error", (error) => resolveExit({ error }));
	});
}

function until(promise, signal) {
	return new Promise((done, fail) => {
		const abort = () => fail(signal.reason);
		signal.addEventListener("abort", abort, { once: true });
		promise
			.then(done, fail)
			.finally(() => signal.removeEventListener("abort", abort));
		if (signal.aborted) abort();
	});
}

async function build(signal) {
	signal.throwIfAborted();
	const child = spawn(
		process.execPath,
		["node_modules/vite/bin/vite.js", "build", "--mode", "render"],
		{
			cwd: frontend,
			stdio: "inherit",
			windowsHide: true,
		},
	);
	const exit = childExit(child);
	try {
		const { code, error } = await until(exit, signal);
		if (code !== 0)
			throw error ?? new Error(`Render build exited with code ${code}`);
	} finally {
		if (child.pid && child.exitCode === null && child.signalCode === null)
			child.kill();
	}
}

const contentTypes = {
	".html": "text/html; charset=utf-8",
	".js": "text/javascript; charset=utf-8",
	".css": "text/css; charset=utf-8",
	".woff": "font/woff",
	".woff2": "font/woff2",
};

function renderServer() {
	return createServer(async (request, response) => {
		const path = request.url?.split("?")[0] ?? "";
		if (
			request.method !== "GET" ||
			!/^\/(?:render\.html|assets\/[\w.-]+)$/.test(path) ||
			!Object.hasOwn(contentTypes, extname(path))
		) {
			response.writeHead(404).end();
			return;
		}
		try {
			const bytes = await readFile(resolve(site, path.slice(1)));
			response
				.writeHead(200, {
					"Content-Type": contentTypes[extname(path)],
					"Content-Security-Policy":
						"default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'",
				})
				.end(bytes);
		} catch {
			response.writeHead(404).end();
		}
	});
}

function startEdge(executable, profile) {
	const child = spawn(
		executable,
		[
			"--headless=new",
			"--remote-debugging-port=0",
			"--remote-debugging-address=127.0.0.1",
			`--user-data-dir=${profile}`,
			"--disable-background-networking",
			"--disable-component-update",
			"--disable-sync",
			"--disable-extensions",
			"--disable-background-mode",
			"--enable-logging=stderr",
			"--no-first-run",
			"--no-default-browser-check",
			"--no-proxy-server",
			"--disable-gpu",
			"--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
			"about:blank",
		],
		{ stdio: ["ignore", "ignore", "pipe"], windowsHide: true },
	);
	const exit = childExit(child);
	const endpoint = new Promise((ready, fail) => {
		const lines = createInterface({ input: child.stderr });
		lines.on("line", (line) => {
			const address = line.match(
				/DevTools listening on (ws:\/\/127\.0\.0\.1:\d+\/devtools\/browser\/[\w-]+)/,
			)?.[1];
			if (address) ready(address);
		});
		void exit.then(({ code, error }) =>
			fail(
				error ??
					new Error(`Edge exited before DevTools was ready (code ${code})`),
			),
		);
	});
	return { child, exit, endpoint };
}

function connect(endpoint, deadline) {
	const socket = new WebSocket(endpoint);
	const pending = new Map();
	const observers = new Set();
	const ready = new Promise((opened, fail) => {
		socket.addEventListener("open", opened, { once: true });
		socket.addEventListener(
			"error",
			() => fail(new Error("Could not connect to Edge DevTools")),
			{ once: true },
		);
		socket.addEventListener(
			"close",
			() => fail(new Error("Edge DevTools connection closed")),
			{ once: true },
		);
	});
	socket.addEventListener("message", ({ data }) => {
		const message = JSON.parse(data);
		const reply = pending.get(message.id);
		if (reply) {
			if (message.error)
				reply.fail(new Error(`${reply.method}: ${message.error.message}`));
			else reply.done(message.result);
		} else if (message.method) {
			for (const observe of observers) observe(message);
		}
	});
	socket.addEventListener("close", () => {
		for (const reply of pending.values())
			reply.fail(new Error("Edge DevTools connection closed"));
	});
	let lastId = 0;
	return {
		ready: () => until(ready, deadline),
		close: () => socket.close(),
		observe(callback) {
			observers.add(callback);
			return () => observers.delete(callback);
		},
		async send(method, params = {}, sessionId, signal = deadline) {
			signal.throwIfAborted();
			if (socket.readyState !== WebSocket.OPEN)
				throw new Error("Edge DevTools connection is closed");
			const id = ++lastId;
			try {
				return await until(
					new Promise((done, fail) => {
						pending.set(id, { done, fail, method });
						socket.send(JSON.stringify({ id, method, params, sessionId }));
					}),
					signal,
				);
			} finally {
				pending.delete(id);
			}
		},
	};
}

async function stopEdge(edge, cdp) {
	if (!edge) return;
	const running = () =>
		edge.child.pid &&
		edge.child.exitCode === null &&
		edge.child.signalCode === null;
	if (running() && cdp) {
		await cdp
			.send("Browser.close", {}, undefined, AbortSignal.timeout(600))
			.catch(() => {});
		await Promise.race([edge.exit, delay(900, undefined, { ref: false })]);
	}
	cdp?.close();
	if (!running()) return;
	// Terminate only this browser's process tree if the CDP shutdown could not complete.
	if (process.platform === "win32") {
		const kill = spawn(
			resolve(process.env.SystemRoot ?? "C:/Windows", "System32/taskkill.exe"),
			["/PID", String(edge.child.pid), "/T", "/F"],
			{ stdio: "ignore", windowsHide: true },
		);
		await Promise.race([
			childExit(kill),
			delay(1500, undefined, { ref: false }),
		]);
	}
	if (running()) edge.child.kill();
	await Promise.race([edge.exit, delay(600, undefined, { ref: false })]);
	if (running()) throw new Error("The render-owned Edge process did not exit");
}

async function createPage(cdp, deadline) {
	const { targetId } = await cdp.send("Target.createTarget", {
		url: "about:blank",
	});
	const { sessionId } = await cdp.send("Target.attachToTarget", {
		targetId,
		flatten: true,
	});
	const send = (method, params) => cdp.send(method, params, sessionId);
	await send("Page.bringToFront");
	await send("Page.enable");
	await send("Page.setLifecycleEventsEnabled", { enabled: true });
	await send("DOM.enable");
	await send("CSS.enable");
	const evaluate = async (expression, returnByValue = true) => {
		const { result, exceptionDetails } = await send("Runtime.evaluate", {
			expression,
			awaitPromise: true,
			returnByValue,
			objectGroup: "render",
		});
		if (exceptionDetails)
			throw new Error(
				exceptionDetails.exception?.description ?? exceptionDetails.text,
			);
		return returnByValue ? result.value : result.objectId;
	};
	return {
		send,
		evaluate,
		async navigate(url) {
			// A lifecycle event can arrive before Page.navigate returns its loader ID.
			const loaders = new Set();
			let loaded;
			let loaderId;
			const loadedEvent = new Promise((done) => {
				loaded = done;
			});
			const stop = cdp.observe((event) => {
				if (
					event.sessionId !== sessionId ||
					event.method !== "Page.lifecycleEvent" ||
					event.params.name !== "load"
				)
					return;
				loaders.add(event.params.loaderId);
				if (loaders.has(loaderId)) loaded();
			});
			try {
				const response = await send("Page.navigate", { url });
				if (response.errorText || !response.loaderId)
					throw new Error(
						response.errorText ?? `No document loaded for ${url}`,
					);
				loaderId = response.loaderId;
				if (!loaders.has(loaderId)) await until(loadedEvent, deadline);
			} finally {
				stop();
			}
		},
		async key(key, shift = false) {
			const codes = { Tab: 9, Enter: 13, Escape: 27 };
			const params = {
				key,
				code: key,
				windowsVirtualKeyCode: codes[key],
				modifiers: shift ? 8 : 0,
			};
			await send(
				"Input.dispatchKeyEvent",
				key === "Enter"
					? { type: "keyDown", text: "\r", ...params }
					: { type: "rawKeyDown", ...params },
			);
			await send("Input.dispatchKeyEvent", { type: "keyUp", ...params });
		},
	};
}

async function contrastStates(page) {
	const measure = (state) =>
		page.evaluate(
			`window.__renderChecks.textContrast(${JSON.stringify(state)}, window.__renderScenario.expectedContrastTargets())`,
		);
	const nodes = [];
	const initialFocus = await page.evaluate("document.activeElement", false);
	try {
		await page.send("Runtime.callFunctionOn", {
			objectId: initialFocus,
			functionDeclaration: "function () { this.blur(); }",
		});
		const findings = await measure("normal");
		const targets = await page.evaluate(
			"window.__renderChecks.contrastTargets()",
			false,
		);
		const { result } = await page.send("Runtime.getProperties", {
			objectId: targets,
			ownProperties: true,
		});
		await page.send("DOM.getDocument");
		await Promise.all(
			result
				.filter(({ name }) => /^\d+$/.test(name))
				.map(async ({ value }) => {
					const { nodeId } = await page.send("DOM.requestNode", {
						objectId: value.objectId,
					});
					nodes.push(nodeId);
				}),
		);
		for (const [state, forcedPseudoClasses] of [
			["hover", ["hover"]],
			["focus", ["focus", "focus-visible"]],
			["active", ["active"]],
			["hover-focus", ["hover", "focus", "focus-visible"]],
		]) {
			await Promise.all(
				nodes.map((nodeId) =>
					page.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses }),
				),
			);
			findings.push(...(await measure(state)));
		}
		return findings;
	} finally {
		await Promise.all(
			nodes.map((nodeId) =>
				page.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] }),
			),
		);
		await page.send("Runtime.callFunctionOn", {
			objectId: initialFocus,
			functionDeclaration:
				"function () { this.focus({ preventScroll: true }); }",
		});
		await page.send("Runtime.releaseObjectGroup", { objectGroup: "render" });
	}
}

async function forceStates(page, states) {
	const { root } = await page.send("DOM.getDocument");
	const targets = await Promise.all(
		states.map(async ([selector, forcedPseudoClasses]) => {
			const { nodeId } = await page.send("DOM.querySelector", {
				nodeId: root.nodeId,
				selector,
			});
			if (!nodeId) throw new Error(`Missing render target: ${selector}`);
			return { nodeId, forcedPseudoClasses };
		}),
	);
	const clear = () =>
		Promise.all(
			targets.map(({ nodeId }) =>
				page.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] }),
			),
		);
	try {
		await Promise.all(
			targets.map((target) => page.send("CSS.forcePseudoState", target)),
		);
		return clear;
	} catch (error) {
		await clear();
		throw error;
	}
}

async function captureRunStates(page, output, entry, stem) {
	await capture(page, output, entry, `${stem}-normal.png`);
	const clearHover = await forceStates(page, [
		[".run-primary:enabled", ["hover"]],
	]);
	try {
		await capture(page, output, entry, `${stem}-hover.png`);
	} finally {
		await clearHover();
	}
	await page.evaluate("document.activeElement?.blur()");
	for (let press = 0; press < 12; press++) {
		await page.key("Tab");
		if (
			await page.evaluate(
				'document.activeElement?.matches(".run-primary:focus-visible")',
			)
		) {
			await capture(page, output, entry, `${stem}-keyboard-focus.png`);
			return;
		}
	}
	throw new Error("Keyboard focus did not reach Run");
}

async function setFieldText(page, selector, text) {
	await page.evaluate(`(() => {
		const field = document.querySelector(${JSON.stringify(selector)});
		field.focus();
		field.select();
	})()`);
	await page.send("Input.insertText", { text });
	await page.evaluate(
		"new Promise(resolve => requestAnimationFrame(() => resolve()))",
	);
}

async function dialogFocus(page, kind) {
	const focusInside = () =>
		page.evaluate("window.__renderChecks.focusInside()");
	const results = [
		{ name: "Initial focus is inside the dialog", passed: await focusInside() },
	];
	for (const shift of [false, true]) {
		const escapedAt = [];
		// Start each direction from an enabled control inside the dialog.
		await page.evaluate("window.__renderChecks.resetDialogFocus()");
		for (let press = 1; press <= 15; press++) {
			await page.key("Tab", shift);
			if (!(await focusInside())) escapedAt.push(press);
		}
		results.push({
			name: shift ? "Shift+Tab stays inside" : "Tab stays inside",
			passed: escapedAt.length === 0,
			escapedAt,
		});
	}
	await page.evaluate("window.__renderChecks.resetDialogFocus()");
	results.push({
		name: "Background Run cannot take focus",
		passed: await page.evaluate("window.__renderChecks.backgroundInert()"),
	});
	await page.key("Escape");
	await page.evaluate(
		"new Promise(resolve => requestAnimationFrame(() => resolve()))",
	);
	results.push(
		...(await page.evaluate(
			`window.__renderChecks.dialogClosed(${JSON.stringify(kind)})`,
		)),
	);
	return results;
}

async function archiveExportFocus(page) {
	await page.evaluate("window.__renderScenario.openDialog()");
	const start = await page.evaluate(`(() => {
			const start = window.__renderIntents.length;
			const button = document.querySelector("dialog[open] button[type=submit]:enabled");
			if (!button) throw new Error("Archive Export is unavailable");
			button.click();
			return start;
		})()`);
	await page.evaluate(
		"new Promise(resolve => requestAnimationFrame(() => resolve()))",
	);
	const intents = await page.evaluate(
		`window.__renderIntents.slice(${start}).map(({ type }) => type)`,
	);
	const before = await page.evaluate(
		"window.__renderChecks.archiveExportFocus(false)",
	);
	await page.evaluate("window.__renderScenario.disableArchive()");
	const after = await page.evaluate(
		"window.__renderChecks.archiveExportFocus(true)",
	);
	return [
		{
			name: "Export records only a submit intent",
			passed: intents.length === 1 && intents[0] === "SubmitArchiveDialog",
			intents,
		},
		before,
		after,
	];
}

async function archiveDisabledFocus(page) {
	await page.evaluate("window.__renderScenario.openDialog()");
	await page.evaluate(`(() => {
		const button = document.querySelector("dialog[open] button[type=submit]:enabled");
		if (!button) throw new Error("Archive Export is unavailable");
		button.focus();
	})()`);
	await page.evaluate("window.__renderScenario.disableArchive()");
	// The browser moves focus off a disabled control when it next renders.
	await page.evaluate(
		"new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))",
	);
	const finding = await page.evaluate(
		"window.__renderChecks.archiveExportDisabledFocus()",
	);
	await page.key("Escape");
	await page.evaluate("window.__renderScenario.enableArchive()");
	return [finding];
}

async function capture(page, output, entry, filename) {
	const { data } = await page.send("Page.captureScreenshot", {
		format: "png",
		captureBeyondViewport: false,
	});
	const png = Buffer.from(data, "base64");
	if (
		png.readUInt32BE(16) !== entry.width ||
		png.readUInt32BE(20) !== entry.height
	)
		throw new Error(`Unexpected screenshot dimensions for ${filename}`);
	await writeFile(resolve(output, filename), png);
	entry.screenshots.push(filename);
}

async function render(page, url, output, report, deadline) {
	await page.navigate(url);
	const names = await page.evaluate("window.__renderScenario.names");
	for (const [width, height] of viewports) {
		const extra = extraRenders.find(
			(render) => render.width === width && render.height === height,
		);
		await page.send("Emulation.setDeviceMetricsOverride", {
			width,
			height,
			deviceScaleFactor: 1,
			mobile: false,
		});
		for (const scenario of extra ? [extra.scenario] : names) {
			await page.navigate(`${url}?scenario=${encodeURIComponent(scenario)}`);
			const { steps, dialog } = await page.evaluate(
				"({ steps: window.__renderScenario.steps, dialog: window.__renderScenario.dialog })",
			);
			for (const [index, step] of steps.entries()) {
				const entry = {
					scenario,
					step,
					width,
					height,
					screenshots: [],
					checks: [],
				};
				report.renders.push(entry);
				const record = (key, findings) =>
					entry.checks.push(checkRecord(checkGroups[key], findings));
				const reportCheck = async (key, measure) => {
					try {
						record(key, await measure());
					} catch (error) {
						deadline.throwIfAborted();
						record(key, [
							{
								name: "Check could not complete",
								passed: false,
								detail: error.message,
							},
						]);
					}
				};
				const shortNotice = scenario === "run-notice" && height === 520;
				const narrow = width === 768;
				const runArea =
					shortNotice ||
					[
						"full-activity",
						"two-activity-entries",
						"run-sequence",
						"combined-workspace",
						"expanded-results",
					].includes(scenario);
				try {
					await page.evaluate(
						index
							? "window.__renderScenario.advance()"
							: "window.__renderScenario.ready()",
					);
				} catch (error) {
					deadline.throwIfAborted();
					if (!runArea) throw error;
					record("runArea", [
						{
							name: "Expected replay step rendered",
							passed: false,
							detail: error.message,
						},
					]);
					break;
				}
				const call = (check) =>
					page.evaluate(`window.__renderChecks.${check}()`);
				const stem = `${scenario}${steps.length > 1 ? `-${step}` : ""}-${width}x${height}`;
				await capture(page, output, entry, `${stem}.png`);
				if (runArea)
					await reportCheck("runArea", () =>
						shortNotice
							? call("collapsedRunNotice")
							: narrow
								? call("narrowRunArea")
								: page.evaluate(
										`window.__renderChecks.runArea(${step !== "idle"})`,
									),
					);
				if (scenario === "long-article")
					await reportCheck("metadata", () => call("metadata"));
				if (scenario === "unbroken-article")
					await reportCheck("metadata", () => call("unbrokenText"));
				if (
					!narrow &&
					(scenario === "combined-workspace" ||
						scenario === "idle-scored-undated")
				)
					await reportCheck("scopeControls", () =>
						page.evaluate(
							`window.__renderChecks.scopeControls(${scenario === "combined-workspace"})`,
						),
					);
				await reportCheck("textContrast", () => contrastStates(page));
				if (scenario === "long-article") {
					await reportCheck("metadata", async () => {
						const toggle = await page.evaluate(
							'document.querySelector(".tag-toggle")',
							false,
						);
						await page.send("Runtime.callFunctionOn", {
							objectId: toggle,
							functionDeclaration:
								"function () { this.focus({ preventScroll: true }); }",
						});
						await page.key("Enter");
						await page.evaluate(
							"new Promise(resolve => requestAnimationFrame(() => resolve()))",
						);
						const passed = await page.send("Runtime.callFunctionOn", {
							objectId: toggle,
							functionDeclaration: `function () {
								return document.activeElement === this &&
									this.getAttribute("aria-expanded") === "true" &&
									this.textContent === "Show fewer" &&
									document.querySelectorAll(".annotation-band .pill").length === 12;
							}`,
							returnByValue: true,
						});
						await capture(page, output, entry, `${stem}-tags-expanded.png`);
						await page.key("Enter");
						await page.send("Runtime.releaseObjectGroup", {
							objectGroup: "render",
						});
						return [
							{
								name: "Enter expands all 12 tags and keeps focus on Show fewer",
								passed: passed.result.value === true,
							},
						];
					});
				}
				if (scenario === "combined-workspace" && !narrow) {
					await reportCheck("scopeControls", () => call("listAnchoring"));
					await reportCheck("scopeControls", async () => {
						await page.evaluate(`(() => {
							const rows = document.querySelectorAll(".job-list-scroll .job-row");
							rows[rows.length - 2].focus({ preventScroll: true });
							document.querySelector(".job-list-scroll").scrollTop = 0;
						})()`);
						await page.key("Tab");
						const findings = await call("focusedLastRow");
						await capture(page, output, entry, `${stem}-list-end.png`);
						await page.evaluate(`(() => {
							document.activeElement?.blur();
							document.querySelector(".job-list-scroll").scrollTop = 0;
						})()`);
						return findings;
					});
				}
				if (scenario === "idle-scored-undated")
					await captureRunStates(
						page,
						output,
						entry,
						`run-button-${width}x${height}`,
					);
				if (scenario === "long-article" || scenario === "combined-workspace") {
					await page.send("Emulation.setEmulatedMedia", {
						features: [{ name: "forced-colors", value: "active" }],
					});
					try {
						await reportCheck("textContrast", () => call("forcedColors"));
						const clearFocus = await forceStates(page, [
							[".job-row[aria-pressed=true]", ["focus", "focus-visible"]],
						]);
						try {
							await reportCheck("textContrast", () =>
								call("forcedColorsFocus"),
							);
							await capture(page, output, entry, `${stem}-forced-colors.png`);
						} finally {
							await clearFocus();
						}
					} finally {
						await page.send("Emulation.setEmulatedMedia", { features: [] });
					}
				}
				if (dialog) {
					await page.send("Emulation.setEmulatedMedia", {
						features: [{ name: "forced-colors", value: "active" }],
					});
					try {
						await reportCheck("dialogFocus", () => call("forcedColorsDialog"));
						await capture(page, output, entry, `${stem}-forced-colors.png`);
					} finally {
						await page.send("Emulation.setEmulatedMedia", { features: [] });
					}
				}
				if (scenario === "archive-one-of-two-excluded") {
					await call("showFullArchive");
					await reportCheck("textContrast", () => contrastStates(page));
					await capture(page, output, entry, `${stem}-full-export.png`);
					const field = ".modal-field input";
					const previousName = await page.evaluate(
						`document.querySelector(${JSON.stringify(field)}).value`,
					);
					await setFieldText(page, field, "invalid/name");
					await reportCheck("textContrast", async () => {
						if (
							!(await page.evaluate(
								'!!document.querySelector(".modal-field input[aria-invalid=true]")',
							))
						)
							throw new Error("Invalid Archive filename state did not render");
						return contrastStates(page);
					});
					await setFieldText(page, field, previousName);
				}
				if (dialog)
					await reportCheck("dialogFocus", () => dialogFocus(page, dialog));
				if (dialog === "archive") {
					await reportCheck("dialogFocus", () => archiveDisabledFocus(page));
					await reportCheck("dialogFocus", () => archiveExportFocus(page));
				}
				if (scenario === "add-urls") {
					await page.navigate(`${url}?scenario=add-urls`);
					await page.evaluate("window.__renderScenario.ready()");
					await setFieldText(
						page,
						".modal-field textarea",
						"https://review.invalid/article",
					);
					await reportCheck("textContrast", async () => {
						if (
							!(await page.evaluate(
								'!!document.querySelector(".modal-actions button[type=submit]:enabled")',
							))
						)
							throw new Error("Enabled Add button state did not render");
						return contrastStates(page);
					});
				}
			}
		}
	}
}

async function main() {
	const { values } = parseArgs({ options: { out: { type: "string" } } });
	const output = outputDirectory(values.out);
	await makeLocalFolder(output);
	const interrupt = new AbortController();
	const signals = ["SIGINT", "SIGTERM"];
	const onSignal = (signal) =>
		interrupt.abort(new Error(`Render interrupted by ${signal}`));
	for (const signal of signals) process.on(signal, onSignal);
	const deadline = AbortSignal.any([
		AbortSignal.timeout(55_000),
		interrupt.signal,
	]);
	const report = {
		viewports,
		checkGroups: Object.values(checkGroups),
		renders: [],
		error: null,
	};
	let server;
	let edge;
	let cdp;
	let profile;
	try {
		const executable = await browserExecutable();
		await makeLocalFolder(site);
		await build(deadline);
		server = renderServer();
		server.listen(0, "127.0.0.1");
		await once(server, "listening", { signal: deadline });
		const url = `http://127.0.0.1:${server.address().port}/render.html`;
		await makeLocalFolder(profiles);
		profile = await mkdtemp(resolve(profiles, "edge-"));
		deadline.throwIfAborted();
		edge = startEdge(executable, profile);
		cdp = connect(await until(edge.endpoint, deadline), deadline);
		await cdp.ready();
		await render(
			await createPage(cdp, deadline),
			url,
			output,
			report,
			deadline,
		);
		const missing = missingEnforcedGroups(report.checkGroups, report.renders);
		if (missing.length)
			throw new Error(`Enforced groups did not run: ${missing.join(", ")}`);
		if (
			report.renders.some(({ checks }) =>
				checks.some(({ enforced, passed }) => enforced && !passed),
			)
		)
			process.exitCode = 1;
	} catch (error) {
		report.error = String(error);
		process.exitCode = 1;
	} finally {
		try {
			await stopEdge(edge, cdp);
			if (profile) await removeProfile(profile);
		} catch (error) {
			report.error = [report.error, String(error)].filter(Boolean).join("\n");
			process.exitCode = 1;
		} finally {
			server?.close();
			server?.closeAllConnections();
			for (const signal of signals) process.off(signal, onSignal);
		}
	}
	await writeFile(
		resolve(output, "report.json"),
		`${JSON.stringify(report, null, 2)}\n`,
	);
	if (report.error) console.error(report.error);
	console.log(
		`Rendered ${report.renders.length} steps. Report: ${resolve(output, "report.json")}`,
	);
}

if (process.argv[1] && resolve(process.argv[1]) === script) {
	main().catch((error) => {
		console.error(error.message);
		process.exitCode = 1;
	});
}
