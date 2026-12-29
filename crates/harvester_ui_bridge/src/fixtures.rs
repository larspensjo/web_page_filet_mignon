//! UI fixtures made by the real reducers: one list of snapshots, one of UI commands.

mod archive;
mod idle;
mod pipeline_run;
mod reducer_steps;
mod ui_review;

use harvester_core::{AiAvailability, AiUnavailableReason, AppState, Msg, StoredKeyState};

use crate::{project, SnapshotEnvelope, UiCommand};
use archive::{archive_command, archive_export_states, show_archive_dialog};
use idle::{idle_last_24_hours, idle_with_corpus, selected_fixture_state};
use pipeline_run::{
    completed_run_state, completed_run_state_with_source_failure, overlapping_active_stages,
    reprocess_notice_state, run_finished_with_download_deferral, run_in_progress_with_failures,
    run_in_progress_with_reused_results, run_stopped_by_ai_budget_state,
    stopped_with_unfinished_work, stopping_with_in_flight_work,
};
use reducer_steps::{add_llm_metadata, reduce, time};
use ui_review::{review_archive_states, review_snapshot_states};

pub fn named_snapshots() -> Vec<(&'static str, SnapshotEnvelope)> {
    let empty = reduce(AppState::new(), Msg::tick_at(time(0)));
    let hydrated_empty =
        add_llm_metadata(reduce(empty.clone(), Msg::RestoreCompletedJobs(Vec::new())));
    assert_eq!(
        hydrated_empty.startup_inputs().initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Empty
    );
    assert_eq!(
        hydrated_empty.startup_readiness(),
        harvester_core::StartupReadinessStatus::Ready
    );
    let with_corpus = idle_with_corpus(&empty);
    let (archive_working, archive_done, archive_failed) = archive_export_states(&with_corpus);
    let last_24_hours = idle_last_24_hours(&empty);
    let with_selection = selected_fixture_state(&empty);
    let run_in_progress = run_in_progress_with_failures();
    let run_finished = completed_run_state();
    let run_with_deferral = run_finished_with_download_deferral();
    let run_budget_stopped = run_stopped_by_ai_budget_state();
    let run_source_failures = completed_run_state_with_source_failure(true);
    assert!(run_source_failures
        .view()
        .run_completion_notice
        .is_some_and(|notice| notice.source_failure_message.is_some()));
    let overlapping_stages = overlapping_active_stages();
    let unfinished_work = idle_with_corpus(&empty);
    let stopping = stopping_with_in_flight_work();
    let stopped_unfinished = stopped_with_unfinished_work();
    let reprocessing = reprocess_notice_state();
    assert!(matches!(
        unfinished_work.unfinished_work(),
        harvester_core::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    assert!(unfinished_work.view().resume_enabled);
    assert!(matches!(
        stopping.run_state(),
        harvester_core::RunState::Stopping { in_flight: 1 }
    ));
    assert!(!stopping.view().archive_enabled);
    assert!(stopped_unfinished.view().archive_enabled);
    assert!(stopped_unfinished.view().resume_enabled);
    assert!(matches!(
        stopped_unfinished.unfinished_work(),
        harvester_core::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    assert!(!run_in_progress_with_failures().view().archive_enabled);
    assert!(reprocessing.view().reprocess_notice.is_some());
    let ai_unavailable = reduce(
        empty.clone(),
        Msg::AiAvailabilityDetected {
            availability: AiAvailability::Unavailable {
                reason: AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let with_stored_key_status = reduce(
        empty.clone(),
        Msg::StoredKeyStatusDetected {
            openai: StoredKeyState::Found,
            brave: StoredKeyState::Missing,
        },
    );
    let states = [
        ("idle_empty_corpus", empty),
        ("idle_empty_output_folder_started", hydrated_empty),
        ("idle_with_corpus", with_corpus),
        ("idle_last_24_hours", last_24_hours),
        ("idle_with_selection", with_selection),
        ("idle_with_stored_key_status", with_stored_key_status),
        ("run_in_progress_with_failures", run_in_progress),
        (
            "run_in_progress_with_reused_results",
            run_in_progress_with_reused_results(),
        ),
        ("run_finished_with_notice", run_finished),
        ("run_finished_with_download_deferral", run_with_deferral),
        ("run_stopped_by_ai_budget", run_budget_stopped),
        ("run_finished_with_source_failures", run_source_failures),
        ("ai_unavailable", ai_unavailable),
        ("overlapping_active_stages", overlapping_stages),
        ("unfinished_work_available", unfinished_work),
        ("stopping_with_in_flight_work", stopping),
        (
            "stopped_with_unfinished_work_export_enabled",
            stopped_unfinished,
        ),
        (
            "export_unavailable_during_run",
            run_in_progress_with_failures(),
        ),
        ("reprocess_notice", reprocessing),
        ("archive_export_working", archive_working),
        ("archive_export_done", archive_done),
        ("archive_export_failed", archive_failed),
    ];
    states
        .into_iter()
        .chain(review_snapshot_states())
        .map(|(name, state)| {
            use harvester_core::ArchiveMeterStatus as Status;
            let expected = match name {
                "idle_empty_corpus"
                | "idle_last_24_hours"
                | "idle_with_selection"
                | "idle_with_stored_key_status"
                | "ai_unavailable"
                | "run_finished_with_download_deferral" => Status::Loading,
                "run_finished_with_notice"
                | "run_finished_with_source_failures"
                | "run_in_progress_with_reused_results" => Status::Scored,
                "idle_empty_output_folder_started"
                | "idle_with_corpus"
                | "run_in_progress_with_failures"
                | "overlapping_active_stages"
                | "unfinished_work_available"
                | "stopping_with_in_flight_work"
                | "stopped_with_unfinished_work_export_enabled"
                | "export_unavailable_during_run"
                | "reprocess_notice"
                | "archive_export_working"
                | "archive_export_done"
                | "archive_export_failed"
                | "run_stopped_by_ai_budget" => Status::NotScoredYet,
                _ => ui_review::review_meter_status(name).unwrap_or_else(|| {
                    unreachable!("every named fixture must pin its meter status")
                }),
            };
            let view = state.view();
            assert_eq!(view.archive_meter.status, expected, "{name}");
            if name == "idle_empty_output_folder_started" {
                assert_eq!(view.archive_meter.selected_count, 0, "{name}");
                assert_eq!(view.archive_meter.token_estimate, 0, "{name}");
                assert_eq!(view.archive_meter.unsettled_count, 0, "{name}");
            }
            if matches!(
                name,
                "run_finished_with_notice"
                    | "run_finished_with_source_failures"
                    | "run_in_progress_with_reused_results"
            ) {
                assert_eq!(view.archive_meter.selected_count, 1, "{name}");
                assert_eq!(view.archive_meter.token_estimate, 5, "{name}");
            }
            (name, project(&view).0.with_generation(1))
        })
        .collect()
}

/// Channel-2 payloads the frontend renders without a snapshot: the archive dialog
/// rides `UiCommand::ShowArchiveDialog`, never the envelope.
pub fn named_ui_commands() -> Vec<(&'static str, UiCommand)> {
    std::iter::once(("show_archive_dialog", show_archive_dialog()))
        .chain(review_archive_states().map(|(name, state)| (name, archive_command(state))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_in_snapshot_fixtures_match_core_projection() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/snapshots");
        for (name, envelope) in named_snapshots() {
            let path = root.join(format!("{name}.json"));
            let actual = serde_json::to_string_pretty(&envelope).unwrap() + "\n";
            if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
                std::fs::create_dir_all(&root).unwrap();
                std::fs::write(&path, actual).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&path).expect("checked-in UI fixture"),
                    actual,
                    "regenerate with UPDATE_UI_FIXTURES=1 cargo test -p harvester_ui_bridge"
                );
            }
        }
    }

    #[test]
    fn checked_in_ui_command_fixtures_match_core_effects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/ui_commands");
        for (name, command) in named_ui_commands() {
            let path = root.join(format!("{name}.json"));
            let actual = serde_json::to_string_pretty(&command).unwrap()
                + "
";
            if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
                std::fs::create_dir_all(&root).unwrap();
                std::fs::write(&path, actual).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&path).expect("checked-in UI command fixture"),
                    actual,
                    "regenerate with UPDATE_UI_FIXTURES=1 cargo test -p harvester_ui_bridge"
                );
            }
        }
    }

    #[test]
    fn archive_dialog_fixture_carries_a_populated_corpus() {
        let UiCommand::ShowArchiveDialog(request) = named_ui_commands()
            .into_iter()
            .find(|(name, _)| *name == "show_archive_dialog")
            .map(|(_, command)| command)
            .expect("archive dialog fixture");
        assert_eq!(request.article_count, 2);
        assert!(request.token_estimates.full_tokens > 0);
        assert!(request.default_file_exists);
        assert_eq!(request.default_basename, "archive.md");
        assert_eq!(request.portfolio_start_utc, Some(time(0)));
    }

    #[test]
    fn last_24_hours_fixture_has_expected_mode_and_rows() {
        let (_, envelope) = named_snapshots()
            .into_iter()
            .find(|(name, _)| *name == "idle_last_24_hours")
            .expect("last 24 hours fixture");
        assert_eq!(envelope.view["desktop_job_list"]["mode"], "Last24Hours");
        let row_ids = envelope.view["desktop_job_list"]["rows"]
            .as_array()
            .expect("desktop rows")
            .iter()
            .map(|row| row["job_id"].as_u64().expect("job id"))
            .collect::<Vec<_>>();
        assert_eq!(row_ids, vec![1, 3]);
        assert_eq!(
            envelope.view["desktop_job_list"]["hidden_without_fetch_time"],
            1
        );
    }
}
