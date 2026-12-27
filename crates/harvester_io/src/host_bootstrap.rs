use std::collections::HashMap;
use std::sync::{mpsc, Arc, RwLock};

use chrono::Utc;
use engine_logging::{engine_info, engine_warn};
use harvester_core::{update, AiAvailability, AppState, Effect, LlmQuotaLimits, Msg};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::prompts::register_defaults;
use harvester_engine::llm::{
    LlmConfig, LlmHandle, LlmQuotas, ModelId, OpenAiProvider, PricingRegistry, PromptRegistry,
    ProviderKind, DEFAULT_SUMMARY_MODEL, DEFAULT_TRIAGE_MODEL,
};

use crate::credentials::{
    ApiKey, CredentialEntry, KeyReadOutcome, StoredKeyAccess, StoredKeyReads,
    STORED_KEYS_NOT_REQUESTED,
};
use crate::{
    load_signal_candidate_cache, load_signal_candidate_overrides, load_summary_cache,
    load_triage_cache, BlacklistRead, BlacklistRecoveryFailed, EffectRunner, PlatformEffectHandler,
    RuntimePaths, RuntimePersistenceSink, StartupPersistence,
};

/// The LLM settings that intentionally differ between executable hosts.
#[derive(Debug, Clone)]
pub struct HostLlmDefaults {
    pub default_model: ModelId,
    pub session_id_prefix: &'static str,
}

pub const DEFAULT_LLM_MAX_CONCURRENT_REQUESTS: usize = 10;
pub use harvester_engine::llm::MAX_LLM_CONCURRENT_REQUESTS;

pub fn parse_llm_max_concurrency_requests(raw: Option<&str>) -> usize {
    raw.and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_LLM_MAX_CONCURRENT_REQUESTS)
        .clamp(1, MAX_LLM_CONCURRENT_REQUESTS)
}

pub fn llm_max_concurrency_requests_from_env() -> usize {
    let raw = std::env::var("LLM_MAX_CONCURRENT_REQUESTS").ok();
    let value = parse_llm_max_concurrency_requests(raw.as_deref());
    if let Some(raw) = raw {
        engine_info!("[llm-concurrency] LLM_MAX_CONCURRENT_REQUESTS='{raw}' -> {value}");
    }
    value
}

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

#[derive(Debug)]
pub struct HostAiEnvironment {
    pub api_key: Option<ApiKey>,
    pub availability: AiAvailability,
}

/// Startup keys passed by the host to its effect runner.
pub struct HostKeys {
    pub openai: KeyReadOutcome,
    pub brave: Option<ApiKey>,
}

impl From<StoredKeyReads> for HostKeys {
    fn from(reads: StoredKeyReads) -> Self {
        if let Some(reason) = reads.brave.failure_text() {
            engine_warn!("{reason}");
        }
        Self {
            openai: reads.openai,
            brave: match reads.brave {
                KeyReadOutcome::Found { key, .. } => Some(key),
                _ => None,
            },
        }
    }
}

/// Runs the host's credential reader only when main supplied a launch proof.
pub fn read_startup_key_outcomes(
    access: Option<&StoredKeyAccess>,
    reader: impl FnOnce(&StoredKeyAccess) -> StoredKeyReads,
) -> StoredKeyReads {
    match access {
        Some(proof) => reader(proof),
        None => {
            engine_info!("[credentials] stored keys not requested");
            StoredKeyReads {
                openai: KeyReadOutcome::NotRequested,
                brave: KeyReadOutcome::NotRequested,
            }
        }
    }
}

pub type EffectRunnerBuild = (EffectRunner, Option<LlmQuotaLimits>, AiAvailability);

/// Resolve model availability and report the credential failure in the host log.
pub fn host_ai_environment_from_key(
    outcome: KeyReadOutcome,
    disabled_warning: &'static str,
) -> HostAiEnvironment {
    let entry = CredentialEntry::OpenAi.target_name();
    match outcome {
        KeyReadOutcome::Found { key, .. } => {
            return HostAiEnvironment {
                api_key: Some(key),
                availability: AiAvailability::Available,
            };
        }
        KeyReadOutcome::NotRequested => {
            engine_warn!("stored keys {STORED_KEYS_NOT_REQUESTED}; AI features disabled");
        }
        KeyReadOutcome::NotFound => {
            engine_warn!(
                "OpenAI key not found in Credential Manager ({entry}); {disabled_warning}"
            );
        }
        KeyReadOutcome::Empty => {
            engine_warn!("OpenAI key is empty in Credential Manager ({entry}); {disabled_warning}");
        }
        KeyReadOutcome::Unreadable { .. } => {
            if let Some(reason) = outcome.failure_text() {
                engine_warn!("{reason}; {disabled_warning}");
            }
        }
    }
    HostAiEnvironment {
        api_key: None,
        availability: AiAvailability::Unavailable {
            reason: harvester_core::AiUnavailableReason::MissingApiKey,
        },
    }
}

pub fn effective_model_map(config: &LlmConfig) -> HashMap<PromptId, String> {
    resolved_model_map(
        &config.default_model,
        config.triage_model.as_ref(),
        config.summary_model.as_ref(),
        config.signal_candidate_model.as_ref(),
    )
}

struct HostPromptModels {
    triage: Option<ModelId>,
    summary: Option<ModelId>,
    signal_candidate: Option<ModelId>,
}

impl Default for HostPromptModels {
    fn default() -> Self {
        Self {
            triage: Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL)),
            summary: Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_SUMMARY_MODEL)),
            signal_candidate: None,
        }
    }
}

pub(crate) fn default_effective_model_map() -> HashMap<PromptId, String> {
    let models = HostPromptModels::default();
    resolved_model_map(
        &ModelId::new(ProviderKind::OpenAi, DEFAULT_SUMMARY_MODEL),
        models.triage.as_ref(),
        models.summary.as_ref(),
        models.signal_candidate.as_ref(),
    )
}

fn resolved_model_map(
    default_model: &ModelId,
    triage_model: Option<&ModelId>,
    summary_model: Option<&ModelId>,
    signal_candidate_model: Option<&ModelId>,
) -> HashMap<PromptId, String> {
    let mut map = HashMap::new();

    let triage_model = triage_model
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleTriage, triage_model);

    let summary_name = summary_model
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleSummary, summary_name);

    let signal_candidate_model = signal_candidate_model
        .or(summary_model)
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleSignalCandidate, signal_candidate_model);

    map
}

pub fn llm_quota_limits_from_engine(quotas: &LlmQuotas) -> LlmQuotaLimits {
    LlmQuotaLimits {
        max_calls_per_run: quotas.max_calls_per_run.map(u64::from),
        max_input_tokens_per_run: quotas.max_input_tokens_per_run,
        max_output_tokens_per_run: quotas.max_output_tokens_per_run,
        max_cost_microdollars_per_run: quotas.max_cost_microdollars_per_run,
    }
}

/// Builds a host's runner while leaving host-specific batch scheduling and UI
/// platform handling with their owning crates.
#[allow(clippy::too_many_arguments)]
pub fn build_effect_runner(
    paths: &RuntimePaths,
    msg_tx: mpsc::Sender<Msg>,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    platform_handler: Box<dyn PlatformEffectHandler>,
    persistence_sink: Box<dyn RuntimePersistenceSink>,
    keys: HostKeys,
    disabled_warning: &'static str,
) -> Result<EffectRunnerBuild, String> {
    let ai_environment = host_ai_environment_from_key(keys.openai, disabled_warning);
    if let Some(api_key) = ai_environment.api_key {
        let provider: Arc<dyn harvester_engine::llm::provider::LlmProvider> =
            Arc::new(OpenAiProvider::new(api_key.expose().to_owned()));
        let (runner, config) = build_effect_runner_with_provider(
            paths,
            msg_tx,
            llm_concurrency,
            defaults,
            provider,
            platform_handler,
            persistence_sink,
            None,
        );
        let quota_limits = llm_quota_limits_from_engine(&config.quotas);
        Ok((
            runner.with_brave_key(keys.brave),
            Some(quota_limits),
            ai_environment.availability,
        ))
    } else {
        Ok((
            EffectRunner::new(paths.clone(), msg_tx, platform_handler, persistence_sink)
                .with_brave_key(keys.brave),
            None,
            ai_environment.availability,
        ))
    }
}

/// Build the real effect runner while substituting only the model provider.
#[allow(clippy::too_many_arguments)]
pub fn build_effect_runner_with_provider(
    paths: &RuntimePaths,
    msg_tx: mpsc::Sender<Msg>,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    provider: Arc<dyn harvester_engine::llm::provider::LlmProvider>,
    platform_handler: Box<dyn PlatformEffectHandler>,
    persistence_sink: Box<dyn RuntimePersistenceSink>,
    file_write_observer: Option<crate::FileWriteObserver>,
) -> (EffectRunner, LlmConfig) {
    let (mut config, registry) =
        llm_config_with_provider(paths, llm_concurrency, defaults, provider);
    config.replay_write_observer = file_write_observer.clone();
    let model_map = effective_model_map(&config);
    let handle = LlmHandle::new(config.clone());
    let runner = if let Some(observer) = file_write_observer {
        EffectRunner::new_with_llm_and_file_write_observer(
            paths.clone(),
            msg_tx,
            handle,
            config.max_input_bytes,
            registry,
            model_map,
            platform_handler,
            persistence_sink,
            observer,
        )
    } else {
        EffectRunner::new_with_llm(
            paths.clone(),
            msg_tx,
            handle,
            config.max_input_bytes,
            registry,
            model_map,
            platform_handler,
            persistence_sink,
        )
    };
    (runner, config)
}

/// Keep the model and quota configuration shared between real and canned providers.
pub fn llm_config_with_provider(
    paths: &RuntimePaths,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    provider: Arc<dyn harvester_engine::llm::provider::LlmProvider>,
) -> (LlmConfig, Arc<RwLock<PromptRegistry>>) {
    let mut registry = PromptRegistry::new();
    register_defaults(&mut registry);
    let registry = Arc::new(RwLock::new(registry));
    let models = HostPromptModels::default();
    let config = LlmConfig {
        provider,
        default_model: defaults.default_model.clone(),
        triage_model: models.triage,
        summary_model: models.summary,
        signal_candidate_model: models.signal_candidate,
        registry: Arc::clone(&registry),
        quotas: LlmQuotas::default(),
        output_dir: paths.output_dir.clone(),
        pricing: PricingRegistry::with_defaults(),
        max_input_bytes: 100_000,
        timestamp_utc: Arc::new(|| Utc::now().to_rfc3339()),
        session_id: format!(
            "{}{}",
            defaults.session_id_prefix,
            Utc::now().format("%Y%m%d-%H%M%S")
        ),
        replay_write_observer: None,
        max_concurrent_requests: llm_concurrency,
        retry_delays: Default::default(),
    };
    (config, registry)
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
mod tests {
    use super::*;

    fn saved_history() -> (tempfile::TempDir, RuntimePaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_owned());
        std::fs::write(
            &paths.state_path,
            r#"(completed:[
            (url:"https://example.com/a",tokens:None,bytes:None),
            (url:"https://example.com/b",tokens:None,bytes:None)],
            pending_intake:["https://example.com/queued"], links_in_store:true,
            job_list_mode:Some(Results),selected_article_url:Some("https://example.com/b"))"#,
        )
        .unwrap();
        (dir, paths)
    }

    fn trial(paths: &RuntimePaths, min: usize, max: usize) -> (crate::RuntimeStartup, usize) {
        let mut count = 0;
        let mut waits = vec![];
        let read = crate::read_runtime_state(
            &paths.state_path,
            &paths.output_dir,
            |p| {
                let index = count;
                count += 1;
                if index < min || index >= max {
                    Err(std::io::Error::other("locked"))
                } else {
                    std::fs::read(p)
                }
            },
            |delay| waits.push(delay.as_millis()),
        );
        if min == 2 || max == 0 {
            assert_eq!(waits, [250, 1000]);
        }
        if max == 0 {
            assert!(
                matches!(&read,Ok(crate::RuntimeStateRead::Unreadable{reason,attempts:3,..}) if reason=="locked")
            );
        }
        if max == usize::MAX {
            assert!(matches!(read, Ok(crate::RuntimeStateRead::Missing(_))));
        }
        (crate::persistence::startup_result(read), count)
    }

    fn assert_history(state: &AppState) {
        let snapshot = harvester_core::PersistenceSnapshot::capture(state);
        assert_eq!(
            snapshot
                .completed
                .iter()
                .map(|j| j.url.as_str())
                .collect::<Vec<_>>(),
            ["https://example.com/a", "https://example.com/b"],
            "lost saved jobs"
        );
        assert_eq!(
            snapshot.pending_intake,
            ["https://example.com/queued"],
            "lost pending intake"
        );
        assert_eq!(
            snapshot.job_list_mode,
            Some(harvester_core::JobListMode::Results)
        );
        assert_eq!(
            snapshot.selected_article_url.as_deref(),
            Some("https://example.com/b")
        );
    }

    fn with_runtime(paths: &RuntimePaths, runtime: crate::RuntimeStartup) -> StartupPersistence {
        StartupPersistence {
            runtime,
            blacklist: crate::load_blacklist(&paths.blacklist_path),
        }
    }

    fn exercise_worker(paths: &RuntimePaths, runtime: crate::RuntimeStartup, before: Vec<u8>) {
        let persistence = with_runtime(paths, runtime);
        let writers = persistence.writers();
        // Model a job already in flight so its completion tests the writer guard
        // independently of the reducer's no-save intake guard.
        let (state, _) = update(
            AppState::new(),
            Msg::InputChanged("https://example.com/new".into()),
        );
        let (state, _) = update(state, Msg::UrlsSubmitted);
        let (state, effects) = hydrate_state_from_disk(state, paths, persistence);
        let (tx, _rx) = mpsc::channel();
        let runner = EffectRunner::new(
            paths.clone(),
            tx,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(crate::PersistenceWorker::new(
                writers,
                paths.state_path.clone(),
            )),
        );
        runner.enqueue(
            effects
                .into_iter()
                .filter(|e| matches!(e, Effect::PersistRuntimeState { .. }))
                .collect(),
        );
        let (state, recovery) = update(state, Msg::FetchTimeRecoveryCompleted);
        runner.enqueue(recovery);
        let (_, effects) = update(
            state,
            Msg::JobDone {
                job_id: 1,
                result: harvester_core::JobResultKind::Success,
                extracted_links: vec![],
                final_url: None,
                fetched_utc: None,
            },
        );
        assert!(effects.iter().any(
            |e| matches!(e,Effect::PersistRuntimeState{snapshot} if snapshot.completed.len()==1)
        ));
        runner.enqueue(effects);
        drop(runner);
        assert!(
            std::fs::read(&paths.state_path).unwrap() == before,
            "unreadable start overwrote the runtime state file"
        );
        assert!(
            paths.blacklist_path.exists(),
            "worker skipped independent blacklist"
        );
        assert_history(&hydrate_state_from_disk(AppState::new(), paths, paths.read_startup()).0);
    }

    #[cfg(windows)]
    #[test]
    fn unreadable_start_never_overwrites_runtime_state() {
        use std::os::windows::fs::OpenOptionsExt;
        let (_dir, paths) = saved_history();
        let before = std::fs::read(&paths.state_path).unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&paths.state_path)
            .unwrap();
        let runtime = paths.read_runtime();
        drop(lock);
        exercise_worker(&paths, runtime, before);
    }

    #[test]
    fn unreadable_start_injected_failure_never_overwrites() {
        let (_dir, paths) = saved_history();
        let before = std::fs::read(&paths.state_path).unwrap();
        let (runtime, _) = trial(&paths, 0, 0);
        exercise_worker(&paths, runtime, before);
    }

    #[test]
    fn startup_reads_runtime_state_once() {
        let (_dir, paths) = saved_history();
        let (runtime, count) = trial(&paths, 0, 1);
        std::fs::write(
            &paths.state_path,
            r#"(completed:[(url:"https://other.example/job",tokens:None,bytes:None)],
            pending_intake:["https://other.example/queued"], links_in_store:true)"#,
        )
        .unwrap();
        let (state, _) =
            hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
        assert_eq!(count, 1, "runtime state read more than once at startup");
        assert_history(&state);
    }

    #[test]
    fn partial_read_failure_keeps_jobs_and_pending_together() {
        let (_dir, paths) = saved_history();
        let (runtime, _) = trial(&paths, 0, 1);
        std::fs::remove_file(&paths.state_path).unwrap();
        let (state, _) =
            hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
        assert_history(&state);
    }

    #[test]
    fn transient_read_failure_within_retries_loads_normally() {
        let (_dir, paths) = saved_history();
        let (runtime, count) = trial(&paths, 2, 3);
        let (state, _) =
            hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
        assert_eq!(
            count, 3,
            "transient lock did not resolve on the third attempt"
        );
        assert_history(&state);
    }

    #[test]
    fn persistent_read_failure_reports_unreadable_after_all_attempts() {
        let (_dir, paths) = saved_history();
        let ((_, count), lines) = crate::test_logs::capture(|| trial(&paths, 0, 0));
        assert_eq!(count, 3, "wrong read attempt count");
        for attempt in 1..=3 {
            let expected = format!(
                "[runtime-state] operation=read path={} attempt={attempt} error=locked",
                paths.state_path.display()
            );
            assert!(
                lines.iter().any(|line| line.contains(&expected)),
                "missing {expected}"
            );
        }
    }

    #[test]
    fn blacklist_unavailable_sets_notice() {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        let unreadable = crate::read_blacklist(
            &paths.blacklist_path,
            |_| Err(std::io::Error::other("locked")),
            |_| {},
        );
        let recovery_failed = Err(BlacklistRecoveryFailed {
            file: ".domain_blacklist.ron".into(),
            parse_error: "invalid RON".into(),
            backup_error: "write denied".into(),
        });
        for (blacklist, reason) in [
            (unreadable, "read: .domain_blacklist.ron (locked)"),
            (
                recovery_failed,
                "recovered: .domain_blacklist.ron (invalid RON; backup: write denied)",
            ),
        ] {
            let persistence = StartupPersistence {
                runtime: paths.read_runtime(),
                blacklist,
            };
            assert!(persistence.writers().blacklist.is_none());
            let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
            let notice = format!("Domain block list could not be {reason}. This session does not save it; the file was not changed.");
            assert_eq!(state.blacklist_notice(), Some(notice.as_str()));
            let view = state.view();
            assert_eq!(view.checkpoint_status_message, Some(notice));
            assert!(view.add_urls_enabled);
            assert!(state.runtime_state_unavailable_notice().is_none());
        }
    }

    #[test]
    fn recovered_blacklist_sets_notice_naming_the_backup() {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        std::fs::write(&paths.blacklist_path, b"(domains: invalid").unwrap();

        let persistence = paths.read_startup();
        let Ok(BlacklistRead::RecoveredAfterVerifiedBackup { backup, .. }) = &persistence.blacklist
        else {
            panic!("startup did not recover the damaged block list");
        };
        let backup_name = backup.file_name().unwrap().to_str().unwrap();
        let notice = format!(
            "Domain block list could not be read and was kept as {backup_name}. This session starts with an empty list. Blocked sites may be tried again."
        );
        assert!(persistence.writers().blacklist.is_some());
        let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
        assert_eq!(state.blacklist_notice(), Some(notice.as_str()));
        assert!(state.blacklist().is_empty());
        let view = state.view();
        assert_eq!(view.checkpoint_status_message, Some(notice));
        assert!(view.add_urls_enabled);
        assert!(state.runtime_state_unavailable_notice().is_none());
    }

    #[test]
    fn unreadable_start_settles_article_window_and_still_hydrates_blacklist() {
        let (_dir, paths) = saved_history();
        let mut blacklist = harvester_core::blacklist::BlacklistState::default();
        for _ in 0..3 {
            blacklist.record_outcome(
                "example.com",
                harvester_engine::FetchOutcomeClass::PermanentBlock,
                None,
                Utc::now(),
            );
        }
        crate::load_blacklist(&paths.blacklist_path)
            .unwrap()
            .writer()
            .unwrap()
            .publish(&blacklist, |_| panic!("unexpected refusal"))
            .unwrap();
        let (runtime, _) = trial(&paths, 0, 0);
        let (state, effects) =
            hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
        assert!(state.blacklist().is_blocked("example.com", Utc::now()));
        assert_eq!(
            state.startup_inputs().initial_article_window,
            harvester_core::InitialArticleWindowOutcome::Withheld,
            "history was treated as empty"
        );
        assert!(!effects
            .iter()
            .any(|e| matches!(e, Effect::PersistRuntimeState { .. })));
        assert!(state
            .view()
            .runtime_state_unavailable_message
            .unwrap()
            .starts_with("Saved history could not be read"));
        settle_startup(state);
    }

    #[test]
    fn missing_state_grants_writer_and_first_save_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_owned());
        let (runtime, count) = trial(&paths, 0, usize::MAX);
        assert!(!paths.state_path.exists());
        runtime
            .unwrap()
            .writer
            .publish(
                &harvester_core::PersistenceSnapshot::capture(&AppState::new()),
                |_| {},
            )
            .unwrap();
        assert!(paths.state_path.exists());
        assert_eq!(count, 1, "missing file was read again");
    }

    #[test]
    fn hydrate_empty_output_folder_records_empty_article_window() {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        let (state, effects) =
            hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        assert_eq!(
            state.startup_inputs().initial_article_window,
            harvester_core::InitialArticleWindowOutcome::Empty
        );
        assert_eq!(
            state.startup_inputs().result_stores,
            harvester_core::StartupInputOutcome::Loaded
        );
        assert!(state.completed_jobs_snapshot().is_empty());
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, Effect::LoadArticlesForTriage { .. })));
        let (state, pump_effects, pumped) = pump_pre_triage_refresh(state);
        assert!(!pumped);
        assert!(pump_effects.is_empty());
        settle_startup(state);
    }

    fn settle_startup(mut state: AppState) {
        for msg in [
            Msg::BriefingCheckpointLoaded {
                invalid_date: false,
                since_utc: None,
                portfolio: Default::default(),
            },
            Msg::PromptTemplateFilesLoaded,
            Msg::PromptContextsLoaded {
                contexts: HashMap::new(),
            },
            Msg::LlmMetadataLoaded {
                active_versions: [
                    PromptId::ArticleTriage,
                    PromptId::ArticleSummary,
                    PromptId::ArticleSignalCandidate,
                ]
                .into_iter()
                .map(|id| (id, 1))
                .collect(),
                effective_models: [
                    PromptId::ArticleTriage,
                    PromptId::ArticleSummary,
                    PromptId::ArticleSignalCandidate,
                ]
                .into_iter()
                .map(|id| (id, "fixture-model".into()))
                .collect(),
            },
        ] {
            state = update(state, msg).0;
        }
        assert_eq!(
            state.startup_readiness(),
            harvester_core::StartupReadinessStatus::Ready
        );
        assert_eq!(
            state.archive_meter_view().status,
            harvester_core::ArchiveMeterStatus::NotScoredYet
        );
        assert_eq!(state.archive_meter_view().selected_count, 0);
    }

    #[test]
    fn hydrate_state_from_disk_reduces_exclusions_before_startup_replies() {
        let dir = tempfile::tempdir().unwrap();
        let paths = missing_dates_fixture(dir.path());
        let overrides: std::collections::HashSet<_> = [harvester_core::OverrideKey {
            signal_key: "saved-exclusion".into(),
            prompt_id: PromptId::ArticleSignalCandidate.to_string(),
            prompt_version: 1,
        }]
        .into_iter()
        .collect();
        crate::signal_candidate_overrides_store::save(
            &paths.signal_candidate_overrides_path,
            &overrides
                .iter()
                .cloned()
                .map(Into::into)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let (state, effects) =
            hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        assert_eq!(state.signal_exclusions().excluded(), &overrides);
        let inputs = state.startup_inputs();
        assert_eq!(
            inputs.checkpoint,
            harvester_core::StartupInputOutcome::Pending
        );
        assert_eq!(
            inputs.prompt_metadata,
            harvester_core::StartupInputOutcome::Pending
        );
        assert_eq!(
            inputs.prompt_contexts,
            harvester_core::StartupInputOutcome::Pending
        );
        assert_eq!(
            inputs.initial_article_window,
            harvester_core::InitialArticleWindowOutcome::Pending
        );
        for required in [
            Effect::LoadBriefingCheckpoint,
            Effect::LoadLlmMetadata,
            Effect::LoadPromptContexts,
            Effect::LoadPromptTemplateFiles,
        ] {
            assert!(effects.contains(&required));
        }
        let (state, _, pumped) = pump_pre_triage_refresh(state);
        assert!(pumped);
        assert_eq!(state.signal_exclusions().excluded(), &overrides);
    }

    fn missing_dates_fixture(output: &std::path::Path) -> RuntimePaths {
        let paths = undated_jobs(output);
        write_dated_article(output);
        paths
    }

    fn undated_jobs(output: &std::path::Path) -> RuntimePaths {
        let paths = RuntimePaths::with_defaults(output.to_path_buf());
        std::fs::write(&paths.state_path, r#"(completed: [
            (url: "https://example.com/recover#fragment", tokens: Some(12), bytes: Some(240), links: []),
            (url: "https://example.com/no-file", tokens: Some(10), bytes: Some(120), links: [])
        ], pending_intake: ["https://example.com/pending"])"#).unwrap();
        paths
    }

    fn write_dated_article(output: &std::path::Path) {
        let (_, document) = harvester_engine::build_markdown_document(
            "https://example.com/recover",
            Some("Recovered date"),
            "utf-8",
            "2026-09-20T09:15:00Z",
            "An article with frontmatter and a missing runtime timestamp.",
            &harvester_engine::WhitespaceTokenCounter,
        );
        std::fs::write(output.join("recover.md"), document).unwrap();
    }

    fn window(state: AppState) -> AppState {
        update(
            state,
            Msg::BriefingCheckpointLoaded {
                invalid_date: false,
                portfolio: Default::default(),
                since_utc: Some("2026-09-01T00:00:00Z".into()),
            },
        )
        .0
    }

    #[test]
    fn startup_recovers_frontmatter_fetch_time_and_lowers_hidden_count() {
        let dir = tempfile::tempdir().unwrap();
        let paths = undated_jobs(dir.path());
        let before = update(
            AppState::new(),
            Msg::RestoreCompletedJobs(paths.read_runtime().unwrap().snapshot.jobs),
        )
        .0;
        assert_eq!(
            window(before)
                .view()
                .desktop_job_list
                .hidden_without_fetch_time,
            2
        );
        write_dated_article(dir.path());
        let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        let state = window(state);
        assert_eq!(state.view().desktop_job_list.hidden_without_fetch_time, 1);
        assert_eq!(state.view().desktop_job_list.rows.len(), 1);
        assert_eq!(
            state.completed_jobs_snapshot()[0].fetched_utc.as_deref(),
            Some("2026-09-20T09:15:00+00:00")
        );
        assert_eq!(
            harvester_core::PersistenceSnapshot::capture(&state).pending_intake,
            ["https://example.com/pending"]
        );
    }

    #[test]
    fn job_without_article_stays_hidden_survives_restart_and_blocks_redownload() {
        let dir = tempfile::tempdir().unwrap();
        let paths = missing_dates_fixture(dir.path());
        let persistence = paths.read_startup();
        assert!(persistence.runtime.is_ok());
        let writers = persistence.writers();
        let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
        let (tx, _) = mpsc::channel();
        let runner = EffectRunner::new(
            paths.clone(),
            tx,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(crate::PersistenceWorker::new(
                writers,
                paths.state_path.clone(),
            )),
        );
        // Persistence still travels through the reducer-emitted effect and runner.
        let (state, effects) = update(
            state,
            Msg::FetchOutcomeClassified {
                job_id: 2,
                class: harvester_engine::FetchOutcomeClass::Success,
                failure_label: None,
                recorded_at: Utc::now(),
            },
        );
        assert!(effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));
        runner.enqueue(effects);
        drop(runner);
        let (restored, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        let restored = window(restored);
        assert_eq!(
            restored.view().desktop_job_list.hidden_without_fetch_time,
            1
        );
        assert_eq!(restored.view().desktop_job_list.rows.len(), 1);
        assert_eq!(restored.completed_jobs_snapshot().len(), 2);
        let missing = restored
            .completed_jobs_snapshot()
            .into_iter()
            .find(|job| job.url.ends_with("no-file"))
            .unwrap();
        assert!(missing.fetched_utc.is_none());
        assert_eq!(state.completed_jobs_snapshot().len(), 2);
        let (restored, _) = update(
            restored,
            Msg::InputChanged("https://example.com/no-file".into()),
        );
        let (restored, effects) = update(restored, Msg::UrlsSubmitted);
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, Effect::EnqueueUrl { .. })));
        assert_eq!(restored.completed_jobs_snapshot().len(), 2);
    }

    #[test]
    fn recovery_persists_once_and_second_start_does_not_rescan_hidden_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let paths = missing_dates_fixture(dir.path());
        let persistence = paths.read_startup();
        assert!(persistence.runtime.is_ok());
        let writers = persistence.writers();
        let (state, effects) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
        let persistence = effects
            .into_iter()
            .filter(|effect| matches!(effect, Effect::PersistRuntimeState { .. }))
            .collect::<Vec<_>>();
        assert_eq!(persistence.len(), 1);
        let (tx, _) = mpsc::channel();
        let runner = EffectRunner::new(
            paths.clone(),
            tx,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(crate::PersistenceWorker::new(
                writers,
                paths.state_path.clone(),
            )),
        );
        runner.enqueue(persistence);
        drop(runner);
        assert!(std::fs::read_to_string(&paths.state_path)
            .unwrap()
            .contains("fetch_time_recovery_done: true"));
        assert_eq!(state.completed_jobs_snapshot().len(), 2);
        // If another scan runs it would now find this previously unrecoverable date.
        std::fs::write(
            dir.path().join("late.md"),
            "---\nurl: https://example.com/no-file\nfetched_utc: 2026-09-20T09:15:00Z\n---\nBody",
        )
        .unwrap();
        let (restored, effects) =
            hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));
        assert_eq!(restored.completed_jobs_snapshot().len(), 2);
        assert!(restored
            .completed_jobs_snapshot()
            .iter()
            .find(|job| job.url.ends_with("no-file"))
            .unwrap()
            .fetched_utc
            .is_none());
        assert_eq!(
            window(restored)
                .view()
                .desktop_job_list
                .hidden_without_fetch_time,
            1
        );
    }

    #[test]
    fn startup_backup_notices_reach_the_existing_owner_status() {
        for corrupt in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
            let original = if corrupt {
                "truncated state"
            } else {
                "(completed: [])"
            };
            std::fs::write(&paths.state_path, original).unwrap();
            std::fs::write(
                dir.path().join(".harvester_state.pre-slim.ron"),
                "owner backup",
            )
            .unwrap();
            let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
            let notice = state.view().checkpoint_status_message.unwrap();
            assert_eq!(notice.lines().count(), 1);
            let name = notice
                .split("preserved in ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap();
            assert!(name.starts_with(".harvester_state.pre-slim-"));
            assert!(!name.starts_with(".harvester_state.pre-slim-partial-"));
            assert_eq!(
                std::fs::read_to_string(dir.path().join(name)).unwrap(),
                original
            );
            assert_eq!(
                std::fs::read_to_string(dir.path().join(".harvester_state.pre-slim.ron")).unwrap(),
                "owner backup"
            );
        }
    }

    #[test]
    fn parse_llm_max_concurrency_uses_default_when_missing_or_invalid() {
        assert_eq!(parse_llm_max_concurrency_requests(None), 10);
        assert_eq!(
            parse_llm_max_concurrency_requests(Some("not-a-number")),
            DEFAULT_LLM_MAX_CONCURRENT_REQUESTS
        );
        assert_eq!(
            parse_llm_max_concurrency_requests(Some("")),
            DEFAULT_LLM_MAX_CONCURRENT_REQUESTS
        );
    }

    #[test]
    fn parse_llm_max_concurrency_clamps_to_valid_range() {
        assert_eq!(parse_llm_max_concurrency_requests(Some("1")), 1);
        assert_eq!(parse_llm_max_concurrency_requests(Some("3")), 3);
        assert_eq!(parse_llm_max_concurrency_requests(Some("999")), 10);
        assert_eq!(parse_llm_max_concurrency_requests(Some("0")), 1);
        assert_eq!(parse_llm_max_concurrency_requests(Some(" 2 ")), 2);
    }

    #[test]
    fn both_hosts_and_keyless_startup_agree_on_article_models() {
        let expected = HashMap::from([
            (PromptId::ArticleTriage, "gpt-6-luna".to_owned()),
            (PromptId::ArticleSummary, "gpt-5.4-mini".to_owned()),
            (PromptId::ArticleSignalCandidate, "gpt-5.4-mini".to_owned()),
        ]);
        assert_eq!(default_effective_model_map(), expected);
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_owned());
        for (prefix, fallback) in [("session-", "gpt-6-luna"), ("batch-", "gpt-4o-mini")] {
            let defaults = HostLlmDefaults {
                default_model: ModelId::new(ProviderKind::OpenAi, fallback),
                session_id_prefix: prefix,
            };
            let (config, _) = llm_config_with_provider(
                &paths,
                1,
                &defaults,
                Arc::new(harvester_engine::llm::MockLlmProvider::new()),
            );
            assert_eq!(effective_model_map(&config), expected);
        }
    }

    #[test]
    fn desktop_default_budget_reaches_startup_state_and_llm_worker() {
        use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind};

        let dir = tempfile::tempdir().expect("tempdir");
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        let llm_concurrency = parse_llm_max_concurrency_requests(None);
        let defaults = HostLlmDefaults {
            default_model: ModelId::new(ProviderKind::OpenAi, "host-fallback"),
            session_id_prefix: "test-",
        };
        let provider = Arc::new(MockLlmProvider::new());
        let (msg_tx, _msg_rx) = mpsc::channel();
        let (_runner, config) = build_effect_runner_with_provider(
            &paths,
            msg_tx,
            llm_concurrency,
            &defaults,
            provider,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(crate::NoOpRuntimePersistenceSink),
            None,
        );
        let (state, _) = prepare_desktop_startup_state(
            AppState::new(),
            &paths,
            paths.read_startup(),
            llm_concurrency,
            None,
            None,
        );

        assert_eq!(state.llm_max_in_flight(), 10);
        assert_eq!(config.max_concurrent_requests, 10);
    }

    #[test]
    fn hydrate_state_schedules_llm_metadata_load_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());

        let (_, effects) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());

        assert_eq!(
            effects
                .iter()
                .filter(|effect| matches!(effect, Effect::LoadLlmMetadata))
                .count(),
            1
        );
    }

    #[test]
    fn desktop_bootstrap_marks_missing_and_blank_keys_unavailable() {
        use crate::credentials::{ApiKey, CredentialEntry, KeyEncoding, KeyReadOutcome};
        for (outcome, warning) in [
            (
                KeyReadOutcome::NotFound,
                "OpenAI key not found in Credential Manager (Harvester/OpenAI)",
            ),
            (
                KeyReadOutcome::Empty,
                "OpenAI key is empty in Credential Manager (Harvester/OpenAI)",
            ),
            (
                KeyReadOutcome::Unreadable {
                    entry: CredentialEntry::OpenAi,
                },
                "Credential Manager entry Harvester/OpenAI could not be read",
            ),
        ] {
            let (environment, logs) = crate::test_logs::capture(|| {
                host_ai_environment_from_key(outcome, "LLM features disabled")
            });
            assert_eq!(logs.len(), 1);
            assert!(logs[0].contains(warning), "{logs:?}");
            assert!(logs[0].contains("LLM features disabled"), "{logs:?}");
            assert!(environment.api_key.is_none());
            assert_eq!(
                environment.availability,
                AiAvailability::Unavailable {
                    reason: harvester_core::AiUnavailableReason::MissingApiKey,
                }
            );

            let temp = tempfile::tempdir().expect("tempdir");
            let paths = RuntimePaths::with_defaults(temp.path().to_path_buf());
            let (state, _) = prepare_desktop_startup_state(
                AppState::new(),
                &paths,
                paths.read_startup(),
                DEFAULT_LLM_MAX_CONCURRENT_REQUESTS,
                Some(environment.availability),
                None,
            );
            assert_eq!(
                state.ai_availability(),
                &AiAvailability::Unavailable {
                    reason: harvester_core::AiUnavailableReason::MissingApiKey,
                }
            );
        }

        let key = KeyReadOutcome::Found {
            key: ApiKey::from_trusted("test-key".into()),
            chars: 8,
            encoding: KeyEncoding::Utf8,
        };
        let (available, logs) = crate::test_logs::capture(|| {
            host_ai_environment_from_key(key, "LLM features disabled")
        });
        assert!(logs.is_empty());
        assert!(available.api_key.is_some());
        assert_eq!(available.availability, AiAvailability::Available);
    }
}
