//! The one read at startup, its outcomes and the session it hands out.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use engine_logging::engine_warn;
use harvester_core::{RuntimeStateFailure, RuntimeStateSnapshot};

use super::migration::{
    remove_migration_leftovers, verified_backup, LegacySource, LinkWriter, MigrationPoint, Original,
};
use super::writer::{HeldState, RuntimeStateWriter};
use super::{hydrate_snapshot, PersistedState, RUNTIME_IO};
use crate::persistence::read_startup_bytes;

/// Only the three successful outcomes carry a writer. Damaged contents whose
/// backup failed are reported separately as a recovery error.
pub enum RuntimeStateRead {
    Missing(RuntimeSession),
    Loaded(RuntimeSession),
    RecoveredAfterVerifiedBackup(RuntimeSession),
    Unreadable {
        file: String,
        reason: String,
        attempts: usize,
    },
}

#[derive(Debug)]
pub struct RuntimeStateRecoveryFailed {
    pub file: String,
    pub parse_error: String,
    pub backup_error: String,
}

pub struct RuntimeSession {
    pub snapshot: RuntimeStateSnapshot,
    pub notices: Vec<String>,
    pub recovery_needs_persist: bool,
    pub writer: Arc<RuntimeStateWriter>,
}

#[derive(Debug)]
pub struct RuntimeUnavailable {
    pub file: String,
    pub cause: RuntimeStateFailure,
}

pub type RuntimeStartup = Result<RuntimeSession, RuntimeUnavailable>;

pub fn load_runtime_state(path: &Path, output: &Path) -> RuntimeStartup {
    startup_result(read_runtime_state(
        path,
        output,
        |p| fs::read(p),
        std::thread::sleep,
    ))
}

pub(crate) fn startup_result(
    read: Result<RuntimeStateRead, RuntimeStateRecoveryFailed>,
) -> RuntimeStartup {
    match read {
        Ok(
            RuntimeStateRead::Missing(session)
            | RuntimeStateRead::Loaded(session)
            | RuntimeStateRead::RecoveredAfterVerifiedBackup(session),
        ) => Ok(session),
        Ok(RuntimeStateRead::Unreadable { file, reason, .. }) => Err(RuntimeUnavailable {
            file,
            cause: RuntimeStateFailure::Unreadable { reason },
        }),
        Err(RuntimeStateRecoveryFailed {
            file,
            parse_error,
            backup_error,
        }) => Err(RuntimeUnavailable {
            file,
            cause: RuntimeStateFailure::RecoveryFailed {
                parse_error,
                backup_error,
            },
        }),
    }
}

/// Read once under the runtime lock. Only transient I/O errors can cause another attempt.
pub fn read_runtime_state(
    state_path: &Path,
    output: &Path,
    reader: impl FnMut(&Path) -> std::io::Result<Vec<u8>>,
    wait: impl FnMut(Duration),
) -> Result<RuntimeStateRead, RuntimeStateRecoveryFailed> {
    read_with_checkpoint(
        state_path,
        output,
        reader,
        wait,
        |_| Ok(()),
        crate::write_article_links,
    )
}

pub(super) fn read_with_checkpoint(
    state_path: &Path,
    output: &Path,
    reader: impl FnMut(&Path) -> std::io::Result<Vec<u8>>,
    wait: impl FnMut(Duration),
    mut checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
    write_links: LinkWriter,
) -> Result<RuntimeStateRead, RuntimeStateRecoveryFailed> {
    let _guard = RUNTIME_IO.lock().expect("runtime persistence lock");
    let file = state_path
        .strip_prefix(output)
        .unwrap_or(state_path)
        .display()
        .to_string();
    let original = match read_startup_bytes("runtime-state", state_path, reader, wait) {
        Ok(bytes) => bytes.map(Original::new),
        Err((error, attempts)) => {
            return Ok(RuntimeStateRead::Unreadable {
                file,
                reason: error.to_string(),
                attempts,
            });
        }
    };
    let mut notices = Vec::new();
    let mut recovery_backup = None;
    let state = match &original {
        None => PersistedState {
            links_in_store: true,
            ..Default::default()
        },
        Some(original) => match ron::de::from_bytes::<PersistedState>(&original.bytes) {
            Ok(state) => state,
            Err(error) => {
                engine_warn!(
                    "[runtime-state] operation=parse path={} error={}",
                    state_path.display(),
                    error
                );
                let backup = verified_backup(state_path, original, true, &mut checkpoint, |n| {
                    notices.push(n)
                });
                let backup = backup.map_err(|backup_error| {
                    let path = state_path.display();
                    engine_warn!(
                        "[runtime-state] operation=backup path={path} parse_error={error} backup_error={backup_error}"
                    );
                    RuntimeStateRecoveryFailed {
                        file,
                        parse_error: error.to_string(),
                        backup_error,
                    }
                })?;
                recovery_backup = Some(backup);
                PersistedState::default()
            }
        },
    };
    let missing = original.is_none();
    let recovered = recovery_backup.is_some();
    let started_slim = state.links_in_store;
    let legacy = LegacySource::new(original, recovery_backup, write_links);
    // Only the writer's held state ever migrates. No writer exists until this attempt finishes.
    let mut held = HeldState::new(state, legacy, missing);
    if !held.state.links_in_store {
        if let Err(error) = held.migrate(state_path, checkpoint, |n| notices.push(n)) {
            engine_warn!(
                "[runtime-state] operation=startup-migration path={} error={}",
                state_path.display(),
                error
            );
        }
    } else if output.exists() {
        if let Err(error) = remove_migration_leftovers(output)
            .and_then(|_| crate::article_links::remove_partial_links(output))
        {
            engine_warn!(
                "[runtime-state] operation=cleanup path={} error={}",
                state_path.display(),
                error
            );
        }
    }
    // Restore jobs from the verified slim state when migration succeeded. The
    // snapshot's store marker still describes the file read at startup.
    let (mut snapshot, recovery_needs_persist) = hydrate_snapshot(&held.state, state_path, output);
    snapshot.links_in_store = started_slim;
    let writer = Arc::new(RuntimeStateWriter::new(state_path.to_owned(), held));
    let session = RuntimeSession {
        snapshot,
        notices,
        recovery_needs_persist,
        writer,
    };
    Ok(if missing {
        RuntimeStateRead::Missing(session)
    } else if recovered {
        RuntimeStateRead::RecoveredAfterVerifiedBackup(session)
    } else {
        RuntimeStateRead::Loaded(session)
    })
}
