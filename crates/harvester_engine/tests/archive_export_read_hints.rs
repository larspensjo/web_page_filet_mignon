//! Archive export read hints (Follow-up, 2026-11-26).
//!
//! The export may skip reading a root article only when the startup scan index
//! proves the file is unchanged since the scan and dated before the checkpoint.
//! Every other file is read exactly as before. The hinted export must produce a
//! byte-identical archive to the full read, including files added, changed and
//! deleted after the scan.
use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use chrono::{DateTime, Utc};
use harvester_engine::llm::PromptRegistry;
use harvester_engine::{
    build_markdown_document, build_triage_archive_with, ArchiveReadProgress, CorpusScanIndex,
    ExportSummary, WhitespaceTokenCounter,
};
use tempfile::tempdir;

const SINCE: &str = "2026-11-01T00:00:00Z";

fn date(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&Utc)
}

fn article(dir: &Path, filename: &str, url: &str, fetched: &str) {
    let (_, text) = build_markdown_document(
        url,
        Some(filename),
        "utf-8",
        fetched,
        "A clean article body with a few useful facts for the export.",
        &WhitespaceTokenCounter,
    );
    fs::write(dir.join(filename), text).unwrap();
}

fn bump_mtime(path: &Path) {
    let later = SystemTime::now() + Duration::from_secs(3_600);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(later)
        .unwrap();
}

struct Fixture {
    _tmp: tempfile::TempDir,
    window_urls: Vec<String>,
}

impl Fixture {
    fn dir(&self) -> &Path {
        self._tmp.path()
    }
}

/// 60 old and 8 new articles, a malformed date, an archive artifact and a
/// non-article Markdown file; the scan index is populated before the
/// after-scan edits are made.
fn fixture_with_scanned_index(index: &mut CorpusScanIndex) -> Fixture {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    for i in 0..60 {
        article(
            dir,
            &format!("old-{i:03}.md"),
            &format!("https://example.com/old/{i}"),
            &format!("2026-10-{:02}T08:00:00Z", (i % 28) + 1),
        );
    }
    let mut window_urls = Vec::new();
    for i in 0..8 {
        let url = format!("https://example.com/new/{i}");
        article(
            dir,
            &format!("new-{i:03}.md"),
            &url,
            &format!("2026-11-{:02}T08:00:00Z", i + 2),
        );
        window_urls.push(url);
    }
    article(
        dir,
        "bad-date.md",
        "https://example.com/bad-date",
        "malformed",
    );
    window_urls.push("https://example.com/bad-date".into());
    fs::write(
        dir.join("renamed-export.md"),
        "===== ARCHIVE INDEX =====\ndoc_count: 0\n",
    )
    .unwrap();
    fs::write(dir.join("notes.md"), "no frontmatter here\n").unwrap();

    let registry = PromptRegistry::with_defaults();
    index
        .load_url_delta(dir, 20_000, &registry, &window_urls, None, &[], |_| {})
        .unwrap();

    // After the scan: one file added inside the window.
    article(
        dir,
        "late.md",
        "https://example.com/late",
        "2026-11-20T08:00:00Z",
    );
    window_urls.push("https://example.com/late".into());
    // One old file rewritten into the window. The date has the same length, so
    // only the modification time tells the scan index that it changed.
    article(
        dir,
        "old-005.md",
        "https://example.com/old/5",
        "2026-11-06T08:00:00Z",
    );
    bump_mtime(&dir.join("old-005.md"));
    window_urls.push("https://example.com/old/5".into());
    // One window file deleted after the scan.
    fs::remove_file(dir.join("new-003.md")).unwrap();

    Fixture {
        _tmp: tmp,
        window_urls,
    }
}

fn export(
    dir: &Path,
    urls: &[String],
    since: Option<DateTime<Utc>>,
    index: Option<&CorpusScanIndex>,
    progress: &mut Vec<ArchiveReadProgress>,
) -> (ExportSummary, Vec<u8>) {
    let hints = index.map(CorpusScanIndex::archive_read_hints);
    let summary = build_triage_archive_with(
        dir,
        harvester_engine::ArchiveTarget::InOutput {
            basename: "archive.md",
        },
        urls,
        harvester_engine::ArchiveWindow::from_submission(
            since,
            "2026-12-01T00:00:00Z".parse().unwrap(),
        ),
        false,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        None,
        hints.as_ref(),
        &mut |p| progress.push(p),
    )
    .unwrap();
    let bytes = fs::read(&summary.output_path).unwrap();
    (summary, bytes)
}

#[test]
fn hinted_export_is_byte_identical_to_the_full_read_after_adds_changes_and_deletes() {
    let mut index = CorpusScanIndex::default();
    let fixture = fixture_with_scanned_index(&mut index);
    let since = Some(date(SINCE));

    let (full, full_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        None,
        &mut Vec::new(),
    );
    let (hinted, hinted_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        Some(&index),
        &mut Vec::new(),
    );

    assert_eq!(hinted_bytes, full_bytes);
    assert_eq!(hinted.doc_count, full.doc_count);
    assert_eq!(hinted.window_count, full.window_count);
    assert_eq!(hinted.unexported_by_priority, full.unexported_by_priority);
    // The changed and the added file both made it into the archive.
    let text = String::from_utf8_lossy(&hinted_bytes);
    assert!(text.contains("https://example.com/old/5"));
    assert!(text.contains("https://example.com/late"));
}

#[test]
fn hinted_export_reads_a_file_with_changed_length_and_unchanged_mtime() {
    let mut index = CorpusScanIndex::default();
    let mut fixture = fixture_with_scanned_index(&mut index);
    let path = fixture.dir().join("old-006.md");
    let original = fs::metadata(&path).unwrap();
    let modified = original.modified().unwrap();
    let updated = fs::read_to_string(&path)
        .unwrap()
        .replace("2026-10-07T08:00:00Z", "2026-11-07T08:00:00Z");
    fs::write(&path, format!("{updated}\nAn additional detail.\n")).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let rewritten = fs::metadata(path).unwrap();
    assert_eq!(rewritten.modified().unwrap(), modified);
    assert_ne!(rewritten.len(), original.len());

    let changed_url = "https://example.com/old/6";
    fixture.window_urls.push(changed_url.into());
    let dir = fixture.dir();
    let urls = &fixture.window_urls;
    let since = Some(date(SINCE));
    let (full, full_bytes) = export(dir, urls, since, None, &mut Vec::new());
    let (hinted, hinted_bytes) = export(dir, urls, since, Some(&index), &mut Vec::new());

    assert!(str::from_utf8(&hinted_bytes).unwrap().contains(changed_url));
    assert_eq!(hinted_bytes, full_bytes);
    assert_eq!(hinted.files_read, 13);
    assert_eq!(full.files_read, 71);
}

#[test]
fn hinted_export_reads_only_files_the_index_cannot_rule_out() {
    let mut index = CorpusScanIndex::default();
    let fixture = fixture_with_scanned_index(&mut index);
    let since = Some(date(SINCE));

    let (full, _) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        None,
        &mut Vec::new(),
    );
    let (hinted, _) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        Some(&index),
        &mut Vec::new(),
    );

    // Root listing: 60 old + 7 remaining new + bad-date + renamed-export.md + notes.md + late.md.
    assert_eq!(full.files_read, 71);
    // Read: 7 new, late.md (unknown to the index), old-005.md (changed),
    // bad-date.md (no parseable date), renamed-export.md and notes.md (not articles).
    assert_eq!(hinted.files_read, 12);
}

#[test]
fn without_a_checkpoint_every_file_is_read_even_with_hints() {
    let mut index = CorpusScanIndex::default();
    let fixture = fixture_with_scanned_index(&mut index);
    let (full, full_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        None,
        None,
        &mut Vec::new(),
    );
    let (hinted, hinted_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        None,
        Some(&index),
        &mut Vec::new(),
    );
    assert_eq!(hinted.files_read, full.files_read);
    assert_eq!(hinted_bytes, full_bytes);
}

#[test]
fn an_empty_index_falls_back_to_the_full_read() {
    let mut scanned = CorpusScanIndex::default();
    let fixture = fixture_with_scanned_index(&mut scanned);
    let empty = CorpusScanIndex::default();
    let since = Some(date(SINCE));
    let (full, full_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        None,
        &mut Vec::new(),
    );
    let (hinted, hinted_bytes) = export(
        fixture.dir(),
        &fixture.window_urls,
        since,
        Some(&empty),
        &mut Vec::new(),
    );
    assert_eq!(hinted.files_read, full.files_read);
    assert_eq!(hinted_bytes, full_bytes);
}

#[test]
fn progress_is_monotonic_and_ends_at_the_listed_total() {
    let mut index = CorpusScanIndex::default();
    let fixture = fixture_with_scanned_index(&mut index);
    let mut progress = Vec::new();
    export(
        fixture.dir(),
        &fixture.window_urls,
        Some(date(SINCE)),
        Some(&index),
        &mut progress,
    );
    assert!(!progress.is_empty());
    assert!(progress
        .windows(2)
        .all(|pair| pair[0].files_checked <= pair[1].files_checked));
    let last = progress.last().unwrap();
    assert_eq!(last.files_total, 71);
    assert_eq!(last.files_checked, last.files_total);
    assert!(progress.iter().all(|p| p.files_total == 71));
}

const CARRIED: &str = "https://example.com/carried";
const OLD: &str = "2026-10-25T09:00:00Z";
fn morning_membership() -> harvester_engine::MorningMembership {
    harvester_engine::MorningMembership {
        carried: [(CARRIED.to_owned(), Some(date(OLD)))].into(),
        ..Default::default()
    }
}

fn morning_articles(dir: &Path) -> Vec<String> {
    let mut urls = Vec::new();
    for (name, url, fetched) in [
        ("carried.md", CARRIED, OLD),
        ("old.md", "https://example.com/other", OLD),
        ("new.md", "https://example.com/new", SINCE),
    ] {
        article(dir, name, url, fetched);
        urls.push(url.to_owned());
    }
    urls
}

#[test]
fn carried_membership_spans_every_layer() {
    let dir = tempdir().unwrap();
    let urls = morning_articles(dir.path());
    let mut index = CorpusScanIndex::default();
    let registry = PromptRegistry::with_defaults();
    let entries: Vec<_> = urls
        .iter()
        .cloned()
        .map(harvester_engine::TriageLoadEntry::Url)
        .collect();
    let mut held = Vec::new();
    for wave in 1..=2 {
        let (delta, _) = index
            .load_delta(
                dir.path(),
                20000,
                &registry,
                &entries,
                Some(date(SINCE)),
                &morning_membership(),
                &held,
                Some(wave),
                |_| {},
            )
            .unwrap();
        let members: Vec<_> = delta.members.iter().map(|a| a.url.as_str()).collect();
        assert_eq!(members, [CARRIED, "https://example.com/new"], "load {wave}");
        held = delta
            .members
            .into_iter()
            .map(|a| harvester_engine::HeldArticle {
                url: a.url,
                content_hash: a.content_hash,
                preparation_budget: delta.preparation_budget,
            })
            .collect();
    }
    let (without_jobs, _) = index
        .load_delta(
            dir.path(),
            20000,
            &registry,
            &[],
            Some(date(SINCE)),
            &morning_membership(),
            &held,
            Some(3),
            |_| {},
        )
        .unwrap();
    assert_eq!(without_jobs.members.len(), 1);
    assert_eq!(without_jobs.members[0].url, CARRIED);
}

#[test]
fn export_includes_a_carried_article_before_the_window() {
    let dir = tempdir().unwrap();
    let urls = morning_articles(dir.path());
    let mut index = CorpusScanIndex::default();
    index
        .load_url_delta(
            dir.path(),
            20000,
            &PromptRegistry::with_defaults(),
            &urls,
            None,
            &[],
            |_| {},
        )
        .unwrap();
    let target = dir.path().join("archive.md");
    let archive = harvester_engine::prepare_triage_archive_with(
        dir.path(),
        harvester_engine::ArchiveTarget::External { path: &target },
        &urls[..2],
        harvester_engine::ArchiveWindow::from_submission(
            Some(date(SINCE)),
            date("2026-11-02T00:00:00Z"),
        ),
        &morning_membership(),
        false,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        None,
        Some(&index.archive_read_hints()),
        &mut |_| {},
    )
    .unwrap();
    let (summary, text) = archive
        .publish(|_, text| Ok::<_, ()>(text.to_owned()))
        .unwrap();
    assert!(text.contains(CARRIED), "carried document missing");
    assert!(!text.contains(&urls[1]));
    assert_eq!(summary.doc_count, 1);
    assert_eq!(summary.window_count, Some(2));
    assert_eq!(
        summary.window_count.unwrap(),
        summary.doc_count
            + summary
                .unexported_by_priority
                .unwrap()
                .iter()
                .sum::<usize>()
    );
}

#[test]
fn promotion_cannot_mark_a_missing_carry_as_published() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("archive.md");
    let other = "https://example.com/other";
    article(dir.path(), "other.md", other, SINCE);
    for (representative, member, count) in [
        (CARRIED, other, 1),
        ("https://example.com/lost", CARRIED, 0),
    ] {
        let folds = [(
            representative.to_owned(),
            vec![harvester_engine::ArchiveFoldedArticle {
                url: member.to_owned(),
                reason: harvester_engine::ArchiveFoldReason::SameEvent,
                signal_key: None,
            }],
        )]
        .into();
        let archive = harvester_engine::prepare_triage_archive_with(
            dir.path(),
            harvester_engine::ArchiveTarget::External { path: &target },
            &[representative.into()],
            harvester_engine::ArchiveWindow::from_submission(
                Some(date(SINCE)),
                date("2026-11-02T00:00:00Z"),
            ),
            &morning_membership(),
            false,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Some(&folds),
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(archive.summary().doc_count, count);
        assert!(archive
            .summary()
            .unavailable
            .iter()
            .any(|url| url == CARRIED));
    }
}
