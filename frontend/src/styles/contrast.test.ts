import { expect, it } from "vitest";
import { contrastRatio, type Rgb } from "./contrast";

function rgb(hex: string): Rgb {
	return [1, 3, 5].map(
		(index) => Number.parseInt(hex.slice(index, index + 2), 16) / 255,
	) as unknown as Rgb;
}

it("contrast ratio reproduces the review", () => {
	const pairs = [
		["#faf9f5", "#c96442", "3.70"],
		["#141413", "#c96442", "4.73"],
		["#c96442", "#30302e", "3.39"],
		["#87867f", "#3d3d3a", "2.98"],
		["#b53333", "#3d3d3a", "1.81"],
		["#5e5d59", "#141413", "2.80"],
		["#6b6a64", "#30302e", "2.44"],
		["#5e5d59", "#1e1e1c", "2.53"],
	];
	for (const [first, second, ratio] of pairs) {
		expect(
			contrastRatio(rgb(first), rgb(second)).toFixed(2),
			`${first} / ${second}`,
		).toBe(ratio);
		expect(contrastRatio(rgb(second), rgb(first)).toFixed(2)).toBe(ratio);
	}
	expect(contrastRatio([0, 0, 0], [1, 1, 1])).toBe(21);
	expect(contrastRatio([1, 1, 1], [1, 1, 1])).toBe(1);
});
