use std::fs;
use std::path::{Path, PathBuf};

use engine_logging::{engine_info, engine_warn};
use harvester_core::morning_archive::{
    merge_portfolio_record, BriefingCheckpoint, CheckpointWrite, PortfolioRecord,
};
use harvester_core::{CompletedJobSnapshot, LinkSnapshotRecord};
use harvester_core::{PersistenceSnapshot, RuntimeStateFailure, RuntimeStateSnapshot};
use harvester_engine::{ensure_output_dir, AtomicFileWriter};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedJob {
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    final_url: Option<String>,
    tokens: Option<u32>,
    bytes: Option<u64>,
    #[serde(default, skip_serializing)]
    links: Vec<Box<ron::value::RawValue>>,
    #[serde(default)]
    fetched_utc: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedLink {
    url: String,
    #[serde(default)]
    downloaded_path: Option<String>,
    #[serde(default, alias = "anchor_text")]
    text: Option<String>,
    #[serde(default = "hyperlink_kind")]
    kind: harvester_engine::LinkKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedState {
    completed: Vec<PersistedJob>,
    #[serde(default)]
    links_in_store: bool,
    #[serde(default)]
    fetch_time_recovery_done: bool,
    #[serde(default)]
    job_list_mode: Option<harvester_core::JobListMode>,
    #[serde(default)]
    selected_article_url: Option<String>,
    #[serde(default)]
    pending_intake: Vec<String>,
    #[serde(default)]
    window_width: Option<i32>,
    #[serde(default)]
    window_height: Option<i32>,
    #[serde(default)]
    desktop_window_width: Option<i32>,
    #[serde(default)]
    desktop_window_height: Option<i32>,
}

#[cfg(test)]
use harvester_core::SlimJobRecord;
fn parsed_legacy_links(job: &PersistedJob, path: &Path) -> Vec<PersistedLink> {
    job.links.iter().enumerate().filter_map(|(index, raw)| {
        match ron::from_str::<PersistedLink>(raw.get_ron()) {
            Ok(link) => Some(link),
            Err(error) => {
                engine_warn!("[runtime-state] migration skip malformed link path={} article={} record={} error={}", path.display(), job.url, index, error);
                None
            }
        }
    }).collect()
}

fn hyperlink_kind() -> harvester_engine::LinkKind {
    harvester_engine::LinkKind::Hyperlink
}

static RUNTIME_IO: Mutex<()> = Mutex::new(());
const BACKUP_NAME: &str = ".harvester_state.pre-slim.ron";
const BACKUP_TEMP_PREFIX: &str = ".harvester_state.pre-slim-partial-";
const SLIM_TEMP_PREFIX: &str = ".harvester_state.slim-partial-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MigrationPoint {
    BackupPartial,
    BackupPublished,
    LinkPublished,
    SlimPartial,
    SlimVerified,
}

fn migration_error(path: &Path, step: &str, error: impl std::fmt::Display) -> String {
    format!("{}: migration {step}: {error}", path.display())
}

fn pinned_temp(output: &Path, prefix: &str) -> PathBuf {
    output.join(format!(
        "{prefix}{}.ron",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%.9f")
    ))
}

fn remove_migration_leftovers(output: &Path) -> Result<(), String> {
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

struct Original {
    bytes: Vec<u8>,
    hash: [u8; 32],
}
impl Original {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            hash: Sha256::digest(&bytes).into(),
            bytes,
        }
    }
    fn matches(&self, other: &[u8]) -> bool {
        self.bytes.len() == other.len() && self.hash == <[u8; 32]>::from(Sha256::digest(other))
    }
}

fn verified_backup(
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

pub struct StartupPersistence {
    pub runtime: RuntimeStartup,
    pub blacklist: crate::BlacklistStartup,
}

#[derive(Clone)]
pub struct PersistenceWriters {
    pub runtime: Option<Arc<RuntimeStateWriter>>,
    pub blacklist: Option<Arc<crate::BlacklistWriter>>,
}

impl StartupPersistence {
    pub fn writers(&self) -> PersistenceWriters {
        PersistenceWriters {
            runtime: self
                .runtime
                .as_ref()
                .ok()
                .map(|session| session.writer.clone()),
            blacklist: self
                .blacklist
                .as_ref()
                .ok()
                .and_then(crate::BlacklistRead::writer),
        }
    }
}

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

fn read_with_checkpoint(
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
    let mut writer = RuntimeStateWriter {
        path: state_path.to_owned(),
        held: Mutex::new(HeldState {
            state,
            original,
            verified_backup: recovery_backup,
            publication: if missing {
                RuntimePublication::Create
            } else {
                RuntimePublication::Replace
            },
            refusal_reported: false,
            write_links,
        }),
    };
    // Only the writer ever migrates. It remains unpublished until this attempt finishes.
    let held = writer.held.get_mut().expect("new writer lock");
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
    let writer = Arc::new(writer);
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

fn hydrate_snapshot(
    state: &PersistedState,
    state_path: &Path,
    output: &Path,
) -> (RuntimeStateSnapshot, bool) {
    let mut recovery_done = state.fetch_time_recovery_done;
    let mut jobs: Vec<CompletedJobSnapshot> = state
        .completed
        .iter()
        .map(|job| {
            let links = parsed_legacy_links(job, state_path)
                .into_iter()
                .map(|link| LinkSnapshotRecord {
                    url: link.url,
                    downloaded_path: sanitize_downloaded_path(link.downloaded_path),
                })
                .collect();
            CompletedJobSnapshot {
                url: job.url.clone(),
                final_url: job.final_url.clone(),
                tokens: job.tokens,
                bytes: job.bytes,
                links,
                fetched_utc: job.fetched_utc.clone(),
            }
        })
        .collect();

    if !recovery_done && jobs.iter().any(|job| job.fetched_utc.is_none()) {
        match harvester_engine::CorpusScanIndex::default().fetch_times(output) {
            Ok(times) => {
                recovery_done = true;
                let mut recovered = 0;
                for job in &mut jobs {
                    if job.fetched_utc.is_none() {
                        job.fetched_utc = times
                            .get(&harvester_engine::archive_url_key(&job.url))
                            .cloned();
                        recovered += usize::from(job.fetched_utc.is_some());
                    }
                }
                engine_info!(
                    "[runtime-state] fetch-time recovery path={} recovered={} remaining_hidden={}",
                    state_path.display(),
                    recovered,
                    jobs.iter().filter(|job| job.fetched_utc.is_none()).count()
                );
            }
            Err(e) => engine_warn!(
                "[runtime-state] fetch-time scan output={} error={}",
                output.display(),
                e
            ),
        }
    } else if !recovery_done {
        recovery_done = true;
    }

    (
        RuntimeStateSnapshot {
            jobs,
            pending_intake: state.pending_intake.clone(),
            fetch_time_recovery_done: state.fetch_time_recovery_done,
            job_list_mode: state.job_list_mode,
            selected_article_url: state.selected_article_url.clone(),
            window_size: state.window_width.zip(state.window_height),
            desktop_window_size: state.desktop_window_width.zip(state.desktop_window_height),
            links_in_store: state.links_in_store,
        },
        recovery_done && !state.fetch_time_recovery_done,
    )
}

/// Only the startup read can create this capability. Every publication, including
/// a resize, shares the same hydrated state and migration barrier.
pub struct RuntimeStateWriter {
    path: PathBuf,
    held: Mutex<HeldState>,
}
type LinkWriter = fn(&Path, &str, &[harvester_engine::ExtractedLink]) -> Result<(), String>;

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

struct HeldState {
    write_links: LinkWriter,
    state: PersistedState,
    original: Option<Original>,
    verified_backup: Option<PathBuf>,
    publication: RuntimePublication,
    refusal_reported: bool,
}
impl HeldState {
    fn migrate(
        &mut self,
        state_path: &Path,
        mut checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
        notice: impl FnMut(String),
    ) -> Result<(), String> {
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
        let state = &self.state;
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

        self.state = verified;
        Ok(())
    }
}

impl RuntimeStateWriter {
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

fn sanitize_downloaded_path(path: Option<String>) -> Option<String> {
    match path {
        Some(value) if is_safe_downloaded_path(&value) => Some(value),
        Some(value) => {
            engine_warn!("Discarding unsafe persisted downloaded_path: {}", value);
            None
        }
        None => None,
    }
}

fn is_safe_downloaded_path(value: &str) -> bool {
    if value.contains("..") {
        return false;
    }
    if value.starts_with('/') || value.starts_with('\\') {
        return false;
    }
    let mut chars = value.chars();
    if let (Some(first), Some(second)) = (chars.next(), chars.next()) {
        if first.is_ascii_alphabetic() && second == ':' {
            return false;
        }
    }
    true
}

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

pub(crate) fn blank_ron_contains_nul(bytes: &[u8]) -> Option<bool> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes
        .iter()
        .all(|&byte| matches!(byte, b'\0' | b'\t'..=b'\r' | b' '))
        .then(|| bytes.contains(&0))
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

#[cfg(test)]
pub(crate) fn loaded(path: &Path) -> RuntimeSession {
    match read_runtime_state(
        path,
        path.parent().unwrap(),
        |p| fs::read(p),
        std::thread::sleep,
    )
    .unwrap()
    {
        RuntimeStateRead::Loaded(session) => session,
        _ => panic!("expected a readable state at {}", path.display()),
    }
}

#[cfg(test)]
fn pending_legacy_session(path: &Path) -> RuntimeSession {
    // Legacy paths are visible to the reducer only while migration is pending.
    startup_result(read_with_checkpoint(
        path,
        path.parent().unwrap(),
        |p| fs::read(p),
        |_| {},
        |point| match point {
            MigrationPoint::BackupPublished => Err("defer migration until first save".into()),
            _ => Ok(()),
        },
        crate::write_article_links,
    ))
    .unwrap()
}

#[cfg(test)]
fn session(path: &Path) -> RuntimeSession {
    load_runtime_state(path, path.parent().unwrap()).unwrap()
}

#[cfg(test)]
fn publish(
    session: &RuntimeSession,
    jobs: &[SlimJobRecord],
    pending: &[String],
) -> Result<(), String> {
    let state = &session.snapshot;
    session.writer.publish(
        &PersistenceSnapshot {
            completed: jobs.to_vec(),
            pending_intake: pending.to_vec(),
            blacklist: Default::default(),
            fetch_time_recovery_done: state.fetch_time_recovery_done,
            job_list_mode: state.job_list_mode,
            selected_article_url: state.selected_article_url.clone(),
        },
        |_| {},
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_scale_saves_are_bounded_and_do_not_recover_or_read_backups() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let jobs: Vec<_> = (0..12_000)
            .map(|i| SlimJobRecord {
                url: format!("https://example.com/article/{i}"),
                tokens: Some(123),
                bytes: Some(456),
                final_url: None,
                fetched_utc: Some("2026-10-01T00:00:00Z".into()),
            })
            .collect();
        let runtime = session(&path);
        publish(&runtime, &jobs, &[]).unwrap();
        // These would be removed by migration recovery. Normal snapshots must
        // leave both namespaces alone, even with a large existing link store.
        let leftover = dir.path().join(format!("{SLIM_TEMP_PREFIX}sentinel.ron"));
        fs::write(&leftover, "retain").unwrap();
        let store = dir.path().join(".article_links");
        fs::create_dir(&store).unwrap();
        for i in 0..12_000 {
            fs::write(store.join(format!("{i}.json")), "[]").unwrap();
        }
        let partial = store.join(".partial-sentinel");
        fs::write(&partial, "retain").unwrap();
        let backup = dir.path().join(BACKUP_NAME);
        fs::write(&backup, "owner backup").unwrap();
        #[cfg(windows)]
        let _exclusive_backup = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&backup)
                .unwrap()
        };
        let started = std::time::Instant::now();
        for _ in 0..2 {
            publish(&runtime, &jobs, &[]).unwrap();
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "two slim saves exceeded the old single-save baseline: {:?}",
            started.elapsed()
        );
        assert!(leftover.exists());
        assert!(partial.exists());
        assert_eq!(
            crate::persistence::loaded(&path).snapshot.jobs.len(),
            jobs.len()
        );
    }
    use std::fs;
    use tempfile::tempdir;

    fn write_state(dir: &Path, content: &str) {
        let path = dir.join(".harvester_state.ron");
        fs::write(&path, content).expect("write state");
    }

    fn state_path(dir: &Path) -> PathBuf {
        dir.join(".harvester_state.ron")
    }

    #[test]
    fn load_state_without_links_still_parses_snapshot() {
        let temp = tempdir().expect("tempdir");
        let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
    ),
  ],
)
"#;

        write_state(temp.path(), content);

        let snapshot = crate::persistence::loaded(&state_path(temp.path()))
            .snapshot
            .jobs;
        assert_eq!(snapshot.len(), 1);
        assert!(snapshot[0].links.is_empty());
        assert_eq!(snapshot[0].final_url, None);
        assert!(crate::persistence::loaded(&state_path(temp.path()))
            .snapshot
            .pending_intake
            .is_empty());
    }

    #[test]
    fn completed_job_final_url_survives_a_runtime_state_roundtrip() {
        use harvester_core::{update, AppState, Effect, JobResultKind, Msg};

        let temp = tempdir().unwrap();
        let path = state_path(temp.path());
        let requested = "https://example.com/requested";
        let final_url = "https://example.com/final?article=214";
        let unchanged = "https://example.com/unchanged";
        write_state(
            temp.path(),
            &format!(
                r#"(completed: [(url: "{requested}", tokens: None, bytes: None, final_url: Some("{final_url}"))])"#
            ),
        );
        let runtime = loaded(&path);
        let jobs = runtime.snapshot.jobs.clone();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].url, requested);
        assert_eq!(jobs[0].final_url.as_deref(), Some(final_url));
        let (restored, _) = update(AppState::new(), Msg::RestoreCompletedJobs(jobs.clone()));
        let (state, _) = update(restored, Msg::InputChanged(unchanged.into()));
        let (state, effects) = update(state, Msg::UrlsSubmitted);
        let job_id = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
                _ => None,
            })
            .expect("unchanged URL is enqueued");
        let (state, _) = update(
            state,
            Msg::JobDone {
                job_id,
                result: JobResultKind::Success,
                extracted_links: Vec::new(),
                fetched_utc: None,
                final_url: Some(unchanged.into()),
            },
        );
        let mut slim = state.slim_completed_jobs_snapshot();
        let unchanged_job = slim.iter_mut().find(|job| job.url == unchanged).unwrap();
        assert_eq!(unchanged_job.final_url, None);
        // Older snapshots can carry a redundant final URL. Omit it on save too.
        unchanged_job.final_url = Some(unchanged.into());
        publish(&runtime, &slim, &[]).unwrap();
        let saved = crate::persistence::loaded(&path).snapshot.jobs;
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0], jobs[0]);
        assert_eq!(saved[1].url, unchanged);
        assert_eq!(saved[1].final_url, None);

        #[derive(serde::Deserialize)]
        struct LegacyState {
            completed: Vec<LegacyJob>,
        }
        #[derive(serde::Deserialize)]
        struct LegacyJob {
            url: String,
        }
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content.matches("final_url:").count(), 1);
        let legacy: LegacyState = ron::from_str(&content).unwrap();
        assert_eq!(legacy.completed[0].url, requested);
        assert_eq!(legacy.completed[1].url, unchanged);
    }

    #[test]
    fn pending_intake_roundtrips_in_runtime_state() {
        let temp = tempdir().expect("tempdir");
        let path = state_path(temp.path());
        let jobs = vec![CompletedJobSnapshot {
            url: "https://example.com/completed".to_string(),
            tokens: Some(10),
            bytes: Some(512),
            links: vec![],
            final_url: None,
            fetched_utc: None,
        }];
        let pending = vec!["https://example.com/pending".to_string()];

        publish(&session(&path), &slim(&jobs), &pending).expect("persist snapshot");

        assert_eq!(
            crate::persistence::loaded(&path).snapshot.pending_intake,
            pending
        );
        assert_eq!(crate::persistence::loaded(&path).snapshot.jobs, jobs);
    }

    #[test]
    fn link_store_roundtrips_links_and_runtime_state_stays_slim() {
        let temp = tempdir().expect("tempdir");
        let snapshot = vec![CompletedJobSnapshot {
            url: "https://example.com".to_string(),
            tokens: Some(10),
            bytes: Some(512),
            links: vec![
                LinkSnapshotRecord {
                    url: "https://a".to_string(),
                    downloaded_path: None,
                },
                LinkSnapshotRecord {
                    url: "https://b".to_string(),
                    downloaded_path: Some("linked/alpha.md".to_string()),
                },
            ],
            final_url: None,
            fetched_utc: None,
        }];

        let links = snapshot[0]
            .links
            .iter()
            .map(|link| harvester_engine::ExtractedLink {
                url: link.url.clone(),
                text: None,
                kind: hyperlink_kind(),
            })
            .collect::<Vec<_>>();
        crate::write_article_links(temp.path(), &snapshot[0].url, &links).unwrap();
        publish(&session(&state_path(temp.path())), &slim(&snapshot), &[]).unwrap();
        let loaded = crate::persistence::loaded(&state_path(temp.path()))
            .snapshot
            .jobs;

        assert_eq!(loaded[0].url, snapshot[0].url);
        assert!(loaded[0].links.is_empty());
        assert_eq!(
            crate::load_article_links(temp.path(), &snapshot[0].url),
            links
        );
    }

    #[test]
    fn load_state_without_window_size_deserializes_to_none() {
        let temp = tempdir().expect("tempdir");
        let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
    ),
  ],
)
"#;
        write_state(temp.path(), content);
        let path = state_path(temp.path());
        let text = fs::read_to_string(&path).unwrap();
        let state: super::PersistedState = ron::from_str(&text).unwrap();
        let runtime = loaded(&path);
        assert!(runtime.snapshot.window_size.is_none());
        assert!(runtime.snapshot.desktop_window_size.is_none());
        assert_eq!(state.window_width, None);
        assert_eq!(state.window_height, None);
        assert_eq!(state.desktop_window_width, None);
        assert_eq!(state.desktop_window_height, None);
    }

    #[test]
    fn legacy_pre_triage_overrides_are_ignored_on_read() {
        let temp = tempdir().expect("tempdir");
        write_state(
            temp.path(),
            include_str!("../fixtures/legacy_pre_triage_overrides.ron"),
        );
        let path = state_path(temp.path());

        let completed = crate::persistence::loaded(&path).snapshot.jobs;
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].url, "https://example.com/completed");
        assert_eq!(
            {
                let state: PersistedState =
                    ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
                state.window_width.zip(state.window_height)
            },
            Some((1200, 900))
        );
    }

    #[test]
    fn persist_runtime_state_preserves_window_size() {
        let temp = tempdir().expect("tempdir");
        let path = state_path(temp.path());
        write_state(
            temp.path(),
            "(completed: [], window_width: Some(1200), window_height: Some(900))",
        );
        let jobs = vec![CompletedJobSnapshot {
            url: "https://example.com".to_string(),
            tokens: Some(10),
            bytes: Some(512),
            links: vec![],
            final_url: None,
            fetched_utc: None,
        }];
        publish(&session(&path), &slim(&jobs), &[]).unwrap();
        let loaded_size = {
            let state: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            state.window_width.zip(state.window_height)
        };
        assert_eq!(loaded_size, Some((1200, 900)));
    }

    #[test]
    fn desktop_window_size_roundtrips_without_changing_legacy_window_size() {
        let temp = tempdir().expect("tempdir");
        let path = state_path(temp.path());
        write_state(
            temp.path(),
            "(completed: [], window_width: Some(1200), window_height: Some(900))",
        );

        loaded(&path)
            .writer
            .set_desktop_geometry(960, 720, |_| {})
            .unwrap();

        assert_eq!(
            {
                let state: PersistedState =
                    ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
                state.window_width.zip(state.window_height)
            },
            Some((1200, 900))
        );
        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((960, 720))
        );
    }

    #[test]
    fn persist_runtime_state_preserves_desktop_window_size() {
        let temp = tempdir().expect("tempdir");
        let path = state_path(temp.path());
        let runtime = session(&path);
        runtime
            .writer
            .set_desktop_geometry(1200, 900, |_| {})
            .unwrap();
        let jobs = vec![CompletedJobSnapshot {
            url: "https://example.com".to_string(),
            tokens: Some(10),
            bytes: Some(512),
            links: vec![],
            final_url: None,
            fetched_utc: None,
        }];

        publish(&runtime, &slim(&jobs), &[]).unwrap();

        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((1200, 900))
        );
    }

    #[test]
    fn load_state_discards_poisoned_downloaded_path() {
        let temp = tempdir().expect("tempdir");
        let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
      links: [
        (
          url: "https://attacker.com",
          downloaded_path: Some("../../etc/passwd"),
        ),
      ],
    ),
  ],
)
"#;

        write_state(temp.path(), content);

        let snapshot = crate::persistence::pending_legacy_session(&state_path(temp.path()))
            .snapshot
            .jobs;
        assert_eq!(snapshot.len(), 1);
        assert!(snapshot[0].links.len() == 1);
        assert!(snapshot[0].links[0].downloaded_path.is_none());
    }
}

#[cfg(test)]
mod compatibility_tests {
    use super::*;

    #[test]
    fn old_link_paths_load_but_runtime_saves_drop_them_and_preserve_geometry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        fs::write(&path, r#"(completed: [(url: "https://example.com/article", tokens: Some(42), bytes: Some(1024), links: [(url: "https://example.com/link", downloaded_path: Some("linked/old.md"))], fetched_utc: Some("2026-09-20T09:15:00Z"))], window_width: Some(1280), window_height: Some(800), desktop_window_width: Some(1512), desktop_window_height: Some(982))"#).unwrap();
        let runtime = pending_legacy_session(&path);
        let loaded = runtime.snapshot.jobs.clone();
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].links[0].downloaded_path.as_deref(),
            Some("linked/old.md")
        );
        let (state, _) = harvester_core::update(
            harvester_core::AppState::new(),
            harvester_core::Msg::RestoreCompletedJobs(loaded),
        );
        let (state, _) =
            harvester_core::update(state, harvester_core::Msg::JobSelected { job_id: 1 });
        assert_eq!(
            state.view().desktop_job_list.selected_job.unwrap().links[0].url,
            "https://example.com/link"
        );
        let snapshot = state.completed_jobs_snapshot();
        assert!(snapshot[0].links[0].downloaded_path.is_none());
        publish(&runtime, &slim(&snapshot), &[]).unwrap();
        assert!(crate::persistence::loaded(&path).snapshot.jobs[0]
            .links
            .is_empty());
        assert_eq!(
            crate::load_article_links(dir.path(), &snapshot[0].url)[0].url,
            snapshot[0].links[0].url
        );
        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((1512, 982))
        );
        let persisted: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            persisted.window_width.zip(persisted.window_height),
            Some((1280, 800))
        );
    }

    #[test]
    fn runtime_save_ignores_old_completed_payload_and_preserves_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        fs::write(&path,r#"(completed: [],links_in_store:true,pending_intake:["https://pending.example"],desktop_window_width:Some(960),desktop_window_height:Some(720))"#).unwrap();
        let runtime = loaded(&path);
        // A malformed replacement after hydration cannot change the held settings.
        fs::write(&path, r#"(completed: "not a job collection", links_in_store: true, pending_intake: ["https://pending.example"], desktop_window_width: Some(960), desktop_window_height: Some(720))"#).unwrap();
        let completed = vec![CompletedJobSnapshot {
            url: "https://new.example/article".into(),
            tokens: Some(42),
            bytes: Some(1024),
            links: vec![LinkSnapshotRecord {
                url: "https://new.example/link".into(),
                downloaded_path: None,
            }],
            final_url: None,
            fetched_utc: Some("2026-09-20T09:15:00Z".into()),
        }];

        publish(
            &runtime,
            &slim(&completed),
            &runtime.snapshot.pending_intake,
        )
        .unwrap();
        let loaded = crate::persistence::loaded(&path).snapshot.jobs;
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].url, completed[0].url);
        assert!(loaded[0].links.is_empty());
        assert_eq!(
            crate::persistence::loaded(&path).snapshot.pending_intake,
            vec!["https://pending.example"]
        );
        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((960, 720))
        );

        publish(&runtime, &slim(&completed), &[]).unwrap();
        assert!(crate::persistence::loaded(&path)
            .snapshot
            .pending_intake
            .is_empty());
        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((960, 720))
        );
    }
}

#[cfg(test)]
fn slim(jobs: &[CompletedJobSnapshot]) -> Vec<SlimJobRecord> {
    jobs.iter()
        .map(|job| SlimJobRecord {
            url: job.url.clone(),
            tokens: job.tokens,
            bytes: job.bytes,
            final_url: job.final_url.clone(),
            fetched_utc: job.fetched_utc.clone(),
        })
        .collect()
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    const ORIGINAL: &str = r#"(completed: [
        (url: "https://example.com/a", tokens: Some(12), bytes: Some(240), fetched_utc: Some("2026-09-20T09:15:00Z"), links: [(url: "https://example.com/link-a", downloaded_path: Some("../../ignored.md"), text: Some("Read more"), kind: Hyperlink)]),
        (url: "https://example.com/b", tokens: None, bytes: None, links: [(url: "https://example.com/image", downloaded_path: None, kind: Image)])
    ], pending_intake: ["https://example.com/pending"], window_width: Some(1280), window_height: Some(800), desktop_window_width: Some(1512), desktop_window_height: Some(982))"#;

    fn original(dir: &Path) -> PathBuf {
        let path = dir.join(".harvester_state.ron");
        fs::write(&path, ORIGINAL).unwrap();
        path
    }

    #[test]
    fn unparseable_state_without_verified_backup_reports_recovery_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        fs::write(&path, b"broken").unwrap();
        let result = read_with_checkpoint(
            &path,
            dir.path(),
            |p| fs::read(p),
            |_| panic!("retried parse error"),
            |point| {
                if point == MigrationPoint::BackupPartial {
                    Err("backup blocked".into())
                } else {
                    Ok(())
                }
            },
            crate::write_article_links,
        );
        let Err(failure) = result else {
            panic!("backup failure allowed saving")
        };
        assert_eq!(failure.file, ".harvester_state.ron");
        assert_eq!(
            failure.parse_error,
            ron::de::from_bytes::<PersistedState>(b"broken")
                .unwrap_err()
                .to_string()
        );
        assert_eq!(failure.backup_error, "backup blocked");
        assert!(startup_result(Err(failure)).is_err());
        assert_eq!(fs::read(path).unwrap(), b"broken");
    }

    fn blocked_migration(dir: &Path) -> (PathBuf, PathBuf, RuntimeSession) {
        let path = original(dir);
        let blocker = dir.join("block-write");
        fs::write(&blocker, b"blocked").unwrap();
        let runtime = startup_result(read_with_checkpoint(
            &path,
            dir,
            |p| fs::read(p),
            |_| {},
            |_| Ok(()),
            |output, url, links| {
                if output.join("block-write").exists() {
                    return Err("link store write failed".into());
                }
                crate::write_article_links(output, url, links)
            },
        ))
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
        (path, blocker, runtime)
    }

    #[test]
    fn missing_runtime_state_refuses_saves_after_history_reappears() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let runtime = session(&path);
        fs::write(&path, ORIGINAL).unwrap();
        let snapshot = PersistenceSnapshot::from_history(&runtime.snapshot);
        let mut notices = Vec::new();
        for _ in 0..2 {
            let saved = runtime
                .writer
                .publish(&snapshot, |message| notices.push(message));
            assert!(
                fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
                "publication overwrote history that appeared after startup"
            );
            assert!(saved.is_err());
        }
        assert!(runtime
            .writer
            .set_desktop_geometry(990, 700, |message| notices.push(message))
            .is_err());
        assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
        fs::remove_file(&path).unwrap();
        assert!(runtime
            .writer
            .publish(&snapshot, |message| notices.push(message))
            .is_err());
        assert!(!path.exists());
        assert_eq!(notices.len(), 1);
        let RuntimeWriteNotice::Reappeared(message) = &notices[0] else {
            panic!("expected a permanent runtime-state refusal");
        };
        assert!(message.contains(".harvester_state.ron appeared"));
        assert!(message.contains("Restart the Harvester"));
    }

    #[test]
    fn missing_runtime_state_creates_then_replaces_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let runtime = session(&path);
        assert!(!path.exists());

        let first = "https://example.com/first".to_owned();
        publish(&runtime, &[], std::slice::from_ref(&first)).unwrap();
        assert_eq!(loaded(&path).snapshot.pending_intake, [first]);

        let second = "https://example.com/second".to_owned();
        publish(&runtime, &[], std::slice::from_ref(&second)).unwrap();
        assert_eq!(loaded(&path).snapshot.pending_intake, [second]);
    }

    #[test]
    fn migration_retains_malformed_link_file_and_allows_publication() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let link = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
        fs::write(&link, b"broken json").unwrap();
        let session = loaded(&path);
        let migrated: PersistedState = ron::de::from_bytes(&fs::read(&path).unwrap()).unwrap();
        assert!(
            migrated.links_in_store,
            "malformed link file blocked migration"
        );
        assert_eq!(
            fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
            ORIGINAL.as_bytes()
        );
        assert_eq!(
            crate::load_article_links(dir.path(), "https://example.com/b")[0].url,
            "https://example.com/image"
        );
        publish(
            &session,
            &slim(&session.snapshot.jobs),
            &["https://example.com/new".into()],
        )
        .unwrap();
        assert_eq!(
            loaded(&path).snapshot.pending_intake,
            ["https://example.com/new"]
        );
        assert_eq!(fs::read(link).unwrap(), b"broken json");
    }

    #[test]
    fn migration_retries_reuse_one_verified_dated_backup() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(BACKUP_NAME), b"owner backup").unwrap();
        let (path, _, session) = blocked_migration(dir.path());
        let snapshot = PersistenceSnapshot::from_history(&session.snapshot);
        let mut notices = session.notices;
        for _ in 0..2 {
            let error = session
                .writer
                .publish(&snapshot, |notice| notices.push(notice.to_string()))
                .unwrap_err();
            assert!(error.contains("link store write failed"));
        }
        let dated = dated_backups(dir.path());
        assert_eq!(
            dated.len(),
            1,
            "migration retries created extra dated backups"
        );
        assert_eq!(fs::read(&dated[0]).unwrap(), ORIGINAL.as_bytes());
        assert_eq!(fs::read(path).unwrap(), ORIGINAL.as_bytes());
        assert_eq!(
            fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
            b"owner backup"
        );
        let backups: Vec<_> = notices
            .iter()
            .filter(|n| n.contains(".pre-slim-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert!(backups[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
    }

    #[test]
    fn refused_flush_notifies_reducer_once_and_retries_until_saved() {
        let dir = tempfile::tempdir().unwrap();
        let (path, blocker, session) = blocked_migration(dir.path());
        let mut snapshot = PersistenceSnapshot::from_history(&session.snapshot);
        snapshot.pending_intake = vec!["https://example.com/new".into()];
        let (sender, messages) = std::sync::mpsc::channel();
        let (flushed, flushes) = std::sync::mpsc::channel();
        let blacklist = dir.path().join(".domain_blacklist.ron");
        let mut worker = crate::PersistenceWorker::new_with_file_write_observer(
            PersistenceWriters {
                runtime: Some(session.writer),
                blacklist: crate::load_blacklist(&blacklist).unwrap().writer(),
            },
            path.clone(),
            Arc::new(move |written, _, _| {
                // Blacklist publication follows each runtime attempt, even a refusal.
                if written == blacklist {
                    flushed.send(()).unwrap();
                }
            }),
        );
        worker.set_message_sender(sender);
        for _ in 0..2 {
            worker.enqueue(snapshot.clone());
            flushes.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
        }
        let notices: Vec<_> = messages.try_iter().collect();
        assert_eq!(notices.len(), 1, "expected one migration refusal notice");
        let (state, effects) = harvester_core::update(
            harvester_core::AppState::new(),
            notices.into_iter().next().unwrap(),
        );
        assert!(effects.is_empty());
        let view = state.view();
        assert!(view.add_urls_enabled && view.run_enabled && view.archive_enabled);
        let header = view.checkpoint_status_message.unwrap();
        assert!(header.contains(".harvester_state.ron"));
        assert!(header.contains("link store write failed"));
        assert!(header.contains("Each save retries"));
        assert!(!header.ends_with("runtime saving continues."));
        fs::remove_file(blocker).unwrap();
        worker.enqueue(snapshot);
        worker.shutdown();
        assert!(messages.try_recv().is_err());
        let saved = loaded(&path).snapshot;
        assert!(saved.links_in_store);
        assert_eq!(saved.pending_intake, ["https://example.com/new"]);
        assert_eq!(
            crate::load_article_links(dir.path(), "https://example.com/a")[0].url,
            "https://example.com/link-a"
        );
    }

    #[test]
    fn missing_runtime_state_worker_notifies_reducer_once_when_history_reappears() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let runtime = session(&path);
        fs::write(&path, ORIGINAL).unwrap();
        let snapshot = PersistenceSnapshot::from_history(&runtime.snapshot);
        let (sender, messages) = std::sync::mpsc::channel();
        let (flushed, flushes) = std::sync::mpsc::channel();
        let blacklist = dir.path().join(".domain_blacklist.ron");
        let mut worker = crate::PersistenceWorker::new_with_file_write_observer(
            PersistenceWriters {
                runtime: Some(runtime.writer),
                blacklist: crate::load_blacklist(&blacklist).unwrap().writer(),
            },
            path.clone(),
            Arc::new(move |written, _, _| {
                if written == blacklist {
                    flushed.send(()).unwrap();
                }
            }),
        );
        worker.set_message_sender(sender);
        for _ in 0..2 {
            worker.enqueue(snapshot.clone());
            flushes.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        worker.shutdown();
        let notices: Vec<_> = messages.try_iter().collect();
        assert_eq!(notices.len(), 1, "expected one restored-history notice");
        let (state, effects) = harvester_core::update(
            harvester_core::AppState::new(),
            notices.into_iter().next().unwrap(),
        );
        assert!(effects.is_empty());
        let view = state.view();
        assert!(!view.add_urls_enabled && !view.run_enabled && !view.archive_enabled);
        let warning = view.runtime_state_unavailable_message.unwrap();
        assert!(warning.contains(".harvester_state.ron appeared"));
        assert!(warning.contains("This session will not save its history"));
        assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
    }

    #[test]
    fn failed_migration_refuses_every_publication_until_retry_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let (path, blocker, hydration) = blocked_migration(dir.path());
        let jobs = slim(&hydration.snapshot.jobs);
        let mut worker = crate::PersistenceWorker::new(
            PersistenceWriters {
                runtime: Some(hydration.writer.clone()),
                blacklist: crate::load_blacklist(&crate::default_blacklist_path(dir.path()))
                    .unwrap()
                    .writer(),
            },
            path.clone(),
        );
        let mut snapshot =
            harvester_core::PersistenceSnapshot::capture(&harvester_core::AppState::new());
        snapshot.completed = jobs.clone();
        snapshot.pending_intake = vec!["https://example.com/pending".into()];
        worker.enqueue(snapshot);
        worker.shutdown();
        assert!(
            fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
            "publication dropped unmigrated legacy links"
        );
        assert!(hydration
            .writer
            .set_desktop_geometry(990, 700, |_| {})
            .is_err());
        assert!(
            fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
            "geometry dropped unmigrated legacy links"
        );
        fs::remove_file(blocker).unwrap();
        fs::write(&path, "(completed:[],links_in_store:true)").unwrap();
        publish(&hydration, &jobs, &hydration.snapshot.pending_intake).unwrap();
        assert_migrated(dir.path(), &path);
    }

    #[test]
    fn migration_retry_uses_retained_bytes_not_a_reread() {
        let dir = tempfile::tempdir().unwrap();
        let (path, blocker, hydration) = blocked_migration(dir.path());
        fs::write(&path, "(completed:[],links_in_store:true)").unwrap();
        fs::remove_file(blocker).unwrap();
        hydration
            .writer
            .set_desktop_geometry(1512, 982, |_| {})
            .unwrap();
        assert!(
            !crate::load_article_links(dir.path(), "https://example.com/a").is_empty(),
            "migration lost the retained links"
        );
        assert_migrated(dir.path(), &path);
    }

    #[test]
    fn geometry_save_ignores_whatever_is_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let mut slim: PersistedState = ron::from_str(ORIGINAL).unwrap();
        slim.links_in_store = true;
        fs::write(&path, ron::to_string(&slim).unwrap()).unwrap();
        let hydration = loaded(&path);
        let replacement = r#"(completed:[(url:"https://sentinel.example",tokens:None,bytes:None)],links_in_store:true)"#;
        fs::write(&path, replacement).unwrap();
        hydration
            .writer
            .set_desktop_geometry(990, 700, |_| {})
            .unwrap();
        let saved = loaded(&path);
        assert_eq!(
            saved.snapshot.jobs, hydration.snapshot.jobs,
            "geometry save read the state file"
        );
        assert_eq!(saved.snapshot.desktop_window_size, Some((990, 700)));
    }

    #[test]
    fn geometry_save_after_unreadable_start_keeps_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let runtime = startup_result(read_runtime_state(
            &path,
            dir.path(),
            |_| Err(std::io::Error::other("locked")),
            |_| {},
        ));
        let paths = crate::RuntimePaths::with_defaults(dir.path().to_owned());
        let worker = crate::PersistenceWorker::new(
            StartupPersistence {
                runtime,
                blacklist: crate::load_blacklist(&paths.blacklist_path),
            }
            .writers(),
            path.clone(),
        );
        let runner = crate::EffectRunner::new(
            paths,
            std::sync::mpsc::channel().0,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(worker),
        );
        runner.enqueue(vec![harvester_core::Effect::PersistDesktopWindowSize {
            width: 990,
            height: 700,
        }]);
        drop(runner);
        assert!(
            fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
            "geometry overwrote unreadable history"
        );
    }

    fn assert_migrated(dir: &Path, path: &Path) {
        assert_eq!(
            fs::read(dir.join(BACKUP_NAME)).unwrap(),
            ORIGINAL.as_bytes()
        );
        let bytes = fs::read(path).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.contains("links:"));
        assert!(!text.contains("downloaded_path"));
        let state: PersistedState = ron::de::from_bytes(&bytes).unwrap();
        assert!(state.links_in_store);
        assert_eq!(state.completed.len(), 2);
        assert_eq!(
            state.completed[0].fetched_utc.as_deref(),
            Some("2026-09-20T09:15:00Z")
        );
        assert_eq!(
            crate::persistence::loaded(path).snapshot.pending_intake,
            ["https://example.com/pending"]
        );
        assert_eq!(
            state.window_width.zip(state.window_height),
            Some((1280, 800))
        );
        assert_eq!(
            crate::persistence::loaded(path)
                .snapshot
                .desktop_window_size,
            Some((1512, 982))
        );
        let a = crate::load_article_links(dir, "https://example.com/a");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].text.as_deref(), Some("Read more"));
        assert_eq!(a[0].url, "https://example.com/link-a");
        let b = crate::load_article_links(dir, "https://example.com/b");
        assert_eq!(b[0].kind, harvester_engine::LinkKind::Image);
        assert_eq!(b[0].url, "https://example.com/image");
    }

    #[test]
    fn old_state_migrates_with_identical_backup_and_older_reader_can_load_slim_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let runtime = loaded(&path);
        assert_eq!(runtime.snapshot.jobs.len(), 2);
        assert!(!runtime.snapshot.links_in_store);
        assert!(
            runtime.snapshot.jobs.iter().all(|job| job.links.is_empty()),
            "startup retained migrated links in memory"
        );
        assert_migrated(dir.path(), &path);
        #[derive(Deserialize)]
        struct OldState {
            completed: Vec<OldJob>,
        }
        #[derive(Deserialize)]
        struct OldJob {
            url: String,
            #[serde(default)]
            links: Vec<LinkSnapshotRecord>,
        }
        let old: OldState = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(old.completed.len(), 2);
        assert_eq!(old.completed[0].url, "https://example.com/a");
        assert!(old.completed.iter().all(|job| job.links.is_empty()));
    }

    #[test]
    fn second_start_does_not_migrate_or_rewrite_backup_or_link_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        loaded(&path);
        let link = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
        let before = fs::metadata(&link).unwrap().modified().unwrap();
        let active = fs::read(&path).unwrap();
        assert!(loaded(&path).snapshot.links_in_store);
        assert_eq!(fs::read(&path).unwrap(), active);
        assert_eq!(fs::metadata(link).unwrap().modified().unwrap(), before);
        assert_migrated(dir.path(), &path);
    }

    fn interrupted_start(
        path: &Path,
        checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
    ) -> Result<(), String> {
        let session = startup_result(read_with_checkpoint(
            path,
            path.parent().unwrap(),
            |p| fs::read(p),
            |_| {},
            checkpoint,
            crate::write_article_links,
        ))
        .unwrap();
        if session.writer.held.lock().unwrap().state.links_in_store {
            Ok(())
        } else {
            Err("migration pending".into())
        }
    }

    fn interrupted(point: MigrationPoint) {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let result = interrupted_start(&path, |step| {
            if step == point {
                Err(format!("simulated interruption at {step:?}"))
            } else {
                Ok(())
            }
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read(&path).unwrap(),
            ORIGINAL.as_bytes(),
            "active stays original until publication"
        );
        if point != MigrationPoint::BackupPartial {
            assert_eq!(
                fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
                ORIGINAL.as_bytes()
            );
        }
        assert!(!loaded(&path).snapshot.links_in_store);
        assert_migrated(dir.path(), &path);
        assert!(loaded(&path).snapshot.links_in_store);
    }

    #[test]
    fn restart_after_interrupted_backup_copy() {
        interrupted(MigrationPoint::BackupPartial);
    }
    #[test]
    fn restart_after_backup_before_links() {
        interrupted(MigrationPoint::BackupPublished);
    }
    #[test]
    fn restart_after_partial_link_publication() {
        interrupted(MigrationPoint::LinkPublished);
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        assert!(
            interrupted_start(&path, |step| if step == MigrationPoint::BackupPublished {
                Err("interrupted".into())
            } else {
                Ok(())
            })
            .is_err()
        );
        fs::create_dir_all(dir.path().join(".article_links")).unwrap();
        let torn = dir.path().join(".article_links/.partial-torn");
        fs::write(&torn, "[{\"url\":").unwrap();
        loaded(&path);
        assert!(!torn.exists());
        assert_migrated(dir.path(), &path);
    }
    #[test]
    fn restart_after_interrupted_slim_write() {
        interrupted(MigrationPoint::SlimPartial);
    }
    #[test]
    fn restart_after_slim_verification_before_replace() {
        interrupted(MigrationPoint::SlimVerified);
    }

    #[test]
    fn existing_verified_backup_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let backup = dir.path().join(BACKUP_NAME);
        fs::write(&backup, ORIGINAL).unwrap();
        let modified = fs::metadata(&backup).unwrap().modified().unwrap();
        loaded(&path);
        assert_eq!(fs::metadata(backup).unwrap().modified().unwrap(), modified);
        assert_migrated(dir.path(), &path);
        let race_dir = tempfile::tempdir().unwrap();
        let race_path = original(race_dir.path());
        let race_backup = race_dir.path().join(BACKUP_NAME);
        assert!(interrupted_start(&race_path, |step| {
            if step == MigrationPoint::BackupPartial {
                fs::write(&race_backup, ORIGINAL).unwrap();
            }
            Ok(())
        })
        .is_err());
        assert_eq!(fs::read(&race_path).unwrap(), ORIGINAL.as_bytes());
        let published = fs::metadata(&race_backup).unwrap().modified().unwrap();
        loaded(&race_path);
        assert_eq!(
            fs::metadata(race_backup).unwrap().modified().unwrap(),
            published
        );
        assert_migrated(race_dir.path(), &race_path);
    }

    #[test]
    fn mismatched_backup_preserves_both_files_and_allows_runtime_save_with_notice() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        fs::write(dir.path().join(BACKUP_NAME), "owner backup").unwrap();
        let runtime = loaded(&path);
        let notices = &runtime.notices;
        assert!(!runtime.snapshot.links_in_store);
        let dated = dated_backups(dir.path());
        assert_eq!(dated.len(), 1);
        assert_eq!(fs::read(&dated[0]).unwrap(), ORIGINAL.as_bytes());
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
        let jobs = slim(&runtime.snapshot.jobs);
        publish(&runtime, &jobs, &runtime.snapshot.pending_intake).unwrap();
        publish(&runtime, &jobs, &[]).unwrap();
        runtime
            .writer
            .set_desktop_geometry(900, 700, |_| {})
            .unwrap();
        assert_eq!(crate::persistence::loaded(&path).snapshot.jobs.len(), 2);
        assert_eq!(
            fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
            b"owner backup"
        );
    }

    fn dated_backups(output: &Path) -> Vec<PathBuf> {
        fs::read_dir(output)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_str().unwrap();
                name.starts_with(".harvester_state.pre-slim-")
                    && !name.starts_with(BACKUP_TEMP_PREFIX)
            })
            .collect()
    }

    #[test]
    fn unparseable_original_is_backed_up_before_saves_resume() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let corrupt = b"(completed: [\xff truncated";
        fs::write(&path, corrupt).unwrap();
        let Ok(RuntimeStateRead::RecoveredAfterVerifiedBackup(hydration)) = read_runtime_state(
            &path,
            dir.path(),
            |p| fs::read(p),
            |_| panic!("retried parse error"),
        ) else {
            panic!("parse error disabled saving")
        };
        assert!(hydration.notices[0].ends_with("runtime saving continues."));
        let dated = dated_backups(dir.path());
        assert_eq!(dated.len(), 1);
        assert_eq!(fs::read(&dated[0]).unwrap(), corrupt);
        assert_eq!(hydration.notices.len(), 1);
        assert!(hydration.snapshot.jobs.is_empty());
        assert!(hydration.notices[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
        publish(&hydration, &[], &[]).unwrap();
        publish(&hydration, &[], &["https://pending.example".into()]).unwrap();
        assert_eq!(
            crate::persistence::loaded(&path).snapshot.pending_intake,
            ["https://pending.example"]
        );
        // A second corrupt restore gets another backup; all earlier bytes survive.
        fs::write(&path, b"another truncated restore").unwrap();
        publish(&session(&path), &[], &[]).unwrap();
        assert_eq!(dated_backups(dir.path()).len(), 2);
        assert_eq!(fs::read(&dated[0]).unwrap(), corrupt);
    }

    #[test]
    fn remigration_skips_empty_lists_and_merges_restored_links() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        loaded(&path);
        let a_path = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
        let before = fs::read(&a_path).unwrap();
        fs::write(&path, r#"(completed: [(url: "https://example.com/a", tokens: None, bytes: None, links: []), (url: "https://example.com/empty", tokens: None, bytes: None)])"#).unwrap();
        loaded(&path);
        assert_eq!(fs::read(&a_path).unwrap(), before);
        assert_eq!(
            fs::read_dir(dir.path().join(".article_links"))
                .unwrap()
                .count(),
            2
        );
        fs::write(&path, r#"(completed: [(url: "https://example.com/a", tokens: None, bytes: None, links: [(url: "https://example.com/new", downloaded_path: None)])])"#).unwrap();
        loaded(&path);
        let links = crate::load_article_links(dir.path(), "https://example.com/a");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].text.as_deref(), Some("Read more"));
        assert_eq!(
            fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
            ORIGINAL.as_bytes()
        );
    }

    #[test]
    fn geometry_save_on_slim_state_does_not_run_migration_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let runtime = loaded(&path);
        let sentinel = dir.path().join(format!("{BACKUP_TEMP_PREFIX}sentinel.ron"));
        fs::write(&sentinel, "sentinel").unwrap();
        runtime
            .writer
            .set_desktop_geometry(900, 700, |_| {})
            .unwrap();
        assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
        assert_eq!(
            crate::persistence::loaded(&path)
                .snapshot
                .desktop_window_size,
            Some((900, 700))
        );
    }

    #[test]
    fn pinned_leftovers_match_marker_and_are_removed_on_old_and_slim_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let path = original(dir.path());
        let marker = harvester_engine::build_corpus_manifest("2026-10-01T00:00:00Z");
        for slim_active in [false, true] {
            let leftovers = [BACKUP_TEMP_PREFIX, SLIM_TEMP_PREFIX]
                .map(|prefix| pinned_temp(dir.path(), prefix));
            for temp in &leftovers {
                let name = temp.file_name().unwrap().to_str().unwrap();
                assert!(marker["layout"]["internal_state"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|v| v.as_str())
                    .any(
                        |pattern| pattern
                            .split_once('*')
                            .is_some_and(|(prefix, suffix)| name.starts_with(prefix)
                                && name.ends_with(suffix))
                    ));
                fs::write(temp, "torn temporary").unwrap();
            }
            assert_eq!(loaded(&path).snapshot.links_in_store, slim_active);
            assert!(leftovers.iter().all(|temp| !temp.exists()));
            assert_migrated(dir.path(), &path);
        }
    }
}
