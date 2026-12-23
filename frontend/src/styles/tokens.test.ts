import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { contrastRatio, type Rgb } from "./contrast";
import { contrastPairs } from "./contrastPairs";
import { designHex, designTokens } from "./tokenValues";

const spec = readFileSync("../docs/visual_design/VisualDesignSpec.md", "utf8");
const css = readFileSync("src/styles/tokens.css", "utf8");
const tokens = Object.fromEntries(
	[...css.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)].map(
		([, name, value]) => [name, value.trim().toLowerCase()],
	),
);

function rgb(hex: string): Rgb {
	return [1, 3, 5].map(
		(index) => Number.parseInt(hex.slice(index, index + 2), 16) / 255,
	) as unknown as Rgb;
}

describe("visual design tokens", () => {
	it("maps every custom property to its documented value", () => {
		expect(Object.keys(tokens).sort()).toEqual(
			Object.keys(designTokens).sort(),
		);
		for (const [name, value] of Object.entries(designTokens))
			expect(tokens[name], name).toBe(value.toLowerCase());
		const documentedColors = Object.fromEntries(
			[...spec.matchAll(/^\| ([\w ]+) \| `(#[\da-f]{6})` \|/gm)].map(
				([, name, hex]) => [
					`--${name.toLowerCase().replaceAll(" ", "-")}`,
					hex,
				],
			),
		);
		expect(documentedColors).toEqual(designHex);
	});

	it("meets the minimum for every documented contrast pair", () => {
		const workspace = readFileSync("src/styles/workspace.css", "utf8");
		// Read the actual declaration so switching a pending label to the
		// disabled token fails the gate even when the palette is unchanged.
		const mutedRule = workspace.match(
			/\.stage-row--muted \.stage-name,[^{]+\{([^}]+)\}/,
		);
		const mutedColor = mutedRule?.[1].match(/color:\s*var\((--[\w-]+)\)/)?.[1];
		expect(mutedColor).toBeDefined();
		for (const label of ["name", "status", "count"])
			expect(mutedRule?.[0]).toContain(`.stage-row--muted .stage-${label}`);
		expect(
			contrastRatio(rgb(tokens[mutedColor ?? ""]), rgb(tokens["--surface"])),
			"Pending stage text / Surface",
		).toBeGreaterThanOrEqual(4.5);

		const documentedRows = spec
			.split("\n")
			.filter((line) => line.startsWith("| `--"))
			.map((line) => line.trim());
		const expectedRows = contrastPairs.map(
			([foreground, background, minimum, where]) => {
				const ratio = contrastRatio(
					rgb(tokens[foreground]),
					rgb(tokens[background]),
				);
				if (minimum !== null)
					expect(
						ratio,
						`${foreground} / ${background}: ${where}`,
					).toBeGreaterThanOrEqual(minimum);
				return `| \`${foreground}\` | \`${background}\` | ${(minimum ?? "Decorative") || "Exempt"} | ${ratio.toFixed(2)}:1 | ${where} |`;
			},
		);
		expect(documentedRows).toEqual(expectedRows);
	});

	it("keeps the Run warning detail readable on Surface", () => {
		const workspace = readFileSync("src/styles/workspace.css", "utf8");
		const warningColor = workspace.match(
			/\.run-notice-detail--warning\s*\{\s*color:\s*var\((--[\w-]+)\)/,
		)?.[1];
		expect(warningColor).toBeDefined();
		expect(
			contrastRatio(rgb(tokens[warningColor ?? ""]), rgb(tokens["--surface"])),
			"Stopped-early and source-failure warning details / Surface",
		).toBeGreaterThanOrEqual(4.5);
	});

	it("reserves Text Disabled for disabled controls", () => {
		for (const [foreground, , minimum] of contrastPairs) {
			expect(foreground === "--text-disabled").toBe(minimum === 0);
		}
		const usage = ["base.css", "chrome.css", "workspace.css"].flatMap((file) =>
			[
				...readFileSync(`src/styles/${file}`, "utf8").matchAll(
					/([^{}]+)\{[^{}]*var\(--text-disabled\)[^{}]*\}/g,
				),
			].map(([, selector]) => selector.trim()),
		);
		expect(usage).toEqual([
			"button:disabled",
			".modal-check input:disabled + span",
		]);
	});
});
