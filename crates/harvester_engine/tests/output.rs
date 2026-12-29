//! Tests of the article files and archives written to disk, by topic.
//! The export helpers several topics share are here.

use harvester_engine::{archive_url_key, build_triage_archive, ArchiveFoldReport, ExportSummary};

#[path = "output/article_files.rs"]
mod article_files;
#[path = "output/folding.rs"]
mod folding;
#[path = "output/golden_formats.rs"]
mod golden_formats;
#[path = "output/headers_and_index.rs"]
mod headers_and_index;
#[path = "output/selection.rs"]
mod selection;
#[path = "output/summaries.rs"]
mod summaries;

fn fixture_window(since: Option<chrono::DateTime<chrono::Utc>>) -> harvester_engine::ArchiveWindow {
    harvester_engine::ArchiveWindow::from_submission(since, "2026-12-01T00:00:00Z".parse().unwrap())
}

fn utc(text: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

/// Exports whole articles with no start date and no scoring details.
fn export_full_text(
    dir: &std::path::Path,
    filename: &str,
    urls: &[String],
    folds: Option<&ArchiveFoldReport>,
) -> ExportSummary {
    build_triage_archive(
        dir,
        filename,
        urls,
        fixture_window(None),
        false,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        folds,
    )
    .unwrap()
}

/// Exports summaries where there are any, with no start date and no scoring details.
fn export_summaries(
    dir: &std::path::Path,
    filename: &str,
    urls: &[String],
    summaries: &std::collections::HashMap<String, String>,
) -> ExportSummary {
    build_triage_archive(
        dir,
        filename,
        urls,
        fixture_window(None),
        true,
        summaries,
        &Default::default(),
        &Default::default(),
        None,
    )
    .unwrap()
}

fn write_article(
    dir: &std::path::Path,
    filename: &str,
    url: &str,
    title: &str,
    fetched_utc: &str,
    body: &str,
) {
    let document = format!(
        "---\nurl: {url:?}\ntitle: {title:?}\ntoken_count: 2\nfetched_utc: {fetched_utc:?}\nencoding: \"UTF-8\"\n---\n\n{body}\n"
    );
    std::fs::write(dir.join(filename), document).unwrap();
}
