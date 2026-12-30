//! Loading saved state at startup and turning it into messages for the reducer.

use chrono::Utc;
use engine_logging::{engine_info, engine_warn};
use harvester_core::{update, AiAvailability, AppState, Effect, LlmQuotaLimits, Msg};

use crate::{
    load_signal_candidate_cache, load_signal_candidate_overrides, load_summary_cache,
    load_triage_cache, BlacklistRead, BlacklistRecoveryFailed, RuntimePaths, StartupPersistence,
};

/// Seeds shared GUI facts before hydration and returns effects that must be enqueued.
pub fn prepare_desktop_startup_state(
    mut state: AppState,
    paths: &RuntimePaths,
    persistence: StartupPersistence,
    llm_max_concurrent_requests: usize,
    startup_ai_availability: Option<AiAvailability>,
    llm_quota_limits: Option<LlmQuotaLimits>,
) -> (AppState, Vec<Effect>) {
    let mut startup_effects = Vec::new();
    state.set_llm_max_in_flight(llm_max_concurrent_requests);
    for message in [
        startup_ai_availability.map(|availability| Msg::AiAvailabilityDetected { availability }),
        llm_quota_limits.map(|limits| Msg::LlmQuotaConfigured { limits }),
    ]
    .into_iter()
    .flatten()
    {
        let (next, effects) = update(state, message);
        state = next;
        startup_effects.extend(effects);
    }
    let (state, hydration_effects) = hydrate_state_from_disk(state, paths, persistence);
    startup_effects.extend(hydration_effects);
    (state, startup_effects)
}

/// Hydrates startup state shared by executable hosts. Manual pre-triage
/// overrides are deliberately excluded; no host honours invisible saved decisions.
pub fn hydrate_state_from_disk(
    state: AppState,
    paths: &RuntimePaths,
    persistence: StartupPersistence,
) -> (AppState, Vec<Effect>) {
    hydrate(state, paths, persistence, false)
}

pub fn hydrate_import_state(
    state: AppState,
    paths: &RuntimePaths,
    persistence: StartupPersistence,
) -> (AppState, Vec<Effect>) {
    hydrate(state, paths, persistence, true)
}

fn hydrate(
    mut state: AppState,
    paths: &RuntimePaths,
    persistence: StartupPersistence,
    import: bool,
) -> (AppState, Vec<Effect>) {
    let mut startup_effects = vec![Effect::LoadPromptTemplateFiles];
    let (next, effects) = update(state, Msg::StartupHydrationRequested);
    state = next;
    startup_effects.extend(effects);
    let mut persist_recovery = false;
    match persistence.runtime {
        Ok(session) => {
            let snapshot = session.snapshot;
            persist_recovery = session.recovery_needs_persist;
            if import {
                (state, _) = update(
                    state,
                    Msg::ImportHistoryRestored {
                        snapshot: Box::new(snapshot),
                    },
                );
            } else {
                (state, _) = update(state, Msg::RestoreCompletedJobs(snapshot.jobs));
                (state, _) = update(state, Msg::RestorePendingIntake(snapshot.pending_intake));
                (state, _) = update(
                    state,
                    Msg::RestoreDesktopView {
                        mode: snapshot.job_list_mode,
                        selected_article_url: snapshot.selected_article_url,
                        now: Utc::now(),
                    },
                );
                if snapshot.fetch_time_recovery_done {
                    (state, _) = update(state, Msg::RuntimeRecoveryMarkerRestored);
                }
            }
            for message in session.notices {
                (state, _) = update(state, Msg::RuntimeStateNotice { message });
            }
        }
        Err(crate::RuntimeUnavailable { file, cause }) => {
            (state, _) = update(state, Msg::RuntimeStateUnavailable { file, cause });
            engine_warn!(
                "[persist] runtime state not saved this session path={} reason={}",
                paths.state_path.display(),
                state.runtime_state_notice().unwrap_or_default()
            );
        }
    }

    let (next, effects) = hydrate_result_stores(state, paths);
    state = next;
    startup_effects.extend(effects);

    match load_signal_candidate_overrides(&paths.signal_candidate_overrides_path) {
        Ok(overrides) if !overrides.is_empty() => {
            let (next_state, effects) =
                update(state, Msg::SignalCandidateOverridesLoaded { overrides });
            state = next_state;
            startup_effects.extend(effects);
        }
        Ok(_) => {}
        Err(err) => engine_warn!(
            "[signal-overrides] failed to hydrate {}: {}",
            paths.signal_candidate_overrides_path.display(),
            err
        ),
    }

    let message = match persistence.blacklist {
        Ok(BlacklistRead::Missing(session) | BlacklistRead::Loaded(session)) =>
            (!session.state.is_empty()).then_some(Msg::BlacklistHydrated { state: session.state }),
        Ok(BlacklistRead::RecoveredAfterVerifiedBackup { backup, .. }) => {
            let file = backup.file_name().unwrap_or(backup.as_os_str()).to_string_lossy();
            Some(Msg::BlacklistNotice {
                message: format!(
                    "Domain block list could not be read and was kept as {file}. This session starts with an empty list. Blocked sites may be tried again."
                ),
            })
        }
        Ok(BlacklistRead::Unreadable { file, reason, .. }) => Some(Msg::BlacklistNotice {
            message: format!(
                "Domain block list could not be read: {file} ({reason}). This session does not save it; the file was not changed."
            ),
        }),
        Err(BlacklistRecoveryFailed { file, parse_error, backup_error }) => Some(Msg::BlacklistNotice {
            message: format!(
                "Domain block list could not be recovered: {file} ({parse_error}; backup: {backup_error}). This session does not save it; the file was not changed."
            ),
        }),
    };
    if let Some(message) = message {
        (state, _) = update(state, message);
    }

    if persist_recovery {
        let (next, effects) = update(state, Msg::FetchTimeRecoveryCompleted);
        state = next;
        startup_effects.extend(effects);
    }

    engine_info!(
        "[host-bootstrap] Hydrated startup state: completed_jobs={} output_dir={}",
        state.batch_observation().jobs_done,
        paths.output_dir.display()
    );

    (state, startup_effects)
}

/// Hydrate every paid-result kind and report unreadable stores through actions.
pub fn hydrate_result_stores(mut state: AppState, paths: &RuntimePaths) -> (AppState, Vec<Effect>) {
    let mut startup_effects = Vec::new();
    for result in [
        load_summary_cache(&paths.summary_cache_path)
            .map(|cache| Msg::SummaryCacheHydrated { cache }),
        load_triage_cache(&paths.triage_cache_path).map(|cache| Msg::TriageCacheHydrated { cache }),
        load_signal_candidate_cache(&paths.signal_candidate_cache_path)
            .map(|cache| Msg::SignalCandidateCacheLoaded { cache }),
    ] {
        let message = match result {
            Ok(message) => message,
            Err(error) => {
                let reason = error.to_string();
                engine_warn!("[host-bootstrap] AI unavailable: {}", reason);
                Msg::ResultStoreUnavailable { reason }
            }
        };
        let (next, effects) = update(state, message);
        state = next;
        startup_effects.extend(effects);
    }

    (state, startup_effects)
}

/// Emits the reducer-owned pre-triage refresh evaluation when the state asks
/// the host loop to perform it.
pub fn pump_pre_triage_refresh(mut state: AppState) -> (AppState, Vec<Effect>, bool) {
    let Some(triggered_by_job_done) = state.take_pre_triage_refresh_evaluation_request() else {
        return (state, Vec::new(), false);
    };
    let ordered_urls = state.ordered_completed_job_urls_snapshot();
    let (next_state, effects) = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls,
            triggered_by_job_done,
        },
    );
    (next_state, effects, true)
}

#[cfg(test)]
mod fetch_time_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod saved_history_tests;
