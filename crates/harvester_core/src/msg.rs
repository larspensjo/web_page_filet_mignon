use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use harvester_engine::llm::handle::SystemFailureKind;
use harvester_engine::llm::prompt::{PromptId, PromptVersion};
use harvester_engine::llm::run_metadata::LlmRunMetadata;
use harvester_engine::llm::QuotaOrigin;
use harvester_engine::ExtractedLink;
use serde::{Deserialize, Serialize};

use crate::morning_archive::{PortfolioRecord, PortfolioRecords, TargetObservation};
use crate::state::{AiAvailability, ArchiveTokenEstimates, StoredKeyState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeStateFailure {
    Unreadable {
        reason: String,
    },
    RecoveryFailed {
        parse_error: String,
        backup_error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RuntimeStateSnapshot {
    pub jobs: Vec<crate::CompletedJobSnapshot>,
    pub pending_intake: Vec<String>,
    pub fetch_time_recovery_done: bool,
    pub job_list_mode: Option<crate::JobListMode>,
    pub selected_article_url: Option<String>,
    pub window_size: Option<(i32, i32)>,
    pub desktop_window_size: Option<(i32, i32)>,
    pub links_in_store: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[rustfmt::skip]
pub enum Msg {
    ValidatedResultReceived { record: Box<crate::SavedResult> },
    ResultStoreUnavailable { reason: String },
    /// User edited the URL input box (debounced text).
    InputChanged(String),
    /// User typed in the Jobs search box.
    JobsSearchQueryChanged(String),
    /// User pressed Esc inside the Jobs search box.
    JobsSearchCleared,
    /// App startup hook for reducer-owned metadata hydration.
    RestoreDesktopView { mode: Option<crate::JobListMode>, selected_article_url: Option<String>, now: chrono::DateTime<chrono::Utc> },
    StartupHydrationRequested,
    SavedArticlesLoaded { request_id: u64, articles: Vec<harvester_engine::WindowArticle> },
    /// User submitted the current URL input for ingestion.
    UrlsSubmitted,
    /// Restore previously completed jobs from persisted state.
    RestoreCompletedJobs(Vec<crate::CompletedJobSnapshot>),
    /// Restore URLs whose intake must be retried by the next Full run.
    RestorePendingIntake(Vec<String>),
    /// Startup recovery has completed (including jobs with no recoverable date).
    FetchTimeRecoveryCompleted,
    /// I/O preserved an additional owner backup; render through the status notice.
    RuntimeStateNotice { message: String },
    BlacklistNotice { message: String },
    RuntimeStateReappeared { message: String },
    RuntimeStateUnavailable { file: String, cause: RuntimeStateFailure },
    /// An earlier session already persisted recovery. Do not schedule another save.
    RuntimeRecoveryMarkerRestored,
    ImportHistoryRestored { snapshot: Box<RuntimeStateSnapshot> },
    ImportSettled,
    /// App-loop boundary action: evaluate pre-triage refresh demand with a
    /// single snapshot of currently completed URLs.
    EvaluatePreTriageRefresh {
        ordered_urls: Vec<String>,
        triggered_by_job_done: bool,
    },
    /// User clicked Stop/Finish.
    StopFinishClicked,
    /// User clicked Archive.
    ArchiveClicked,
    /// Archive dialog data is ready for the UI to render.
    ArchiveDialogReady {
        request_id: u64,
        article_count: usize,
        since_utc: Option<DateTime<Utc>>,
        // Boxed so the dialog-ready message does not enlarge every Msg.
        portfolio_record: Option<Box<PortfolioRecord>>,
        default_basename: String,
        default_file_exists: bool,
        export_dir: PathBuf,
        pending_pre_triage_count: usize,
        token_estimates: ArchiveTokenEstimates,
        signal_candidate_default: crate::signal_candidate::SignalCandidateDialogDefault,
        signal_candidate_count: usize,
        signal_candidate_scoring_done: u32,
        signal_candidate_scoring_total: u32,
        signal_candidate_token_estimates: ArchiveTokenEstimates,
    },
    /// Archive dialog was confirmed by the user.
    ArchiveDialogSubmitted {
        request_id: u64,
        basename: String,
        set_checkpoint: bool,
        submitted_at: DateTime<Utc>,
        use_summaries: bool,
        use_signal_candidates: bool,
    },
    /// Archive export has checked more of the currently listed files.
    ArchiveExportProgress {
        request_id: u64,
        files_checked: usize,
        files_total: usize,
    },
    /// Archive export completed successfully.
    ArchiveExportCompleted {
        request_id: u64,
        path: PathBuf,
        doc_count: usize,
        requested_checkpoint: Option<DateTime<Utc>>,
    },
    /// Archive export failed.
    ArchiveExportFailed {
        request_id: u64,
        basename: String,
        reason: String,
    },
    /// Toggle manual exclusion for a signal-candidate cluster.
    ToggleSignalCandidateExclusion { signal_key: String },
    /// UI/render tick to coalesce rendering and observe host time.
    Tick { now: DateTime<Utc> },
    /// Desktop job-list mode.
    JobListModeSet { mode: crate::JobListMode },
    /// Host request to run the merged triage + summary pipeline.
    PipelineRunRequested { scope: crate::PipelineRunScope },
    /// Reducer-owned orchestration pulse, sent by either host while a run is active.
    PipelineRunAdvance,
    /// Dismiss the desktop completion notice.
    RunFinishedNoticeDismissed,
    /// Resolve an extracted link by its core-owned job/index pair.
    ExtractedLinkOpenRequested {
        job_id: crate::JobId,
        link_index: u32,
    },
    /// Engine progress for a job.
    JobProgress {
        job_id: crate::JobId,
        stage: crate::Stage,
        tokens: Option<u32>,
        bytes: Option<u64>,
    },
    /// The run cap held this queued download for the next Full run.
    JobDeferred { job_id: crate::JobId },
    /// Engine completion for a job.
    JobDone {
        job_id: crate::JobId,
        result: crate::JobResultKind,
        extracted_links: Vec<ExtractedLink>,
        fetched_utc: Option<String>,
        final_url: Option<String>,
    },
    /// Classification of a completed fetch for the domain blacklist. Emitted
    /// alongside `JobDone` from the engine→message translation, before `JobDone`
    /// so the job's URL is still resolvable when reduced. `recorded_at` is the
    /// time captured at that translation site, so the reducer stays pure.
    FetchOutcomeClassified {
        job_id: crate::JobId,
        class: harvester_engine::FetchOutcomeClass,
        failure_label: Option<String>,
        recorded_at: chrono::DateTime<chrono::Utc>,
    },
    /// Replaces the in-memory blacklist with persisted state at startup.
    BlacklistHydrated {
        state: crate::blacklist::BlacklistState,
    },
    /// User selected a job from the tree view.
    JobSelected { job_id: crate::JobId },
    ArticleLinksLoaded { job_id: crate::JobId, url: String, links: Result<Vec<ExtractedLink>, String> },
    /// Tauri desktop window resize debounce completed. Carries logical inner dimensions.
    DesktopWindowResizeCompleted { inner_width: i32, inner_height: i32 },
    LlmWorkerStopped { reason: String },
    /// A completion result came back from the worker.
    LlmCompleted {
        request_id: u64,
        result: LlmResultKind,
        /// Full run metadata. `None` only for pre-flight errors that fire
        /// before timing/model info is available (e.g. `PromptNotFound`).
        metadata: Option<LlmRunMetadata>,
    },
    /// Startup/effect boundary configured session LLM quota limits.
    LlmQuotaConfigured { limits: crate::LlmQuotaLimits },
    /// Authoritative run usage and any metered limit exceeded by the worker.
    LlmQuotaUsageUpdated {
        #[serde(default)]
        reset_generation: u64,
        usage: crate::LlmQuotaUsage,
        #[serde(default)]
        budget_exceeded: Option<harvester_engine::llm::RunBudgetExceeded>,
    },
    /// The poll found the source list missing or unreadable and polled nothing.
    /// Sent before `PollStarted`; the reducer decides what the problem means.
    SourceRegistryProblem { path: PathBuf, problem: crate::SourceRegistryProblem },
    /// Effect runner reports the total number of enabled sources to poll.
    PollStarted { total: usize },
    /// Polling completed for a source.
    SourcePollCompleted {
        source_id: harvester_engine::SourceId,
        urls: Vec<String>,
        kind: harvester_engine::SourceKind,
        /// Raw count from the API or feed before any filtering.
        parsed: usize,
        /// Count filtered by the seen-set (cross-cycle dedup).
        dedup_filtered: usize,
    },
    /// A source was deliberately not polled this run (e.g. a Brave source
    /// searched too recently). Counts as handled, not failed.
    SourcePollSkipped {
        source_id: harvester_engine::SourceId,
        kind: harvester_engine::SourceKind,
        reason: String,
    },
    /// Polling failed for a source.
    SourcePollFailed {
        source_id: harvester_engine::SourceId,
        error: String,
    },
    /// All configured sources finished polling.
    AllSourcesPollEnded,
    /// Triage-specific articles prepared by the loader.
    TriageArticlesLoaded {
        request_id: u64,
        delta: harvester_engine::TriageArticleDelta,
    },
    /// Incremental loader progress for a triage-specific article load.
    TriageArticlesLoadProgress {
        request_id: u64,
        files_scanned: usize,
        files_total: usize,
    },
    /// Loader failed for triage.
    TriageArticlesLoadFailed { request_id: u64, reason: String },
    /// Briefing time checkpoint loaded from disk at startup.
    /// An invalid stored date was discarded but the portfolio is still usable.
    BriefingCheckpointLoaded { #[serde(default)] invalid_date: bool, since_utc: Option<String>, #[serde(default)] portfolio: PortfolioRecords },
    BriefingCheckpointMissing,
    BriefingCheckpointMalformed { recovered_since_utc: Option<String>, position: String },
    BriefingCheckpointLoadFailed { reason: String },
    BatchArchiveConfigured { target: PathBuf },
    ArchiveTargetObserved { target: PathBuf, observation: TargetObservation, observed_at: DateTime<Utc> },
    PortfolioRecordSaved { save_id: u64, result: Result<(), String> },
    BatchArchiveInterrupted,
    BatchArchiveRequested { request_id: u64, submitted_at: DateTime<Utc> },
    BatchArchivePrepared { request_id: u64, doc_count: usize, unavailable: Vec<String> },
    BatchArchivePublished { request_id: u64, doc_count: usize, previous_kept: Option<PathBuf>, previous_superseded: bool },
    BatchArchivePublicationFailed { request_id: u64, reason: String, previous_kept: Option<PathBuf>, previous_superseded: bool },
    /// Briefing time checkpoint persisted successfully.
    BriefingCheckpointSaveSucceeded { save_id: u64, #[serde(default)] write_sequence: u64 },
    BriefingCheckpointSaveRecovered { save_id: u64, #[serde(default)] write_sequence: u64, kept_copy: PathBuf },
    /// Briefing time checkpoint persistence failed.
    BriefingCheckpointSaveFailed { save_id: u64, #[serde(default)] write_sequence: u64, reason: String },
    /// Request to update the in-memory briefing checkpoint (and persist it).
    /// Raw wire type; the reducer validates the string before storing.
    BriefingCheckpointSet(Option<String>),
    ProcessingConfigurationLoaded {
        request_id: u64,
        contexts: HashMap<PromptId, Vec<(String, String)>>,
        active_versions: HashMap<PromptId, PromptVersion>,
        effective_models: HashMap<PromptId, String>,
        preparation_budget: usize,
    },
    ProcessingConfigurationFailed {
        request_id: u64,
        reason: String,
    },
    /// Prompt contexts loaded from disk.
    PromptContextsLoaded {
        contexts: HashMap<PromptId, Vec<(String, String)>>,
    },
    /// Prompt contexts failed to load.
    PromptContextsLoadFailed { reason: String },
    /// Saved prompt template overlays have been loaded into the prompt registry.
    PromptTemplateFilesLoaded,
    /// LLM metadata (active prompt versions and effective models) loaded.
    LlmMetadataLoaded {
        active_versions: std::collections::HashMap<PromptId, PromptVersion>,
        effective_models: std::collections::HashMap<PromptId, String>,
    },
    /// Startup/effect boundary detected whether AI-backed workflows are available.
    AiAvailabilityDetected { availability: AiAvailability },
    /// Desktop startup detected the status of both stored keys.
    StoredKeyStatusDetected { openai: StoredKeyState, brave: StoredKeyState },
    /// Summary cache hydrated from persisted store at startup.
    SummaryCacheHydrated { cache: crate::SummaryCache },
    /// Signal-candidate cache hydrated from persisted store at startup.
    SignalCandidateCacheLoaded {
        cache: crate::signal_candidate_cache::SignalCandidateCache,
    },
    SignalCandidateOverridesSaved { result: Result<(), String> },
    /// Signal-candidate manual overrides hydrated from persisted store at startup.
    SignalCandidateOverridesLoaded {
        overrides: Vec<crate::SignalOverride>,
    },
    /// Triage cache hydrated from persisted store at startup.
    TriageCacheHydrated { cache: crate::TriageCache },
    /// User requested to open the currently selected article URL in the default browser.
    OpenInBrowserClicked,

    // --- Import saved webpages ---
    /// Request to import browser-saved .htm/.html files from `dir`.
    ImportSavedWebpagesRequested { dir: PathBuf },
    /// Import batch completed (may include per-file failures).
    ImportSavedWebpagesCompleted {
        request_id: u64,
        report: harvester_engine::ImportReport,
    },
    /// Import batch failed at the directory level (scan or setup failure).
    ImportSavedWebpagesFailed { request_id: u64, reason: String },
}

impl Msg {
    /// Cheap message name for host measurements; never formats payloads.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ValidatedResultReceived { .. } => "ValidatedResultReceived",
            Self::ResultStoreUnavailable { .. } => "ResultStoreUnavailable",
            Self::InputChanged(..) => "InputChanged",
            Self::JobsSearchQueryChanged(..) => "JobsSearchQueryChanged",
            Self::JobsSearchCleared => "JobsSearchCleared",
            Self::RestoreDesktopView { .. } => "RestoreDesktopView",
            Self::SavedArticlesLoaded { .. } => "SavedArticlesLoaded",
            Self::StartupHydrationRequested => "StartupHydrationRequested",
            Self::UrlsSubmitted => "UrlsSubmitted",
            Self::RestoreCompletedJobs(..) => "RestoreCompletedJobs",
            Self::RestorePendingIntake(..) => "RestorePendingIntake",
            Self::EvaluatePreTriageRefresh { .. } => "EvaluatePreTriageRefresh",
            Self::StopFinishClicked => "StopFinishClicked",
            Self::ArchiveClicked => "ArchiveClicked",
            Self::ArchiveDialogReady { .. } => "ArchiveDialogReady",
            Self::ArchiveDialogSubmitted { .. } => "ArchiveDialogSubmitted",
            Self::ArchiveExportProgress { .. } => "ArchiveExportProgress",
            Self::ArchiveExportCompleted { .. } => "ArchiveExportCompleted",
            Self::ArchiveExportFailed { .. } => "ArchiveExportFailed",
            Self::ToggleSignalCandidateExclusion { .. } => "ToggleSignalCandidateExclusion",
            Self::Tick { .. } => "Tick",
            Self::JobListModeSet { .. } => "JobListModeSet",
            Self::PipelineRunRequested { .. } => "PipelineRunRequested",
            Self::PipelineRunAdvance => "PipelineRunAdvance",
            Self::RunFinishedNoticeDismissed => "RunFinishedNoticeDismissed",
            Self::ExtractedLinkOpenRequested { .. } => "ExtractedLinkOpenRequested",
            Self::JobProgress { .. } => "JobProgress",
            Self::JobDone { .. } => "JobDone",
            Self::JobDeferred { .. } => "JobDeferred",
            Self::FetchOutcomeClassified { .. } => "FetchOutcomeClassified",
            Self::BlacklistHydrated { .. } => "BlacklistHydrated",
            Self::JobSelected { .. } => "JobSelected",
            Self::ArticleLinksLoaded { .. } => "ArticleLinksLoaded",
            Self::FetchTimeRecoveryCompleted => "FetchTimeRecoveryCompleted",
            Self::RuntimeStateUnavailable { .. } => "RuntimeStateUnavailable",
            Self::RuntimeRecoveryMarkerRestored => "RuntimeRecoveryMarkerRestored",
            Self::ImportHistoryRestored { .. } => "ImportHistoryRestored",
            Self::ImportSettled => "ImportSettled",
            Self::RuntimeStateNotice { .. } => "RuntimeStateNotice",
            Self::BlacklistNotice { .. } => "BlacklistNotice",
            Self::RuntimeStateReappeared { .. } => "RuntimeStateReappeared",
            Self::DesktopWindowResizeCompleted { .. } => "DesktopWindowResizeCompleted",
            Self::LlmWorkerStopped { .. } => "LlmWorkerStopped",
            Self::LlmCompleted { .. } => "LlmCompleted",
            Self::LlmQuotaConfigured { .. } => "LlmQuotaConfigured",
            Self::LlmQuotaUsageUpdated { .. } => "LlmQuotaUsageUpdated",
            Self::SourceRegistryProblem { .. } => "SourceRegistryProblem",
            Self::PollStarted { .. } => "PollStarted",
            Self::SourcePollCompleted { .. } => "SourcePollCompleted",
            Self::SourcePollSkipped { .. } => "SourcePollSkipped",
            Self::SourcePollFailed { .. } => "SourcePollFailed",
            Self::AllSourcesPollEnded => "AllSourcesPollEnded",
            Self::TriageArticlesLoaded { .. } => "TriageArticlesLoaded",
            Self::TriageArticlesLoadProgress { .. } => "TriageArticlesLoadProgress",
            Self::TriageArticlesLoadFailed { .. } => "TriageArticlesLoadFailed",
            Self::BriefingCheckpointLoaded { .. } => "BriefingCheckpointLoaded",
            Self::BriefingCheckpointMissing => "BriefingCheckpointMissing",
            Self::BriefingCheckpointMalformed { .. } => "BriefingCheckpointMalformed",
            Self::BriefingCheckpointLoadFailed { .. } => "BriefingCheckpointLoadFailed",
            Self::BatchArchiveConfigured { .. } => "BatchArchiveConfigured",
            Self::ArchiveTargetObserved { .. } => "ArchiveTargetObserved",
            Self::PortfolioRecordSaved { .. } => "PortfolioRecordSaved",
            Self::BatchArchiveInterrupted => "BatchArchiveInterrupted",
            Self::BatchArchiveRequested { .. } => "BatchArchiveRequested",
            Self::BatchArchivePrepared { .. } => "BatchArchivePrepared",
            Self::BatchArchivePublished { .. } => "BatchArchivePublished",
            Self::BatchArchivePublicationFailed { .. } => "BatchArchivePublicationFailed",
            Self::BriefingCheckpointSaveSucceeded { .. } => "BriefingCheckpointSaveSucceeded",
            Self::BriefingCheckpointSaveRecovered { .. } => "BriefingCheckpointSaveRecovered",
            Self::BriefingCheckpointSaveFailed { .. } => "BriefingCheckpointSaveFailed",
            Self::BriefingCheckpointSet(..) => "BriefingCheckpointSet",
            Self::ProcessingConfigurationLoaded { .. } => "ProcessingConfigurationLoaded",
            Self::ProcessingConfigurationFailed { .. } => "ProcessingConfigurationFailed",
            Self::PromptContextsLoaded { .. } => "PromptContextsLoaded",
            Self::PromptContextsLoadFailed { .. } => "PromptContextsLoadFailed",
            Self::PromptTemplateFilesLoaded => "PromptTemplateFilesLoaded",
            Self::LlmMetadataLoaded { .. } => "LlmMetadataLoaded",
            Self::AiAvailabilityDetected { .. } => "AiAvailabilityDetected",
            Self::StoredKeyStatusDetected { .. } => "StoredKeyStatusDetected",
            Self::SummaryCacheHydrated { .. } => "SummaryCacheHydrated",
            Self::SignalCandidateCacheLoaded { .. } => "SignalCandidateCacheLoaded",
            Self::SignalCandidateOverridesSaved { .. } => "SignalCandidateOverridesSaved",
            Self::SignalCandidateOverridesLoaded { .. } => "SignalCandidateOverridesLoaded",
            Self::TriageCacheHydrated { .. } => "TriageCacheHydrated",
            Self::OpenInBrowserClicked => "OpenInBrowserClicked",
            Self::ImportSavedWebpagesRequested { .. } => "ImportSavedWebpagesRequested",
            Self::ImportSavedWebpagesCompleted { .. } => "ImportSavedWebpagesCompleted",
            Self::ImportSavedWebpagesFailed { .. } => "ImportSavedWebpagesFailed",
        }
    }

    pub fn tick_at(now: DateTime<Utc>) -> Self {
        Self::Tick { now }
    }
}

/// Result payload returned by the LLM worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LlmResultKind {
    Success {
        output_json: String,
        input_tokens: u32,
        output_tokens: u32,
        prompt_version: PromptVersion,
        /// Provider-resolved model string (may be a dated variant like `gpt-5.4-mini-2026-03-17`).
        /// Do NOT use for cache key construction; use the canonical alias captured at enqueue time.
        resolved_model: String,
    },
    ValidationFailed {
        reason: String,
        raw_response: String,
    },
    QuotaExhausted {
        reason: String,
        origin: QuotaOrigin,
    },
    /// Provider refused the call with a rate-limit response (HTTP 429 that is
    /// not insufficient_quota). Kept distinct from Failed so the reducer can
    /// detect systemic provider refusal and stop the run.
    RateLimited {
        reason: String,
    },
    /// The provider denied access for this key or account (HTTP 401 or 403).
    AccessRefused {
        reason: String,
    },
    SystemFailure {
        reason: SystemFailureReason,
    },
    Failed {
        reason: String,
    },
}

/// A rejected command can be the last reply before the forwarder drains.
/// Distinguish that from a task fault on a worker still taking requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemFailureReason {
    Request {
        kind: SystemFailureKind,
        detail: String,
    },
    WorkerFault {
        stopping: bool,
    },
    WorkerUnavailable,
    WorkerStopped(String),
}

impl SystemFailureReason {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Request { kind, .. } => kind.to_string(),
            Self::WorkerFault { .. } => SystemFailureKind::WorkerFault.to_string(),
            Self::WorkerUnavailable => "AI worker unavailable".into(),
            Self::WorkerStopped(_) => "AI worker stopped".into(),
        }
    }

    pub(crate) fn message(&self) -> &str {
        match self {
            Self::WorkerFault { .. } => "AI worker fault",
            Self::WorkerUnavailable => "AI worker unavailable",
            Self::Request { detail, .. } | Self::WorkerStopped(detail) => detail,
        }
    }
}
