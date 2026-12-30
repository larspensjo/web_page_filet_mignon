//! Writing imported pages to the archive, and noticing duplicates.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use chrono::Utc;
use engine_logging::{engine_info, engine_warn};

use super::page_content::extract_webpage_content;
use super::scan::scan_saved_webpage_dir;
use super::{
    ImportFailure, ImportFailureStage, ImportOptions, ImportReport, ImportedArchiveRef,
    ImportedDocument,
};
use crate::content_prep::{
    derive_clean_text, BoilerplatePolicy, ContentPrepConfig, NormalizationPolicy,
};
use crate::filename::{import_filename_base, resolve_non_overwriting_filename};
use crate::frontmatter::{build_imported_markdown_document, ImportedFrontmatterFields};
use crate::persist::AtomicFileWriter;
use crate::token::WhitespaceTokenCounter;
use crate::write_corpus_manifest;

/// Import all `.htm`/`.html` files found in `dir`, persisting them to the
/// archive directory in `options`.
///
/// Returns an `ImportReport` regardless of per-file failures. A run with zero
/// persisted entries is captured via `failures`; callers decide the exit
/// classification.
pub fn import_saved_webpages(dir: &Path, options: &ImportOptions) -> ImportReport {
    let scan_result = match scan_saved_webpage_dir(dir) {
        Ok(r) => r,
        Err(e) => {
            return ImportReport {
                scanned_count: 0,
                imported_entries: Vec::new(),
                warnings: Vec::new(),
                failures: vec![ImportFailure {
                    source_path: dir.to_path_buf(),
                    stage: ImportFailureStage::FileRead,
                    reason: e,
                }],
                duplicate_url_count: 0,
                duplicate_content_count: 0,
            };
        }
    };

    engine_info!(
        "[import-saved-web] scan requested dir={} candidates={}",
        dir.display(),
        scan_result.candidates.len()
    );

    let scanned_count = scan_result.candidates.len();

    // Snapshot existing archive URLs and hashes once for duplicate detection.
    let existing_urls = load_existing_archive_urls(&options.archive_dir);
    let existing_hashes = load_existing_archive_hashes(&options.archive_dir);

    let now = Utc::now();
    let fetched_utc = now.to_rfc3339();
    let timestamp_str = format_import_timestamp(&now);

    let writer = AtomicFileWriter::new(options.archive_dir.clone());
    let token_counter = WhitespaceTokenCounter;

    let mut imported_entries: Vec<ImportedArchiveRef> = Vec::new();
    let mut all_warnings: Vec<String> = Vec::new();
    let mut failures: Vec<ImportFailure> = Vec::new();
    let mut duplicate_url_count = 0usize;
    let mut duplicate_content_count = 0usize;

    if let Err(err) = write_corpus_manifest(&options.archive_dir) {
        let reason = format!("failed to write corpus manifest: {err}");
        engine_warn!("[import-saved-web] {}", reason);
        failures.push(ImportFailure {
            source_path: options.archive_dir.clone(),
            stage: ImportFailureStage::Persistence,
            reason,
        });
    }

    // Track URLs and hashes seen within this batch.
    let mut batch_urls: HashSet<String> = HashSet::new();
    let mut batch_hashes: HashSet<String> = HashSet::new();

    for candidate in &scan_result.candidates {
        match extract_webpage_content(&candidate.source_path) {
            Err(failure) => {
                engine_warn!(
                    "[import-saved-web] failed file={} stage={:?} reason={}",
                    candidate.basename,
                    failure.stage,
                    failure.reason
                );
                failures.push(failure);
            }
            Ok((doc, mut warnings)) => {
                // Duplicate URL check.
                if existing_urls.contains(&doc.canonical_url)
                    || batch_urls.contains(&doc.canonical_url)
                {
                    let w = format!("duplicate-url url={}", doc.canonical_url);
                    engine_warn!("[import-saved-web] {}", w);
                    warnings.push(w.clone());
                    all_warnings.push(w);
                    duplicate_url_count += 1;
                }
                batch_urls.insert(doc.canonical_url.clone());

                // Duplicate content hash check.
                if existing_hashes.contains(&doc.content_hash)
                    || batch_hashes.contains(&doc.content_hash)
                {
                    let w = format!(
                        "duplicate-content hash={}",
                        doc.content_hash.get(..8).unwrap_or(&doc.content_hash)
                    );
                    engine_warn!("[import-saved-web] {}", w);
                    warnings.push(w.clone());
                    all_warnings.push(w);
                    duplicate_content_count += 1;
                }
                batch_hashes.insert(doc.content_hash.clone());

                // Build full archive markdown.
                let imported_fields = ImportedFrontmatterFields {
                    imported_utc: fetched_utc.clone(),
                    published_utc: doc.published_utc.clone(),
                    source_path_hint: Some(candidate.basename.clone()),
                };
                let (_, markdown_doc) = build_imported_markdown_document(
                    &doc.canonical_url,
                    doc.title.as_deref(),
                    &doc.encoding,
                    &fetched_utc,
                    &doc.markdown_body,
                    &imported_fields,
                    &token_counter,
                );

                // Resolve non-overwriting filename.
                let base_name =
                    import_filename_base(doc.title.as_deref(), &doc.canonical_url, &timestamp_str);
                let filename = resolve_non_overwriting_filename(&options.archive_dir, &base_name);

                // Persist.
                match writer.write(&filename, &markdown_doc) {
                    Err(e) => {
                        let reason = format!("failed to write {filename}: {e}");
                        engine_warn!(
                            "[import-saved-web] failed file={} stage=Persistence reason={}",
                            candidate.basename,
                            reason
                        );
                        failures.push(ImportFailure {
                            source_path: candidate.source_path.clone(),
                            stage: ImportFailureStage::Persistence,
                            reason,
                        });
                    }
                    Ok(persisted_path) => {
                        if let Err(err) = write_corpus_manifest(&options.archive_dir) {
                            let reason = format!("failed to write corpus manifest: {err}");
                            engine_warn!("[import-saved-web] {}", reason);
                            failures.push(ImportFailure {
                                source_path: options.archive_dir.clone(),
                                stage: ImportFailureStage::Persistence,
                                reason,
                            });
                        }
                        engine_info!(
                            "[import-saved-web] imported url={} path={}",
                            doc.canonical_url,
                            persisted_path.display()
                        );
                        imported_entries.push(ImportedArchiveRef {
                            persisted_path,
                            canonical_url: doc.canonical_url,
                            content_hash: doc.content_hash,
                            fetched_utc: fetched_utc.clone(),
                        });
                    }
                }
            }
        }
    }

    engine_info!(
        "[import-saved-web] complete imported={} failed={} duplicate_urls={} duplicate_content={}",
        imported_entries.len(),
        failures.len(),
        duplicate_url_count,
        duplicate_content_count
    );

    ImportReport {
        scanned_count,
        imported_entries,
        warnings: all_warnings,
        failures,
        duplicate_url_count,
        duplicate_content_count,
    }
}

/// Import a single saved webpage file.
/// Generates its own `fetched_utc` timestamp from the current time.
pub fn import_single_saved_webpage(
    path: &Path,
    options: &ImportOptions,
) -> Result<ImportedDocument, ImportFailure> {
    let (mut doc, _warnings) = extract_webpage_content(path)?;

    let now = Utc::now();
    doc.fetched_utc = now.to_rfc3339();

    // Persist if archive_dir is set.
    if !options.archive_dir.as_os_str().is_empty() {
        let timestamp_str = format_import_timestamp(&now);
        let base_name =
            import_filename_base(doc.title.as_deref(), &doc.canonical_url, &timestamp_str);
        let filename = resolve_non_overwriting_filename(&options.archive_dir, &base_name);
        let token_counter = WhitespaceTokenCounter;
        let imported_fields = ImportedFrontmatterFields {
            imported_utc: doc.fetched_utc.clone(),
            published_utc: doc.published_utc.clone(),
            source_path_hint: path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string),
        };
        let (_, markdown_doc) = build_imported_markdown_document(
            &doc.canonical_url,
            doc.title.as_deref(),
            &doc.encoding,
            &doc.fetched_utc,
            &doc.markdown_body,
            &imported_fields,
            &token_counter,
        );
        let writer = AtomicFileWriter::new(options.archive_dir.clone());
        writer
            .write(&filename, &markdown_doc)
            .map_err(|e| ImportFailure {
                source_path: path.to_path_buf(),
                stage: ImportFailureStage::Persistence,
                reason: format!("failed to write {filename}: {e}"),
            })?;
        write_corpus_manifest(&options.archive_dir).map_err(|e| ImportFailure {
            source_path: path.to_path_buf(),
            stage: ImportFailureStage::Persistence,
            reason: format!("failed to write corpus manifest: {e}"),
        })?;
    }

    Ok(doc)
}

/// Format an import timestamp as `YYYYMMDDTHHMMSSfffZ`.
fn format_import_timestamp(dt: &chrono::DateTime<Utc>) -> String {
    format!(
        "{}{}Z",
        dt.format("%Y%m%dT%H%M%S"),
        dt.timestamp_subsec_millis()
            .to_string()
            .chars()
            .take(3)
            .collect::<String>()
            .chars()
            .collect::<String>(),
    )
}

/// Scan the archive directory once and collect all canonical URLs.
fn load_existing_archive_urls(archive_dir: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(read_dir) = fs::read_dir(archive_dir) else {
        return set;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            != Some(true)
        {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path) {
            if let Some(fields) = crate::frontmatter::parse_frontmatter(&content) {
                if let Some(url) = fields.url.filter(|u| !u.is_empty()) {
                    set.insert(url);
                }
            }
        }
    }
    set
}

/// Scan the archive directory once and collect all content hashes.
fn load_existing_archive_hashes(archive_dir: &Path) -> HashSet<String> {
    let config = ContentPrepConfig {
        normalization: NormalizationPolicy::default(),
        boilerplate: BoilerplatePolicy::default(),
        token_counter: Arc::new(WhitespaceTokenCounter),
    };

    let mut set = HashSet::new();
    let Ok(read_dir) = fs::read_dir(archive_dir) else {
        return set;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            != Some(true)
        {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path) {
            if let Some(fields) = crate::frontmatter::parse_frontmatter(&content) {
                let url = fields.url.as_deref().unwrap_or("");
                let clean = derive_clean_text(&content, url, fields.title.as_deref(), &config);
                set.insert(clean.content_hash().to_string());
            }
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::super::page_content::MAX_FILE_BYTES;
    use super::super::test_support::{long_body, make_html_with_meta};

    #[test]
    fn oversize_file_fails_before_html_parse() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let path = dir.path().join("big.html");
        // Write a file that pretends to be > 5 MiB by creating metadata that reports size.
        // We fake this by writing exactly MAX_FILE_BYTES + 1 bytes.
        let big = vec![b'x'; (MAX_FILE_BYTES + 1) as usize];
        fs::write(&path, &big).unwrap();
        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        let result = import_single_saved_webpage(&path, &opts);
        assert!(result.is_err());
        let f = result.unwrap_err();
        assert_eq!(f.stage, ImportFailureStage::OversizeRejection);
    }

    #[test]
    fn content_shorter_than_threshold_fails() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://example.com/short"/>"#,
            "Too short.",
        );
        let path = dir.path().join("short.html");
        fs::write(&path, html.as_bytes()).unwrap();
        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        let result = import_single_saved_webpage(&path, &opts);
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().stage,
            ImportFailureStage::QualityThreshold
        );
    }

    #[test]
    fn sufficient_content_is_imported_successfully() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://example.com/article"/>
               <meta property="og:title" content="Test Article"/>"#,
            &long_body(60),
        );
        let path = dir.path().join("article.html");
        fs::write(&path, html.as_bytes()).unwrap();
        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        let doc = import_single_saved_webpage(&path, &opts).unwrap();
        assert_eq!(doc.canonical_url, "https://example.com/article");
        assert_eq!(doc.title.as_deref(), Some("Test Article"));
    }

    #[test]
    fn duplicate_url_persists_second_archive_file_without_overwrite() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://dup.example.com/article"/>
               <meta property="og:title" content="Dup Article"/>"#,
            &long_body(60),
        );
        // Write two files with same canonical URL.
        let p1 = dir.path().join("a.html");
        let p2 = dir.path().join("b.html");
        fs::write(&p1, html.as_bytes()).unwrap();
        fs::write(&p2, html.as_bytes()).unwrap();

        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        let report = import_saved_webpages(dir.path(), &opts);

        // Both should be persisted (different filenames due to collision resolution).
        assert_eq!(report.imported_entries.len(), 2);
        assert_eq!(report.duplicate_url_count, 1);

        // Both archive files must exist.
        for entry in &report.imported_entries {
            assert!(
                entry.persisted_path.exists(),
                "expected {} to exist",
                entry.persisted_path.display()
            );
        }

        // The two archive file paths must differ.
        assert_ne!(
            report.imported_entries[0].persisted_path,
            report.imported_entries[1].persisted_path
        );
    }

    #[test]
    fn imported_markdown_is_parseable_by_existing_readers() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://example.com/parseable"/>
               <meta property="og:title" content="Parseable"/>"#,
            &long_body(60),
        );
        let path = dir.path().join("parseable.html");
        fs::write(&path, html.as_bytes()).unwrap();
        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        import_single_saved_webpage(&path, &opts).unwrap();

        // Scan archive and find the imported file.
        let mut md_files: Vec<_> = fs::read_dir(archive_dir.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("md"))
                    == Some(true)
            })
            .collect();
        assert_eq!(md_files.len(), 1);
        let md_path = md_files.remove(0).path();
        let content = fs::read_to_string(&md_path).unwrap();
        let fields = crate::frontmatter::parse_frontmatter(&content).expect("frontmatter missing");
        assert_eq!(fields.url.as_deref(), Some("https://example.com/parseable"));
    }

    #[test]
    fn imported_same_url_duplicate_entries_remain_separate_files() {
        let dir = TempDir::new().unwrap();
        let archive_dir = TempDir::new().unwrap();
        let html = make_html_with_meta(
            r#"<link rel="canonical" href="https://dup2.example.com/story"/>
               <meta property="og:title" content="Dup Story"/>"#,
            &long_body(80),
        );
        let p1 = dir.path().join("x.html");
        let p2 = dir.path().join("y.html");
        fs::write(&p1, html.as_bytes()).unwrap();
        // Vary body slightly for second entry so content_hash differs.
        let html2 = make_html_with_meta(
            r#"<link rel="canonical" href="https://dup2.example.com/story"/>
               <meta property="og:title" content="Dup Story"/>"#,
            &format!("{} extra", long_body(80)),
        );
        fs::write(&p2, html2.as_bytes()).unwrap();

        let opts = ImportOptions {
            archive_dir: archive_dir.path().to_path_buf(),
        };
        let report = import_saved_webpages(dir.path(), &opts);
        assert_eq!(report.imported_entries.len(), 2);

        let paths: Vec<PathBuf> = report
            .imported_entries
            .iter()
            .map(|r| r.persisted_path.clone())
            .collect();

        assert_ne!(paths[0], paths[1]);
        for path in paths {
            let markdown = fs::read_to_string(path).unwrap();
            let fields = crate::frontmatter::parse_frontmatter(&markdown).unwrap();
            assert_eq!(
                fields.url.as_deref(),
                Some("https://dup2.example.com/story")
            );
        }
    }

    #[test]
    fn format_import_timestamp_is_reasonable() {
        let now = Utc::now();
        let ts = format_import_timestamp(&now);
        // e.g. "20260307T143022123Z"
        assert!(ts.ends_with('Z'), "must end with Z");
        assert!(ts.len() >= 16, "must have at least date+time chars");
    }
}
