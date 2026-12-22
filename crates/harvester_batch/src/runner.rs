use crate::archive_result::{ArchiveResult, Status};
use crate::cli::{validate_archive_out, Args, CheckpointCommand};
use crate::{HostServices, InterruptHandler};
use chrono::Utc;
use crossterm::{cursor::Show, QueueableCommand};
use engine_logging::{engine_info, engine_warn};
use harvester_core::{AppState, Msg};
use harvester_engine::llm::{ModelId, ProviderKind, OPENAI_MODEL_GPT_4O_MINI};
use harvester_io::{
    acquire_lock,
    credentials::{KeyReadOutcome, StoredKeyAccess},
    host_bootstrap::HostLlmDefaults,
    load_checkpoint_record, load_sources,
    run_lock::{acquire_lock_typed, LockError},
    save_briefing_checkpoint, CheckpointRead, EffectRunner, PersistenceWriters, RuntimePaths,
    RuntimeWriteNotice, SourceRegistryLoad, StartupPersistence, COMMAND_LINE_LOCK_IDENTITY,
};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod archive;
mod bootstrap;
mod dispatch_loop;
#[cfg(test)]
mod download_limit_tests;
#[cfg(test)]
mod interrupt_tests;
mod live_progress;
mod reporting;
#[cfg(test)]
mod source_record_tests;

pub(crate) const BATCH_AI_DISABLED_WARNING: &str = "AI triage/summary features disabled";

pub(crate) fn batch_host_llm_defaults() -> HostLlmDefaults {
    HostLlmDefaults {
        default_model: ModelId::new(ProviderKind::OpenAi, OPENAI_MODEL_GPT_4O_MINI),
        session_id_prefix: "batch-",
    }
}

pub(crate) use bootstrap::{apply_llm_availability, apply_signal_candidate_selection_settings};
#[cfg(test)]
use dispatch_loop::prepare_startup_window;
#[cfg(test)]
use dispatch_loop::run_dispatch_loop;
#[cfg(test)]
use dispatch_loop::run_dispatch_loop_with_tick_interval;
use dispatch_loop::{
    reduce_and_dispatch, run_dispatch_loop_with_state_observer, wait_for_startup, DispatchError,
};
pub(crate) use dispatch_loop::{
    should_log_batch_msg, summarize_batch_msg, CycleOutcome, DispatchLoopOptions,
    MAX_DISPATCH_INBOX_BATCH,
};

use live_progress::LiveBatchProgress;
pub(crate) use reporting::CycleStartWorkReporter;
use reporting::{
    format_startup_notice, print_final_summary, print_poll_stats, PollSummaryReporter,
};

// Jobs created during dispatch include URLs that have not started downloading.
fn queued_urls(initial_jobs: usize, final_jobs: usize) -> usize {
    final_jobs.saturating_sub(initial_jobs)
}

pub(crate) fn exit_code_with_shutdown(default_exit_code: i32, shutdown_requested: bool) -> i32 {
    if shutdown_requested {
        130
    } else {
        default_exit_code
    }
}

fn determine_exit_code(outcome: CycleOutcome, source_registry_failed: bool) -> i32 {
    i32::from(source_registry_failed || outcome == CycleOutcome::TotalFailure)
}

/// Run one poll, download and synchronous processing cycle, then exit.
pub fn run(args: Args, stored_keys: Option<StoredKeyAccess>) -> Result<i32, String> {
    run_with_services(args, HostServices::with_stored_access(stored_keys))
}

pub(crate) fn run_with_services(args: Args, services: HostServices) -> Result<i32, String> {
    let commit = crate::read_morning_commit();
    let target = args.archive_out.clone();
    let outcome = run_host(args, services)?;
    match outcome {
        HostOutcome::Plain(code) => Ok(code),
        HostOutcome::Archive(result) => {
            engine_info!(
                "[morning-archive] target={} status={} reason={}",
                target
                    .as_deref()
                    .map_or_else(String::new, |path| path.display().to_string()),
                result.status.as_str(),
                result.reason.unwrap_or("none")
            );
            println!("{}", result.line(commit.as_deref()));
            Ok(result.status.exit_code())
        }
    }
}

enum HostOutcome {
    Plain(i32),
    Archive(ArchiveResult),
}

impl From<ArchiveResult> for HostOutcome {
    fn from(result: ArchiveResult) -> Self {
        Self::Archive(result)
    }
}

fn report_plain_cycle_error(error: DispatchError) -> Result<(), String> {
    let error = match error {
        DispatchError::InterruptedDrainStalled(message) => message,
        DispatchError::Fatal(message) => return Err(message),
    };
    engine_warn!("[batch] interrupted drain failed: {error}");
    eprintln!("harvester_batch: interrupted drain failed: {error}");
    Ok(())
}

fn run_host(args: Args, services: HostServices) -> Result<HostOutcome, String> {
    engine_info!("[batch] Starting harvester_batch");
    engine_info!("[batch] output_dir: {:?}", args.output_dir);
    engine_info!("[batch] sources: {:?}", args.sources_path());
    engine_info!(
        "[batch] signal_candidate_threshold: {:?}",
        args.signal_candidate_threshold
    );
    engine_info!("[batch] Initializing runtime paths");

    let sources_path = args.sources_path();
    let paths = RuntimePaths::new(
        args.output_dir.clone(),
        sources_path,
        args.contexts_dir.clone(),
        args.prompts_dir.clone(),
    );
    let morning = args.archive_out.is_some();
    let checkpoint_command = args.checkpoint_command();
    if let Some(target) = &args.archive_out {
        if !matches!(&checkpoint_command, Ok(None)) || args.import_saved_web_dir.is_some() {
            return Ok(ArchiveResult::new(Status::UsageError, Some("invalid_arguments")).into());
        }
        if let Err(error) = validate_archive_out(target, &paths.output_dir) {
            engine_warn!(
                "[morning-archive] target={} reason=invalid_archive_out detail={error}",
                target.display()
            );
            eprintln!("harvester_batch: {error}");
            return Ok(ArchiveResult::new(Status::UsageError, Some("invalid_archive_out")).into());
        }
    }

    // Handle checkpoint commands before entering the batch loop.
    match checkpoint_command? {
        Some(CheckpointCommand::Show) => {
            execute_checkpoint_show(&paths.briefing_checkpoint_path);
            return Ok(HostOutcome::Plain(0));
        }
        Some(cmd) => {
            let _lock_guard = acquire_lock(
                &paths.output_dir,
                COMMAND_LINE_LOCK_IDENTITY,
                args.force_unlock,
            )?;
            execute_checkpoint_write(cmd, &paths)?;
            return Ok(HostOutcome::Plain(0));
        }
        None => {}
    }

    engine_info!("[batch] Acquiring lock");
    let _lock_guard = match acquire_lock_typed(
        &paths.output_dir,
        COMMAND_LINE_LOCK_IDENTITY,
        args.force_unlock,
    ) {
        Ok(guard) => guard,
        Err(error) if morning => {
            eprintln!("harvester_batch: {error}");
            return Ok(match error {
                LockError::Held { holder, .. } => {
                    let mut result = ArchiveResult::new(Status::Locked, None);
                    result.lock_holder = Some(holder);
                    result.into()
                }
                error @ LockError::Io(_) => {
                    engine_warn!("[batch] failed to acquire output lock: {error}");
                    ArchiveResult::new(Status::CycleFailed, Some("startup_stalled")).into()
                }
            });
        }
        Err(error) => return Err(error.to_string()),
    };

    // Install signal handler immediately after lock acquisition so Ctrl-C always
    // reaches the shared graceful-shutdown path for every execution mode.
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let interactive = std::io::stdout().is_terminal() && std::io::stderr().is_terminal();
    (services.install_interrupt)(signal_handler(Arc::clone(&shutdown_flag), interactive));

    let keys = bootstrap::report_startup_keys((services.read_keys)());
    if morning {
        let reason = match &keys.openai {
            KeyReadOutcome::Found { .. } => None,
            KeyReadOutcome::Unreadable { .. } => Some("credential_unreadable"),
            _ => Some("missing_openai_key"),
        };
        if let Some(reason) = reason {
            return Ok(ArchiveResult::new(Status::UsageError, Some(reason)).into());
        }
    }

    // Import mode: branch before source loading
    if let Some(import_dir) = &args.import_saved_web_dir {
        engine_info!("[batch] Import mode: dir={}", import_dir.display());
        return crate::import_mode::run_import_mode(
            &paths,
            &args,
            import_dir.clone(),
            Arc::clone(&shutdown_flag),
            keys,
            services.build_runner,
        )
        .map(HostOutcome::Plain);
    }

    // Validate source configuration
    engine_info!(
        "[batch] Loading source registry from {:?}",
        paths.sources_path
    );
    match load_sources(&paths.sources_path) {
        SourceRegistryLoad::Loaded(loaded) => engine_info!(
            "[batch] Source registry entries loaded={} path={}",
            loaded.registry.sources.len(),
            paths.sources_path.display()
        ),
        SourceRegistryLoad::Missing => engine_info!(
            "[batch] Source registry path={} result=missing",
            paths.sources_path.display()
        ),
        SourceRegistryLoad::Unreadable { error } => engine_warn!(
            "[batch] Source registry path={} result=unreadable error={error}",
            paths.sources_path.display()
        ),
    }

    let (msg_tx, msg_rx) = mpsc::channel::<Msg>();
    if interactive {
        println!("{}", format_startup_notice("one cycle"));
    }
    let persistence = paths.read_startup();
    let writers = persistence.writers();
    let (mut state, effect_runner, startup_effects) = match bootstrap::prepare_runtime(
        &paths,
        &args,
        msg_tx.clone(),
        keys,
        services.build_runner,
        persistence,
    ) {
        Ok(runtime) => runtime,
        Err(error) if morning => {
            engine_warn!("[batch] failed to prepare runtime: {error}");
            return Ok(ArchiveResult::new(Status::CycleFailed, Some("startup_stalled")).into());
        }
        Err(error) => return Err(error),
    };
    if !morning && state.runtime_state_unavailable_notice().is_some() {
        return Ok(HostOutcome::Plain(1));
    }
    state.set_source_registry_path_explicit(args.sources.is_some());
    // Morning pipeline requests go directly through the reducer. The host's
    // sender must not keep a broken worker channel artificially open.
    let plain_tx = if morning {
        drop(msg_tx);
        None
    } else {
        Some(msg_tx)
    };
    let mut effect_sink = |effects| (services.route_effects)(&effect_runner, effects);
    let mut reducer_observer = effect_runner.reducer_observer("batch");
    effect_sink(startup_effects);
    let startup_result = wait_for_startup(
        &mut state,
        &msg_rx,
        &mut effect_sink,
        &mut reducer_observer,
        morning.then_some(shutdown_flag.as_ref()),
        services.dispatch_options.watchdog_timeout,
    );
    if morning {
        let startup_outcome = if shutdown_flag.load(Ordering::Relaxed) {
            Some(archive::cycle_failure(&state, "interrupted"))
        } else if let Some(outcome) = state.batch_archive_outcome() {
            let mut result = ArchiveResult::from_outcome(outcome);
            result.since_utc = state.batch_archive_since_utc();
            Some(result)
        } else if let Err(error) = &startup_result {
            engine_warn!("[batch] startup stalled: {error}");
            Some(archive::cycle_failure(&state, "startup_stalled"))
        } else {
            None
        };
        if let Some(result) = startup_outcome {
            let _ = drain_and_persist(&paths, &state, effect_runner, &writers, None);
            state = apply_pending_persistence_notices(state, &msg_rx);
            print_persistence_notices(&state, true);
            return Ok(result.into());
        }
    }
    if let Err(error) = startup_result {
        drop(effect_runner);
        state = apply_pending_persistence_notices(state, &msg_rx);
        if state.runtime_state_unavailable_notice().is_some() {
            print_persistence_notices(&state, true);
            return Ok(HostOutcome::Plain(1));
        }
        return Err(error);
    }
    let source_log = effect_runner.source_log();
    let run_started_at = Instant::now();
    let initial_jobs = state.batch_observation().jobs_total;
    let mut progress = LiveBatchProgress::new(interactive);
    if !interactive {
        println!("[batch] started mode=one-cycle");
    }
    progress.paint(&state, state.llm_quota().usage.cost_microdollars, true);
    let mut cycle_outcome = CycleOutcome::Success;
    let mut poll_summary = PollSummaryReporter::default();
    let mut after_dispatch =
        |outcome, state: &AppState, progress: &mut live_progress::LiveSystemBatchProgress| {
            cycle_outcome = outcome;
            let obs = state.batch_observation();
            if let Some(summary) = poll_summary.take(&obs.source_poll_stats) {
                progress.suspend_for_output();
                println!("{summary}");
                progress.resume(state, state.llm_quota().usage.cost_microdollars);
            }
        };
    let (archive_result, plain_cycle_result) = if let Some(target) = args.archive_out.as_deref() {
        let cycle_started = state.runtime_state_unavailable_notice().is_none();
        let dispatched = if cycle_started {
            reduce_and_dispatch(
                &mut state,
                Msg::PipelineRunRequested {
                    scope: harvester_core::PipelineRunScope::Full,
                },
                &mut effect_sink,
                &mut reducer_observer,
            );
            run_dispatch_loop_with_state_observer(
                &mut state,
                &msg_rx,
                &mut effect_sink,
                &mut reducer_observer,
                &shutdown_flag,
                services.dispatch_options,
                Some(&mut progress),
            )
            .map(Some)
        } else {
            Ok(None)
        };
        let failures = state.batch_archive_source_failures();
        if !failures.is_empty() {
            progress.suspend_for_output();
            archive::report_failed_sources(failures);
        }
        let mut result = match dispatched {
            Ok(outcome) => {
                if let Some(outcome) = outcome {
                    after_dispatch(outcome, &state, &mut progress);
                    if let Some(on_work_settled) = services.on_morning_work_settled {
                        on_work_settled();
                    }
                }
                archive::finish_archive(
                    &mut state,
                    target,
                    &msg_rx,
                    &effect_runner,
                    &mut effect_sink,
                    &mut reducer_observer,
                    &shutdown_flag,
                    services.dispatch_options.watchdog_timeout,
                    services.archive_clock,
                )
            }
            Err(error) => {
                engine_warn!("[batch] cycle stalled: {}", String::from(error));
                let reason = if shutdown_flag.load(Ordering::Relaxed) {
                    "interrupted"
                } else {
                    "cycle_stalled"
                };
                archive::cycle_failure(&state, reason)
            }
        };
        let waiting = state.batch_archive_waiting_urls();
        if !waiting.is_empty() {
            progress.suspend_for_output();
            let phrase = if waiting.len() == 1 {
                "article waits"
            } else {
                "articles wait"
            };
            let line = format!(
                "[morning-archive] {} {phrase} for a later morning",
                waiting.len()
            );
            engine_info!("{line}");
            println!("{line}");
            for url in waiting {
                engine_info!("[morning-archive] waiting url={url}");
                println!("  {url}");
            }
        }
        result.cost_microdollars = cycle_started.then(|| state.llm_quota().usage.cost_microdollars);
        (Some(result), Ok(()))
    } else {
        let cycle_result = execute_cycle_with_sink(
            &writers,
            &mut state,
            &paths,
            plain_tx.as_ref().expect("plain cycle sender"),
            &msg_rx,
            &mut effect_sink,
            &mut reducer_observer,
            &shutdown_flag,
            &mut progress,
            after_dispatch,
            services.dispatch_options,
            None,
        );
        (None, cycle_result)
    };
    let result_save_error = if plain_cycle_result.is_ok() {
        drain_and_persist(&paths, &state, effect_runner, &writers, plain_tx.as_ref())
    } else {
        drop(effect_runner);
        None
    };
    state = apply_pending_persistence_notices(state, &msg_rx);
    if state.runtime_state_unavailable_notice().is_none() {
        if let Err(error) = plain_cycle_result {
            progress.suspend_for_output();
            report_plain_cycle_error(error)?;
        }
    }
    progress.set_stopping(shutdown_flag.load(Ordering::Relaxed));
    progress.paint(&state, state.llm_quota().usage.cost_microdollars, true);
    progress.suspend_for_output();
    print_final_summary(
        queued_urls(initial_jobs, state.batch_observation().jobs_total),
        run_started_at.elapsed(),
        state.run_progress(),
        if archive_result.is_none() {
            state.run_failures()
        } else {
            Default::default()
        },
    );
    progress.finish();
    print_persistence_notices(&state, true);
    engine_info!("[batch] Shutdown complete");
    if let Some(mut result) = archive_result {
        if result.status == Status::Exported
            && result.reason.is_none()
            && result_save_error.is_some()
        {
            result.reason = Some("results_not_saved");
        }
        if let Some(log) = &source_log {
            log.end_morning(&result.morning_end());
            if let Err(error) = log.flush() {
                engine_warn!("[source-record] {error}");
            }
        }
        return Ok(result.into());
    }
    let source_registry_failure = state.source_registry_failure_message();
    if let Some(message) = &source_registry_failure {
        println!("{message}");
    }
    if state.runtime_state_unavailable_notice().is_some() {
        return Ok(HostOutcome::Plain(1));
    }
    Ok(HostOutcome::Plain(exit_code_with_shutdown(
        if let Some(reason) = state
            .result_store_failure()
            .map(str::to_owned)
            .or_else(|| result_save_error.map(|e| e.to_string()))
        {
            eprintln!("Final summary: AI features unavailable: {reason}");
            1
        } else {
            determine_exit_code(cycle_outcome, source_registry_failure.is_some())
        },
        shutdown_flag.load(Ordering::Relaxed),
    )))
}

pub(crate) fn print_persistence_notices(state: &AppState, summary: bool) {
    let prefix = if summary { "Final summary: " } else { "" };
    for notice in [state.runtime_state_notice(), state.blacklist_notice()]
        .into_iter()
        .flatten()
    {
        println!("{prefix}{notice}");
    }
}

pub(crate) fn apply_pending_persistence_notices(
    mut state: AppState,
    msg_rx: &mpsc::Receiver<Msg>,
) -> AppState {
    // The writer can report its first refusal after the work loop has settled.
    for msg in msg_rx.try_iter().filter(|msg| {
        matches!(
            msg,
            Msg::BlacklistNotice { .. } | Msg::RuntimeStateReappeared { .. }
        )
    }) {
        state = harvester_core::update(state, msg).0;
    }
    state
}

fn drain_and_persist(
    paths: &RuntimePaths,
    state: &AppState,
    runner: EffectRunner,
    writers: &PersistenceWriters,
    refusal_tx: Option<&mpsc::Sender<Msg>>,
) -> Option<std::io::Error> {
    engine_info!("[batch] Graceful shutdown: draining effects and persisting final state");
    runner.flush_overrides();
    let error = runner.flush_results().err();
    if let Some(error) = &error {
        engine_warn!("[batch] result flush failed: {error}");
    }
    // Stop the ordered persistence sinks before the final synchronous save.
    drop(runner);
    persist_cycle_state(writers, paths, state, None, refusal_tx);
    error
}

/// Prepare the same hydrated batch state and startup window for a host that
/// supplies its own effect sink. The sink runs on the host/effect boundary;
/// reducer policy remains in `harvester_core`.
pub fn prepare_cycle_state_with_effect_sink(
    persistence: StartupPersistence,
    paths: &RuntimePaths,
    args: &Args,
    msg_rx: &mpsc::Receiver<Msg>,
    effect_sink: &mut dyn FnMut(Vec<harvester_core::Effect>),
    reducer_observer: &mut dyn FnMut(&str, Duration, &AppState),
) -> Result<AppState, String> {
    let (hydrated_state, startup_effects) =
        bootstrap::hydrate_batch_state(paths, args, persistence);
    let mut state = bootstrap::apply_llm_availability(
        hydrated_state,
        harvester_core::AiAvailability::Available,
    );
    if !startup_effects.is_empty() {
        effect_sink(startup_effects);
    }
    dispatch_loop::prepare_startup_window_with_sink(
        &mut state,
        msg_rx,
        effect_sink,
        reducer_observer,
    )?;
    Ok(state)
}

/// Request and run one normal Full batch cycle through the production reducer
/// dispatch loop, using the host-provided effect sink.
#[allow(clippy::too_many_arguments)]
pub fn run_single_cycle_with_effect_sink(
    writers: &PersistenceWriters,
    state: &mut AppState,
    paths: &RuntimePaths,
    msg_tx: &mpsc::Sender<Msg>,
    msg_rx: &mpsc::Receiver<Msg>,
    effect_sink: &mut dyn FnMut(Vec<harvester_core::Effect>),
    reducer_observer: &mut dyn FnMut(&str, Duration, &AppState),
    file_write_observer: &harvester_io::FileWriteObserver,
) -> Result<(), String> {
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let initial_jobs = state.batch_observation().jobs_total;
    let mut progress = LiveBatchProgress::new(false);
    println!("[batch] started mode=one-cycle");
    progress.paint(state, state.llm_quota().usage.cost_microdollars, true);
    execute_cycle_with_sink(
        writers,
        state,
        paths,
        msg_tx,
        msg_rx,
        effect_sink,
        reducer_observer,
        &shutdown_flag,
        &mut progress,
        |_, _, _| {},
        DispatchLoopOptions::batch(),
        Some(file_write_observer),
    )?;
    progress.paint(state, state.llm_quota().usage.cost_microdollars, true);
    progress.suspend_for_output();
    let obs = state.batch_observation();
    print_final_summary(
        queued_urls(initial_jobs, obs.jobs_total),
        started.elapsed(),
        state.run_progress(),
        state.run_failures(),
    );
    print_poll_stats(&obs.source_poll_stats);
    progress.finish();
    Ok(())
}

pub fn persist_final_cycle_state(
    writers: &PersistenceWriters,
    paths: &RuntimePaths,
    state: &AppState,
    observer: Option<&harvester_io::FileWriteObserver>,
) {
    persist_cycle_state(writers, paths, state, observer, None);
}

#[allow(clippy::too_many_arguments)]
fn execute_cycle_with_sink<F>(
    writers: &PersistenceWriters,
    state: &mut AppState,
    paths: &RuntimePaths,
    msg_tx: &mpsc::Sender<Msg>,
    msg_rx: &mpsc::Receiver<Msg>,
    effect_sink: &mut dyn FnMut(Vec<harvester_core::Effect>),
    reducer_observer: &mut dyn FnMut(&str, Duration, &AppState),
    shutdown_flag: &Arc<AtomicBool>,
    progress: &mut live_progress::LiveSystemBatchProgress,
    after_dispatch: F,
    options: DispatchLoopOptions,
    file_write_observer: Option<&harvester_io::FileWriteObserver>,
) -> Result<(), DispatchError>
where
    F: FnOnce(CycleOutcome, &AppState, &mut live_progress::LiveSystemBatchProgress),
{
    let outcome = dispatch_cycle_with_state_observer(
        state,
        msg_tx,
        msg_rx,
        effect_sink,
        reducer_observer,
        shutdown_flag,
        Some(progress),
        options,
    )?;
    after_dispatch(outcome, state, progress);
    // The reducer loop is the sole state owner. This checkpoint can race the
    // debounced writer; final shutdown writes again after the runner stops.
    engine_info!("[batch] Persisting state");
    progress.paint(state, state.llm_quota().usage.cost_microdollars, true);
    persist_cycle_state(writers, paths, state, file_write_observer, Some(msg_tx));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn dispatch_cycle_with_state_observer(
    state: &mut AppState,
    msg_tx: &mpsc::Sender<Msg>,
    msg_rx: &mpsc::Receiver<Msg>,
    effect_sink: &mut dyn FnMut(Vec<harvester_core::Effect>),
    reducer_observer: &mut dyn FnMut(&str, Duration, &AppState),
    shutdown_flag: &Arc<AtomicBool>,
    progress: Option<&mut live_progress::LiveSystemBatchProgress>,
    options: DispatchLoopOptions,
) -> Result<CycleOutcome, DispatchError> {
    {
        msg_tx
            .send(Msg::PipelineRunRequested {
                scope: harvester_core::PipelineRunScope::Full,
            })
            .map_err(|error| {
                DispatchError::Fatal(format!("Failed to request full pipeline run: {error}"))
            })?;
    }
    dispatch_loop::run_dispatch_loop_with_state_observer(
        state,
        msg_rx,
        effect_sink,
        reducer_observer,
        shutdown_flag,
        options,
        progress,
    )
}

// Keep existing timing-only test fixtures exercising the same dispatch implementation.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn dispatch_cycle_with_sink(
    state: &mut AppState,
    msg_tx: &mpsc::Sender<Msg>,
    msg_rx: &mpsc::Receiver<Msg>,
    sink: &mut dyn FnMut(Vec<harvester_core::Effect>),
    observer: &mut dyn FnMut(&str, Duration),
    shutdown: &Arc<AtomicBool>,
    progress: Option<&mut live_progress::LiveSystemBatchProgress>,
) -> Result<CycleOutcome, String> {
    dispatch_cycle_with_state_observer(
        state,
        msg_tx,
        msg_rx,
        sink,
        &mut |kind, elapsed, _| observer(kind, elapsed),
        shutdown,
        progress,
        DispatchLoopOptions::batch(),
    )
    .map_err(String::from)
}

fn persist_cycle_state(
    writers: &PersistenceWriters,
    paths: &RuntimePaths,
    state: &AppState,
    observer: Option<&harvester_io::FileWriteObserver>,
    refusal_tx: Option<&mpsc::Sender<Msg>>,
) {
    let started = Instant::now();
    if let Some(writer) = &writers.runtime {
        let snapshot = harvester_core::PersistenceSnapshot::capture(state);
        if let Err(error) = writer.publish(&snapshot, |notice| {
            if let (Some(tx), RuntimeWriteNotice::Reappeared(_)) = (refusal_tx, &notice) {
                let _ = tx.send(notice.into());
            } else {
                println!("{notice}");
            }
        }) {
            engine_warn!(
                "[batch] failed to save runtime state {}: {}",
                paths.state_path.display(),
                error
            );
        } else if let (Some(observer), Ok(metadata)) =
            (observer, std::fs::metadata(&paths.state_path))
        {
            observer(&paths.state_path, metadata.len(), started.elapsed());
        }
    } else {
        engine_logging::engine_debug!(
            "[batch] skipping runtime save path={}",
            paths.state_path.display()
        );
    }
    if let Some(writer) = &writers.blacklist {
        let started = Instant::now();
        if let Err(error) = writer.publish(state.blacklist(), |message| {
            if let Some(tx) = refusal_tx {
                let _ = tx.send(Msg::BlacklistNotice { message });
            } else {
                println!("{message}");
            }
        }) {
            engine_warn!("[batch] failed to save blacklist: {error}");
        } else if let (Some(observer), Ok(metadata)) = (observer, std::fs::metadata(writer.path()))
        {
            observer(writer.path(), metadata.len(), started.elapsed());
        }
    }
}

fn execute_checkpoint_show(path: &Path) {
    let since = match load_checkpoint_record(path) {
        CheckpointRead::Missing => None,
        CheckpointRead::Loaded { checkpoint, .. } => checkpoint.since_utc,
        CheckpointRead::Malformed {
            recovered_since_utc,
            position,
        } => {
            eprintln!(
                "harvester_batch: warning: malformed checkpoint {} at {position}; the morning run stops until the checkpoint is changed",
                path.display()
            );
            recovered_since_utc
        }
        CheckpointRead::Unreadable(reason) => {
            engine_warn!("[briefing-checkpoint] {reason}");
            eprintln!("harvester_batch: warning: {reason}");
            None
        }
    };
    println!("{}", since.as_deref().unwrap_or("NONE"));
}

/// Writes or clears the briefing checkpoint file.
///
/// Called after the output lock is already held.
fn execute_checkpoint_write(cmd: CheckpointCommand, paths: &RuntimePaths) -> Result<(), String> {
    execute_checkpoint_write_at(cmd, paths, Utc::now())
}
fn execute_checkpoint_write_at(
    cmd: CheckpointCommand,
    paths: &RuntimePaths,
    now: chrono::DateTime<Utc>,
) -> Result<(), String> {
    use harvester_core::ExclusionWindow;
    let previous = match load_checkpoint_record(&paths.briefing_checkpoint_path) {
        CheckpointRead::Missing => Some(ExclusionWindow { since_utc: None }),
        CheckpointRead::Loaded {
            checkpoint,
            invalid_date: false,
        } => Some(ExclusionWindow {
            since_utc: checkpoint.since_utc.and_then(|s| s.parse().ok()),
        }),
        _ => None,
    };
    let value = match cmd {
        CheckpointCommand::Set(ts) => Some(ts),
        CheckpointCommand::SetNow => Some(now.to_rfc3339()),
        CheckpointCommand::Clear => None,
        CheckpointCommand::Show => unreachable!("Show is handled before lock acquisition"),
    };
    let kept_copy = save_briefing_checkpoint(&paths.briefing_checkpoint_path, value.as_deref())?;
    engine_info!("[briefing-checkpoint] CLI saved since_utc={value:?}");
    if let Some(path) = kept_copy {
        eprintln!(
            "harvester_batch: the damaged checkpoint was kept as {}; morning records start anew",
            path.display()
        );
    }
    // The CLI validates Set. An invalid date is never a known empty checkpoint.
    if let Ok(since_utc) = value.as_deref().map(str::parse).transpose() {
        let current = ExclusionWindow { since_utc };
        if previous != Some(current) {
            let path = &paths.signal_candidate_overrides_path;
            if let Err(error) = prune_overrides(path, current, previous) {
                let warning = format!(
                    "checkpoint saved, but exclusion cleanup failed for {}: {error}",
                    path.display()
                );
                engine_warn!("[briefing-checkpoint] {warning}");
                eprintln!("harvester_batch: warning: {warning}");
            }
        }
    }
    Ok(())
}

fn prune_overrides(
    path: &Path,
    current: harvester_core::ExclusionWindow,
    previous: Option<harvester_core::ExclusionWindow>,
) -> std::io::Result<()> {
    let mut entries = harvester_io::load_signal_candidate_overrides(path)?;
    let ended = harvester_core::signal_candidate::end_for_checkpoint(&mut entries, current);
    if ended > 0 {
        harvester_io::save_signal_candidate_overrides(path, &entries)?;
        engine_info!(
            "[signal-overrides] cause=CLI ended={ended} previous={previous:?} current={current:?}"
        );
    }
    Ok(())
}

/// Installs a signal handler for SIGINT/SIGTERM.
///
/// The first interrupt requests the runner's graceful shutdown path. The lock
/// remains held until `LockGuard` drops after the run returns. A second signal
/// hard-exits so a stuck network call cannot make the process unkillable.
fn signal_handler(shutdown_flag: Arc<AtomicBool>, interactive: bool) -> InterruptHandler {
    Box::new(move || {
        if shutdown_flag.swap(true, Ordering::Relaxed) {
            eprintln!("harvester_batch: interrupted again — exiting immediately");
            // The process exits without unwinding on the second interrupt, so
            // Drop cannot restore a cursor hidden by the progress block.
            let mut stdout = std::io::stdout();
            restore_cursor_before_immediate_exit(&mut stdout, interactive);
            std::process::exit(130);
        }
        eprintln!("harvester_batch: interrupted — shutting down; lock remains held");
    })
}

fn restore_cursor_before_immediate_exit<W: Write>(stdout: &mut W, interactive: bool) {
    if interactive {
        let _ = stdout.queue(Show);
        let _ = stdout.flush();
    }
}

#[cfg(test)]
mod tests;
