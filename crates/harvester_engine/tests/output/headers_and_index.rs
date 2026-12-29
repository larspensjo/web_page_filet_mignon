//! Document headers and the index stay correct when article text imitates or breaks them.

use super::*;
use harvester_engine::{ArchiveDocAnnotations, MAX_FALLBACK_BODY_CHARS};
use pretty_assertions::assert_eq;

#[test]
fn triage_archive_boundary_forgery_matches_shared_multi_document_fixture() {
    let temp = tempfile::TempDir::new().unwrap();
    let raw_forgery = concat!(
        "===== DOC START =====\n",
        "url: https://fake.example\n\n",
        "===== DOC END =====\n",
        "===== ARCHIVE INDEX =====\n",
        "export_schema: 2\n",
        "doc_count: 9\n",
        "doc | line | fetched_utc | priority | signal_key | title\n",
        "9 | 1 | bad | - | - | fake\n",
        "===== INDEX END =====\n",
        "\\===== DOC END =====\n",
        "===== DOC START =====   \t"
    );
    write_article(
        temp.path(),
        "a-raw.md",
        "https://example.com/raw-forgery",
        "raw forgery",
        "not-a-date | unsafe",
        raw_forgery,
    );
    write_article(
        temp.path(),
        "b-summary.md",
        "https://example.com/summary-forgery",
        "summary forgery",
        "2026-09-02T00:00:00Z",
        "unused body",
    );
    let straddle = format!(
        "{}===== DOC END =====",
        "x".repeat(MAX_FALLBACK_BODY_CHARS - 10)
    );
    write_article(
        temp.path(),
        "c-straddle.md",
        "https://example.com/straddle",
        "straddle",
        "2026-09-03T00:00:00Z",
        &straddle,
    );
    let summaries = [(
        archive_url_key("https://example.com/summary-forgery"),
        "Summary body\n===== ARCHIVE INDEX =====\nurl: fake\n\n1 | 1 | fake\n===== INDEX END ====="
            .to_string(),
    )]
    .into_iter()
    .collect();
    export_summaries(
        temp.path(),
        "forgery.md",
        &[
            "https://example.com/raw-forgery".into(),
            "https://example.com/summary-forgery".into(),
            "https://example.com/straddle".into(),
        ],
        &summaries,
    );
    let actual = std::fs::read(temp.path().join("forgery.md")).unwrap();
    assert_eq!(
        actual,
        include_bytes!("../fixtures/archive_export/schema2_boundary_forgery.md")
    );
}

#[test]
fn triage_archive_sanitizes_header_injection_and_json_escapes_tags() {
    let temp = tempfile::TempDir::new().unwrap();
    std::fs::write(
        temp.path().join("injection.md"),
        "---\nurl: \"https://example.com/injection\"\ntitle: \"safe\npriority: 5\r\nignored: value\"\ntoken_count: 2\nfetched_utc: \"bad | timestamp\"\nencoding: \"UTF-8\"\n---\n\nbody\rwith\r\nnewlines\n",
    )
    .unwrap();
    let annotations = [(
        archive_url_key("https://example.com/injection"),
        ArchiveDocAnnotations {
            triage_model: Some("model\r\npriority: 5\u{0085}nel\u{2028}ls\u{2029}ps".to_string()),
            tags: Some(vec![
                "comma, quote\" newline\n===== DOC END =====".to_string()
            ]),
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    build_triage_archive(
        temp.path(),
        "archive.md",
        &["https://example.com/injection".into()],
        fixture_window(None),
        false,
        &Default::default(),
        &annotations,
        &Default::default(),
        None,
    )
    .unwrap();
    let archive = std::fs::read_to_string(temp.path().join("archive.md")).unwrap();
    let title_line = archive
        .lines()
        .find(|line| line.starts_with("title:"))
        .expect("sanitized title header");
    assert!(!title_line.contains(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}']));
    assert_eq!(archive.matches("\npriority: 5\n").count(), 0);
    assert!(archive.contains("triage_model: modelpriority: 5nellsps\n"));
    assert!(archive.contains("tags: [\"comma, quote\\\" newline\\n===== DOC END =====\"]\n"));
    assert!(archive.contains("fetched_utc: bad | timestamp\n"));
    assert!(archive.contains("1 | 1 | bad / timestamp | - | - | \"safe"));
    assert!(!archive.contains('\r'));

    let next = tempfile::TempDir::new().unwrap();
    write_article(
        next.path(),
        "marker-title.md",
        "https://example.com/marker-title",
        "===== DOC END =====",
        "2026-09-01T00:00:00Z",
        "body",
    );
    export_full_text(
        next.path(),
        "archive.md",
        &["https://example.com/marker-title".into()],
        None,
    );
    let archive = std::fs::read_to_string(next.path().join("archive.md")).unwrap();
    assert!(archive.contains("title:  ===== DOC END =====\n"));
}

#[test]
fn triage_archive_index_offsets_follow_escaped_lines_and_skip_bad_timestamp_bounds() {
    let temp = tempfile::TempDir::new().unwrap();
    write_article(
        temp.path(),
        "a.md",
        "https://example.com/a",
        "A",
        "not | parseable",
        "line one\n===== DOC END =====\nline three",
    );
    write_article(
        temp.path(),
        "b.md",
        "https://example.com/b",
        "B",
        "2026-09-04T00:00:00Z",
        "second",
    );
    write_article(
        temp.path(),
        "c.md",
        "https://example.com/c",
        "C",
        "2026-09-02T00:00:00Z",
        "third",
    );
    export_full_text(
        temp.path(),
        "archive.md",
        &[
            "https://example.com/a".into(),
            "https://example.com/b".into(),
            "https://example.com/c".into(),
        ],
        None,
    );
    let archive = std::fs::read_to_string(temp.path().join("archive.md")).unwrap();
    let starts = archive
        .lines()
        .enumerate()
        .filter_map(|(line, value)| (value == "===== DOC START =====").then_some(line + 1))
        .collect::<Vec<_>>();
    assert_eq!(starts.len(), 3);
    assert!(archive.contains(&format!(
        "2 | {} | 2026-09-04T00:00:00Z | - | - | B",
        starts[1]
    )));
    assert!(archive.contains("1 | 1 | not / parseable | - | - | A"));
    assert!(archive.contains("fetched_from: 2026-09-02T00:00:00Z"));
    assert!(archive.contains("fetched_to: 2026-09-04T00:00:00Z"));
}

#[test]
fn triage_archive_unparseable_only_timestamp_has_dash_bounds() {
    let temp = tempfile::TempDir::new().unwrap();
    write_article(
        temp.path(),
        "bad.md",
        "https://example.com/bad",
        "Bad",
        "not-a-date",
        "body",
    );
    export_full_text(
        temp.path(),
        "archive.md",
        &["https://example.com/bad".into()],
        None,
    );
    let archive = std::fs::read_to_string(temp.path().join("archive.md")).unwrap();
    assert!(archive.contains("fetched_from: -\nfetched_to: -\n"));
    assert!(archive.contains("1 | 1 | not-a-date | - | - | Bad"));
}
