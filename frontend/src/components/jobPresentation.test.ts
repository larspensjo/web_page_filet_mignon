import { expect, it } from "vitest";
import { priorityClass } from "./jobPresentation";

it("gives P5 a distinct fill, P4 a ring and P1 through P3 the neutral badge", () => {
	expect([1, 2, 3, 4, 5].map(priorityClass)).toEqual([
		"priority-normal",
		"priority-normal",
		"priority-normal",
		"priority-high",
		"priority-top",
	]);
});
