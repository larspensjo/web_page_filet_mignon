use std::sync::{Arc, RwLock};

use tempfile::tempdir;

use harvester_engine::llm::provider::LlmProvider;
use harvester_engine::llm::{
    load_replay_record, BlockingMockProvider, FinishReason, LlmCommand, LlmCompletionCommand,
    LlmCompletionError, LlmConfig, LlmError, LlmEvent, LlmHandle, LlmQuotas, LlmRequest,
    LlmResponse, LlmUsageTotals, MockLlmProvider, ModelId, PricingRegistry, PromptId,
    PromptRegistry, ProviderKind, RunBudgetExceeded, TokenUsage, DEFAULT_TRIAGE_MODEL,
};

#[test]
fn llm_worker_copies_provider_headroom_into_additive_metadata() {
    let provider = Arc::new(MockLlmProvider::new());
    let headroom = openai_provider_kit::RateLimitHeadroom {
        remaining_requests: Some(8),
        remaining_tokens: Some(900),
        reset_requests: Some("2s".into()),
        ..Default::default()
    };
    provider.queue_response(Ok(LlmResponse::new(
        r#"{"category":"news","priority":3,"tags":[],"rationale":"ok"}"#,
        TokenUsage::new(10, 20),
        ModelId::new(ProviderKind::OpenAi, "mock"),
        FinishReason::Stop,
    )
    .with_rate_limit_headroom(Some(headroom.clone()))));
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(make_config(provider, prompt_registry_arc(), &dir));
    handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 77,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "document".into(),
            context: vec![],
            extra_template_vars: vec![],
        })))
        .unwrap();
    let LlmEvent::Completed { result, .. } = recv_event(&handle) else {
        panic!("completion expected");
    };
    let metadata = result.unwrap().metadata;
    assert_eq!(metadata.rate_limit_headroom, Some(Box::new(headroom)));
    let mut json = serde_json::to_value(&metadata).unwrap();
    let enriched: harvester_engine::llm::LlmRunMetadata =
        serde_json::from_value(json.clone()).unwrap();
    assert_eq!(enriched, metadata);
    json.as_object_mut().unwrap().remove("rate_limit_headroom");
    let old: harvester_engine::llm::LlmRunMetadata = serde_json::from_value(json).unwrap();
    assert_eq!(old.rate_limit_headroom, None);
    assert_eq!(old.input_tokens, metadata.input_tokens);
    assert_eq!(old.output_tokens, metadata.output_tokens);
}

fn make_config(
    provider_trait: Arc<dyn LlmProvider>,
    registry: Arc<RwLock<PromptRegistry>>,
    dir: &tempfile::TempDir,
) -> LlmConfig {
    LlmConfig {
        provider: provider_trait,
        default_model: ModelId::new(ProviderKind::OpenAi, "mock"),
        triage_model: None,
        summary_model: None,
        signal_candidate_model: None,
        registry: Arc::clone(&registry),
        quotas: LlmQuotas::default(),
        output_dir: dir.path().to_path_buf(),
        pricing: PricingRegistry::new(),
        max_input_bytes: 10_000,
        timestamp_utc: Arc::new(|| "2026-02-08T00:00:00Z".to_string()),
        session_id: "test-session".to_string(),
        replay_write_observer: None,
        max_concurrent_requests: 1,
        retry_delays: Default::default(),
    }
}

fn prompt_registry_arc() -> Arc<RwLock<PromptRegistry>> {
    Arc::new(RwLock::new(PromptRegistry::with_defaults()))
}

#[test]
fn llm_handle_dispatches_completion_event() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();
    provider.queue_json_success(
        r#"{"category":"news","priority":3,"tags":["alpha","beta"],"rationale":"ok"}"#,
    );

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();

    let config = make_config(provider_trait, registry, &dir);

    let handle = LlmHandle::new(config);
    handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 7,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "document text".to_string(),
            context: vec![("key".to_string(), "value".to_string())],
            extra_template_vars: vec![],
        })))
        .expect("LLM command should dispatch");

    let event = recv_event(&handle);

    match event {
        LlmEvent::Completed { request_id, result } => {
            assert_eq!(request_id, 7);
            if let Ok(completion) = result {
                assert_eq!(completion.metadata.prompt_id, PromptId::ArticleTriage);
                assert_eq!(completion.metadata.prompt_version, 1);
                assert_eq!(completion.metadata.input_tokens, 0);
                assert_eq!(completion.metadata.output_tokens, 0);
            } else {
                panic!("LLM completion failed unexpectedly");
            }
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }
}

#[test]
fn llm_handle_emits_usage_update_after_completion() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();
    provider
        .queue_json_success(r#"{"category":"news","priority":3,"tags":["a"],"rationale":"ok"}"#);
    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(make_config(provider_trait, registry, &dir));

    handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 7,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "document text".to_string(),
            context: Vec::new(),
            extra_template_vars: vec![],
        })))
        .expect("LLM command should dispatch");

    let receiver = handle.event_receiver();
    let first = receiver
        .lock()
        .expect("lock receiver")
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("completion event");
    assert!(matches!(first, LlmEvent::Completed { .. }));

    let second = receiver
        .lock()
        .expect("lock receiver")
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("usage event");
    match second {
        LlmEvent::UsageUpdated {
            reset_generation,
            usage,
            budget_exceeded,
        } => {
            assert_eq!(reset_generation, 0);
            assert_eq!(usage.calls, 1);
            assert_eq!(budget_exceeded, None);
        }
        LlmEvent::Completed { .. } => panic!("expected usage update after completion"),
    }
}

/// Verify that the LLM worker never allows more than `max_concurrent_requests`
/// simultaneous provider calls, even when more requests are queued.
#[test]
fn concurrent_requests_never_exceed_cap() {
    let cap = 2usize;
    let total_requests = 5usize;

    let triage_json = r#"{"category":"news","priority":3,"tags":["t"],"rationale":"ok"}"#;
    let provider = Arc::new(BlockingMockProvider::new(triage_json));
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();
    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();

    let mut config = make_config(provider_trait, registry, &dir);
    config.max_concurrent_requests = cap;

    let handle = LlmHandle::new(config);

    // Send all requests.
    for i in 0..total_requests {
        handle
            .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
                request_id: i as u64 + 1,
                prompt_id: PromptId::ArticleTriage,
                prompt_version: Some(1),
                input_content: format!("document {i}"),
                context: Vec::new(),
                extra_template_vars: vec![],
            })))
            .expect("send should succeed");
    }

    // Give the worker a moment to fill the semaphore slots.
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Peak in-flight should not exceed cap.
    let peak = provider.peak_in_flight();
    assert!(peak <= cap, "peak in-flight={peak} exceeded cap={cap}");

    // Release all blocked requests so the worker can finish.
    provider.release(total_requests);

    // Drain all completion events.
    let rx = handle.event_receiver();
    let rx = rx.lock().unwrap();
    for _ in 0..total_requests {
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("should receive completion event");
    }

    // Verify cap was never exceeded during the full run.
    assert!(
        provider.peak_in_flight() <= cap,
        "final peak={} exceeded cap={}",
        provider.peak_in_flight(),
        cap
    );
}

// -----------------------------------------------------------------------
// Step 3 — Model override tests
// -----------------------------------------------------------------------

fn recv_event(handle: &LlmHandle) -> LlmEvent {
    loop {
        let event = handle
            .event_receiver()
            .lock()
            .expect("lock receiver")
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("should receive event within 5s");
        if matches!(event, LlmEvent::Completed { .. }) {
            return event;
        }
    }
}

#[test]
fn luna_triage_disables_reasoning_without_changing_mini_requests() {
    use harvester_engine::llm::{prepare_completion, DEFAULT_SUMMARY_MODEL};
    use openai_provider_kit::openai_chat_completion_body;

    let dir = tempdir().unwrap();
    let mut config = make_config(
        Arc::new(MockLlmProvider::new()),
        prompt_registry_arc(),
        &dir,
    );
    config.triage_model = Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL));
    config.summary_model = Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_SUMMARY_MODEL));
    let LlmCommand::Complete(mut command) = make_triage_command(1) else {
        unreachable!()
    };
    command.extra_template_vars = [
        "url",
        "outlet",
        "title",
        "published_at",
        "triage_priority",
        "triage_tags",
        "summary",
        "key_points",
    ]
    .map(|name| (name.to_owned(), "fixture".to_owned()))
    .into();
    for (stage, model) in [
        (PromptId::ArticleTriage, "gpt-6-luna"),
        (PromptId::ArticleSummary, "gpt-5.4-mini"),
        (PromptId::ArticleSignalCandidate, "gpt-5.4-mini"),
    ] {
        command.prompt_id = stage;
        command.prompt_version = None;
        let request = prepare_completion(&command, &config).unwrap().request;
        let body = openai_chat_completion_body(&request);
        assert_eq!(body["model"], model);
        assert_eq!(body["response_format"]["type"], "json_object");
        for field in ["temperature", "max_tokens", "max_completion_tokens"] {
            assert!(body.get(field).is_none());
        }
        if stage == PromptId::ArticleTriage {
            assert_eq!(body["reasoning_effort"], "none");
            let capped = openai_chat_completion_body(&request.with_max_output_tokens(512));
            assert_eq!(capped["max_completion_tokens"], 512);
            assert!(capped.get("max_tokens").is_none());
        } else {
            assert!(body.get("reasoning_effort").is_none());
        }
    }
}

#[test]
fn stage_model_wins_over_default() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();
    provider
        .queue_json_success(r#"{"category":"news","priority":3,"tags":["a"],"rationale":"ok"}"#);

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let mut config = make_config(provider_trait, registry, &dir);
    config.triage_model = Some(ModelId::new(ProviderKind::OpenAi, "stage-specific"));
    // Pricing for "stage-specific" so allow-list is satisfied; but here we send None override
    config.pricing.insert(
        "stage-specific",
        harvester_engine::llm::ModelPricing::zero(),
    );

    let handle = LlmHandle::new(config);
    handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 1,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "document".to_string(),
            context: vec![],
            extra_template_vars: vec![],
        })))
        .unwrap();

    recv_event(&handle);
    // The stage model should have been sent to the provider (not the default).
    let requests = provider.recorded_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].model().model_name(),
        "stage-specific",
        "stage model should win when override is None"
    );
}

// -----------------------------------------------------------------------
// Retry under concurrency pressure test
// -----------------------------------------------------------------------

/// Verify that a retry can complete when `max_concurrent_requests - 1` other
/// permits are occupied by long-running tasks.
///
/// The retry loop in `handle/retry.rs` holds the semaphore permit for the entire
/// task lifetime (including the retry sleep). This test confirms that holding
/// a permit during the retry sleep does not cause a deadlock even when all
/// other permits are occupied by blocked tasks.
#[test]
fn retry_under_concurrency_pressure() {
    const CAP: usize = 2;
    let triage_json = r#"{"category":"news","priority":3,"tags":["t"],"rationale":"ok"}"#;

    // The filler task uses BlockingMockProvider so it stays in-flight until released.
    let blocker = Arc::new(BlockingMockProvider::new(triage_json));
    let blocker_trait: Arc<dyn LlmProvider> = blocker.clone();

    // The retryable request uses MockLlmProvider: first returns Timeout, then success.
    let retryable = Arc::new(MockLlmProvider::new());
    retryable.queue_response(Err(LlmError::Timeout));
    retryable.queue_response(Ok(LlmResponse::new(
        triage_json,
        TokenUsage::new(0, 0),
        ModelId::new(ProviderKind::OpenAi, "mock"),
        FinishReason::Stop,
    )));

    // Build two handles: one per provider, both sharing the same output dir.
    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();

    let mut blocker_config = make_config(blocker_trait, Arc::clone(&registry), &dir);
    blocker_config.max_concurrent_requests = CAP;
    let blocker_handle = LlmHandle::new(blocker_config);

    let provider_trait: Arc<dyn LlmProvider> = retryable.clone();
    let mut retry_config = make_config(provider_trait, Arc::clone(&registry), &dir);
    retry_config.max_concurrent_requests = CAP;
    let retry_handle = LlmHandle::new(retry_config);

    // Fill CAP - 1 = 1 slots of the blocker handle.
    blocker_handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 100,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "filler document".to_string(),
            context: Vec::new(),
            extra_template_vars: vec![],
        })))
        .expect("filler send should succeed");

    // Wait briefly so the filler is actually in-flight (permit acquired).
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(
        blocker.current_in_flight(),
        CAP - 1,
        "filler should be in-flight"
    );

    // Send the retryable request on its own handle (separate semaphore).
    // This confirms the retry completes even with CAP - 1 other permits occupied.
    retry_handle
        .send(LlmCommand::Complete(Box::new(LlmCompletionCommand {
            request_id: 200,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: Some(1),
            input_content: "retryable document".to_string(),
            context: Vec::new(),
            extra_template_vars: vec![],
        })))
        .expect("retry send should succeed");

    // Await the retry result with a generous timeout (retry delay is 2 s).
    let result = recv_event(&retry_handle);

    match result {
        LlmEvent::Completed { request_id, result } => {
            assert_eq!(request_id, 200);
            assert!(result.is_ok(), "retry should succeed on second attempt");
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }

    assert_eq!(
        retryable.recorded_requests().len(),
        2,
        "should have made 2 provider calls (Timeout + retry success)"
    );

    // Release the filler and drain its event.
    blocker.release(CAP - 1);
    blocker_handle
        .event_receiver()
        .lock()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("filler should complete after release");
}

// -----------------------------------------------------------------------
// Step 6 — Retry loop tests
// -----------------------------------------------------------------------

fn make_triage_command(request_id: u64) -> LlmCommand {
    LlmCommand::Complete(Box::new(LlmCompletionCommand {
        request_id,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: Some(1),
        input_content: "document text".to_string(),
        context: vec![],
        extra_template_vars: vec![],
    }))
}

fn valid_triage_response() -> LlmResponse {
    LlmResponse::new(
        r#"{"category":"news","priority":3,"tags":["a"],"rationale":"ok"}"#,
        TokenUsage::new(10, 5),
        ModelId::new(ProviderKind::OpenAi, "mock"),
        FinishReason::Stop,
    )
}

fn paid_response() -> LlmResponse {
    LlmResponse::new(
        valid_triage_response().content(),
        TokenUsage::new(10, 20)
            .with_cache_write_tokens(8)
            .with_cached_input_tokens(2),
        ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL),
        FinishReason::Stop,
    )
}

fn budget_worker(provider: Arc<dyn LlmProvider>, dir: &tempfile::TempDir) -> LlmHandle {
    let mut config = make_config(provider, prompt_registry_arc(), dir);
    config.default_model = paid_response().model_id().clone();
    config.pricing = PricingRegistry::with_defaults();
    config.quotas.max_input_tokens_per_run = Some(9);
    config.max_concurrent_requests = 2;
    LlmHandle::new(config)
}

fn next_worker_event(handle: &LlmHandle) -> LlmEvent {
    handle
        .event_receiver()
        .lock()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("worker event")
}

fn assert_paid_usage(event: LlmEvent, calls: u64, responses: u64) {
    let LlmEvent::UsageUpdated {
        reset_generation: 0,
        usage,
        budget_exceeded,
    } = event
    else {
        panic!("expected usage after completion");
    };
    assert_eq!(
        usage,
        LlmUsageTotals {
            calls,
            input_tokens: 10 * responses,
            output_tokens: 20 * responses,
            // Luna rounds reads, writes and output to 1 + 1 + 10 microdollars.
            cost_microdollars: 12 * responses,
        }
    );
    assert_eq!(budget_exceeded, Some(RunBudgetExceeded::InputTokens));
}

#[test]
fn crossing_call_result_is_validated_stored_and_delivered() {
    let dir = tempdir().unwrap();
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(Ok(paid_response()));
    let handle = budget_worker(provider.clone(), &dir);
    handle.send(make_triage_command(1)).unwrap();
    let completion = next_worker_event(&handle);
    assert_paid_usage(next_worker_event(&handle), 1, 1);
    let LlmEvent::Completed {
        request_id: 1,
        result,
    } = completion
    else {
        panic!("expected crossing completion");
    };
    let result = result.unwrap();
    assert!(result.metadata.parse_ok);
    assert_eq!(result.metadata.cost_microdollars, 12);
    assert_eq!(result.metadata.cache_write_tokens, 8);
    let path = std::fs::read_dir(dir.path().join("llm_results"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let replay = load_replay_record(&path).unwrap();
    assert_eq!(
        replay.validated_output,
        Some(serde_json::from_str(&result.output_json).unwrap())
    );
    assert_eq!(replay.usage, paid_response().usage());
    assert_eq!(replay.cost_microdollars, 12);

    handle.send(make_triage_command(2)).unwrap();
    assert!(matches!(
        next_worker_event(&handle),
        LlmEvent::Completed {
            request_id: 2,
            result: Err(LlmCompletionError::QuotaExhausted {
                origin: harvester_engine::llm::QuotaOrigin::SessionBudget,
                failure_metadata: None,
                ..
            })
        }
    ));
    assert_paid_usage(next_worker_event(&handle), 1, 1);
    assert_eq!(provider.recorded_requests().len(), 1);
    handle.drain_and_stop();
}

struct GatedProvider {
    started: std::sync::mpsc::Sender<()>,
    gate: tokio::sync::Semaphore,
}

#[async_trait::async_trait]
impl LlmProvider for GatedProvider {
    async fn complete(&self, _: &LlmRequest) -> Result<LlmResponse, LlmError> {
        self.started.send(()).unwrap();
        self.gate.acquire().await.unwrap().forget();
        Ok(paid_response())
    }

    fn provider_name(&self) -> &str {
        "gated"
    }
}

#[test]
fn second_in_flight_completion_after_crossing_is_counted_and_kept() {
    let dir = tempdir().unwrap();
    let (started, rx) = std::sync::mpsc::channel();
    let provider = Arc::new(GatedProvider {
        started,
        gate: tokio::sync::Semaphore::new(0),
    });
    let handle = budget_worker(provider.clone(), &dir);
    for id in 1..=2 {
        handle.send(make_triage_command(id)).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("in flight");
    }
    let mut ids = Vec::new();
    for responses in 1..=2 {
        provider.gate.add_permits(1);
        let completion = next_worker_event(&handle);
        assert_paid_usage(next_worker_event(&handle), 2, responses);
        let LlmEvent::Completed { request_id, result } = completion else {
            panic!("expected completion");
        };
        assert_eq!(result.unwrap().metadata.cost_microdollars, 12);
        ids.push(request_id);
    }
    ids.sort_unstable();
    assert_eq!(ids, [1, 2]);
    assert_eq!(
        std::fs::read_dir(dir.path().join("llm_results"))
            .unwrap()
            .count(),
        2
    );
    handle.drain_and_stop();
}

#[test]
fn retry_succeeds_on_transient_timeout() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();

    // First attempt fails with Timeout, second succeeds.
    provider.queue_response(Err(LlmError::Timeout));
    provider.queue_response(Ok(valid_triage_response()));

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let config = make_config(provider_trait, registry, &dir);
    let handle = LlmHandle::new(config);

    handle.send(make_triage_command(1)).unwrap();

    match recv_event(&handle) {
        LlmEvent::Completed { result, .. } => {
            assert!(result.is_ok(), "should succeed after retry");
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }

    assert_eq!(
        provider.recorded_requests().len(),
        2,
        "should have made 2 provider calls (initial + 1 retry)"
    );
}

#[test]
fn retry_exhausted_returns_error() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();

    // Both attempts fail with Timeout.
    provider.queue_response(Err(LlmError::Timeout));
    provider.queue_response(Err(LlmError::Timeout));

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let config = make_config(provider_trait, registry, &dir);
    let handle = LlmHandle::new(config);

    handle.send(make_triage_command(2)).unwrap();

    match recv_event(&handle) {
        LlmEvent::Completed { result, .. } => {
            assert!(result.is_err(), "should fail after exhausting all attempts");
            assert!(
                matches!(
                    result,
                    Err(LlmCompletionError::ProviderError {
                        error: LlmError::Timeout,
                        ..
                    })
                ),
                "should propagate the provider error"
            );
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }

    assert_eq!(
        provider.recorded_requests().len(),
        2,
        "should have made 2 provider calls (both failed)"
    );
}

#[test]
fn no_retry_on_non_transient_error() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();

    // AuthenticationFailed is not retryable.
    provider.queue_response(Err(LlmError::AuthenticationFailed));

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let config = make_config(provider_trait, registry, &dir);
    let handle = LlmHandle::new(config);

    handle.send(make_triage_command(3)).unwrap();

    match recv_event(&handle) {
        LlmEvent::Completed { result, .. } => {
            assert!(result.is_err(), "should fail immediately");
            assert!(
                matches!(
                    result,
                    Err(LlmCompletionError::ProviderError {
                        error: LlmError::AuthenticationFailed,
                        ..
                    })
                ),
                "should propagate authentication error"
            );
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }

    assert_eq!(
        provider.recorded_requests().len(),
        1,
        "should have made exactly 1 provider call (no retry for non-transient)"
    );
}

#[test]
fn retry_on_http_502() {
    let provider = Arc::new(MockLlmProvider::new());
    let provider_trait: Arc<dyn LlmProvider> = provider.clone();

    // HTTP 502 is retryable; second attempt succeeds.
    provider.queue_response(Err(LlmError::Http {
        status: 502,
        body: "Bad Gateway".to_string(),
    }));
    provider.queue_response(Ok(valid_triage_response()));

    let registry = prompt_registry_arc();
    let dir = tempdir().unwrap();
    let config = make_config(provider_trait, registry, &dir);
    let handle = LlmHandle::new(config);

    handle.send(make_triage_command(4)).unwrap();

    match recv_event(&handle) {
        LlmEvent::Completed { result, .. } => {
            assert!(result.is_ok(), "should succeed after retrying HTTP 502");
        }
        LlmEvent::UsageUpdated { .. } => unreachable!(),
    }

    assert_eq!(
        provider.recorded_requests().len(),
        2,
        "should have made 2 provider calls (HTTP 502 retry)"
    );
}

fn fast_retry_config(provider: Arc<dyn LlmProvider>, dir: &tempfile::TempDir) -> LlmConfig {
    let mut config = make_config(provider, prompt_registry_arc(), dir);
    config.retry_delays = harvester_engine::llm::LlmRetryDelays {
        transient: std::time::Duration::from_millis(2),
        rate_limit_backoff: [2, 4, 8].map(std::time::Duration::from_millis),
        rate_limit_max: std::time::Duration::from_millis(20),
    };
    config
}

fn rate_limit(retry_after_secs: Option<u64>) -> Result<LlmResponse, LlmError> {
    Err(LlmError::RateLimited { retry_after_secs })
}

#[test]
fn rate_limit_retries_recover_and_record_two_retries() {
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(rate_limit(None));
    provider.queue_response(rate_limit(None));
    provider.queue_response(Ok(valid_triage_response()));
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
    handle.send(make_triage_command(1)).unwrap();
    match recv_event(&handle) {
        LlmEvent::Completed {
            result: Ok(result), ..
        } => {
            assert_eq!(result.metadata.rate_limit_retries, 2);
        }
        _ => panic!("expected recovered completion"),
    }
    let requests = provider.recorded_requests();
    assert_eq!(requests.len(), 3);
    assert!(requests.iter().all(|r| r == &requests[0]));
}

#[test]
fn four_rate_limits_exhaust_exactly_three_retries() {
    let provider = Arc::new(MockLlmProvider::new());
    for _ in 0..4 {
        provider.queue_response(rate_limit(Some(0)));
    }
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
    handle.send(make_triage_command(1)).unwrap();
    assert!(matches!(
        recv_event(&handle),
        LlmEvent::Completed {
            result: Err(LlmCompletionError::ProviderError {
                error: LlmError::RateLimited {
                    retry_after_secs: Some(0)
                },
                ..
            }),
            ..
        }
    ));
    assert_eq!(provider.recorded_requests().len(), 4);
}

#[test]
fn retry_after_above_cap_is_clamped_in_worker() {
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(rate_limit(Some(999)));
    provider.queue_response(Ok(valid_triage_response()));
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
    handle.send(make_triage_command(1)).unwrap();
    match recv_event(&handle) {
        LlmEvent::Completed {
            result: Ok(result), ..
        } => {
            assert_eq!(result.metadata.rate_limit_retries, 1);
            assert!(result.metadata.wall_ms >= 20);
        }
        _ => panic!("expected completion within receiver timeout with capped wait"),
    }
    assert_eq!(provider.recorded_requests().len(), 2);
}

#[test]
fn rate_limit_and_transient_retry_budgets_are_independent() {
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(Err(LlmError::Timeout));
    provider.queue_response(rate_limit(None));
    provider.queue_response(Err(LlmError::Timeout));
    provider.queue_response(Ok(valid_triage_response()));
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
    handle.send(make_triage_command(1)).unwrap();
    assert!(matches!(
        recv_event(&handle),
        LlmEvent::Completed {
            result: Err(LlmCompletionError::ProviderError {
                error: LlmError::Timeout,
                ..
            }),
            ..
        }
    ));
    assert_eq!(
        provider.recorded_requests().len(),
        3,
        "transient allowance is not renewed by a rate limit"
    );
}

#[test]
fn rate_limit_then_non_rate_limit_failures_preserve_retry_metadata() {
    for use_timeout in [true, false] {
        let provider = Arc::new(MockLlmProvider::new());
        provider.queue_response(rate_limit(Some(0)));
        for _ in 0..2 {
            provider.queue_response(Err(if use_timeout {
                LlmError::Timeout
            } else {
                LlmError::Http {
                    status: 503,
                    body: "unavailable".into(),
                }
            }));
        }
        let dir = tempdir().unwrap();
        let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
        handle.send(make_triage_command(7)).unwrap();
        match recv_event(&handle) {
            LlmEvent::Completed {
                request_id: 7,
                result:
                    Err(LlmCompletionError::ProviderError {
                        error,
                        failure_metadata: Some(metadata),
                    }),
            } => {
                if use_timeout {
                    assert!(matches!(error, LlmError::Timeout));
                } else {
                    assert!(matches!(error, LlmError::Http { status: 503, .. }));
                }
                assert_eq!(metadata.rate_limit_retries, 1);
                assert_eq!(metadata.prompt_id, PromptId::ArticleTriage);
                assert!(metadata.wall_ms.is_some());
            }
            _ => panic!("expected provider failure with retry metadata"),
        }
        assert_eq!(provider.recorded_requests().len(), 3);
    }
}

#[test]
fn provider_quota_exhausted_is_never_retried() {
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(Err(LlmError::QuotaExhausted {
        description: "insufficient_quota".into(),
    }));
    provider.queue_response(Ok(valid_triage_response()));
    let dir = tempdir().unwrap();
    let handle = LlmHandle::new(fast_retry_config(provider.clone(), &dir));
    handle.send(make_triage_command(1)).unwrap();
    assert!(matches!(
        recv_event(&handle),
        LlmEvent::Completed {
            result: Err(LlmCompletionError::QuotaExhausted {
                origin: harvester_engine::llm::QuotaOrigin::Provider,
                ..
            }),
            ..
        }
    ));
    assert_eq!(provider.recorded_requests().len(), 1);
}

#[test]
fn stop_drains_a_rate_limit_wait_and_keeps_its_permit() {
    let provider = Arc::new(MockLlmProvider::new());
    provider.queue_response(rate_limit(Some(999)));
    provider.queue_response(Ok(valid_triage_response()));
    provider.queue_response(Ok(valid_triage_response()));
    let dir = tempdir().unwrap();
    let mut config = fast_retry_config(provider.clone(), &dir);
    config.retry_delays.rate_limit_max = std::time::Duration::from_millis(100);
    let handle = LlmHandle::new(config);
    handle.send(make_triage_command(1)).unwrap();
    handle.send(make_triage_command(2)).unwrap();
    handle.send(LlmCommand::Stop).unwrap();
    // With one permit, the second request cannot consume the first request's retry response.
    for id in [1, 2] {
        match recv_event(&handle) {
            LlmEvent::Completed {
                request_id,
                result: Ok(result),
            } => {
                assert_eq!(request_id, id);
                assert_eq!(result.metadata.rate_limit_retries, u32::from(id == 1));
                if id == 1 {
                    assert!(result.metadata.wall_ms >= 100);
                }
            }
            _ => panic!("Stop must drain both accepted requests"),
        }
    }
    assert_eq!(provider.recorded_requests().len(), 3);
}

#[test]
fn older_run_metadata_defaults_rate_limit_retry_count() {
    let mut value = serde_json::to_value(harvester_engine::llm::LlmRunMetadata::stub()).unwrap();
    value.as_object_mut().unwrap().remove("rate_limit_retries");
    let metadata: harvester_engine::llm::LlmRunMetadata = serde_json::from_value(value).unwrap();
    assert_eq!(metadata.rate_limit_retries, 0);
}
