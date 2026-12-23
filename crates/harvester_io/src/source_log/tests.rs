use super::*;
use harvester_core::IntakeOutcome;
use harvester_engine::{RssSeenSet, SourceType};
use tempfile::TempDir;

const FEED: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title>
<item><guid isPermaLink="false">a</guid><pubDate>Sat, 19 Dec 2026 08:00:00 +0000</pubDate><title>A</title><link>https://news.example/a</link></item>
<item><guid isPermaLink="false">none</guid><title>No address</title></item>
</channel></rss>"#;

fn paths(dir: &TempDir) -> RuntimePaths {
    let output = dir.path().join("output");
    std::fs::create_dir_all(&output).unwrap();
    RuntimePaths::new(
        output.clone(),
        output.join(".sources.ron"),
        dir.path().join("contexts"),
        dir.path().join("prompts"),
    )
}

fn lines(paths: &RuntimePaths) -> Vec<Value> {
    let path = paths.output_dir.join(source_log_filename(Utc::now()));
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn started(log: &SourceLog, run_id: u64) {
    log.record(vec![ActivityRecord::RunStarted { run_id }]);
}

fn ended(log: &SourceLog, outcome: RunEndOutcome) {
    log.record(vec![ActivityRecord::RunEnded { run_id: 1, outcome }]);
}

fn source(limit: Option<usize>) -> SourceConfig {
    SourceConfig {
        id: SourceId::new("feed").unwrap(),
        source_type: SourceType::Rss {
            feed_url: "https://news.example/feed".into(),
            max_age_days: None,
        },
        enabled: true,
        max_urls_per_poll: limit,
        description: String::new(),
    }
}

#[test]
fn poll_and_reducer_lines_share_one_readable_file_and_run_name() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    std::fs::write(
        &paths.sources_path,
        r#"(sources: [(id: "feed", source_type: Rss(feed_url: "https://news.example/feed"), enabled: true, max_urls_per_poll: Some(5)),
            (id: "off", source_type: CuratedList(urls: []), enabled: false, max_urls_per_poll: None)])"#,
    )
    .unwrap();
    std::fs::create_dir(&paths.contexts_dir).unwrap();
    std::fs::write(paths.contexts_dir.join("a.toml"), "x = 1").unwrap();
    let log = SourceLog::start(&paths, RunKind::Plain, None);
    started(&log, 1);

    let id = SourceId::new("feed").unwrap();
    let result = harvester_engine::poll_rss_source(
        id.clone(),
        FEED.as_bytes(),
        "https://news.example/feed",
        &mut RssSeenSet::new(),
        &harvester_engine::FeedPollRules {
            max_age: chrono::Duration::days(7),
            limit: 5,
            now: "2026-12-20T06:00:00Z".parse().unwrap(),
        },
    )
    .unwrap();
    PollLog::new(log.clone()).answered(&id, SourceKind::Rss, false, &result);
    log.record(vec![
        ActivityRecord::Intake {
            origin: IntakeOrigin::Source(id),
            links: vec![("https://News.example/a/".into(), IntakeOutcome::Queued)],
        },
        ActivityRecord::Download {
            url: "https://News.example/a/".into(),
            final_url: Some("https://news.example/Final".into()),
            outcome: DownloadOutcome::Saved { words: Some(12) },
        },
    ]);
    ended(&log, RunEndOutcome::Finished);
    log.flush().unwrap();

    let lines = lines(&paths);
    let kinds: Vec<_> = lines
        .iter()
        .map(|line| line["line"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["run_start", "poll", "link", "intake", "download", "run_end"]
    );
    assert!(lines.iter().all(|line| line["run"] == lines[0]["run"]));
    assert!(lines.iter().all(|line| line["at"].is_string()));
    assert_eq!(lines[0]["sources"].as_array().unwrap().len(), 1);
    assert!(lines[0]["contexts"].is_string());
    assert_eq!(
        (&lines[1]["returned"], &lines[1]["passed_on"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(lines[2]["key"], lines[3]["key"]);
    assert_eq!(lines[3]["key"], lines[4]["key"]);
    assert_eq!(lines[4]["archive_key"], "https://news.example/Final");
}

#[test]
fn run_names_differ_after_a_restart() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    for _ in 0..2 {
        // Harvester's own run number starts at 1 again in every process.
        let log = SourceLog::start(&paths, RunKind::Plain, None);
        started(&log, 1);
    }
    let lines = lines(&paths);
    assert_eq!(lines.len(), 2);
    assert_ne!(lines[0]["run"], lines[1]["run"]);
}

#[test]
fn a_poll_that_outlasts_its_run_keeps_that_runs_name() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let log = SourceLog::start(&paths, RunKind::Desktop, None);
    started(&log, 1);
    let poll = PollLog::new(log.clone());
    started(&log, 2);
    poll.unanswered(
        &SourceId::new("feed").unwrap(),
        SourceKind::Rss,
        true,
        PollRequest::Refused,
        "HTTP 429",
    );
    log.flush().unwrap();

    let lines = lines(&paths);
    assert_eq!(lines[2]["run"], lines[0]["run"]);
    assert_eq!(lines[2]["request"], "refused");
    assert_eq!(lines[2]["trial"], true);
    assert_eq!(lines[2]["answer"], Value::Null);
}

#[test]
fn a_morning_run_ends_once_with_the_result_the_host_reports() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let log = SourceLog::start(&paths, RunKind::Morning, Some("abc".into()));
    let end = MorningEnd {
        status: "exported".into(),
        until_utc: Some(DateTime::UNIX_EPOCH),
        ..Default::default()
    };
    log.end_morning(&end);
    started(&log, 1);
    ended(&log, RunEndOutcome::Finished);
    log.end_morning(&end);
    log.end_morning(&end);
    log.flush().unwrap();

    let lines = lines(&paths);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["commit"], "abc");
    assert_eq!(lines[1]["status"], "exported");
    assert_eq!(lines[1]["outcome"], "finished");
    assert_eq!(lines[1]["until_utc"], "1970-01-01T00:00:00Z");
}

#[test]
fn an_interrupted_morning_is_stopped_and_other_failures_are_failed() {
    for (reason, outcome) in [("interrupted", "stopped"), ("cycle_stalled", "failed")] {
        let dir = TempDir::new().unwrap();
        let paths = paths(&dir);
        let log = SourceLog::start(&paths, RunKind::Morning, None);
        started(&log, 1);
        log.end_morning(&MorningEnd {
            status: "cycle_failed".into(),
            reason: Some(reason.into()),
            ..Default::default()
        });
        drop(log);
        assert_eq!(lines(&paths)[1]["outcome"], outcome);
    }
}

fn writer(paths: &RuntimePaths) -> Writer {
    Writer {
        output_dir: paths.output_dir.clone(),
        sources_path: paths.sources_path.clone(),
        contexts_dir: paths.contexts_dir.clone(),
        kind: RunKind::Plain,
        commit: None,
        open: None,
    }
}

#[test]
fn a_new_month_opens_a_new_file() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let mut writer = writer(&paths);
    for at in ["2026-12-31T23:59:59Z", "2027-01-01T00:00:00Z"] {
        writer.append(at.parse().unwrap(), json!({ "line": "poll" }));
    }
    for name in [".source_log-2026-12.jsonl", ".source_log-2027-01.jsonl"] {
        let text = std::fs::read_to_string(paths.output_dir.join(name)).unwrap();
        assert_eq!(text.lines().count(), 1, "{name}");
    }
}

#[test]
fn a_line_cut_short_by_a_crash_does_not_damage_the_next_one() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    let file = paths.output_dir.join(".source_log-2026-12.jsonl");
    std::fs::write(&file, "{\"line\":\"po").unwrap();
    writer(&paths).append(
        "2026-12-31T00:00:00Z".parse().unwrap(),
        json!({ "line": "poll" }),
    );
    let text = std::fs::read_to_string(file).unwrap();
    let last: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    assert_eq!(last["line"], "poll");
}

#[test]
fn an_unwritable_file_is_only_a_warning() {
    let dir = TempDir::new().unwrap();
    let paths = paths(&dir);
    // A directory in the file's place fails on every platform.
    let file = paths.output_dir.join(source_log_filename(Utc::now()));
    std::fs::create_dir(&file).unwrap();
    let log = SourceLog::start(&paths, RunKind::Plain, None);
    started(&log, 1);
    ended(&log, RunEndOutcome::Finished);
    log.flush().unwrap();

    std::fs::remove_dir(&file).unwrap();
    started(&log, 2);
    log.flush().unwrap();
    assert_eq!(lines(&paths).len(), 1, "writing resumes when it can");
}

#[test]
fn fingerprint_follows_settings_but_not_notes_or_absent_ones() {
    let base = source_fingerprint(&source(None));
    let noted = SourceConfig {
        description: "a note".into(),
        ..source(None)
    };
    assert_eq!(source_fingerprint(&noted), base);
    assert_ne!(source_fingerprint(&source(Some(3))), base);
}
