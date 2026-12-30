//! Blank, damaged and unreadable checkpoint files.

use super::*;
use crate::archive_out_support::OTHER_TARGET;

#[test]
fn checkpoint_cli_edits_report_the_kept_copy_on_stderr() {
    let damaged = b"(since_utc: None, portfolio: {";
    for args in [
        &["--set-checkpoint", SINCE][..],
        &["--set-checkpoint-now"],
        &["--clear-checkpoint"],
    ] {
        let fixture = Fixture::empty();
        fs::write(&fixture.checkpoint, damaged).unwrap();
        let result = fixture.binary().args(args).output().unwrap();
        let stderr = String::from_utf8(result.stderr).unwrap();
        assert_eq!(result.status.code(), Some(0), "{args:?}: {stderr}");
        assert!(result.stdout.is_empty(), "{args:?}");
        let kept = fs::read_dir(&fixture.output)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".briefing_checkpoint.unreadable-")
            })
            .expect("the CLI edit should have kept the damaged checkpoint");
        assert_eq!(fs::read(&kept).unwrap(), damaged);
        let expected = format!(
            "harvester_batch: the damaged checkpoint was kept as {}; morning records start anew",
            kept.display()
        );
        assert!(
            stderr.lines().any(|line| line == expected),
            "{args:?}: stderr did not name the kept checkpoint: {stderr:?}"
        );
    }
}

#[test]
fn checkpoint_cli_show_warns_on_malformed_checkpoint() {
    let fixture = Fixture::empty();
    for (since_field, stdout) in [
        (format!("Some(\"{SINCE}\")"), SINCE),
        ("None".into(), "NONE"),
    ] {
        let damaged = format!(
            "(\n since_utc: {since_field},\n portfolio: {{\"a\": (confirmed_until_utc: Some(\"not-a-date\"))}},\n)"
        );
        fs::write(&fixture.checkpoint, &damaged).unwrap();
        let result = fixture.binary().arg("--show-checkpoint").output().unwrap();
        let stderr = String::from_utf8(result.stderr).unwrap();
        assert_eq!(result.status.code(), Some(0), "{stderr}");
        assert_eq!(result.stdout, format!("{stdout}\n").as_bytes());
        assert_eq!(fs::read(&fixture.checkpoint).unwrap(), damaged.as_bytes());
        let prefix = format!(
            "harvester_batch: warning: malformed checkpoint {} at ",
            fixture.checkpoint.display()
        );
        let position = stderr
            .lines()
            .find_map(|line| {
                line.strip_prefix(&prefix)?
                    .strip_suffix("; the morning run stops until the checkpoint is changed")
            })
            .unwrap_or_else(|| panic!("stderr did not explain malformed checkpoint: {stderr:?}"));
        for coordinate in position.split('-') {
            let (line, column) = coordinate.split_once(':').unwrap();
            assert_eq!(line, "3", "unexpected parse position: {position}");
            assert!(column.parse::<usize>().unwrap() > 0);
        }
    }
}

#[test]
fn checkpoint_cli_show_prints_no_damage_warning_for_blank_checkpoint() {
    let fixture = Fixture::empty();
    fs::write(&fixture.checkpoint, b"").unwrap();
    let result = fixture.binary().arg("--show-checkpoint").output().unwrap();
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(0), "{stderr}");
    assert_eq!(result.stdout, b"NONE\n");
    assert!(
        !stderr.contains("harvester_batch: warning:"),
        "blank checkpoint emitted a damage warning: {stderr:?}"
    );
    assert!(fs::read(&fixture.checkpoint).unwrap().is_empty());
}

#[test]
fn checkpoint_cli_show_warns_on_unreadable_checkpoint() {
    let fixture = Fixture::empty();
    fs::remove_file(&fixture.checkpoint).unwrap();
    fs::create_dir(&fixture.checkpoint).unwrap();
    let read_error = fs::read(&fixture.checkpoint).unwrap_err();

    let result = fixture.binary().arg("--show-checkpoint").output().unwrap();
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(0), "{stderr}");
    assert_eq!(result.stdout, b"NONE\n");
    let expected = format!(
        "harvester_batch: warning: failed to read checkpoint {}: {read_error}",
        fixture.checkpoint.display()
    );
    assert!(
        stderr.lines().any(|line| line == expected),
        "stderr did not explain unreadable checkpoint: {stderr:?}"
    );
}

#[test]
fn malformed_checkpoint_with_records_never_replaces() {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    let old = fixture.seed_target(SINCE, old_until);
    fixture.seed_two_records(old_until);
    fixture.confirm(old_until);
    let damaged = fixture.damage_checkpoint();

    fixture
        .run("normal")
        .result(20, "cycle_failed", Some("record_unreadable"));
    fixture.assert_no_poll();
    assert_eq!(fs::read(&fixture.target).unwrap(), old.as_bytes());
    fixture.assert_damaged_checkpoint_untouched(&damaged);
    assert!(fixture.kept().is_empty());
}

#[test]
fn blank_checkpoint_allows_the_same_morning_export_as_a_missing_file() {
    let old_until = "2026-09-19T00:00:00Z";
    for blank in [false, true] {
        let fixture = Fixture::with_article();
        fixture.seed_target(SINCE, old_until);
        fixture.confirm(old_until);
        if blank {
            fs::write(&fixture.checkpoint, b"").unwrap();
        } else {
            fs::remove_file(&fixture.checkpoint).unwrap();
        }
        let result = fixture.run("normal").result(0, "exported", None);
        assert_eq!(result["since_utc"], old_until);
        assert_eq!(result["articles"], 1);
        assert!(fixture.archive().contains("A canned summary"));
    }
}

#[test]
fn checkpoint_damaged_before_intent_save_prevents_publication() {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    let old = fixture.seed_target(SINCE, old_until);
    fixture.seed_two_records(old_until);

    fixture
        .run("damage-before-intent")
        .result(21, "export_failed", Some("record_not_saved"));
    assert_eq!(fs::read(&fixture.target).unwrap(), old.as_bytes());
    let damaged = fs::read(fixture.output.join("damaged-checkpoint-bytes")).unwrap();
    assert!(std::str::from_utf8(&damaged)
        .unwrap()
        .contains(OTHER_TARGET));
    fixture.assert_damaged_checkpoint_untouched(&damaged);
    assert!(fixture.kept().is_empty());
}

#[test]
fn checkpoint_damaged_before_completion_save_keeps_file_and_reports_checkpoint_not_saved() {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    let old = fixture.seed_target(SINCE, old_until);
    fixture.seed_two_records(old_until);

    let result =
        fixture
            .run("damage-before-completion")
            .result(0, "exported", Some("checkpoint_not_saved"));
    let published = fs::read(&fixture.target).unwrap();
    assert_ne!(published, old.as_bytes());
    assert_eq!(result["articles"], 1);
    let damaged = fs::read(fixture.output.join("damaged-checkpoint-bytes")).unwrap();
    assert!(std::str::from_utf8(&damaged)
        .unwrap()
        .contains(OTHER_TARGET));
    fixture.assert_damaged_checkpoint_untouched(&damaged);

    fixture
        .run("normal")
        .result(20, "cycle_failed", Some("record_unreadable"));
    fixture.assert_damaged_checkpoint_untouched(&damaged);
    assert_eq!(fs::read(&fixture.target).unwrap(), published);
}
