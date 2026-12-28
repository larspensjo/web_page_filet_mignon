//! The runtime state file: its stored form and what a session restores from it.

mod migration;
mod startup;
mod writer;

#[cfg(test)]
mod compatibility_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Mutex;

use engine_logging::{engine_info, engine_warn};
use harvester_core::{CompletedJobSnapshot, LinkSnapshotRecord, RuntimeStateSnapshot};
use serde::{Deserialize, Serialize};

#[cfg(test)]
pub(crate) use startup::startup_result;
pub use startup::{
    load_runtime_state, read_runtime_state, RuntimeSession, RuntimeStartup, RuntimeStateRead,
    RuntimeStateRecoveryFailed, RuntimeUnavailable,
};
#[cfg(test)]
pub(crate) use test_support::loaded;
#[cfg(test)]
pub(super) use test_support::pending_legacy_session;
pub use writer::{RuntimeStateWriter, RuntimeWriteNotice};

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
