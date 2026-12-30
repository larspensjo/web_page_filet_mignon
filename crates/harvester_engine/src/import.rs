//! Browser-saved webpage importer.
//!
//! Scans a flat directory of `.htm`/`.html` files saved from a browser and
//! imports them into the normal archive format without network access.

mod page_content;
mod page_metadata;
mod scan;
mod store;
#[cfg(test)]
mod test_support;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use scan::scan_saved_webpage_dir;
pub use store::{import_saved_webpages, import_single_saved_webpage};

/// A single candidate file found in a saved-webpage directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWebpageFile {
    pub source_path: PathBuf,
    pub basename: String,
    pub file_size_bytes: u64,
}

/// Result of scanning a directory for saved webpage candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWebpageScanResult {
    pub candidates: Vec<SavedWebpageFile>,
    pub ignored_directories: usize,
    pub ignored_non_html_files: usize,
}

/// A successfully extracted saved webpage, before persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedDocument {
    pub canonical_url: String,
    pub title: Option<String>,
    pub encoding: String,
    pub fetched_utc: String,
    pub published_utc: Option<String>,
    pub markdown_body: String,
    pub clean_text: String,
    pub content_hash: String,
    pub warnings: Vec<String>,
}

/// A reference to an imported archive entry after persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedArchiveRef {
    pub persisted_path: PathBuf,
    pub canonical_url: String,
    pub content_hash: String,
    pub fetched_utc: String,
}

/// The pipeline stage at which an import failure occurred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportFailureStage {
    FileRead,
    OversizeRejection,
    Decode,
    CanonicalUrlExtraction,
    ContentExtraction,
    QualityThreshold,
    Persistence,
}

/// A per-file import failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportFailure {
    pub source_path: PathBuf,
    pub stage: ImportFailureStage,
    pub reason: String,
}

/// Aggregate result of a batch import operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub scanned_count: usize,
    pub imported_entries: Vec<ImportedArchiveRef>,
    pub warnings: Vec<String>,
    pub failures: Vec<ImportFailure>,
    pub duplicate_url_count: usize,
    pub duplicate_content_count: usize,
}

/// Options for a batch import run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportOptions {
    /// Directory where imported markdown files will be written.
    pub archive_dir: PathBuf,
}
