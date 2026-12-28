//! Moving an older state file to the slim format behind a verified backup.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use engine_logging::{engine_info, engine_warn};
use sha2::{Digest, Sha256};

use super::{parsed_legacy_links, PersistedState};

pub(super) const BACKUP_NAME: &str = ".harvester_state.pre-slim.ron";
pub(super) const BACKUP_TEMP_PREFIX: &str = ".harvester_state.pre-slim-partial-";
pub(super) const SLIM_TEMP_PREFIX: &str = ".harvester_state.slim-partial-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MigrationPoint {
    BackupPartial,
    BackupPublished,
    LinkPublished,
    SlimPartial,
    SlimVerified,
}

fn migration_error(path: &Path, step: &str, error: impl std::fmt::Display) -> String {
    format!("{}: migration {step}: {error}", path.display())
}

pub(super) fn pinned_temp(output: &Path, prefix: &str) -> PathBuf {
    output.join(format!(
        "{prefix}{}.ron",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%.9f")
    ))
}

pub(super) fn remove_migration_leftovers(output: &Path) -> Result<(), String> {
    for entry in fs::read_dir(output).map_err(|e| migration_error(output, "list leftovers", e))? {
        let entry = entry.map_err(|e| migration_error(output, "inspect leftover", e))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if [BACKUP_TEMP_PREFIX, SLIM_TEMP_PREFIX]
            .iter()
            .any(|prefix| name.starts_with(prefix))
            && name.ends_with(".ron")
        {
            engine_info!(
                "[runtime-state] migration restart discarding temporary {}",
                entry.path().display()
            );
            fs::remove_file(entry.path())
                .map_err(|e| migration_error(&entry.path(), "remove leftover", e))?;
        }
    }
    Ok(())
}

pub(super) struct Original {
    pub(super) bytes: Vec<u8>,
    hash: [u8; 32],
}
impl Original {
    pub(super) fn new(bytes: Vec<u8>) -> Self {
        Self {
            hash: Sha256::digest(&bytes).into(),
            bytes,
        }
    }
    fn matches(&self, other: &[u8]) -> bool {
        self.bytes.len() == other.len() && self.hash == <[u8; 32]>::from(Sha256::digest(other))
    }
}

pub(super) fn verified_backup(
    state_path: &Path,
    original: &Original,
    unparseable: bool,
    mut checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
    mut notice: impl FnMut(String),
) -> Result<PathBuf, String> {
    let output = state_path.parent().unwrap_or_else(|| Path::new("."));
    let mut backup = output.join(BACKUP_NAME);
    let backup_matches = match fs::symlink_metadata(&backup) {
        Ok(metadata) => {
            !metadata.file_type().is_symlink()
                && fs::read(&backup).is_ok_and(|saved| original.matches(&saved))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(migration_error(&backup, "inspect backup", e)),
    };
    let dated_backup = unparseable || (!backup_matches && fs::symlink_metadata(&backup).is_ok());
    if dated_backup {
        // Timestamp plus collision counter: no backup, including an owner-created one,
        // can be overwritten. This namespace is distinct from disposable partials.
        let timestamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%.9f");
        for suffix in 0_u64.. {
            backup = output.join(format!(
                ".harvester_state.pre-slim-{timestamp}-{suffix}.ron"
            ));
            match fs::symlink_metadata(&backup) {
                Ok(_) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(error) => return Err(migration_error(&backup, "inspect dated backup", error)),
            }
        }
    }
    if !backup_matches || dated_backup {
        let temp = pinned_temp(output, BACKUP_TEMP_PREFIX);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| migration_error(&temp, "create backup", e))?;
        let halfway = original.bytes.len() / 2;
        file.write_all(&original.bytes[..halfway])
            .map_err(|e| migration_error(&temp, "copy backup", e))?;
        checkpoint(MigrationPoint::BackupPartial)?;
        file.write_all(&original.bytes[halfway..])
            .and_then(|_| file.flush())
            .and_then(|_| file.sync_all())
            .map_err(|e| migration_error(&temp, "flush backup", e))?;
        drop(file);
        let copied =
            fs::read(&temp).map_err(|e| migration_error(&temp, "read copied backup", e))?;
        if !original.matches(&copied) {
            return Err(migration_error(
                &temp,
                "verify backup",
                "length or SHA-256 differs",
            ));
        }
        // A backup appearing after the existence check must also survive publication.
        tempfile::TempPath::try_from_path(temp.clone())
            .map_err(|e| migration_error(&temp, "prepare backup rename", e))?
            .persist_noclobber(&backup)
            .map_err(|e| migration_error(&backup, "publish backup", e.error))?;
    }
    if dated_backup {
        let reason = if unparseable {
            "Unreadable runtime state"
        } else {
            "Restored runtime state"
        };
        let message = format!(
            "{reason} preserved in {}; runtime saving continues.",
            backup.file_name().unwrap().to_string_lossy()
        );
        engine_warn!("[runtime-state] path={} {}", state_path.display(), message);
        notice(message);
    }

    Ok(backup)
}

pub(super) type LinkWriter =
    fn(&Path, &str, &[harvester_engine::ExtractedLink]) -> Result<(), String>;

/// What a migration attempt, and every retry, works from: the bytes read at
/// startup and the backup verified against them.
pub(super) struct LegacySource {
    write_links: LinkWriter,
    original: Option<Original>,
    verified_backup: Option<PathBuf>,
}

impl LegacySource {
    pub(super) fn new(
        original: Option<Original>,
        verified_backup: Option<PathBuf>,
        write_links: LinkWriter,
    ) -> Self {
        Self {
            write_links,
            original,
            verified_backup,
        }
    }

    /// Publishes the slim form of `state` and returns it as read back from disk.
    pub(super) fn migrate(
        &mut self,
        state: &PersistedState,
        state_path: &Path,
        mut checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
        notice: impl FnMut(String),
    ) -> Result<PersistedState, String> {
        let started = std::time::Instant::now();
        let output = state_path.parent().unwrap_or_else(|| Path::new("."));
        remove_migration_leftovers(output)?;
        if self.verified_backup.is_none() {
            self.verified_backup = Some(verified_backup(
                state_path,
                self.original
                    .as_ref()
                    .expect("legacy state has original bytes"),
                false,
                &mut checkpoint,
                notice,
            )?);
        }
        checkpoint(MigrationPoint::BackupPublished)?;
        crate::article_links::remove_partial_links(output)?;
        // Read from the verified original, never from a partially rewritten active state.
        let mut articles =
            std::collections::BTreeMap::<String, Vec<harvester_engine::ExtractedLink>>::new();
        for job in &state.completed {
            let legacy_links = parsed_legacy_links(job, state_path);
            if legacy_links.is_empty() {
                continue;
            }
            let links = articles
                .entry(harvester_engine::archive_url_key(&job.url))
                .or_default();
            for link in legacy_links {
                let record = harvester_engine::ExtractedLink {
                    url: link.url.clone(),
                    text: link.text.clone(),
                    kind: link.kind.clone(),
                };
                links.push(record);
            }
        }
        for (url, links) in articles {
            if links.is_empty() {
                continue;
            }
            // Restored snapshots can be older than the link store. Retain all existing
            // records rather than replacing richer session data with the old snapshot.
            let mut merged = match crate::article_links::try_load_article_links(output, &url) {
                Ok(links) => links,
                Err(error) => {
                    engine_warn!(
                        "[runtime-state] retain unreadable link file url={} output={} error={}",
                        url,
                        output.display(),
                        error
                    );
                    // The verified backup retains this article's legacy links.
                    continue;
                }
            };
            for link in links {
                if !merged.contains(&link) {
                    merged.push(link);
                }
            }
            (self.write_links)(output, &url, &merged)
                .map_err(|e| migration_error(state_path, &format!("write links url={url}"), e))?;
            checkpoint(MigrationPoint::LinkPublished)?;
        }
        let mut state = state.clone();
        state.links_in_store = true;
        let slim = ron::ser::to_string_pretty(&state, ron::ser::PrettyConfig::new())
            .map_err(|e| migration_error(state_path, "serialize slim state", e))?;
        let temp = pinned_temp(output, SLIM_TEMP_PREFIX);
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| migration_error(&temp, "create slim temporary", e))?;
        let bytes = slim.as_bytes();
        let halfway = bytes.len() / 2;
        file.write_all(&bytes[..halfway])
            .map_err(|e| migration_error(&temp, "write slim state", e))?;
        checkpoint(MigrationPoint::SlimPartial)?;
        file.write_all(&bytes[halfway..])
            .and_then(|_| file.flush())
            .and_then(|_| file.sync_all())
            .map_err(|e| migration_error(&temp, "flush slim state", e))?;
        drop(file);
        let verified: PersistedState = ron::de::from_bytes(
            &fs::read(&temp).map_err(|e| migration_error(&temp, "read slim state", e))?,
        )
        .map_err(|e| migration_error(&temp, "verify slim state loads", e))?;
        if !verified.links_in_store {
            return Err(migration_error(
                &temp,
                "verify slim state",
                "missing store marker",
            ));
        }
        checkpoint(MigrationPoint::SlimVerified)?;
        fs::rename(&temp, state_path)
            .map_err(|e| migration_error(state_path, "replace active state", e))?;
        engine_info!(
            "[runtime-state] migration complete path={} jobs={} backup={} elapsed_ms={}",
            state_path.display(),
            state.completed.len(),
            self.verified_backup
                .as_ref()
                .expect("verified migration backup")
                .display(),
            started.elapsed().as_millis()
        );

        Ok(verified)
    }
}
