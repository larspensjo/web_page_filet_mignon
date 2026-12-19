import type { JobResultKind, SelectedJobVisibility } from "../ipc/types";

const DATE_TIME_OPTIONS: Intl.DateTimeFormatOptions = {
	dateStyle: "medium",
	timeStyle: "short",
};
const LOCAL_DATE_TIME = new Intl.DateTimeFormat("en-GB", DATE_TIME_OPTIONS);

export function jobTitle(job: {
	summary_title: string | null;
	url: string;
}): string {
	return job.summary_title ?? job.url;
}

export function priorityClass(priority: number): string {
	return priority >= 4 ? "priority-high" : "priority-normal";
}

export function isFailureOutcome(
	outcome: JobResultKind,
): outcome is Extract<JobResultKind, { Failed: { reason: string } }> {
	return typeof outcome !== "string";
}

export function retryOutcomeMarker(outcome: JobResultKind | null) {
	if (outcome === "Cancelled") return "Stopped";
	if (outcome === "Deferred") return "Held";
	return null;
}

export function formatLocalDateTime(
	timestamp: string,
	timeZone?: string,
): string {
	const value = new Date(timestamp);
	if (Number.isNaN(value.getTime())) return timestamp;
	const formatter = timeZone
		? new Intl.DateTimeFormat("en-GB", { ...DATE_TIME_OPTIONS, timeZone })
		: LOCAL_DATE_TIME;
	return formatter.format(value);
}

export function visibilityExplanation(
	visibility: SelectedJobVisibility,
): string {
	switch (visibility) {
		case "Visible":
			return "Selected job is visible in this list.";
		case "OutsideScope":
			return "Selected job is outside this list's scope.";
		case "QueryMismatch":
			return "Selected job does not match this search.";
		case "Capped":
			return "Selected job is outside the displayed row limit.";
	}
}

export function formatCompactTokens(tokens: number): string {
	if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(1)}M`;
	if (tokens >= 1_000) return `${Math.round(tokens / 1_000)}k`;
	return String(tokens);
}
