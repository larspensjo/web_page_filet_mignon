//! Archive exports and the archive dialog command.

use harvester_core::morning_archive::PortfolioRecord;
use harvester_core::{AppState, Effect, Msg};

use super::idle::idle_with_corpus;
use super::reducer_steps::{reduce, time, update};
use crate::{partition_effects, UiCommand};

pub(super) fn archive_export_states(idle: &AppState) -> (AppState, AppState, AppState) {
    let (state, effects) = update(idle.clone(), Msg::ArchiveClicked);
    let request_id = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::OpenArchiveDialog { request_id, .. } => Some(request_id),
            _ => None,
        })
        .expect("ArchiveClicked opens the archive dialog");
    let (submitted, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: false,
            submitted_at: time(1),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ArchiveRequested { request_id: id, .. } if *id == request_id
    )));
    let working = reduce(
        submitted,
        Msg::ArchiveExportProgress {
            request_id,
            files_checked: 4_000,
            files_total: 17_981,
        },
    );
    let done = reduce(
        working.clone(),
        Msg::ArchiveExportCompleted {
            request_id,
            path: "archive.md".into(),
            doc_count: 194,
            requested_checkpoint: None,
        },
    );
    let failed = reduce(
        working.clone(),
        Msg::ArchiveExportFailed {
            request_id,
            basename: "archive.md".into(),
            reason: "disk full".into(),
        },
    );
    (working, done, failed)
}

pub(super) fn show_archive_dialog() -> UiCommand {
    let empty = reduce(AppState::new(), Msg::tick_at(time(0)));
    let state = reduce(
        idle_with_corpus(&empty),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: [(
                "portfolio-archive".into(),
                PortfolioRecord {
                    window_start_utc: Some(time(0)),
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    archive_command(state)
}

pub(super) fn archive_command(state: AppState) -> UiCommand {
    assert!(
        state.export_available(),
        "archive fixture {:?}: {:?}",
        state.run_state(),
        state.pipeline_activity()
    );
    let (state, effects) = update(state, Msg::ArchiveClicked);
    let ready = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::OpenArchiveDialog {
                request_id,
                article_count,
                since_utc,
                portfolio_record,
                default_basename,
                pending_pre_triage_count,
                token_estimates,
                signal_candidate_default,
                signal_candidate_count,
                signal_candidate_scoring_done,
                signal_candidate_scoring_total,
                signal_candidate_token_estimates,
            } => Some(Msg::ArchiveDialogReady {
                request_id,
                article_count,
                since_utc,
                portfolio_record: portfolio_record.map(Box::new),
                default_basename,
                default_file_exists: true,
                export_dir: std::path::PathBuf::from("output"),
                pending_pre_triage_count,
                token_estimates,
                signal_candidate_default,
                signal_candidate_count,
                signal_candidate_scoring_done,
                signal_candidate_scoring_total,
                signal_candidate_token_estimates,
            }),
            _ => None,
        })
        .expect("ArchiveClicked opens the archive dialog");
    let (_, effects) = update(state, ready);
    let (runner, mut commands) = partition_effects(effects);
    assert!(
        runner.is_empty(),
        "ArchiveDialogReady must produce only the channel-2 command"
    );
    assert_eq!(commands.len(), 1);
    commands.remove(0)
}
