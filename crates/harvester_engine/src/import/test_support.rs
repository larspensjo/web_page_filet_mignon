//! Saved pages for the import tests.

pub(super) fn make_html(body: &str) -> String {
    format!(r#"<!DOCTYPE html><html><head><title>Test</title></head><body>{body}</body></html>"#)
}

pub(super) fn make_html_with_meta(meta: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html><head>{meta}<title>Test</title></head><body>{body}</body></html>"#
    )
}

pub(super) fn long_body(n: usize) -> String {
    "word ".repeat(n)
}
