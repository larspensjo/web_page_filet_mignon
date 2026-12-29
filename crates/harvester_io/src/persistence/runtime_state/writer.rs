//! Publishing the runtime state, and refusing when that could lose history.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use engine_logging::{engine_info, engine_warn};
use harvester_core::PersistenceSnapshot;
use harvester_engine::ensure_output_dir;

use super::migration::{LegacySource, MigrationPoint, SLIM_TEMP_PREFIX};
use super::{PersistedJob, PersistedState, RUNTIME_IO};
use crate::persistence::prepare_synced_ron;

/// Only the startup read can create this capability. Every publication, including
/// a resize, shares the same hydrated state and migration barrier.
pub struct RuntimeStateWriter {
    path: PathBuf,
    pub(super) held: Mutex<HeldState>,
}

pub enum RuntimeWriteNotice {
    Advisory(String),
    Reappeared(String),
}

impl std::fmt::Display for RuntimeWriteNotice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Advisory(message) | Self::Reappeared(message) => formatter.write_str(message),
        }
    }
}

impl From<RuntimeWriteNotice> for harvester_core::Msg {
    fn from(notice: RuntimeWriteNotice) -> Self {
        match notice {
            RuntimeWriteNotice::Advisory(message) => Self::RuntimeStateNotice { message },
            RuntimeWriteNotice::Reappeared(message) => Self::RuntimeStateReappeared { message },
        }
    }
}

enum RuntimePublication {
    Create,
    Replace,
    Refused(String),
}

pub(super) struct HeldState {
    pub(super) state: PersistedState,
    legacy: LegacySource,
    publication: RuntimePublication,
    refusal_reported: bool,
}

impl HeldState {
    pub(super) fn new(state: PersistedState, legacy: LegacySource, missing: bool) -> Self {
        Self {
            state,
            legacy,
            publication: if missing {
                RuntimePublication::Create
            } else {
                RuntimePublication::Replace
            },
            refusal_reported: false,
        }
    }

    pub(super) fn migrate(
        &mut self,
        state_path: &Path,
        checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
        notice: impl FnMut(String),
    ) -> Result<(), String> {
        self.state = self
            .legacy
            .migrate(&self.state, state_path, checkpoint, notice)?;
        Ok(())
    }
}

impl RuntimeStateWriter {
    pub(super) fn new(path: PathBuf, held: HeldState) -> Self {
        Self {
            path,
            held: Mutex::new(held),
        }
    }

    fn write(
        &self,
        mut notice: impl FnMut(RuntimeWriteNotice),
        build: impl FnOnce(&PersistedState) -> PersistedState,
    ) -> Result<(), String> {
        let _guard = RUNTIME_IO.lock().map_err(|e| e.to_string())?;
        let mut held = self.held.lock().map_err(|e| e.to_string())?;
        let state_path = &self.path;
        if let RuntimePublication::Refused(error) = &held.publication {
            return Err(error.clone());
        }
        if !held.state.links_in_store {
            held.migrate(state_path, |_| Ok(()), |message| {
                notice(RuntimeWriteNotice::Advisory(message));
            })
                .inspect_err(|error| {
                    engine_warn!(
                        "[runtime-state] operation=publication-refused path={} migration error={}",
                        state_path.display(),
                        error
                    );
                    if !held.refusal_reported {
                        held.refusal_reported = true;
                        let file = state_path.file_name().unwrap_or_default().to_string_lossy();
                        let reason = error.strip_prefix(&format!("{}: migration ", state_path.display())).unwrap_or(error);
                        notice(RuntimeWriteNotice::Advisory(format!(
                            "History could not be saved because updating {file} to the current format failed ({reason}). \
                             The file was not changed. Each save retries. Restart the Harvester if this persists."
                        )));
                    }
                })?;
        }
        let output_dir = state_path.parent().unwrap_or_else(|| Path::new("."));
        ensure_output_dir(output_dir).map_err(|err| format!("ensure output dir: {err}"))?;
        let state = build(&held.state);
        let pretty = ron::ser::PrettyConfig::new();
        let started = std::time::Instant::now();
        let content = ron::ser::to_string_pretty(&state, pretty)
            .map_err(|err| format!("serialize persisted state: {err}"))?;
        engine_info!(
            "[runtime-state] operation=serialize path={} jobs={} bytes={} elapsed_ms={}",
            state_path.display(),
            state.completed.len(),
            content.len(),
            started.elapsed().as_millis()
        );
        let started = std::time::Instant::now();
        let temp = prepare_runtime_write(state_path, &content)?;
        let first_create = matches!(held.publication, RuntimePublication::Create);
        let published = if first_create {
            temp.persist_noclobber(state_path)
        } else {
            temp.persist(state_path)
        };
        if let Err(failure) = published {
            if first_create && failure.error.kind() == std::io::ErrorKind::AlreadyExists {
                let path = state_path.display();
                let error = format!("{path}: runtime state appeared after startup");
                held.publication = RuntimePublication::Refused(error.clone());
                engine_warn!(
                    "[runtime-state] operation=publication-refused path={path} error={}",
                    failure.error
                );
                let file = state_path.file_name().unwrap_or_default().to_string_lossy();
                notice(RuntimeWriteNotice::Reappeared(format!(
                    "{file} appeared after the Harvester started without it. This session will not \
                     save its history, so the file is kept as it is. Restart the Harvester to load it."
                )));
                return Err(error);
            }
            return Err(format!(
                "{}: publish runtime state: {}",
                state_path.display(),
                failure.error
            ));
        }
        engine_info!(
            "[runtime-state] operation=publish path={} elapsed_ms={}",
            state_path.display(),
            started.elapsed().as_millis()
        );

        held.publication = RuntimePublication::Replace;
        held.state = state;
        Ok(())
    }
    pub fn set_desktop_geometry(
        &self,
        width: i32,
        height: i32,
        notice: impl FnMut(RuntimeWriteNotice),
    ) -> Result<(), String> {
        self.write(notice, |existing| {
            let mut state = existing.clone();
            state.desktop_window_width = Some(width);
            state.desktop_window_height = Some(height);
            state
        })
    }

    pub fn publish(
        &self,
        snapshot: &PersistenceSnapshot,
        notice: impl FnMut(RuntimeWriteNotice),
    ) -> Result<(), String> {
        self.write(notice, |existing| {
            let completed = &snapshot.completed;
            let pending_intake = &snapshot.pending_intake;
            PersistedState {
                links_in_store: true,
                fetch_time_recovery_done: existing.fetch_time_recovery_done
                    || snapshot.fetch_time_recovery_done,
                job_list_mode: snapshot.job_list_mode,
                selected_article_url: snapshot.selected_article_url.clone(),
                completed: completed
                    .iter()
                    .map(|job| PersistedJob {
                        url: job.url.clone(),
                        tokens: job.tokens,
                        bytes: job.bytes,
                        links: vec![],
                        final_url: job
                            .final_url
                            .as_ref()
                            .filter(|url| *url != &job.url)
                            .cloned(),
                        fetched_utc: job.fetched_utc.clone(),
                    })
                    .collect(),
                pending_intake: pending_intake.to_vec(),
                window_width: existing.window_width,
                window_height: existing.window_height,
                desktop_window_width: existing.desktop_window_width,
                desktop_window_height: existing.desktop_window_height,
            }
        })
    }
}
fn prepare_runtime_write(path: &Path, content: &str) -> Result<tempfile::NamedTempFile, String> {
    prepare_synced_ron(path, SLIM_TEMP_PREFIX, content.as_bytes())
}
