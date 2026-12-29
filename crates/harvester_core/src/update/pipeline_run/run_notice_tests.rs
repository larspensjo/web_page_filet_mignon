//! What a run reports about its result, failures and AI halts.

use super::*;

#[test]
fn reprocess_notice_disappears_after_normal_and_stopped_settlement() {
    let (mut state, articles) = prepare_pipeline(1, 0);
    state.pipeline_admission.as_mut().unwrap().reprocess_notice = Some((151, 453));
    assert!(state.view().reprocess_notice.is_some());
    let settled = run_to_completion(state, &articles, &[true]);
    assert!(settled.run_progress().unwrap().terminal);
    assert!(settled.view().reprocess_notice.is_none());

    let (mut state, _) = prepare_pipeline(1, 0);
    state.pipeline_admission.as_mut().unwrap().reprocess_notice = Some((151, 453));
    let request_id = triage_request(&state).expect("in-flight triage");
    let (state, _) = crate::update(state, Msg::StopFinishClicked);
    assert!(state.view().reprocess_notice.is_some());
    let (state, _) = crate::update(state, triage_success(request_id));
    assert!(state.run_progress().unwrap().terminal);
    assert!(state.view().reprocess_notice.is_none());
}

#[test]
fn processing_failure_belongs_to_one_run() {
    let request = || Msg::PipelineRunRequested {
        scope: crate::PipelineRunScope::Resume,
    };
    for reason in ["configuration", "article list"] {
        let (state, effects) = crate::update(add_metadata(AppState::new()), request());
        let (state, failure) = if reason == "configuration" {
            let request_id = effects
                .iter()
                .find_map(|effect| match effect {
                    Effect::LoadProcessingConfiguration { request_id, .. } => Some(*request_id),
                    _ => None,
                })
                .unwrap();
            (
                state,
                Msg::ProcessingConfigurationFailed {
                    request_id,
                    reason: reason.into(),
                },
            )
        } else {
            let (state, _) =
                crate::fixture_support::complete_processing_configuration(state, effects, 100_000);
            let request_id = state.triage_in_flight_request_id().unwrap();
            (
                state,
                Msg::TriageArticlesLoadFailed {
                    request_id,
                    reason: reason.into(),
                },
            )
        };
        let (state, _) = crate::update(state, failure);
        assert!(state.run_progress().unwrap().is_terminal());
        assert_eq!(
            state.run_failures().processing_failure.as_deref(),
            Some(reason)
        );
        let (next, _) = crate::update(state, request());
        assert!(next.run_failures().processing_failure.is_none());
    }
}

#[test]
fn run_failures_view_reports_each_fact() {
    let state = add_metadata(AppState::new());
    assert_eq!(state.run_failures(), crate::RunFailures::default());
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (state, _) = crate::update(state, Msg::PollStarted { total: 1 });
    let (state, _) = crate::update(
        state,
        Msg::SourcePollFailed {
            source_id: SourceId::new("feed").unwrap(),
            error: "timeout".into(),
        },
    );
    let request_id = state
        .processing_start
        .as_ref()
        .unwrap()
        .configuration_request
        .unwrap();
    let (state, _) = crate::update(
        state,
        Msg::ProcessingConfigurationFailed {
            request_id,
            reason: "missing context".into(),
        },
    );
    let (state, _) = crate::update(
        state,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 1,
            usage: Default::default(),
            budget_exceeded: Some(harvester_engine::llm::RunBudgetExceeded::InputTokens),
        },
    );
    let (state, _) = crate::update(state, Msg::AllSourcesPollEnded);
    let failures = state.run_failures();
    assert!(failures.all_sources_failed);
    assert_eq!(
        failures.source_failure_message.as_deref(),
        Some("1 of 1 sources failed. timeout: feed.")
    );
    assert_eq!(
        failures.processing_failure.as_deref(),
        Some("missing context")
    );
    assert!(failures
        .halt_notice
        .unwrap()
        .contains("AI budget for this run used up"));
}

#[test]
fn driver_runs_triage_summaries_scoring_and_sets_notice_exactly_once() {
    let (state, articles) = prepare_pipeline(1, 0);
    let expected_completed_at = state.last_observed_utc().expect("observed time");
    let state = run_to_completion(state, &articles, &[true]);
    assert!(matches!(state.pipeline_run_phase(), PipelineRunPhase::Idle));
    let notice = state
        .run_completion_notice()
        .expect("completion notice")
        .clone();
    assert_eq!(
        notice.new_result_count,
        1,
        "signal={:?} progress={:?}",
        state.signal_candidate().observation_counts(),
        state.run_progress()
    );
    assert_eq!(notice.completed_at_utc, expected_completed_at);
    let state = crate::update::test_support::update(state, Msg::PipelineRunAdvance).0;
    assert_eq!(state.run_completion_notice(), Some(&notice));
    let state = crate::update::test_support::update(state, Msg::RunFinishedNoticeDismissed).0;
    assert!(state.run_completion_notice().is_none());
}

#[test]
fn run_budget_halt_is_reported_and_cleared_by_the_next_run() {
    let (mut state, _) = prepare_pipeline(3, 0);
    state.set_llm_quota_usage(crate::LlmQuotaUsage {
        calls: 40,
        input_tokens: 2_000_000,
        output_tokens: 9_000,
        cost_microdollars: 1_000_000,
    });
    for _ in 0..1000 {
        if state.run_progress().unwrap().terminal {
            break;
        }
        let in_flight = triage_request(&state)
            .or_else(|| summary_request(&state))
            .or_else(|| scoring_request(&state));
        let msg = match in_flight {
            Some(request_id) => Msg::LlmCompleted {
                request_id,
                result: LlmResultKind::QuotaExhausted {
                    reason: "too many LLM input tokens this run".into(),
                    origin: harvester_engine::llm::QuotaOrigin::SessionBudget,
                },
                metadata: None,
            },
            None => Msg::PipelineRunAdvance,
        };
        state = crate::update(state, msg).0;
    }
    assert!(state.run_progress().unwrap().terminal);
    let notice = state.run_completion_notice().expect("completion notice");
    assert_eq!(
        notice.ai_stopped_message.as_deref(),
        Some(
            "AI budget for this run used up (too many LLM input tokens this run). \
             Start another run to process the rest."
        )
    );

    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert_eq!(
        crate::update::test_support::without_records(effects).first(),
        Some(&Effect::ResetRunQuotas)
    );
    assert!(state.model_dispatch_halt_reason().is_none());
    assert_eq!(state.llm_quota().usage, crate::LlmQuotaUsage::default());
    assert!(state.run_completion_notice().is_none());
}

#[test]
fn completed_run_notice_has_no_ai_stopped_message() {
    let (state, articles) = prepare_pipeline(1, 0);
    let state = run_to_completion(state, &articles, &[true]);
    let notice = state.run_completion_notice().expect("completion notice");
    assert!(notice.ai_stopped_message.is_none());
}
