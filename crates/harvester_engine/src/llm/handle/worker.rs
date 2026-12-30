//! The worker thread: takes commands, runs requests side by side and reports results and usage.

use std::{
    sync::{mpsc, Arc, Mutex, Weak},
    time::Duration,
};

use engine_logging::{engine_error, engine_info, engine_warn};
use tokio::{runtime::Runtime, sync::Semaphore};

use super::completion::{handle_completion_concurrent, lock_tracker};
use super::{
    close_commands, CommandPort, LlmCommand, LlmCompletionError, LlmCompletionResult, LlmConfig,
    LlmEvent,
};
use crate::llm::quota::LlmQuotaTracker;

const LLM_TASK_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

const LLM_RUNTIME_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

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

pub(super) fn worker_loop(
    cmd_rx: mpsc::Receiver<LlmCommand>,
    event_tx: mpsc::Sender<LlmEvent>,
    config: LlmConfig,
    port: Weak<CommandPort>,
) {
    let max_concurrent = config
        .max_concurrent_requests
        .clamp(1, crate::llm::MAX_LLM_CONCURRENT_REQUESTS);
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

#[cfg(test)]
mod tests;
