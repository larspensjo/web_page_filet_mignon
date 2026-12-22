use super::*;
use crate::{ExclusionWindow, SignalOverride};

fn toggle(state: AppState, key: &str) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::ToggleSignalCandidateExclusion {
            signal_key: key.into(),
        },
    )
}

fn excluded(state: &AppState) -> bool {
    state
        .signal_exclusions()
        .excluded()
        .contains(&exclusion("excluded"))
}

fn selected() -> AppState {
    let mut f = Fixture::selected();
    f.exclusions.clear();
    toggle(f.ready(), "excluded").0
}

fn writes(effects: &[Effect]) -> Vec<&[SignalOverride]> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::PersistSignalCandidateOverrides { overrides } => Some(overrides.as_slice()),
            _ => None,
        })
        .collect()
}

fn ended(state: &AppState, effects: &[Effect]) {
    assert!(state.signal_exclusions().excluded().is_empty());
    assert_eq!(writes(effects), [Vec::<SignalOverride>::new()]);
}

fn submit(state: AppState, set_checkpoint: bool, signal: bool) -> (AppState, Vec<Effect>) {
    let state = update(state, Msg::ArchiveClicked).0;
    let request_id = state.archive_request_id();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint,
            submitted_at: now(),
            use_summaries: true,
            use_signal_candidates: signal,
        },
    );
    let urls = effects
        .iter()
        .find_map(|e| match e {
            Effect::ArchiveRequested { ordered_urls, .. } => Some(ordered_urls),
            _ => None,
        })
        .unwrap();
    if signal && excluded(&state) {
        assert!(!urls.contains(&article("c").url));
        assert!(urls.contains(&article("a").url));
    }
    (state, effects)
}

fn fail(state: AppState) -> AppState {
    let request_id = state.archive_request_id();
    update(
        state,
        Msg::ArchiveExportFailed {
            request_id,
            basename: "archive.md".into(),
            reason: "disk".into(),
        },
    )
    .0
}

fn complete(state: AppState, checkpoint: bool) -> (AppState, Vec<Effect>) {
    let request_id = state.archive_request_id();
    update(
        state,
        Msg::ArchiveExportCompleted {
            request_id,
            path: "archive.md".into(),
            doc_count: 2,
            requested_checkpoint: checkpoint.then(now),
        },
    )
}

fn save(save_id: u64, write_sequence: u64) -> Msg {
    Msg::BriefingCheckpointSaveSucceeded {
        save_id,
        write_sequence,
    }
}

fn failed(save_id: u64) -> Msg {
    Msg::BriefingCheckpointSaveFailed {
        save_id,
        write_sequence: save_id,
        reason: "disk".into(),
    }
}

fn set(state: AppState, date: &str) -> AppState {
    update(state, Msg::BriefingCheckpointSet(Some(date.into()))).0
}

#[test]
fn failed_checkpoint_export_keeps_exclusions() {
    let (state, effects) = submit(selected(), true, true);
    let state = fail(state);
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
    let (state, effects) = submit(state, true, true);
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
}

#[test]
fn failed_checkpoint_save_keeps_exclusions() {
    let state = complete(submit(selected(), true, true).0, true).0;
    let state = update(state, failed(1)).0;
    assert!(excluded(&state));
    assert_eq!(state.archive_meter_view().selected_count, 2);
}

fn checkpoint_export(signal: bool, reply: Msg) {
    let (state, submit_effects) = submit(selected(), true, signal);
    assert!(excluded(&state));
    assert!(writes(&submit_effects).is_empty());
    let (state, effects) = complete(state, true);
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
    let (state, effects) = update(state, reply);
    ended(&state, &effects);
}

#[test]
fn checkpoint_export_ends_exclusions_once_its_checkpoint_is_saved() {
    engine_logging::initialize_for_tests();
    checkpoint_export(true, save(1, 1));
    checkpoint_export(
        true,
        Msg::BriefingCheckpointSaveRecovered {
            save_id: 1,
            write_sequence: 1,
            kept_copy: "bad.ron".into(),
        },
    );
}

#[test]
fn full_mode_checkpoint_export_ends_exclusions() {
    checkpoint_export(false, save(1, 1))
}

#[test]
fn exclusion_added_during_an_export_ends_with_it() {
    for optimistic in [true, false] {
        let mut state = submit(toggle(selected(), "excluded").0, true, true).0;
        if optimistic {
            state = complete(state, true).0;
            assert_eq!(state.briefing_since_utc(), Some(now()));
        }
        state = toggle(state, "excluded").0;
        assert!(excluded(&state));
        if !optimistic {
            state = complete(state, true).0;
        }
        let (state, effects) = update(state, save(1, 1));
        ended(&state, &effects);
    }
}

#[test]
fn exclusion_removed_during_an_export_stays_removed() {
    let state = submit(toggle(selected(), "excluded").0, true, true).0;
    let state = toggle(toggle(state, "excluded").0, "excluded").0;
    let (state, effects) = update(complete(state, true).0, save(1, 1));
    assert!(!excluded(&state));
    assert!(writes(&effects).is_empty());
}

#[test]
fn exclusion_added_after_the_move_survives_it() {
    let state = update(
        complete(submit(selected(), true, true).0, true).0,
        save(1, 1),
    )
    .0;
    let state = toggle(state, "excluded").0;
    assert!(excluded(&fail(submit(state, true, false).0)));
}

#[test]
fn export_without_checkpoint_keeps_exclusions() {
    let (state, effects) = complete(submit(selected(), false, true).0, false);
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
}

#[test]
fn manual_checkpoint_set_ends_exclusions_once_saved() {
    let state = set(selected(), DATE);
    assert!(excluded(&state));
    let (state, effects) = update(state, save(1, 1));
    ended(&state, &effects);
}

#[test]
fn failed_manual_checkpoint_set_keeps_exclusions() {
    assert!(excluded(&update(set(selected(), DATE), failed(1)).0));
}

#[test]
fn superseded_checkpoint_save_still_ends_exclusions() {
    let state = set(set(selected(), DATE), &now().to_rfc3339());
    let (state, effects) = update(state, save(1, 1));
    ended(&state, &effects);
    assert_eq!(state.pending_briefing_checkpoint_save().unwrap().save_id, 2);
    let state = update(state, failed(2)).0;
    assert_eq!(state.briefing_since_utc(), Some(DATE.parse().unwrap()));
    assert!(!excluded(&state));
}

#[test]
fn checkpoint_save_replies_apply_in_write_order() {
    for (first, last, expected) in [(2, 1, now()), (1, 2, DATE.parse().unwrap())] {
        let state = set(set(selected(), DATE), &now().to_rfc3339());
        let (state, effects) = update(state, save(first, 20));
        ended(&state, &effects);
        let (state, effects) = toggle(state, "excluded");
        assert_eq!(
            writes(&effects)[0][0].window.unwrap().since_utc,
            Some(expected)
        );
        let (state, effects) = update(state, save(last, 10));
        assert!(excluded(&state));
        assert!(writes(&effects).is_empty());
    }
}

fn checkpoint(date: &str) -> Msg {
    Msg::BriefingCheckpointLoaded {
        since_utc: Some(date.into()),
        portfolio: Default::default(),
        invalid_date: false,
    }
}

fn load_entry(window: Option<ExclusionWindow>) -> Msg {
    Msg::SignalCandidateOverridesLoaded {
        overrides: vec![SignalOverride {
            key: exclusion("excluded"),
            window,
        }],
    }
}

fn assigned(date: Option<&str>) -> Option<ExclusionWindow> {
    Some(ExclusionWindow {
        since_utc: date.map(|s| s.parse().unwrap()),
    })
}

#[test]
fn checkpoint_moved_while_closed_ends_exclusions_at_load() {
    for reply in [
        checkpoint(&now().to_rfc3339()),
        checkpoint("2025-01-01T00:00:00Z"),
        Msg::BriefingCheckpointMissing,
    ] {
        let state = update(AppState::new(), load_entry(assigned(Some(DATE)))).0;
        let (state, effects) = update(state, reply);
        ended(&state, &effects);
    }
}

#[test]
fn exclusion_recorded_under_no_checkpoint_survives_a_missing_checkpoint() {
    let state = update(AppState::new(), load_entry(assigned(None))).0;
    let (state, effects) = update(state, Msg::BriefingCheckpointMissing);
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
    let (state, effects) = update(set(state, DATE), save(1, 1));
    ended(&state, &effects);
}

#[test]
fn unassigned_exclusion_belongs_to_the_loaded_checkpoint() {
    // A successful save can arrive before any usable checkpoint load.
    let early = update(AppState::new(), load_entry(None)).0;
    let (early, effects) = update(set(early, DATE), save(1, 1));
    ended(&early, &effects);

    let state = update(AppState::new(), load_entry(None)).0;
    let (state, effects) = update(state, checkpoint(DATE));
    assert!(excluded(&state));
    assert_eq!(writes(&effects)[0][0].window, assigned(Some(DATE)));
    let (state, effects) = update(set(state, DATE), save(1, 1));
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
    let (state, effects) = update(set(state, &now().to_rfc3339()), save(2, 2));
    ended(&state, &effects);
}

#[test]
fn exclusions_and_checkpoint_load_in_either_order() {
    for position in [0, 1, 2, 3] {
        let mut steps = vec![
            checkpoint(DATE),
            Msg::BriefingCheckpointSet(Some(now().to_rfc3339())),
            save(1, 1),
        ];
        steps.insert(position, load_entry(None));
        let mut state = AppState::new();
        let mut sizes = Vec::new();
        for msg in steps {
            let (next, effects) = update(state, msg);
            sizes.extend(writes(&effects).iter().map(|s| s.len()));
            state = next;
        }
        assert!(!excluded(&state));
        assert!(state.signal_exclusions().excluded().is_empty());
        assert_eq!(sizes, if position == 3 { vec![0] } else { vec![1, 0] });
    }
}

#[test]
fn failed_override_write_is_rewritten_by_a_checkpoint_save_that_ends_nothing() {
    let state = update(AppState::new(), load_entry(None)).0;
    let state = update(state, checkpoint(DATE)).0;
    let state = update(
        state,
        Msg::SignalCandidateOverridesSaved {
            result: Err("disk".into()),
        },
    )
    .0;
    // Saving the same checkpoint again ends nothing, but the file on disk is stale.
    let (state, effects) = update(set(state, DATE), save(1, 1));
    assert!(excluded(&state));
    let written = writes(&effects);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].len(), 1);
    assert_eq!(written[0][0].window, assigned(Some(DATE)));
    let state = update(state, Msg::SignalCandidateOverridesSaved { result: Ok(()) }).0;
    let (state, effects) = update(set(state, DATE), save(2, 2));
    assert!(excluded(&state));
    assert!(writes(&effects).is_empty());
}

#[test]
fn unreadable_or_malformed_checkpoint_ends_nothing() {
    for msg in [
        Msg::BriefingCheckpointLoadFailed {
            reason: "disk".into(),
        },
        Msg::BriefingCheckpointMalformed {
            recovered_since_utc: Some(now().to_rfc3339()),
            position: "1".into(),
        },
    ] {
        let state = update(AppState::new(), load_entry(assigned(Some(DATE)))).0;
        let (state, effects) = update(state, msg);
        assert!(excluded(&state));
        assert!(writes(&effects).is_empty());
        let (state, effects) = toggle(state, "early");
        assert!(writes(&effects)[0]
            .iter()
            .find(|e| e.key.signal_key == "early")
            .unwrap()
            .window
            .is_none());
        let (state, effects) = update(state, checkpoint(DATE));
        assert!(excluded(&state));
        assert_eq!(writes(&effects)[0].len(), 2);
    }
}

#[test]
fn later_load_reply_does_not_change_the_reference() {
    let state = update(AppState::new(), checkpoint(DATE)).0;
    let state = update(state, Msg::BriefingCheckpointMissing).0;
    let (_, effects) = toggle(state, "early");
    assert_eq!(writes(&effects)[0][0].window, assigned(Some(DATE)));
}

#[test]
fn submit_time_override_fingerprint_is_unchanged() {
    let state = update(selected(), Msg::ArchiveClicked).0;
    assert_eq!(
        state
            .pinned_signal_candidate_selection()
            .unwrap()
            .override_fingerprint,
        "7680f4be362075a7e76c47fd5ee5d68a1897f074117fd506cdca974bd7cd7cc9"
    );
}
