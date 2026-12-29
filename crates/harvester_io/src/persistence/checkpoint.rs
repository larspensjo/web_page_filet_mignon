//! The briefing checkpoint file: the desktop start date and the morning records.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use engine_logging::{engine_info, engine_warn};
use harvester_core::morning_archive::{
    merge_portfolio_record, BriefingCheckpoint, CheckpointWrite, PortfolioRecord,
};
use harvester_engine::{ensure_output_dir, AtomicFileWriter};
use serde::Deserialize;

use super::store_files::{blank_ron_contains_nul, retain_unreadable_file};

// ──────────────────────────────────────────────────────────────────────────
// Briefing Checkpoint Persistence
// ──────────────────────────────────────────────────────────────────────────

static CHECKPOINT_WRITE: Mutex<u64> = Mutex::new(0);

#[derive(Debug)]
pub enum CheckpointRead {
    Missing,
    Loaded {
        checkpoint: BriefingCheckpoint,
        invalid_date: bool,
    },
    Malformed {
        recovered_since_utc: Option<String>,
        position: ron::error::Span,
    },
    Unreadable(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckpointEditPolicy {
    DesktopRecover,
    PortfolioRefuse,
}

#[derive(Deserialize)]
struct DesktopCheckpointField {
    since_utc: Option<String>,
}

fn read_checkpoint_record(path: &Path) -> CheckpointRead {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CheckpointRead::Missing,
        Err(e) => {
            return CheckpointRead::Unreadable(format!(
                "failed to read checkpoint {}: {e}",
                path.display()
            ))
        }
    };
    if let Some(contains_nul) = blank_ron_contains_nul(&bytes) {
        if contains_nul {
            // NUL bytes usually mean contents were lost outside the Harvester.
            engine_warn!(
                "[briefing-checkpoint] blank checkpoint {} ({} bytes, NUL-filled) treated as missing; any records it held are lost",
                path.display(),
                bytes.len()
            );
        } else {
            engine_info!(
                "[briefing-checkpoint] blank checkpoint {} ({} bytes) treated as missing",
                path.display(),
                bytes.len()
            );
        }
        return CheckpointRead::Missing;
    }
    match ron::de::from_bytes(&bytes) {
        Ok(checkpoint) => CheckpointRead::Loaded {
            checkpoint,
            invalid_date: false,
        },
        Err(error) => {
            let recovered_since_utc = ron::de::from_bytes::<DesktopCheckpointField>(&bytes)
                .ok()
                .and_then(|field| field.since_utc)
                .filter(|raw| chrono::DateTime::parse_from_rfc3339(raw).is_ok());
            CheckpointRead::Malformed {
                recovered_since_utc,
                position: error.span,
            }
        }
    }
}

/// Loads the checkpoint with its read outcome and validates the desktop date.
pub fn load_checkpoint_record(path: &Path) -> CheckpointRead {
    let mut read = read_checkpoint_record(path);
    match &mut read {
        CheckpointRead::Loaded {
            checkpoint,
            invalid_date,
        } => {
            if let Some(value) = &checkpoint.since_utc {
                match chrono::DateTime::parse_from_rfc3339(value) {
                    Ok(_) => engine_info!("[briefing-checkpoint] loaded: {value}"),
                    Err(e) => {
                        engine_warn!(
                            "[briefing-checkpoint] invalid RFC3339 in {}: {e}",
                            path.display()
                        );
                        *invalid_date = true;
                        checkpoint.since_utc = None;
                    }
                }
            }
        }
        CheckpointRead::Malformed {
            recovered_since_utc,
            position,
        } => {
            engine_warn!(
                "[briefing-checkpoint] malformed checkpoint RON in {} at {position}; recovered since_utc={recovered_since_utc:?}",
                path.display()
            );
        }
        CheckpointRead::Missing | CheckpointRead::Unreadable(_) => {}
    }
    read
}

/// Loads the briefing time checkpoint, retaining the stored RFC3339 spelling.
pub fn load_briefing_checkpoint(path: &Path) -> Option<String> {
    match load_checkpoint_record(path) {
        CheckpointRead::Missing => None,
        CheckpointRead::Loaded { checkpoint, .. } => checkpoint.since_utc,
        CheckpointRead::Malformed {
            recovered_since_utc,
            ..
        } => recovered_since_utc,
        CheckpointRead::Unreadable(error) => {
            engine_warn!("[briefing-checkpoint] {error}");
            None
        }
    }
}

/// Saves or clears the desktop window, preserving decodable portfolio records.
/// Returns the kept copy's path when recovering a malformed checkpoint.
pub fn save_briefing_checkpoint(
    path: &Path,
    since_utc: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    save_checkpoint_sequenced(path, since_utc).1
}

pub(crate) fn save_checkpoint_sequenced(
    path: &Path,
    since_utc: Option<&str>,
) -> (u64, Result<Option<PathBuf>, String>) {
    edit_checkpoint(path, CheckpointEditPolicy::DesktopRecover, |persisted| {
        persisted.set_since_utc(since_utc.map(str::to_owned))
    })
}

pub(crate) fn save_portfolio_record(
    path: &Path,
    key: &str,
    record: &PortfolioRecord,
    checkpoint: CheckpointWrite,
) -> Result<(), String> {
    let mut retired = Vec::new();
    edit_checkpoint(path, CheckpointEditPolicy::PortfolioRefuse, |persisted| {
        if let Some(previous) = persisted.portfolio.get(key) {
            for url in previous.waiting.keys() {
                if !record.waiting.contains_key(url) {
                    retired.push(url.clone());
                }
            }
        }
        merge_portfolio_record(persisted, key, record, checkpoint)
    })
    .1?;
    // Log only durable retirements, including those recovered on startup.
    for url in retired {
        engine_info!("[morning-archive] retired carry target={key} url={url}");
    }
    Ok(())
}

fn edit_checkpoint(
    path: &Path,
    policy: CheckpointEditPolicy,
    edit: impl FnOnce(&mut BriefingCheckpoint),
) -> (u64, Result<Option<PathBuf>, String>) {
    let mut sequence = CHECKPOINT_WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *sequence += 1;
    let result = edit_checkpoint_locked(path, policy, edit);
    (*sequence, result)
}

fn edit_checkpoint_locked(
    path: &Path,
    policy: CheckpointEditPolicy,
    edit: impl FnOnce(&mut BriefingCheckpoint),
) -> Result<Option<PathBuf>, String> {
    let (mut persisted, kept_copy) = match read_checkpoint_record(path) {
        CheckpointRead::Missing => (BriefingCheckpoint::default(), None),
        CheckpointRead::Loaded { checkpoint, .. } => (checkpoint, None),
        CheckpointRead::Unreadable(reason) => return Err(reason),
        CheckpointRead::Malformed {
            recovered_since_utc,
            position,
        } => {
            if policy == CheckpointEditPolicy::PortfolioRefuse {
                return Err(format!(
                    "malformed checkpoint RON in {} at {position}",
                    path.display()
                ));
            }
            let aside = retain_malformed_checkpoint(path, chrono::Utc::now())
                .map_err(|error| format!("malformed checkpoint RON at {position}: {error}"))?;
            engine_warn!(
                "[briefing-checkpoint] malformed checkpoint RON in {} at {position}; moved to {}; recovered since_utc={recovered_since_utc:?}",
                path.display(), aside.display()
            );
            (
                BriefingCheckpoint {
                    since_utc: recovered_since_utc,
                    ..Default::default()
                },
                Some(aside),
            )
        }
    };
    edit(&mut persisted);
    write_checkpoint(path, &persisted).map_err(|mut error| {
        if let Some(kept) = &kept_copy {
            error.push_str(&format!(
                "; the damaged checkpoint was kept as {}",
                kept.display()
            ));
        }
        error
    })?;
    Ok(kept_copy)
}

fn write_checkpoint(path: &Path, persisted: &BriefingCheckpoint) -> Result<(), String> {
    if persisted.since_utc.is_none() && persisted.portfolio.is_empty() {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("failed to delete checkpoint {:?}: {}", path, e)),
        };
    }
    let output_dir = path.parent().unwrap_or(Path::new("."));
    ensure_output_dir(output_dir).map_err(|e| format!("ensure_output_dir: {e}"))?;
    let pretty = ron::ser::PrettyConfig::new();
    let content =
        ron::ser::to_string_pretty(persisted, pretty).map_err(|e| format!("RON serialize: {e}"))?;
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid file path: {:?}", path))?;
    let writer = AtomicFileWriter::new(PathBuf::from(output_dir));
    writer
        .write(filename, &content)
        .map(|_| ())
        .map_err(|e| format!("AtomicFileWriter: {e}"))
}

fn retain_malformed_checkpoint(
    path: &Path,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PathBuf, String> {
    retain_unreadable_file(path, path, now)
}

#[cfg(test)]
mod briefing_checkpoint_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn checkpoint_round_trip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        save_briefing_checkpoint(&path, Some("2025-12-31T23:00:00Z")).unwrap();
        let loaded = load_briefing_checkpoint(&path);
        assert_eq!(loaded.as_deref(), Some("2025-12-31T23:00:00Z"));
    }

    #[test]
    fn checkpoint_absent_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        assert!(matches!(
            load_checkpoint_record(&path),
            CheckpointRead::Missing
        ));
        assert!(load_briefing_checkpoint(&path).is_none());
    }

    #[test]
    fn blank_checkpoint_reads_as_missing_but_stray_content_is_malformed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        for (case, bytes) in [
            ("empty", &b""[..]),
            ("whitespace", &b" \t\r\n\x0b\x0c"[..]),
            ("BOM and whitespace", &b"\xef\xbb\xbf \n"[..]),
            ("NULs", &b"\0\0\0"[..]),
            ("BOM only", &b"\xef\xbb\xbf"[..]),
            ("mixed", &b"\0 \t\0\n"[..]),
        ] {
            std::fs::write(&path, bytes).unwrap();
            let read = load_checkpoint_record(&path);
            assert!(
                matches!(read, CheckpointRead::Missing),
                "{case} checkpoint should read as missing: {read:?}"
            );
        }
        std::fs::write(&path, b"x").unwrap();
        assert!(matches!(
            load_checkpoint_record(&path),
            CheckpointRead::Malformed { .. }
        ));
    }

    #[test]
    fn checkpoint_clear_deletes_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        save_briefing_checkpoint(&path, Some("2025-12-31T23:00:00Z")).unwrap();
        assert!(path.exists());
        save_briefing_checkpoint(&path, None).unwrap();
        assert!(!path.exists());
        assert!(load_briefing_checkpoint(&path).is_none());
    }

    #[test]
    fn checkpoint_write_failure_after_recovery_names_the_kept_copy() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        let damaged = b"(since_utc: None, portfolio: {";
        fs::write(&path, damaged).unwrap();

        let error = edit_checkpoint(&path, CheckpointEditPolicy::DesktopRecover, |checkpoint| {
            // Block the replacement after recovery has moved the original aside.
            fs::create_dir(&path).unwrap();
            checkpoint.since_utc = Some("2025-12-31T23:00:00Z".into());
        })
        .1
        .unwrap_err();

        let kept = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".briefing_checkpoint.unreadable-")
            })
            .expect("recovery should have kept the damaged checkpoint");
        assert_eq!(fs::read(&kept).unwrap(), damaged);
        assert!(error.starts_with("AtomicFileWriter: "), "{error}");
        assert!(
            error.ends_with(&format!(
                "; the damaged checkpoint was kept as {}",
                kept.display()
            )),
            "write failure omitted the kept checkpoint path: {error}"
        );
    }

    #[test]
    fn malformed_checkpoint_read_is_typed() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        let since = "2025-12-31T23:00:00Z";
        let bad = format!(
            "(\n since_utc: Some(\"{since}\"),\n portfolio: {{\"a\": (confirmed_until_utc: Some(\"not-a-date\"))}},\n)"
        );
        std::fs::write(&path, &bad).unwrap();
        let expected_position = ron::from_str::<BriefingCheckpoint>(&bad).unwrap_err().span;
        let read = load_checkpoint_record(&path);
        let CheckpointRead::Malformed {
            recovered_since_utc,
            position,
        } = read
        else {
            panic!("undecodable portfolio records were read as an empty map: {read:?}");
        };
        assert_eq!(recovered_since_utc.as_deref(), Some(since));
        assert_eq!(position, expected_position);
        assert_eq!(load_briefing_checkpoint(&path).as_deref(), Some(since));
    }

    #[test]
    fn checkpoint_malformed_ron_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        std::fs::write(&path, "{{not valid ron]]").unwrap();
        assert!(load_briefing_checkpoint(&path).is_none());
        assert!(
            matches!(
                load_checkpoint_record(&path),
                CheckpointRead::Malformed {
                    recovered_since_utc: None,
                    ..
                }
            ),
            "invalid RON was read as an empty checkpoint"
        );
    }

    #[test]
    fn checkpoint_invalid_timestamp_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".briefing_checkpoint.ron");
        let mut checkpoint = BriefingCheckpoint {
            since_utc: Some("not-a-timestamp".into()),
            ..Default::default()
        };
        checkpoint
            .portfolio
            .insert("target".into(), PortfolioRecord::default());
        std::fs::write(&path, ron::to_string(&checkpoint).unwrap()).unwrap();
        assert!(load_briefing_checkpoint(&path).is_none());
        let read = load_checkpoint_record(&path);
        let CheckpointRead::Loaded {
            checkpoint: loaded,
            invalid_date,
        } = read
        else {
            panic!("decodable checkpoint with an invalid desktop date did not report a loaded record: {read:?}");
        };
        assert!(invalid_date);
        assert_eq!(loaded.since_utc, None);
        assert_eq!(loaded.portfolio, checkpoint.portfolio);
    }
}
