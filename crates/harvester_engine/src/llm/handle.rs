use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, RwLock, Weak,
    },
    thread,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

use engine_logging::{engine_error, engine_info, engine_warn};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::runtime::Runtime;

use crate::llm::{
    pricing::PricingRegistry,
    prompt::{
        is_draft_version, render_template, PromptId, PromptRegistry, PromptTemplateOwned,
        PromptVersion, TemplateVars,
    },
    quota::{LlmQuotaTracker, LlmQuotas, LlmUsageTotals, RunBudgetExceeded},
    replay::{content_hash, persist_replay_record, ReplayRecord},
    run_metadata::{CacheStatus, LlmFailureMetadata, LlmRunMetadata, LlmRunMetadataInit},
    types::{ChatMessage, ChatRole, LlmError, LlmRequest, ModelId, ProviderKind},
    validation::{validate_summary_with_repairs, validate_triage, ValidationError},
};
use crate::persist::PersistError;

/// Configuration for the LLM worker + handle.
pub type ReplayWriteObserver = Arc<dyn Fn(&Path, u64, Duration) + Send + Sync>;

pub const MAX_RATE_LIMIT_RETRIES: u32 = 3;

#[derive(Clone)]
pub struct LlmConfig {
    pub provider: Arc<dyn crate::llm::provider::LlmProvider>,
    pub default_model: ModelId,
    pub triage_model: Option<ModelId>,
    pub summary_model: Option<ModelId>,
    pub signal_candidate_model: Option<ModelId>,
    pub registry: Arc<RwLock<PromptRegistry>>,
    pub quotas: LlmQuotas,
    pub output_dir: PathBuf,
    pub pricing: PricingRegistry,
    /// Maximum byte length of the input content passed to the worker.
    pub max_input_bytes: usize,
    pub timestamp_utc: Arc<dyn Fn() -> String + Send + Sync>,
    pub session_id: String,
    pub replay_write_observer: Option<ReplayWriteObserver>,
    /// Maximum number of concurrent LLM requests. Defaults to 1 (serial). Max enforced at 10.
    pub max_concurrent_requests: usize,
    pub retry_delays: LlmRetryDelays,
}

/// Worker retry delays; injectable without changing either retry budget.
#[derive(Clone, Debug)]
pub struct LlmRetryDelays {
    pub transient: Duration,
    pub rate_limit_backoff: [Duration; 3],
    pub rate_limit_max: Duration,
}

impl Default for LlmRetryDelays {
    fn default() -> Self {
        Self {
            transient: Duration::from_secs(2),
            rate_limit_backoff: [2, 4, 8].map(Duration::from_secs),
            rate_limit_max: Duration::from_secs(20),
        }
    }
}

impl LlmRetryDelays {
    fn rate_limit_wait(&self, retry: usize, retry_after_secs: Option<u64>) -> Duration {
        match retry_after_secs {
            Some(secs) => Duration::from_secs(secs).min(self.rate_limit_max),
            None => self.rate_limit_backoff[retry]
                .mul_f64(0.75 + fastrand::f64() * 0.5)
                .min(self.rate_limit_max),
        }
    }
}

impl LlmConfig {
    pub fn replay_output_dir(&self) -> PathBuf {
        self.output_dir.join("llm_results")
    }
}

fn persist_record_with_observer(
    config: &LlmConfig,
    record: &ReplayRecord,
) -> Result<(), PersistError> {
    let started = Instant::now();
    let path = persist_replay_record(&config.replay_output_dir(), record)?;
    if let Some(observer) = &config.replay_write_observer {
        if let Ok(metadata) = std::fs::metadata(&path) {
            observer(&path, metadata.len(), started.elapsed());
        }
    }
    Ok(())
}

/// Handle allowing effect runners to submit requests to the worker.
#[derive(Clone)]
pub struct LlmHandle {
    commands: Arc<CommandPort>,
    event_rx: Arc<Mutex<mpsc::Receiver<LlmEvent>>>,
}

struct CommandPort {
    sender: Mutex<Option<mpsc::Sender<LlmCommand>>>,
    stop_requested: Arc<AtomicBool>,
}

impl Drop for CommandPort {
    fn drop(&mut self) {
        // Set this before dropping the last sender wakes the worker.
        self.stop_requested.store(true, Ordering::Release);
    }
}

impl LlmHandle {
    pub fn new(config: LlmConfig) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let handle = Self::from_channels(cmd_tx, event_rx);
        let port = Arc::downgrade(&handle.commands);
        thread::spawn(move || worker_loop(cmd_rx, event_tx, config, port));
        handle
    }

    /// Channel boundary for hosts providing a substitute worker in contract tests.
    #[doc(hidden)]
    pub fn from_channels(
        cmd_tx: mpsc::Sender<LlmCommand>,
        event_rx: mpsc::Receiver<LlmEvent>,
    ) -> Self {
        Self {
            commands: Arc::new(CommandPort {
                sender: Mutex::new(Some(cmd_tx)),
                stop_requested: Arc::new(AtomicBool::new(false)),
            }),
            event_rx: Arc::new(Mutex::new(event_rx)),
        }
    }

    pub fn stop_requested(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.commands.stop_requested)
    }

    pub fn send(&self, cmd: LlmCommand) -> Result<(), mpsc::SendError<LlmCommand>> {
        let mut sender = self.commands.sender.lock().unwrap();
        if matches!(cmd, LlmCommand::Stop) {
            self.commands.stop_requested.store(true, Ordering::Release);
            return match sender.take() {
                Some(tx) => tx.send(cmd),
                None => Err(mpsc::SendError(cmd)),
            };
        }
        match sender.as_ref() {
            Some(tx) => tx.send(cmd),
            None => Err(mpsc::SendError(cmd)),
        }
    }

    pub fn event_receiver(&self) -> Arc<Mutex<mpsc::Receiver<LlmEvent>>> {
        Arc::clone(&self.event_rx)
    }

    /// Retrieve a snapshot of current LLM usage totals (calls, tokens, cost).
    /// Returns immutable copy; blocks briefly to query the worker thread.
    pub fn usage_totals(&self) -> Option<LlmUsageTotals> {
        let (response_tx, response_rx) = mpsc::channel();
        self.send(LlmCommand::GetUsageTotals { response_tx }).ok()?;
        response_rx.recv().ok()
    }

    /// Start a new run's usage allowance. Requests sent after this call count
    /// against the fresh run quotas.
    pub fn reset_usage(&self) {
        let _ = self.send(LlmCommand::ResetUsage);
    }

    /// Send a stop signal and drop the sender, causing the worker thread to drain all
    /// in-flight requests and shut down cleanly.
    pub fn drain_and_stop(self) {
        // Sending Stop signals the worker to break its receive loop after draining.
        let _ = self.send(LlmCommand::Stop);
    }
}

#[derive(Clone)]
pub struct LlmCompletionCommand {
    pub request_id: u64,
    pub prompt_id: PromptId,
    pub prompt_version: Option<PromptVersion>,
    pub input_content: String,
    pub context: Vec<(String, String)>,
    /// Extra key-value pairs inserted as individual template variables ({{key}}).
    /// NOT concatenated into the {{context}} block.
    pub extra_template_vars: Vec<(String, String)>,
}

pub enum LlmCommand {
    Complete(Box<LlmCompletionCommand>),
    GetUsageTotals {
        response_tx: mpsc::Sender<LlmUsageTotals>,
    },
    ResetUsage,
    Stop,
}

pub struct LlmCompletionResult {
    pub output_json: String,
    pub metadata: LlmRunMetadata,
}

/// Fully rendered synchronous completion request.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedCompletion {
    pub model: ModelId,
    pub system_message: String,
    pub user_message: String,
    pub request: LlmRequest,
    pub prompt_version: PromptVersion,
}

/// Resolves a model and renders a completion request without performing I/O.
///
/// The returned request is the one used by the synchronous worker and is safe
/// to embed unchanged in an OpenAI Batch JSONL line.
#[allow(clippy::result_large_err)]
pub fn prepare_completion(
    command: &LlmCompletionCommand,
    config: &LlmConfig,
) -> Result<PreparedCompletion, LlmCompletionError> {
    let model = resolve_model(command.prompt_id, config);
    let (template, prompt_version) =
        fetch_prompt_template(config, command.prompt_id, command.prompt_version).ok_or(
            LlmCompletionError::PromptNotFound {
                prompt_id: command.prompt_id,
            },
        )?;
    let system_template = template.system_template;
    let user_template = template.user_template;
    let mut vars = TemplateVars::new();
    vars.set_document("content", &command.input_content);
    let context_text = command
        .context
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    vars.insert("context".to_string(), context_text);
    for (key, value) in &command.context {
        vars.insert(key.clone(), value.clone());
    }
    for (key, value) in &command.extra_template_vars {
        vars.insert(key.clone(), value.clone());
    }
    let rendered = vars.to_map();
    let system_message = render_template(&system_template, &rendered).map_err(|err| {
        LlmCompletionError::TemplateRenderFailed {
            detail: format!("system template: {err}"),
        }
    })?;
    let user_message = render_template(&user_template, &rendered).map_err(|err| {
        LlmCompletionError::TemplateRenderFailed {
            detail: format!("user template: {err}"),
        }
    })?;
    let mut request = LlmRequest::new(
        model.clone(),
        vec![
            ChatMessage::new(ChatRole::System, system_message.clone()),
            ChatMessage::new(ChatRole::User, user_message.clone()),
        ],
    )
    .with_json_response();
    // Luna defaults to medium effort. Preserve the existing triage budget.
    if command.prompt_id == PromptId::ArticleTriage
        && model.provider() == super::ProviderKind::OpenAi
        && model.model_name() == super::OPENAI_MODEL_GPT_6_LUNA
    {
        request = request.without_reasoning();
    }
    Ok(PreparedCompletion {
        model,
        system_message,
        user_message,
        request,
        prompt_version,
    })
}

/// Typed error categories surfaced by the worker.
#[derive(Debug)]
pub enum LlmCompletionError {
    WorkerFault {
        stopping: bool,
    },
    ProviderError {
        error: LlmError,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    ValidationFailed {
        reason: String,
        raw_response: String,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    QuotaExhausted {
        description: String,
        origin: QuotaOrigin,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    PromptNotFound {
        prompt_id: PromptId,
    },
    PersistenceFailed {
        detail: String,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    InputTooLarge {
        size: usize,
        limit: usize,
    },
    TemplateRenderFailed {
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCause {
    System(SystemFailureKind),
    Content,
    AccessRefused,
    RateLimited,
    Quota,
}

/// Safe to display at run scope. Provider bodies belong only to the request detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemFailureKind {
    Http(u16),
    Network,
    Timeout,
    UnreadableReply,
    Configuration,
    Persistence,
    WorkerFault,
}

impl std::fmt::Display for SystemFailureKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(status) => write!(f, "HTTP {status}"),
            Self::Network => f.write_str("network failure"),
            Self::Timeout => f.write_str("request timed out"),
            Self::UnreadableReply => f.write_str("unreadable provider reply"),
            Self::Configuration => f.write_str("configuration problem"),
            Self::Persistence => f.write_str("result could not be saved"),
            Self::WorkerFault => f.write_str("AI worker fault"),
        }
    }
}

impl LlmCompletionError {
    pub fn failure_cause(&self) -> FailureCause {
        use FailureCause::*;
        use SystemFailureKind as Kind;
        match self {
            Self::WorkerFault { .. } => System(Kind::WorkerFault),
            Self::PersistenceFailed { .. } => System(Kind::Persistence),
            Self::PromptNotFound { .. } | Self::TemplateRenderFailed { .. } => {
                System(Kind::Configuration)
            }
            Self::InputTooLarge { .. } | Self::ValidationFailed { .. } => Content,
            Self::QuotaExhausted { .. } => Quota,
            Self::ProviderError { error, .. } => match error {
                LlmError::AuthenticationFailed
                | LlmError::Http {
                    status: 401 | 403, ..
                } => AccessRefused,
                LlmError::RateLimited { .. } | LlmError::Http { status: 429, .. } => RateLimited,
                LlmError::QuotaExhausted { .. } => Quota,
                LlmError::Http {
                    status: status @ (404 | 408 | 500..=599),
                    ..
                } => System(Kind::Http(*status)),
                LlmError::Network { .. } => System(Kind::Network),
                LlmError::Timeout => System(Kind::Timeout),
                LlmError::UnreadableReply { .. } => System(Kind::UnreadableReply),
                LlmError::Configuration { .. } => System(Kind::Configuration),
                LlmError::Http { .. }
                | LlmError::ContentFiltered
                | LlmError::InvalidResponse { .. } => Content,
            },
        }
    }
}

/// Where a quota-exhausted stop originated. Provider = the LLM vendor refused
/// the call (e.g. OpenAI insufficient_quota / out of credits). SessionBudget =
/// Harvester's own per-run call/token/cost limit tripped (name kept for compatibility).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuotaOrigin {
    Provider,
    SessionBudget,
}

pub enum LlmEvent {
    Completed {
        request_id: u64,
        result: Result<LlmCompletionResult, LlmCompletionError>,
    },
    UsageUpdated {
        reset_generation: u64,
        usage: LlmUsageTotals,
        budget_exceeded: Option<RunBudgetExceeded>,
    },
}

fn lock_tracker(tracker: &Mutex<LlmQuotaTracker>) -> std::sync::MutexGuard<'_, LlmQuotaTracker> {
    tracker
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Reservation<'a> {
    tracker: &'a Mutex<LlmQuotaTracker>,
    outstanding: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if self.outstanding {
            lock_tracker(self.tracker).release_call();
        }
    }
}

fn send_llm_completed(
    event_tx: &mpsc::Sender<LlmEvent>,
    request_id: u64,
    result: Result<LlmCompletionResult, LlmCompletionError>,
    quota_tracker: &Mutex<LlmQuotaTracker>,
) {
    // Keep each pair adjacent and send snapshots in tracker order, even when
    // several requests finish together. The I/O bridge relies on this pairing.
    let tracker = lock_tracker(quota_tracker);
    let _ = event_tx.send(LlmEvent::Completed { request_id, result });
    send_llm_usage_update(event_tx, &tracker);
}

fn send_llm_usage_update(event_tx: &mpsc::Sender<LlmEvent>, tracker: &LlmQuotaTracker) {
    let _ = event_tx.send(LlmEvent::UsageUpdated {
        reset_generation: tracker.reset_generation,
        usage: tracker.totals(),
        budget_exceeded: tracker.budget_exceeded(),
    });
}

// Wake an idle receiver and drain every command accepted before this point.
fn close_commands(port: &Weak<CommandPort>) {
    if let Some(port) = port.upgrade() {
        port.sender.lock().unwrap().take();
    }
}

fn worker_loop(
    cmd_rx: mpsc::Receiver<LlmCommand>,
    event_tx: mpsc::Sender<LlmEvent>,
    config: LlmConfig,
    port: Weak<CommandPort>,
) {
    let max_concurrent = config
        .max_concurrent_requests
        .clamp(1, super::MAX_LLM_CONCURRENT_REQUESTS);
    let quota_tracker = Arc::new(Mutex::new(LlmQuotaTracker::new(config.quotas.clone())));
    let Ok(runtime) = Runtime::new() else {
        engine_error!("[llm-worker] runtime creation failed");
        close_commands(&port);
        for cmd in cmd_rx {
            if let LlmCommand::Complete(request) = cmd {
                send_llm_completed(
                    &event_tx,
                    request.request_id,
                    Err(LlmCompletionError::WorkerFault { stopping: true }),
                    &quota_tracker,
                );
            }
        }
        return;
    };
    let config = Arc::new(config);
    let semaphore = Arc::new(Semaphore::new(max_concurrent));

    let mut join_handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();

    for cmd in &cmd_rx {
        match cmd {
            LlmCommand::Stop => break,
            LlmCommand::GetUsageTotals { response_tx } => {
                let totals = lock_tracker(&quota_tracker).totals();
                let _ = response_tx.send(totals);
            }
            LlmCommand::ResetUsage => {
                let mut tracker = lock_tracker(&quota_tracker);
                tracker.reset_usage();
                send_llm_usage_update(&event_tx, &tracker);
                engine_info!("[model-budget] run usage reset");
            }
            LlmCommand::Complete(command) => {
                let request_id = command.request_id;
                // Acquire a semaphore permit synchronously, bounding concurrency.
                let permit = runtime
                    .block_on(semaphore.clone().acquire_owned())
                    .expect("semaphore closed");

                let quota = quota_tracker.clone();
                let cfg = config.clone();
                let ev_tx = event_tx.clone();
                let commands = port.clone();
                let task_tracker = quota.clone();
                let task = runtime.spawn(async move {
                    handle_completion_concurrent(*command, &cfg, &task_tracker).await
                });
                // Only this guard sends a reply. Never include a panic payload in a log or reply.
                join_handles.push(runtime.spawn(async move {
                    let _permit = permit;
                    let result = match task.await {
                        Ok(reply) => reply,
                        Err(_) => {
                            engine_warn!("[llm-worker] request_id={} task failed", request_id);
                            Err(LlmCompletionError::WorkerFault {
                                stopping: quota.is_poisoned(),
                            })
                        }
                    };
                    if quota.is_poisoned() {
                        close_commands(&commands);
                    }
                    send_llm_completed(&ev_tx, request_id, result, &quota);
                }));
            }
        }
    }

    wait_for_inflight_tasks(&runtime, join_handles);
    shutdown_runtime(runtime);
}

fn wait_for_inflight_tasks(runtime: &Runtime, join_handles: Vec<tokio::task::JoinHandle<()>>) {
    runtime.block_on(async move {
        for (index, handle) in join_handles.into_iter().enumerate() {
            match tokio::time::timeout(LLM_TASK_DRAIN_TIMEOUT, handle).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    engine_warn!(
                        "[llm-shutdown] task join failed index={} error={}",
                        index,
                        err
                    );
                }
                Err(_) => {
                    engine_warn!(
                        "[llm-shutdown] timed out waiting for task index={} timeout_ms={}",
                        index,
                        LLM_TASK_DRAIN_TIMEOUT.as_millis()
                    );
                    break;
                }
            }
        }
    });
}

fn shutdown_runtime(runtime: Runtime) {
    runtime.shutdown_timeout(LLM_RUNTIME_SHUTDOWN_TIMEOUT);
}

// Keep the event's owned error (including validation metadata) intact.
#[allow(clippy::result_large_err)]
async fn handle_completion_concurrent(
    command: LlmCompletionCommand,
    config: &LlmConfig,
    quota_tracker: &Mutex<LlmQuotaTracker>,
) -> Result<LlmCompletionResult, LlmCompletionError> {
    if quota_tracker.is_poisoned() {
        return Err(LlmCompletionError::WorkerFault { stopping: true });
    }
    let LlmCompletionCommand {
        request_id,
        prompt_id,
        prompt_version,
        input_content,
        context,
        extra_template_vars,
    } = command;

    // Capture wall clock before any work so the full span is covered.
    let start_at = Instant::now();
    let timestamp_utc = (config.timestamp_utc)();

    let input_bytes = input_content.len();
    let max_bytes = config.max_input_bytes;
    if input_bytes > max_bytes {
        let err = LlmCompletionError::InputTooLarge {
            size: input_bytes,
            limit: max_bytes,
        };
        return Err(err);
    }

    engine_info!(
        "[llm-dispatch] request_id={} prompt_id={:?} bytes={}",
        request_id,
        prompt_id,
        input_bytes
    );

    // Declare outside the lock scope: on unwind unlock before releasing the slot.
    let mut reservation = Reservation {
        tracker: quota_tracker,
        outstanding: false,
    };
    {
        let mut tracker = lock_tracker(quota_tracker);
        if quota_tracker.is_poisoned() {
            return Err(LlmCompletionError::WorkerFault { stopping: true });
        }
        if let Err(failure) = tracker.reserve_call() {
            engine_warn!(
                "[llm-quota] request_id={} rejected=pre-call reason={}",
                request_id,
                failure
            );
            return Err(LlmCompletionError::QuotaExhausted {
                description: failure.to_string(),
                origin: QuotaOrigin::SessionBudget,
                failure_metadata: None,
            });
        }
        reservation.outstanding = true;
        #[cfg(test)]
        if config.session_id == "test-poison-tracker" {
            panic!("test tracker poison");
        }
        engine_info!(
            "[llm-quota] request_id={} pre-call reservation accepted calls={}",
            request_id,
            tracker.totals().calls
        );
    }

    let prepared = prepare_completion(
        &LlmCompletionCommand {
            request_id,
            prompt_id,
            prompt_version,
            input_content: input_content.clone(),
            context,
            extra_template_vars,
        },
        config,
    )?;
    let PreparedCompletion {
        model,
        system_message,
        user_message,
        request,
        prompt_version: version,
    } = prepared;

    let input_hash = content_hash(&input_content);

    engine_info!(
        "[llm-worker] request_id={} model={} start",
        request_id,
        model.model_name()
    );

    let mut transient_attempt = 1u32;
    let mut rate_limit_retries = 0u32;
    let run_result = loop {
        // Transient retries retain their independent, per-request allowance.
        let result = loop {
            match config.provider.complete(&request).await {
                Err(e) if e.is_retryable() && transient_attempt < MAX_ATTEMPTS => {
                    engine_warn!(
                        "[llm-retry] request_id={} attempt={} error={}",
                        request_id,
                        transient_attempt,
                        e
                    );
                    tokio::time::sleep(config.retry_delays.transient).await;
                    transient_attempt += 1;
                }
                result => break result,
            }
        };
        match result {
            Err(LlmError::RateLimited { retry_after_secs })
                if rate_limit_retries < MAX_RATE_LIMIT_RETRIES =>
            {
                let wait = config
                    .retry_delays
                    .rate_limit_wait(rate_limit_retries as usize, retry_after_secs);
                rate_limit_retries += 1;
                engine_warn!(
                    "[llm-retry] request_id={} reason=rate_limited attempt={} wait_ms={}",
                    request_id,
                    rate_limit_retries,
                    wait.as_millis()
                );
                // The request owns its permit through the wait, including during Stop drain.
                tokio::time::sleep(wait).await;
            }
            result => break result,
        }
    };
    let wall_ms = start_at.elapsed().as_millis() as u64;

    if let Err(err) = run_result {
        engine_warn!(
            "[llm-worker] request_id={} provider error={} transient_attempts={} rate_limit_retries={}",
            request_id,
            err,
            transient_attempt,
            rate_limit_retries
        );
        let failure_metadata = LlmFailureMetadata {
            rate_limit_retries,
            prompt_id,
            prompt_version: version,
            resolved_model: Some(model.model_name().to_string()),
            input_bytes,
            wall_ms: Some(wall_ms),
            timestamp_utc: timestamp_utc.clone(),
        };
        return Err(map_provider_failure(err, failure_metadata));
    }

    let response = run_result.unwrap();

    let usage = response.usage();
    let cost = config
        .pricing
        .cost_microdollars(response.model_id().model_name(), &usage);
    if cost == 0 && !config.pricing.is_empty() {
        engine_warn!(
            "[llm-run] WARN missing pricing model={}",
            response.model_id().model_name()
        );
    }

    // Post-call: record actual token/cost usage and check token/cost limits.
    {
        let mut tracker = lock_tracker(quota_tracker);
        let charge =
            tracker.record_call_usage(usage.input_tokens as u64, usage.output_tokens as u64, cost);
        reservation.outstanding = false;
        if let Err(failure) = charge {
            engine_warn!(
                "[llm-quota] request_id={} budget exceeded, keeping response reason={}",
                request_id,
                failure
            );
        }
        let totals = tracker.totals();
        engine_info!(
            "[llm-quota] request_id={} calls={} input={} output={} cost={}",
            request_id,
            totals.calls,
            totals.input_tokens,
            totals.output_tokens,
            totals.cost_microdollars
        );
    }

    let raw_response = response.content().to_string();
    let validation_result = validate_response(request_id, prompt_id, &raw_response);

    let record = ReplayRecord {
        request_id: format!("{}-{request_id}", config.session_id),
        input_content_hash: input_hash.clone(),
        prompt_id,
        prompt_version: version,
        model_id: format_model_identifier(response.model_id()),
        timestamp_utc: timestamp_utc.clone(),
        rendered_system_message: system_message.clone(),
        rendered_user_message: user_message.clone(),
        raw_response: raw_response.clone(),
        usage,
        validated_output: None,
        validation_error: None,
        cost_microdollars: cost,
        wall_ms,
        cache_status: "miss".to_string(),
    };

    match validation_result {
        Ok(validated_output_json) => {
            let validated_output = match serde_json::from_str::<Value>(&validated_output_json) {
                Ok(value) => Some(value),
                Err(err) => {
                    engine_warn!(
                        "[llm-validation] request_id={} prompt_id={:?} serialization failed: {}",
                        request_id,
                        prompt_id,
                        err
                    );
                    None
                }
            };

            let success_record = ReplayRecord {
                validated_output,
                ..record
            };

            if let Err(err) = persist_record_with_observer(config, &success_record) {
                engine_error!(
                    "[llm-replay] request_id={} persist failed: {}",
                    request_id,
                    err
                );
                let failure_metadata = LlmFailureMetadata {
                    rate_limit_retries,
                    prompt_id,
                    prompt_version: version,
                    resolved_model: Some(response.model_id().model_name().to_string()),
                    input_bytes,
                    wall_ms: Some(wall_ms),
                    timestamp_utc: timestamp_utc.clone(),
                };
                return Err(LlmCompletionError::PersistenceFailed {
                    detail: err.to_string(),
                    failure_metadata: Some(failure_metadata),
                });
            }

            let mut metadata = LlmRunMetadata::new(LlmRunMetadataInit {
                prompt_id,
                prompt_version: version,
                resolved_model: response.model_id().model_name().to_string(),
                input_bytes,
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cached_input_tokens: usage.cached_input_tokens,
                cache_write_tokens: usage.cache_write_tokens,
                cost_microdollars: cost,
                wall_ms,
                parse_ok: true,
                validation_error: None,
                cache_status: CacheStatus::Miss,
                timestamp_utc: timestamp_utc.clone(),
            });
            metadata.rate_limit_headroom = response.rate_limit_headroom().cloned().map(Box::new);
            metadata.rate_limit_retries = rate_limit_retries;
            let headroom = metadata.rate_limit_headroom.as_deref();
            engine_info!(
                "[llm-run] request_id={} prompt_id={:?} version={} model={} input_bytes={} input_tokens={} output_tokens={} cached_input_tokens={} cache_write_tokens={} cost_microdollars={} wall_ms={} parse_ok=true cache_status=miss transient_attempts={} rate_limit_retries={} remaining_requests={} remaining_tokens={} limit_requests={} limit_tokens={} reset_requests={} reset_tokens={}",
                request_id, metadata.prompt_id, metadata.prompt_version, metadata.resolved_model,
                metadata.input_bytes, metadata.input_tokens, metadata.output_tokens,
                metadata.cached_input_tokens, metadata.cache_write_tokens, metadata.cost_microdollars, metadata.wall_ms,
                transient_attempt, metadata.rate_limit_retries,
                headroom_field(headroom.and_then(|h| h.remaining_requests)),
                headroom_field(headroom.and_then(|h| h.remaining_tokens)),
                headroom_field(headroom.and_then(|h| h.limit_requests)),
                headroom_field(headroom.and_then(|h| h.limit_tokens)),
                headroom_field(headroom.and_then(|h| h.reset_requests.as_deref())),
                headroom_field(headroom.and_then(|h| h.reset_tokens.as_deref())),
            );

            let result = LlmCompletionResult {
                output_json: validated_output_json,
                metadata,
            };

            Ok(result)
        }
        Err(validation_error) => {
            let reason = validation_error.to_string();
            log_validation_failure(
                request_id,
                prompt_id,
                &validation_error,
                raw_response.chars().count(),
            );

            let failure_record = ReplayRecord {
                validation_error: Some(reason.clone()),
                ..record
            };

            if let Err(err) = persist_record_with_observer(config, &failure_record) {
                engine_error!(
                    "[llm-replay] request_id={} persist failed: {}",
                    request_id,
                    err
                );
                let failure_metadata = LlmFailureMetadata {
                    rate_limit_retries,
                    prompt_id,
                    prompt_version: version,
                    resolved_model: Some(response.model_id().model_name().to_string()),
                    input_bytes,
                    wall_ms: Some(wall_ms),
                    timestamp_utc: timestamp_utc.clone(),
                };
                return Err(LlmCompletionError::PersistenceFailed {
                    detail: err.to_string(),
                    failure_metadata: Some(failure_metadata),
                });
            }

            let failure_metadata = LlmFailureMetadata {
                rate_limit_retries,
                prompt_id,
                prompt_version: version,
                resolved_model: Some(response.model_id().model_name().to_string()),
                input_bytes,
                wall_ms: Some(wall_ms),
                timestamp_utc: timestamp_utc.clone(),
            };
            Err(LlmCompletionError::ValidationFailed {
                reason,
                raw_response,
                failure_metadata: Some(failure_metadata),
            })
        }
    }
}

fn headroom_field(value: Option<impl std::fmt::Display>) -> String {
    // Provider reset strings are untrusted header values; keep each field one token.
    value.map_or_else(
        || "none".into(),
        |v| {
            v.to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("_")
        },
    )
}

/// Resolve the model for a request.
///
/// Precedence (highest to lowest):
/// 1. Per-prompt-id stage model if configured.
/// 2. `config.default_model` — unconditional fallback.
fn resolve_model(prompt_id: PromptId, config: &LlmConfig) -> ModelId {
    match prompt_id {
        PromptId::ArticleTriage => config
            .triage_model
            .as_ref()
            .unwrap_or(&config.default_model)
            .clone(),
        PromptId::ArticleSummary => config
            .summary_model
            .as_ref()
            .unwrap_or(&config.default_model)
            .clone(),
        PromptId::ArticleSignalCandidate => config
            .signal_candidate_model
            .as_ref()
            .or(config.summary_model.as_ref())
            .unwrap_or(&config.default_model)
            .clone(),
    }
}

fn map_provider_failure(err: LlmError, failure_metadata: LlmFailureMetadata) -> LlmCompletionError {
    match err {
        LlmError::QuotaExhausted { description } => LlmCompletionError::QuotaExhausted {
            description: format!("provider quota exhausted: {description}"),
            origin: QuotaOrigin::Provider,
            failure_metadata: Some(failure_metadata),
        },
        other => LlmCompletionError::ProviderError {
            error: other,
            failure_metadata: Some(failure_metadata),
        },
    }
}

fn fetch_prompt_template(
    config: &LlmConfig,
    prompt_id: PromptId,
    prompt_version: Option<PromptVersion>,
) -> Option<(PromptTemplateOwned, PromptVersion)> {
    let registry = config.registry.read().unwrap();
    if let Some(version) = prompt_version {
        if is_draft_version(version) {
            return None;
        }
        return registry
            .get(prompt_id, version)
            .map(|template| (PromptTemplateOwned::from(template), version));
    }

    registry
        .active(prompt_id)
        .map(|template| (PromptTemplateOwned::from(template), template.version))
}

fn validate_response(
    request_id: u64,
    prompt_id: PromptId,
    content: &str,
) -> Result<String, ValidationError> {
    match prompt_id {
        PromptId::ArticleTriage => {
            let _ = validate_triage(content)?;
            Ok(content.to_string())
        }
        PromptId::ArticleSummary => {
            let (_, repairs) = validate_summary_with_repairs(content)?;
            if repairs.any() {
                engine_info!(
                    "[llm-validation] request_id={} prompt_id={:?} accepted with repairs: empty_entity_names={} extra_key_points={}",
                    request_id,
                    prompt_id,
                    repairs.empty_entity_names,
                    repairs.extra_key_points
                );
            }
            Ok(content.to_string())
        }
        PromptId::ArticleSignalCandidate => {
            let _ = crate::llm::validation::validate_signal_candidate(content)?;
            Ok(content.to_string())
        }
    }
}

fn log_validation_failure(
    request_id: u64,
    prompt_id: PromptId,
    error: &ValidationError,
    raw_response_chars: usize,
) {
    match error {
        ValidationError::FieldTooLong {
            field,
            max_chars,
            actual_chars,
        } => {
            engine_warn!(
                "[llm-validation] request_id={} prompt_id={:?} failure=field too long field={} actual_chars={} max_chars={} raw_response_chars={}",
                request_id,
                prompt_id,
                field,
                actual_chars,
                max_chars,
                raw_response_chars
            );
        }
        _ => {
            engine_warn!(
                "[llm-validation] request_id={} prompt_id={:?} failure={} raw_response_chars={}",
                request_id,
                prompt_id,
                error,
                raw_response_chars
            );
        }
    }
}

fn format_model_identifier(model_id: &ModelId) -> String {
    format!(
        "{}::{}",
        provider_kind_to_str(model_id.provider()),
        model_id.model_name()
    )
}

fn provider_kind_to_str(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAi => "openai",
        ProviderKind::Anthropic => "anthropic",
        ProviderKind::Google => "google",
    }
}

const LLM_TASK_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
const LLM_RUNTIME_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_ATTEMPTS: u32 = 2; // 1 initial + 1 retry

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::mock_provider::MockLlmProvider;
    use crate::llm::OPENAI_MODEL_GPT_4O_MINI;

    struct PanicOnce(AtomicBool, MockLlmProvider);

    #[async_trait::async_trait]
    impl crate::llm::LlmProvider for PanicOnce {
        async fn complete(
            &self,
            request: &LlmRequest,
        ) -> Result<openai_provider_kit::LlmResponse, LlmError> {
            if self.0.swap(false, Ordering::SeqCst) {
                panic!("mock request panic");
            }
            self.1.complete(request).await
        }
        fn provider_name(&self) -> &str {
            "panic-once"
        }
    }

    fn request(id: u64) -> LlmCommand {
        LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: id,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: None,
            input_content: "fixture".into(),
            context: vec![],
            extra_template_vars: vec![],
        }))
    }

    fn panic_fixture(after_charge: bool) -> (tempfile::TempDir, LlmHandle) {
        let dir = tempfile::tempdir().unwrap();
        let mut config = test_llm_config();
        config.output_dir = dir.path().to_owned();
        let provider = MockLlmProvider::new();
        provider.queue_response(Ok(openai_provider_kit::LlmResponse::new(
            r#"{"category":"news","priority":1,"tags":[],"rationale":"ok"}"#,
            openai_provider_kit::TokenUsage::new(12, 7),
            config.default_model.clone(),
            openai_provider_kit::FinishReason::Stop,
        )));
        config.provider = Arc::new(PanicOnce(AtomicBool::new(!after_charge), provider));
        if after_charge {
            config.replay_write_observer = Some(Arc::new(|_, _, _| panic!("after charge")));
        }
        let handle = LlmHandle::new(config);
        handle.send(request(1)).unwrap();
        (dir, handle)
    }

    fn reply(handle: &LlmHandle, id: u64, fault_stopping: Option<bool>) -> LlmUsageTotals {
        let events = handle.event_receiver();
        let next = || {
            events
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .expect("worker reply")
        };
        let LlmEvent::Completed { request_id, result } = next() else {
            panic!("missing completion")
        };
        assert_eq!(request_id, id);
        if let Some(expected) = fault_stopping {
            assert!(
                matches!(result, Err(LlmCompletionError::WorkerFault { stopping }) if stopping == expected)
            );
        } else {
            assert!(result.is_ok());
        }
        let LlmEvent::UsageUpdated { usage, .. } = next() else {
            panic!("missing usage")
        };
        usage
    }

    #[test]
    fn panicking_request_is_answered_as_a_worker_fault() {
        let (_dir, handle) = panic_fixture(false);
        reply(&handle, 1, Some(false));
        handle.send(request(2)).unwrap();
        assert_eq!(reply(&handle, 2, None).calls, 1);
        let events = handle.event_receiver();
        handle.drain_and_stop();
        assert!(matches!(
            events.lock().unwrap().recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    #[test]
    fn panic_before_charge_releases_the_reservation() {
        let (_dir, handle) = panic_fixture(false);
        assert_eq!(reply(&handle, 1, Some(false)).calls, 0);
    }

    #[test]
    fn panic_after_charge_keeps_the_usage() {
        let (_dir, handle) = panic_fixture(true);
        let usage = reply(&handle, 1, Some(false));
        assert_eq!(
            (usage.calls, usage.input_tokens, usage.output_tokens),
            (1, 12, 7)
        );
    }

    #[test]
    fn poisoned_tracker_still_answers_and_stops_the_worker() {
        let mut config = test_llm_config();
        config.session_id = "test-poison-tracker".into();
        let (tx, rx) = mpsc::channel();
        let (events, replies) = mpsc::channel();
        let handle = LlmHandle::from_channels(tx, replies);
        let port = Arc::downgrade(&handle.commands);
        // Both accepted before the fault, with a single permit.
        handle.send(request(1)).unwrap();
        handle.send(request(2)).unwrap();
        thread::spawn(move || worker_loop(rx, events, config, port));
        assert_eq!(reply(&handle, 1, Some(true)).calls, 0);
        assert_eq!(reply(&handle, 2, Some(true)).calls, 0);
        assert!(matches!(
            handle
                .event_receiver()
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        assert!(!handle.stop_requested().load(Ordering::Acquire));
        assert!(handle.send(request(3)).is_err());
    }

    fn stub_failure_metadata() -> LlmFailureMetadata {
        LlmFailureMetadata {
            rate_limit_retries: 0,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: 1,
            resolved_model: Some(OPENAI_MODEL_GPT_4O_MINI.to_string()),
            input_bytes: 100,
            wall_ms: Some(50),
            timestamp_utc: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn rate_limit_delays_use_capped_hints_and_jittered_backoff() {
        let delays = LlmRetryDelays::default();
        for retry in 0..3 {
            assert_eq!(
                delays.rate_limit_wait(retry, Some(999)),
                Duration::from_secs(20)
            );
            assert_eq!(
                delays.rate_limit_wait(retry, Some(3)),
                Duration::from_secs(3)
            );
            assert_eq!(delays.rate_limit_wait(retry, Some(0)), Duration::ZERO);
            let base = Duration::from_secs([2, 4, 8][retry]);
            for _ in 0..100 {
                let wait = delays.rate_limit_wait(retry, None);
                assert!(wait >= base.mul_f64(0.75) && wait <= base.mul_f64(1.25));
            }
        }
    }

    /// Simulate the TemplateVars construction that handle_completion_concurrent does,
    /// then verify that extra_template_vars are NOT folded into {{context}}.
    #[test]
    fn extra_template_vars_not_in_context_block() {
        let context: Vec<(String, String)> = vec![("analyst".to_string(), "finance".to_string())];
        let extra_template_vars: Vec<(String, String)> =
            vec![("article_url".to_string(), "old summary content".to_string())];

        // Replicate the logic in handle_completion_concurrent
        let mut vars = TemplateVars::new();
        vars.set_document("content", "some article text");
        let context_text = context
            .iter()
            .map(|(k, v)| format!("{}: {}", k, v))
            .collect::<Vec<_>>()
            .join("\n");
        vars.insert("context".to_string(), context_text);
        for (key, value) in context.iter() {
            vars.insert(key.clone(), value.clone());
        }
        for (key, value) in extra_template_vars.iter() {
            vars.insert(key.clone(), value.clone());
        }
        let rendered = vars.to_map();

        // {{context}} must NOT contain the extra var value
        let context_rendered = render_template("{{context}}", &rendered).unwrap();
        assert!(
            !context_rendered.contains("old summary content"),
            "extra_template_vars must not appear inside {{{{context}}}}: got {:?}",
            context_rendered
        );

        // {{article_url}} must render the extra var value
        let pb_rendered = render_template("{{article_url}}", &rendered).unwrap();
        assert_eq!(pb_rendered, "old summary content");
    }

    #[test]
    fn runtime_shutdown_is_time_bounded_when_blocking_task_is_stuck() {
        engine_logging::initialize_for_tests();

        let runtime = Runtime::new().expect("runtime");
        let (_tx, rx) = mpsc::channel::<()>();
        runtime.spawn_blocking(move || {
            let _ = rx.recv();
        });

        let start = Instant::now();
        shutdown_runtime(runtime);
        let elapsed = start.elapsed();

        assert!(
            elapsed < Duration::from_secs(4),
            "runtime shutdown exceeded expected timeout: {:?}",
            elapsed
        );
    }

    fn test_llm_config() -> LlmConfig {
        let provider = Arc::new(MockLlmProvider::new());
        let registry = Arc::new(RwLock::new(PromptRegistry::with_defaults()));
        {
            LlmConfig {
                provider,
                default_model: ModelId::new(ProviderKind::OpenAi, OPENAI_MODEL_GPT_4O_MINI),
                triage_model: None,
                summary_model: None,
                signal_candidate_model: None,
                registry,
                quotas: LlmQuotas::default(),
                output_dir: PathBuf::from("."),
                pricing: PricingRegistry::with_defaults(),
                max_input_bytes: 100_000,
                timestamp_utc: Arc::new(|| "2026-01-01T00:00:00Z".to_string()),
                session_id: "test-session".to_string(),
                replay_write_observer: None,
                max_concurrent_requests: 1,
                retry_delays: Default::default(),
            }
        }
    }

    #[test]
    fn pre_call_quota_rejections_report_usage_and_drain_all_requests() {
        let mut config = test_llm_config();
        config.quotas.max_calls_per_run = Some(0);
        config.max_concurrent_requests = 10;
        let handle = LlmHandle::new(config);
        let events = handle.event_receiver();
        for request_id in 0..10 {
            handle
                .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
                    request_id,
                    prompt_id: PromptId::ArticleTriage,
                    prompt_version: None,
                    input_content: "fixture".into(),
                    context: Vec::new(),
                    extra_template_vars: Vec::new(),
                })))
                .unwrap();
        }
        let mut completions = std::collections::HashSet::new();
        let mut usage_updates = 0;
        for _ in 0..20 {
            match events
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .expect("every rejected request must report completion and usage")
            {
                LlmEvent::Completed { request_id, result } => {
                    assert!(matches!(
                        result,
                        Err(LlmCompletionError::QuotaExhausted {
                            origin: QuotaOrigin::SessionBudget,
                            ..
                        })
                    ));
                    assert!(completions.insert(request_id));
                }
                LlmEvent::UsageUpdated {
                    reset_generation: 0,
                    usage,
                    budget_exceeded: None,
                } => {
                    assert_eq!(usage.calls, 0);
                    usage_updates += 1;
                }
                LlmEvent::UsageUpdated { .. } => panic!("call count is a pre-call limit"),
            }
        }
        assert_eq!(completions.len(), 10);
        assert_eq!(usage_updates, 10);
        handle.drain_and_stop();
    }

    #[test]
    fn reset_usage_starts_a_fresh_run_allowance() {
        let output_dir = tempfile::TempDir::new().unwrap();
        let provider = Arc::new(MockLlmProvider::new());
        for _ in 0..2 {
            provider.queue_json_success(
                r#"{"category":"Technology","priority":2,"tags":["ai"],"rationale":"relevant"}"#,
            );
        }
        let mut config = test_llm_config();
        config.provider = provider;
        config.output_dir = output_dir.path().to_path_buf();
        config.quotas.max_calls_per_run = Some(1);
        let handle = LlmHandle::new(config);
        let events = handle.event_receiver();
        let complete = |request_id| {
            handle
                .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
                    request_id,
                    prompt_id: PromptId::ArticleTriage,
                    prompt_version: None,
                    input_content: "A compact article body".into(),
                    context: Vec::new(),
                    extra_template_vars: Vec::new(),
                })))
                .unwrap();
        };
        let next_event = || {
            events
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .expect("worker event")
        };
        let completion_succeeded = |wanted: u64| loop {
            if let LlmEvent::Completed { request_id, result } = next_event() {
                assert_eq!(request_id, wanted);
                break result.is_ok();
            }
        };

        complete(1);
        assert!(completion_succeeded(1));
        assert!(matches!(
            next_event(),
            LlmEvent::UsageUpdated {
                reset_generation: 0,
                ..
            }
        ));
        handle.reset_usage();
        assert!(matches!(next_event(), LlmEvent::UsageUpdated {
            reset_generation: 1,
            usage,
            budget_exceeded: None,
        } if usage.calls == 0));
        complete(2);
        assert!(
            completion_succeeded(2),
            "the second call must use the new run's allowance"
        );
        assert!(matches!(
            next_event(),
            LlmEvent::UsageUpdated {
                reset_generation: 1,
                ..
            }
        ));
        handle.drain_and_stop();
    }

    #[test]
    fn worker_request_matches_prepare_completion() {
        let output_dir = tempfile::TempDir::new().unwrap();
        let provider = Arc::new(MockLlmProvider::new());
        provider.queue_json_success(
            r#"{"category":"Technology","priority":2,"tags":["ai"],"rationale":"relevant"}"#,
        );
        let mut config = test_llm_config();
        config.provider = provider.clone();
        config.output_dir = output_dir.path().to_path_buf();
        config
            .registry
            .write()
            .unwrap()
            .register(crate::llm::PromptTemplate {
                id: PromptId::ArticleTriage,
                system_template: "Classify for {{audience}}",
                user_template: "{{content}}\n{{context}}",
                version: 17,
                description: "fixture",
                expected_format: "json",
            });
        config
            .registry
            .write()
            .unwrap()
            .set_active(PromptId::ArticleTriage, 17);
        let command = LlmCompletionCommand {
            request_id: 41,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: None,
            input_content: "A compact article body".to_string(),
            context: vec![("audience".to_string(), "engineers".to_string())],
            extra_template_vars: Vec::new(),
        };
        let prepared = prepare_completion(&command, &config).unwrap();
        let handle = LlmHandle::new(config);
        let events = handle.event_receiver();
        handle
            .send(LlmCommand::Complete(Box::new(command)))
            .unwrap();
        loop {
            if matches!(
                events.lock().unwrap().recv_timeout(Duration::from_secs(5)),
                Ok(LlmEvent::Completed { request_id: 41, .. })
            ) {
                break;
            }
        }
        handle.drain_and_stop();

        let recorded = provider.recorded_requests();
        assert_eq!(recorded, vec![prepared.request.clone()]);
        assert_eq!(
            prepared.request.messages()[0].content(),
            prepared.system_message
        );
        assert_eq!(
            prepared.request.messages()[1].content(),
            prepared.user_message
        );
    }

    #[test]
    fn signal_candidate_falls_back_to_summary_model_then_default() {
        let mut cfg = test_llm_config();
        cfg.default_model = ModelId::new(ProviderKind::OpenAi, "gpt-default");
        cfg.summary_model = Some(ModelId::new(ProviderKind::OpenAi, "gpt-summary"));
        cfg.signal_candidate_model = None;

        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-summary");

        cfg.summary_model = None;
        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-default");

        cfg.signal_candidate_model = Some(ModelId::new(ProviderKind::OpenAi, "gpt-signal"));
        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-signal");
    }

    #[test]
    fn failure_cause_table() {
        use FailureCause::*;
        use LlmCompletionError as E;
        use SystemFailureKind as Kind;
        let provider = |error| E::ProviderError {
            error,
            failure_metadata: None,
        };
        for (status, cause) in [
            (400, Content),
            (401, AccessRefused),
            (403, AccessRefused),
            (404, System(Kind::Http(404))),
            (408, System(Kind::Http(408))),
            (413, Content),
            (422, Content),
            (429, RateLimited),
            (499, Content),
            (500, System(Kind::Http(500))),
            (501, System(Kind::Http(501))),
            (503, System(Kind::Http(503))),
            (599, System(Kind::Http(599))),
        ] {
            assert_eq!(
                provider(LlmError::Http {
                    status,
                    body: String::new()
                })
                .failure_cause(),
                cause,
                "HTTP {status}"
            );
        }
        for (error, cause) in [
            (provider(LlmError::AuthenticationFailed), AccessRefused),
            (
                provider(LlmError::RateLimited {
                    retry_after_secs: None,
                }),
                RateLimited,
            ),
            (
                provider(LlmError::QuotaExhausted {
                    description: String::new(),
                }),
                Quota,
            ),
            (provider(LlmError::Timeout), System(Kind::Timeout)),
            (
                provider(LlmError::Network {
                    detail: String::new(),
                }),
                System(Kind::Network),
            ),
            (
                provider(LlmError::Configuration {
                    detail: String::new(),
                }),
                System(Kind::Configuration),
            ),
            (
                provider(LlmError::UnreadableReply {
                    detail: String::new(),
                }),
                System(Kind::UnreadableReply),
            ),
            (
                provider(LlmError::InvalidResponse {
                    detail: String::new(),
                }),
                Content,
            ),
            (provider(LlmError::ContentFiltered), Content),
            (
                E::WorkerFault { stopping: false },
                System(Kind::WorkerFault),
            ),
            (E::WorkerFault { stopping: true }, System(Kind::WorkerFault)),
            (
                E::PromptNotFound {
                    prompt_id: PromptId::ArticleTriage,
                },
                System(Kind::Configuration),
            ),
            (
                E::PersistenceFailed {
                    detail: String::new(),
                    failure_metadata: None,
                },
                System(Kind::Persistence),
            ),
            (
                E::TemplateRenderFailed {
                    detail: String::new(),
                },
                System(Kind::Configuration),
            ),
            (E::InputTooLarge { size: 2, limit: 1 }, Content),
            (
                E::ValidationFailed {
                    reason: String::new(),
                    raw_response: String::new(),
                    failure_metadata: None,
                },
                Content,
            ),
            (
                E::QuotaExhausted {
                    description: String::new(),
                    origin: QuotaOrigin::SessionBudget,
                    failure_metadata: None,
                },
                Quota,
            ),
        ] {
            assert_eq!(error.failure_cause(), cause, "{error:?}");
        }
    }

    #[test]
    fn provider_quota_error_maps_to_quota_exhausted_with_provider_origin() {
        let metadata = stub_failure_metadata();
        let mapped = map_provider_failure(
            LlmError::QuotaExhausted {
                description: "billing hard limit reached".to_string(),
            },
            metadata,
        );
        match mapped {
            LlmCompletionError::QuotaExhausted {
                description,
                origin,
                failure_metadata,
            } => {
                assert!(description.contains("billing hard limit reached"));
                assert_eq!(origin, QuotaOrigin::Provider);
                assert!(failure_metadata.is_some());
            }
            other => panic!("expected QuotaExhausted, got {other:?}"),
        }
    }

    #[test]
    fn rate_limited_error_stays_provider_error() {
        let mapped = map_provider_failure(
            LlmError::RateLimited {
                retry_after_secs: None,
            },
            stub_failure_metadata(),
        );
        assert!(matches!(
            mapped,
            LlmCompletionError::ProviderError {
                error: LlmError::RateLimited { .. },
                ..
            }
        ));
    }

    #[test]
    fn http_error_stays_provider_error() {
        let mapped = map_provider_failure(
            LlmError::Http {
                status: 500,
                body: "boom".to_string(),
            },
            stub_failure_metadata(),
        );
        assert!(matches!(mapped, LlmCompletionError::ProviderError { .. }));
    }
}
