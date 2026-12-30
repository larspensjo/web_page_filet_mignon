//! Runs that stop before an archive is written, and the reason they give.

use super::*;
use harvester_io::{acquire_lock, DESKTOP_LOCK_IDENTITY};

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
