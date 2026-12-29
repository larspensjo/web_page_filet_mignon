//! Articles folded into another one: how they are listed, counted and promoted.

use super::*;
use harvester_engine::{ArchiveDocAnnotations, ArchiveFoldReason, ArchiveFoldedArticle};
use pretty_assertions::assert_eq;

fn fold_member(url: &str, reason: ArchiveFoldReason, key: Option<&str>) -> ArchiveFoldedArticle {
    ArchiveFoldedArticle {
        url: url.into(),
        reason,
        signal_key: key.map(str::to_string),
    }
}

fn folded_fixture_export(bounded: bool) -> (harvester_engine::ExportSummary, Vec<u8>) {
    use ArchiveFoldReason::{IdenticalContent, SameEvent};
    let temp = tempfile::TempDir::new().unwrap();
    for (name, title) in [
        ("a", "Kept event"),
        ("b", "Same slug"),
        ("c", "Other slug"),
        ("d", "Kept copy"),
        ("e", "Same text elsewhere"),
        ("f", "Solo"),
    ] {
        write_article(
            temp.path(),
            &format!("{name}.md"),
            &format!("https://example.com/{name}"),
            title,
            "2026-10-01T00:00:00Z",
            &format!("Body {name}."),
        );
    }
    let folds = [
        (
            archive_url_key("https://example.com/a"),
            vec![
                fold_member("https://example.com/c", SameEvent, Some("other-slug")),
                fold_member("https://example.com/b", SameEvent, Some("event")),
                fold_member("https://example.com/missing", SameEvent, None),
            ],
        ),
        (
            archive_url_key("https://example.com/d"),
            vec![fold_member("https://example.com/e", IdenticalContent, None)],
        ),
    ]
    .into_iter()
    .collect();
    let annotations = [(
        archive_url_key("https://example.com/a"),
        ArchiveDocAnnotations {
            signal_key: Some("event".into()),
            signal_score: Some(80),
            themes: Some(vec!["AI".into()]),
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    let priorities = [
        (archive_url_key("https://example.com/b"), 5),
        (archive_url_key("https://example.com/c"), 4),
    ]
    .into_iter()
    .collect();
    let since = bounded.then(|| utc("2026-09-30T00:00:00Z"));
    let summary = build_triage_archive(
        temp.path(),
        "archive.md",
        &[
            "https://example.com/a".into(),
            "https://example.com/d".into(),
            "https://example.com/f".into(),
        ],
        fixture_window(since),
        false,
        &Default::default(),
        &annotations,
        &priorities,
        Some(&folds),
    )
    .unwrap();
    let bytes = std::fs::read(&summary.output_path).unwrap();
    (summary, bytes)
}

fn assert_fold_coverage(summary: &harvester_engine::ExportSummary, expected: [usize; 2]) {
    let remainder: usize = summary.unexported_by_priority.unwrap().iter().sum();
    assert_eq!(summary.window_count.unwrap(), summary.doc_count + remainder);
    assert_eq!(summary.unexported_folded, Some(expected));
    assert!(expected.iter().sum::<usize>() <= remainder);
}

#[test]
fn triage_archive_folded_since_matches_shared_golden_fixture() {
    let (summary, bytes) = folded_fixture_export(true);
    assert_eq!(
        bytes,
        include_bytes!("../fixtures/archive_export/schema2_folded_since.md")
    );
    assert!(!bytes.contains(&b'\r'));
    assert_fold_coverage(&summary, [2, 1]);
    assert_eq!(summary.doc_count, 3);
}

#[test]
fn triage_archive_folded_raw_matches_shared_golden_fixture() {
    let (summary, bytes) = folded_fixture_export(false);
    assert_eq!(
        bytes,
        include_bytes!("../fixtures/archive_export/schema2_folded_raw.md")
    );
    assert!(!bytes.contains(&b'\r'));
    assert_eq!(summary.unexported_folded, None);
    assert!(!String::from_utf8(bytes)
        .unwrap()
        .contains("unexported_folded:"));
}

#[test]
fn triage_archive_promotes_first_surviving_member_with_own_annotations_and_summary() {
    use ArchiveFoldReason::{IdenticalContent, SameEvent};
    let temp = tempfile::TempDir::new().unwrap();
    for name in ["before", "second", "third", "after"] {
        write_article(
            temp.path(),
            &format!("{name}.md"),
            &format!("https://example.com/{name}"),
            name,
            "2026-10-01T00:00:00Z",
            name,
        );
    }
    let folds = [(
        archive_url_key("https://example.com/lost"),
        vec![
            fold_member("https://example.com/first", SameEvent, Some("first-own")),
            fold_member("https://example.com/second", SameEvent, Some("second-own")),
            fold_member("https://example.com/third", IdenticalContent, None),
        ],
    )]
    .into_iter()
    .collect();
    let annotations = [(
        archive_url_key("https://example.com/second"),
        ArchiveDocAnnotations {
            priority: Some(4),
            signal_key: Some("second-own".into()),
            signal_score: Some(79),
            themes: Some(vec![]),
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    let summaries = [(
        archive_url_key("https://example.com/second"),
        "Promoted summary".into(),
    )]
    .into_iter()
    .collect();
    let since = Some(utc("2026-09-30T00:00:00Z"));
    let summary = build_triage_archive(
        temp.path(),
        "archive.md",
        &[
            "https://example.com/before".into(),
            "https://example.com/lost".into(),
            "https://example.com/after".into(),
        ],
        fixture_window(since),
        true,
        &summaries,
        &annotations,
        &Default::default(),
        Some(&folds),
    )
    .unwrap();
    let archive = std::fs::read_to_string(&summary.output_path).unwrap();
    assert_eq!(summary.doc_count, 3);
    assert_fold_coverage(&summary, [0, 1]);
    assert!(!archive.contains("https://example.com/lost"));
    assert!(
        archive.find("url: https://example.com/before").unwrap()
            < archive.find("url: https://example.com/second").unwrap()
    );
    assert!(
        archive.find("url: https://example.com/second").unwrap()
            < archive.find("url: https://example.com/after").unwrap()
    );
    let promoted = archive
        .split("url: https://example.com/second\n")
        .nth(1)
        .unwrap()
        .split("===== DOC END =====")
        .next()
        .unwrap();
    assert!(promoted.contains("content: summary\n"));
    assert!(promoted
        .contains("doc: 2\npriority: 4\nsignal_key: second-own\nsignal_score: 79\nthemes: []\n"));
    assert!(promoted.contains("Promoted summary"));
    assert!(promoted.contains(r#"folded: [{"reason":"identical_content","url":"https://example.com/third","title":"third"},{"reason":"same_event","url":"https://example.com/first","signal_key":"first-own"}]"#));
}

#[test]
fn triage_archive_missing_group_with_no_survivors_writes_and_counts_nothing() {
    let temp = tempfile::TempDir::new().unwrap();
    let folds: ArchiveFoldReport = [(
        archive_url_key("https://example.com/lost"),
        ["first", "second", "third"]
            .map(|name| {
                fold_member(
                    &format!("https://example.com/{name}"),
                    ArchiveFoldReason::SameEvent,
                    None,
                )
            })
            .to_vec(),
    )]
    .into_iter()
    .collect();
    let since = Some(utc("2026-09-30T00:00:00Z"));
    let summary = build_triage_archive(
        temp.path(),
        "archive.md",
        &["https://example.com/lost".into()],
        fixture_window(since),
        false,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        Some(&folds),
    )
    .unwrap();
    assert_eq!(summary.doc_count, 0);
    assert_fold_coverage(&summary, [0, 0]);
    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    assert!(!archive.contains("===== DOC START ====="));
    assert!(!archive.contains("https://example.com/"));
    assert!(archive.contains("unexported_folded: {\"same_event\":0,\"identical_content\":0}\n"));
}

#[test]
fn triage_archive_promotes_when_representative_frontmatter_is_unreadable() {
    let temp = tempfile::TempDir::new().unwrap();
    std::fs::write(temp.path().join("lost.md"), "frontmatter removed").unwrap();
    write_article(
        temp.path(),
        "member.md",
        "https://example.com/member",
        "Member",
        "2026-10-01T00:00:00Z",
        "Member body",
    );
    let folds = [(
        archive_url_key("https://example.com/lost"),
        vec![fold_member(
            "https://example.com/member",
            ArchiveFoldReason::SameEvent,
            Some("own-slug"),
        )],
    )]
    .into_iter()
    .collect();
    let summary = export_full_text(
        temp.path(),
        "archive.md",
        &["https://example.com/lost".into()],
        Some(&folds),
    );
    assert_eq!(summary.doc_count, 1);
    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    assert!(archive.contains("url: https://example.com/member\n"));
    assert!(archive.contains("folded: []\n"));
    assert!(!archive.contains("https://example.com/lost"));
}

#[test]
fn triage_archive_folded_titles_use_scalar_sanitizing_before_json_encoding() {
    let temp = tempfile::TempDir::new().unwrap();
    write_article(
        temp.path(),
        "kept.md",
        "https://example.com/kept",
        "Kept",
        "2026-10-01T00:00:00Z",
        "body",
    );
    // CR/LF ends a frontmatter value; Unicode separators remain in the parsed title.
    std::fs::write(temp.path().join("folded.md"), "---\nurl: \"https://example.com/folded\"\ntitle: =====startcomma, quote\"\u{0085}nel\u{2028}ls\u{2029}ps\r\nignored continuation\nfetched_utc: \"2026-10-01T00:00:00Z\"\n---\n\nbody\n").unwrap();
    let folds = [(
        archive_url_key("https://example.com/kept"),
        vec![fold_member(
            "https://example.com/folded",
            ArchiveFoldReason::SameEvent,
            None,
        )],
    )]
    .into_iter()
    .collect();
    let summary = export_full_text(
        temp.path(),
        "archive.md",
        &["https://example.com/kept".into()],
        Some(&folds),
    );
    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    let line = archive
        .lines()
        .find(|line| line.starts_with("folded:"))
        .unwrap();
    let entries: serde_json::Value =
        serde_json::from_str(line.strip_prefix("folded: ").unwrap()).unwrap();
    assert_eq!(entries[0]["title"], " =====startcomma, quote\"nellsps");
    assert!(!line.contains(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}']));
    assert!(entries[0].get("signal_key").is_none());
}

#[test]
fn promoted_folded_member_is_not_reported_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let lost = "https://example.com/lost";
    let member = "https://example.com/member";
    write_article(
        dir.path(),
        "member.md",
        member,
        "Member",
        "2026-10-01T00:00:00Z",
        "body",
    );
    let folds = [(
        archive_url_key(lost),
        vec![fold_member(member, ArchiveFoldReason::SameEvent, None)],
    )]
    .into_iter()
    .collect();
    let summary = export_full_text(
        dir.path(),
        "archive.md",
        &[lost.into(), member.into()],
        Some(&folds),
    );
    assert_eq!(summary.doc_count, 1);
    assert!(summary.unavailable.is_empty());
    assert!(std::fs::read_to_string(summary.output_path)
        .unwrap()
        .contains(member));
}
