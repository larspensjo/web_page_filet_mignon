import {
	type ChangeEvent,
	type FocusEvent,
	type RefObject,
	useId,
	useLayoutEffect,
	useRef,
} from "react";
import type {
	DesktopJobListView,
	JobListMode,
	JobListRowView,
	SignalCandidateRow,
} from "../ipc/types";
import {
	articleCountFormat,
	formatLocalDateTime,
	isFailureOutcome,
	jobTitle,
	priorityClass,
	retryOutcomeMarker,
	waitingScoreLabel,
} from "./jobPresentation";

type JobListProps = {
	paneRef: RefObject<HTMLElement | null>;
	list: DesktopJobListView | undefined;
	candidates: SignalCandidateRow[];
	searchText: string;
	searchInputRef: RefObject<HTMLInputElement | null>;
	onSearchChange: (text: string) => void;
	onClearSearch: () => void;
	onChangeMode: (mode: JobListMode) => void;
	onSelectJob: (jobId: number) => void;
	jobCount: number | undefined;
};

function JobRowMetadata({ job }: { job: JobListRowView }) {
	const failed = job.outcome ? isFailureOutcome(job.outcome) : false;
	const retryMarker = retryOutcomeMarker(job.outcome);
	if (!job.fetched_utc && !failed && !retryMarker) return null;

	return (
		<div className="row-metadata job-row-metadata">
			{job.fetched_utc && (
				<span className="fetched-time">
					{formatLocalDateTime(job.fetched_utc)}
				</span>
			)}
			{failed && <span className="pill failure-marker">Failed</span>}
			{retryMarker && <span className="retry-marker">{retryMarker}</span>}
		</div>
	);
}

function JobRow({
	job,
	selected,
	onSelect,
}: {
	job: JobListRowView;
	selected: boolean;
	onSelect: () => void;
}) {
	const annotation = job.triage_annotation;
	return (
		<li className="job-list-item">
			<button
				className="job-row"
				type="button"
				aria-pressed={selected}
				onFocus={revealFocusedRow}
				onClick={onSelect}
			>
				{annotation ? (
					<span
						className={`priority-badge ${priorityClass(annotation.priority)}`}
					>
						P{annotation.priority}
					</span>
				) : (
					<span className="priority-placeholder" aria-hidden="true" />
				)}
				<span className="row-content">
					<span className="row-title">{jobTitle(job)}</span>
					<JobRowMetadata job={job} />
				</span>
			</button>
		</li>
	);
}

function CandidateRow({
	candidate,
	selected,
	onSelect,
}: {
	candidate: SignalCandidateRow;
	selected: boolean;
	onSelect: () => void;
}) {
	const extraThemesId = useId();
	const state = candidate.state_label;
	const scored = state === "Scored";
	const visibleThemes = candidate.themes.slice(0, 3);
	const extraThemes = candidate.themes.length - visibleThemes.length;
	const failed = typeof state === "object" && "Failed" in state;
	const retriesNextRun =
		typeof state === "object" &&
		"Waiting" in state &&
		state.Waiting.retries_next_run;
	const title = candidate.gist_truncated || candidate.url;
	const band = candidate.score_band.toLowerCase();
	const tier = candidate.source_tier.replace("Tier", "");
	const outcome = candidate.outcome;
	const scoredOutcome =
		outcome === "Selected"
			? ", selected"
			: outcome === "Excluded"
				? ", left out of next brief"
				: outcome === "BelowThreshold"
					? ", below threshold"
					: outcome === null
						? ""
						: ", deduplicated";
	const status =
		state === "Scoring"
			? "Scoring…"
			: failed
				? "Scoring failed"
				: waitingScoreLabel(retriesNextRun);
	const accessibleState = scored
		? `score ${candidate.score}, ${band}, tier ${tier}${scoredOutcome}`
		: state === "Scoring"
			? "scoring"
			: failed
				? "scoring failed"
				: retriesNextRun
					? "not scored yet, retries next run"
					: "not scored";

	return (
		<li className="job-list-item">
			<button
				className="job-row"
				type="button"
				aria-label={`${title}, ${accessibleState}`}
				aria-describedby={scored && extraThemes > 0 ? extraThemesId : undefined}
				aria-pressed={selected}
				onFocus={revealFocusedRow}
				onClick={onSelect}
			>
				{scored ? (
					<span className="priority-badge priority-normal">
						{candidate.score}
					</span>
				) : (
					<span className="priority-placeholder" aria-hidden="true" />
				)}
				<span className="row-content">
					{scored && (
						<span className="category-label">{candidate.source_tier}</span>
					)}
					<span className="row-title">{title}</span>
					<span className="row-metadata">
						{scored ? (
							<>
								{outcome === "Excluded" && (
									<span className="pill excluded-marker">Left out</span>
								)}
								<span className="pill">{candidate.score_band}</span>
								{visibleThemes.map((theme) => (
									<span className="pill candidate-theme" key={theme}>
										{theme}
									</span>
								))}
								{extraThemes > 0 && (
									<span className="pill candidate-theme-overflow">
										<span aria-hidden="true">+{extraThemes}</span>
										<span className="visually-hidden" id={extraThemesId}>
											{extraThemes} more themes
										</span>
									</span>
								)}
							</>
						) : (
							<span className={failed ? "pill failure-marker" : "retry-marker"}>
								{status}
							</span>
						)}
					</span>
				</span>
			</button>
		</li>
	);
}

function emptyMessage(
	list: DesktopJobListView | undefined,
	jobCount: number | undefined,
	mode: JobListMode,
) {
	if (!list) return "Loading articles…";
	if (jobCount === 0) return "No articles yet.";
	if (list.query) return "No matches.";
	switch (mode) {
		case "SinceCheckpoint":
			return "Nothing since the checkpoint.";
		case "Last24Hours":
			return "Nothing fetched in the last 24 hours.";
		case "Results":
			return "No result candidates.";
		default: {
			const exhaustiveMode: never = mode;
			return exhaustiveMode;
		}
	}
}

function revealFocusedRow({
	currentTarget: row,
}: FocusEvent<HTMLButtonElement>) {
	if (row.matches(":focus-visible")) revealRow(row);
}

function revealRow(row: HTMLElement) {
	const scroll = row.closest<HTMLElement>(".job-list-scroll");
	if (!scroll) return;
	const { top, bottom } = row.getBoundingClientRect();
	const scrollTop = scroll.getBoundingClientRect().top + scroll.clientTop;
	const scrollBottom = scrollTop + scroll.clientHeight;
	if (top < scrollTop) scroll.scrollTop += top - scrollTop;
	else if (bottom > scrollBottom) scroll.scrollTop += bottom - scrollBottom;
}

export function focusJobList(pane: HTMLElement) {
	const selected = pane.querySelector<HTMLElement>(
		".job-row[aria-pressed=true]",
	);
	const target = selected ?? pane.querySelector<HTMLElement>("#jobs-title");
	target?.focus({ preventScroll: true });
	if (selected) revealRow(selected);
}

export function JobList({
	paneRef,
	list,
	candidates,
	searchText,
	searchInputRef,
	onSearchChange,
	onClearSearch,
	onChangeMode,
	onSelectJob,
	jobCount,
}: JobListProps) {
	const mode = list?.mode ?? "SinceCheckpoint";
	const query = mode === "Results" ? "" : list?.query;
	const selectedJobId = list?.selected_job?.job_id;
	const scrollRef = useRef<HTMLDivElement>(null);
	// biome-ignore lint/correctness/useExhaustiveDependencies: A new scope or applied query resets list scroll.
	useLayoutEffect(() => {
		if (scrollRef.current) scrollRef.current.scrollTop = 0;
	}, [mode, query]);
	const onChange = (event: ChangeEvent<HTMLInputElement>) =>
		onSearchChange(event.target.value);
	return (
		<section className="job-pane" aria-labelledby="jobs-title" ref={paneRef}>
			<div className="job-list-heading">
				<div className="pane-heading">
					<h2 id="jobs-title" tabIndex={-1}>
						Articles
					</h2>
					{list && (
						<p className="list-hint">
							{articleCountFormat.format(
								mode === "Results" ? candidates.length : list.scoped_count,
							)}{" "}
							in this list
						</p>
					)}
				</div>
				<fieldset className="mode-selector">
					<legend className="visually-hidden">Article list</legend>
					<button
						type="button"
						aria-pressed={mode === "SinceCheckpoint"}
						onClick={() => onChangeMode("SinceCheckpoint")}
					>
						Since checkpoint
					</button>
					<button
						type="button"
						aria-pressed={mode === "Last24Hours"}
						onClick={() => onChangeMode("Last24Hours")}
					>
						Last 24h
					</button>
					<button
						type="button"
						aria-pressed={mode === "Results"}
						onClick={() => onChangeMode("Results")}
					>
						Results
					</button>
				</fieldset>
				{mode !== "Results" && (
					<div className="search-control">
						<input
							ref={searchInputRef}
							aria-label="Search articles"
							placeholder="Search articles"
							value={searchText}
							onChange={onChange}
						/>
						{searchText && (
							<button
								className="ghost-button"
								type="button"
								onClick={onClearSearch}
							>
								Clear
							</button>
						)}
					</div>
				)}
				{list?.truncated && (
					<p className="list-hint">
						Showing the newest {articleCountFormat.format(list.visible_count)}{" "}
						of {articleCountFormat.format(list.scoped_count)}.
					</p>
				)}
				{list && list.hidden_without_fetch_time > 0 && (
					<p className="list-hint">
						{articleCountFormat.format(list.hidden_without_fetch_time)}{" "}
						downloaded{" "}
						{list.hidden_without_fetch_time === 1
							? "article has"
							: "articles have"}{" "}
						no fetch date, so time-based lists leave{" "}
						{list.hidden_without_fetch_time === 1 ? "it" : "them"} out.
					</p>
				)}
			</div>
			<div className="job-list-scroll" ref={scrollRef}>
				{mode === "Results" ? (
					candidates.length === 0 ? (
						<p className="empty-state">No result candidates.</p>
					) : (
						<ul className="job-list">
							{candidates.map((candidate) => (
								<CandidateRow
									candidate={candidate}
									key={candidate.job_id}
									selected={candidate.job_id === selectedJobId}
									onSelect={() => onSelectJob(candidate.job_id)}
								/>
							))}
						</ul>
					)
				) : list === undefined || list.rows.length === 0 ? (
					<p className="empty-state">{emptyMessage(list, jobCount, mode)}</p>
				) : (
					<ul className="job-list">
						{list.rows.map((job) => (
							<JobRow
								job={job}
								key={job.job_id}
								selected={job.job_id === selectedJobId}
								onSelect={() => onSelectJob(job.job_id)}
							/>
						))}
					</ul>
				)}
			</div>
		</section>
	);
}
