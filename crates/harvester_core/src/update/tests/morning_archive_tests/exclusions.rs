//! Manual exclusions last until the published window is recorded.

use super::*;

fn has_exclusion(state: &AppState) -> bool {
    state
        .signal_exclusions()
        .excluded()
        .contains(&exclusion("excluded"))
}

fn assert_exclusion_ended(state: &AppState, effects: &[Effect]) {
    assert!(!has_exclusion(state));
    let writes: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::PersistSignalCandidateOverrides { overrides } => Some(overrides),
            _ => None,
        })
        .collect();
    assert_eq!(writes.len(), 1);
    assert!(writes[0].is_empty());
}

#[test]
fn morning_preparation_keeps_exclusions_until_publication_completes() {
    let (state, intent) = request(normal(&Fixture::selected()), now());
    let (state, effects) = acknowledge(state, &intent);
    assert!(has_exclusion(&state));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { .. })));
    assert!(has_exclusion(&release_publication(state)));
}

#[test]
fn morning_publication_failure_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let state = update(
        release_publication(state),
        Msg::BatchArchivePublicationFailed {
            request_id: 9,
            reason: "disk".into(),
            previous_kept: None,
            previous_superseded: false,
        },
    )
    .0;
    assert!(has_exclusion(&state));
}

#[test]
fn interrupted_morning_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let state = update(state, Msg::BatchArchiveInterrupted).0;
    let state = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 1,
            unavailable: vec![],
        },
    )
    .0;
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::Interrupted),
    );
    assert!(has_exclusion(&state));
}

#[test]
fn zero_document_morning_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 0,
            unavailable: vec![],
        },
    );
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert!(has_exclusion(&state));
}

#[test]
fn gate_blocked_morning_keeps_exclusions() {
    let state = update(normal(&Fixture::selected()), Msg::BatchArchiveInterrupted).0;
    let state = request(state, now()).0;
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::Interrupted),
    );
    assert!(has_exclusion(&state));
}

#[test]
fn morning_completion_ends_exclusions_after_the_record_write() {
    for saved in [true, false] {
        let (state, save) = completed(export(normal(&Fixture::selected()), now()).0);
        assert!(has_exclusion(&state));
        let (state, effects) = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: save_id(&save),
                result: if saved { Ok(()) } else { Err("disk".into()) },
            },
        );
        if saved {
            assert_exclusion_ended(&state, &effects)
        } else {
            assert_outcome(
                &state,
                BatchArchiveStatus::Exported,
                Some(BatchArchiveReason::CheckpointNotSaved),
            );
            assert!(has_exclusion(&state));
        }
    }
}

#[test]
fn startup_reconciliation_ends_exclusions_of_the_published_window() {
    for (bound, saved) in [(PENDING, true), (LAST, true), (PENDING, false)] {
        let (state, save) = set_up(
            metadata_replies(Fixture::selected().hydrate()),
            persisted(A, record(START, Some(LAST), Some(PENDING))),
            observation(SidecarObservation::Missing, Some(windowed(START, bound))),
            false,
        );
        assert!(has_exclusion(&state));
        let (state, effects) = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: save_id(&save),
                result: if saved { Ok(()) } else { Err("disk".into()) },
            },
        );
        if saved && bound == PENDING {
            assert_exclusion_ended(&state, &effects)
        } else {
            assert!(has_exclusion(&state))
        }
    }
}

#[test]
fn morning_compares_with_the_checkpoint_not_its_window_start() {
    let state = normal(&Fixture::selected());
    assert_eq!(state.briefing_since_utc(), Some(date(START)));
    let (state, effects) = update(
        state,
        Msg::SignalCandidateOverridesLoaded {
            overrides: vec![crate::SignalOverride {
                key: exclusion("excluded"),
                window: Some(crate::ExclusionWindow {
                    since_utc: Some(date(DESKTOP)),
                }),
            }],
        },
    );
    assert!(has_exclusion(&state));
    assert!(effects.is_empty());
    let (state, effect) = export(state, now());
    assert!(
        matches!(effect,Effect::ArchiveRequested{ordered_urls,..} if !ordered_urls.contains(&article("c").url))
    );
    assert!(has_exclusion(&state));
    let (state, save) = completed(state);
    let (state, effects) = acknowledge(state, &save);
    assert_exclusion_ended(&state, &effects);
}
