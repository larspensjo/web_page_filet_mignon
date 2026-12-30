//! What the archive dialog is told when it opens.

use super::*;
use crate::morning_archive::PortfolioRecord;

#[test]
fn archive_dialog_carries_the_portfolio_record_with_the_latest_window_start() {
    let latest = PortfolioRecord {
        window_start_utc: Some("2026-11-25T07:00:00.123456Z".parse().unwrap()),
        last_archive_until_utc: Some("2026-11-26T07:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    let older = PortfolioRecord {
        window_start_utc: Some("2026-11-24T07:00:00Z".parse().unwrap()),
        consumer_confirmed_until_utc: Some("2026-11-24T07:00:00Z".parse().unwrap()),
        last_archive_until_utc: Some("2026-11-27T07:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    let without_start = PortfolioRecord {
        pending_until_utc: Some("2026-11-28T07:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: Some("2026-11-27T08:00:00Z".into()),
            portfolio: [
                ("a".into(), latest.clone()),
                ("b".into(), older),
                ("c".into(), without_start),
            ]
            .into(),
        },
    );
    let (_, effects) = update(state, Msg::ArchiveClicked);
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenArchiveDialog { portfolio_record: Some(record), .. }] if record == &latest
    ));
}

#[test]
fn archive_dialog_treats_a_record_without_a_window_start_as_absent() {
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: Some("2026-11-27T08:00:00Z".into()),
            portfolio: [(
                "a".into(),
                PortfolioRecord {
                    pending_until_utc: Some("2026-11-28T07:00:00Z".parse().unwrap()),
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    let (_, effects) = update(state, Msg::ArchiveClicked);
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenArchiveDialog {
            portfolio_record: None,
            ..
        }]
    ));
}

#[test]
fn archive_dialog_carries_no_record_when_the_checkpoint_has_none() {
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: Some("2026-11-27T08:00:00Z".into()),
            portfolio: Default::default(),
        },
    );
    let (_, effects) = update(state, Msg::ArchiveClicked);
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenArchiveDialog {
            portfolio_record: None,
            ..
        }]
    ));
}

#[test]
fn dialog_reports_window_start_for_seeded_record_without_evidence() {
    let start = "2026-11-25T07:00:00.123456Z".parse().unwrap();
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: Some("2026-11-27T08:00:00Z".into()),
            portfolio: [(
                "seeded".into(),
                PortfolioRecord {
                    window_start_utc: Some(start),
                    confirmation_tracked: true,
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    let (state, effects) = update(state, Msg::ArchiveClicked);
    let [Effect::OpenArchiveDialog {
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
    }] = effects.as_slice()
    else {
        panic!("expected archive dialog");
    };
    let request_id = *request_id;
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogReady {
            request_id,
            article_count: *article_count,
            since_utc: *since_utc,
            portfolio_record: portfolio_record.clone().map(Box::new),
            default_basename: default_basename.clone(),
            default_file_exists: false,
            export_dir: std::path::PathBuf::from("/tmp"),
            pending_pre_triage_count: *pending_pre_triage_count,
            token_estimates: *token_estimates,
            signal_candidate_default: *signal_candidate_default,
            signal_candidate_count: *signal_candidate_count,
            signal_candidate_scoring_done: *signal_candidate_scoring_done,
            signal_candidate_scoring_total: *signal_candidate_scoring_total,
            signal_candidate_token_estimates: *signal_candidate_token_estimates,
        },
    );
    assert_eq!(state.archive_request_id(), request_id);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ShowArchiveDialog { portfolio_start_utc: Some(shown), .. } if *shown == start
    )));
}

#[test]
fn archive_dialog_ready_ignores_stale_request() {
    init_logging();
    let state = AppState::new();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogReady {
            request_id: 99,
            article_count: 0,
            since_utc: None,
            portfolio_record: None,
            default_basename: "archive.md".to_string(),
            default_file_exists: false,
            export_dir: std::path::PathBuf::from("/tmp"),
            pending_pre_triage_count: 0,
            token_estimates: crate::ArchiveTokenEstimates::default(),
            signal_candidate_default:
                crate::signal_candidate::SignalCandidateDialogDefault::OffDisabled,
            signal_candidate_count: 0,
            signal_candidate_scoring_done: 0,
            signal_candidate_scoring_total: 0,
            signal_candidate_token_estimates: crate::ArchiveTokenEstimates::default(),
        },
    );
    assert!(effects.is_empty());
    assert_eq!(state.archive_request_id(), 0);
}

#[test]
fn archive_dialog_ready_emits_show_dialog_for_current_request() {
    init_logging();
    let state = add_completed_job_for_test(AppState::new(), "https://example.com/1");
    let (state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let portfolio_start = "2026-11-25T07:00:00.123456Z".parse().unwrap();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogReady {
            request_id,
            article_count: 1,
            since_utc: None,
            portfolio_record: Some(Box::new(PortfolioRecord {
                window_start_utc: Some(portfolio_start),
                ..Default::default()
            })),
            default_basename: "archive.md".to_string(),
            default_file_exists: false,
            export_dir: std::path::PathBuf::from("/tmp"),
            pending_pre_triage_count: 0,
            token_estimates: crate::ArchiveTokenEstimates::default(),
            signal_candidate_default:
                crate::signal_candidate::SignalCandidateDialogDefault::OffDisabled,
            signal_candidate_count: 0,
            signal_candidate_scoring_done: 0,
            signal_candidate_scoring_total: 0,
            signal_candidate_token_estimates: crate::ArchiveTokenEstimates::default(),
        },
    );
    assert_eq!(state.archive_request_id(), 1);
    let effect = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::ShowArchiveDialog { .. }))
        .expect("ShowArchiveDialog effect expected");
    match effect {
        Effect::ShowArchiveDialog {
            request_id,
            article_count,
            since_utc,
            portfolio_start_utc,
            default_basename,
            default_file_exists,
            export_dir,
            ..
        } => {
            assert_eq!(request_id, 1);
            assert_eq!(article_count, 1);
            assert!(since_utc.is_none());
            assert_eq!(portfolio_start_utc, Some(portfolio_start));
            assert_eq!(default_basename, "archive.md");
            assert!(!default_file_exists);
            assert_eq!(export_dir, std::path::PathBuf::from("/tmp"));
        }
        _ => unreachable!(),
    }
}
