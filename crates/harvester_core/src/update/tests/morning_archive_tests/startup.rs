//! Startup replies in any order, and startup records that cannot be read or saved.

use super::*;

#[test]
fn configuring_after_the_checkpoint_reply_reloads_the_durable_record() {
    let fixture = Fixture::selected();
    let checkpoint = persisted(A, record(START, Some(LAST), None));
    let reply = Msg::BriefingCheckpointLoaded {
        invalid_date: false,
        since_utc: checkpoint.since_utc,
        portfolio: checkpoint.portfolio,
    };
    let state = update(metadata_replies(fixture.hydrate()), reply.clone()).0;
    assert_eq!(state.briefing_since_utc(), Some(date(DESKTOP)));
    let target = PathBuf::from(A);
    let (state, effects) = update(
        state,
        Msg::BatchArchiveConfigured {
            target: target.clone(),
        },
    );
    assert!(effects.contains(&Effect::LoadBriefingCheckpoint));
    no_load(&effects);
    let (state, effects) = update(
        state,
        Msg::ArchiveTargetObserved {
            target,
            observation: observation(SidecarObservation::Missing, None),
            observed_at: now(),
        },
    );
    assert!(!state.batch_archive_window_ready());
    assert!(effects.is_empty());
    let (state, effects) = update(state, reply);
    assert!(effects.is_empty());
    assert!(state.batch_archive_window_ready());
    load_window(state, &fixture.articles, START);
}

#[test]
fn malformed_checkpoint_stops_morning_without_replacing() {
    let fixture = Fixture::selected();
    let target = PathBuf::from(A);
    for malformed_first in [false, true] {
        let (mut state, _) = update(
            metadata_replies(fixture.hydrate()),
            Msg::BatchArchiveConfigured {
                target: target.clone(),
            },
        );
        let malformed = Msg::BriefingCheckpointMalformed {
            recovered_since_utc: Some(PENDING.into()),
            position: "3:27".into(),
        };
        let observed = Msg::ArchiveTargetObserved {
            target: target.clone(),
            observation: observation(sidecar(LAST), Some(windowed(START, LAST))),
            observed_at: now(),
        };
        let replies = if malformed_first {
            [malformed, observed]
        } else {
            [observed, malformed]
        };
        for message in replies.into_iter().chain([
            Msg::PipelineRunRequested {
                scope: crate::PipelineRunScope::Full,
            },
            Msg::BatchArchiveRequested {
                request_id: 1,
                submitted_at: now(),
            },
        ]) {
            let (next, effects) = update(state, message);
            assert!(
                effects.iter().all(|effect| !matches!(
                    effect,
                    Effect::SavePortfolioRecord { .. }
                        | Effect::ArchiveRequested { .. }
                        | Effect::PollAllSources
                )),
                "malformed checkpoint was read as having no records"
            );
            no_load(&effects);
            state = next;
        }
        assert!(!state.batch_archive_window_ready());
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::RecordUnreadable),
        );
    }
}

#[test]
fn malformed_checkpoint_sets_desktop_notice_and_keeps_since() {
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointMalformed {
            recovered_since_utc: Some(DESKTOP.into()),
            position: "3:27".into(),
        },
    );
    assert_eq!(state.briefing_since_utc(), Some(date(DESKTOP)));
    assert_eq!(
        state.view().checkpoint_status_message.as_deref(),
        Some(concat!(
            "The checkpoint file .briefing_checkpoint.ron is damaged (at 3:27). ",
            "The desktop uses its start date. The morning run stops until the file is repaired. ",
            "The next checkpoint change keeps the damaged file as ",
            ".briefing_checkpoint.unreadable-<stamp>.ron and starts the morning record anew."
        )),
        "desktop did not show the damaged checkpoint notice"
    );
    assert_eq!(
        state.startup_inputs().checkpoint,
        crate::StartupInputOutcome::Loaded
    );
}

#[test]
fn morning_checkpoint_read_failure_stops_without_loading_polling_or_reseeding() {
    let fixture = Fixture::selected();
    let target = PathBuf::from(A);
    for error_first in [false, true] {
        let mut state = update(
            metadata_replies(fixture.hydrate()),
            Msg::BatchArchiveConfigured {
                target: target.clone(),
            },
        )
        .0;
        let error = Msg::BriefingCheckpointLoadFailed {
            reason: "sharing violation".into(),
        };
        let observed = Msg::ArchiveTargetObserved {
            target: target.clone(),
            observation: observation(sidecar(START), None),
            observed_at: now(),
        };
        let replies = if error_first {
            [error, observed]
        } else {
            [observed, error]
        };
        for message in replies.into_iter().chain([
            Msg::EvaluatePreTriageRefresh {
                ordered_urls: vec!["https://meter.example/a".into()],
                triggered_by_job_done: false,
            },
            Msg::PipelineRunRequested {
                scope: crate::PipelineRunScope::Full,
            },
            Msg::tick_at(now()),
        ]) {
            let (next, effects) = update(state, message);
            no_load(&effects);
            assert!(!effects
                .iter()
                .any(|effect| matches!(effect, Effect::SavePortfolioRecord { .. })));
            state = next;
        }
        assert!(!state.batch_archive_window_ready());
        assert_eq!(
            state.startup_inputs().checkpoint,
            crate::StartupInputOutcome::Failed
        );
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::RecordUnreadable),
        );
    }

    let desktop = update(
        AppState::new(),
        Msg::BriefingCheckpointLoadFailed {
            reason: "sharing violation".into(),
        },
    )
    .0;
    assert_eq!(desktop.briefing_since_utc(), None);
    assert_eq!(
        desktop.startup_inputs().checkpoint,
        crate::StartupInputOutcome::Loaded
    );
}

fn startup_reply_order(checkpoint_first: bool) {
    let f = Fixture::selected();
    let state = ready(
        &f,
        persisted(A, record("2026-10-03T05:00:00Z", Some(LAST), None)),
        observation(sidecar(START), None),
        checkpoint_first,
        START,
    );
    let (run, effects) = update(
        state.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (_, effects) =
        crate::fixture_support::complete_processing_configuration(run, effects, 100_000);
    let since: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::LoadArticlesForTriage { since_utc, .. } => Some(*since_utc),
            _ => None,
        })
        .collect();
    assert_eq!(since, [Some(date(START))]);
    let (_, effect) = export(state, now());
    assert!(
        matches!(effect, Effect::ArchiveRequested { window, .. } if window.since_utc() == Some(date(START)))
    );
}

#[test]
fn startup_checkpoint_reply_then_target_observation() {
    startup_reply_order(true);
}

#[test]
fn startup_target_observation_then_checkpoint_reply() {
    startup_reply_order(false);
}

#[test]
fn startup_record_save_failure_prevents_polls_loads_and_archive() {
    let f = Fixture::selected();
    let checkpoint = BriefingCheckpoint {
        since_utc: Some(START.into()),
        ..Default::default()
    };
    let (state, effects) = set_up(
        metadata_replies(f.hydrate()),
        checkpoint,
        observation(SidecarObservation::Missing, None),
        true,
    );
    let (state, effects) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&effects),
            result: Err("write refused".into()),
        },
    );
    no_load(&effects);
    assert!(!state.batch_archive_window_ready());
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::RecordNotSaved),
    );
    let (state, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.is_empty());
    assert!(request(state, now()).1.is_empty());
}
