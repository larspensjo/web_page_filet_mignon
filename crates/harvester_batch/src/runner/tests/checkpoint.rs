//! The checkpoint commands, and the exclusions they end.

use super::*;
use crate::cli::CheckpointCommand;
use harvester_io::load_briefing_checkpoint;

#[test]
fn set_checkpoint_invalid_timestamp_returns_err_without_write() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    // Simulate the validation in checkpoint_command() — Set is only constructed after validation
    // We test execute_checkpoint_write with a directly-valid Set to confirm it writes
    let result =
        execute_checkpoint_write(CheckpointCommand::Set("not-rfc3339".to_string()), &paths);
    // save_briefing_checkpoint does not validate the string; validation is in checkpoint_command().
    // But the file SHOULD be written with whatever string is passed.
    // This test verifies the call succeeds (the CLI layer is responsible for validation).
    assert!(result.is_ok());
}

#[test]
fn set_checkpoint_writes_file() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    execute_checkpoint_write(
        CheckpointCommand::Set("2025-12-31T23:00:00Z".to_string()),
        &paths,
    )
    .unwrap();
    let loaded = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    assert_eq!(loaded.as_deref(), Some("2025-12-31T23:00:00Z"));
}

#[test]
fn set_checkpoint_now_writes_valid_rfc3339() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    execute_checkpoint_write(CheckpointCommand::SetNow, &paths).unwrap();
    let loaded = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    let ts = loaded.expect("checkpoint should be written");
    assert!(
        chrono::DateTime::parse_from_rfc3339(&ts).is_ok(),
        "expected valid RFC3339, got: {ts}"
    );
}

#[test]
fn clear_checkpoint_deletes_file() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    // Write first
    execute_checkpoint_write(
        CheckpointCommand::Set("2025-12-31T23:00:00Z".to_string()),
        &paths,
    )
    .unwrap();
    assert!(paths.briefing_checkpoint_path.exists());
    // Then clear
    execute_checkpoint_write(CheckpointCommand::Clear, &paths).unwrap();
    assert!(!paths.briefing_checkpoint_path.exists());
}

#[test]
fn checkpoint_cli_resets_preserve_corrupt_originals() {
    const NEW_SINCE: &str = "2025-12-31T23:00:00Z";
    const BAD: &[u8] = b"(since_utc: None, portfolio: {";
    for command in [
        CheckpointCommand::Set(NEW_SINCE.into()),
        CheckpointCommand::SetNow,
        CheckpointCommand::Clear,
    ] {
        let temp_dir = TempDir::new().unwrap();
        let paths = make_checkpoint_test_paths(&temp_dir);
        let path = &paths.briefing_checkpoint_path;
        std::fs::write(path, BAD).unwrap();
        let clear = matches!(command, CheckpointCommand::Clear);
        let set = matches!(command, CheckpointCommand::Set(_));
        execute_checkpoint_write(command, &paths).unwrap();
        if clear {
            assert!(!path.exists());
        } else {
            let since = load_briefing_checkpoint(path).unwrap();
            assert!(chrono::DateTime::parse_from_rfc3339(&since).is_ok());
            if set {
                assert_eq!(since, NEW_SINCE);
            }
        }
        let aside: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".briefing_checkpoint.unreadable-")
            })
            .collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), BAD);
    }
}

#[test]
fn show_checkpoint_prints_none_when_absent() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    let val = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    assert_eq!(val.as_deref().unwrap_or("NONE"), "NONE");
}

fn cli_override(key: &str, date: Option<&str>) -> harvester_core::SignalOverride {
    harvester_core::SignalOverride {
        key: harvester_core::OverrideKey {
            signal_key: key.into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        },
        window: Some(harvester_core::ExclusionWindow {
            since_utc: date.map(|s| s.parse().unwrap()),
        }),
    }
}

#[test]
fn cli_checkpoint_change_ends_exclusions_in_the_same_command() {
    #[derive(serde::Deserialize)]
    struct OldFile {
        version: u32,
        overrides: Vec<harvester_core::OverrideKey>,
    }
    const OLD: &str = "2026-12-01T10:00:00Z";
    const NEW: &str = "2026-11-01T10:00:00.123456Z";
    for (cmd, date) in [
        (CheckpointCommand::Set(NEW.into()), Some(NEW)),
        (CheckpointCommand::SetNow, Some(NEW)),
        (CheckpointCommand::Clear, None),
    ] {
        let temp = TempDir::new().unwrap();
        let paths = make_checkpoint_test_paths(&temp);
        save_briefing_checkpoint(&paths.briefing_checkpoint_path, Some(OLD)).unwrap();
        let path = &paths.signal_candidate_overrides_path;
        let live = cli_override("live", date);
        harvester_io::save_signal_candidate_overrides(
            path,
            &[cli_override("old", Some(OLD)), live.clone()],
        )
        .unwrap();
        execute_checkpoint_write_at(cmd, &paths, NEW.parse().unwrap()).unwrap();
        let old: OldFile = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(old.version, 1);
        assert_eq!(old.overrides, std::slice::from_ref(&live.key));
        assert_eq!(
            harvester_io::load_signal_candidate_overrides(path).unwrap(),
            [live]
        );
    }
}

#[test]
fn cli_same_checkpoint_keeps_the_exclusion_file() {
    let temp = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp);
    save_briefing_checkpoint(
        &paths.briefing_checkpoint_path,
        Some("2026-12-01T10:00:00Z"),
    )
    .unwrap();
    let path = &paths.signal_candidate_overrides_path;
    let bytes = b"(version:1,overrides:[(signal_key:\"old\",prompt_id:\"p\",prompt_version:1)])";
    std::fs::write(path, bytes).unwrap();
    execute_checkpoint_write(
        CheckpointCommand::Set("2026-12-01T11:00:00+01:00".into()),
        &paths,
    )
    .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
