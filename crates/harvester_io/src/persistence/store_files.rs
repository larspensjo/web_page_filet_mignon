//! Reading, preparing and setting aside the small files that hold a store.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use engine_logging::{engine_info, engine_warn};

pub(crate) fn read_startup_bytes(
    store: &str,
    path: &Path,
    mut reader: impl FnMut(&Path) -> std::io::Result<Vec<u8>>,
    mut wait: impl FnMut(Duration),
) -> Result<Option<Vec<u8>>, (std::io::Error, usize)> {
    let mut delays = [Duration::from_millis(250), Duration::from_secs(1)].into_iter();
    let mut attempt = 0;
    loop {
        attempt += 1;
        match reader(path) {
            Ok(bytes) => {
                engine_info!(
                    "[{store}] operation=read path={} attempt={attempt} bytes={}",
                    path.display(),
                    bytes.len()
                );
                return Ok(Some(bytes));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                engine_info!(
                    "[{store}] operation=read path={} attempt={attempt} result=missing",
                    path.display()
                );
                return Ok(None);
            }
            Err(error) => {
                engine_warn!(
                    "[{store}] operation=read path={} attempt={attempt} error={error}",
                    path.display()
                );
                let Some(delay) = delays.next() else {
                    return Err((error, attempt));
                };
                wait(delay);
            }
        }
    }
}

pub(crate) fn prepare_synced_ron(
    path: &Path,
    prefix: &str,
    bytes: &[u8],
) -> Result<tempfile::NamedTempFile, String> {
    let output = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::Builder::new()
        .prefix(prefix)
        .suffix(".ron")
        .tempfile_in(output)
        .map_err(|e| format!("{}: create temporary file: {e}", path.display()))?;
    temp.write_all(bytes)
        .and_then(|_| temp.flush())
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| format!("{}: flush temporary file: {e}", path.display()))?;
    Ok(temp)
}

pub(crate) fn blank_ron_contains_nul(bytes: &[u8]) -> Option<bool> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes
        .iter()
        .all(|&byte| matches!(byte, b'\0' | b'\t'..=b'\r' | b' '))
        .then(|| bytes.contains(&0))
}

pub(crate) fn retain_unreadable_file(
    source: &Path,
    path: &Path,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PathBuf, String> {
    let stamp = now.format("%Y%m%dT%H%M%SZ");
    let stem = path
        .file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    for number in 1_u64.. {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-{number}")
        };
        let aside = path.with_file_name(format!("{stem}.unreadable-{stamp}{suffix}.ron"));
        match rename_without_replacing(source, &aside) {
            Ok(()) => return Ok(aside),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "could not move {} to {}: {error}",
                    source.display(),
                    aside.display()
                ))
            }
        }
    }
    unreachable!("ran out of backup names")
}

#[cfg(windows)]
fn rename_without_replacing(source: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;

    let wide_path = |path: &Path| -> std::io::Result<Vec<u16>> {
        Ok(std::path::absolute(path)?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect())
    };
    let source = wide_path(source)?;
    let target = wide_path(target)?;
    // MoveFileW refuses an existing destination and preserves the original file attributes.
    // Both buffers are null-terminated and live through the call.
    if unsafe { MoveFileW(source.as_ptr(), target.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn rename_without_replacing(source: &Path, target: &Path) -> std::io::Result<()> {
    let mut original = tempfile::TempPath::try_from_path(source)?;
    original.disable_cleanup(true);
    original
        .persist_noclobber(target)
        .map_err(|error| error.error)
}
