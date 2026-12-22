use std::io;
use std::path::{Path, PathBuf};

use harvester_core::{ExclusionWindow, OverrideKey, SignalOverride};
use harvester_engine::{ensure_output_dir, AtomicFileWriter};
use serde::{Deserialize, Serialize};

const CURRENT_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedOverrideKey {
    signal_key: String,
    prompt_id: String,
    prompt_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<PersistedWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedWindow {
    since_utc: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedFile {
    #[serde(default = "default_version")]
    version: u32,
    overrides: Vec<PersistedOverrideKey>,
}

fn default_version() -> u32 {
    CURRENT_FORMAT_VERSION
}

pub fn save(path: &Path, overrides: &[SignalOverride]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_output_dir(parent).map_err(io::Error::other)?;
    }
    let persisted = PersistedFile {
        version: CURRENT_FORMAT_VERSION,
        overrides: overrides
            .iter()
            .map(|override_key| PersistedOverrideKey {
                signal_key: override_key.key.signal_key.clone(),
                prompt_id: override_key.key.prompt_id.clone(),
                prompt_version: override_key.key.prompt_version,
                window: override_key.window.map(|w| PersistedWindow {
                    since_utc: w.since_utc.map(harvester_engine::format_archive_timestamp),
                }),
            })
            .collect(),
    };
    let ron_text = ron::ser::to_string_pretty(&persisted, ron::ser::PrettyConfig::default())
        .map_err(|err| io::Error::other(err.to_string()))?;
    let parent_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(".signal_candidate_overrides.ron");
    AtomicFileWriter::new(PathBuf::from(parent_dir))
        .write(filename, &ron_text)
        .map_err(|err| io::Error::other(err.to_string()))?;
    Ok(())
}

pub fn load(path: &Path) -> io::Result<Vec<SignalOverride>> {
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path)?;
    let persisted: PersistedFile = ron::from_str(&text)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;
    if persisted.version != CURRENT_FORMAT_VERSION {
        engine_logging::engine_warn!(
            "[signal-overrides] discarding unknown overrides version {} at {:?}",
            persisted.version,
            path
        );
        return Ok(Vec::new());
    }
    persisted
        .overrides
        .into_iter()
        .map(|entry| {
            // A window date that does not parse makes only that entry unassigned (it then
            // belongs to the first checkpoint this session loads); it never discards the file.
            let window = entry.window.and_then(|w| match w.since_utc {
                None => Some(ExclusionWindow { since_utc: None }),
                Some(text) => match text.parse() {
                    Ok(since_utc) => Some(ExclusionWindow {
                        since_utc: Some(since_utc),
                    }),
                    Err(err) => {
                        engine_logging::engine_warn!(
                            "[signal-overrides] unreadable window {:?} for signal_key={} at {:?}: {}; treating the exclusion as unassigned",
                            text,
                            entry.signal_key,
                            path,
                            err
                        );
                        None
                    }
                },
            });
            Ok(SignalOverride {
                key: OverrideKey {
                    signal_key: entry.signal_key,
                    prompt_id: entry.prompt_id,
                    prompt_version: entry.prompt_version,
                },
                window,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn overrides_round_trip_preserves_entries() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".signal_candidate_overrides.ron");

        let overrides = vec![OverrideKey {
            signal_key: "drop-this-cluster".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        }
        .into()];

        save(&path, &overrides).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, overrides);
    }

    #[test]
    fn overrides_load_returns_empty_when_file_absent() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("nonexistent.ron");
        assert!(load(&path).unwrap().is_empty());
    }
}

#[cfg(test)]
mod compatibility {
    use super::*;
    use harvester_core::{ExclusionWindow, SignalOverride};
    #[derive(Serialize, Deserialize)]
    struct OldKey {
        signal_key: String,
        prompt_id: String,
        prompt_version: u32,
    }

    #[derive(Serialize, Deserialize)]
    struct OldFile {
        #[serde(default = "default_version")]
        version: u32,
        overrides: Vec<OldKey>,
    }

    fn entries() -> Vec<SignalOverride> {
        [
            None,
            Some(ExclusionWindow { since_utc: None }),
            Some(ExclusionWindow {
                since_utc: Some("2026-10-01T01:02:03.123456789Z".parse().unwrap()),
            }),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, window)| SignalOverride {
            key: OverrideKey {
                signal_key: n.to_string(),
                prompt_id: "p".into(),
                prompt_version: 1,
            },
            window,
        })
        .collect()
    }

    #[test]
    fn overrides_round_trip_keeps_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.ron");
        save(&path, &entries()).unwrap();
        assert_eq!(load(&path).unwrap(), entries());
    }

    #[test]
    fn file_without_windows_loads_unassigned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.ron");
        std::fs::write(
            &path,
            r#"(version:1,overrides:[(signal_key:"0",prompt_id:"p",prompt_version:1)])"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap(), &entries()[..1]);
    }

    #[test]
    fn unreadable_window_date_leaves_only_that_entry_unassigned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.ron");
        std::fs::write(
            &path,
            r#"(version:1,overrides:[(signal_key:"0",prompt_id:"p",prompt_version:1,window:Some((since_utc:Some("not a date")))),(signal_key:"2",prompt_id:"p",prompt_version:1,window:Some((since_utc:Some("2026-10-01T01:02:03.123456789Z"))))])"#,
        )
        .unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].key.signal_key, "0");
        assert_eq!(loaded[0].window, None);
        assert_eq!(loaded[1], entries()[2]);
    }

    #[test]
    fn older_reader_ignores_the_window_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.ron");
        save(&path, &entries()).unwrap();
        let old: OldFile = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(old.version, 1);
        assert_eq!(
            old.overrides
                .iter()
                .map(|e| e.signal_key.as_str())
                .collect::<Vec<_>>(),
            ["0", "1", "2"]
        );
        std::fs::write(&path, ron::to_string(&old).unwrap()).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.len(), 3);
        assert!(loaded.iter().all(|e| e.window.is_none()));
    }
}
