import { useId, useLayoutEffect, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { type BodyState, useBody } from "../ipc/body";
import { dispatchIntent } from "../ipc/intent";
import type {
	BodyRef,
	SelectedJobView,
	SignalCandidateRow,
} from "../ipc/types";
import {
	formatLocalDateTime,
	jobTitle,
	priorityClass,
	retryOutcomeMarker,
	visibilityExplanation,
	waitingScoreLabel,
} from "./jobPresentation";

type ReadingPaneProps = {
	selected: SelectedJobView | null | undefined;
	summary: BodyRef | null | undefined;
	aiUnavailableMessage?: string | null;
	/** The selected article's scoring row, when available. */
	candidate: SignalCandidateRow | null;
	onToggleExclusion: (signalKey: string) => void;
};

function BodyContent({
	state,
	selected,
	aiUnavailableMessage,
}: {
	aiUnavailableMessage?: string | null;
	state: BodyState;
	selected: SelectedJobView;
}) {
	if (state.kind === "unavailable")
		return (
			<p className="empty-state">
				{aiUnavailableMessage ?? "Not summarized under the current settings."}
			</p>
		);
	if (state.kind === "loading")
		return <p className="empty-state">Loading article…</p>;
	if (state.kind === "changed")
		return <p className="empty-state">Article content changed; refreshing…</p>;
	if (state.kind === "error")
		return <p className="empty-state">Article content is unavailable.</p>;
	return <MarkdownBody selected={selected} text={state.text} />;
}

function MarkdownBody({
	text,
	selected,
}: {
	text: string;
	selected: SelectedJobView;
}) {
	return (
		<div className="markdown-body">
			<ReactMarkdown
				components={{
					a: ({ children, href }) => {
						const link = selected.links.find(
							(candidate) => candidate.url === href,
						);
						if (!link)
							return (
								<span className="unavailable-link">
									{children} (link unavailable)
								</span>
							);
						return (
							<button
								className="markdown-link"
								type="button"
								onClick={() =>
									void dispatchIntent({
										type: "OpenExtractedLink",
										payload: {
											job_id: selected.job_id,
											link_index: link.index,
										},
									})
								}
							>
								{children}
							</button>
						);
					},
					img: ({ alt }) => {
						const label = alt?.trim() || "Image unavailable";
						return (
							<span className="unavailable-image">
								{label}
								{label.toLowerCase() !== "image unavailable" &&
									" (image unavailable)"}
							</span>
						);
					},
				}}
				remarkPlugins={[remarkGfm]}
				skipHtml
			>
				{text}
			</ReactMarkdown>
		</div>
	);
}

function AnnotationBand({ selected }: { selected: SelectedJobView }) {
	const extraTagsId = useId();
	const [expanded, setExpanded] = useState(false);
	const annotation = selected.triage_annotation;
	if (!annotation) return null;
	const extraTags = annotation.tags.slice(3);
	return (
		<div className="annotation-band">
			<span className={`priority-badge ${priorityClass(annotation.priority)}`}>
				P{annotation.priority}
			</span>
			<span className="category-label">{annotation.category}</span>
			{annotation.tags.slice(0, 3).map((tag) => (
				<span className="pill" key={tag}>
					{tag}
				</span>
			))}
			{extraTags.length > 0 && (
				<>
					<span
						className="annotation-extra"
						id={extraTagsId}
						hidden={!expanded}
					>
						{expanded &&
							extraTags.map((tag) => (
								<span className="pill" key={tag}>
									{tag}
								</span>
							))}
					</span>
					<button
						className="ghost-button tag-toggle"
						type="button"
						aria-expanded={expanded}
						aria-controls={extraTagsId}
						onClick={() => setExpanded(!expanded)}
					>
						{expanded ? "Show fewer" : `+${extraTags.length} more`}
					</button>
				</>
			)}
		</div>
	);
}

function ExclusionToggle({
	candidate,
	onToggle,
}: {
	candidate: SignalCandidateRow;
	onToggle: (signalKey: string) => void;
}) {
	const excluded = candidate.outcome === "Excluded";
	return (
		<>
			{excluded && <span className="pill">Left out of next brief</span>}
			<button
				className={
					excluded
						? "exclusion-toggle exclusion-toggle--left-out"
						: "exclusion-toggle"
				}
				type="button"
				aria-describedby={excluded ? "exclusion-note" : undefined}
				onClick={() => onToggle(candidate.signal_key)}
			>
				{excluded ? "Put back" : "Leave out of next brief"}
			</button>
			{excluded && (
				<p className="selection-visibility" id="exclusion-note">
					Lasts until the checkpoint moves: when a morning archive is published,
					a desktop export moves it, or you change it by hand. A related story
					can still be picked instead.
				</p>
			)}
		</>
	);
}

function scoringStatus(candidate: SignalCandidateRow | null): string | null {
	const state = candidate?.state_label;
	if (!state || state === "Scored") return null;
	if (state === "Scoring") return "Scoring…";
	if ("Waiting" in state)
		return `${waitingScoreLabel(state.Waiting.retries_next_run)}. Last attempt: ${state.Waiting.reason}`;
	return `Scoring failed: ${state.Failed.reason}`;
}

export function ReadingPane({
	selected,
	summary,
	aiUnavailableMessage,
	candidate,
	onToggleExclusion,
}: ReadingPaneProps) {
	const summaryBody = useBody(summary);
	const paneRef = useRef<HTMLElement>(null);
	const jobId = selected?.job_id;
	// biome-ignore lint/correctness/useExhaustiveDependencies: A newly selected article starts at the top.
	useLayoutEffect(() => {
		if (paneRef.current) paneRef.current.scrollTop = 0;
	}, [jobId]);
	if (!selected)
		return (
			<section className="reading-pane" aria-label="Reading pane">
				<p className="empty-state">Select an article to read its summary.</p>
			</section>
		);

	const sourceDomain = domain(selected.url);
	const retryMarker = retryOutcomeMarker(selected.outcome);
	const scoreStatus = scoringStatus(candidate);
	const exclusion =
		candidate?.state_label === "Scored" && candidate.signal_key
			? candidate
			: null;
	return (
		<section
			className="reading-pane"
			aria-labelledby="reading-title"
			ref={paneRef}
		>
			<header className="document-header">
				<h2 id="reading-title">{jobTitle(selected)}</h2>
				<div className="document-meta">
					<button
						className="source-link"
						type="button"
						aria-label={`Open ${sourceDomain} in browser`}
						onClick={() =>
							void dispatchIntent({ type: "OpenSelectedInBrowser" })
						}
					>
						{sourceDomain}
					</button>
					{selected.fetched_utc && (
						<time
							className="document-meta-item"
							dateTime={selected.fetched_utc}
						>
							{formatLocalDateTime(selected.fetched_utc)}
						</time>
					)}
					{selected.tokens !== null && (
						<span className="document-meta-item">{selected.tokens} tokens</span>
					)}
				</div>
				{(retryMarker || exclusion) && (
					<div className="document-actions">
						{retryMarker && <span className="retry-marker">{retryMarker}</span>}
						{exclusion && (
							<ExclusionToggle
								candidate={exclusion}
								onToggle={onToggleExclusion}
							/>
						)}
					</div>
				)}
				{selected.list_visibility !== "Visible" && (
					<p className="selection-visibility">
						{visibilityExplanation(selected.list_visibility)}
					</p>
				)}
			</header>
			{scoreStatus && <p className="selection-visibility">{scoreStatus}</p>}
			<AnnotationBand key={selected.job_id} selected={selected} />
			<div className="reading-body">
				<BodyContent
					selected={selected}
					state={summaryBody}
					aiUnavailableMessage={aiUnavailableMessage}
				/>
			</div>
		</section>
	);
}

function domain(url: string): string {
	try {
		return new URL(url).hostname;
	} catch {
		return url;
	}
}
