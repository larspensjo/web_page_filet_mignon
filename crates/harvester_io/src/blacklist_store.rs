use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use engine_logging::{engine_info, engine_warn};
use harvester_core::blacklist::BlacklistState;
use harvester_engine::{ensure_output_dir, replace_atomic_file};

use crate::persistence::{
    blank_ron_contains_nul, prepare_synced_ron, read_startup_bytes, retain_unreadable_file,
};

const TEMP_PREFIX: &str = ".domain_blacklist.partial-";

pub fn default_blacklist_path(output_dir: &Path) -> PathBuf {
    output_dir.join(".domain_blacklist.ron")
}

pub enum BlacklistRead {
    Missing(BlacklistSession),
    Loaded(BlacklistSession),
    RecoveredAfterVerifiedBackup {
        session: BlacklistSession,
        backup: PathBuf,
    },
    Unreadable {
        file: String,
        reason: String,
        attempts: usize,
    },
}

impl BlacklistRead {
    pub fn writer(&self) -> Option<Arc<BlacklistWriter>> {
        match self {
            Self::Missing(session)
            | Self::Loaded(session)
            | Self::RecoveredAfterVerifiedBackup { session, .. } => Some(session.writer.clone()),
            Self::Unreadable { .. } => None,
        }
    }
}

#[derive(Debug)]
pub struct BlacklistRecoveryFailed {
    pub file: String,
    pub parse_error: String,
    pub backup_error: String,
}

pub type BlacklistStartup = Result<BlacklistRead, BlacklistRecoveryFailed>;

pub struct BlacklistSession {
    pub state: BlacklistState,
    pub writer: Arc<BlacklistWriter>,
}

impl BlacklistSession {
    fn new(path: &Path, state: BlacklistState, publication: Publication) -> Self {
        Self {
            state,
            writer: Arc::new(BlacklistWriter {
                path: path.to_owned(),
                publication: Mutex::new(publication),
            }),
        }
    }
}

pub fn load_blacklist(path: &Path) -> BlacklistStartup {
    read_blacklist(path, |path| fs::read(path), std::thread::sleep)
}

pub fn read_blacklist(
    path: &Path,
    reader: impl FnMut(&Path) -> io::Result<Vec<u8>>,
    wait: impl FnMut(Duration),
) -> BlacklistStartup {
    read_with_backup(path, reader, wait, verified_backup)
}

fn read_with_backup(
    path: &Path,
    reader: impl FnMut(&Path) -> io::Result<Vec<u8>>,
    wait: impl FnMut(Duration),
    backup: impl FnOnce(&Path, &[u8]) -> Result<PathBuf, String>,
) -> BlacklistStartup {
    let file = || {
        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned()
    };
    let bytes = match read_startup_bytes("blacklist", path, reader, wait) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Ok(BlacklistRead::Missing(BlacklistSession::new(
                path,
                BlacklistState::default(),
                Publication::Create,
            )));
        }
        Err((error, attempts)) => {
            return Ok(BlacklistRead::Unreadable {
                file: file(),
                reason: error.to_string(),
                attempts,
            });
        }
    };
    if let Some(contains_nul) = blank_ron_contains_nul(&bytes) {
        let length = bytes.len();
        if contains_nul {
            engine_warn!(
                "[blacklist] blank block list {} ({length} bytes, NUL-filled) treated as missing",
                path.display()
            );
        } else {
            engine_info!(
                "[blacklist] blank block list {} ({length} bytes) treated as missing",
                path.display()
            );
        }
        return Ok(BlacklistRead::Missing(BlacklistSession::new(
            path,
            BlacklistState::default(),
            Publication::Blank(bytes),
        )));
    }
    match ron::de::from_bytes(&bytes) {
        Ok(state) => Ok(BlacklistRead::Loaded(BlacklistSession::new(
            path,
            state,
            Publication::Replace,
        ))),
        Err(error) => {
            let backup = backup(path, &bytes).map_err(|backup_error| {
                engine_warn!(
                    "[blacklist] path={} parse_error={error} backup_error={backup_error}",
                    path.display()
                );
                BlacklistRecoveryFailed {
                    file: file(),
                    parse_error: error.to_string(),
                    backup_error,
                }
            })?;
            engine_warn!(
                "[blacklist] path={} parse_error={error} preserved in {}",
                path.display(),
                backup.display()
            );
            let session =
                BlacklistSession::new(path, BlacklistState::default(), Publication::Replace);
            if let Err(error) = session.writer.publish(&session.state, |_| {}) {
                engine_warn!("[blacklist] startup replacement failed; will retry on save: {error}");
            }
            Ok(BlacklistRead::RecoveredAfterVerifiedBackup { session, backup })
        }
    }
}

fn verified_backup(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let temp = prepare_synced_ron(path, TEMP_PREFIX, bytes)?.into_temp_path();
    let copied = fs::read(&temp)
        .map_err(|error| format!("{}: read backup copy: {error}", temp.display()))?;
    if copied != bytes {
        return Err(format!(
            "{}: backup copy differs from startup bytes",
            temp.display()
        ));
    }
    // Drop the Windows temporary attribute before publishing the owner's copy.
    let temp = temp
        .keep()
        .map_err(|failure| failure.error)
        .and_then(tempfile::TempPath::try_from_path)
        .map_err(|error| format!("{}: prepare verified backup: {error}", path.display()))?;
    retain_unreadable_file(&temp, path, chrono::Utc::now())
}

enum Publication {
    Create,
    Blank(Vec<u8>),
    Replace,
    Refused(String),
}

/// The startup read is the only constructor for this save capability.
pub struct BlacklistWriter {
    path: PathBuf,
    publication: Mutex<Publication>,
}

impl BlacklistWriter {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn publish(
        &self,
        state: &BlacklistState,
        notice: impl FnOnce(String),
    ) -> Result<(), String> {
        let mut publication = self.publication.lock().map_err(|error| error.to_string())?;
        if let Publication::Refused(error) = &*publication {
            return Err(error.clone());
        }
        let path = &self.path;
        let output = path.parent().unwrap_or_else(|| Path::new("."));
        ensure_output_dir(output).map_err(|error| format!("{}: {error}", output.display()))?;
        let content = ron::ser::to_string_pretty(state, ron::ser::PrettyConfig::default())
            .map_err(|error| format!("{}: serialize block list: {error}", path.display()))?;
        let temp = prepare_synced_ron(path, TEMP_PREFIX, content.as_bytes())?;
        let create = match &*publication {
            Publication::Create => true,
            Publication::Blank(original) => match fs::read(path) {
                Ok(current) if &current == original => false,
                Ok(_) => return self.refuse_changed(publication, notice),
                Err(error) if error.kind() == io::ErrorKind::NotFound => true,
                Err(error) => {
                    return Err(format!(
                        "{}: check blank block list: {error}",
                        path.display()
                    ))
                }
            },
            Publication::Replace => false,
            Publication::Refused(_) => unreachable!("checked before preparing the write"),
        };
        let published = if create {
            temp.persist_noclobber(path)
                .map(|_| ())
                .map_err(|failure| failure.error)
        } else if matches!(*publication, Publication::Replace) {
            replace_atomic_file(temp, path)
        } else {
            // Replace the blank bytes promptly after checking what is at the path.
            temp.persist(path)
                .map(|_| ())
                .map_err(|failure| failure.error)
        };
        if let Err(error) = published {
            if create
                && (error.kind() == io::ErrorKind::AlreadyExists
                    || fs::symlink_metadata(path).is_ok())
            {
                return self.refuse_changed(publication, notice);
            }
            return Err(format!("{}: publish block list: {error}", path.display()));
        }
        *publication = Publication::Replace;
        engine_info!("[blacklist] saved to {}", path.display());
        Ok(())
    }

    fn refuse_changed(
        &self,
        mut publication: MutexGuard<'_, Publication>,
        notice: impl FnOnce(String),
    ) -> Result<(), String> {
        let path = self.path.display();
        let file = self.path.file_name().unwrap_or_default().to_string_lossy();
        let error = format!("{path}: block list appeared or changed after startup");
        *publication = Publication::Refused(error.clone());
        drop(publication);
        engine_warn!("[blacklist] {error}");
        notice(format!(
            "Domain block list {file} appeared or changed after startup. This session will not save it. Restart the Harvester to load it."
        ));
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harvester_engine::FetchOutcomeClass;

    fn read(path: &Path) -> BlacklistRead {
        read_blacklist(
            path,
            |path| fs::read(path),
            |_| panic!("unexpected read retry"),
        )
        .unwrap()
    }

    #[test]
    fn recovered_blacklist_is_replaced_once_so_restart_makes_no_new_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let broken = b"(domains: invalid";
        fs::write(&path, broken).unwrap();

        let BlacklistRead::RecoveredAfterVerifiedBackup { backup, .. } = read(&path) else {
            panic!("first startup did not recover the damaged block list");
        };
        let restarted = read(&path);
        let backup_count = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| {
                let name = name.to_string_lossy();
                name.starts_with(".domain_blacklist.unreadable-") && name.ends_with(".ron")
            })
            .count();
        assert_eq!(backup_count, 1, "restart made another block-list backup");
        let BlacklistRead::Loaded(session) = restarted else {
            panic!("restart did not load a valid block list");
        };
        assert!(session.state.is_empty());
        assert_eq!(fs::read(backup).unwrap(), broken);
    }

    #[test]
    fn unparseable_blacklist_keeps_verified_backup_and_saving_continues() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let broken = b"(domains: invalid\xff";
        fs::write(&path, broken).unwrap();

        // On Windows a reader can allow verification while blocking replacement.
        #[cfg(windows)]
        let reader = {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

            fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&path)
                .unwrap()
        };
        let (recovered, logs) = crate::test_logs::capture(|| read(&path));
        let BlacklistRead::RecoveredAfterVerifiedBackup { session, backup } = recovered else {
            panic!("unparseable blacklist left no dated backup");
        };
        assert_eq!(
            logs.iter()
                .any(|line| line.contains("startup replacement failed")
                    && line.contains(&path.display().to_string())),
            cfg!(windows)
        );
        assert!(session.state.is_empty());
        let backup_name = backup.file_name().unwrap().to_str().unwrap();
        let stamp = backup_name
            .strip_prefix(".domain_blacklist.unreadable-")
            .unwrap()
            .strip_suffix(".ron")
            .unwrap();
        chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%dT%H%M%SZ").unwrap();
        assert_eq!(fs::read(&backup).unwrap(), broken);
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_TEMPORARY;

            assert_eq!(fs::read(&path).unwrap(), broken);
            let attributes = fs::metadata(&backup).unwrap().file_attributes();
            assert_eq!(attributes & FILE_ATTRIBUTE_TEMPORARY, 0);
            drop(reader);
        }
        let mut updated = session.state;
        for _ in 0..3 {
            updated.record_outcome(
                "example.com",
                FetchOutcomeClass::PermanentBlock,
                None,
                chrono::Utc::now(),
            );
        }
        session
            .writer
            .publish(&updated, |_| panic!("unexpected refusal"))
            .unwrap();
        let BlacklistRead::Loaded(loaded) = read(&path) else {
            panic!("recovered writer did not save");
        };
        assert!(loaded.state.is_blocked("example.com", chrono::Utc::now()));
        assert_eq!(fs::read(backup).unwrap(), broken);
    }

    #[test]
    fn unparseable_blacklist_without_verified_backup_reports_recovery_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let broken = b"(domains: invalid";
        fs::write(&path, broken).unwrap();
        let result = read_with_backup(
            &path,
            |path| fs::read(path),
            |_| panic!("retried parse error"),
            |path, bytes| {
                assert!(path.exists());
                assert_eq!(bytes, broken);
                Err("backup blocked".into())
            },
        );
        let Err(failure) = result else {
            panic!("failed backup allowed saving");
        };
        assert_eq!(failure.file, ".domain_blacklist.ron");
        assert_eq!(
            failure.parse_error,
            ron::de::from_bytes::<BlacklistState>(broken)
                .unwrap_err()
                .to_string()
        );
        assert_eq!(failure.backup_error, "backup blocked");
        assert_eq!(fs::read(path).unwrap(), broken);
    }

    #[test]
    fn missing_blacklist_grants_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let BlacklistRead::Missing(session) = read(&path) else {
            panic!("absent blacklist did not return Missing with a writer");
        };
        session
            .writer
            .publish(&session.state, |_| panic!("unexpected refusal"))
            .unwrap();
        assert!(matches!(read(&path), BlacklistRead::Loaded(_)));
        session
            .writer
            .publish(&session.state, |_| panic!("unexpected refusal"))
            .unwrap();
    }

    #[test]
    fn missing_blacklist_never_overwrites_a_file_that_appears() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let BlacklistRead::Missing(session) = read(&path) else {
            panic!("expected missing block list");
        };
        let appeared = b"another program wrote this";
        fs::write(&path, appeared).unwrap();
        let mut notices = Vec::new();
        let result = session
            .writer
            .publish(&session.state, |notice| notices.push(notice));
        assert!(
            fs::read(&path).unwrap() == appeared,
            "first save overwrote the block list that appeared"
        );
        assert!(result.is_err());

        fs::remove_file(&path).unwrap();
        assert!(session
            .writer
            .publish(&session.state, |notice| notices.push(notice))
            .is_err());
        assert!(!path.exists());
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains(".domain_blacklist.ron"));
    }

    #[test]
    fn blank_blacklist_reads_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        for bytes in [
            &b""[..],
            b" \t\r\n\x0b\x0c",
            b"\xef\xbb\xbf",
            b"\0\0\0",
            b"\xef\xbb\xbf \0\r\n",
        ] {
            fs::write(&path, bytes).unwrap();
            let (outcome, logs) = crate::test_logs::capture(|| read(&path));
            let BlacklistRead::Missing(session) = outcome else {
                panic!("blank block list was not Missing: {bytes:?}");
            };
            let nul_warning = format!("({} bytes, NUL-filled)", bytes.len());
            assert_eq!(
                logs.iter().any(|line| line.contains(&nul_warning)),
                bytes.contains(&0)
            );
            assert!(session.state.is_empty());
            session
                .writer
                .publish(&session.state, |_| panic!("unexpected refusal"))
                .unwrap();
            assert!(matches!(read(&path), BlacklistRead::Loaded(_)));
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }

        fs::write(&path, b"\0").unwrap();
        let BlacklistRead::Missing(session) = read(&path) else {
            panic!("blank block list was not Missing");
        };
        fs::write(&path, b"(new content)").unwrap();
        assert!(session.writer.publish(&session.state, |_| {}).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"(new content)");
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let BlacklistRead::Missing(session) = read(&path) else {
            panic!("expected missing block list");
        };
        let mut state = session.state;
        for _ in 0..3 {
            state.record_outcome(
                "bloomberg.com",
                FetchOutcomeClass::PermanentBlock,
                Some("http status 403"),
                chrono::Utc::now(),
            );
        }
        session
            .writer
            .publish(&state, |_| panic!("unexpected refusal"))
            .unwrap();
        let BlacklistRead::Loaded(loaded) = read(&path) else {
            panic!("saved block list did not load");
        };
        assert_eq!(loaded.state, state);
    }

    #[test]
    fn missing_file_yields_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = default_blacklist_path(dir.path());
        let BlacklistRead::Missing(session) = read(&path) else {
            panic!("expected missing block list");
        };
        assert!(session.state.is_empty());
    }
}
