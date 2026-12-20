use std::{fs, path::Path};

use harvester_engine::llm::PromptRegistry;
use harvester_engine::{
    build_markdown_document, build_triage_archive, deterministic_filename,
    import_single_saved_webpage, scan_archive_article_metadata, ArchiveWindow, CorpusScanIndex,
    ImportOptions, WhitespaceTokenCounter,
};
use tempfile::tempdir;

fn long_urls() -> [String; 2] {
    let prefix = format!("https://example.com/{}-article-", "a".repeat(496));
    [format!("{prefix}1"), format!("{prefix}2")]
}

fn assert_two_documents(dir: &Path, expected: &[String; 2]) {
    // Export the URLs read from disk, just as a selection from the corpus would.
    let mut stored: Vec<_> = scan_archive_article_metadata(dir)
        .unwrap()
        .into_iter()
        .map(|article| article.url)
        .collect();
    stored.sort();
    let summary = build_triage_archive(
        dir,
        "archive.md",
        &stored,
        ArchiveWindow::from_submission(None, "2099-01-01T00:00:00Z".parse().unwrap()),
        false,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        None,
    )
    .unwrap();
    assert_eq!(summary.doc_count, 2);
    assert_eq!(&stored, expected);
    let archive = fs::read_to_string(summary.output_path).unwrap();
    for url in expected {
        assert!(archive.contains(&format!("\nurl: {url}\n")));
    }
    // Each article is also found by its job's URL (UL4), on every writer path.
    let (delta, _) = CorpusScanIndex::default()
        .load_url_delta(
            dir,
            10_000,
            &PromptRegistry::with_defaults(),
            expected,
            None,
            &[],
            |_| {},
        )
        .unwrap();
    let mut found: Vec<_> = delta.articles.into_iter().map(|a| a.url).collect();
    found.sort();
    assert_eq!(&found, expected);
}

#[test]
fn two_long_urls_export_as_two_documents() {
    let dir = tempdir().unwrap();
    let urls = long_urls();
    for url in &urls {
        let title = Some("Article");
        let (_, doc) = build_markdown_document(
            url,
            title,
            "utf-8",
            "2026-02-08T00:00:00Z",
            "body",
            &WhitespaceTokenCounter,
        );
        fs::write(dir.path().join(deterministic_filename(title, url)), doc).unwrap();
    }
    assert_two_documents(dir.path(), &urls);
}

fn import_page(dir: &Path, metadata: &str) -> String {
    let path = dir.join("saved.html");
    let body = "Article text. ".repeat(30);
    let html =
        format!("<html><head>{metadata}<title>Article</title></head><body>{body}</body></html>");
    fs::write(&path, html).unwrap();
    import_single_saved_webpage(
        &path,
        &ImportOptions {
            archive_dir: dir.into(),
        },
    )
    .unwrap()
    .canonical_url
}

fn comment(url: &str) -> String {
    format!("<!-- saved from url=({:04}){url}-->", url.len())
}

#[test]
fn two_long_imported_urls_export_as_two_documents() {
    let dir = tempdir().unwrap();
    let urls = long_urls();
    for url in &urls {
        import_page(
            dir.path(),
            &format!(r#"<link rel="canonical" href="{url}">"#),
        );
    }
    assert_two_documents(dir.path(), &urls);
}

#[test]
fn two_comment_only_imports_with_long_urls_export_as_two_documents() {
    let dir = tempdir().unwrap();
    let urls = long_urls();
    for url in &urls {
        import_page(dir.path(), &comment(url));
    }
    assert_two_documents(dir.path(), &urls);
}

#[test]
fn saved_from_comment_url_keeps_hyphens() {
    let dir = tempdir().unwrap();
    let url = "https://example.com/a-long-article-title";
    assert_eq!(import_page(dir.path(), &comment(url)), url);
}

#[test]
fn saved_from_comment_url_past_the_scan_prefix_is_whole() {
    let dir = tempdir().unwrap();
    let url = format!("https://example.com/{}-article", "a".repeat(2100));
    assert_eq!(import_page(dir.path(), &comment(&url)), url);
}

#[test]
fn saved_from_comment_found_when_prefix_ends_mid_character() {
    let dir = tempdir().unwrap();
    let url = "https://example.com/page";
    let marker = comment(url);
    let padding = " ".repeat(2047 - "<html><head>".len() - marker.len());
    assert_eq!(import_page(dir.path(), &format!("{marker}{padding}é")), url);
}
