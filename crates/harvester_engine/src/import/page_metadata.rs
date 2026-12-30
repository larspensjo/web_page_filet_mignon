//! The address, title and publication date found in a saved page.

use scraper::{Html, Selector};
use serde_json::Value;

/// How many bytes of raw file content to scan for the browser saved-from comment.
const BROWSER_COMMENT_SCAN_BYTES: usize = 2048;

/// Try to extract a canonical URL from the parsed HTML document.
///
/// Precedence:
/// 1. `<link rel="canonical" href="…">`
/// 2. `<meta property="og:url" content="…">`
/// 3. JSON-LD `url` or `mainEntityOfPage`
/// 4. Browser `<!-- saved from url=(N)URL -->` comment in the raw file prefix
pub(super) fn extract_canonical_url(doc: &Html, raw_bytes: &[u8]) -> Option<String> {
    // 1. link[rel=canonical]
    if let Some(url) = try_link_canonical(doc) {
        return Some(url);
    }

    // 2. meta[property="og:url"]
    if let Some(url) = try_og_url(doc) {
        return Some(url);
    }

    // 3. JSON-LD
    if let Some(url) = try_json_ld_url(doc) {
        return Some(url);
    }

    // 4. Browser comment fallback
    browser_saved_url(raw_bytes)
}

fn try_link_canonical(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"link[rel="canonical"]"#).ok()?;
    doc.select(&sel)
        .next()
        .and_then(|el| el.value().attr("href"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn try_og_url(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"meta[property="og:url"]"#).ok()?;
    doc.select(&sel)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn try_json_ld_url(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"script[type="application/ld+json"]"#).ok()?;
    for script in doc.select(&sel) {
        let text = script.text().collect::<String>();
        if let Ok(json) = serde_json::from_str::<Value>(&text) {
            if let Some(url) = json_ld_url_field(&json) {
                return Some(url);
            }
        }
    }
    None
}

fn json_ld_url_field(json: &Value) -> Option<String> {
    // Handle both single objects and arrays.
    let items: Vec<&Value> = match json {
        Value::Array(arr) => arr.iter().collect(),
        _ => vec![json],
    };
    for item in items {
        // Direct `url` field.
        if let Some(Value::String(u)) = item.get("url") {
            let trimmed = u.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
        // `mainEntityOfPage` — can be a string or object with `@id`.
        if let Some(mep) = item.get("mainEntityOfPage") {
            let candidate = match mep {
                Value::String(s) => Some(s.trim().to_string()),
                Value::Object(obj) => obj
                    .get("@id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string()),
                _ => None,
            };
            if let Some(u) = candidate.filter(|s| !s.is_empty()) {
                return Some(u);
            }
        }
    }
    None
}

/// Scan the first `BROWSER_COMMENT_SCAN_BYTES` bytes for an IE/Edge
/// "saved from url" comment: `<!-- saved from url=(NNNN)URL -->`
fn browser_saved_url(raw_bytes: &[u8]) -> Option<String> {
    // Bound only the marker search. The prefix can end inside the URL or a UTF-8 character.
    let marker = b"saved from url=(";
    let prefix = &raw_bytes[..raw_bytes.len().min(BROWSER_COMMENT_SCAN_BYTES)];
    let start = prefix.windows(marker.len()).position(|w| w == marker)?;
    let after_marker = &raw_bytes[start + marker.len()..];
    // Skip the browser's length field without using it to limit the URL.
    let digits = after_marker
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    let url = after_marker[digits..]
        .strip_prefix(b")")?
        .trim_ascii_start();
    let end = url
        .iter()
        .enumerate()
        .position(|(i, b)| b.is_ascii_whitespace() || url[i..].starts_with(b"-->"))
        .unwrap_or(url.len());
    let url = std::str::from_utf8(&url[..end]).ok()?;
    (!url.is_empty()).then(|| url.to_owned())
}

/// Extract the best available title.
///
/// Precedence:
/// 1. `<meta property="og:title">`
/// 2. JSON-LD `headline`
/// 3. `<title>`
pub(super) fn extract_title(doc: &Html, warnings: &mut Vec<String>) -> Option<String> {
    let og = try_og_title(doc);
    let jld = try_json_ld_headline(doc);
    let tag = try_title_tag(doc);

    // Warn on disagreement between present sources.
    let candidates: Vec<(&str, &str)> = [
        ("og:title", og.as_deref()),
        ("json-ld headline", jld.as_deref()),
        ("<title>", tag.as_deref()),
    ]
    .into_iter()
    .filter_map(|(label, v)| v.map(|s| (label, s)))
    .collect();

    if candidates.len() > 1 {
        let first = candidates[0].1;
        if candidates.iter().any(|(_, v)| *v != first) {
            warnings.push(format!(
                "title disagreement: {}",
                candidates
                    .iter()
                    .map(|(l, v)| format!("{l}={v:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    let result = og.or(jld).or(tag);
    if result.is_none() {
        warnings.push("title missing".to_string());
    }
    result
}

fn try_og_title(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"meta[property="og:title"]"#).ok()?;
    doc.select(&sel)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn try_json_ld_headline(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"script[type="application/ld+json"]"#).ok()?;
    for script in doc.select(&sel) {
        let text = script.text().collect::<String>();
        if let Ok(json) = serde_json::from_str::<Value>(&text) {
            let items: Vec<&Value> = match &json {
                Value::Array(arr) => arr.iter().collect(),
                _ => vec![&json],
            };
            for item in items {
                if let Some(Value::String(h)) = item.get("headline") {
                    let trimmed = h.trim().to_string();
                    if !trimmed.is_empty() {
                        return Some(trimmed);
                    }
                }
            }
        }
    }
    None
}

fn try_title_tag(doc: &Html) -> Option<String> {
    let sel = Selector::parse("title").ok()?;
    doc.select(&sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Extract published timestamp from JSON-LD `datePublished`.
pub(super) fn extract_published_utc(doc: &Html) -> Option<String> {
    let sel = Selector::parse(r#"script[type="application/ld+json"]"#).ok()?;
    for script in doc.select(&sel) {
        let text = script.text().collect::<String>();
        if let Ok(json) = serde_json::from_str::<Value>(&text) {
            let items: Vec<&Value> = match &json {
                Value::Array(arr) => arr.iter().collect(),
                _ => vec![&json],
            };
            for item in items {
                if let Some(Value::String(dp)) = item.get("datePublished") {
                    let trimmed = dp.trim().to_string();
                    if !trimmed.is_empty() {
                        return Some(trimmed);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{long_body, make_html, make_html_with_meta};
    use super::*;

    #[test]
    fn canonical_url_from_link_rel_canonical() {
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://example.com/story"/>"#,
            &long_body(60),
        );
        let doc = Html::parse_document(&html);
        let url = extract_canonical_url(&doc, html.as_bytes());
        assert_eq!(url.as_deref(), Some("https://example.com/story"));
    }

    #[test]
    fn canonical_url_from_og_url_fallback() {
        let html = make_html_with_meta(
            r#"<meta property="og:url" content="https://og.example.com/page"/>"#,
            &long_body(60),
        );
        let doc = Html::parse_document(&html);
        let url = extract_canonical_url(&doc, html.as_bytes());
        assert_eq!(url.as_deref(), Some("https://og.example.com/page"));
    }

    #[test]
    fn canonical_url_from_json_ld() {
        let meta = r#"<script type="application/ld+json">{"@type":"Article","url":"https://ld.example.com/a"}</script>"#;
        let html = make_html_with_meta(meta, &long_body(60));
        let doc = Html::parse_document(&html);
        let url = extract_canonical_url(&doc, html.as_bytes());
        assert_eq!(url.as_deref(), Some("https://ld.example.com/a"));
    }

    #[test]
    fn canonical_url_from_browser_comment_fallback() {
        let raw = b"<!-- saved from url=(0038)https://browser.example.com/page --><html></html>";
        let doc = Html::parse_document(std::str::from_utf8(raw).unwrap());
        let url = extract_canonical_url(&doc, raw);
        assert_eq!(url.as_deref(), Some("https://browser.example.com/page"));
    }

    #[test]
    fn missing_canonical_url_returns_none() {
        let html = make_html(&long_body(60));
        let doc = Html::parse_document(&html);
        let url = extract_canonical_url(&doc, html.as_bytes());
        assert!(url.is_none());
    }
}
