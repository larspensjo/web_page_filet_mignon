//! Preparing the desktop: stored keys, saved state and the effect runner.

use std::sync::mpsc;

use engine_logging::engine_warn;
use harvester_core::{AppState, Msg, StoredKeyState};
use harvester_engine::llm::{ModelId, ProviderKind, DEFAULT_TRIAGE_MODEL};
use harvester_io::credentials::{KeyReadOutcome, StoredKeyAccess, StoredKeyReads};
use harvester_io::host_bootstrap::{
    build_effect_runner, llm_max_concurrency_requests_from_env, prepare_desktop_startup_state,
    read_startup_key_outcomes, HostKeys, HostLlmDefaults,
};
use harvester_io::{
    EffectRunner, PersistenceWorker, PlatformEffectHandler, RunKind, RuntimePaths, SourceLog,
    StartupPersistence,
};

struct PlatformHandler;

impl PlatformEffectHandler for PlatformHandler {
    fn open_url(&self, url: &str) {
        if let Err(error) = open::that(url) {
            engine_warn!("[ui-host] open_url failed url={url} error={error}");
        }
    }
}

pub(super) fn read_startup_keys(
    access: Option<&StoredKeyAccess>,
    reader: impl FnOnce(&StoredKeyAccess) -> StoredKeyReads,
) -> (HostKeys, Msg) {
    let reads = read_startup_key_outcomes(access, reader);
    let key_status = Msg::StoredKeyStatusDetected {
        openai: stored_key_state(&reads.openai),
        brave: stored_key_state(&reads.brave),
    };
    (reads.into(), key_status)
}

fn stored_key_state(outcome: &KeyReadOutcome) -> StoredKeyState {
    match outcome {
        KeyReadOutcome::Found { .. } => StoredKeyState::Found,
        KeyReadOutcome::NotFound | KeyReadOutcome::Empty => StoredKeyState::Missing,
        KeyReadOutcome::Unreadable { .. } => StoredKeyState::Unreadable,
        KeyReadOutcome::NotRequested => StoredKeyState::NotRequested,
    }
}

pub(super) fn prepare_state(
    paths: &RuntimePaths,
    persistence: StartupPersistence,
    sender: &mpsc::Sender<Msg>,
    keys: HostKeys,
) -> Result<(AppState, EffectRunner), String> {
    let state = AppState::new();
    let defaults = HostLlmDefaults {
        default_model: ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL),
        session_id_prefix: "session-",
    };
    let llm_concurrency = llm_max_concurrency_requests_from_env();
    let (runner, limits, availability) = build_effect_runner(
        paths,
        sender.clone(),
        llm_concurrency,
        &defaults,
        Box::new(PlatformHandler),
        Box::new(
            PersistenceWorker::new(persistence.writers(), paths.state_path.clone())
                .with_source_log(SourceLog::start(paths, RunKind::Desktop, None)),
        ),
        keys,
        "LLM features disabled",
    )?;
    let (state, effects) = prepare_desktop_startup_state(
        state,
        paths,
        persistence,
        llm_concurrency,
        Some(availability),
        limits,
    );
    if !effects.is_empty() {
        runner.enqueue(effects);
    }
    Ok((state, runner))
}

#[cfg(test)]
mod tests;
