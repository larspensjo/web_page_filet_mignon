import { useCallback, useEffect, useRef, useState } from "react";
import { AddUrlModal } from "./components/AddUrlModal";
import { ArchiveModal } from "./components/ArchiveModal";
import { focusJobList, JobList } from "./components/JobList";
import { ReadingPane } from "./components/ReadingPane";
import { RunSurface } from "./components/RunSurface";
import { StatusMeters } from "./components/StatusMeters";
import { JOBS_SEARCH_DEBOUNCE_MS } from "./constants";
import { dispatchIntent } from "./ipc/intent";
import { isProbePage } from "./ipc/probeMode";
import { IPC_SCHEMA_VERSION } from "./ipc/schemaVersion";
import type { ArchiveDialogRequest, JobListMode } from "./ipc/types";
import { useUiCommand } from "./ipc/uiCommand";
import { useProbe } from "./ipc/useProbe";
import { useSnapshot } from "./ipc/useSnapshot";
import "./styles/base.css";
import "./styles/tokens.css";
import "./styles/workspace.css";
import "./styles/chrome.css";

function isShortcut(event: KeyboardEvent, key: string): boolean {
	return (
		(event.ctrlKey || event.metaKey) &&
		!event.altKey &&
		event.key.toLowerCase() === key
	);
}

export function App() {
	const snapshot = useSnapshot();
	const [searchText, setSearchText] = useState("");
	const [archiveRequest, setArchiveRequest] =
		useState<ArchiveDialogRequest | null>(null);
	const [openingArchiveGeneration, setOpeningArchiveGeneration] = useState<
		number | null
	>(null);
	const [addUrlOpen, setAddUrlOpen] = useState(false);
	const [searchFocusRequests, setSearchFocusRequests] = useState(0);
	const searchInputRef = useRef<HTMLInputElement>(null);
	const archiveButtonRef = useRef<HTMLButtonElement>(null);
	const addUrlsButtonRef = useRef<HTMLButtonElement>(null);
	const addUrlsOpenerRef = useRef<HTMLElement | null>(null);
	const jobPaneRef = useRef<HTMLElement>(null);
	const blockingRef = useRef<HTMLElement>(null);
	const archiveOpener = useCallback(() => archiveButtonRef.current, []);
	const addUrlsOpener = useCallback(() => addUrlsOpenerRef.current, []);
	const fallbackFocus = useCallback(() => {
		if (jobPaneRef.current) focusJobList(jobPaneRef.current);
		else blockingRef.current?.focus({ preventScroll: true });
	}, []);
	const openAddUrls = useCallback(() => {
		const active = document.activeElement;
		addUrlsOpenerRef.current =
			active instanceof HTMLElement && active !== document.body
				? active
				: addUrlsButtonRef.current;
		setAddUrlOpen(true);
	}, []);
	const pendingSearchDispatch = useRef<ReturnType<typeof setTimeout> | null>(
		null,
	);
	const cancelPendingSearchDispatch = useCallback(() => {
		if (pendingSearchDispatch.current !== null) {
			clearTimeout(pendingSearchDispatch.current);
			pendingSearchDispatch.current = null;
		}
	}, []);

	useProbe();
	useUiCommand((command) => {
		setOpeningArchiveGeneration(null);
		setArchiveRequest(command.ShowArchiveDialog);
	});
	const list = snapshot?.view?.desktop_job_list;
	const mode: JobListMode = list?.mode ?? "SinceCheckpoint";
	const query = list?.query ?? "";
	useEffect(() => {
		cancelPendingSearchDispatch();
		setSearchText(mode !== "Results" ? query : "");
		return cancelPendingSearchDispatch;
	}, [mode, query, cancelPendingSearchDispatch]);

	// Search focus stays local to the frontend and waits for the input to mount.
	// biome-ignore lint/correctness/useExhaustiveDependencies: mode re-runs the focus once the input mounts.
	useEffect(() => {
		if (searchFocusRequests === 0) return;
		const input = searchInputRef.current;
		if (!input) return;
		input.focus();
		input.select();
	}, [searchFocusRequests, mode]);

	const clearSearch = useCallback(() => {
		cancelPendingSearchDispatch();
		setSearchText("");
		void dispatchIntent({ type: "ClearJobsSearch" });
	}, [cancelPendingSearchDispatch]);

	const addUrlsEnabled = snapshot?.view?.add_urls_enabled ?? false;
	const showAddUrl = addUrlOpen && addUrlsEnabled;
	// Once intake is unavailable the dialog is closed for good. It must not
	// reopen and take focus when intake returns.
	if (addUrlOpen && !addUrlsEnabled) setAddUrlOpen(false);
	const modalOpen = archiveRequest !== null || showAddUrl;
	const blocked =
		!!snapshot?.fatal_message ||
		(!!snapshot && snapshot.schema_version !== IPC_SCHEMA_VERSION);
	useEffect(() => {
		const onKeyDown = (event: KeyboardEvent) => {
			if (blocked || modalOpen) return;
			if (event.key === "Escape") {
				if (searchText) clearSearch();
				return;
			}
			if (addUrlsEnabled && isShortcut(event, "l")) {
				event.preventDefault();
				openAddUrls();
			} else if (isShortcut(event, "f")) {
				event.preventDefault();
				setSearchFocusRequests((count) => count + 1);
			}
		};
		window.addEventListener("keydown", onKeyDown);
		return () => window.removeEventListener("keydown", onKeyDown);
	}, [
		blocked,
		addUrlsEnabled,
		modalOpen,
		searchText,
		clearSearch,
		openAddUrls,
	]);

	if (snapshot?.fatal_message)
		return (
			<main className="blocking" ref={blockingRef} tabIndex={-1}>
				<h1>Harvester stopped responding — see engine.log</h1>
				<p>{snapshot.fatal_message}</p>
			</main>
		);
	if (snapshot && snapshot.schema_version !== IPC_SCHEMA_VERSION)
		return (
			<main className="blocking" ref={blockingRef} tabIndex={-1}>
				frontend bundle is out of date — run <code>npm run build</code>
			</main>
		);

	const changeMode = (nextMode: JobListMode) => {
		void dispatchIntent({
			type: "SetJobListMode",
			payload: { mode: nextMode },
		});
	};
	const changeSearch = (text: string) => {
		cancelPendingSearchDispatch();
		setSearchText(text);
		if (!text) {
			clearSearch();
			return;
		}
		pendingSearchDispatch.current = setTimeout(() => {
			pendingSearchDispatch.current = null;
			void dispatchIntent({ type: "SetJobsSearchQuery", payload: { text } });
		}, JOBS_SEARCH_DEBOUNCE_MS);
	};
	const candidates = snapshot?.view.signal_candidate_rows ?? [];
	const keyStatusLine = snapshot?.view.key_status_line ?? null;
	const archiveNotice = snapshot?.view.archive_export_notice;
	const archiveWorking = archiveNotice?.kind === "Working";
	// A newer snapshot can acknowledge a click that did not open a dialog.
	const openingArchive = openingArchiveGeneration === snapshot?.generation;
	const openArchive = () => {
		if (!snapshot) return;
		const generation = snapshot.generation;
		setOpeningArchiveGeneration(generation);
		void dispatchIntent({ type: "OpenArchiveDialog" }).catch(() => {
			setOpeningArchiveGeneration((pending) =>
				pending === generation ? null : pending,
			);
		});
	};
	const selected = list?.selected_job;
	const selectedCandidate = selected
		? (candidates.find((candidate) => candidate.job_id === selected.job_id) ??
			null)
		: null;

	return (
		<main>
			<header>
				<h1>Harvester</h1>
				<div className="header-chrome">
					{snapshot && <StatusMeters view={snapshot.view} />}
					{keyStatusLine !== null && (
						<span className="key-status" role="status">
							{keyStatusLine
								.split(/(\b(?:OpenAI|Brave) (?:missing|unreadable)\b)/)
								.map((part, index) =>
									index % 2 ? (
										<span className="key-status--warning" key={part}>
											{part}
										</span>
									) : (
										part
									),
								)}
						</span>
					)}
					{snapshot?.view.checkpoint_status_message && (
						<span className="checkpoint-status" role="status">
							{snapshot.view.checkpoint_status_message}
						</span>
					)}
					<div className="header-actions">
						<button
							className="ghost-button"
							ref={addUrlsButtonRef}
							type="button"
							disabled={!addUrlsEnabled}
							title={
								addUrlsEnabled
									? "Ctrl+L"
									: (snapshot?.view.run_disabled_reason ?? undefined)
							}
							onClick={openAddUrls}
						>
							Add URLs
						</button>
						<button
							className="archive-action"
							ref={archiveButtonRef}
							data-pending={openingArchive || undefined}
							type="button"
							disabled={
								!snapshot?.view.archive_enabled ||
								openingArchive ||
								archiveWorking
							}
							title={snapshot?.view.archive_disabled_reason ?? undefined}
							onClick={openArchive}
						>
							{openingArchive ? "Opening…" : "Archive…"}
						</button>
						{archiveNotice && (
							<span
								className={`archive-export-notice archive-export-notice--${archiveNotice.kind.toLowerCase()}`}
								role="status"
								title={archiveNotice.text}
							>
								{archiveWorking && (
									<span className="archive-export-spinner" aria-hidden="true" />
								)}
								<span className="archive-export-notice-text">
									{archiveNotice.text}
								</span>
							</span>
						)}
					</div>
				</div>
			</header>
			{snapshot && (
				<RunSurface view={snapshot.view} probeMode={isProbePage()} />
			)}
			<div className="workspace">
				<JobList
					paneRef={jobPaneRef}
					list={list}
					candidates={candidates}
					searchText={searchText}
					searchInputRef={searchInputRef}
					onSearchChange={changeSearch}
					onClearSearch={clearSearch}
					onChangeMode={changeMode}
					onSelectJob={(jobId) =>
						void dispatchIntent({
							type: "SelectJob",
							payload: { job_id: jobId },
						})
					}
					jobCount={snapshot?.view.job_count}
				/>
				<ReadingPane
					selected={selected}
					summary={snapshot?.view.right_pane.summary_markdown}
					aiUnavailableMessage={snapshot?.view.ai_unavailable_message}
					candidate={selectedCandidate}
					onToggleExclusion={(signalKey) =>
						void dispatchIntent({
							type: "ToggleSignalCandidateExclusion",
							payload: { signal_key: signalKey },
						})
					}
				/>
			</div>
			{archiveRequest && (
				<ArchiveModal
					key={archiveRequest.request_id}
					request={archiveRequest}
					partialCoverage={snapshot?.view.archive_partial_coverage}
					archiveEnabled={snapshot?.view.archive_enabled ?? false}
					focus={{ opener: archiveOpener, fallbackFocus }}
					onClose={() => setArchiveRequest(null)}
				/>
			)}
			{showAddUrl && (
				<AddUrlModal
					lastPasteStats={snapshot?.view.last_paste_stats}
					focus={{ opener: addUrlsOpener, fallbackFocus }}
					onClose={() => setAddUrlOpen(false)}
				/>
			)}
		</main>
	);
}
