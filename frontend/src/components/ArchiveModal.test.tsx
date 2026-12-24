import failureOnly from "@fixtures/ui_commands/archive_every_score_failed.json";
import oneOfTwoExcluded from "@fixtures/ui_commands/archive_one_of_two_candidates_excluded.json";
import onlyExcluded from "@fixtures/ui_commands/archive_only_candidate_excluded.json";
import showArchiveDialog from "@fixtures/ui_commands/show_archive_dialog.json";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dispatchIntent } from "../ipc/intent";
import type { ArchiveDialogRequest, UiCommand } from "../ipc/types";
import { ArchiveModal, isSafeArchiveBasename } from "./ArchiveModal";
import { formatLocalDateTime } from "./jobPresentation";

vi.mock("../ipc/intent", () => ({ dispatchIntent: vi.fn() }));

const fixture = (showArchiveDialog as unknown as UiCommand).ShowArchiveDialog;
const focus = { opener: () => null, fallbackFocus: () => {} };
const CHECKPOINT_CHOICES =
	'If you tick it, every "Left out of next brief" choice ends once the moved checkpoint is saved; without it they stay.';
const CHECKPOINT_LABEL =
	"Move the checkpoint: later desktop exports leave out everything before now.";
const FIRST_ARCHIVE_NOTE =
	"No morning archive has been made yet. The first one starts where the last processed archive ended, or at the checkpoint if there is none, so ticking the box below may move where it starts.";

function renderModal(
	overrides: Partial<ArchiveDialogRequest> = {},
	archiveEnabled = true,
) {
	const onClose = vi.fn();
	render(
		<ArchiveModal
			request={{ ...fixture, ...overrides }}
			partialCoverage={null}
			archiveEnabled={archiveEnabled}
			focus={focus}
			onClose={onClose}
		/>,
	);
	return onClose;
}

describe("ArchiveModal", () => {
	afterEach(() => {
		cleanup();
		vi.clearAllMocks();
	});

	it("pins the channel-2 payload shape the modal depends on", () => {
		expect(fixture).toMatchObject({
			request_id: expect.any(Number),
			article_count: expect.any(Number),
			portfolio_start_utc: expect.any(String),
			default_basename: expect.any(String),
			default_file_exists: expect.any(Boolean),
			export_dir: expect.any(String),
			pending_pre_triage_count: expect.any(Number),
			token_estimates: {
				full_tokens: expect.any(Number),
				summary_tokens: expect.any(Number),
				summary_coverage: expect.any(Number),
			},
			signal_candidate_default: expect.any(String),
			signal_candidate_count: expect.any(Number),
			signal_candidate_excluded_count: expect.any(Number),
			full_archive_excluded_count: expect.any(Number),
			signal_candidate_scored_count: expect.any(Number),
			signal_candidate_failed_count: expect.any(Number),
			signal_candidate_token_estimates: expect.any(Object),
		});
		expect(fixture).toHaveProperty("since_utc");
	});

	it("renders the fixture's counts, estimates and overwrite warning", () => {
		renderModal();
		expect(
			screen.getByRole("dialog", { name: "Archive export" }),
		).toBeVisible();
		expect(screen.getByText("2 in total")).toBeInTheDocument();
		expect(screen.getByText("~84 tokens (2 articles)")).toBeInTheDocument();
		expect(
			screen.getByText("~84 tokens (0/2 with summaries)"),
		).toBeInTheDocument();
		expect(
			screen.getByText(/output\/archive\.md already exists/),
		).toBeInTheDocument();
		expect(
			screen.getByText(
				"No article has been scored yet. Exporting the full archive (2 articles).",
			),
		).toBeInTheDocument();
		expect(
			screen.getByRole("checkbox", {
				name: "Export only the scored selection",
			}),
		).toBeDisabled();
	});

	it("uses the approved checkpoint label and leaves the box off by default", () => {
		renderModal();
		expect(
			screen.getByRole("checkbox", { name: CHECKPOINT_LABEL }),
		).not.toBeChecked();
	});

	it("states the confirmed start of the next morning archive", () => {
		renderModal();
		const localStart = formatLocalDateTime("2023-11-14T22:13:20Z");
		expect(
			screen.getByText(
				`Ticking the box does not change where the morning brief starts: its next archive starts at ${localStart} or later. ${CHECKPOINT_CHOICES}`,
			),
		).toHaveClass("modal-note");
		expect(
			screen.queryByText(FIRST_ARCHIVE_NOTE, { exact: false }),
		).not.toBeInTheDocument();
	});

	it("explains the first morning archive when there is no confirmed start", () => {
		renderModal({ portfolio_start_utc: null });
		const note = screen.getByText(
			`${FIRST_ARCHIVE_NOTE} ${CHECKPOINT_CHOICES}`,
		);
		const checkbox = screen.getByRole("checkbox", { name: CHECKPOINT_LABEL });
		expect(note).toHaveClass("modal-note");
		expect(checkbox).toHaveAccessibleDescription(
			`${FIRST_ARCHIVE_NOTE} ${CHECKPOINT_CHOICES}`,
		);
		expect(note.nextElementSibling).toBe(checkbox.closest("label"));
		expect(checkbox).not.toBeChecked();
		expect(
			screen.queryByText(/^Ticking the box does not change/),
		).not.toBeInTheDocument();
	});

	it("describes the exclusions for the chosen mode and names what Export writes", () => {
		const request = (oneOfTwoExcluded as unknown as UiCommand)
			.ShowArchiveDialog;
		renderModal(request);
		const mode = screen.getByRole("checkbox", {
			name: "Export only the scored selection",
		});
		expect(mode).toBeChecked();
		expect(
			screen.getByRole("button", { name: "Export 1 selected article" }),
		).toBeEnabled();
		expect(
			screen.getByText(
				"The scored selection skips 1 article above the threshold that you left out.",
			),
		).toBeVisible();
		fireEvent.click(mode);
		expect(
			screen.getByRole("button", { name: "Export full archive (2 articles)" }),
		).toBeEnabled();
		expect(
			screen.getByText(
				'The full export ignores "Left out of next brief": 1 exported article contains a story you left out.',
			),
		).toBeVisible();
		expect(
			screen.queryByText(/above the threshold that you left out/),
		).toBeNull();
	});

	it("explains an empty scored selection when the eligible article was left out", () => {
		renderModal((onlyExcluded as unknown as UiCommand).ShowArchiveDialog);
		expect(
			screen.getByText(
				/The scored selection is empty because you left out every article above the threshold \(1\)\./,
			),
		).toBeVisible();
		expect(screen.getByText(/The full export ignores/)).toBeVisible();
	});

	it("counts successful scores when none met the threshold", () => {
		renderModal({
			signal_candidate_default: "OffEmpty",
			signal_candidate_scored_count: 2,
			signal_candidate_scoring_total: 9,
		});
		expect(
			screen.getByText(
				"No scored article reached the threshold (2 scored). Exporting the full archive instead (2 articles).",
			),
		).toBeVisible();
		expect(screen.queryByText(/The full export ignores|9 scored/)).toBeNull();
	});

	it("reports failed articles in the export without calling attempts scores", () => {
		const request = (failureOnly as unknown as UiCommand).ShowArchiveDialog;
		renderModal(request);
		expect(request.signal_candidate_scoring_total).toBeGreaterThan(0);
		expect(
			screen.getByRole("button", { name: "Export full archive (1 article)" }),
		).toBeVisible();
		expect(screen.getByText(/^~.*\(1 article\)$/)).toBeVisible();
		expect(
			screen.getByText(
				"No article in this export has a score: scoring failed for 1. Exporting the full archive instead (1 article).",
			),
		).toBeVisible();
		expect(screen.queryByText(/\d+ scored|The full export ignores/)).toBeNull();
	});

	it("uses plural exclusion notes with each mode's own count", () => {
		const request = (oneOfTwoExcluded as unknown as UiCommand)
			.ShowArchiveDialog;
		renderModal({
			...request,
			article_count: 7,
			signal_candidate_excluded_count: 2,
			full_archive_excluded_count: 3,
		});
		expect(
			screen.getByText("1 candidate selected (threshold + dedup)"),
		).toBeVisible();
		expect(
			screen.getByText(
				"The scored selection skips 2 articles above the threshold that you left out.",
			),
		).toBeVisible();
		fireEvent.click(
			screen.getByRole("checkbox", {
				name: "Export only the scored selection",
			}),
		);
		expect(
			screen.getByText(
				'The full export ignores "Left out of next brief": 3 exported articles contain stories you left out.',
			),
		).toBeVisible();
	});

	it.each([
		["OffEmpty", "No article in this export has a score."],
		["OffDisabled", "No article has been scored yet."],
	] as const)(
		"omits the full-archive sentence from %s when there are no articles",
		(mode, notice) => {
			renderModal({
				signal_candidate_default: mode,
				article_count: 0,
				signal_candidate_scoring_total: 3,
			});
			expect(screen.getByText(notice)).toBeVisible();
			expect(screen.queryByText(/Exporting the full archive/)).toBeNull();
		},
	);

	it("shows the count of failed articles from the pin rather than the attempt total", () => {
		renderModal({
			signal_candidate_default: "OffEmpty",
			article_count: 12,
			signal_candidate_failed_count: 3,
			signal_candidate_scoring_total: 70,
		});
		expect(
			screen.getByText(
				"No article in this export has a score: scoring failed for 3. Exporting the full archive instead (12 articles).",
			),
		).toBeVisible();
	});

	it("formats the archive start across midnight in a fixed time zone", () => {
		expect(
			formatLocalDateTime("2023-11-14T00:13:20Z", "America/New_York"),
		).toBe("13 Nov 2023, 19:13");
	});

	it("submits the fixture's request id with the form values and closes", () => {
		const onClose = renderModal();
		fireEvent.change(screen.getByLabelText("Output file"), {
			target: { value: "weekly.md" },
		});
		fireEvent.click(screen.getByRole("button", { name: /^Export/ }));
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "SubmitArchiveDialog",
			payload: {
				request_id: fixture.request_id,
				basename: "weekly.md",
				set_checkpoint: false,
				use_summaries: true,
				use_signal_candidates: false,
			},
		});
		expect(onClose).toHaveBeenCalled();
	});

	it("requests a checkpoint when its box is ticked", () => {
		renderModal();
		fireEvent.click(screen.getByRole("checkbox", { name: CHECKPOINT_LABEL }));
		fireEvent.click(screen.getByRole("button", { name: /^Export/ }));
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "SubmitArchiveDialog",
			payload: expect.objectContaining({ set_checkpoint: true }),
		});
	});

	it("refuses to export with an unsafe basename or an empty corpus", () => {
		renderModal();
		const exportButton = screen.getByRole("button", { name: /^Export/ });
		fireEvent.change(screen.getByLabelText("Output file"), {
			target: { value: "../escape.md" },
		});
		expect(exportButton).toBeDisabled();
		expect(
			screen.getByText("Enter a file name without path separators."),
		).toBeInTheDocument();
		fireEvent.submit(exportButton.closest("form") as HTMLFormElement);
		expect(dispatchIntent).not.toHaveBeenCalled();
		cleanup();

		renderModal({ article_count: 0 });
		expect(screen.getByRole("button", { name: /^Export/ })).toBeDisabled();
		expect(
			screen.getByText("No articles match the current filter."),
		).toBeInTheDocument();
	});

	it("disables and refuses submission when core marks export unavailable", () => {
		renderModal({}, false);
		const exportButton = screen.getByRole("button", { name: /^Export/ });
		expect(exportButton).toBeDisabled();
		fireEvent.submit(exportButton.closest("form") as HTMLFormElement);
		expect(dispatchIntent).not.toHaveBeenCalled();
	});

	it("defaults the candidate selection on when core says all candidates settled", () => {
		renderModal({
			signal_candidate_default: "OnAllSettled",
			signal_candidate_count: 3,
			signal_candidate_token_estimates: {
				full_tokens: 3000,
				summary_tokens: 1200,
				summary_coverage: 3,
			},
		});
		expect(
			screen.getByRole("checkbox", {
				name: "Export only the scored selection",
			}),
		).toBeChecked();
		expect(
			screen.getByText("3 candidates selected (threshold + dedup)"),
		).toBeInTheDocument();
		expect(
			screen.getByText("~1k tokens (3/3 with summaries)"),
		).toBeInTheDocument();
		fireEvent.click(
			screen.getByRole("button", { name: "Export 3 selected articles" }),
		);
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "SubmitArchiveDialog",
			payload: expect.objectContaining({ use_signal_candidates: true }),
		});
	});

	it("shows the pending-triage and partial-coverage lines", () => {
		render(
			<ArchiveModal
				request={{ ...fixture, pending_pre_triage_count: 4 }}
				partialCoverage={{ triaged: 5, actionable_total: 9 }}
				archiveEnabled={true}
				focus={focus}
				onClose={vi.fn()}
			/>,
		);
		expect(
			screen.getByText(/4 articles await triage and are not included/),
		).toBeInTheDocument();
		expect(
			screen.getByText(/5 of 9 triaged - run triage to export the rest/),
		).toBeInTheDocument();
	});

	it("cancel and Escape dispatch CancelArchiveDialog and close", () => {
		const onClose = renderModal();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(dispatchIntent).toHaveBeenCalledWith({
			type: "CancelArchiveDialog",
		});
		expect(onClose).toHaveBeenCalledTimes(1);
		cleanup();
		const onEscape = renderModal();
		const cancel = new Event("cancel", { cancelable: true });
		fireEvent(screen.getByRole("dialog"), cancel);
		expect(cancel.defaultPrevented).toBe(true);
		expect(onEscape).toHaveBeenCalledTimes(1);
		expect(dispatchIntent).toHaveBeenNthCalledWith(2, {
			type: "CancelArchiveDialog",
		});
		expect(dispatchIntent).toHaveBeenCalledTimes(2);
	});

	it.each([true, false])(
		"wraps Tab in Archive when Export is enabled = %s",
		(archiveEnabled) => {
			renderModal({}, archiveEnabled);
			const filename = screen.getByLabelText("Output file");
			const last = screen.getByRole("button", {
				name: archiveEnabled ? /^Export/ : "Cancel",
			});
			expect(filename).toHaveFocus();
			expect(fireEvent.keyDown(filename, { key: "Tab", shiftKey: true })).toBe(
				false,
			);
			expect(last).toHaveFocus();
			expect(fireEvent.keyDown(last, { key: "Tab" })).toBe(false);
			expect(filename).toHaveFocus();
		},
	);

	it("mirrors core's basename safety rule", () => {
		expect(isSafeArchiveBasename("archive.md")).toBe(true);
		for (const bad of ["", ".", "..", "a/b.md", "a\\b.md", "C:x.md", "a\0.md"])
			expect(isSafeArchiveBasename(bad)).toBe(false);
	});
});
