//! Builds everything the window shows from the current state.

mod candidate_rows;
mod job_list;
#[cfg(test)]
mod tests;

use super::{AppState, StoredKeyState};
use crate::archive_display::ArchiveCoverage;
use crate::preview::format_summary_for_preview;
use crate::view_model::{AppViewModel, RightPaneView};

pub(super) use job_list::{is_since_checkpoint, is_within_recent_window};

fn stored_key_label(status: StoredKeyState) -> &'static str {
    match status {
        StoredKeyState::Found => "found",
        StoredKeyState::Missing => "missing",
        StoredKeyState::Unreadable => "unreadable",
        StoredKeyState::NotRequested => "not requested",
    }
}

const RUNTIME_STATE_DISABLED_REASON: &str =
    "Run, Resume, Add URLs and Archive are off, because without the saved list the Harvester could fetch articles again.";

impl AppState {
    pub fn view(&self) -> AppViewModel {
        self.build_view()
    }

    fn build_view(&self) -> AppViewModel {
        let summary_lookup = self.build_summary_lookup();

        let signal_candidate_rows = self.build_signal_candidate_rows();
        let desktop_job_list = self.build_desktop_job_list_view(
            &signal_candidate_rows,
            self.jobs_search_query(),
            &summary_lookup,
        );
        let ai_unavailable_message = self.ai_unavailable_message();

        let stop_finish_button = self.stop_finish_button_state();
        let archive_display = self.archive_display_counts();
        let archive_partial_coverage = match archive_display.coverage() {
            ArchiveCoverage::CacheDerived {
                triaged,
                actionable_total,
            } if *triaged > 0 => Some(crate::ArchivePartialCoverageView {
                triaged: *triaged,
                actionable_total: *actionable_total,
            }),
            ArchiveCoverage::LiveComplete | ArchiveCoverage::CacheDerived { .. } => None,
        };

        let archive_meter = self.archive_meter_view();
        let run_state = self.run_state();
        let runtime_state_disabled_reason = self
            .runtime_state_actions_blocked()
            .then(|| RUNTIME_STATE_DISABLED_REASON.to_string());
        let runtime_state_unavailable_message =
            self.runtime_state_unavailable_notice().map(|notice| {
                match &runtime_state_disabled_reason {
                    Some(reason) => format!("{notice} {reason}"),
                    None => notice.to_owned(),
                }
            });
        let run_idle = matches!(run_state, crate::RunState::Idle);
        let unfinished_work = self.unfinished_work().clone();
        let resume_disabled_reason = if runtime_state_disabled_reason.is_some() {
            runtime_state_disabled_reason.clone()
        } else if !run_idle {
            Some(match run_state {
                crate::RunState::Active => "A run is already in progress.".to_string(),
                crate::RunState::Stopping { .. } => {
                    "The current run is still stopping.".to_string()
                }
                crate::RunState::Idle => unreachable!(),
            })
        } else if !self.triage_ai_available() {
            Some(
                ai_unavailable_message
                    .clone()
                    .unwrap_or_else(|| "AI is unavailable.".to_string()),
            )
        } else {
            match &unfinished_work {
                crate::UnfinishedWork::Unknown => {
                    Some("Unfinished work is not known yet.".to_string())
                }
                crate::UnfinishedWork::Known(summary) if summary.articles_with_work == 0 => {
                    Some("There is no unfinished work to process.".to_string())
                }
                crate::UnfinishedWork::Known(_) => None,
            }
        };
        let resume_enabled = resume_disabled_reason.is_none();
        let reprocess_notice = (!matches!(run_state, crate::RunState::Idle))
            .then(|| self.reprocess_notice())
            .flatten()
            .map(
                |(articles, estimated_calls)| crate::view_model::ReprocessNoticeView {
                    articles,
                    estimated_calls,
                },
            );
        let archive_disabled_reason = runtime_state_disabled_reason.clone().or_else(|| {
            if !self.export_available() {
                Some("Archive is available when the run has finished.".into())
            } else if self.archive_export_in_flight.is_some() {
                Some("An archive export is already running.".into())
            } else {
                None
            }
        });
        AppViewModel {
            job_count: self.jobs.len(),
            downloaded_article_count: self
                .jobs
                .values()
                .filter(|job| job.outcome == Some(crate::JobResultKind::Success))
                .count(),
            desktop_job_list,
            last_paste_stats: self.last_paste_stats.clone(),
            archive_meter,
            archive_partial_coverage,
            stop_finish_button,
            signal_candidate_rows,
            ai_unavailable_message,
            // No launcher asked for stored keys: the header stays silent.
            key_status_line: self
                .stored_key_status
                .filter(|status| {
                    *status != (StoredKeyState::NotRequested, StoredKeyState::NotRequested)
                })
                .map(|(openai, brave)| {
                    format!(
                        "Keys: OpenAI {}, Brave {}",
                        stored_key_label(openai),
                        stored_key_label(brave)
                    )
                }),
            run_progress: self.run_progress_view(),
            add_urls_enabled: runtime_state_disabled_reason.is_none(),
            archive_enabled: archive_disabled_reason.is_none(),
            archive_disabled_reason,
            archive_export_notice: self.archive_export_notice.clone(),
            run_state,
            run_completion_notice: self.run_completion_notice.clone(),
            run_enabled: run_idle && runtime_state_disabled_reason.is_none(),
            run_disabled_reason: runtime_state_disabled_reason,
            resume_enabled,
            resume_disabled_reason,
            unfinished_work,
            reprocess_notice,
            runtime_state_unavailable_message,
            checkpoint_status_message: self.checkpoint_status_with_blacklist_notice(),
            llm_quota: crate::build_llm_quota_view(self.llm_quota()),
            right_pane: self.build_right_pane_view(),
        }
    }

    fn checkpoint_status_with_blacklist_notice(&self) -> Option<String> {
        let status = self
            .briefing_checkpoint_status_message
            .as_deref()
            .or(self.briefing_checkpoint_notice.as_deref())
            .or(self.runtime_state_notice.as_deref());
        match (status, self.blacklist_notice()) {
            (Some(status), Some(notice)) => Some(format!("{status} {notice}")),
            (status, notice) => status.or(notice).map(str::to_owned),
        }
    }

    fn build_right_pane_view(&self) -> RightPaneView {
        let summary_markdown = self
            .ui
            .selected_job_id()
            .and_then(|job_id| self.jobs.get(&job_id))
            .and_then(|job| self.current_summary_for_url(&job.url))
            .map(format_summary_for_preview);
        RightPaneView { summary_markdown }
    }
}
