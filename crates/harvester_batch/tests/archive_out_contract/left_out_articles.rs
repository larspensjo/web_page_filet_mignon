//! Articles that are left out of the archive, and how the result, record and log name them.

use super::*;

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
        include_str!("../fixtures/carry_over/article-0.md"),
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
        include_str!("../fixtures/carry_over/article-1.md"),
    )
    .unwrap();
    fs::write(
        fixture.output.join(".harvester_state.ron"),
        include_str!("../fixtures/carry_over/.harvester_state.ron"),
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
    stop_before_intake(&fixture);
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
