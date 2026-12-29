//! The same mixed articles in every export form, byte for byte.

use super::*;
use harvester_engine::{ArchiveDocAnnotations, MAX_FALLBACK_BODY_CHARS};
use pretty_assertions::assert_eq;

const MIXED_URLS: [&str; 5] = [
    "https://example.com/triaged",
    "https://example.com/untriaged",
    "https://example.com/scored",
    "https://example.com/score-zero",
    "https://example.com/no-model",
];

fn write_mixed_articles(dir: &std::path::Path, first_body: &str) {
    for (index, (url, name)) in MIXED_URLS
        .iter()
        .zip(["triaged", "untriaged", "scored", "score-zero", "no-model"])
        .enumerate()
    {
        let body = if index == 0 {
            first_body.to_string()
        } else {
            format!("Body {name}.")
        };
        write_article(
            dir,
            &format!("{index}-{name}.md"),
            url,
            &name.replace('-', " "),
            &format!("2026-09-0{}T00:00:00Z", index + 1),
            &body,
        );
    }
}

fn mixed_annotations() -> std::collections::HashMap<String, ArchiveDocAnnotations> {
    [
        (
            MIXED_URLS[0],
            ArchiveDocAnnotations {
                priority: Some(4),
                tags: Some(vec![]),
                triage_model: Some("triage-v1".into()),
                ..Default::default()
            },
        ),
        (
            MIXED_URLS[2],
            ArchiveDocAnnotations {
                signal_key: Some("scored-event".into()),
                signal_score: Some(77),
                themes: Some(vec!["chips".into(), "AI".into()]),
                ..Default::default()
            },
        ),
        (
            MIXED_URLS[3],
            ArchiveDocAnnotations {
                signal_key: Some("zero-event".into()),
                signal_score: Some(0),
                themes: Some(vec![]),
                ..Default::default()
            },
        ),
        (
            MIXED_URLS[4],
            ArchiveDocAnnotations {
                priority: Some(2),
                tags: Some(vec!["zeta".into(), "alpha".into()]),
                ..Default::default()
            },
        ),
    ]
    .into_iter()
    .map(|(url, annotation)| (archive_url_key(url), annotation))
    .collect()
}

fn export_mixed_fixture(
    fixture: &[u8],
    use_summaries: bool,
    summaries: &std::collections::HashMap<String, String>,
    first_body: &str,
) {
    let temp = tempfile::TempDir::new().unwrap();
    write_mixed_articles(temp.path(), first_body);
    build_triage_archive(
        temp.path(),
        "archive.md",
        &MIXED_URLS.map(str::to_string),
        fixture_window(None),
        use_summaries,
        summaries,
        &mixed_annotations(),
        &std::collections::HashMap::new(),
        None,
    )
    .unwrap();
    let actual = std::fs::read(temp.path().join("archive.md")).unwrap();
    assert_eq!(actual, fixture);
    assert!(!actual.contains(&b'\r'));
}

#[test]
fn triage_archive_schema2_since_matches_shared_golden_fixture() {
    let temp = tempfile::TempDir::new().unwrap();
    write_mixed_articles(temp.path(), "Body triaged.");
    for (priority, count) in [(5, 1), (4, 2), (3, 3)] {
        for index in 0..count {
            let name = format!("golden-priority-{priority}-{index}");
            write_article(
                temp.path(),
                &format!("{name}.md"),
                &format!("https://example.com/{name}"),
                &name,
                "2026-09-06T00:00:00Z",
                &format!("Body {name}."),
            );
        }
    }
    for index in 0..4 {
        let name = format!("golden-unavailable-{index}");
        write_article(
            temp.path(),
            &format!("{name}.md"),
            &format!("https://example.com/{name}"),
            &name,
            "2026-09-06T00:00:00Z",
            &format!("Body {name}."),
        );
    }
    let since = utc("2026-09-02T00:00:00Z");
    let mut priority_snapshot: std::collections::HashMap<_, _> = [
        ("https://example.com/score-zero", 1),
        ("https://example.com/no-model", 2),
        ("https://example.com/triaged", 4),
    ]
    .into_iter()
    .map(|(url, priority)| (archive_url_key(url), priority))
    .collect();
    for (priority, count) in [(5, 1), (4, 2), (3, 3)] {
        for index in 0..count {
            priority_snapshot.insert(
                archive_url_key(&format!(
                    "https://example.com/golden-priority-{priority}-{index}"
                )),
                priority,
            );
        }
    }
    build_triage_archive(
        temp.path(),
        "archive.md",
        &[
            "https://example.com/untriaged".into(),
            "https://example.com/scored".into(),
        ],
        fixture_window(Some(since)),
        false,
        &Default::default(),
        &mixed_annotations(),
        &priority_snapshot,
        None,
    )
    .unwrap();
    assert_eq!(
        std::fs::read(temp.path().join("archive.md")).unwrap(),
        include_bytes!("../fixtures/archive_export/schema2_since_raw.md")
    );
}

#[test]
fn triage_archive_schema2_raw_matches_shared_golden_fixture() {
    export_mixed_fixture(
        include_bytes!("../fixtures/archive_export/schema2_raw.md"),
        false,
        &Default::default(),
        "Body triaged.",
    );
}

#[test]
fn triage_archive_schema2_summary_matches_shared_golden_fixture() {
    let summaries = MIXED_URLS
        .iter()
        .enumerate()
        .map(|(index, url)| (archive_url_key(url), format!("Summary {}.", index + 1)))
        .collect();
    export_mixed_fixture(
        include_bytes!("../fixtures/archive_export/schema2_summary.md"),
        true,
        &summaries,
        "Body triaged.",
    );
}

#[test]
fn triage_archive_schema2_full_fallback_matches_shared_golden_fixture() {
    export_mixed_fixture(
        include_bytes!("../fixtures/archive_export/schema2_full_fallback.md"),
        true,
        &Default::default(),
        "Body triaged.",
    );
}

#[test]
fn triage_archive_schema2_truncated_fallback_matches_shared_golden_fixture() {
    let oversized = "z".repeat(MAX_FALLBACK_BODY_CHARS + 1);
    export_mixed_fixture(
        include_bytes!("../fixtures/archive_export/schema2_truncated_fallback.md"),
        true,
        &Default::default(),
        &oversized,
    );
}
