//! Building an archive in memory, and publishing it when the caller says so.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_logging::{engine_info, engine_warn};

use super::articles::{ordered_archive_window_paths, read_morning_article, DocMeta};
use super::render::render_archive;
use super::selection::select_documents;
use super::window::{ArchiveWindow, MorningMembership};
use super::{
    is_safe_archive_basename, ArchiveDocAnnotations, ArchiveFoldReport, ArchiveReadProgress,
    ArchiveTarget, ExportError, ExportSummary,
};
use crate::archive_url_key;
use crate::briefing::ArchiveReadHints;
use crate::corpus_manifest::write_corpus_manifest;
use crate::persist::ensure_output_dir;

/// A rendered archive whose target is untouched until the supplied writer publishes it.
pub struct PreparedArchive {
    trace: ExportTrace,
    summary: ExportSummary,
    markdown: String,
}

impl PreparedArchive {
    pub fn summary(&self) -> &ExportSummary {
        &self.summary
    }

    pub fn publish<T, E>(
        mut self,
        write: impl FnOnce(&Path, &str) -> Result<T, E>,
    ) -> Result<(ExportSummary, T), E> {
        self.trace.completed = false;
        self.trace.phase("write-archive");
        engine_info!(
            "[archive-export] bytes={} path={}",
            self.markdown.len(),
            self.trace.path.display()
        );
        let publication = write(&self.trace.path, &self.markdown)?;
        self.trace.completed = true;
        engine_info!(
            "[archive-export] completed docs={} bytes={} path={} elapsed_ms={}",
            self.summary.doc_count,
            self.markdown.len(),
            self.trace.path.display(),
            self.trace.started.elapsed().as_millis()
        );
        Ok((self.summary, publication))
    }
}

/// Records the last reached boundary even when an export returns early or unwinds.
struct ExportTrace {
    path: PathBuf,
    started: Instant,
    phase: &'static str,
    last_file: Option<PathBuf>,
    completed: bool,
}

impl ExportTrace {
    fn phase(&mut self, phase: &'static str) {
        self.phase = phase;
        self.last_file = None;
        engine_info!(
            "[archive-export] phase={} path={} elapsed_ms={}",
            phase,
            self.path.display(),
            self.started.elapsed().as_millis()
        );
    }
}

impl Drop for ExportTrace {
    fn drop(&mut self) {
        if !self.completed {
            engine_warn!(
                "[archive-export] interrupted phase={} path={} last_file={:?} panicking={} elapsed_ms={}",
                self.phase,
                self.path.display(),
                self.last_file,
                std::thread::panicking(),
                self.started.elapsed().as_millis()
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_with_reader(
    output_dir: &Path,
    target: ArchiveTarget<'_>,
    ordered_urls: &[String],
    window: ArchiveWindow,
    membership: &MorningMembership,
    use_summaries: bool,
    summaries: &HashMap<String, String>,
    annotations: &HashMap<String, ArchiveDocAnnotations>,
    priority_snapshot: &HashMap<String, u8>,
    folds: Option<&ArchiveFoldReport>,
    hints: Option<&ArchiveReadHints>,
    on_progress: &mut dyn FnMut(ArchiveReadProgress),
    mut read: impl FnMut(&Path, &Path) -> Result<Option<(String, DocMeta)>, ExportError>,
    mut wait: impl FnMut(Duration),
) -> Result<PreparedArchive, ExportError> {
    let path = match target {
        ArchiveTarget::InOutput { basename } if is_safe_archive_basename(basename) => {
            output_dir.join(basename)
        }
        ArchiveTarget::InOutput { basename } => {
            return Err(ExportError::InvalidBasename(basename.to_owned()));
        }
        ArchiveTarget::External { path } => path.to_path_buf(),
    };
    let since_utc = window.since_utc();
    let mut trace = ExportTrace {
        path,
        started: Instant::now(),
        phase: "prepare-directory",
        last_file: None,
        completed: false,
    };
    trace.phase("prepare-directory");
    ensure_output_dir(output_dir)?;
    trace.phase("write-manifest");
    write_corpus_manifest(output_dir)?;
    trace.phase("collect-files");
    let entries = ordered_archive_window_paths(output_dir, &trace.path)?;
    let file_count = entries.len();
    engine_info!(
        "[archive-export] files={} path={}",
        file_count,
        trace.path.display()
    );

    trace.phase("read-articles");
    let mut docs_by_url: HashMap<String, DocMeta> = HashMap::new();
    let mut files_read = 0;
    let mut report_progress = |files_checked| {
        on_progress(ArchiveReadProgress {
            files_checked,
            files_total: file_count,
        })
    };
    report_progress(0);
    let cutoff_with_hints = since_utc
        .and_then(|since| membership.read_since(since))
        .zip(hints);
    for (index, path) in entries.into_iter().enumerate() {
        trace.last_file = Some(path.clone());
        if index % 1_000 == 0 {
            engine_info!(
                "[archive-export] phase=read-articles scanned={} total={} current_file={} path={} elapsed_ms={}",
                index, file_count, path.display(), trace.path.display(), trace.started.elapsed().as_millis()
            );
        }
        let skip_read = cutoff_with_hints.is_some_and(|(since, hints)| {
            path.parent() == Some(output_dir) && hints.proves_before(&path, since)
        });
        if !skip_read {
            files_read += 1;
            let document = match target {
                ArchiveTarget::InOutput { .. } => read(output_dir, &path)?,
                ArchiveTarget::External { path: target } => {
                    read_morning_article(&path, target, || read(output_dir, &path), &mut wait)?
                }
            };
            if let Some((_, meta)) = document {
                if membership.contains(window, &meta.url, Some(&meta.fetched_utc)) {
                    let normalized = archive_url_key(&meta.url);
                    docs_by_url.entry(normalized).or_insert(meta);
                }
            }
        }
        report_progress(index + 1);
    }

    trace.phase("select-documents");
    let selected = select_documents(
        docs_by_url,
        ordered_urls,
        membership,
        priority_snapshot,
        folds,
        since_utc.is_some(),
    );

    engine_info!(
        "[archive-export] selected={} requested={} window_count={} summaries={} path={}",
        selected.docs.len(),
        ordered_urls.len(),
        selected.window_count,
        summaries.len(),
        trace.path.display()
    );
    trace.phase("render-documents");
    let (markdown, total_tokens) = render_archive(
        &selected,
        window,
        use_summaries,
        summaries,
        annotations,
        folds.is_some(),
    );

    let summary = ExportSummary {
        doc_count: selected.docs.len(),
        unavailable: selected.unavailable,
        files_read,
        total_tokens,
        output_path: trace.path.clone(),
        window_count: since_utc.is_some().then_some(selected.window_count),
        unexported_by_priority: since_utc
            .is_some()
            .then_some(selected.unexported_by_priority),
        unexported_folded: (since_utc.is_some() && folds.is_some())
            .then_some(selected.unexported_folded),
    };
    // Preparation can end successfully without a subsequent publication.
    trace.completed = true;
    Ok(PreparedArchive {
        trace,
        summary,
        markdown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::ErrorKind;

    use super::super::articles::read_archive_window_doc;

    const URL: &str = "https://example.com/article";

    fn prepare_after_read_errors(
        target: ArchiveTarget<'_>,
        errors: &[ErrorKind],
    ) -> (Result<PreparedArchive, ExportError>, usize, Vec<Duration>) {
        let dir = tempfile::tempdir().unwrap();
        let article = dir.path().join("article.md");
        fs::write(
            &article,
            format!("---\nurl: \"{URL}\"\ntitle: \"Article\"\nfetched_utc: \"2026-01-01T00:00:00Z\"\n---\n\nBody\n"),
        ).unwrap();
        let mut reads = 0;
        let mut delays = Vec::new();
        let result = prepare_with_reader(
            dir.path(),
            target,
            &[URL.into()],
            ArchiveWindow::from_submission(None, "2026-02-01T00:00:00Z".parse().unwrap()),
            &MorningMembership::default(),
            false,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            None,
            None,
            &mut |_| {},
            |output, path| {
                assert_eq!(path, article);
                reads += 1;
                if let Some(&kind) = errors.get(reads - 1) {
                    return Err(std::io::Error::from(kind).into());
                }
                read_archive_window_doc(output, path)
            },
            |delay| delays.push(delay),
        );
        (result, reads, delays)
    }

    fn morning_target() -> ArchiveTarget<'static> {
        ArchiveTarget::External {
            path: Path::new("morning.md"),
        }
    }

    #[test]
    fn persistent_read_error_fails_morning_preparation() {
        let (result, reads, delays) = prepare_after_read_errors(
            morning_target(),
            &[
                ErrorKind::PermissionDenied,
                ErrorKind::Interrupted,
                ErrorKind::TimedOut,
            ],
        );
        assert!(
            matches!(result, Err(ExportError::Io(error)) if error.kind() == ErrorKind::TimedOut),
            "the last read error must fail preparation instead of recording an omission"
        );
        assert_eq!(reads, 3);
        assert_eq!(delays, [Duration::from_millis(250), Duration::from_secs(1)]);
    }

    #[test]
    fn morning_preparation_includes_article_on_second_read() {
        let (result, reads, delays) =
            prepare_after_read_errors(morning_target(), &[ErrorKind::PermissionDenied]);
        let prepared = result.unwrap();
        assert_eq!(prepared.summary().doc_count, 1);
        assert!(prepared.summary().unavailable.is_empty());
        assert_eq!(reads, 2);
        assert_eq!(delays, [Duration::from_millis(250)]);
    }

    #[test]
    fn morning_article_missing_after_listing_is_unavailable() {
        let (result, reads, delays) =
            prepare_after_read_errors(morning_target(), &[ErrorKind::NotFound]);
        let prepared = result.unwrap();
        assert_eq!(prepared.summary().doc_count, 0);
        assert_eq!(prepared.summary().unavailable, [URL]);
        assert_eq!(reads, 1);
        assert!(delays.is_empty());
    }

    #[test]
    fn desktop_unreadable_article_fails_immediately() {
        for kind in [
            ErrorKind::InvalidData,
            ErrorKind::NotFound,
            ErrorKind::PermissionDenied,
        ] {
            let (result, reads, delays) = prepare_after_read_errors(
                ArchiveTarget::InOutput {
                    basename: "archive.md",
                },
                &[kind],
            );
            assert!(matches!(result, Err(ExportError::Io(error)) if error.kind() == kind));
            assert_eq!(reads, 1);
            assert!(delays.is_empty());
        }
    }
}
