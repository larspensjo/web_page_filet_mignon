//! Panics, shutdown, call limits and usage resets in the real worker.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Instant,
};

use super::super::test_support::test_llm_config;
use super::*;
use crate::llm::{
    mock_provider::MockLlmProvider,
    prompt::PromptId,
    quota::LlmUsageTotals,
    types::{LlmError, LlmRequest},
    LlmCompletionCommand, LlmHandle, QuotaOrigin,
};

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
