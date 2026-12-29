//! Loading and saving the briefing checkpoint.

use super::*;

#[test]
fn checkpoint_load_reports_io_error_instead_of_empty_checkpoint() {
    let temp = tempdir().expect("tempdir");
    let checkpoint = temp.path().join(".briefing_checkpoint.ron");
    fs::create_dir(&checkpoint).expect("make checkpoint unreadable as a file");
    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadBriefingCheckpoint]);
    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("checkpoint load reply");
    assert!(matches!(msg, Msg::BriefingCheckpointLoadFailed { reason }
        if reason.contains(&*checkpoint.to_string_lossy())));
    assert!(checkpoint.is_dir());
    assert!(fs::read_dir(temp.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".briefing_checkpoint.unreadable-")
    }));
}

#[test]
fn save_briefing_checkpoint_dispatches_success_ack() {
    let temp = tempdir().expect("tempdir");
    let (runner, rx) = runner_with_receiver(temp.path());
    let since_utc = chrono::DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    runner.enqueue(vec![Effect::SaveBriefingCheckpoint {
        save_id: 7,
        since_utc: Some(since_utc),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected checkpoint saved msg");

    match msg {
        Msg::BriefingCheckpointSaveSucceeded {
            write_sequence: _,
            save_id,
        } => {
            assert_eq!(save_id, 7);
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn recovered_checkpoint_acknowledgement_names_the_kept_copy() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(".briefing_checkpoint.ron");
    let damaged = b"(since_utc: None, portfolio: {";
    fs::write(&path, damaged).unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let (state, effects) = harvester_core::update(
        AppState::new(),
        Msg::BriefingCheckpointSet(Some("2026-03-22T00:00:00Z".into())),
    );
    runner.enqueue(effects);
    let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let (state, _) = harvester_core::update(state, reply);
    let aside = fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".briefing_checkpoint.unreadable-")
        })
        .expect("desktop recovery kept the damaged bytes");
    assert_eq!(fs::read(&aside).unwrap(), damaged);
    assert!(
        state
            .view()
            .checkpoint_status_message
            .is_some_and(|notice| notice.contains(&*aside.file_name().unwrap().to_string_lossy())),
        "desktop recovery acknowledgement did not name the kept copy"
    );
}

#[test]
fn save_briefing_checkpoint_dispatches_failure_ack() {
    let temp = tempdir().expect("tempdir");
    fs::create_dir_all(temp.path().join(".briefing_checkpoint.ron"))
        .expect("create conflicting checkpoint directory");
    let (runner, rx) = runner_with_receiver(temp.path());
    let since_utc = chrono::DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    runner.enqueue(vec![Effect::SaveBriefingCheckpoint {
        save_id: 9,
        since_utc: Some(since_utc),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected checkpoint save failed msg");

    match msg {
        Msg::BriefingCheckpointSaveFailed {
            write_sequence: _,
            save_id,
            reason,
        } => {
            assert_eq!(save_id, 9);
            assert!(!reason.is_empty());
        }
        other => panic!("unexpected message: {:?}", other),
    }
}
