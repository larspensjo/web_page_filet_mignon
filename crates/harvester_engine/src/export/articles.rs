//! Finding and reading the saved articles an archive can contain.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use engine_logging::engine_warn;

use super::render::{ARCHIVE_INDEX_MARKER, DOC_START_MARKER};
use super::ExportError;
use crate::frontmatter::{parse_frontmatter, strip_frontmatter};

#[derive(Debug, Default)]
pub(crate) struct DocMeta {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) fetched_utc: String,
    pub(super) token_count: Option<u32>,
    pub(super) body: String,
    pub(super) filename: String,
}

/// Shared artifact exclusions and stable filename precedence for archive readers.
/// Only names are checked here; `read_archive_window_doc` skips exports found by content,
/// so each article is read once per scan.
pub(crate) fn ordered_archive_window_paths(
    output_dir: &Path,
    target_path: &Path,
) -> Result<Vec<PathBuf>, ExportError> {
    let mut entries = collect_archive_md_files(output_dir)?;
    entries.retain(|path| path != target_path && !is_named_archive_artifact(path, output_dir));
    entries.sort_by_key(|path| path.file_name().map(|name| name.to_os_string()));
    Ok(entries)
}

fn collect_archive_md_files(output_dir: &Path) -> Result<Vec<PathBuf>, ExportError> {
    let mut entries = collect_md_files(output_dir)?;
    let linked_dir = output_dir.join("linked");
    if linked_dir.exists() {
        entries.extend(collect_md_files(&linked_dir)?);
    }
    Ok(entries)
}

fn is_named_archive_artifact(path: &Path, output_dir: &Path) -> bool {
    if path.parent() != Some(output_dir) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name == "archive.md" || (name.starts_with("archive-") && name.ends_with(".md"))
}

/// A renamed export in the output root is recognised by its leading archive marker.
fn is_archive_content(path: &Path, output_dir: &Path, bytes: &[u8]) -> bool {
    path.parent() == Some(output_dir)
        && (bytes.starts_with(DOC_START_MARKER.as_bytes())
            || bytes.starts_with(ARCHIVE_INDEX_MARKER.as_bytes()))
}

fn collect_md_files(dir: &Path) -> Result<Vec<PathBuf>, ExportError> {
    let mut entries = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false)
                && entry.path().extension().and_then(|s| s.to_str()) == Some("md")
            {
                entries.push(entry.path());
            }
        }
    }
    Ok(entries)
}

pub(super) fn read_morning_article(
    path: &Path,
    target: &Path,
    mut read: impl FnMut() -> Result<Option<(String, DocMeta)>, ExportError>,
    wait: &mut impl FnMut(Duration),
) -> Result<Option<(String, DocMeta)>, ExportError> {
    use std::io::ErrorKind;

    // Only a missing or malformed file justifies a durable omission. A lock
    // must leave the window open for the next run if these retries fail.
    let mut delays = [Duration::from_millis(250), Duration::from_secs(1)].into_iter();
    let mut attempt = 0;
    loop {
        attempt += 1;
        let error = match read() {
            Err(ExportError::Io(error)) => error,
            result => return result,
        };
        if matches!(error.kind(), ErrorKind::InvalidData | ErrorKind::NotFound) {
            engine_warn!(
                "[archive-export] skipping unreadable article path={} target={} reason={error}",
                path.display(),
                target.display()
            );
            return Ok(None);
        }
        engine_warn!(
            "[archive-export] read failed path={} target={} attempt={attempt} error={error}",
            path.display(),
            target.display()
        );
        let Some(delay) = delays.next() else {
            return Err(error.into());
        };
        wait(delay);
    }
}

/// Shared archive population: unreadable article metadata is logged and excluded;
/// archive exports are skipped silently.
pub(crate) fn read_archive_window_doc(
    output_dir: &Path,
    path: &Path,
) -> Result<Option<(String, DocMeta)>, ExportError> {
    let relative = path
        .strip_prefix(output_dir)
        .unwrap_or(path)
        .to_string_lossy();
    let bytes = fs::read(path)?;
    if is_archive_content(path, output_dir, &bytes) {
        return Ok(None);
    }
    let content = String::from_utf8(bytes)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    match parse_doc(&content, &relative) {
        Ok(meta) => Ok(Some((content, meta))),
        Err(error) => {
            engine_warn!(
                "[archive-window] skipping article path={} reason={}",
                path.display(),
                error
            );
            Ok(None)
        }
    }
}

fn parse_doc(content: &str, filename: &str) -> Result<DocMeta, ExportError> {
    let fields = parse_frontmatter(content)
        .ok_or_else(|| ExportError::MissingFrontmatter(filename.to_string()))?;
    let url = fields.url.clone().unwrap_or_default();
    let title = fields.title.clone().unwrap_or_default();
    let fetched = fields.fetched_utc.clone().unwrap_or_default();
    if url.is_empty() || title.is_empty() || fetched.is_empty() {
        return Err(ExportError::MissingFrontmatter(filename.to_string()));
    }
    let body = strip_frontmatter(content).to_string();
    Ok(DocMeta {
        url,
        title,
        fetched_utc: fetched,
        token_count: fields.token_count,
        body,
        filename: filename.to_string(),
    })
}
