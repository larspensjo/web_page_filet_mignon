use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

/// The fixed ordered stages rendered by the desktop run timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipelineStage {
    ScanningSources,
    DownloadingArticles,
    LoadingArticles,
    Triaging,
    Summarizing,
    ScoringSignals,
}

impl PipelineStage {
    pub const ALL: [Self; 6] = [
        Self::ScanningSources,
        Self::DownloadingArticles,
        Self::LoadingArticles,
        Self::Triaging,
        Self::Summarizing,
        Self::ScoringSignals,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::ScanningSources => 0,
            Self::DownloadingArticles => 1,
            Self::LoadingArticles => 2,
            Self::Triaging => 3,
            Self::Summarizing => 4,
            Self::ScoringSignals => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageStatus {
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageRecord {
    pub status: StageStatus,
    pub completed: u32,
    /// Settled without a model request this run; always <= completed; zero for
    /// stages without model work. An item judged new work at admission stays new
    /// work even if it later settles from a result produced earlier in this run.
    pub reused: u32,
    pub failed: u32,
    /// Settled by the download limit and held for the next Full run.
    pub deferred: u32,
    pub total: u32,
    pub total_is_final: bool,
    pub started_at_utc: Option<DateTime<Utc>>,
    pub ended_at_utc: Option<DateTime<Utc>>,
}

impl Default for StageRecord {
    fn default() -> Self {
        Self {
            status: StageStatus::Pending,
            completed: 0,
            reused: 0,
            failed: 0,
            deferred: 0,
            total: 0,
            total_is_final: false,
            started_at_utc: None,
            ended_at_utc: None,
        }
    }
}

impl StageRecord {
    pub(crate) fn settled_count(&self) -> u32 {
        self.completed
            .saturating_add(self.failed)
            .saturating_add(self.deferred)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivityOutcome {
    Started,
    Succeeded,
    Deferred,
    Failed { reason: String },
    Skipped { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub seq: u64,
    pub url: String,
    pub title: Option<String>,
    pub stage: PipelineStage,
    pub outcome: ActivityOutcome,
}

/// Measurement-derived, not a proposal: at 200 the feed added ~49 KB to every
/// envelope and held the desktop page two generations behind, failing the
/// probe's `latency_ms_p95 < 100` gate. See docs/DecisionLog.md (2026-09-08).
pub const ACTIVITY_FEED_CAPACITY: usize = 50;
pub(crate) const ACTIVITY_REASON_MAX_CHARS: usize = 200;

/// Run-level facts alongside the stage counters. A partial poll failure is
/// reported for context but does not by itself make the run a failure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunFailures {
    pub all_sources_failed: bool,
    pub source_failure_message: Option<String>,
    pub processing_failure: Option<String>,
    pub halt_notice: Option<String>,
    pub ai_stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunProgress {
    pub(crate) run_id: u64,
    pub(crate) started_at_utc: Option<DateTime<Utc>>,
    pub(crate) stages: [StageRecord; 6],
    pub(crate) activity: VecDeque<ActivityEntry>,
    pub(crate) next_seq: u64,
    pub(crate) signal_completed_at_reset: usize,
    pub(crate) signal_failed_at_reset: u32,
    pub(crate) signal_enqueued_at_reset: u32,
    pub(crate) download_started_job_ids: BTreeSet<crate::JobId>,
    pub(crate) download_finished_job_ids: BTreeSet<crate::JobId>,
    /// URLs held for retry by the cap, including manual jobs outside the poll tracker.
    pub(crate) downloads_deferred: u32,
    /// Sources that failed to poll this run, with their error, in arrival order.
    pub(crate) source_failures: Vec<(String, String)>,
    pub(crate) processing_failure: Option<String>,
    pub(crate) ai_stopped: bool,
    pub(crate) settled_halt_notice: Option<String>,
    pub(crate) terminal: bool,
}

const SOURCE_FAILURE_GROUPS_SHOWN: usize = 3;
const SOURCE_FAILURE_NAMES_SHOWN: usize = 2;

#[derive(Clone, Copy, Default)]
pub(crate) struct StageCounts {
    pub completed: u32,
    pub failed: u32,
    pub total: u32,
    pub reused: u32,
}

impl RunProgress {
    /// Stable identifier of the reducer-owned run, for host-boundary observation.
    pub fn run_id(&self) -> u64 {
        self.run_id
    }

    pub fn is_terminal(&self) -> bool {
        self.terminal
    }

    /// Includes held URLs outside the source poll tracker.
    pub fn downloads_deferred(&self) -> u32 {
        self.downloads_deferred
    }

    pub fn download_deferral_message(&self) -> Option<String> {
        let count = self.downloads_deferred;
        (count > 0).then(|| {
            let noun = if count == 1 { "URL" } else { "URLs" };
            format!(
                "{count} {noun} held for the next Full run because the download limit was reached."
            )
        })
    }

    pub(crate) fn new(
        run_id: u64,
        started_at_utc: Option<DateTime<Utc>>,
        signal_completed_at_reset: usize,
        signal_failed_at_reset: u32,
        signal_enqueued_at_reset: u32,
    ) -> Self {
        Self {
            run_id,
            started_at_utc,
            stages: std::array::from_fn(|_| StageRecord::default()),
            activity: VecDeque::with_capacity(ACTIVITY_FEED_CAPACITY),
            next_seq: 0,
            signal_completed_at_reset,
            signal_failed_at_reset,
            signal_enqueued_at_reset,
            download_started_job_ids: BTreeSet::new(),
            download_finished_job_ids: BTreeSet::new(),
            downloads_deferred: 0,
            source_failures: Vec::new(),
            processing_failure: None,
            ai_stopped: false,
            settled_halt_notice: None,
            terminal: false,
        }
    }

    pub(crate) fn stage_mut(&mut self, stage: PipelineStage) -> &mut StageRecord {
        &mut self.stages[stage.index()]
    }
    pub fn stage(&self, stage: PipelineStage) -> &StageRecord {
        &self.stages[stage.index()]
    }
    pub(crate) fn activate(
        &mut self,
        stage: PipelineStage,
        total: u32,
        now: Option<DateTime<Utc>>,
    ) {
        let record = self.stage_mut(stage);
        if matches!(record.status, StageStatus::Done | StageStatus::Failed) {
            return;
        }
        if matches!(record.status, StageStatus::Pending) {
            record.status = StageStatus::Active;
        }
        if total > 0 && record.started_at_utc.is_none() {
            record.started_at_utc = now;
        }
        record.total = record.total.max(total);
    }
    pub(crate) fn counts(
        &mut self,
        stage: PipelineStage,
        counts: StageCounts,
        now: Option<DateTime<Utc>>,
    ) {
        self.activate(stage, counts.total, now);
        let record = self.stage_mut(stage);
        record.completed = record.completed.max(counts.completed);
        record.failed = record.failed.max(counts.failed);
        record.total = record.total.max(counts.total);
        record.reused = record.reused.max(counts.reused);
    }
    pub(crate) fn finish(&mut self, stage: PipelineStage, now: Option<DateTime<Utc>>) {
        let record = self.stage_mut(stage);
        record.total_is_final = true;
        if matches!(record.status, StageStatus::Pending) {
            return;
        }
        if !matches!(record.status, StageStatus::Done | StageStatus::Failed) {
            record.status = if record.completed == 0 && record.failed > 0 {
                StageStatus::Failed
            } else {
                StageStatus::Done
            };
            record.ended_at_utc = now;
        }
    }
    pub(crate) fn stop(&mut self, now: Option<DateTime<Utc>>) {
        for stage in PipelineStage::ALL {
            let record = self.stage_mut(stage);
            record.total_is_final = true;
            if matches!(record.status, StageStatus::Active) {
                record.status = if record.completed == 0 && record.failed > 0 {
                    StageStatus::Failed
                } else {
                    StageStatus::Done
                };
                record.ended_at_utc = now;
            }
        }
        self.terminal = true;
    }
    pub(crate) fn begin_stopping(&mut self) {
        for stage in PipelineStage::ALL {
            let record = self.stage_mut(stage);
            record.total_is_final = true;
            if record.status == StageStatus::Active
                && record.total == 0
                && record.settled_count() == 0
            {
                record.status = StageStatus::Pending;
            }
        }
    }
    /// Summary of this run's failed sources, grouped by error, most common first.
    pub(crate) fn source_failure_message(&self) -> Option<String> {
        if self.source_failures.is_empty() {
            return None;
        }
        let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
        for (source, error) in &self.source_failures {
            match groups
                .iter_mut()
                .find(|(known, _)| *known == error.as_str())
            {
                Some((_, sources)) => sources.push(source),
                None => groups.push((error, vec![source])),
            }
        }
        groups.sort_by_key(|(_, sources)| std::cmp::Reverse(sources.len()));
        let failed = self.source_failures.len();
        let polled = self.stages[PipelineStage::ScanningSources.index()]
            .total
            .max(failed as u32);
        let mut message = format!("{failed} of {polled} sources failed.");
        for (error, sources) in groups.iter().take(SOURCE_FAILURE_GROUPS_SHOWN) {
            let error =
                harvester_engine::truncate_to_char_boundary(error, ACTIVITY_REASON_MAX_CHARS);
            let names = sources
                .iter()
                .take(SOURCE_FAILURE_NAMES_SHOWN)
                .copied()
                .collect::<Vec<_>>()
                .join(", ");
            let hidden = sources.len().saturating_sub(SOURCE_FAILURE_NAMES_SHOWN);
            let who = match (sources.len(), hidden) {
                (1, _) => names,
                (count, 0) => format!("{count} sources ({names})"),
                (count, hidden) => format!("{count} sources ({names} and {hidden} more)"),
            };
            message.push_str(&format!(" {error}: {who}."));
        }
        let other: usize = groups
            .iter()
            .skip(SOURCE_FAILURE_GROUPS_SHOWN)
            .map(|(_, sources)| sources.len())
            .sum();
        if other > 0 {
            message.push_str(&format!(" Other errors: {other} sources."));
        }
        Some(message)
    }

    pub(crate) fn settle(&mut self, now: Option<DateTime<Utc>>) {
        self.stop(now);
        for record in &mut self.stages {
            if record.status == StageStatus::Pending {
                record.status = StageStatus::Done;
                record.ended_at_utc = now;
            }
        }
    }
    pub(crate) fn push_activity(
        &mut self,
        url: String,
        title: Option<String>,
        stage: PipelineStage,
        outcome: ActivityOutcome,
    ) {
        if self.activity.len() == ACTIVITY_FEED_CAPACITY {
            self.activity.pop_front();
        }
        let entry = ActivityEntry {
            seq: self.next_seq,
            url,
            title,
            stage,
            outcome,
        };
        self.next_seq = self.next_seq.wrapping_add(1);
        self.activity.push_back(entry);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RunProgressView {
    pub stages: Vec<StageProgress>,
    pub run_active: bool,
    pub activity: Vec<ActivityEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageProgress {
    pub stage: PipelineStage,
    pub status: StageStatus,
    pub completed: u32,
    /// Settled without a model request this run; always <= completed; zero for
    /// stages without model work. An item judged new work at admission stays new
    /// work even if it later settles from a result produced earlier in this run.
    pub reused: u32,
    pub failed: u32,
    /// Settled by the download limit and held for the next Full run.
    pub deferred: u32,
    pub total: u32,
    pub total_is_final: bool,
    pub started_at_utc: Option<DateTime<Utc>>,
    pub ended_at_utc: Option<DateTime<Utc>>,
}

impl RunProgress {
    pub(crate) fn view(&self) -> RunProgressView {
        RunProgressView {
            stages: PipelineStage::ALL
                .into_iter()
                .map(|stage| {
                    let r = &self.stages[stage.index()];
                    StageProgress {
                        stage,
                        status: r.status,
                        completed: r.completed,
                        reused: r.reused,
                        failed: r.failed,
                        deferred: r.deferred,
                        total: r.total,
                        total_is_final: r.total_is_final,
                        started_at_utc: r.started_at_utc,
                        ended_at_utc: r.ended_at_utc,
                    }
                })
                .collect(),
            run_active: !self.terminal,
            activity: self.activity.iter().cloned().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineRunPhase {
    Idle,
    Requested,
    Stopping,
}

/// Export-facing lifecycle state for the current pipeline run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Idle,
    Active,
    Stopping { in_flight: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCompletionNotice {
    pub new_result_count: usize,
    pub completed_at_utc: DateTime<Utc>,
    /// Set when a worker failure or model dispatch halt ended AI work.
    pub ai_stopped_message: Option<String>,
    /// Set when sources failed to poll during the run, grouped by error.
    pub source_failure_message: Option<String>,
    /// Set when downloads were held for the next Full run.
    pub deferred_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PipelineActivity {
    pub poll_in_progress: usize,
    pub jobs_pending_or_in_flight: usize,
    pub pre_triage_loading: usize,
    pub intake_refresh_pending: bool,
    pub triage_pending_or_in_flight: usize,
    pub summary_pending_or_in_flight: usize,
    pub signal_pending_or_in_flight: usize,
    pub briefing_active: usize,
    pub import_in_flight: usize,
}

impl PipelineActivity {
    pub fn is_settled(&self) -> bool {
        !self.intake_refresh_pending
            && self.poll_in_progress == 0
            && self.jobs_pending_or_in_flight == 0
            && self.pre_triage_loading == 0
            && self.triage_pending_or_in_flight == 0
            && self.summary_pending_or_in_flight == 0
            && self.signal_pending_or_in_flight == 0
            && self.briefing_active == 0
            && self.import_in_flight == 0
    }
}
