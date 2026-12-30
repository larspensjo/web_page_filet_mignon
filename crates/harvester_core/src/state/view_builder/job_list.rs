//! The article list: which articles it shows, in what order, and what each row says.

use std::cmp::Ordering;

use chrono::{DateTime, Duration, Utc};

use super::super::{map_job_filter_status, AppState, JobState};
use crate::briefing::ArticleSummaryResult;
use crate::pre_triage_filter::PreTriagePhase;
use crate::tabs::JobListMode;
use crate::triage::TriagePhase;
use crate::view_model::{
    DesktopJobListView, JobFilterStatus, JobListRowView, JobRowView, SelectedJobView,
    SelectedJobVisibility, SignalCandidateRow, TriageAnnotationView, DESKTOP_JOB_LIST_MAX_ROWS,
    DESKTOP_JOB_LIST_RECENT_WINDOW_HOURS,
};

fn compare_desktop_job_rows(left: &JobListRowView, right: &JobListRowView) -> Ordering {
    match (&left.triage_annotation, &right.triage_annotation) {
        (Some(left_annotation), Some(right_annotation)) => right_annotation
            .priority
            .cmp(&left_annotation.priority)
            .then_with(|| left.job_id.cmp(&right.job_id)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.job_id.cmp(&right.job_id),
    }
}

impl AppState {
    fn enrich_job_view_metadata(
        &self,
        job_id: crate::JobId,
        job: &JobState,
        since: Option<chrono::DateTime<chrono::Utc>>,
        show_filter_status: bool,
        summary_lookup: &SummaryLookup,
    ) -> JobViewMetadata {
        let is_since_checkpoint = is_since_checkpoint(job, since);
        let triage_annotation = self
            .saved_results_for_url(&job.url)
            .and_then(|entry| entry.triage.as_ref().map(|(_, result)| result))
            .map(|result| TriageAnnotationView {
                priority: result.priority,
                category: result.category.clone(),
                tags: result.tags.clone(),
            });
        let (has_summary, summary_title, summary_tokens) = summary_lookup
            .summary_for_job(self, job)
            .map(|summary| {
                (
                    true,
                    Some(summary.title.clone()),
                    Some(summary.output_tokens),
                )
            })
            .unwrap_or((false, None, None));
        let filter_status = show_filter_status
            .then(|| {
                self.pre_triage
                    .entry_for_url(&job.url)
                    .map(map_job_filter_status)
            })
            .flatten();
        let has_analysis = has_summary
            || triage_annotation.is_some()
            || matches!(
                filter_status,
                Some(JobFilterStatus::HardExcluded { .. })
                    | Some(JobFilterStatus::ReviewNeeded { .. })
            );
        JobViewMetadata {
            job_id,
            is_since_checkpoint,
            triage_annotation,
            has_summary,
            summary_title,
            summary_tokens,
            filter_status,
            has_analysis,
        }
    }

    fn materialize_job_row(&self, metadata: &JobViewMetadata) -> JobRowView {
        let job = self
            .jobs
            .get(&metadata.job_id)
            .expect("job metadata derives from the current state");
        let mut row = job.to_view(metadata.job_id, metadata.is_since_checkpoint);
        metadata.apply_to(&mut row);
        row
    }

    pub(super) fn build_summary_lookup(&self) -> SummaryLookup<'_> {
        SummaryLookup { state: self }
    }

    fn select_desktop_job_rows(
        &self,
        query_lower: &str,
        summary_lookup: &SummaryLookup,
    ) -> DesktopJobSelection {
        let mode = self.job_list_mode();
        if mode == JobListMode::Results {
            return DesktopJobSelection::default();
        }
        let since = self.briefing_since_utc();
        let window_start = self
            .last_observed_utc()
            .map(|now| now - Duration::hours(DESKTOP_JOB_LIST_RECENT_WINDOW_HOURS));
        let time_reference_known = match mode {
            JobListMode::SinceCheckpoint => since.is_some(),
            JobListMode::Last24Hours => window_start.is_some(),
            JobListMode::Results => false,
        };
        let mut selection = DesktopJobSelection {
            hidden_without_fetch_time: if time_reference_known {
                self.jobs
                    .values()
                    .filter(|job| {
                        job.outcome == Some(crate::JobResultKind::Success)
                            && job.fetched_utc.is_none()
                    })
                    .count()
            } else {
                0
            },
            ..Default::default()
        };
        let selected_id = self.ui.selected_job_id();
        for (job_id, job) in &self.jobs {
            let in_scope = match mode {
                JobListMode::SinceCheckpoint => is_since_checkpoint(job, since),
                JobListMode::Last24Hours => is_within_recent_window(job, window_start),
                JobListMode::Results => false,
            };
            if !in_scope {
                continue;
            }
            if selected_id == Some(*job_id) {
                selection.selected_in_scope = true;
            }
            if !query_lower.is_empty()
                && !job_matches_search_query(
                    &job.url,
                    summary_lookup
                        .summary_for_job(self, job)
                        .map(|summary| summary.title.as_str()),
                    query_lower,
                )
            {
                continue;
            }
            if selected_id == Some(*job_id) {
                selection.selected_matches_query = true;
            }
            selection.emitted.push(DesktopJobSelectionRow {
                job_id: *job_id,
                fetched_utc: job.fetched_utc,
            });
        }
        selection.searched_count = selection.emitted.len();
        if selection.emitted.len() > DESKTOP_JOB_LIST_MAX_ROWS {
            let order = |left: &DesktopJobSelectionRow, right: &DesktopJobSelectionRow| {
                fetched_descending(left.fetched_utc, right.fetched_utc)
                    .then_with(|| right.job_id.cmp(&left.job_id))
            };
            selection
                .emitted
                .select_nth_unstable_by(DESKTOP_JOB_LIST_MAX_ROWS, order);
            selection.emitted.truncate(DESKTOP_JOB_LIST_MAX_ROWS);
            selection.emitted.sort_unstable_by_key(|row| row.job_id);
        }
        selection.selected_emitted = selection
            .emitted
            .iter()
            .any(|row| Some(row.job_id) == selected_id);
        selection
    }

    fn show_filter_status(&self) -> bool {
        matches!(
            self.pre_triage.phase(),
            PreTriagePhase::Reviewing | PreTriagePhase::ReadyToTriage
        )
    }

    pub fn triage_reorder_suppressed(&self) -> bool {
        matches!(self.triage.phase(), TriagePhase::Triaging)
    }

    pub(super) fn build_desktop_job_list_view(
        &self,
        signal_candidate_rows: &[SignalCandidateRow],
        query: &str,
        summary_lookup: &SummaryLookup,
    ) -> DesktopJobListView {
        let mode = self.job_list_mode();
        let query = query.to_string();
        let query_lower = query.to_lowercase();
        let selection = self.select_desktop_job_rows(&query_lower, summary_lookup);
        let since = self.briefing_since_utc();
        let show_filter_status = self.show_filter_status();
        let mut rows = selection
            .emitted
            .iter()
            .map(|selected| {
                let job = self
                    .jobs
                    .get(&selected.job_id)
                    .expect("selection derives from the current state");
                let metadata = self.enrich_job_view_metadata(
                    selected.job_id,
                    job,
                    since,
                    show_filter_status,
                    summary_lookup,
                );
                JobListRowView::from_row(&self.materialize_job_row(&metadata), selected.fetched_utc)
            })
            .collect::<Vec<_>>();
        if !self.triage_reorder_suppressed() {
            rows.sort_unstable_by(compare_desktop_job_rows);
        }
        let scoped_count = selection.searched_count;
        let visible_count = rows.len();
        let selected_job = self.ui.selected_job_id().and_then(|selected_job_id| {
            let job = self.jobs.get(&selected_job_id)?;
            let list_visibility = match mode {
                JobListMode::Results => {
                    if signal_candidate_rows
                        .iter()
                        .any(|candidate| candidate.job_id == selected_job_id)
                    {
                        SelectedJobVisibility::Visible
                    } else {
                        SelectedJobVisibility::OutsideScope
                    }
                }
                JobListMode::SinceCheckpoint | JobListMode::Last24Hours => {
                    if !selection.selected_in_scope {
                        SelectedJobVisibility::OutsideScope
                    } else if !selection.selected_matches_query {
                        SelectedJobVisibility::QueryMismatch
                    } else if !selection.selected_emitted {
                        SelectedJobVisibility::Capped
                    } else {
                        SelectedJobVisibility::Visible
                    }
                }
            };
            let metadata = self.enrich_job_view_metadata(
                selected_job_id,
                job,
                since,
                show_filter_status,
                summary_lookup,
            );
            Some(SelectedJobView::from_row(
                &self.materialize_job_row(&metadata),
                job.fetched_utc,
                list_visibility,
            ))
        });

        DesktopJobListView {
            mode,
            query,
            rows,
            selected_job,
            scoped_count,
            visible_count,
            truncated: scoped_count > visible_count,
            hidden_without_fetch_time: selection.hidden_without_fetch_time,
        }
    }
}

#[derive(Clone)]
struct JobViewMetadata {
    job_id: crate::JobId,
    is_since_checkpoint: bool,
    triage_annotation: Option<TriageAnnotationView>,
    has_summary: bool,
    summary_title: Option<String>,
    summary_tokens: Option<u32>,
    filter_status: Option<JobFilterStatus>,
    has_analysis: bool,
}

pub(super) struct SummaryLookup<'a> {
    state: &'a AppState,
}

impl<'a> SummaryLookup<'a> {
    fn summary_for_job(
        &self,
        _state: &AppState,
        job: &JobState,
    ) -> Option<&'a ArticleSummaryResult> {
        self.state.current_summary_for_url(&job.url)
    }
}

#[derive(Default)]
struct DesktopJobSelection {
    selected_in_scope: bool,
    selected_matches_query: bool,
    selected_emitted: bool,
    emitted: Vec<DesktopJobSelectionRow>,
    searched_count: usize,
    hidden_without_fetch_time: usize,
}

struct DesktopJobSelectionRow {
    job_id: crate::JobId,
    fetched_utc: Option<chrono::DateTime<chrono::Utc>>,
}

pub(in crate::state) fn is_since_checkpoint(job: &JobState, since: Option<DateTime<Utc>>) -> bool {
    match (job.fetched_utc, since) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(fetched), Some(checkpoint)) => fetched >= checkpoint,
    }
}

pub(in crate::state) fn is_within_recent_window(
    job: &JobState,
    window_start: Option<DateTime<Utc>>,
) -> bool {
    match (job.fetched_utc, window_start) {
        (Some(fetched), Some(window_start)) => fetched >= window_start,
        _ => false,
    }
}

fn fetched_descending(
    left: Option<chrono::DateTime<chrono::Utc>>,
    right: Option<chrono::DateTime<chrono::Utc>>,
) -> std::cmp::Ordering {
    match (left, right) {
        (Some(left), Some(right)) => right.cmp(&left),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

impl JobViewMetadata {
    fn apply_to(&self, row: &mut JobRowView) {
        row.triage_annotation = self.triage_annotation.clone();
        row.has_summary = self.has_summary;
        row.summary_title = self.summary_title.clone();
        row.summary_tokens = self.summary_tokens;
        row.filter_status = self.filter_status.clone();
        row.has_analysis = self.has_analysis;
    }
}

fn job_matches_search_query(url: &str, summary_title: Option<&str>, query_lower: &str) -> bool {
    query_lower.is_empty()
        || summary_title.is_some_and(|title| title.to_lowercase().contains(query_lower))
        || url.to_lowercase().contains(query_lower)
}
