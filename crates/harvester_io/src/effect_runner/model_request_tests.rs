//! Model requests, the replies the runner forwards and a stopped worker.

use super::*;

#[test]
fn keyless_and_keyed_default_model_maps_match() {
    use crate::host_bootstrap::{effective_model_map, llm_config_with_provider, HostLlmDefaults};
    use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind};
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let (runner, _) = runner_with_receiver(dir.path());
    let defaults = HostLlmDefaults {
        default_model: ModelId::new(ProviderKind::OpenAi, "host-fallback"),
        session_id_prefix: "test-",
    };
    let provider = Arc::new(MockLlmProvider::new());
    let (config, _) = llm_config_with_provider(
        &make_test_runtime_paths(dir.path()),
        3,
        &defaults,
        provider.clone(),
    );
    assert_eq!(runner.llm_metadata_models, effective_model_map(&config));
    assert!(provider.recorded_requests().is_empty());
}

#[test]
fn consecutive_completions_are_forwarded_even_when_the_worker_disconnects() {
    let (events, receiver) = mpsc::channel();
    let (messages, rx) = mpsc::channel();
    for request_id in [1, 2] {
        events
            .send(LlmEvent::Completed {
                request_id,
                result: Err(LlmCompletionError::InputTooLarge { size: 2, limit: 1 }),
            })
            .unwrap();
    }
    drop(events);
    super::forward_llm_events(
        &std::sync::Mutex::new(receiver),
        &messages,
        &Default::default(),
        &Default::default(),
    );
    for expected in [1, 2] {
        assert!(
            matches!(rx.try_recv(), Ok(Msg::LlmCompleted { request_id, .. }) if request_id == expected)
        );
    }
}

#[test]
fn usage_reaches_the_host_before_the_completion_can_settle_the_run() {
    use crate::host_bootstrap::{build_effect_runner_with_provider, HostLlmDefaults};
    use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind, DEFAULT_TRIAGE_MODEL};
    let dir = tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let provider = std::sync::Arc::new(MockLlmProvider::new());
    provider.queue_json_success(r#"{"category":"news","priority":3,"tags":[],"rationale":"ok"}"#);
    let (runner, _) = build_effect_runner_with_provider(
        &make_test_runtime_paths(dir.path()),
        tx,
        1,
        &HostLlmDefaults {
            default_model: ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL),
            session_id_prefix: "test-",
        },
        provider,
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
        None,
    );
    runner.enqueue(vec![Effect::RequestLlmCompletion {
        request_id: 1,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: None,
        input_content: "fixture".into(),
        context: vec![],
        extra_template_vars: vec![],
    }]);
    let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(next(), Msg::LlmQuotaUsageUpdated { usage, .. } if usage.calls == 1));
    assert!(matches!(next(), Msg::LlmCompleted { request_id: 1, .. }));
}

#[test]
fn rejected_model_effect_returns_a_terminal_completion() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    runner.llm_max_input_bytes = Some(10);
    for prompt_id in [
        PromptId::ArticleTriage,
        PromptId::ArticleSummary,
        PromptId::ArticleSignalCandidate,
    ] {
        runner.enqueue(vec![Effect::RequestLlmCompletion {
            request_id: 42,
            prompt_id,
            prompt_version: None,
            input_content: "too much input for this request".into(),
            context: vec![],
            extra_template_vars: vec![],
        }]);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            Msg::LlmCompleted { request_id: 42, result: harvester_core::LlmResultKind::Failed { reason }, .. }
                if reason.contains("input too large")));
    }
}

fn failed_send(runner: &mut EffectRunner) {
    let (tx, cmds) = mpsc::channel();
    drop(cmds);
    runner.llm_handle = Some(harvester_engine::llm::LlmHandle::from_channels(
        tx,
        mpsc::channel().1,
    ));
    runner.enqueue(vec![Effect::RequestLlmCompletion {
        request_id: 99,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: None,
        input_content: "fixture".into(),
        context: vec![],
        extra_template_vars: vec![],
    }]);
}

#[test]
fn failed_send_answers_only_that_request() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    failed_send(&mut runner);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Msg::LlmCompleted {
            request_id: 99,
            result: harvester_core::LlmResultKind::SystemFailure { .. },
            ..
        }
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn worker_death_is_announced_after_queued_replies() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    let (state, _) = harvester_core::update(
        AppState::new(),
        Msg::LlmMetadataLoaded {
            active_versions: [(PromptId::ArticleTriage, 1)].into(),
            effective_models: [(PromptId::ArticleTriage, "mock".into())].into(),
        },
    );
    let (state, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let (state, _) =
        harvester_core::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let load = state.triage_in_flight_request_id().unwrap();
    let (mut state, _) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![harvester_engine::LoadedArticle {
                    url: "https://example.com/queued".into(),
                    source_title: None,
                    prepared_text: "article ".repeat(220),
                    content_hash: "queued".into(),
                    fetched_utc: None,
                }],
                100_000,
            ),
        },
    );
    let request_id = state.pending_llm_request_ids().next().unwrap();
    let (events, receiver) = mpsc::channel();
    events
        .send(LlmEvent::Completed {
            request_id,
            result: Ok(harvester_engine::llm::LlmCompletionResult {
                output_json: r#"{"category":"news","priority":1,"tags":[],"rationale":"ok"}"#
                    .into(),
                metadata: harvester_engine::llm::LlmRunMetadata::stub(),
            }),
        })
        .unwrap();
    events
        .send(LlmEvent::UsageUpdated {
            reset_generation: 1,
            usage: harvester_engine::llm::LlmUsageTotals {
                calls: 1,
                input_tokens: 10,
                output_tokens: 8,
                cost_microdollars: 12,
            },
            budget_exceeded: None,
        })
        .unwrap();
    drop(events);
    // A racing send fails before the forwarder has seen the queued success.
    state.record_pending_llm_request(99, PromptId::ArticleTriage);
    failed_send(&mut runner);
    let tx = runner.msg_tx.clone();
    std::thread::spawn(move || {
        super::forward_llm_events(
            &std::sync::Mutex::new(receiver),
            &tx,
            &Default::default(),
            &Default::default(),
        )
    });
    let mut order = Vec::new();
    for _ in 0..4 {
        let msg = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        order.push(msg.kind());
        state = harvester_core::update(state, msg).0;
    }
    assert_eq!(
        state.triage_cache().len(),
        1,
        "queued success was discarded"
    );
    assert_eq!(state.llm_quota().usage.calls, 1);
    assert_eq!(
        order,
        [
            "LlmCompleted",
            "LlmQuotaUsageUpdated",
            "LlmCompleted",
            "LlmWorkerStopped"
        ]
    );
}

#[test]
fn orderly_stop_is_not_announced() {
    for explicit in [true, false] {
        let (events, rx) = mpsc::channel();
        let (commands, _) = mpsc::channel();
        let handle = harvester_engine::llm::LlmHandle::from_channels(commands, rx);
        let stop = handle.stop_requested();
        let receiver = handle.event_receiver();
        let clone = handle.clone();
        drop(handle);
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
        if explicit {
            clone.drain_and_stop()
        } else {
            drop(clone)
        }
        drop(events);
        let (messages, rx) = mpsc::channel();
        super::forward_llm_events(&receiver, &messages, &Default::default(), &stop);
        assert!(rx.try_recv().is_err());
    }
}
