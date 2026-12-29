//! Saving manual exclusions and when they end.

use super::*;

fn override_entry() -> harvester_core::SignalOverride {
    harvester_core::SignalOverride {
        key: harvester_core::OverrideKey {
            signal_key: "manual".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        },
        window: Some(harvester_core::ExclusionWindow {
            since_utc: Some("2026-10-01T10:00:00Z".parse().unwrap()),
        }),
    }
}

#[test]
fn invalid_checkpoint_date_ends_no_exclusion() {
    use harvester_core::{
        morning_archive::{BriefingCheckpoint, PortfolioRecord},
        update, AppState,
    };
    let temp = tempdir().unwrap();
    let record = PortfolioRecord {
        window_start_utc: override_entry().window.unwrap().since_utc,
        ..Default::default()
    };
    let checkpoint = BriefingCheckpoint {
        since_utc: Some("not-a-timestamp".into()),
        portfolio: [("target".into(), record.clone())].into(),
    };
    fs::write(
        temp.path().join(".briefing_checkpoint.ron"),
        ron::to_string(&checkpoint).unwrap(),
    )
    .unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let state = update(
        AppState::new(),
        Msg::SignalCandidateOverridesLoaded {
            overrides: vec![override_entry()],
        },
    )
    .0;
    runner.enqueue(vec![Effect::LoadBriefingCheckpoint]);
    let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(
        reply,
        Msg::BriefingCheckpointLoaded {
            invalid_date: true,
            ..
        }
    ));
    let (state, effects) = update(state, reply);
    assert!(state
        .signal_exclusions()
        .excluded()
        .contains(&override_entry().key));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { .. })));
    let (_, effects) = update(state, Msg::ArchiveClicked);
    assert!(
        matches!(effects.as_slice(), [Effect::OpenArchiveDialog { portfolio_record: Some(r), .. }] if r == &record)
    );
}

#[test]
fn override_writes_land_in_order() {
    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let runner = runner.with_first_override_delay(Duration::from_millis(150));
    runner.enqueue(vec![
        Effect::PersistSignalCandidateOverrides {
            overrides: vec![override_entry()],
        },
        Effect::PersistSignalCandidateOverrides { overrides: vec![] },
    ]);
    runner.flush_overrides();
    for _ in 0..2 {
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Msg::SignalCandidateOverridesSaved { result: Ok(()) })
        ));
    }
    let path = temp.path().join(".signal_candidate_overrides.ron");
    assert!(path.is_file());
    assert!(crate::load_signal_candidate_overrides(&path)
        .unwrap()
        .is_empty());
}

#[test]
fn override_flush_waits_for_the_last_write() {
    let temp = tempdir().unwrap();
    let (runner, _rx) = runner_with_receiver(temp.path());
    let runner = runner.with_first_override_delay(Duration::from_millis(150));
    runner.enqueue(vec![Effect::PersistSignalCandidateOverrides {
        overrides: vec![override_entry()],
    }]);
    runner.flush_overrides();
    let path = temp.path().join(".signal_candidate_overrides.ron");
    assert_eq!(
        crate::load_signal_candidate_overrides(&path).unwrap(),
        [override_entry()]
    );
}

#[test]
fn failed_override_write_is_reported_and_rewritten_with_the_next_change() {
    engine_logging::initialize_for_tests();
    use harvester_core::{update, AppState};
    let temp = tempdir().unwrap();
    let path = temp.path().join(".signal_candidate_overrides.ron");
    fs::create_dir(&path).unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let toggle = |k: &str| Msg::ToggleSignalCandidateExclusion {
        signal_key: k.into(),
    };
    let (state, effects) = update(AppState::new(), toggle("one"));
    runner.enqueue(effects);
    let reply = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("override failure reply");
    assert!(
        matches!(&reply, Msg::SignalCandidateOverridesSaved { result: Err(error) } if error.contains(&*path.to_string_lossy()))
    );
    let (state, effects) = update(state, reply);
    assert!(effects.is_empty());
    fs::remove_dir(&path).unwrap();
    let (_, effects) = update(state, toggle("two"));
    runner.enqueue(effects);
    runner.flush_overrides();
    let mut keys: Vec<_> = crate::load_signal_candidate_overrides(&path)
        .unwrap()
        .into_iter()
        .map(|e| e.key.signal_key)
        .collect();
    keys.sort();
    assert_eq!(keys, ["one", "two"]);
}
