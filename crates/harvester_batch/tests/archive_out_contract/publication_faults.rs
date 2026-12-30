//! Interrupts, crashes, lost replies and failed saves around writing the archive.

use super::*;
use std::time::Duration;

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
