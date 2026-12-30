//! A source list or saved history that is missing, damaged or changes during the run.

use super::*;

fn morning_with_source_list(contents: Option<&str>, code: i32) {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    seed_processed_archive(&fixture, old_until);
    // Reconcile and save the startup record, with intake held back.
    stop_before_intake(&fixture);
    let target = fs::read(&fixture.target).unwrap();
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    let checkpoint = fs::read(&fixture.checkpoint).unwrap();
    let path = fixture.output.join(".sources.ron");
    if let Some(contents) = contents {
        fs::write(path, contents).unwrap();
    } else {
        fs::remove_file(path).unwrap();
    }

    let run = fixture.run("normal");
    if code == 0 {
        assert_eq!(run.result(0, "exported", None)["articles"], 1);
        assert!(fixture.archive().contains("A canned summary"));
        return;
    }
    run.result(20, "cycle_failed", Some("source_registry_unreadable"));
    let result_start = run.stdout.rfind("HARVESTER_RESULT ").unwrap();
    assert_eq!(
        &run.stdout.as_bytes()[result_start..],
        include_bytes!("../fixtures/result_line/source_registry_unreadable.txt"),
    );
    assert_eq!(fs::read(&fixture.target).unwrap(), target);
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert_eq!(fs::read(&fixture.checkpoint).unwrap(), checkpoint);
    assert!(fixture.kept().is_empty());
}

#[test]
fn morning_with_unreadable_source_list_does_not_publish() {
    morning_with_source_list(Some("(sources: ["), 20);
}

#[test]
fn morning_with_missing_source_list_does_not_publish() {
    morning_with_source_list(None, 20);
}

#[test]
fn morning_with_empty_source_list_exports_carried_over_article() {
    morning_with_source_list(Some("(sources: [])"), 0);
}

#[test]
fn plain_batch_with_unreadable_source_list_exits_1_and_says_so() {
    let fixture = Fixture::empty();
    let path = fixture.output.join(".sources.ron");
    fs::write(&path, "(sources: [").unwrap();
    let output = fixture.binary().output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stdout}\n{stderr}");
    assert!(
        stdout.lines().any(|line| line.starts_with(&format!(
            "Source list {} could not be read:",
            path.display()
        )) && line.ends_with("No sources were polled.")),
        "{stdout}"
    );
    assert!(fixture.state_exists());
}

#[test]
fn plain_batch_default_path_missing_list_exits_0() {
    let fixture = Fixture::empty();
    fs::remove_file(fixture.output.join(".sources.ron")).unwrap();
    let output = fixture.binary().output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("No sources were polled."), "{stdout}");
}

#[test]
fn unavailable_history_warns_twice_when_the_morning_cycle_fails() {
    let fixture = Fixture::empty();
    let path = fixture.output.join(".harvester_state.ron");
    // A directory gives a persistent read error on both Windows and Unix.
    fs::create_dir(&path).unwrap();
    let run = fixture.run("normal");
    run.result(20, "cycle_failed", Some("runtime_state_unreadable"));
    run.assert_runtime_notices("Saved history could not be read: .harvester_state.ron");
    assert!(path.is_dir());
    assert!(fixture
        .log()
        .contains("runtime state not saved this session"));
}

#[test]
fn no_save_morning_leaves_target_untouched() {
    let fixture = Fixture::empty();
    let old_until = "2026-09-19T00:00:00Z";
    let archive = fixture.seed_target(SINCE, old_until);
    fixture.confirm(old_until);
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    // A directory gives a persistent read error on both Windows and Unix.
    fs::create_dir(fixture.output.join(".harvester_state.ron")).unwrap();

    let run = fixture.run("normal");
    let result = run.result(20, "cycle_failed", Some("runtime_state_unreadable"));
    assert!(result["cost_usd"].is_null());
    assert_eq!(result["since_utc"], old_until);
    let result_start = run.stdout.rfind("HARVESTER_RESULT ").unwrap();
    assert_eq!(
        &run.stdout.as_bytes()[result_start..],
        include_bytes!("../fixtures/result_line/runtime_state_unreadable.txt")
    );
    fixture.assert_no_poll();
    assert_eq!(fs::read(&fixture.target).unwrap(), archive.as_bytes());
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert!(fixture.kept().is_empty());
}

#[test]
fn recovery_failure_morning_reports_the_same_reason() {
    let fixture = Fixture::empty();
    let run = fixture.run("runtime-recovery-failure");
    let result = run.result(20, "cycle_failed", Some("runtime_state_unreadable"));
    assert!(result["cost_usd"].is_null());
    assert!(run
        .stdout
        .contains("Saved history is damaged and could not be backed up"));
    fixture.assert_no_poll();
    assert!(!fixture.target.exists());
}

#[test]
fn morning_refusal_before_gate_fails_with_runtime_state_unreadable() {
    let fixture = Fixture::with_missing_history_and_article();
    let old_until = "2026-09-19T00:00:00Z";
    let archive = fixture.seed_target(SINCE, old_until);
    fixture.confirm(old_until);
    let sidecar = fs::read(fixture.sidecar()).unwrap();

    let run = fixture.run("runtime-refusal-before-gate");
    let result = run.result(20, "cycle_failed", Some("runtime_state_unreadable"));
    assert!(result["cost_usd"].is_number());
    assert!(run
        .stdout
        .contains("appeared after the Harvester started without it"));
    assert_eq!(fs::read(&fixture.target).unwrap(), archive.as_bytes());
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert!(fixture.kept().is_empty());
    fixture.assert_runtime_state_reappearance_untouched();
}

#[test]
fn morning_refusal_after_loop_settles_before_gate_fails() {
    let fixture = Fixture::with_missing_history_and_article();
    let old_until = "2026-09-19T00:00:00Z";
    let archive = fixture.seed_target(SINCE, old_until);
    fixture.confirm(old_until);
    let sidecar = fs::read(fixture.sidecar()).unwrap();

    let run = fixture.run("runtime-refusal-after-loop-settles");
    run.result(20, "cycle_failed", Some("runtime_state_unreadable"));
    assert_eq!(fs::read(&fixture.target).unwrap(), archive.as_bytes());
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert!(
        fixture.record().contains("pending_until_utc: None"),
        "the gate should have blocked the publication intent"
    );
    fixture.assert_runtime_state_reappearance_untouched();
}

#[test]
fn morning_refusal_after_publication_keeps_the_result() {
    let fixture = Fixture::with_missing_history_and_article();
    let run = fixture.run("runtime-refusal-after-publication");
    let result = run.result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert_eq!(
        fs::read(&fixture.target).unwrap(),
        fs::read(fixture.output.join("published-archive-bytes")).unwrap()
    );
    assert_eq!(
        fixture.checkpoint_since().as_deref(),
        result["until_utc"].as_str()
    );
    assert!(run
        .stdout
        .contains("appeared after the Harvester started without it"));
    fixture.assert_runtime_state_reappearance_untouched();
}

#[test]
fn recovered_history_reports_its_backup_at_startup_and_in_the_summary() {
    let fixture = Fixture::empty();
    let path = fixture.output.join(".harvester_state.ron");
    fs::write(&path, "truncated").unwrap();
    let run = fixture.run("normal");
    run.result(10, "nothing_new", None);
    run.assert_runtime_notices("Unreadable runtime state preserved in .harvester_state.pre-slim-");
    assert!(
        harvester_io::load_runtime_state(&path, &fixture.output)
            .unwrap()
            .snapshot
            .links_in_store
    );
}
