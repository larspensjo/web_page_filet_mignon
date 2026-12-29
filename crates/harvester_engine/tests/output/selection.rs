//! Which articles an export includes, and what it reports about the rest.

use super::*;
use pretty_assertions::assert_eq;

#[test]
fn triage_archive_uses_ordered_urls_and_preserves_full_markdown() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path();
    let md_a = "---\nurl: \"https://a\"\ntitle: \"A\"\ntoken_count: 2\nfetched_utc: \"2026-02-01T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\n# A Heading\n\nBody A\n";
    let md_b = "---\nurl: \"https://b\"\ntitle: \"B\"\ntoken_count: 3\nfetched_utc: \"2026-02-02T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\n# B Heading\n\nBody B\n";
    std::fs::write(dir.join("a.md"), md_a).unwrap();
    std::fs::write(dir.join("b.md"), md_b).unwrap();

    let summary = export_full_text(
        dir,
        "custom-archive.md",
        &["https://b".to_string(), "https://a".to_string()],
        None,
    );
    assert_eq!(
        summary
            .output_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap(),
        "custom-archive.md"
    );
    assert_eq!(summary.doc_count, 2);
    assert_eq!(summary.total_tokens, 5);

    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    let idx_b = archive.find("url: https://b").unwrap();
    let idx_a = archive.find("url: https://a").unwrap();
    assert!(idx_b < idx_a, "archive order should follow ordered_urls");
    assert!(archive.contains("url: https://b\n"));
    assert!(archive.contains("url: https://a\n"));
    assert!(archive.contains("# B Heading"));
    assert!(archive.contains("# A Heading"));
}

#[test]
fn triage_archive_since_filter_excludes_old_docs_but_keeps_malformed_timestamps() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path();
    let md_old = "---\nurl: \"https://old\"\ntitle: \"Old\"\ntoken_count: 1\nfetched_utc: \"2024-01-01T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nold\n";
    let md_bad = "---\nurl: \"https://bad\"\ntitle: \"Bad\"\ntoken_count: 2\nfetched_utc: \"not-a-date\"\nencoding: \"UTF-8\"\n---\n\nbad\n";
    std::fs::write(dir.join("old.md"), md_old).unwrap();
    std::fs::write(dir.join("bad.md"), md_bad).unwrap();

    let since = utc("2025-01-01T00:00:00Z");
    let summary = build_triage_archive(
        dir,
        "archive.md",
        &["https://old".to_string(), "https://bad".to_string()],
        fixture_window(Some(since)),
        false,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        None,
    )
    .unwrap();
    assert_eq!(
        summary
            .output_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap(),
        "archive.md"
    );

    assert_eq!(summary.doc_count, 1);
    assert_eq!(summary.total_tokens, 2);
    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    assert!(!archive.contains("https://old"));
    assert!(archive.contains("url: https://bad"));
}

#[test]
fn triage_archive_ignores_existing_archive_md_artifact() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path();
    let md = "---\nurl: \"https://keep\"\ntitle: \"Keep\"\ntoken_count: 1\nfetched_utc: \"2026-02-15T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nkeep\n";
    std::fs::write(dir.join("keep.md"), md).unwrap();
    std::fs::write(dir.join("archive.md"), "not-frontmatter-archive-content").unwrap();
    std::fs::write(
        dir.join("archive-all-2026-02-01.md"),
        "old archive artifact",
    )
    .unwrap();

    let summary = export_full_text(dir, "archive.md", &["https://keep".to_string()], None);
    assert_eq!(
        summary
            .output_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap(),
        "archive.md"
    );
    assert_eq!(summary.doc_count, 1);
    let archive = std::fs::read_to_string(summary.output_path).unwrap();
    assert!(archive.contains("url: https://keep"));
}

#[test]
fn triage_archive_since_coverage_counts_window_remainders_and_zero_export() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path();
    for index in 0..2 {
        let name = format!("selected-{index}");
        write_article(
            dir,
            &format!("{name}.md"),
            &format!("https://coverage.example/{name}"),
            &name,
            "2026-09-02T00:00:00Z",
            &name,
        );
    }

    let linked = dir.join("linked");
    std::fs::create_dir_all(&linked).unwrap();
    let mut priority_snapshot = std::collections::HashMap::new();
    for index in 0..2 {
        priority_snapshot.insert(
            archive_url_key(&format!("https://coverage.example/selected-{index}")),
            5,
        );
    }
    for (priority, count) in [(5, 1), (4, 2), (3, 3), (2, 4), (1, 5)] {
        for index in 0..count {
            let name = match (priority, index) {
                (3, 0) => "manually-excluded".to_string(),
                (1, 0) => "below-threshold".to_string(),
                (4, 0) => "linked".to_string(),
                _ => format!("priority-{priority}-{index}"),
            };
            let article_dir = if name == "linked" { &linked } else { dir };
            let url = format!("https://coverage.example/{name}");
            write_article(
                article_dir,
                &format!("{name}.md"),
                &url,
                &name,
                "2026-09-03T00:00:00Z",
                &name,
            );
            priority_snapshot.insert(archive_url_key(&url), priority);
        }
    }
    for index in 0..6 {
        let name = if index == 0 {
            "no-triage".to_string()
        } else if index == 1 {
            "malformed-date".to_string()
        } else if index == 5 {
            "invalid-priority".to_string()
        } else {
            format!("unavailable-{index}")
        };
        let fetched_utc = if index == 1 {
            "not-a-date"
        } else {
            "2026-09-04T00:00:00Z"
        };
        write_article(
            dir,
            &format!("{name}.md"),
            &format!("https://coverage.example/{name}"),
            &name,
            fetched_utc,
            &name,
        );
        if index == 5 {
            priority_snapshot.insert(
                archive_url_key("https://coverage.example/invalid-priority"),
                6,
            );
        }
    }

    write_article(
        &linked,
        "duplicate-linked.md",
        "https://coverage.example/selected-1#linked",
        "Duplicate linked",
        "2026-09-05T00:00:00Z",
        "duplicate linked",
    );
    let since = utc("2026-09-02T00:00:00Z");
    let coverage_summary = build_triage_archive(
        dir,
        "coverage.md",
        &[
            "https://coverage.example/selected-0".into(),
            "https://coverage.example/selected-1".into(),
        ],
        fixture_window(Some(since)),
        false,
        &Default::default(),
        &Default::default(),
        &priority_snapshot,
        None,
    )
    .unwrap();
    let archive = std::fs::read_to_string(dir.join("coverage.md")).unwrap();
    assert_eq!(coverage_summary.window_count, Some(23));
    assert_eq!(
        coverage_summary.unexported_by_priority,
        Some([1, 2, 3, 4, 5, 6])
    );
    assert!(archive.contains("window_count: 23\n"));
    assert!(archive.contains(
        "unexported_by_priority: {\"5\":1,\"4\":2,\"3\":3,\"2\":4,\"1\":5,\"unavailable\":6}\n"
    ));
    assert_eq!(archive.matches("===== DOC START =====").count(), 2);

    let zero_summary = build_triage_archive(
        dir,
        "zero.md",
        &[],
        fixture_window(Some(since)),
        false,
        &Default::default(),
        &Default::default(),
        &priority_snapshot,
        None,
    )
    .unwrap();
    let zero = std::fs::read_to_string(dir.join("zero.md")).unwrap();
    assert_eq!(zero_summary.window_count, Some(23));
    assert_eq!(
        zero_summary.unexported_by_priority,
        Some([3, 2, 3, 4, 5, 6])
    );
    assert!(zero.contains("doc_count: 0\n"));
    assert!(zero.contains("window_count: 23\n"));
    assert!(zero.contains(
        "unexported_by_priority: {\"5\":3,\"4\":2,\"3\":3,\"2\":4,\"1\":5,\"unavailable\":6}\n"
    ));
}

#[test]
fn triage_archive_zero_documents_matches_fixture_and_is_excluded_from_next_export() {
    let temp = tempfile::TempDir::new().unwrap();
    export_full_text(temp.path(), "custom-empty.md", &[], None);
    assert_eq!(
        std::fs::read(temp.path().join("custom-empty.md")).unwrap(),
        include_bytes!("../fixtures/archive_export/schema2_index_only.md")
    );

    write_article(
        temp.path(),
        "article.md",
        "https://example.com/article",
        "Article",
        "2026-09-01T00:00:00Z",
        "body",
    );
    let next = export_full_text(
        temp.path(),
        "next.md",
        &["https://example.com/article".into()],
        None,
    );
    assert_eq!(next.doc_count, 1);
}

#[test]
fn export_reports_selected_urls_without_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let fetched = "2026-10-01T00:00:00Z";
    let good = "https://example.com/good";
    let untitled = "https://example.com/untitled";
    let missing = "https://example.com/missing";
    let later = "https://example.com/later";
    write_article(dir.path(), "good.md", good, "Good", fetched, "body");
    write_article(dir.path(), "untitled.md", untitled, "", fetched, "body");
    write_article(
        dir.path(),
        "later.md",
        later,
        "Later",
        "2026-12-01T00:00:00Z",
        "body",
    );
    let summary = export_full_text(
        dir.path(),
        "archive.md",
        &[
            good.into(),
            untitled.into(),
            missing.into(),
            later.into(),
            missing.into(),
        ],
        None,
    );
    assert_eq!(summary.doc_count, 1);
    assert_eq!(summary.unavailable, [untitled, missing, later]);
}

#[test]
fn unreadable_morning_article_is_skipped_during_preparation() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("broken.md"), [0xff]).unwrap();
    let target = dir.path().join("archive.md");
    let url = "https://example.com/broken";
    let prepared = harvester_engine::prepare_triage_archive_with(
        dir.path(),
        harvester_engine::ArchiveTarget::External { path: &target },
        &[url.into()],
        fixture_window(None),
        &Default::default(),
        false,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        None,
        None,
        &mut |_| {},
    )
    .expect("unreadable article must not fail morning preparation");
    assert!(!target.exists());
    assert_eq!(prepared.summary().unavailable, [url]);
}
