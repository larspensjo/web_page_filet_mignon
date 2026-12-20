use harvester_engine::{
    build_imported_markdown_document, build_markdown_document, parse_frontmatter,
    ImportedFrontmatterFields, WhitespaceTokenCounter,
};

fn both_documents(url: &str) -> [String; 2] {
    let fetched = "2026-02-08T00:00:00Z";
    let counter = WhitespaceTokenCounter;
    let fields = ImportedFrontmatterFields {
        imported_utc: fetched.into(),
        published_utc: None,
        source_path_hint: None,
    };
    [
        build_markdown_document(url, None, "utf-8", fetched, "body", &counter).1,
        build_imported_markdown_document(url, None, "utf-8", fetched, "body", &fields, &counter).1,
    ]
}

#[test]
fn long_url_is_written_in_full() {
    let url = format!("https://example.com/{}", "a".repeat(506));
    assert_eq!(url.len(), 526);
    for doc in both_documents(&url) {
        assert_eq!(parse_frontmatter(&doc).unwrap().url.as_ref(), Some(&url));
    }
}

#[test]
fn long_url_keeps_single_line_quoting() {
    let prefix = format!("https://example.com/{}", "a".repeat(500));
    let url = format!("{prefix}\"\\\nnext\rline");
    for doc in both_documents(&url) {
        assert_eq!(
            url_line(&doc),
            format!("url: \"{prefix}\\\"\\\\ next line\"")
        );
        assert_eq!(
            parse_frontmatter(&doc).unwrap().url,
            Some(format!("{prefix}\"\\ next line"))
        );
    }
}

fn title_line(doc: &str) -> &str {
    doc.lines()
        .find(|line| line.starts_with("title: "))
        .expect("title line present")
}

fn url_line(doc: &str) -> &str {
    doc.lines()
        .find(|line| line.starts_with("url: "))
        .expect("url line present")
}

#[test]
fn title_with_newlines_does_not_break_frontmatter() {
    let (_count, doc) = build_markdown_document(
        "http://example.com",
        Some("evil\n---\ninjected: true"),
        "utf-8",
        "2026-02-08T00:00:00Z",
        "body",
        &WhitespaceTokenCounter,
    );
    assert_eq!(title_line(&doc), "title: \"evil --- injected: true\"");
}

#[test]
fn title_with_yaml_special_chars_is_escaped() {
    let (_count, doc) = build_markdown_document(
        "http://example.com",
        Some(": \" [] {}"),
        "utf-8",
        "2026-02-08T00:00:00Z",
        "body",
        &WhitespaceTokenCounter,
    );
    assert_eq!(title_line(&doc), "title: \": \\\" [] {}\"");
}

#[test]
fn url_with_newlines_gets_sanitized() {
    let (_count, doc) = build_markdown_document(
        "http://example.com\nfoo",
        Some("Safe title"),
        "utf-8",
        "2026-02-08T00:00:00Z",
        "body",
        &WhitespaceTokenCounter,
    );
    assert_eq!(url_line(&doc), "url: \"http://example.com foo\"");
}

#[test]
fn long_title_truncates_at_char_boundary() {
    let long_title = "😀".repeat(600);
    let (_count, doc) = build_markdown_document(
        "http://example.com",
        Some(&long_title),
        "utf-8",
        "2026-02-08T00:00:00Z",
        "body",
        &WhitespaceTokenCounter,
    );
    let expected = format!("title: \"{}\"", "😀".repeat(500));
    assert_eq!(title_line(&doc), expected);
}

#[test]
fn normal_titles_are_quoted_without_change() {
    let (_count, doc) = build_markdown_document(
        "http://example.com",
        Some("Simple Title"),
        "utf-8",
        "2026-02-08T00:00:00Z",
        "body",
        &WhitespaceTokenCounter,
    );
    assert_eq!(title_line(&doc), "title: \"Simple Title\"");
}
