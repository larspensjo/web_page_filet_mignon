import { useState } from "react";
import { dispatchIntent } from "../ipc/intent";
import type {
	ArchiveDialogRequest,
	ArchivePartialCoverageView,
	ArchiveTokenEstimates,
} from "../ipc/types";
import {
	articleCountFormat,
	formatArticleCount,
	formatCompactTokens,
	formatLocalDateTime,
} from "./jobPresentation";
import { type DialogDismiss, type DialogFocus, Modal } from "./Modal";

type ArchiveModalProps = {
	request: ArchiveDialogRequest;
	partialCoverage: ArchivePartialCoverageView | null | undefined;
	archiveEnabled: boolean;
	focus: DialogFocus;
	onClose: () => void;
};

const CONFIRMED_MORNING_START = (localStart: string) =>
	`Ticking the box does not change where the morning brief starts: its next archive starts at ${localStart} or later.`;
const FIRST_MORNING_ARCHIVE_START =
	"No morning archive has been made yet. The first one starts where the last processed archive ended, or at the checkpoint if there is none, so ticking the box below may move where it starts.";
const CHECKPOINT_EXCLUSIONS =
	'If you tick it, every "Left out of next brief" choice ends once the moved checkpoint is saved; without it they stay.';
const CHECKPOINT_LABEL =
	"Move the checkpoint: later desktop exports leave out everything before now.";

/** Mirrors core's `is_safe_archive_basename`; core still rejects on its own. */
export function isSafeArchiveBasename(name: string): boolean {
	if (!name || name === "." || name === "..") return false;
	if (/[/\\\0]/.test(name)) return false;
	return !/^[A-Za-z]:/.test(name);
}

function formatSince(sinceUtc: string): string {
	const since = new Date(sinceUtc);
	if (Number.isNaN(since.getTime())) return sinceUtc;
	const days = Math.max(
		0,
		Math.floor((Date.now() - since.getTime()) / 86_400_000),
	);
	return `${since.toISOString().slice(0, 10)} (${days} days ago)`;
}

function estimateLine(
	estimates: ArchiveTokenEstimates,
	count: number,
	mode: "full" | "summary",
): string {
	if (mode === "full")
		return `~${formatCompactTokens(estimates.full_tokens)} tokens (${formatArticleCount(count)})`;
	return `~${formatCompactTokens(estimates.summary_tokens)} tokens (${estimates.summary_coverage}/${count} with summaries)`;
}

function candidateNotice(request: ArchiveDialogRequest): {
	text: string;
	warning: boolean;
} {
	const count = request.signal_candidate_count;
	switch (request.signal_candidate_default) {
		case "OnAllSettled":
			return {
				text: `${articleCountFormat.format(count)} ${count === 1 ? "candidate" : "candidates"} selected (threshold + dedup)`,
				warning: false,
			};
		case "OffPartial":
			return {
				text: `Scoring in progress (${request.signal_candidate_scoring_done}/${request.signal_candidate_scoring_total}). Turn on to export only settled candidates (${count} selected).`,
				warning: true,
			};
		case "OffEmpty": {
			const excluded = request.signal_candidate_excluded_count;
			const scored = request.signal_candidate_scored_count;
			const failed = request.signal_candidate_failed_count;
			const fallback =
				request.article_count > 0
					? ` Exporting the full archive instead (${formatArticleCount(request.article_count)}).`
					: "";
			const reason =
				excluded > 0
					? `The scored selection is empty because you left out every article above the threshold (${articleCountFormat.format(excluded)}).`
					: scored > 0
						? `No scored article reached the threshold (${articleCountFormat.format(scored)} scored).`
						: failed > 0
							? `No article in this export has a score: scoring failed for ${articleCountFormat.format(failed)}.`
							: "No article in this export has a score.";
			return {
				text: `${reason}${fallback}`,
				warning: true,
			};
		}
		case "OffDisabled":
			return {
				text:
					request.article_count > 0
						? `No article has been scored yet. Exporting the full archive (${formatArticleCount(request.article_count)}).`
						: "No article has been scored yet.",
				warning: true,
			};
	}
}

function exclusionNotice(
	request: ArchiveDialogRequest,
	scoredMode: boolean,
): string | null {
	const count = scoredMode
		? request.signal_candidate_excluded_count
		: request.full_archive_excluded_count;
	if (count === 0) return null;
	const formatted = articleCountFormat.format(count);
	if (scoredMode) {
		return `The scored selection skips ${formatArticleCount(count)} above the threshold that you left out.`;
	}
	const population =
		count === 1
			? "1 exported article contains a story"
			: `${formatted} exported articles contain stories`;
	return `The full export ignores "Left out of next brief": ${population} you left out.`;
}

export function ArchiveModal({
	request,
	partialCoverage,
	archiveEnabled,
	focus,
	onClose,
}: ArchiveModalProps) {
	const [basename, setBasename] = useState(request.default_basename);
	const [useSummaries, setUseSummaries] = useState(true);
	const [useSignalCandidates, setUseSignalCandidates] = useState(
		request.signal_candidate_default === "OnAllSettled",
	);
	const [setCheckpoint, setSetCheckpoint] = useState(false);

	const basenameValid = isSafeArchiveBasename(basename);
	const candidatesAvailable = request.signal_candidate_count > 0;
	const candidatesOn = useSignalCandidates && candidatesAvailable;
	const canExport =
		archiveEnabled && request.article_count > 0 && basenameValid;
	const overwrite =
		request.default_file_exists && basename === request.default_basename;
	const notice = candidateNotice(request);
	const leftOutNotice = exclusionNotice(request, candidatesOn);
	const morningStart = request.portfolio_start_utc;
	const exportCount = candidatesOn
		? request.signal_candidate_count
		: request.article_count;

	const close: DialogDismiss = (reason) => {
		if (reason === "cancel") {
			void dispatchIntent({ type: "CancelArchiveDialog" });
		} else {
			void dispatchIntent({
				type: "SubmitArchiveDialog",
				payload: {
					request_id: request.request_id,
					basename,
					set_checkpoint: setCheckpoint,
					use_summaries: useSummaries,
					use_signal_candidates: candidatesOn,
				},
			});
		}
		onClose();
	};

	const form = (dismiss: DialogDismiss) => (
		<form
			className="modal-form"
			onSubmit={(event) => {
				event.preventDefault();
				if (canExport) dismiss("submit");
			}}
		>
			<dl className="modal-facts">
				<dt>Articles</dt>
				<dd>
					{request.article_count}{" "}
					{request.since_utc ? "since checkpoint" : "in total"}
				</dd>
				{request.since_utc && (
					<>
						<dt>Checkpoint</dt>
						<dd>{formatSince(request.since_utc)}</dd>
					</>
				)}
				<dt>Full archive</dt>
				<dd>
					{estimateLine(request.token_estimates, request.article_count, "full")}
				</dd>
				<dt>Summary archive</dt>
				<dd>
					{estimateLine(
						request.token_estimates,
						request.article_count,
						"summary",
					)}
				</dd>
				{candidatesAvailable && (
					<>
						<dt>Candidates, full</dt>
						<dd>
							{estimateLine(
								request.signal_candidate_token_estimates,
								request.signal_candidate_count,
								"full",
							)}
						</dd>
						<dt>Candidates, summary</dt>
						<dd>
							{estimateLine(
								request.signal_candidate_token_estimates,
								request.signal_candidate_count,
								"summary",
							)}
						</dd>
					</>
				)}
			</dl>

			<p
				className={`modal-note${notice.warning ? " modal-note--warning" : ""}`}
			>
				{notice.text}
			</p>
			{leftOutNotice && <p className="modal-note">{leftOutNotice}</p>}
			{partialCoverage && (
				<p className="modal-note modal-note--warning">
					{partialCoverage.triaged} of {partialCoverage.actionable_total}{" "}
					triaged - run triage to export the rest.
				</p>
			)}
			{request.article_count === 0 && (
				<p className="modal-note modal-note--warning">
					No articles match the current filter.
				</p>
			)}
			{request.pending_pre_triage_count > 0 && (
				<p className="modal-note modal-note--warning">
					{request.pending_pre_triage_count}{" "}
					{request.pending_pre_triage_count === 1
						? "article awaits triage and is"
						: "articles await triage and are"}{" "}
					not included in this export.
				</p>
			)}

			<label className="modal-field">
				<span>Output file</span>
				<input
					value={basename}
					aria-invalid={!basenameValid}
					onChange={(event) => setBasename(event.target.value)}
				/>
			</label>
			{!basenameValid && (
				<p className="modal-note modal-note--warning">
					Enter a file name without path separators.
				</p>
			)}
			{basenameValid && overwrite && (
				<p className="modal-note modal-note--warning">
					{request.export_dir}/{basename} already exists and will be
					overwritten.
				</p>
			)}

			<label className="modal-check">
				<input
					type="checkbox"
					checked={useSummaries}
					onChange={(event) => setUseSummaries(event.target.checked)}
				/>
				<span>Use summaries (recommended)</span>
			</label>
			<label className="modal-check">
				<input
					type="checkbox"
					checked={candidatesOn}
					disabled={!candidatesAvailable}
					onChange={(event) => setUseSignalCandidates(event.target.checked)}
				/>
				<span>Export only the scored selection</span>
			</label>
			<p className="modal-note" id="archive-checkpoint-note">
				{morningStart === null
					? FIRST_MORNING_ARCHIVE_START
					: CONFIRMED_MORNING_START(formatLocalDateTime(morningStart))}{" "}
				{CHECKPOINT_EXCLUSIONS}
			</p>
			<label className="modal-check">
				<input
					type="checkbox"
					checked={setCheckpoint}
					aria-describedby="archive-checkpoint-note"
					onChange={(event) => setSetCheckpoint(event.target.checked)}
				/>
				<span>{CHECKPOINT_LABEL}</span>
			</label>

			<div className="modal-actions">
				<button
					className="ghost-button"
					type="button"
					onClick={() => dismiss("cancel")}
				>
					Cancel
				</button>
				<button type="submit" disabled={!canExport}>
					{candidatesOn
						? `Export ${articleCountFormat.format(exportCount)} selected ${exportCount === 1 ? "article" : "articles"}`
						: `Export full archive (${formatArticleCount(exportCount)})`}
				</button>
			</div>
		</form>
	);

	return (
		<Modal
			title="Archive export"
			titleId="archive-modal-title"
			onClose={close}
			{...focus}
		>
			{form}
		</Modal>
	);
}
