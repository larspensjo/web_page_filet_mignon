use std::fs;
use std::path::Path;

use harvester_engine::llm::{PromptId, PromptRegistry};
use harvester_engine::{
    build_markdown_document, compute_prompt_overhead, ArticleScanProgress, CorpusScanIndex,
    LoadedArticle, WhitespaceTokenCounter,
};
use tempfile::tempdir;

const ENCODING: &str = "utf-8";
const FETCHED: &str = "2026-02-09T00:00:00Z";

fn write_markdown_file(
    dir: &Path,
    filename: &str,
    url: &str,
    title: Option<&str>,
    body: &str,
) -> std::path::PathBuf {
    let counter = WhitespaceTokenCounter;
    let (_, markdown) = build_markdown_document(url, title, ENCODING, FETCHED, body, &counter);
    let path = dir.join(filename);
    fs::write(&path, markdown).unwrap();
    path
}

fn prompt_registry_with_defaults() -> PromptRegistry {
    PromptRegistry::with_defaults()
}

#[test]
fn empty_directory_returns_no_articles() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();
    assert!(articles.is_empty());
}

#[test]
fn scanner_finds_a_long_url_article_by_its_job_url() {
    let tmp = tempdir().unwrap();
    let url = format!("https://example.com/{}/article", "a".repeat(500));
    write_markdown_file(
        tmp.path(),
        "article.md",
        &url,
        Some("Title"),
        "article body",
    );
    let articles = scan_selected(
        tmp.path(),
        10_000,
        &prompt_registry_with_defaults(),
        std::slice::from_ref(&url),
        None,
    )
    .unwrap();
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, url);
}

#[test]
fn single_article_is_loaded_and_prepared() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "article.md",
        "https://example.com/1",
        Some("Title"),
        "body text sentinel",
    );

    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, "https://example.com/1");
    assert!(articles[0].prepared_text.contains("body text sentinel"));
}

#[test]
fn non_md_files_are_skipped() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("note.txt"), "irrelevant").unwrap();

    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();
    assert!(articles.is_empty());
}

#[test]
fn linked_directory_is_not_scanned() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let linked = tmp.path().join("linked");
    fs::create_dir_all(&linked).unwrap();
    write_markdown_file(
        &linked,
        "article.md",
        "https://example.com/linked",
        None,
        "body",
    );

    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();
    assert!(articles.is_empty());
}

#[test]
fn files_without_frontmatter_are_skipped() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("orphan.md"), "just a body").unwrap();

    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();
    assert!(articles.is_empty());
}

#[test]
fn valid_files_do_not_prevent_others_from_loading() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "good.md",
        "https://example.com/good",
        Some("Good"),
        "content",
    );
    fs::write(tmp.path().join("bad.md"), "no frontmatter").unwrap();

    let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();
    assert_eq!(articles.len(), 1);
}

#[test]
fn prepared_text_is_within_summary_budget() {
    let registry = prompt_registry_with_defaults();
    let summary_template = registry
        .active(PromptId::ArticleSummary)
        .expect("summary prompt missing");
    let summary_overhead = compute_prompt_overhead(summary_template, "content", &[]);
    let max_input = summary_overhead + 5_000;

    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "article.md",
        "https://example.com/budget",
        Some("Budget"),
        "body",
    );

    let articles = scan_articles(tmp.path(), max_input, &registry, None).unwrap();
    let summary_budget = max_input - summary_overhead;
    assert!(articles[0].prepared_text.len() <= summary_budget);
}

#[test]
fn filtered_loader_includes_only_selected_urls() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "a.md",
        "https://example.com/a",
        Some("A"),
        "body a",
    );
    write_markdown_file(
        tmp.path(),
        "b.md",
        "https://example.com/b",
        Some("B"),
        "body b",
    );

    let selected = vec!["https://example.com/b".to_string()];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, "https://example.com/b");
}

#[test]
fn filtered_loader_preserves_caller_order() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "a.md",
        "https://example.com/a",
        Some("A"),
        "body a",
    );
    write_markdown_file(
        tmp.path(),
        "b.md",
        "https://example.com/b",
        Some("B"),
        "body b",
    );

    let selected = vec![
        "https://example.com/b".to_string(),
        "https://example.com/a".to_string(),
    ];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 2);
    assert_eq!(articles[0].url, "https://example.com/b");
    assert_eq!(articles[1].url, "https://example.com/a");
}

#[test]
fn filtered_loader_missing_selected_url_is_skipped() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "a.md",
        "https://example.com/a",
        Some("A"),
        "body a",
    );

    let selected = vec![
        "https://example.com/missing".to_string(),
        "https://example.com/a".to_string(),
    ];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, "https://example.com/a");
}

#[test]
fn filtered_loader_empty_selection_returns_empty_result() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "a.md",
        "https://example.com/a",
        Some("A"),
        "body a",
    );

    let articles = scan_selected(tmp.path(), 10_000, &registry, &[], None).unwrap();

    assert!(articles.is_empty());
}

#[test]
fn filtered_loader_matches_www_and_eu_host_variants() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let article_url = "https://eu.detroitnews.com/story/business/2026/02/14/example/";
    write_markdown_file(
        tmp.path(),
        "detroit.md",
        article_url,
        Some("Detroit"),
        "body",
    );

    let selected =
        vec!["https://www.detroitnews.com/story/business/2026/02/14/example/".to_string()];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, article_url);
}

#[test]
fn filtered_loader_matches_normalized_url_shape() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "a.md",
        "https://example.com/news/item",
        Some("Item"),
        "body",
    );

    let selected = vec!["HTTPS://EXAMPLE.COM:443/news/item/".to_string()];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, "https://example.com/news/item");
}

#[test]
fn filtered_loader_matches_mobile_and_query_variants() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let article_url = "https://www.economictimes.com/ai/story";
    write_markdown_file(tmp.path(), "economics.md", article_url, Some("ET"), "body");

    let selected = vec!["https://m.economictimes.com/ai/story?from=mdr".to_string()];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, article_url);
}

#[test]
fn filtered_loader_matches_http_https_and_edition_variants() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let cnn_url = "https://edition.cnn.com/2026/02/24/tech/example";
    write_markdown_file(tmp.path(), "cnn.md", cnn_url, Some("CNN"), "body");

    let selected = vec!["http://www.cnn.com/2026/02/24/tech/example".to_string()];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, cnn_url);
}

#[test]
fn filtered_loader_matches_cisco_content_path_alias() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    let article_url = "https://newsroom.cisco.com/c/r/newsroom/en/us/a/y2026/m02/example.html";
    write_markdown_file(tmp.path(), "cisco.md", article_url, Some("Cisco"), "body");

    let selected = vec![
        "https://newsroom.cisco.com/content/r/newsroom/en/us/a/y2026/m02/example.html".to_string(),
    ];
    let articles = scan_selected(tmp.path(), 10_000, &registry, &selected, None).unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, article_url);
}

/// Archive files in either legacy shape or schema 2 live beside articles. The scan must skip
/// them without preventing valid articles from loading.
#[test]
fn archive_format_file_in_output_dir_does_not_block_article_scan() {
    let registry = prompt_registry_with_defaults();
    let cases: [(&str, &[u8]); 4] = [
        (
            "legacy raw copy",
            b"===== DOC START =====\n---\nurl: \"https://example.com/old\"\ntitle: \"Old\"\n---\n\nold body\n",
        ),
        (
            "legacy summary header",
            b"===== DOC START =====\nurl: https://example.com/old\ntitle: Old\ntokens: 1\nfetched_utc: 2026-01-01T00:00:00Z\nfilename: old.md\ncontent: summary\n\nold summary\n===== DOC END =====\n",
        ),
        (
            "schema 2 document archive",
            include_bytes!("fixtures/archive_export/schema2_raw.md"),
        ),
        (
            "schema 2 index-only archive",
            include_bytes!("fixtures/archive_export/schema2_index_only.md"),
        ),
    ];

    for (case, archive_content) in cases {
        let tmp = tempdir().unwrap();
        write_markdown_file(
            tmp.path(),
            "article.md",
            "https://example.com/article",
            Some("Article"),
            "body text",
        );
        fs::write(tmp.path().join("archive.md"), archive_content).unwrap();

        let articles = scan_articles(tmp.path(), 10_000, &registry, None).unwrap();

        assert_eq!(articles.len(), 1, "case: {case}");
        assert_eq!(
            articles[0].url, "https://example.com/article",
            "case: {case}"
        );
    }
}

/// When `since_utc` is set and all selected URLs belong to articles older than the cutoff,
/// none of them appear in the date-filtered corpus. The function must return an empty result
/// without error — this is expected behaviour, not a data-integrity problem.
#[test]
fn filtered_loader_selected_urls_older_than_since_utc_produce_empty_result() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    // FETCHED constant is "2026-02-09T00:00:00Z" — well before the cutoff below.
    write_markdown_file(
        tmp.path(),
        "old.md",
        "https://example.com/old",
        Some("Old"),
        "old body",
    );

    let since_utc: chrono::DateTime<chrono::Utc> = "2026-03-01T00:00:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap();
    let selected = vec!["https://example.com/old".to_string()];
    let articles =
        scan_selected(tmp.path(), 10_000, &registry, &selected, Some(since_utc)).unwrap();

    assert!(articles.is_empty());
}

#[test]
fn filtered_loader_with_progress_reports_scan_progress() {
    let registry = prompt_registry_with_defaults();
    let tmp = tempdir().unwrap();
    write_markdown_file(
        tmp.path(),
        "first.md",
        "https://example.com/first",
        Some("First"),
        "first body",
    );
    write_markdown_file(
        tmp.path(),
        "second.md",
        "https://example.com/second",
        Some("Second"),
        "second body",
    );

    let mut progress = Vec::new();
    let selected = vec!["https://example.com/second".to_string()];
    let articles =
        scan_selected_with_progress(tmp.path(), 10_000, &registry, &selected, None, |scan| {
            progress.push(scan)
        })
        .unwrap();

    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0].url, "https://example.com/second");
    assert!(articles[0].prepared_text.contains("second body"));
    assert!(!progress.is_empty());
    assert_eq!(progress[0].files_scanned, 1);
    assert_eq!(progress[0].files_total, 2);
    assert_eq!(progress.last().unwrap().files_scanned, 2);
    assert_eq!(progress.last().unwrap().files_total, 2);
}

fn scan_articles(
    dir: &Path,
    max: usize,
    registry: &PromptRegistry,
    since: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<Vec<LoadedArticle>, String> {
    let urls = harvester_engine::scan_archive_article_metadata(dir)?
        .into_iter()
        .map(|a| a.url)
        .collect::<Vec<_>>();
    scan_selected(dir, max, registry, &urls, since)
}
fn scan_selected(
    dir: &Path,
    max: usize,
    registry: &PromptRegistry,
    urls: &[String],
    since: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<Vec<LoadedArticle>, String> {
    scan_selected_with_progress(dir, max, registry, urls, since, |_| {})
}
fn scan_selected_with_progress(
    dir: &Path,
    max: usize,
    registry: &PromptRegistry,
    urls: &[String],
    since: Option<chrono::DateTime<chrono::Utc>>,
    progress: impl FnMut(ArticleScanProgress),
) -> Result<Vec<LoadedArticle>, String> {
    let (delta, _) = CorpusScanIndex::default().load_url_delta(
        dir,
        max,
        registry,
        urls,
        since,
        &[],
        progress,
    )?;
    Ok(delta.articles)
}
