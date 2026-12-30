//! The AI worker stops during or after a run.

use super::*;

fn worker_stop() -> Msg {
    Msg::LlmWorkerStopped {
        reason: "AI worker stopped".into(),
    }
}

#[test]
fn queued_success_is_kept_when_the_worker_dies() {
    let mut state = state_with_work(&["first", "second"], &[], &[]);
    state.set_llm_max_in_flight(2);
    state.start_triage_cache_run();
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let ids = requests(&effects);
    assert_eq!(ids.len(), 2);
    let usage = crate::LlmQuotaUsage {
        calls: 1,
        input_tokens: 42,
        ..Default::default()
    };
    let (state, _) = crate::update(
        state,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 0,
            usage,
            budget_exceeded: None,
        },
    );
    let (state, saved) = completion(state, ids[0].0, clean_triage_result());
    assert!(saved
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
    let (state, effects) = crate::update(state, worker_stop());
    assert_eq!(state.llm_quota().usage, usage);
    assert_eq!(state.triage_cache().len(), 1);
    assert!(matches!(
        state.triage().articles()[0].triage_state,
        crate::triage::ArticleTriageState::Completed { .. }
    ));
    assert!(matches!(
        &state.triage().articles()[1].triage_state,
        crate::triage::ArticleTriageState::Failed { reason } if reason == "AI worker stopped"
    ));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
}

#[test]
fn worker_stopped_settles_pending_requests_and_halts() {
    use crate::state::ModelDispatchHalt;
    let mut state = state_with_work(&["triage", "queued"], &["summary"], &["score"]);
    state.set_llm_max_in_flight(3);
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert_eq!(requests(&effects).len(), 3);
    state.halt_model_dispatch(ModelDispatchHalt::RunQuota("limit".into()));
    let (state, effects) = crate::update(state, worker_stop());
    assert!(requests(&effects).is_empty());
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
    assert!(matches!(
        state.model_dispatch_halt(),
        Some(ModelDispatchHalt::WorkerStopped)
    ));
    assert_eq!(state.pending_llm_request_ids().count(), 0);
    assert_eq!(state.triage().failed_count(), 2);
    assert_eq!(state.briefing().failed_summary_count(), 1);
    assert_eq!(state.signal_candidate().failed_count(), 1);
    assert!(state.run_progress().unwrap().is_terminal());
    let before = state.run_progress().unwrap().clone();
    let (state, effects) = crate::update(state, worker_stop());
    assert!(effects.is_empty());
    assert_eq!(state.run_progress(), Some(&before));
    let (_, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
}

#[test]
fn worker_stopped_survives_metadata_reload_and_new_runs() {
    let (state, _) = crate::update(state_with_work(&[], &[], &[]), worker_stop());
    let (state, _) = crate::update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions: [(PromptId::ArticleTriage, 1)].into(),
            effective_models: [(PromptId::ArticleTriage, "mock".into())].into(),
        },
    );
    assert!(state.worker_stopped());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(state.worker_stopped());
    assert!(!state.pipeline_run_armed());
    assert!(requests(&effects).is_empty());
    assert!(!state.run_failures().ai_stopped);
}

#[test]
fn no_request_while_ai_is_unavailable_after_triage_start_clears_halts() {
    let mut state = state_with_work(&[], &["waiting"], &[]);
    state.set_ai_availability(crate::AiAvailability::Unavailable {
        reason: crate::AiUnavailableReason::ModelWorkerStopped,
    });
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::WorkerStopped);
    crate::update::triage::start_triage_from_pretriage(&mut state);
    assert!(state.model_dispatch_halt().is_none());
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
    assert_eq!(state.article_model_requests_in_flight(), 0);
}

#[test]
fn worker_stopped_notice_says_restart() {
    let mut state = state_with_work(&[], &[], &[]);
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::AccessRefused(
        "denied".into(),
    ));
    let (state, _) = crate::update(state, worker_stop());
    assert!(matches!(
        state.model_dispatch_halt(),
        Some(crate::state::ModelDispatchHalt::AccessRefused(_))
    ));
    let expected =
        Some("AI features unavailable: the AI worker stopped unexpectedly. Restart the Harvester.");
    assert_eq!(state.view().ai_unavailable_message.as_deref(), expected);
    assert_eq!(
        state
            .run_completion_notice()
            .unwrap()
            .ai_stopped_message
            .as_deref(),
        expected
    );
}

#[test]
fn worker_stop_after_settlement_does_not_change_run_failures() {
    let (state, _) = crate::update(state_with_work(&[], &[], &[]), Msg::PipelineRunAdvance);
    assert!(state.run_progress().unwrap().is_terminal());
    let before = state.run_failures();
    let (mut state, _) = crate::update(state, worker_stop());
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::ProviderCredits(
        "credits".into(),
    ));
    assert_eq!(state.run_failures(), before);
}

#[test]
fn terminal_fault_blocks_refill_but_leaves_queued_replies_owned() {
    use crate::SystemFailureReason::*;
    for reason in [
        WorkerUnavailable,
        WorkerFault { stopping: true },
        WorkerFault { stopping: false },
    ] {
        let fatal = !matches!(reason, WorkerFault { stopping: false });
        let mut state = state_with_work(&["first", "second", "waiting"], &[], &[]);
        state.set_llm_max_in_flight(2);
        let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
        let ids = requests(&effects);
        let (state, effects) = completion(state, ids[0].0, LlmResultKind::SystemFailure { reason });
        assert_eq!(requests(&effects).is_empty(), fatal);
        assert!(state.pending_llm_request_ids().any(|id| id == ids[1].0));
        let (state, _) = completion(state, ids[1].0, clean_triage_result());
        assert_eq!(state.triage_cache().len(), 1);
        assert_eq!(state.run_failures().ai_stopped, fatal);
        assert!(
            !state.worker_stopped(),
            "only the forwarder closes the session"
        );
        if fatal {
            assert!(state.run_progress().unwrap().is_terminal());
            assert!(matches!(
                state.model_dispatch_halt(),
                Some(crate::state::ModelDispatchHalt::WorkerStopped)
            ));
        }
    }
}
