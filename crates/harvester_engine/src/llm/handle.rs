//! The AI worker as the rest of the program sees it: settings, commands, events and the handle.

mod completion;
mod failure;
mod prepare;
mod reply_validation;
mod retry;
#[cfg(test)]
mod test_support;
mod worker;

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, RwLock, Weak,
    },
    thread,
    time::Duration,
};

use self::worker::worker_loop;
use crate::llm::{
    pricing::PricingRegistry,
    prompt::{PromptId, PromptRegistry, PromptVersion},
    quota::{LlmQuotas, LlmUsageTotals, RunBudgetExceeded},
    run_metadata::LlmRunMetadata,
    types::ModelId,
};

pub use failure::{FailureCause, LlmCompletionError, QuotaOrigin, SystemFailureKind};
pub use prepare::{prepare_completion, PreparedCompletion};
pub use retry::{LlmRetryDelays, MAX_RATE_LIMIT_RETRIES};

/// Configuration for the LLM worker + handle.
pub type ReplayWriteObserver = Arc<dyn Fn(&Path, u64, Duration) + Send + Sync>;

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

impl LlmConfig {
    pub fn replay_output_dir(&self) -> PathBuf {
        self.output_dir.join("llm_results")
    }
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

// Wake an idle receiver and drain every command accepted before this point.
fn close_commands(port: &Weak<CommandPort>) {
    if let Some(port) = port.upgrade() {
        port.sender.lock().unwrap().take();
    }
}
