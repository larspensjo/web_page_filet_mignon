use crate::{runner::DispatchLoopOptions, Args};
use harvester_core::{Effect, Msg};
use harvester_io::{
    credentials::{read_host_keys, StoredKeyAccess, StoredKeyReads},
    host_bootstrap::{
        build_effect_runner, read_startup_key_outcomes, EffectRunnerBuild, HostKeys,
        HostLlmDefaults,
    },
    EffectRunner, NoOpPlatformHandler, PersistenceWorker, PersistenceWriters, RunKind,
    RuntimePaths, SourceLog,
};
use std::{sync::mpsc, time::Duration};

pub type InterruptHandler = Box<dyn Fn() + Send + Sync>;
pub(crate) type RunnerBuilder = dyn FnOnce(
    &RuntimePaths,
    &Args,
    mpsc::Sender<Msg>,
    HostKeys,
    &HostLlmDefaults,
    PersistenceWriters,
) -> Result<EffectRunnerBuild, String>;
type EffectRouter = dyn Fn(&EffectRunner, Vec<Effect>);

/// Batch host dependencies at the boundaries for credentials, effects, and signals.
pub struct HostServices {
    pub(crate) read_keys: Box<dyn FnOnce() -> StoredKeyReads>,
    pub(crate) build_runner: Box<RunnerBuilder>,
    pub(crate) install_interrupt: Box<dyn FnOnce(InterruptHandler)>,
    pub(crate) route_effects: Box<EffectRouter>,
    pub(crate) on_morning_work_settled: Option<Box<dyn FnOnce()>>,
    pub(crate) archive_clock: Option<fn() -> chrono::DateTime<chrono::Utc>>,
    pub(crate) dispatch_options: DispatchLoopOptions,
}

/// The runtime saver, with the record of where links came from. An import run
/// takes in saved pages instead of polling, so it keeps no record.
#[doc(hidden)]
pub fn persistence_sink(
    paths: &RuntimePaths,
    args: &Args,
    writers: PersistenceWriters,
) -> PersistenceWorker {
    let worker = PersistenceWorker::new(writers, paths.state_path.clone());
    if args.import_saved_web_dir.is_some() {
        return worker;
    }
    let (kind, commit) = if args.archive_out.is_some() {
        (RunKind::Morning, crate::read_morning_commit())
    } else {
        (RunKind::Plain, None)
    };
    worker.with_source_log(SourceLog::start(paths, kind, commit))
}

impl HostServices {
    pub fn production(use_stored_keys: bool) -> Self {
        Self::with_stored_access(StoredKeyAccess::from_launch_flag(use_stored_keys))
    }

    pub(crate) fn with_stored_access(access: Option<StoredKeyAccess>) -> Self {
        Self::with_adapters(
            move || read_startup_key_outcomes(access.as_ref(), read_host_keys),
            |paths, args, tx, keys, defaults, writers| {
                build_effect_runner(
                    paths,
                    tx,
                    args.llm_concurrency,
                    defaults,
                    Box::new(NoOpPlatformHandler),
                    Box::new(persistence_sink(paths, args, writers)),
                    keys,
                    crate::runner::BATCH_AI_DISABLED_WARNING,
                )
            },
            |handler| ctrlc::set_handler(handler).expect("Error setting signal handler"),
        )
    }

    pub fn with_adapters(
        read_keys: impl FnOnce() -> StoredKeyReads + 'static,
        build_runner: impl FnOnce(
                &RuntimePaths,
                &Args,
                mpsc::Sender<Msg>,
                HostKeys,
                &HostLlmDefaults,
                PersistenceWriters,
            ) -> Result<EffectRunnerBuild, String>
            + 'static,
        install_interrupt: impl FnOnce(InterruptHandler) + 'static,
    ) -> Self {
        Self {
            read_keys: Box::new(read_keys),
            build_runner: Box::new(build_runner),
            install_interrupt: Box::new(install_interrupt),
            route_effects: Box::new(EffectRunner::enqueue),
            on_morning_work_settled: None,
            archive_clock: None,
            dispatch_options: DispatchLoopOptions::batch(),
        }
    }

    /// The contract host can fix the export instant independently of today's date.
    /// Only one export is possible per fixed instant. Reusing the previous
    /// rounded export bound panics because a fixed clock cannot advance.
    #[doc(hidden)]
    pub fn with_archive_clock(mut self, clock: fn() -> chrono::DateTime<chrono::Utc>) -> Self {
        self.archive_clock = Some(clock);
        self
    }

    pub fn with_watchdog_timeout(mut self, timeout: Duration) -> Self {
        self.dispatch_options.watchdog_timeout = timeout;
        self
    }

    pub fn with_effect_router(
        mut self,
        route_effects: impl Fn(&EffectRunner, Vec<Effect>) + 'static,
    ) -> Self {
        self.route_effects = Box::new(route_effects);
        self
    }

    /// Lets the contract host enqueue a reply after the work loop returns.
    #[doc(hidden)]
    pub fn with_morning_work_settled(mut self, callback: impl FnOnce() + 'static) -> Self {
        self.on_morning_work_settled = Some(Box::new(callback));
        self
    }
}
