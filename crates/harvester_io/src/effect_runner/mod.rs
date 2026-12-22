use std::collections::HashMap;
use std::path::Path;
use std::sync::{atomic::AtomicBool, mpsc, Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use engine_logging::{engine_error, engine_info, engine_warn};
use harvester_core::{Effect, JobResultKind, Msg, PersistenceSnapshot};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{LlmHandle, PromptRegistry};
use harvester_engine::{
    EngineConfig, EngineEvent, EngineHandle, FailureKind, FetchSettings, UrlPolicy,
};

mod archive_progress;
mod configuration;
mod dispatch;
mod overrides;
mod poll;
mod worker;

use crate::effect_helpers::{map_llm_event, map_stage};
use crate::RuntimePaths;

const MAX_LOG_URL_LEN: usize = 96;

fn truncate_url_for_log(url: &str) -> String {
    if url.chars().count() <= MAX_LOG_URL_LEN {
        return url.to_string();
    }
    let mut short: String = url.chars().take(MAX_LOG_URL_LEN).collect();
    short.push_str("...");
    short
}

fn forward_llm_events(
    receiver: &Mutex<mpsc::Receiver<harvester_engine::llm::LlmEvent>>,
    llm_tx: &mpsc::Sender<Msg>,
    timeline: &Mutex<crate::run_timeline::RunTimeline>,
    stop_requested: &AtomicBool,
) {
    // The worker sends adjacent completion/usage pairs, or usage alone
    // on reset. Reduce usage first so the last completion cannot settle
    // the run (or refill a slot) before its cost and halt are visible.
    let mut pending_completion = None;
    loop {
        let event = {
            let guard = receiver.lock().expect("LLM event receiver lock");
            guard.recv()
        };
        let Ok(event) = event else { break };
        let msg = map_llm_event(event);
        let next_completion = if matches!(msg, Msg::LlmCompleted { .. }) {
            timeline
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .llm_completed(&msg, Instant::now());
            Some(msg)
        } else {
            if llm_tx.send(msg).is_err() {
                break;
            }
            None
        };
        // A missing usage event must not discard the previous completion.
        if let Some(completion) = pending_completion.take() {
            if llm_tx.send(completion).is_err() {
                break;
            }
        }
        pending_completion = next_completion;
    }
    if let Some(completion) = pending_completion {
        let _ = llm_tx.send(completion);
    }
    if !stop_requested.load(std::sync::atomic::Ordering::Acquire) {
        engine_warn!("[llm-forwarder] worker reply channel closed unexpectedly");
        let _ = llm_tx.send(Msg::LlmWorkerStopped {
            reason: "AI worker stopped".into(),
        });
    }
}

fn is_actionable_job_failure(kind: &FailureKind) -> bool {
    matches!(
        kind,
        FailureKind::InvalidUrl
            | FailureKind::ProcessingError
            | FailureKind::ProcessingTimeout { .. }
            | FailureKind::UrlPolicyViolation { .. }
            | FailureKind::PathPolicyViolation { .. }
            | FailureKind::LlmError { .. }
            | FailureKind::LlmValidationFailed { .. }
    )
}

/// Trait for platform-specific effect handling (e.g., opening URLs in browser)
pub trait PlatformEffectHandler: Send + Sync {
    fn open_url(&self, url: &str);
}

/// No-op handler for batch/headless mode
pub struct NoOpPlatformHandler;

impl PlatformEffectHandler for NoOpPlatformHandler {
    fn open_url(&self, _url: &str) {
        engine_warn!("[effect] OpenUrlInBrowser ignored in headless mode");
    }
}

/// Sink for reducer-emitted runtime persistence snapshots.
pub trait RuntimePersistenceSink: Send + Sync {
    fn runtime_writer(&self) -> Option<Arc<crate::RuntimeStateWriter>> {
        None
    }
    fn enqueue(&self, snapshot: PersistenceSnapshot);
    fn flush(&self) -> std::io::Result<()> {
        Ok(())
    }
    fn set_message_sender(&self, _sender: mpsc::Sender<Msg>) {}
    /// The record of where links came from. A sink without one writes none.
    fn source_log(&self) -> Option<Arc<crate::SourceLog>> {
        None
    }
    /// Sinks suppressing runtime snapshots still service independent link effects.
    fn store_article_links(
        &self,
        output: &Path,
        url: String,
        links: Vec<harvester_engine::ExtractedLink>,
        observer: Option<FileWriteObserver>,
    ) {
        crate::article_links::store_observed(output, &url, &links, &observer);
    }
}
pub type FileWriteObserver = Arc<dyn Fn(&Path, u64, Duration) + Send + Sync>;

impl RuntimePersistenceSink for crate::PersistenceWorker {
    fn flush(&self) -> std::io::Result<()> {
        if let Some(Err(error)) = self.source_log.as_ref().map(|log| log.flush()) {
            engine_warn!("[source-record] {error}");
        }
        crate::PersistenceWorker::flush(self)
    }
    fn source_log(&self) -> Option<Arc<crate::SourceLog>> {
        self.source_log.clone()
    }
    fn runtime_writer(&self) -> Option<Arc<crate::RuntimeStateWriter>> {
        self.writer.clone()
    }
    fn store_article_links(
        &self,
        output: &Path,
        url: String,
        links: Vec<harvester_engine::ExtractedLink>,
        observer: Option<FileWriteObserver>,
    ) {
        crate::PersistenceWorker::enqueue_links(self, output.to_path_buf(), url, links, observer);
    }
    fn set_message_sender(&self, sender: mpsc::Sender<Msg>) {
        crate::PersistenceWorker::set_message_sender(self, sender);
    }
    fn enqueue(&self, snapshot: PersistenceSnapshot) {
        crate::PersistenceWorker::enqueue(self, snapshot);
    }
}

/// No-op sink for modes whose contract forbids runtime-state writes.
pub struct NoOpRuntimePersistenceSink;

impl RuntimePersistenceSink for NoOpRuntimePersistenceSink {
    fn enqueue(&self, _snapshot: PersistenceSnapshot) {}
}

/// Effect runner that orchestrates IO effects.
///
pub struct EffectRunner {
    engine: EngineHandle,
    timeline: Arc<Mutex<crate::run_timeline::RunTimeline>>,
    corpus_scan_index: Arc<Mutex<harvester_engine::CorpusScanIndex>>,
    corpus_scan_reset_requested: Arc<AtomicBool>,
    msg_tx: mpsc::Sender<Msg>,
    paths: RuntimePaths,
    url_policy: UrlPolicy,
    fetch_settings: FetchSettings,
    brave_key: Option<Arc<crate::credentials::ApiKey>>,
    llm_handle: Option<LlmHandle>,
    llm_max_input_bytes: Option<usize>,
    prompt_registry: Arc<RwLock<PromptRegistry>>,
    llm_metadata_models: HashMap<PromptId, String>,
    platform_handler: Box<dyn PlatformEffectHandler>,
    /// Host-selected sink for reducer-emitted runtime persistence snapshots.
    persistence_sink: Box<dyn RuntimePersistenceSink>,
    file_write_observer: Option<FileWriteObserver>,
    archive_publication_observer: Option<crate::archive_publication::ArchivePublicationObserver>,
    archive_receipts: Arc<Mutex<ArchiveReceipts>>,
    override_writer: overrides::Writer,
    #[cfg(any(test, feature = "test-engine-config"))]
    override_delay: Duration,
    result_sink: Box<dyn crate::result_sink::ResultSink>,
}

#[derive(Default)]
struct ArchiveReceipts {
    // One morning request per runner. A stop or lost reply drops the unpublished bytes with it.
    preparing: Option<u64>,
    prepared: Option<archive_progress::PreparedPublication>,
    publication: Option<archive_progress::PublicationProgress>,
    record_save: Option<(u64, Result<(), String>)>,
}

impl EffectRunner {
    /// Shares the I/O timeline with a host's post-reducer observer without locking the runner.
    pub fn reducer_observer(
        &self,
        host: &str,
    ) -> impl FnMut(&str, Duration, &harvester_core::AppState) + Send + 'static {
        let timeline = Arc::clone(&self.timeline);
        let host = host.to_owned();
        move |kind, elapsed, state| {
            let lines = timeline
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .observe_reducer(state, kind, elapsed, Instant::now(), &host);
            for line in lines {
                engine_info!("{}", line);
            }
        }
    }

    fn send_llm_message(&self, message: Msg) {
        self.timeline
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .llm_completed(&message, Instant::now());
        let _ = self.msg_tx.send(message);
    }

    pub fn new(
        paths: RuntimePaths,
        msg_tx: mpsc::Sender<Msg>,
        platform_handler: Box<dyn PlatformEffectHandler>,
        persistence_sink: Box<dyn RuntimePersistenceSink>,
    ) -> Self {
        let registry = Arc::new(RwLock::new(PromptRegistry::with_defaults()));
        Self::with_optional_llm(
            paths,
            msg_tx,
            None,
            None,
            registry,
            crate::host_bootstrap::default_effective_model_map(),
            platform_handler,
            persistence_sink,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_llm(
        paths: RuntimePaths,
        msg_tx: mpsc::Sender<Msg>,
        llm_handle: LlmHandle,
        llm_max_input_bytes: usize,
        prompt_registry: Arc<RwLock<PromptRegistry>>,
        llm_metadata_models: HashMap<PromptId, String>,
        platform_handler: Box<dyn PlatformEffectHandler>,
        persistence_sink: Box<dyn RuntimePersistenceSink>,
    ) -> Self {
        Self::with_optional_llm(
            paths,
            msg_tx,
            Some(llm_handle),
            Some(llm_max_input_bytes),
            prompt_registry,
            llm_metadata_models,
            platform_handler,
            persistence_sink,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_llm_and_file_write_observer(
        paths: RuntimePaths,
        msg_tx: mpsc::Sender<Msg>,
        llm_handle: LlmHandle,
        llm_max_input_bytes: usize,
        prompt_registry: Arc<RwLock<PromptRegistry>>,
        llm_metadata_models: HashMap<PromptId, String>,
        platform_handler: Box<dyn PlatformEffectHandler>,
        persistence_sink: Box<dyn RuntimePersistenceSink>,
        file_write_observer: FileWriteObserver,
    ) -> Self {
        Self::with_optional_llm(
            paths,
            msg_tx,
            Some(llm_handle),
            Some(llm_max_input_bytes),
            prompt_registry,
            llm_metadata_models,
            platform_handler,
            persistence_sink,
            Some(file_write_observer),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_optional_llm(
        paths: RuntimePaths,
        msg_tx: mpsc::Sender<Msg>,
        llm_handle: Option<LlmHandle>,
        llm_max_input_bytes: Option<usize>,
        prompt_registry: Arc<RwLock<PromptRegistry>>,
        llm_metadata_models: HashMap<PromptId, String>,
        platform_handler: Box<dyn PlatformEffectHandler>,
        persistence_sink: Box<dyn RuntimePersistenceSink>,
        file_write_observer: Option<FileWriteObserver>,
    ) -> Self {
        let mut config = EngineConfig::default_with_output(paths.output_dir.clone());
        config.fetched_utc = Arc::new(|| Utc::now().to_rfc3339());
        let url_policy = config.url_policy.clone();
        let fetch_settings = config.fetch_settings.clone();

        let engine = EngineHandle::new(config);

        let result_sink = Box::new(crate::result_sink::CoalescingResultSink::new(
            paths.clone(),
            msg_tx.clone(),
            file_write_observer.clone(),
        ));
        persistence_sink.set_message_sender(msg_tx.clone());
        let runner = Self {
            timeline: Arc::new(Mutex::new(crate::run_timeline::RunTimeline::default())),
            corpus_scan_index: Arc::new(Mutex::new(harvester_engine::CorpusScanIndex::default())),
            corpus_scan_reset_requested: Arc::new(AtomicBool::new(false)),
            engine,
            msg_tx: msg_tx.clone(),
            paths,
            url_policy,
            fetch_settings,
            brave_key: None,
            llm_handle,
            llm_max_input_bytes,
            prompt_registry,
            llm_metadata_models,
            platform_handler,
            override_writer: Default::default(),
            #[cfg(any(test, feature = "test-engine-config"))]
            override_delay: Duration::ZERO,
            result_sink,
            persistence_sink,
            file_write_observer,
            archive_publication_observer: None,
            archive_receipts: Arc::default(),
        };
        runner.spawn_event_loop(msg_tx);
        runner
    }

    /// Test-only constructor that accepts a pre-built [`EngineConfig`] so tests
    /// can override URL policy (e.g. `block_private_ips: false`) to reach a
    /// local mock server without going through the full public constructors.
    #[cfg(any(test, feature = "test-engine-config"))]
    #[doc(hidden)]
    pub fn with_engine_config(
        paths: RuntimePaths,
        msg_tx: mpsc::Sender<Msg>,
        engine_config: EngineConfig,
        platform_handler: Box<dyn PlatformEffectHandler>,
        persistence_sink: Box<dyn RuntimePersistenceSink>,
    ) -> Self {
        let url_policy = engine_config.url_policy.clone();
        let fetch_settings = engine_config.fetch_settings.clone();
        let engine = EngineHandle::new(engine_config);

        let result_sink = Box::new(crate::result_sink::CoalescingResultSink::new(
            paths.clone(),
            msg_tx.clone(),
            None,
        ));
        persistence_sink.set_message_sender(msg_tx.clone());
        let runner = Self {
            timeline: Arc::new(Mutex::new(crate::run_timeline::RunTimeline::default())),
            corpus_scan_index: Arc::new(Mutex::new(harvester_engine::CorpusScanIndex::default())),
            corpus_scan_reset_requested: Arc::new(AtomicBool::new(false)),
            engine,
            msg_tx: msg_tx.clone(),
            paths,
            url_policy,
            fetch_settings,
            brave_key: None,
            llm_handle: None,
            llm_max_input_bytes: None,
            prompt_registry: Arc::new(RwLock::new(PromptRegistry::with_defaults())),
            llm_metadata_models: HashMap::new(),
            platform_handler,
            override_writer: Default::default(),
            #[cfg(any(test, feature = "test-engine-config"))]
            override_delay: Duration::ZERO,
            result_sink,
            persistence_sink,
            file_write_observer: None,
            archive_publication_observer: None,
            archive_receipts: Arc::default(),
        };
        runner.spawn_event_loop(msg_tx);
        runner
    }

    pub(crate) fn with_brave_key(mut self, key: Option<crate::credentials::ApiKey>) -> Self {
        self.brave_key = key.map(Arc::new);
        self
    }

    pub fn with_result_sink(mut self, sink: Box<dyn crate::result_sink::ResultSink>) -> Self {
        self.result_sink = sink;
        self
    }

    pub fn with_archive_publication_observer(
        mut self,
        observer: crate::archive_publication::ArchivePublicationObserver,
    ) -> Self {
        self.archive_publication_observer = Some(observer);
        self
    }

    pub fn archive_preparation_active(&self, request_id: u64) -> bool {
        self.archive_receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .preparing
            == Some(request_id)
    }

    /// The last completed step and whether the worker can still replace the target.
    pub fn archive_publication_progress(&self, request_id: u64) -> Option<(Instant, bool)> {
        self.archive_receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publication
            .as_ref()
            .filter(|progress| progress.request_id == request_id)
            .map(|progress| (progress.last_step_at, progress.can_still_publish))
    }

    /// Kept-file facts are recorded as soon as the copy has its final name.
    pub fn archive_publication_previous(
        &self,
        request_id: u64,
    ) -> Option<crate::archive_publication::ArchivePublication> {
        self.archive_receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publication
            .as_ref()
            .filter(|progress| progress.request_id == request_id)
            .and_then(|progress| progress.previous.clone())
    }

    /// The completed checkpoint write can be observed when its reply channel closes.
    pub fn portfolio_save_receipt(&self, save_id: u64) -> Option<Result<(), String>> {
        self.archive_receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record_save
            .as_ref()
            .filter(|(id, _)| *id == save_id)
            .map(|(_, result)| result.clone())
    }

    #[cfg(any(test, feature = "test-engine-config"))]
    pub fn with_first_override_delay(mut self, delay: Duration) -> Self {
        self.override_delay = delay;
        self
    }

    pub fn flush_results(&self) -> std::io::Result<()> {
        self.result_sink.flush()
    }

    pub fn source_log(&self) -> Option<Arc<crate::SourceLog>> {
        self.persistence_sink.source_log()
    }

    pub fn flush_runtime_state(&self) -> std::io::Result<()> {
        self.persistence_sink.flush()
    }

    pub fn enqueue(&self, effects: Vec<Effect>) {
        for effect in effects {
            let started = Instant::now();
            let is_enqueue = matches!(effect, Effect::EnqueueUrl { .. });
            if let Effect::EnqueueUrl { job_id, .. } = &effect {
                self.timeline
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .download_queued(*job_id);
            }
            if let Effect::RequestLlmCompletion {
                request_id,
                prompt_id,
                ..
            } = &effect
            {
                self.timeline
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .llm_dispatched(*request_id, *prompt_id, started);
            }
            if let Err(reason) = self.validate_effect(&effect) {
                self.reject_effect(effect, reason);
            } else {
                self.execute_effect(effect);
            }
            if is_enqueue {
                self.timeline
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .enqueue_handed_off(started.elapsed());
            }
        }
    }

    fn spawn_event_loop(&self, msg_tx: mpsc::Sender<Msg>) {
        // Engine event loop
        let engine = self.engine.clone();
        let engine_tx = msg_tx.clone();
        let timeline = Arc::clone(&self.timeline);
        thread::spawn(move || loop {
            if let Some(event) = engine.try_recv() {
                match event {
                    EngineEvent::Progress(progress) => {
                        let _ = engine_tx.send(Msg::JobProgress {
                            job_id: progress.job_id,
                            stage: map_stage(progress.stage),
                            tokens: progress.tokens,
                            bytes: progress.bytes,
                        });
                    }
                    EngineEvent::JobCompleted {
                        job_id,
                        result,
                        timing,
                        sent_at,
                    } => {
                        timeline
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .download_completed(job_id, &timing, &result, sent_at, Instant::now());
                        if let Err(FailureKind::QuotaExceeded { description }) = &result {
                            engine_info!(
                                "[download-quota] job_id={job_id} deferred: {description}"
                            );
                            let _ = engine_tx.send(Msg::JobDeferred { job_id });
                            continue;
                        }
                        // Record the fetch classification before the terminal job message.
                        let _ = engine_tx.send(Msg::FetchOutcomeClassified {
                            job_id,
                            class: harvester_engine::classify_fetch_outcome(&result),
                            failure_label: result.as_ref().err().map(|kind| kind.to_string()),
                            recorded_at: Utc::now(),
                        });
                        let msg = match result {
                            Ok(outcome) => Msg::JobDone {
                                job_id,
                                result: JobResultKind::Success,
                                extracted_links: outcome.extracted_links,
                                fetched_utc: outcome.fetched_utc,
                                final_url: Some(outcome.final_url),
                            },
                            Err(failure_kind) => {
                                let reason = failure_kind.to_string();
                                if is_actionable_job_failure(&failure_kind) {
                                    engine_warn!("Job {} failed: {}", job_id, reason);
                                } else {
                                    engine_info!("Job {} failed: {}", job_id, reason);
                                }
                                Msg::JobDone {
                                    job_id,
                                    result: if matches!(failure_kind, FailureKind::Cancelled) {
                                        JobResultKind::Cancelled
                                    } else {
                                        JobResultKind::Failed { reason }
                                    },
                                    extracted_links: Vec::new(),
                                    final_url: None,
                                    fetched_utc: None,
                                }
                            }
                        };
                        let _ = engine_tx.send(msg);
                    }
                }
            } else {
                thread::sleep(Duration::from_millis(20));
            }
        });

        // LLM event loop
        if let Some(llm_handle) = &self.llm_handle {
            let llm_tx = msg_tx.clone();
            let receiver = llm_handle.event_receiver();
            let timeline = Arc::clone(&self.timeline);
            let stop_requested = llm_handle.stop_requested();
            thread::spawn(move || {
                forward_llm_events(&receiver, &llm_tx, &timeline, &stop_requested)
            });
        }
    }

    fn validate_effect(&self, effect: &Effect) -> Result<(), String> {
        match effect {
            Effect::EnqueueUrl { url, .. } => {
                let parsed =
                    url::Url::parse(url).map_err(|err| format!("invalid url {}: {}", url, err))?;
                self.url_policy
                    .check(&parsed)
                    .map_err(|violation| format!("url policy violation: {}", violation))?;
                Ok(())
            }
            Effect::RequestLlmCompletion { input_content, .. } => {
                if let Some(max) = self.llm_max_input_bytes {
                    if input_content.len() > max {
                        return Err(format!(
                            "LLM input too large: {} > {}",
                            input_content.len(),
                            max
                        ));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn reject_effect(&self, effect: Effect, reason: String) {
        // Send appropriate failure message based on effect type
        match effect {
            Effect::EnqueueUrl { job_id, .. } => {
                engine_error!(
                    "[effect] operation=enqueue job_id={} rejected={}",
                    job_id,
                    reason
                );
                let _ = self.msg_tx.send(Msg::JobDone {
                    job_id,
                    result: JobResultKind::Failed { reason },
                    extracted_links: Vec::new(),
                    final_url: None,
                    fetched_utc: None,
                });
            }
            Effect::RequestLlmCompletion {
                request_id,
                prompt_id,
                ..
            } => {
                engine_error!(
                    "[effect] operation=llm request_id={} prompt_id={:?} rejected={}",
                    request_id,
                    prompt_id,
                    reason
                );
                self.send_llm_message(Msg::LlmCompleted {
                    request_id,
                    result: harvester_core::LlmResultKind::Failed { reason },
                    metadata: None,
                });
            }
            _ => {
                engine_error!("[effect] rejected={}", reason);
            }
        }
    }
}

pub(super) fn observe_file_write(
    observer: &Option<FileWriteObserver>,
    path: &Path,
    elapsed: Duration,
) {
    if let Some(observer) = observer {
        let bytes = std::fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        observer(path, bytes, elapsed);
    }
}

impl Drop for EffectRunner {
    fn drop(&mut self) {
        self.flush_overrides();
        if let Err(error) = self.flush_results() {
            engine_error!("[results] runner drop flush failed: {}", error);
        }
        engine_info!("[effect] EffectRunner dropped, stopping engine");
        self.engine.stop(true);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod restart_tests;
