// @vitest-environment node
import { expect, it } from "vitest";
import { checkRecord, missingEnforcedGroups } from "./render-ui.mjs";

it("records an empty check as a failure even in report-only mode", () => {
	expect(checkRecord({ name: "contrast", enforced: false }, [])).toEqual({
		name: "contrast",
		enforced: false,
		passed: false,
		findings: [{ name: "Check returned no findings", passed: false }],
	});
});

it("requires every enforced group to have a record", () => {
	const groups = [
		{ name: "present", enforced: true },
		{ name: "missing", enforced: true },
		{ name: "report only", enforced: false },
	];
	const renders = [
		{
			checks: [checkRecord(groups[0], [{ name: "measured", passed: true }])],
		},
	];
	expect(missingEnforcedGroups(groups, renders)).toEqual(["missing"]);
});
