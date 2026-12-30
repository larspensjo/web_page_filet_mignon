//! Finding the saved web pages in a folder.

use std::fs;
use std::path::Path;

use super::{SavedWebpageFile, SavedWebpageScanResult};

/// Scan `dir` for top-level `.htm`/`.html` files.
///
/// Does not recurse into subdirectories. Candidates are sorted deterministically
/// by path. `dir` is canonicalized before scanning.
pub fn scan_saved_webpage_dir(dir: &Path) -> Result<SavedWebpageScanResult, String> {
    let canonical_dir = dir
        .canonicalize()
        .map_err(|e| format!("failed to canonicalize {}: {}", dir.display(), e))?;

    let read_dir = fs::read_dir(&canonical_dir).map_err(|e| {
        format!(
            "failed to list directory {}: {}",
            canonical_dir.display(),
            e
        )
    })?;

    let mut candidates = Vec::new();
    let mut ignored_directories = 0usize;
    let mut ignored_non_html_files = 0usize;

    for entry in read_dir {
        let entry = entry.map_err(|e| format!("failed to read dir entry: {e}"))?;
        let path = entry.path();
        let metadata = entry
            .metadata()
            .map_err(|e| format!("failed to get metadata for {}: {e}", path.display()))?;

        if metadata.is_dir() {
            ignored_directories += 1;
            continue;
        }

        let is_html = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("htm") || ext.eq_ignore_ascii_case("html"))
            .unwrap_or(false);

        if !is_html {
            ignored_non_html_files += 1;
            continue;
        }

        let basename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        candidates.push(SavedWebpageFile {
            source_path: path,
            basename,
            file_size_bytes: metadata.len(),
        });
    }

    candidates.sort_by(|a, b| a.source_path.cmp(&b.source_path));

    Ok(SavedWebpageScanResult {
        candidates,
        ignored_directories,
        ignored_non_html_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn scan_ignores_directories_and_non_html() {
        let dir = TempDir::new().unwrap();
        // Create an html file
        fs::write(dir.path().join("article.html"), b"content").unwrap();
        // Create a non-html file
        fs::write(dir.path().join("resource.css"), b"css").unwrap();
        // Create a subdirectory
        fs::create_dir(dir.path().join("article_files")).unwrap();

        let result = scan_saved_webpage_dir(dir.path()).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].basename, "article.html");
        assert_eq!(result.ignored_directories, 1);
        assert_eq!(result.ignored_non_html_files, 1);
    }

    #[test]
    fn scan_accepts_htm_extension() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("page.htm"), b"content").unwrap();
        let result = scan_saved_webpage_dir(dir.path()).unwrap();
        assert_eq!(result.candidates.len(), 1);
    }

    #[test]
    fn scan_ordering_is_deterministic() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("b_page.html"), b"b").unwrap();
        fs::write(dir.path().join("a_page.html"), b"a").unwrap();
        fs::write(dir.path().join("c_page.html"), b"c").unwrap();
        let result = scan_saved_webpage_dir(dir.path()).unwrap();
        let names: Vec<&str> = result
            .candidates
            .iter()
            .map(|c| c.basename.as_str())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "candidates must be sorted by path");
    }
}
