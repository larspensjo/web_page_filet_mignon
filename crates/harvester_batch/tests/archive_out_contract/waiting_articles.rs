//! Articles that an AI outage or a failed run leaves for a later morning.

use super::*;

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
        stop_before_intake(&fixture);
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
    seed_processed_archive(&fixture, until);
    stop_before_intake(&fixture);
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
    seed_processed_archive(&fixture, until);
    stop_before_intake(&fixture);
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
