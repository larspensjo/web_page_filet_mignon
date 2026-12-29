//! Sessions and saves shared by the runtime state tests.

use std::fs;
use std::path::Path;

use harvester_core::{CompletedJobSnapshot, PersistenceSnapshot, SlimJobRecord};

use super::migration::MigrationPoint;
use super::startup::{read_with_checkpoint, startup_result};
use super::{load_runtime_state, read_runtime_state, RuntimeSession, RuntimeStateRead};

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

pub(in crate::persistence) fn pending_legacy_session(path: &Path) -> RuntimeSession {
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

pub(super) fn session(path: &Path) -> RuntimeSession {
    load_runtime_state(path, path.parent().unwrap()).unwrap()
}

pub(super) fn publish(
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

pub(super) fn slim(jobs: &[CompletedJobSnapshot]) -> Vec<SlimJobRecord> {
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
