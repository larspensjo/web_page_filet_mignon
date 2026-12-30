//! Exporting saved articles as one archive for AI_portfolio or for reading.

mod articles;
mod prepare;
mod render;
mod selection;
mod window;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use prepare::prepare_with_reader;

use crate::briefing::ArchiveReadHints;
use crate::persist::{AtomicFileWriter, PersistError};

pub(crate) use articles::{ordered_archive_window_paths, read_archive_window_doc};
pub use prepare::PreparedArchive;
pub(crate) use window::fetched_before_checkpoint;
pub use window::{format_archive_timestamp, ArchiveWindow, MorningMembership};

/// Maximum character count for full-article fallback bodies in summary mode.
pub const MAX_FALLBACK_BODY_CHARS: usize = 50_000;

/// Per-document judgments supplied by the reducer at archive submission time.
/// All fields are optional because scoring and triage may not have completed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveDocAnnotations {
    pub priority: Option<u8>,
    pub tags: Option<Vec<String>>,
    pub triage_model: Option<String>,
    pub signal_key: Option<String>,
    pub signal_score: Option<u8>,
    pub themes: Option<Vec<String>>,
}

/// Why an article is represented by another document in the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFoldReason {
    IdenticalContent,
    SameEvent,
}

impl ArchiveFoldReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SameEvent => "same_event",
            Self::IdenticalContent => "identical_content",
        }
    }
}

/// Members are supplied in representative election order, not header display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveFoldedArticle {
    pub url: String,
    pub reason: ArchiveFoldReason,
    pub signal_key: Option<String>,
}

/// Canonical representative URL keys mapped to their folded articles.
pub type ArchiveFoldReport = BTreeMap<String, Vec<ArchiveFoldedArticle>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub doc_count: usize,
    /// Lost selections, plus carried URLs absent even after fold promotion.
    pub unavailable: Vec<String>,
    /// Number of listed files whose contents were read, including non-articles.
    pub files_read: usize,
    pub total_tokens: u64,
    pub output_path: PathBuf,
    pub window_count: Option<usize>,
    pub unexported_by_priority: Option<[usize; 6]>,
    /// Bounded withheld URL counts in same_event, identical_content order.
    pub unexported_folded: Option<[usize; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveReadProgress {
    pub files_checked: usize,
    pub files_total: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveTarget<'a> {
    InOutput { basename: &'a str },
    External { path: &'a Path },
}

pub fn is_safe_archive_basename(name: &str) -> bool {
    !name.contains(['/', '\\', '\0'])
        && Path::new(name)
            .file_name()
            .is_some_and(|basename| basename == name)
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("persist error: {0}")]
    Persist(#[from] PersistError),
    #[error("invalid archive basename: {0}")]
    InvalidBasename(String),
    #[error("frontmatter missing required fields in file {0}")]
    MissingFrontmatter(String),
}

#[allow(clippy::too_many_arguments)]
pub fn build_triage_archive(
    output_dir: &Path,
    basename: &str,
    ordered_urls: &[String],
    window: ArchiveWindow,
    use_summaries: bool,
    summaries: &HashMap<String, String>,
    annotations: &HashMap<String, ArchiveDocAnnotations>,
    priority_snapshot: &HashMap<String, u8>,
    folds: Option<&ArchiveFoldReport>,
) -> Result<ExportSummary, ExportError> {
    build_triage_archive_with(
        output_dir,
        ArchiveTarget::InOutput { basename },
        ordered_urls,
        window,
        use_summaries,
        summaries,
        annotations,
        priority_snapshot,
        folds,
        None,
        &mut |_| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_triage_archive_with(
    output_dir: &Path,
    target: ArchiveTarget<'_>,
    ordered_urls: &[String],
    window: ArchiveWindow,
    use_summaries: bool,
    summaries: &HashMap<String, String>,
    annotations: &HashMap<String, ArchiveDocAnnotations>,
    priority_snapshot: &HashMap<String, u8>,
    folds: Option<&ArchiveFoldReport>,
    hints: Option<&ArchiveReadHints>,
    on_progress: &mut dyn FnMut(ArchiveReadProgress),
) -> Result<ExportSummary, ExportError> {
    let prepared = prepare_triage_archive_with(
        output_dir,
        target,
        ordered_urls,
        window,
        &MorningMembership::default(),
        use_summaries,
        summaries,
        annotations,
        priority_snapshot,
        folds,
        hints,
        on_progress,
    )?;
    let (summary, ()) = prepared.publish(write_export_file)?;
    Ok(summary)
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_triage_archive_with(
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
) -> Result<PreparedArchive, ExportError> {
    prepare_with_reader(
        output_dir,
        target,
        ordered_urls,
        window,
        membership,
        use_summaries,
        summaries,
        annotations,
        priority_snapshot,
        folds,
        hints,
        on_progress,
        read_archive_window_doc,
        std::thread::sleep,
    )
}

fn write_export_file(target: &Path, content: &str) -> Result<(), ExportError> {
    let filename = target.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "archive target must have a filename",
        )
    })?;
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    AtomicFileWriter::new(parent.to_path_buf()).write(filename, content)?;
    Ok(())
}
