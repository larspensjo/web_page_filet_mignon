use std::collections::HashMap;
use std::path::PathBuf;

use harvester_engine::llm::prompt::{PromptId, PromptVersion};
use harvester_engine::{ArchiveDocAnnotations, ArchiveWindow};
use serde::{Deserialize, Serialize};

use crate::morning_archive::{CheckpointWrite, ExternalArchiveTarget, PortfolioRecord};

/// The reducer-owned runtime projection written by the persistence worker.
/// Capturing it while reducing keeps the host from reading state out of band.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistenceSnapshot {
    pub completed: Vec<crate::SlimJobRecord>,
    pub pending_intake: Vec<String>,
    pub blacklist: crate::blacklist::BlacklistState,
    pub fetch_time_recovery_done: bool,
    pub job_list_mode: Option<crate::JobListMode>,
    pub selected_article_url: Option<String>,
}

impl PersistenceSnapshot {
    pub fn from_history(base: &crate::RuntimeStateSnapshot) -> Self {
        Self {
            completed: base
                .jobs
                .iter()
                .map(|job| crate::SlimJobRecord {
                    url: job.url.clone(),
                    final_url: job.final_url.clone(),
                    tokens: job.tokens,
                    bytes: job.bytes,
                    fetched_utc: job.fetched_utc.clone(),
                })
                .collect(),
            pending_intake: base.pending_intake.clone(),
            blacklist: Default::default(),
            fetch_time_recovery_done: base.fetch_time_recovery_done,
            job_list_mode: base.job_list_mode,
            selected_article_url: base.selected_article_url.clone(),
        }
    }

    pub fn capture(state: &crate::AppState) -> Self {
        // Merge on every reducer capture, including recovery before any arrivals.
        // Resume can clear the live selection, so retain the entire import base.
        let mut snapshot = if let Some(base) = &state.import_history {
            let mut snapshot = Self::from_history(base);
            snapshot
                .pending_intake
                .extend_from_slice(state.pending_intake_urls());
            snapshot
                .completed
                .extend(state.slim_completed_jobs_snapshot());
            snapshot.fetch_time_recovery_done = state.fetch_time_recovery_done;
            snapshot.blacklist = state.blacklist().clone();
            snapshot
        } else {
            Self {
                completed: state.slim_completed_jobs_snapshot(),
                pending_intake: state.pending_intake_urls().to_vec(),
                blacklist: state.blacklist().clone(),
                fetch_time_recovery_done: state.fetch_time_recovery_done,
                job_list_mode: Some(state.job_list_mode()),
                selected_article_url: state.remembered_article_url(),
            }
        };
        // Sources already consider these URLs seen. Keep their retry copies on
        // disk only, so a second Full run cannot re-admit live downloads.
        snapshot
            .pending_intake
            .extend(state.unstarted_download_urls().cloned());
        let mut known = std::collections::HashSet::new();
        snapshot.pending_intake.retain(|url| {
            let key = crate::normalize_url_for_dedupe(url);
            !key.is_empty() && known.insert(key)
        });
        snapshot
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Append to the private record of where links came from and what became of them.
    RecordActivity {
        records: Vec<crate::ActivityRecord>,
    },
    LogUnexpectedDownloadDeferral {
        job_id: crate::JobId,
        url: String,
    },
    LoadArticleLinks {
        job_id: crate::JobId,
        url: String,
    },
    StoreArticleLinks {
        url: String,
        links: Vec<harvester_engine::ExtractedLink>,
    },
    EnqueueUrl {
        job_id: crate::JobId,
        url: String,
    },
    LoadProcessingConfiguration {
        request_id: u64,
        require_triage_context: bool,
    },
    ResetCorpusScanIndex,
    LoadArticlesForTriage {
        membership: harvester_engine::MorningMembership,
        held: Vec<harvester_engine::HeldArticle>,
        request_id: u64,
        ordered_entries: Vec<harvester_engine::TriageLoadEntry>,
        since_utc: Option<chrono::DateTime<chrono::Utc>>,
    },
    LoadPromptContexts,
    LoadPromptTemplateFiles,
    LoadLlmMetadata,
    PollAllSources,
    RequestLlmCompletion {
        request_id: u64,
        prompt_id: PromptId,
        prompt_version: Option<PromptVersion>,
        input_content: String,
        context: Vec<(String, String)>,
        /// Extra key-value pairs inserted as individual template variables ({{key}}).
        /// NOT concatenated into the {{context}} block.
        extra_template_vars: Vec<(String, String)>,
    },
    SaveResults {
        records: Vec<crate::SavedResult>,
    },
    FlushResults,
    StartSession,
    /// A new pipeline run began; the download engine and the LLM worker start
    /// their per-run URL and model-usage allowances from zero.
    ResetRunQuotas,
    StopFinish {
        policy: StopPolicy,
    },
    ArchiveRequested {
        request_id: u64,
        basename: String,
        external: Option<ExternalArchiveTarget>,
        ordered_urls: Vec<String>,
        window: ArchiveWindow,
        requested_checkpoint: Option<chrono::DateTime<chrono::Utc>>,
        use_summaries: bool,
        summaries: HashMap<String, String>,
        annotations: HashMap<String, ArchiveDocAnnotations>,
        priority_snapshot: HashMap<String, u8>,
        folds: harvester_engine::ArchiveFoldReport,
    },
    PublishPreparedArchive {
        request_id: u64,
    },
    OpenArchiveDialog {
        request_id: u64,
        article_count: usize,
        since_utc: Option<chrono::DateTime<chrono::Utc>>,
        portfolio_record: Option<PortfolioRecord>,
        default_basename: String,
        pending_pre_triage_count: usize,
        token_estimates: crate::ArchiveTokenEstimates,
        signal_candidate_default: crate::signal_candidate::SignalCandidateDialogDefault,
        signal_candidate_count: usize,
        signal_candidate_scoring_done: u32,
        signal_candidate_scoring_total: u32,
        signal_candidate_token_estimates: crate::ArchiveTokenEstimates,
    },
    ShowArchiveDialog {
        request_id: u64,
        article_count: usize,
        since_utc: Option<chrono::DateTime<chrono::Utc>>,
        portfolio_start_utc: Option<chrono::DateTime<chrono::Utc>>,
        default_basename: String,
        default_file_exists: bool,
        export_dir: PathBuf,
        pending_pre_triage_count: usize,
        token_estimates: crate::ArchiveTokenEstimates,
        signal_candidate_default: crate::signal_candidate::SignalCandidateDialogDefault,
        signal_candidate_count: usize,
        signal_candidate_excluded_count: usize,
        full_archive_excluded_count: usize,
        signal_candidate_scored_count: u32,
        signal_candidate_failed_count: u32,
        signal_candidate_scoring_done: u32,
        signal_candidate_scoring_total: u32,
        signal_candidate_token_estimates: crate::ArchiveTokenEstimates,
    },
    PersistSignalCandidateOverrides {
        overrides: Vec<crate::SignalOverride>,
    },
    /// Load the briefing time checkpoint from disk at startup.
    LoadBriefingCheckpoint,
    ObserveArchiveTarget {
        target: PathBuf,
    },
    SavePortfolioRecord {
        save_id: u64,
        target_key: String,
        record: PortfolioRecord,
        checkpoint: CheckpointWrite,
    },
    /// Save (or clear) the briefing time checkpoint.
    SaveBriefingCheckpoint {
        save_id: u64,
        since_utc: Option<chrono::DateTime<chrono::Utc>>,
    },
    /// Open a URL in the user's default web browser.
    OpenUrlInBrowser {
        url: String,
    },

    // --- Import saved webpages ---
    /// Scan and import browser-saved .htm/.html files from `dir`.
    /// The effect runner resolves the archive dir from its own `RuntimePaths`.
    ImportSavedWebpages {
        dir: PathBuf,
        request_id: u64,
    },
    /// Persist the Tauri desktop window's logical inner dimensions to disk.
    PersistDesktopWindowSize {
        width: i32,
        height: i32,
    },
    /// Persist the reducer-owned runtime projection through the effect runner.
    PersistRuntimeState {
        snapshot: PersistenceSnapshot,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopPolicy {
    Finish,
    Immediate,
}
