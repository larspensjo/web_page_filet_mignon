//! Which archive ends up in place, and which older ones are kept.

use super::*;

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
fn a_processed_target_is_replaced() {
    let fixture = Fixture::with_article();
    let old_until = "2026-09-19T00:00:00Z";
    let old = seed_processed_archive(&fixture, old_until);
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
    seed_processed_archive(&fixture, confirmed);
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
