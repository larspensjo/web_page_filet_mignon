//! Article file names and contents, and the corpus manifest beside them.

use super::*;
use harvester_engine::{
    build_markdown_document, deterministic_filename, Converter, Extractor, Html2MdConverter,
    ReadabilityLikeExtractor, TokenCounter, WhitespaceTokenCounter,
};
use pretty_assertions::assert_eq;

struct CountingTokens;

impl TokenCounter for CountingTokens {
    fn count(&self, text: &str) -> u32 {
        text.split_whitespace().count() as u32
    }
}

#[test]
fn filename_is_deterministic_and_safe() {
    let fname = deterministic_filename(Some("My: Title?/Bad"), "https://example.com/foo");
    assert!(fname.starts_with("My_ Title_Bad--"));
    assert!(fname.ends_with(".md"));

    // Stable hash
    let fname2 = deterministic_filename(Some("My: Title?/Bad"), "https://example.com/foo");
    assert_eq!(fname, fname2);

    // Reserved name patched
    let fname3 = deterministic_filename(Some("CON"), "https://example.com/foo");
    assert!(fname3.starts_with("CON_"));
}

#[test]
fn frontmatter_includes_token_count() {
    let token_counter = CountingTokens;
    let (_tokens, doc) = build_markdown_document(
        "https://example.com",
        Some("Example"),
        "UTF-8",
        "2024-01-01T00:00:00Z",
        "hello world",
        &token_counter,
    );

    assert!(doc.contains("url: \"https://example.com\""));
    assert!(doc.contains("title: \"Example\""));
    assert!(doc.contains("token_count: 2"));
    assert!(doc.contains("---\n\nhello world"));
}

#[test]
fn pipeline_assemble_markdown_end_to_end() {
    let html =
        r#"<html><head><title>T</title></head><body><article><p>A B</p></article></body></html>"#;
    let extracted = ReadabilityLikeExtractor.extract(html);
    let md = Html2MdConverter.to_markdown(&extracted.content_html, None);
    let (tokens, doc) = build_markdown_document(
        "https://example.com/x",
        extracted.title.as_deref(),
        "UTF-8",
        "2024-01-01T00:00:00Z",
        &md.markdown,
        &WhitespaceTokenCounter,
    );
    assert_eq!(tokens, 2);
    assert!(doc.contains("title: \"T\""));
    assert!(doc.contains("A B"));
}

#[test]
fn triage_archive_writes_and_refreshes_corpus_manifest() {
    let temp = tempfile::TempDir::new().unwrap();
    let marker = temp.path().join("harvester-corpus.json");
    let export = || {
        export_full_text(temp.path(), "archive.md", &[], None);
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&marker).unwrap()).unwrap();
        assert_eq!(manifest["format"], "harvester-corpus");
        assert_eq!(manifest["schema_version"], 1);
        assert_eq!(
            manifest["layout"]["generated_artifacts"],
            serde_json::json!(["archive.md", "archive-*.md"])
        );
    };
    export();
    std::fs::write(&marker, "stale marker").unwrap();
    export();
}
