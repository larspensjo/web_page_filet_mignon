//! A private copy of every published morning archive, so that past archives can
//! be read later. The published file itself is replaced by the next morning.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use engine_logging::engine_info;

use crate::ARCHIVE_HISTORY_DIR;

/// Copies are named after the archive and the end of its window. Nothing is
/// ever replaced: a second archive with the same end gets a number.
pub(crate) fn keep_copy(
    output_dir: &Path,
    published: &Path,
    until_utc: DateTime<Utc>,
    bytes: &[u8],
) -> io::Result<PathBuf> {
    let folder = output_dir.join(ARCHIVE_HISTORY_DIR);
    std::fs::create_dir_all(&folder)?;
    let mut copy = tempfile::NamedTempFile::new_in(&folder)?;
    copy.write_all(bytes)?;
    copy.as_file().sync_all()?;
    let name = format!(
        "{}-{}",
        published.file_stem().unwrap_or_default().to_string_lossy(),
        until_utc.format("%Y%m%dT%H%M%S%.3fZ")
    );
    let mut number = 1;
    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-{number}")
        };
        let path = folder.join(format!("{name}{suffix}.md"));
        match copy.persist_noclobber(&path) {
            Ok(_) => {
                engine_info!("[morning-archive] history copy path={}", path.display());
                return Ok(path);
            }
            Err(error) if path.exists() => {
                copy = error.file;
                number += 1;
            }
            Err(error) => return Err(error.error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_hold_the_same_bytes_and_never_replace_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let target = Path::new("C:/Portfolio/harvester-archive.md");
        let until = "2026-12-22T05:01:02.345Z".parse().unwrap();

        let first = keep_copy(dir.path(), target, until, b"one").unwrap();
        let second = keep_copy(dir.path(), target, until, b"two").unwrap();

        assert_eq!(
            first.file_name().unwrap(),
            "harvester-archive-20261222T050102.345Z.md"
        );
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        let kept = std::fs::read_dir(dir.path().join(ARCHIVE_HISTORY_DIR)).unwrap();
        assert_eq!(kept.count(), 2, "no temporary file is left behind");
    }
}
