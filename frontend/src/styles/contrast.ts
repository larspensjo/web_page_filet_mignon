export type Rgb = readonly [number, number, number];

function luminance(color: Rgb) {
	const linear = (channel: number) =>
		channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
	return (
		0.2126 * linear(color[0]) +
		0.7152 * linear(color[1]) +
		0.0722 * linear(color[2])
	);
}

/** WCAG contrast ratio for two opaque sRGB colors with channels in [0, 1]. */
export function contrastRatio(first: Rgb, second: Rgb): number {
	const a = luminance(first);
	const b = luminance(second);
	return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}
