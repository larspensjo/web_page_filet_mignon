mod archive_out_support;
#[path = "../examples/replay_support/mod.rs"]
#[allow(dead_code)]
mod replay_support;

use archive_out_support::{Capture, ContractFixture, Fixture, CHILD_MARKER, OTHER_TARGET, SINCE};
use harvester_batch::{run_main, Args, HostServices};
use harvester_io::{acquire_lock, DESKTOP_LOCK_IDENTITY};
use std::{fs, time::Duration};

#[test]
fn archive_contract_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let argv: Vec<String> = serde_json::from_str(&std::env::var(CHILD_MARKER).unwrap()).unwrap();
    let args = Args::try_parse_cli(argv).unwrap();
    let services = HostServices::contract_fixture(&args);
    harvester_batch::initialize_logging();
    std::process::exit(run_main(args, services));
}

fn morning_with_source_list(contents: Option<&str>, code: i32) {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    fixture.seed_target(SINCE, old_until);
    fixture.seed_record(old_until);
    fixture.confirm(old_until);
    // Reconcile and save the startup record, with intake held back.
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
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
        include_bytes!("fixtures/result_line/source_registry_unreadable.txt"),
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
        include_bytes!("fixtures/result_line/runtime_state_unreadable.txt")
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

#[test]
fn fresh_target_is_published_and_the_result_appears_once_at_the_end() {
    let fixture = Fixture::with_article();
    let result = fixture.run("normal").result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert_eq!(result["since_utc"], SINCE);
    assert_eq!(result["path"].as_str(), fixture.target.to_str());
    assert!(result["previous_kept"].is_null());
    assert!(result["cost_usd"].as_f64().unwrap() > 0.0);
    assert_eq!(result["archive_schema"], 2);
    assert_eq!(result.get("commit"), Some(&serde_json::Value::Null));
    let until = result["until_utc"].as_str().unwrap();
    assert!(until.ends_with('Z') && !until.contains('.'));
    assert!(fixture
        .archive()
        .contains(&format!("window_until_utc: {until}")));
    assert!(fixture.archive().contains("A canned summary"));
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(until));
    assert!(fixture.record().contains("pending_until_utc: None"));
    assert!(!fixture.sidecar().exists());
}

#[test]
fn real_batch_reports_the_startup_commit_on_argument_errors() {
    const ENV: &str = "HARVESTER_MORNING_COMMIT";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    let fixture = Fixture::empty();
    for (flag, reason) in [
        (Some("--unknown-option"), "invalid_arguments"),
        (None, "invalid_archive_out"),
    ] {
        for (commit, expected) in [
            (None, serde_json::Value::Null),
            (Some("invalid"), serde_json::Value::Null),
            (Some(COMMIT), serde_json::Value::from(COMMIT)),
        ] {
            let mut command = fixture.binary();
            command.args(["--archive-out", "relative.md"]).args(flag);
            if let Some(commit) = commit {
                command.env(ENV, commit);
            } else {
                command.env_remove(ENV);
            }
            let result = command.capture().result(2, "usage_error", Some(reason));
            assert_eq!(result.get("commit"), Some(&expected));
        }
    }
}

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
fn a_processed_target_is_replaced() {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    let old = fixture.seed_target(SINCE, old_until);
    fixture.seed_record(old_until);
    fixture.confirm(old_until);
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    let result = fixture.run("normal").result(0, "exported", None);
    assert_eq!(result["since_utc"], old_until);
    assert!(result["previous_kept"].is_null());
    assert_eq!(result["previous_superseded"], false);
    assert_ne!(fixture.archive(), old);
    assert!(fixture.kept().is_empty());
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
}

#[test]
fn seeded_desktop_checkpoint_keeps_previous_archive() {
    let fixture = Fixture::with_article();
    let old = fixture.seed_target(SINCE, "2026-09-19T00:00:00Z");
    let noon = "2026-09-19T12:00:00Z";
    harvester_io::save_briefing_checkpoint(&fixture.checkpoint, Some(noon)).unwrap();
    let result = fixture.run("normal").result(0, "exported", None);
    assert_eq!(result["since_utc"], noon);
    assert_eq!(result["articles"], 1);
    let path = result["previous_kept"]
        .as_str()
        .expect("seeded start publication left no kept copy");
    assert_eq!(fs::read(path).unwrap(), old.as_bytes());
    assert_eq!(fixture.kept(), [std::path::PathBuf::from(path)]);
    assert_ne!(fixture.archive(), old);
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

#[test]
fn unconfirmed_targets_are_kept_and_supersession_uses_the_window_start() {
    for (old_since, superseded) in [(SINCE, true), ("2026-09-17T00:00:00Z", false)] {
        let fixture = Fixture::with_article();
        let old = fixture.seed_target(old_since, "2026-09-19T00:00:00Z");
        let result = fixture.run("normal").result(0, "exported", None);
        let kept = fixture
            .target
            .with_file_name("archive-unprocessed-20260919T000000Z.md");
        assert_eq!(result["previous_kept"].as_str(), kept.to_str());
        assert_eq!(result["previous_superseded"], superseded);
        assert_eq!(fs::read_to_string(kept).unwrap(), old);
        assert_ne!(fixture.archive(), old);
    }
}

#[test]
fn nothing_new_leaves_files_and_checkpoint_unchanged_but_records_confirmation() {
    let fixture = Fixture::with_article();
    let confirmed = "2026-09-21T00:00:00Z";
    fixture.seed_target(SINCE, confirmed);
    fixture.seed_record(confirmed);
    fixture.confirm(confirmed);
    let old = fs::read(&fixture.target).unwrap();
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    let result = fixture.run("normal").result(10, "nothing_new", None);
    assert_eq!(result["articles"], 0);
    assert_eq!(result["since_utc"], confirmed);
    assert!(result["until_utc"].is_null());
    assert!(result["path"].is_null());
    assert_eq!(fs::read(&fixture.target).unwrap(), old);
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    let record = fixture.record();
    let start = format!("confirmed_until_utc: Some(\"{confirmed}\"),");
    let evidence = format!("consumer_confirmed_until_utc: Some(\"{confirmed}\"),");
    assert!(record.lines().any(|line| line.trim() == start));
    assert!(record.lines().any(|line| line.trim() == evidence));
}

#[test]
fn a_scoring_failure_is_named_in_the_result_without_blocking_the_run() {
    let fixture = Fixture::with_article();
    let result = fixture
        .run("scoring-failure")
        .result(10, "nothing_new", None);
    assert_eq!(result["left_out_articles"], 1);
    assert_eq!(
        result["left_out"],
        serde_json::json!([{
            "url": "https://carry-over.synthetic/article-0",
            "title": "Synthetic carry-over article 0",
            "reason": "failed:scoring"
        }])
    );
    assert!(result["until_utc"].is_null());
    assert!(!fixture.target.exists());
    let retry = fixture.run("normal").result(10, "nothing_new", None);
    assert_eq!(retry["left_out"], serde_json::json!([]));
    assert!(!fixture.target.exists());
}

#[test]
fn morning_logs_each_left_out_url_and_reason() {
    for (mode, code, status, result_reason, url, omission_reason) in [
        (
            "scoring-failure",
            10,
            "nothing_new",
            None,
            "https://carry-over.synthetic/article-0",
            "failed:scoring",
        ),
        (
            "export-failure",
            21,
            "export_failed",
            Some("export_write_failed"),
            "https://carry-over.synthetic/unfinished",
            "not_finished",
        ),
    ] {
        let fixture = Fixture::with_article();
        fixture.run(mode).result(code, status, result_reason);
        let log = fixture.log();
        let omissions: Vec<_> = log
            .lines()
            .filter_map(|line| line.split_once("[morning-archive] left_out "))
            .map(|(_, entry)| entry)
            .collect();
        let expected = format!(
            "target={} url={url} reason={omission_reason}",
            fixture.target.display()
        );
        assert_eq!(omissions, [expected.as_str()], "{mode}");
    }
}

#[test]
fn archive_result_v2_keys_are_in_contract_order() {
    let fixture = Fixture::with_article();
    let run = fixture.run("normal");
    let result = run.result(0, "exported", None);
    assert_eq!(result["v"], 2);
    assert_eq!(result["left_out_articles"], 0);
    assert_eq!(result["left_out"], serde_json::json!([]));
    run.assert_result_key_order(&[
        "v",
        "status",
        "articles",
        "path",
        "previous_kept",
        "previous_superseded",
        "cost_usd",
        "cost_basis",
        "archive_schema",
        "since_utc",
        "until_utc",
        "failed_sources",
        "left_out_articles",
        "left_out",
        "lock_holder",
        "reason",
        "commit",
    ]);
}

#[test]
fn missing_or_unreadable_openai_stops_before_the_poll() {
    for (mode, reason) in [
        ("missing-key", "missing_openai_key"),
        ("empty-key", "missing_openai_key"),
        ("unreadable-key", "credential_unreadable"),
    ] {
        let fixture = Fixture::with_article();
        let result = fixture.run(mode).result(2, "usage_error", Some(reason));
        assert!(result["cost_usd"].is_null());
        assert!(!fixture.target.exists());
        fixture.assert_no_poll();
    }
}

#[test]
fn lock_refusal_reports_the_holder_and_never_polls() {
    let fixture = Fixture::empty();
    let _guard = acquire_lock(&fixture.output, DESKTOP_LOCK_IDENTITY, false).unwrap();
    let result = fixture.run("normal").result(22, "locked", None);
    let holder = result["lock_holder"].as_str().unwrap();
    assert!(holder.contains("the Harvester window"));
    assert!(holder.contains(&std::process::id().to_string()));
    assert!(holder.contains("started:"));
    fixture.assert_no_poll();
}

#[test]
fn graceful_interrupt_before_export_keeps_the_checkpoint() {
    let fixture = Fixture::with_article();
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
    assert!(!fixture.target.exists());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    assert!(fixture.state_exists());
}

#[test]
fn interrupt_after_export_request_reports_the_publication_result() {
    for (mode, code, status, reason) in [
        ("interrupt-after", 0, "exported", None),
        (
            "interrupt-export-failure",
            21,
            "export_failed",
            Some("export_write_failed"),
        ),
    ] {
        let fixture = Fixture::with_article();
        fixture.run(mode).result(code, status, reason);
        assert_eq!(fixture.target.is_file(), code == 0);
    }
}

#[test]
fn a_second_interrupt_is_a_crash_and_the_next_run_reconciles_the_intent() {
    let fixture = Fixture::with_article();
    fixture.run("interrupt-twice").crash(130);
    assert!(!fixture.target.exists());
    assert!(fixture.record().contains("pending_until_utc: Some("));
    #[cfg(not(windows))]
    fixture.clear_crash_lock();
    fixture.run("normal").result(0, "exported", None);
    assert!(fixture.record().contains("pending_until_utc: None"));
}

#[test]
fn crash_after_each_publication_step_leaves_complete_names_and_next_run_reconciles() {
    for (step, kept, published) in [
        ("CleanedStaleTemps", false, false),
        ("SyncedNewArchive", false, false),
        ("CheckedTarget", false, false),
        ("SyncedKeptArchive", false, false),
        ("KeptPrevious", true, false),
        ("ReplacedTarget", true, true),
        ("ReportedCompletion", true, true),
    ] {
        let fixture = Fixture::with_article();
        let old = fixture.seed_target(SINCE, "2026-09-19T00:00:00Z");
        fixture.run(&format!("crash-{step}")).crash(91);
        let after_crash = fixture.archive();
        let copies = fixture.kept();
        assert_eq!(after_crash == old, !published, "{step}");
        assert_eq!(copies.len(), usize::from(kept), "{step}");
        if kept {
            assert_eq!(fs::read_to_string(&copies[0]).unwrap(), old, "{step}");
        }
        assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE), "{step}");
        assert!(
            fixture.record().contains("pending_until_utc: Some("),
            "{step}"
        );
        #[cfg(not(windows))]
        fixture.clear_crash_lock();
        if published {
            let until = after_crash
                .lines()
                .find_map(|line| line.strip_prefix("window_until_utc: "))
                .unwrap();
            fixture.confirm(until);
            let result = fixture.run("normal").result(10, "nothing_new", None);
            assert_eq!(result["since_utc"], until, "{step}");
            assert_eq!(fixture.checkpoint_since().as_deref(), Some(until), "{step}");
            assert_eq!(fixture.archive(), after_crash, "{step}");
            assert_eq!(fixture.kept(), copies, "{step}");
        } else {
            let result = fixture.run("normal").result(0, "exported", None);
            assert_eq!(result["since_utc"], SINCE, "{step}");
            assert_eq!(fixture.kept().len(), 1, "{step}");
            assert_eq!(
                fs::read_to_string(&fixture.kept()[0]).unwrap(),
                old,
                "{step}"
            );
        }
        assert!(
            fixture.record().contains("pending_until_utc: None"),
            "{step}"
        );
    }
}

#[test]
fn lost_export_ack_checks_the_target_index_and_finishes_under_the_watchdog() {
    for (mode, code, status) in [
        ("drop-success", 0, "exported"),
        ("close-success", 0, "exported"),
        ("drop-failure", 21, "export_failed"),
    ] {
        let fixture = Fixture::with_article();
        if code == 0 {
            fixture.seed_target(SINCE, "2026-09-19T00:00:00Z");
        }
        let run = fixture.run(mode);
        assert!(run.elapsed < Duration::from_secs(25));
        let result = run.result(code, status, Some("export_ack_lost"));
        assert_eq!(fixture.target.is_file(), code == 0);
        if code == 0 {
            assert_eq!(result["articles"], 1);
            assert_eq!(result["previous_kept"].as_str(), fixture.kept()[0].to_str());
            assert_eq!(result["previous_superseded"], true);
            assert_eq!(
                fixture.checkpoint_since().as_deref(),
                result["until_utc"].as_str()
            );
        } else {
            assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
            assert_eq!(result["articles"], 0);
        }
    }
}

#[test]
fn an_active_publication_step_can_outlast_the_watchdog() {
    let fixture = Fixture::with_article();
    let old = fixture.seed_target(SINCE, "2026-09-19T00:00:00Z");
    let result = fixture.run("slow-publication").result(0, "exported", None);
    let kept = fixture.kept();
    assert_eq!(kept.len(), 1);
    assert_eq!(result["previous_kept"].as_str(), kept[0].to_str());
    assert_eq!(fs::read_to_string(&kept[0]).unwrap(), old);
    assert_ne!(fixture.archive(), old);
}

#[test]
fn recovery_reports_the_kept_archive_when_the_worker_stops_before_its_receipt() {
    let fixture = Fixture::with_article();
    let old = fixture.seed_target(SINCE, "2026-09-19T00:00:00Z");
    let result =
        fixture
            .run("lose-publication-receipt")
            .result(0, "exported", Some("export_ack_lost"));
    let kept = fixture.kept();
    assert_eq!(kept.len(), 1);
    assert_eq!(result["previous_kept"].as_str(), kept[0].to_str());
    assert_eq!(result["previous_superseded"], true);
    assert_eq!(fs::read_to_string(&kept[0]).unwrap(), old);
    assert_eq!(
        fixture.checkpoint_since().as_deref(),
        result["until_utc"].as_str()
    );
}

#[test]
fn publication_intent_precedes_rename_and_the_checkpoint_write_follows_it() {
    let fixture = Fixture::with_article();
    fixture.run("observe-order").result(0, "exported", None);
    let log = fs::read_to_string(fixture.output.join("publication-order")).unwrap();
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        ["intent", "intent", "rename", "checkpoint"]
    );
}

#[test]
fn invalid_cli_paths_and_conflicts_use_the_binary_result_contract() {
    let fixture = Fixture::empty();
    for target in [
        "relative.md".into(),
        fixture.target.with_file_name("missing").join("archive.md"),
        fixture.output.join("archive.md"),
        fixture.output.join("inner/../archive.md"),
    ] {
        fs::create_dir_all(fixture.output.join("inner")).unwrap();
        fixture
            .binary()
            .arg("--archive-out")
            .arg(target)
            .capture()
            .result(2, "usage_error", Some("invalid_archive_out"));
    }
    for flag in [
        "--unknown-option",
        "--show-checkpoint",
        "--clear-checkpoint",
        "--set-checkpoint-now",
    ] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .arg(flag)
            .capture()
            .result(2, "usage_error", Some("invalid_arguments"));
    }
    for (flag, value) in [
        ("--set-checkpoint", SINCE),
        ("--import-saved-web-dir", "saved"),
    ] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .args([flag, value])
            .capture()
            .result(2, "usage_error", Some("invalid_arguments"));
    }
    fixture.binary().arg("--archive-out").capture().result(
        2,
        "usage_error",
        Some("invalid_arguments"),
    );
    fixture
        .binary()
        .arg(format!("--archive-out={}", fixture.target.display()))
        .arg("--unknown-option")
        .capture()
        .result(2, "usage_error", Some("invalid_arguments"));
}

#[test]
fn help_and_version_keep_clap_output_and_exit_without_a_result_line() {
    let fixture = Fixture::empty();
    for flag in ["--help", "--version"] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .arg(flag)
            .capture()
            .crash(0);
    }
}

#[test]
fn startup_reports_window_and_record_errors_before_polling() {
    for (mode, code, status, reason) in [
        ("normal", 2, "usage_error", "no_window_start"),
        (
            "startup-record-failure",
            20,
            "cycle_failed",
            "record_not_saved",
        ),
        ("normal", 20, "cycle_failed", "record_unreadable"),
        ("runtime-failure", 20, "cycle_failed", "startup_stalled"),
        ("startup-watchdog", 20, "cycle_failed", "startup_stalled"),
        (
            "startup-disconnected",
            20,
            "cycle_failed",
            "startup_stalled",
        ),
    ] {
        let fixture = Fixture::empty();
        if reason == "no_window_start" {
            fs::remove_file(&fixture.checkpoint).unwrap();
        } else if reason == "record_unreadable" {
            fs::remove_file(&fixture.checkpoint).unwrap();
            fs::create_dir(&fixture.checkpoint).unwrap();
        }
        let result = fixture.run(mode).result(code, status, Some(reason));
        assert!(result["cost_usd"].is_null());
        assert!(!fixture.target.exists());
        fixture.assert_no_poll();
    }
}

#[test]
fn a_missing_brave_key_is_counted_and_only_total_poll_failure_blocks() {
    for has_success in [true, false] {
        let fixture = Fixture::empty();
        fixture.brave_sources(has_success);
        let run = fixture.run("normal");
        let result = if has_success {
            run.result(10, "nothing_new", None)
        } else {
            run.result(20, "cycle_failed", Some("total_failure"))
        };
        assert_eq!(result["failed_sources"], 1);
        run.assert_printed_failed_source("brave");
        assert!(fixture
            .log()
            .contains("[morning-archive] failed_source id=brave reason="));
        assert!(!fixture.target.exists());
    }
}

#[test]
fn refusing_the_results_store_or_startup_readiness_still_allows_intake() {
    for (mode, reason) in [
        ("normal", "result_store_unavailable"),
        ("failed-contexts", "saved_results_unavailable"),
    ] {
        let fixture = Fixture::empty();
        if mode == "normal" {
            fs::write(fixture.output.join(".summary_cache.ron"), "damaged").unwrap();
        } else {
            fixture.remove_required_context();
        }
        fixture.run(mode).result(20, "cycle_failed", Some(reason));
        assert!(fixture.log().contains("[source-poll] polling requested"));
        assert!(fixture.state_exists());
        assert!(!fixture.target.exists());
    }
}

#[test]
fn cycle_channel_loss_still_flushes_and_persists_before_reporting() {
    let fixture = Fixture::empty();
    fixture
        .run("cycle-disconnected")
        .result(20, "cycle_failed", Some("cycle_stalled"));
    assert!(fixture.state_exists());
    assert!(fixture.output.join("flush-called").exists());
    assert!(!fixture.target.exists());
}

#[test]
fn intent_save_failure_prevents_publication_and_completion_save_failure_keeps_it() {
    for (mode, code, status, reason) in [
        (
            "intent-record-failure",
            21,
            "export_failed",
            "record_not_saved",
        ),
        (
            "completion-record-failure",
            0,
            "exported",
            "checkpoint_not_saved",
        ),
    ] {
        let fixture = Fixture::with_article();
        fixture.run(mode).result(code, status, Some(reason));
        assert_eq!(fixture.target.is_file(), code == 0);
        assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    }
}

#[test]
fn worker_failure_is_export_failed_without_advancing_the_checkpoint() {
    let fixture = Fixture::with_article();
    let result =
        fixture
            .run("export-failure")
            .result(21, "export_failed", Some("export_write_failed"));
    assert_eq!(result["left_out_articles"], 0);
    assert_eq!(result["left_out"], serde_json::json!([]));
    assert!(fixture
        .record()
        .contains("https://carry-over.synthetic/unfinished"));
    assert!(!fixture.target.is_file());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
}

#[test]
fn refused_key_keeps_the_article_for_export_on_the_next_run() {
    let fixture = Fixture::with_article();
    let until = "2026-09-19T00:00:00Z";
    let target = fixture.seed_target(SINCE, until);
    fixture.confirm(until);
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    // The previous confirmation is already durable. No startup reconciliation is due.
    let key = harvester_core::morning_archive::target_key(&fixture.target);
    let checkpoint = format!(
        r#"(since_utc: Some("{until}"), portfolio: {{{key:?}: (
            confirmed_until_utc: Some("{until}"), consumer_confirmed_until_utc: Some("{until}"),
            last_archive_until_utc: Some("{until}"), pending_until_utc: None,
            confirmation_tracked: true, left_out: {{"https://example.org/older": None}}
        )}})"#
    );
    fs::write(&fixture.checkpoint, &checkpoint).unwrap();
    let refused = fixture.run("refused-key");
    let target_after = fs::read(&fixture.target).unwrap();
    let sidecar_after = fs::read(fixture.sidecar()).unwrap();
    let checkpoint_after = fs::read(&fixture.checkpoint).unwrap();
    let kept_after = fixture.kept();

    // Check the retry first so a regression reports the permanent loss directly.
    let retry = fixture.run("normal");
    assert!(
        retry.stdout.contains(r#""status":"exported""#),
        "run 2 must export the refused article: {}",
        retry.stdout
    );
    let result = retry.result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert!(fixture
        .archive()
        .contains("https://carry-over.synthetic/article-0"));

    let failed = refused.result(
        20,
        "cycle_failed",
        Some(harvester_core::morning_archive::AI_ACCESS_REFUSED),
    );
    assert!(failed["until_utc"].is_null());
    assert_eq!(failed["articles"], 0);
    assert_eq!(target_after, target.as_bytes());
    assert_eq!(sidecar_after, sidecar);
    assert_eq!(
        checkpoint_after,
        checkpoint.as_bytes(),
        "checkpoint including the portfolio record changed"
    );
    assert!(kept_after.is_empty());
}

#[test]
fn isolated_validation_failure_is_left_out_and_named() {
    let fixture = Fixture::with_article();
    let result = fixture
        .run("invalid-triage")
        .result(10, "nothing_new", None);
    assert_eq!(
        result["left_out"],
        serde_json::json!([{
            "url": "https://carry-over.synthetic/article-0",
            "title": "Synthetic carry-over article 0",
            "reason": "failed:triage"
        }])
    );
    assert!(fixture
        .record()
        .contains("https://carry-over.synthetic/article-0"));
}

#[test]
fn isolated_http_400_leaves_out_only_the_failed_article() {
    assert_isolated_http_failure("triage-http-400");
}

#[test]
fn isolated_http_501_waits_for_a_later_morning() {
    let (fixture, _) = isolated_wait("triage-http-501");
    assert!(!fixture
        .log()
        .contains(r#"article dispatch halted kind="system_failure""#));
    assert!(fixture.portfolio().left_out.is_empty());
    assert!(fixture.portfolio().waiting.contains_key(WAITING_URL));
}

const WAITING_URL: &str = "https://carry-over.synthetic/article-1";

fn isolated_wait(mode: &str) -> (Fixture, archive_out_support::Run) {
    let fixture = Fixture::with_outage_articles(2);
    let run = fixture.run(mode);
    let result = run.result(0, "exported", None);
    assert_eq!(result["left_out"], serde_json::json!([]));
    assert_eq!(result["articles"], 1);
    assert!(fixture.archive().contains(archive_out_support::URL));
    assert!(!fixture.archive().contains(WAITING_URL));
    (fixture, run)
}

fn retry_waiting() -> (Fixture, serde_json::Value) {
    let (fixture, first) = isolated_wait("isolated-503+normal");
    let result = first.result(0, "exported", None);
    assert!(!fixture.portfolio().left_out.contains_key(WAITING_URL));
    fixture.confirm(result["until_utc"].as_str().unwrap());
    let retry = fixture.run("carry-retry").result(0, "exported", None);
    assert_eq!(retry["since_utc"], result["until_utc"]);
    assert_eq!(retry["articles"], 1);
    assert_eq!(retry["left_out"], serde_json::json!([]));
    assert!(fixture.archive().contains(WAITING_URL));
    assert!(!fixture.archive().contains(archive_out_support::URL));
    (fixture, retry)
}

#[test]
fn waiting_article_reaches_next_confirmed_archive() {
    let (fixture, retry) = retry_waiting();
    fixture.confirm(retry["until_utc"].as_str().unwrap());
    fixture.run("replay-carry").result(10, "nothing_new", None);
    assert!(!fixture.portfolio().waiting.contains_key(WAITING_URL));
    assert_eq!(
        fixture
            .log()
            .lines()
            .filter(|line| line.contains("retired") && line.contains(WAITING_URL))
            .count(),
        1
    );
}

#[test]
fn pruned_waiting_article_is_named_once_and_retired() {
    let (fixture, first) = isolated_wait("isolated-503+normal");
    let result = first.result(0, "exported", None);
    fixture.confirm(result["until_utc"].as_str().unwrap());
    fs::remove_file(fixture.output.join("article-1.md")).unwrap();
    let retry = fixture.run("carry-retry").result(10, "nothing_new", None);
    assert_eq!(
        retry["left_out"],
        serde_json::json!([{
            "url": WAITING_URL, "title": null, "reason": "article_unavailable"
        }])
    );
    assert!(!fixture.portfolio().waiting.contains_key(WAITING_URL));
    let replay = fixture.run("replay-carry").result(10, "nothing_new", None);
    assert_eq!(replay["left_out"], serde_json::json!([]));
}

#[test]
fn unconfirmed_carried_article_replays_in_superseding_archive() {
    let (fixture, retry) = retry_waiting();
    let replay = fixture.run("replay-carry").result(0, "exported", None);
    assert_eq!(replay["since_utc"], retry["since_utc"]);
    assert_eq!(replay["previous_superseded"], true);
    assert_eq!(replay["articles"], 1);
    assert!(fixture.archive().contains(WAITING_URL));
    assert!(!fixture.archive().contains(archive_out_support::URL));
}

#[test]
fn waiting_articles_survive_every_completion_path() {
    for (mode, reason) in [
        ("normal", None),
        ("drop-success", Some("export_ack_lost")),
        ("completion-record-failure", Some("checkpoint_not_saved")),
    ] {
        let fixture = Fixture::with_outage_articles(2);
        let result = fixture
            .run(&format!("isolated-503+{mode}"))
            .result(0, "exported", reason);
        assert_eq!(result["left_out"], serde_json::json!([]));
        fixture
            .run("interrupt-before")
            .result(20, "cycle_failed", Some("interrupted"));
        assert!(fixture.portfolio().pending_until_utc.is_none());
        assert!(fixture.portfolio().left_out.is_empty());
        assert!(fixture.portfolio().waiting.contains_key(WAITING_URL));
    }
}

#[test]
fn waiting_articles_are_printed_before_the_result_line() {
    let (fixture, run) = isolated_wait("isolated-503+normal");
    let notice = "1 article waits for a later morning";
    let before = run.stdout.split_once("HARVESTER_RESULT ").unwrap().0;
    for output in [before, &fixture.log()] {
        assert!(output.contains(notice));
        assert!(output.split_once(notice).unwrap().1.contains(WAITING_URL));
    }
}

#[test]
fn three_http_503_failures_halt_and_retry_the_next_morning() {
    assert_outage_retry("http-503", 3);
}

fn assert_outage_retry(mode: &str, count: usize) {
    let fixture = Fixture::with_outage_articles(count);
    let until = "2026-09-19T00:00:00Z";
    fixture.seed_target(SINCE, until);
    fixture.seed_record(until);
    fixture.confirm(until);
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
    let files = [&fixture.target, &fixture.sidecar(), &fixture.checkpoint];
    let before = files.map(|path| fs::read(path).unwrap());
    let run = fixture.run(mode);
    let failed = run.result(20, "cycle_failed", Some("ai_unavailable"));
    assert_eq!(failed["left_out"], serde_json::json!([]));
    assert_eq!(files.map(|path| fs::read(path).unwrap()), before);
    assert!(fixture.kept().is_empty());
    assert_eq!(
        fixture
            .log()
            .contains(r#"article dispatch halted kind="system_failure""#),
        count == 3,
        "{}",
        fixture.log()
    );
    let retry = fixture.run("outage-retry").result(0, "exported", None);
    assert_eq!(retry["articles"], count);
    assert_eq!(retry["left_out"], serde_json::json!([]));
    for i in 0..count {
        assert!(fixture
            .archive()
            .contains(&format!("https://carry-over.synthetic/article-{i}")));
    }
}

fn assert_isolated_http_failure(mode: &str) {
    let fixture = Fixture::with_two_articles();
    let result = fixture.run(mode).result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert_eq!(
        result["left_out"],
        serde_json::json!([{
            "url": "https://carry-over.synthetic/article-1",
            "title": "Synthetic carry-over article 1",
            "reason": "failed:triage"
        }])
    );
    let archive = fixture.archive();
    assert!(archive.contains("https://carry-over.synthetic/article-0"));
    assert!(!archive.contains("https://carry-over.synthetic/article-1"));
    assert!(fixture
        .record()
        .contains("https://carry-over.synthetic/article-1"));
}

#[test]
fn morning_quota_halt_cost_includes_the_crossing_call() {
    let fixture = Fixture::with_article();
    let result = fixture
        .run("cross-budget")
        .result(20, "cycle_failed", Some("quota_halted"));
    // Luna triage (184), Mini summary (1,476) and final score (2,250,008 microdollars).
    assert_eq!(result["cost_usd"], 2.251668);
    assert!(!fixture.target.exists());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
}

#[test]
fn quota_halted_reports_an_empty_omission_list() {
    let fixture = Fixture::with_article();
    let result = fixture
        .run("quota-halt")
        .result(20, "cycle_failed", Some("quota_halted"));
    assert_eq!(result["left_out_articles"], 0);
    assert_eq!(result["left_out"], serde_json::json!([]));
    assert!(result["until_utc"].is_null());
    assert!(!fixture.target.exists());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
}

#[test]
fn flush_failure_only_changes_the_reason_for_an_exported_archive() {
    let exported = Fixture::with_article();
    exported
        .run("flush-failure")
        .result(0, "exported", Some("results_not_saved"));
    assert!(exported.target.is_file());
    assert!(exported.state_exists());
    let empty = Fixture::empty();
    empty.run("flush-failure").result(10, "nothing_new", None);
    assert!(empty.state_exists());
    assert!(empty.log().contains("fixture results flush failure"));
}

#[test]
fn flush_failure_preserves_a_specific_export_reason() {
    for (mode, reason) in [
        (
            "completion-record-failure+flush-failure",
            "checkpoint_not_saved",
        ),
        ("drop-success+flush-failure", "export_ack_lost"),
    ] {
        let fixture = Fixture::with_article();
        fixture.run(mode).result(0, "exported", Some(reason));
        assert!(fixture.target.is_file());
        assert!(fixture.log().contains("fixture results flush failure"));
    }
}

#[test]
fn unexpected_panics_remain_crashes_without_a_result_line() {
    Fixture::empty().run("panic").crash(101);
}

#[test]
fn contract_child_refuses_an_unmarked_folder() {
    let fixture = Fixture::empty();
    fs::remove_file(fixture.output.join(".harvester-contract-fixture")).unwrap();
    fixture.run("normal").crash(101);
    assert!(!fixture.state_exists());
}

fn assert_unavailable(result: &serde_json::Value) {
    assert_eq!(
        result["left_out"],
        serde_json::json!([{
            "url": archive_out_support::URL,
            "title": null,
            "reason": "article_unavailable"
        }])
    );
}

fn assert_retry_skips_repaired_article(fixture: &Fixture) {
    fs::write(
        fixture.output.join("article-0.md"),
        include_str!("fixtures/carry_over/article-0.md"),
    )
    .unwrap();
    let result = fixture.run("normal").result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert_eq!(result["left_out_articles"], 0);
    let archive = fixture.archive();
    assert!(archive.contains("https://carry-over.synthetic/article-1"));
    assert!(!archive.contains(archive_out_support::URL));
}

#[test]
fn missing_title_with_a_survivor_is_named_and_not_offered_again() {
    let fixture = Fixture::with_untitled_article(true);
    let result = fixture.run("normal").result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert_unavailable(&result);
    assert_retry_skips_repaired_article(&fixture);
}

fn previous_archive(fixture: &Fixture) -> (Vec<u8>, Vec<u8>) {
    let old_until = "2026-09-19T00:00:00Z";
    fixture.seed_target(SINCE, old_until);
    fixture.seed_record(old_until);
    fixture.confirm(old_until);
    (
        fs::read(&fixture.target).unwrap(),
        fs::read(fixture.sidecar()).unwrap(),
    )
}

#[test]
fn missing_title_without_a_survivor_preserves_the_previous_archive() {
    let fixture = Fixture::with_untitled_article(false);
    let (old, sidecar) = previous_archive(&fixture);
    let run = fixture.run("normal");
    assert_eq!(
        fs::read(&fixture.target).unwrap(),
        old,
        "target bytes changed"
    );
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert!(fixture.kept().is_empty());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    let result = run.result(10, "nothing_new", None);
    assert_unavailable(&result);
    assert_eq!(result["articles"], 0);
    assert!(result["until_utc"].is_null());
    let record = fixture.portfolio();
    assert!(record.pending_until_utc.is_none());
    assert!(record.left_out.contains_key(archive_out_support::URL));
    fs::write(
        fixture.output.join("article-1.md"),
        include_str!("fixtures/carry_over/article-1.md"),
    )
    .unwrap();
    fs::write(
        fixture.output.join(".harvester_state.ron"),
        include_str!("fixtures/carry_over/.harvester_state.ron"),
    )
    .unwrap();
    assert_retry_skips_repaired_article(&fixture);
}

#[test]
fn completion_save_failure_still_records_the_unavailable_url() {
    let fixture = Fixture::with_untitled_article(true);
    let result = fixture.run("completion-record-failure").result(
        0,
        "exported",
        Some("checkpoint_not_saved"),
    );
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
    let record = fixture.portfolio();
    assert!(record.pending_until_utc.is_none());
    assert!(
        record.left_out.contains_key(archive_out_support::URL),
        "startup lost the unavailable URL"
    );
    assert_eq!(
        fixture.checkpoint_since().as_deref(),
        result["until_utc"].as_str()
    );
    assert_unavailable(&result);
}

#[test]
fn lost_publish_reply_recovery_still_records_the_unavailable_url() {
    let fixture = Fixture::with_untitled_article(true);
    let result = fixture
        .run("drop-success")
        .result(0, "exported", Some("export_ack_lost"));
    assert!(fixture
        .portfolio()
        .left_out
        .contains_key(archive_out_support::URL));
    assert_unavailable(&result);
}

#[test]
fn active_preparation_can_outlast_the_watchdog() {
    let fixture = Fixture::with_article();
    let run = fixture.run("slow-preparation");
    assert!(!run.stdout.contains("export_ack_lost"), "{}", run.stdout);
    assert!(run.elapsed >= archive_out_support::PREPARATION_HOLD);
    let result = run.result(0, "exported", None);
    assert_eq!(result["articles"], 1);
    assert!(fixture.archive().contains("A canned summary"));
}

#[test]
fn preparation_worker_exit_without_reply_reports_ack_lost() {
    let fixture = Fixture::with_article();
    fixture
        .run("panic-prepared")
        .result(21, "export_failed", Some("export_ack_lost"));
    assert!(!fixture.target.exists());
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
}

#[test]
fn lost_prepared_reply_ends_export_ack_lost_with_target_untouched() {
    let fixture = Fixture::with_article();
    let (old, sidecar) = previous_archive(&fixture);
    let run = fixture.run("drop-prepared");
    assert_eq!(
        fs::read(&fixture.target).unwrap(),
        old,
        "target bytes changed"
    );
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    run.result(21, "export_failed", Some("export_ack_lost"));
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
    assert!(fixture.portfolio().pending_until_utc.is_some());
    fixture.run("normal").result(0, "exported", None);
}

#[test]
fn interrupt_before_publish_discards_the_prepared_archive() {
    let fixture = Fixture::with_article();
    let (old, sidecar) = previous_archive(&fixture);
    let run = fixture.run("interrupt-prepared");
    assert_eq!(
        fs::read(&fixture.target).unwrap(),
        old,
        "target bytes changed"
    );
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    run.result(20, "cycle_failed", Some("interrupted"));
    assert_eq!(fixture.checkpoint_since().as_deref(), Some(SINCE));
}

#[test]
fn worker_dies_mid_run_and_next_run_exports_carried_article() {
    assert_run_failure_keeps_article("worker-dies", "ai_unavailable");
}

#[test]
fn processing_start_failure_records_nothing() {
    assert_run_failure_keeps_article("processing-fails", "saved_results_unavailable");
}

fn assert_run_failure_keeps_article(mode: &str, reason: &str) {
    let fixture = Fixture::with_article();
    let until = "2026-09-19T00:00:00Z";
    fixture.seed_target(SINCE, until);
    fixture.seed_record(until);
    fixture.confirm(until);
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
    let target = fs::read(&fixture.target).unwrap();
    let sidecar = fs::read(fixture.sidecar()).unwrap();
    let checkpoint = fs::read(&fixture.checkpoint).unwrap();
    let record = fixture.portfolio();
    let failed = fixture.run(mode);
    let result = failed.result(20, "cycle_failed", Some(reason));
    assert_eq!(result["left_out"], serde_json::json!([]));
    assert_eq!(fs::read(&fixture.target).unwrap(), target);
    assert_eq!(fs::read(fixture.sidecar()).unwrap(), sidecar);
    assert_eq!(fs::read(&fixture.checkpoint).unwrap(), checkpoint);
    assert_eq!(fixture.portfolio(), record);
    assert!(fixture.kept().is_empty());
    assert_eq!(
        fixture.run("normal").result(0, "exported", None)["articles"],
        1
    );
    assert!(fixture.archive().contains(archive_out_support::URL));
}

const OVERRIDES: &str = ".signal_candidate_overrides.ron";
fn seed_override(f: &Fixture, key: &str, prompt: &str, version: u32) {
    let text = format!(
        r#"(version:1,overrides:[(signal_key:"{key}",prompt_id:"{prompt}",prompt_version:{version},window:Some((since_utc:Some("{SINCE}"))))])"#
    );
    fs::write(f.output.join(OVERRIDES), text).unwrap();
}

fn override_keys(f: &Fixture) -> Vec<String> {
    harvester_io::load_signal_candidate_overrides(&f.output.join(OVERRIDES))
        .unwrap()
        .into_iter()
        .map(|e| e.key.signal_key)
        .collect()
}

fn with_exclusion() -> Fixture {
    let f = Fixture::with_article();
    seed_override(&f, "manual", "ArticleSignalCandidate", 1);
    f
}

#[test]
fn failed_morning_export_keeps_the_exclusion_file() {
    let f = with_exclusion();
    f.run("export-failure")
        .result(21, "export_failed", Some("export_write_failed"));
    assert_eq!(override_keys(&f), ["manual"]);
}

#[test]
fn published_morning_ends_the_exclusion_file_entry() {
    for (mode, reason) in [("normal", None), ("drop-success", Some("export_ack_lost"))] {
        let f = with_exclusion();
        f.run(mode).result(0, "exported", reason);
        assert!(override_keys(&f).is_empty(), "{mode}");
        assert!(f
            .log()
            .lines()
            .any(|line| line.contains("cause=publication") && line.contains("ended=1")));
        assert!(!fs::read_to_string(f.output.join(OVERRIDES))
            .unwrap()
            .contains("manual"));
    }
}

#[test]
fn batch_exit_drains_the_final_override_write() {
    let f = with_exclusion();
    f.run("delay-overrides").result(0, "exported", None);
    assert!(override_keys(&f).is_empty());
}

#[test]
fn completion_write_failure_keeps_the_exclusion_until_the_next_run_reconciles() {
    for crash in [false, true] {
        let f = with_exclusion();
        if crash {
            f.seed_target(SINCE, "2026-09-19T00:00:00Z");
            f.run("crash-ReplacedTarget").crash(91);
            #[cfg(not(windows))]
            f.clear_crash_lock();
        } else {
            f.run("completion-record-failure")
                .result(0, "exported", Some("checkpoint_not_saved"));
        }
        assert_eq!(override_keys(&f), ["manual"]);
        let archive = f.archive();
        let until = archive
            .lines()
            .find_map(|line| line.strip_prefix("window_until_utc: "))
            .unwrap();
        f.confirm(until);
        f.run("normal").result(10, "nothing_new", None);
        assert_eq!(f.checkpoint_since().as_deref(), Some(until));
        assert!(override_keys(&f).is_empty());
    }
}

#[test]
fn excluded_story_stays_out_of_the_retry() {
    let control = Fixture::with_article();
    control.run("normal").result(0, "exported", None);
    assert!(control.archive().contains(archive_out_support::URL));
    let cache = harvester_io::load_signal_candidate_cache(
        &control.output.join(".signal_candidate_cache.jsonl"),
    )
    .unwrap();
    assert_eq!(cache.len(), 1);
    let (prompt, entry) = cache.entries.iter().next().unwrap();
    let key = &entry.result.signal_key;
    // Keep a second publishable story so the worker reaches the injected write failure.
    let f = Fixture::with_two_articles();
    seed_override(
        &f,
        key,
        &prompt.prompt_id.to_string(),
        prompt.prompt_version,
    );
    f.run("export-failure")
        .result(21, "export_failed", Some("export_write_failed"));
    fs::remove_dir(&f.target).unwrap();
    f.run("normal").result(0, "exported", None);
    assert!(!f.archive().contains(archive_out_support::URL));
    assert!(f
        .archive()
        .contains("https://carry-over.synthetic/article-1"));
    assert!(override_keys(&f).is_empty());
    let only = Fixture::with_article();
    seed_override(
        &only,
        key,
        &prompt.prompt_id.to_string(),
        prompt.prompt_version,
    );
    only.run("normal").result(10, "nothing_new", None);
    assert_eq!(override_keys(&only), std::slice::from_ref(key));
}

#[test]
fn cli_exclusion_write_failure_still_exits_0_and_says_so() {
    let f = with_exclusion();
    let path = f.output.join(OVERRIDES);
    #[cfg(windows)]
    let _locked = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap()
    };
    #[cfg(not(windows))]
    {
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
    }
    let output = f.binary().arg("--clear-checkpoint").output().unwrap();
    assert!(output.status.success());
    assert_eq!(f.checkpoint_since(), None);
    assert!(String::from_utf8_lossy(&output.stderr).contains(OVERRIDES));
}

#[test]
fn a_morning_run_records_its_result_and_keeps_a_copy_of_the_archive() {
    let fixture = Fixture::with_article();
    let result = fixture.run("normal").result(0, "exported", None);

    let record = fixture.source_record();
    let (first, last) = (record.first().unwrap(), record.last().unwrap());
    assert_eq!(
        (&first["line"], &first["kind"]),
        (&"run_start".into(), &"morning".into())
    );
    assert_eq!(
        (&last["line"], &last["status"]),
        (&"run_end".into(), &"exported".into())
    );
    assert_eq!(last["until_utc"], result["until_utc"]);
    assert_eq!(first["run"], last["run"]);
    assert_eq!(
        record
            .iter()
            .filter(|line| line["line"] == "run_end")
            .count(),
        1
    );

    let copies = fixture.history();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        fs::read(&copies[0]).unwrap(),
        fs::read(&fixture.target).unwrap()
    );

    fixture.confirm(result["until_utc"].as_str().unwrap());
    // The next morning must not read the kept copy as an article.
    fixture.run("normal").result(10, "nothing_new", None);
    assert_eq!(fixture.history().len(), 1);
    assert_eq!(
        fixture.source_record().last().unwrap()["status"],
        "nothing_new"
    );
}

#[test]
fn a_replayed_window_adds_a_second_copy() {
    let fixture = Fixture::with_article();
    fixture.run("normal").result(0, "exported", None);
    // The consumer has not confirmed the first archive, so the window repeats.
    fixture.run("normal").result(0, "exported", None);
    assert_eq!(fixture.history().len(), 2);
}

#[test]
fn a_copy_that_cannot_be_kept_leaves_the_result_unchanged() {
    let fixture = Fixture::with_article();
    // A file in the folder's place makes every copy fail.
    fs::write(fixture.output.join(".archive_history"), "in the way").unwrap();
    fixture.run("normal").result(0, "exported", None);
    assert!(fixture.archive().contains("A canned summary"));
    assert!(fixture.log().contains("history copy not kept"));
}

#[test]
fn a_failed_publication_keeps_no_copy_and_is_recorded_as_failed() {
    let fixture = Fixture::with_article();
    fixture
        .run("export-failure")
        .result(21, "export_failed", Some("export_write_failed"));
    assert!(fixture.history().is_empty());
    let record = fixture.source_record();
    assert_eq!(record.last().unwrap()["outcome"], "failed");
}
