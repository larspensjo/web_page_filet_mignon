//! Exporting an archive.

use super::*;
use std::collections::HashMap;

#[test]
fn archive_requested_writes_archive_markdown_for_selected_urls() {
    let temp = tempdir().expect("tempdir");
    let output = temp.path();
    let md_a = "---\nurl: \"https://example.com/a\"\ntitle: \"A\"\ntoken_count: 1\nfetched_utc: \"2026-02-10T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nA body\n";
    let md_b = "---\nurl: \"https://example.com/b\"\ntitle: \"B\"\ntoken_count: 2\nfetched_utc: \"2026-02-11T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nB body\n";
    fs::write(output.join("a.md"), md_a).expect("write a");
    fs::write(output.join("b.md"), md_b).expect("write b");

    let (runner, rx) = runner_with_receiver(output);
    runner.enqueue(vec![Effect::ArchiveRequested {
        request_id: 7,
        basename: "archive.md".to_string(),
        external: None,
        ordered_urls: vec!["https://example.com/b".to_string()],
        window: harvester_engine::ArchiveWindow::from_submission(
            None,
            "2026-02-12T00:00:00Z".parse().unwrap(),
        ),
        requested_checkpoint: None,
        use_summaries: false,
        summaries: HashMap::new(),
        annotations: HashMap::new(),
        priority_snapshot: HashMap::new(),
        folds: [(
            harvester_engine::archive_url_key("https://example.com/b"),
            vec![harvester_engine::ArchiveFoldedArticle {
                url: "https://example.com/a".into(),
                reason: harvester_engine::ArchiveFoldReason::SameEvent,
                signal_key: None,
            }],
        )]
        .into_iter()
        .collect(),
    }]);

    let mut progress = Vec::new();
    let msg = loop {
        let msg = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected archive export completed message");
        match msg {
            Msg::ArchiveExportProgress {
                request_id,
                files_checked,
                files_total,
            } => {
                assert_eq!(request_id, 7);
                assert_eq!(files_total, 2);
                progress.push(files_checked);
            }
            other => break other,
        }
    };
    assert_eq!(progress.first(), Some(&0));
    assert_eq!(progress.last(), Some(&2));
    let archive_path = match msg {
        Msg::ArchiveExportCompleted {
            request_id,
            path,
            doc_count,
            requested_checkpoint,
        } => {
            assert_eq!(request_id, 7);
            assert_eq!(doc_count, 1);
            assert_eq!(requested_checkpoint, None);
            path
        }
        other => panic!("unexpected message: {:?}", other),
    };
    assert_eq!(
        archive_path.file_name().and_then(|n| n.to_str()),
        Some("archive.md")
    );
    let archive = fs::read_to_string(&archive_path).expect("read archive");
    assert!(archive.starts_with("===== DOC START ====="));
    assert!(archive.contains("https://example.com/b"));
    assert!(archive.contains("B body"));
    assert!(archive.contains(
        r#"folded: [{"reason":"same_event","url":"https://example.com/a","title":"A"}]"#
    ));
    assert_eq!(archive.matches("===== DOC START =====").count(), 1);
    assert!(!archive.contains("A body"));
}

#[test]
fn unticked_desktop_archive_export_records_until_without_saving_a_checkpoint() {
    use harvester_core::{update, AppState};

    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let (state, _) = update(AppState::new(), Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: false,
            submitted_at: "2026-03-22T00:00:00.1Z".parse().unwrap(),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::SaveBriefingCheckpoint { .. })));
    runner.enqueue(effects);
    let completed = loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            msg @ Msg::ArchiveExportCompleted {
                requested_checkpoint: None,
                ..
            } => break msg,
            Msg::ArchiveExportProgress { .. } => {}
            other => panic!("unexpected archive export message: {other:?}"),
        }
    };
    let (_, effects) = update(state, completed);
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::SaveBriefingCheckpoint { .. })));
    let archive = fs::read_to_string(temp.path().join("archive.md")).unwrap();
    assert!(archive.contains("\nwindow_until_utc: 2026-03-22T00:00:01Z\ndoc | line |"));
    assert!(!archive.contains("\nwindow_since_utc: "));
}

#[test]
fn archive_requested_uses_read_hints_from_the_triage_load() {
    const FIXTURE_DIR: &str = "HARVESTER_ARCHIVE_HINTS_TEST_DIR";
    let Some(output) = std::env::var_os(FIXTURE_DIR).map(std::path::PathBuf::from) else {
        // Isolate the process-wide logger from the other tests' loggers.
        let temp = tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(FIXTURE_DIR, temp.path())
            .current_dir(temp.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "archive fixture test failed:\n{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let log = fs::read_to_string(temp.path().join("engine.log")).unwrap();
        assert!(
            log.lines().any(|line| {
                line.contains("[archive-export] hints=2 hints_wait_ms=")
                    && line.contains("files_read=1 files_skipped=1 request_id=2 ")
            }),
            "expected the export to skip the old article:\n{log}"
        );
        return;
    };

    engine_logging::initialize_file_only_at(output.join("engine.log"));
    let new_url = "https://example.com/new";
    write_markdown_with_fetched_utc(
        &output,
        "old.md",
        "https://example.com/old",
        "2026-03-20T00:00:00Z",
    );
    write_markdown_with_fetched_utc(&output, "new.md", new_url, "2026-03-22T00:00:00Z");
    let since = "2026-03-21T00:00:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap();
    let (runner, rx) = runner_with_receiver(&output);
    runner.enqueue(vec![Effect::LoadArticlesForTriage {
        membership: Default::default(),
        request_id: 1,
        ordered_entries: vec![harvester_engine::TriageLoadEntry::Url(new_url.into())],
        since_utc: Some(since),
        held: Vec::new(),
    }]);
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::TriageArticlesLoaded { request_id: 1, .. } => break,
            Msg::TriageArticlesLoadProgress { .. } | Msg::SavedArticlesLoaded { .. } => {}
            other => panic!("unexpected triage load message: {other:?}"),
        }
    }

    runner.enqueue(vec![Effect::ArchiveRequested {
        request_id: 2,
        basename: "archive.md".into(),
        external: None,
        ordered_urls: vec![new_url.into()],
        window: harvester_engine::ArchiveWindow::from_submission(
            Some(since),
            "2026-03-23T00:00:00Z".parse().unwrap(),
        ),
        requested_checkpoint: None,
        use_summaries: false,
        summaries: HashMap::new(),
        annotations: HashMap::new(),
        priority_snapshot: HashMap::new(),
        folds: Default::default(),
    }]);
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::ArchiveExportCompleted {
                request_id: 2,
                doc_count: 1,
                ..
            } => break,
            Msg::ArchiveExportProgress { .. } => {}
            other => panic!("unexpected archive export message: {other:?}"),
        }
    }
}
