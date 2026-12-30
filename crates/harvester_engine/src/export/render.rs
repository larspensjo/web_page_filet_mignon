//! The archive as text: documents, headers and the index at the end.

use std::collections::HashMap;

use chrono::{DateTime, Utc};

use super::articles::DocMeta;
use super::selection::SelectedDocuments;
use super::window::{format_archive_timestamp, ArchiveWindow};
use super::{
    ArchiveDocAnnotations, ArchiveFoldReason, ArchiveFoldedArticle, MAX_FALLBACK_BODY_CHARS,
};
use crate::{archive_url_key, truncate_to_char_boundary};

pub(super) const DOC_START_MARKER: &str = "===== DOC START =====";

const DOC_END_MARKER: &str = "===== DOC END =====";

pub(super) const ARCHIVE_INDEX_MARKER: &str = "===== ARCHIVE INDEX =====";

const INDEX_END_MARKER: &str = "===== INDEX END =====";

const RESERVED_MARKERS: [&str; 4] = [
    DOC_START_MARKER,
    DOC_END_MARKER,
    ARCHIVE_INDEX_MARKER,
    INDEX_END_MARKER,
];

#[derive(serde::Serialize)]
struct FoldedHeader<'a> {
    reason: ArchiveFoldReason,
    url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signal_key: Option<&'a str>,
}

fn write_archive_header(
    buffer: &mut String,
    doc: &DocMeta,
    position: usize,
    content: &str,
    annotations: Option<&ArchiveDocAnnotations>,
) {
    use std::fmt::Write;
    let _ = writeln!(buffer, "url: {}", sanitize_scalar(&doc.url));
    let _ = writeln!(buffer, "title: {}", sanitize_scalar(&doc.title));
    let _ = writeln!(buffer, "tokens: {}", doc.token_count.unwrap_or(0));
    let _ = writeln!(buffer, "fetched_utc: {}", sanitize_scalar(&doc.fetched_utc));
    let _ = writeln!(buffer, "filename: {}", sanitize_scalar(&doc.filename));
    let _ = writeln!(buffer, "content: {content}");
    buffer.push_str("export_schema: 2\n");
    let _ = writeln!(buffer, "doc: {position}");
    if let Some(annotations) = annotations {
        if let Some(priority) = annotations.priority {
            let _ = writeln!(buffer, "priority: {priority}");
        }
        if let Some(tags) = &annotations.tags {
            let _ = writeln!(buffer, "tags: {}", json_list(tags));
        }
        if let Some(model) = &annotations.triage_model {
            let _ = writeln!(buffer, "triage_model: {}", sanitize_scalar(model));
        }
        if let Some(signal_key) = &annotations.signal_key {
            let _ = writeln!(buffer, "signal_key: {}", sanitize_scalar(signal_key));
        }
        if let Some(score) = annotations.signal_score {
            let _ = writeln!(buffer, "signal_score: {score}");
        }
        if let Some(themes) = &annotations.themes {
            let _ = writeln!(buffer, "themes: {}", json_list(themes));
        }
    }
}

fn write_folded_header(
    buffer: &mut String,
    members: &[&ArchiveFoldedArticle],
    titles: &HashMap<String, String>,
) {
    use std::fmt::Write;
    let mut entries: Vec<_> = members
        .iter()
        .map(|member| {
            let title = titles
                .get(&archive_url_key(&member.url))
                .map(|title| sanitize_scalar(title));
            FoldedHeader {
                reason: member.reason,
                url: &member.url,
                title,
                signal_key: member.signal_key.as_deref(),
            }
        })
        .collect();
    entries.sort_by(|a, b| a.reason.cmp(&b.reason).then(a.url.cmp(b.url)));
    let json = serde_json::to_string(&entries).expect("folded header strings serialize as JSON");
    let _ = writeln!(buffer, "folded: {json}");
}

fn json_list(values: &[String]) -> String {
    let mut sorted = values.to_vec();
    sorted.sort();
    serde_json::to_string(&sorted).expect("strings always serialize as JSON")
}

fn sanitize_scalar(value: &str) -> String {
    let mut sanitized = value.replace(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}'], "");
    if sanitized.starts_with("=====") {
        sanitized.insert(0, ' ');
    }
    sanitized
}

fn escape_archive_body(body: &str) -> String {
    body.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|line| {
            let stripped = line.trim_start_matches('\\').trim_end();
            if RESERVED_MARKERS.contains(&stripped) {
                format!("\\{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(clippy::too_many_arguments)]
fn write_archive_index(
    buffer: &mut String,
    rows: &[(usize, usize, &DocMeta, Option<&ArchiveDocAnnotations>)],
    parsed_fetched: &[(DateTime<Utc>, String)],
    window: ArchiveWindow,
    window_count: usize,
    unexported_by_priority: [usize; 6],
    unexported_folded: Option<[usize; 2]>,
) {
    use std::fmt::Write;
    let fetched_from = parsed_fetched
        .iter()
        .min_by_key(|(date, _)| *date)
        .map(|(_, original)| original.as_str())
        .unwrap_or("-");
    let fetched_to = parsed_fetched
        .iter()
        .max_by_key(|(date, _)| *date)
        .map(|(_, original)| original.as_str())
        .unwrap_or("-");
    buffer.push_str(ARCHIVE_INDEX_MARKER);
    buffer.push_str("\nexport_schema: 2\n");
    let _ = writeln!(buffer, "doc_count: {}", rows.len());
    let _ = writeln!(buffer, "fetched_from: {fetched_from}");
    let _ = writeln!(buffer, "fetched_to: {fetched_to}");
    if window.since_utc().is_some() {
        let _ = writeln!(buffer, "window_count: {window_count}");
        let [priority_5, priority_4, priority_3, priority_2, priority_1, unavailable] =
            unexported_by_priority;
        let _ = writeln!(
            buffer,
            "unexported_by_priority: {{\"5\":{priority_5},\"4\":{priority_4},\"3\":{priority_3},\"2\":{priority_2},\"1\":{priority_1},\"unavailable\":{unavailable}}}"
        );
        if let Some([same_event, identical_content]) = unexported_folded {
            let _ = writeln!(buffer, "unexported_folded: {{\"same_event\":{same_event},\"identical_content\":{identical_content}}}");
        }
    }
    if let Some(since) = window.since_utc() {
        let _ = writeln!(
            buffer,
            "window_since_utc: {}",
            format_archive_timestamp(since)
        );
    }
    let _ = writeln!(
        buffer,
        "window_until_utc: {}",
        format_archive_timestamp(window.until_utc())
    );
    buffer.push_str("doc | line | fetched_utc | priority | signal_key | title\n");
    for (doc, line, meta, annotation) in rows {
        let priority = annotation
            .and_then(|annotation| annotation.priority)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string());
        let signal_key = annotation
            .and_then(|annotation| annotation.signal_key.as_deref())
            .map(sanitize_scalar)
            .unwrap_or_else(|| "-".to_string());
        let title = sanitize_scalar(&meta.title).replace('|', "/");
        let fetched_utc = sanitize_scalar(&meta.fetched_utc).replace('|', "/");
        let _ = writeln!(
            buffer,
            "{doc} | {line} | {fetched_utc} | {priority} | {signal_key} | {title}"
        );
    }
    buffer.push_str(INDEX_END_MARKER);
    buffer.push('\n');
}

/// Writes the documents and the index, and adds up the tokens of the articles.
pub(super) fn render_archive(
    selected: &SelectedDocuments<'_>,
    window: ArchiveWindow,
    use_summaries: bool,
    summaries: &HashMap<String, String>,
    annotations: &HashMap<String, ArchiveDocAnnotations>,
    shows_folds: bool,
) -> (String, u64) {
    let SelectedDocuments {
        docs,
        document_folds,
        window_titles,
        window_count,
        unexported_folded,
        unexported_by_priority,
        ..
    } = selected;
    let mut buffer = String::new();
    let mut index_rows = Vec::new();
    let mut parsed_fetched = Vec::new();
    let mut total_tokens: u64 = 0;
    let mut lines_written = 0usize;
    for (position, doc) in docs.iter().enumerate() {
        if let Some(t) = doc.token_count {
            total_tokens += t as u64;
        }
        let line = lines_written + 1;
        let block_start = buffer.len();
        buffer.push_str(DOC_START_MARKER);
        buffer.push('\n');
        let normalized = archive_url_key(&doc.url);
        let annotation = annotations.get(&normalized);
        let (content_label, body) = if !use_summaries {
            ("full", doc.body.trim_end().to_string())
        } else if let Some(summary_body) = summaries.get(&normalized) {
            ("summary", summary_body.trim_end().to_string())
        } else {
            let full_body = doc.body.trim_end();
            let truncated = truncate_to_char_boundary(full_body, MAX_FALLBACK_BODY_CHARS);
            let content_label = if full_body.chars().count() > MAX_FALLBACK_BODY_CHARS {
                "full-truncated"
            } else {
                "full"
            };
            (content_label, truncated.to_string())
        };
        write_archive_header(&mut buffer, doc, position + 1, content_label, annotation);
        if shows_folds {
            write_folded_header(&mut buffer, &document_folds[position], window_titles);
        }
        buffer.push('\n');
        buffer.push_str(&escape_archive_body(&body));
        buffer.push('\n');
        buffer.push_str(DOC_END_MARKER);
        buffer.push_str("\n\n");
        lines_written += buffer[block_start..]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count();
        if let Ok(parsed) = DateTime::parse_from_rfc3339(&doc.fetched_utc) {
            parsed_fetched.push((parsed.with_timezone(&Utc), doc.fetched_utc.clone()));
        }
        index_rows.push((position + 1, line, doc, annotation));
    }
    write_archive_index(
        &mut buffer,
        &index_rows,
        &parsed_fetched,
        window,
        *window_count,
        *unexported_by_priority,
        shows_folds.then_some(*unexported_folded),
    );
    (buffer, total_tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_title_sanitizes_every_scalar_separator_before_json_encoding() {
        // LF cannot reach a parsed title through the line-based frontmatter reader.
        let member = ArchiveFoldedArticle {
            url: "https://example.com/member".into(),
            reason: ArchiveFoldReason::SameEvent,
            signal_key: None,
        };
        let titles = [(
            archive_url_key(&member.url),
            "=====start\rcr\nlf\u{0085}nel\u{2028}ls\u{2029}ps,\"".into(),
        )]
        .into_iter()
        .collect();
        let mut buffer = String::new();
        write_folded_header(&mut buffer, &[&member], &titles);
        assert_eq!(buffer.lines().count(), 1);
        let json: serde_json::Value =
            serde_json::from_str(buffer.trim_end().strip_prefix("folded: ").unwrap()).unwrap();
        assert_eq!(json[0]["title"], " =====startcrlfnellsps,\"");
    }
}
