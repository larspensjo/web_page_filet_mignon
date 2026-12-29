//! Stopping a run: work in flight drains and no new work is released.

use super::*;

#[test]
fn accepted_stop_drains_an_in_flight_score_before_terminalizing_the_run() {
    let (state, _) = prepare_pipeline(1, 0);
    let id = triage_request(&state).unwrap();
    let (state, effects) = crate::update(state, triage_success(id));
    let id = request_id(&effects, PromptId::ArticleSummary).unwrap();
    let (state, effects) = crate::update(state, summary_result(id, true));
    let score_id = request_id(&effects, PromptId::ArticleSignalCandidate).unwrap();
    let (state, effects) = crate::update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::StopFinish { .. })));
    assert!(!state.run_progress().unwrap().terminal);
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
    assert_eq!(
        state.run_state(),
        crate::RunState::Stopping { in_flight: 1 }
    );
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()].status,
        StageStatus::Active
    );
    let (state, effects) = crate::update(state, signal_success(score_id));
    assert!(effects
        .iter()
        .all(|e| !matches!(e, Effect::RequestLlmCompletion { .. })));
    assert!(state.run_progress().unwrap().terminal);
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Idle);
    assert_eq!(
        state.batch_observation().session_state,
        crate::SessionState::Idle
    );
    assert_eq!(state.run_state(), crate::RunState::Idle);
    assert!(state
        .run_progress()
        .unwrap()
        .stages
        .iter()
        .all(|s| s.status != StageStatus::Active));
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()].status,
        StageStatus::Done
    );
}

#[test]
fn stop_drain_recounts_each_completion_without_releasing_more_work() {
    let (mut state, _) = prepare_pipeline(2, 0);
    state.set_llm_max_in_flight(2);
    let (state, _) = crate::update(state, Msg::PipelineRunAdvance);
    let in_flight = state
        .triage()
        .articles()
        .iter()
        .filter_map(|article| match article.triage_state {
            crate::triage::ArticleTriageState::InProgress { request_id } => Some(request_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(in_flight.len(), 2);
    let (state, _) = crate::update(state, Msg::StopFinishClicked);
    let (state, effects) = crate::update(state, triage_success(in_flight[0]));
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::Triaging.index()].completed,
        1
    );
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::RequestLlmCompletion { .. })));

    let (state, effects) = crate::update(state, triage_success(in_flight[1]));
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::RequestLlmCompletion { .. })));
    assert!(state.run_progress().unwrap().terminal);
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::Triaging.index()].completed,
        2
    );
}

#[test]
fn accepted_stop_during_poll_drains_the_poll_without_ingesting_its_urls() {
    let state = tick(AppState::new(), 0);
    let state = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 1 }).0;
    assert!(state.stop_finish_button_state().is_enabled());

    let (state, effects) = crate::update::test_support::update(state, Msg::StopFinishClicked);

    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));
    let progress = state.run_progress().expect("stopped poll run");
    assert!(!progress.terminal);
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
    assert_eq!(
        state.view().run_state,
        crate::RunState::Stopping { in_flight: 1 }
    );

    let (state, effects) = crate::update::test_support::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("stoppable-poll-source").expect("valid source id"),
            urls: vec!["https://progress.invalid/stoppable".into()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::EnqueueUrl { .. })));
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;
    let progress = state.run_progress().expect("terminal stopped poll run");
    assert!(progress.terminal);
    assert!(progress
        .stages
        .iter()
        .all(|stage| stage.status != StageStatus::Active));
    assert!(!state.view().run_progress.run_active);
    assert!(matches!(state.pipeline_run_phase(), PipelineRunPhase::Idle));
    assert_eq!(
        state.batch_observation().session_state,
        crate::SessionState::Idle
    );
}

#[test]
fn accepted_stop_during_triage_drains_before_terminalizing_waiting_stages() {
    let (state, _) = prepare_pipeline(1, 0);
    assert_eq!(
        state.run_progress().expect("run").stages[PipelineStage::Triaging.index()].status,
        StageStatus::Active
    );
    let frozen_counts =
        state.run_progress().expect("run").stages[PipelineStage::Triaging.index()].clone();
    let request_id = state
        .triage()
        .articles()
        .iter()
        .find_map(|article| match article.triage_state {
            crate::triage::ArticleTriageState::InProgress { request_id } => Some(request_id),
            _ => None,
        })
        .expect("triage request is in flight");
    let (state, effects) = crate::update::test_support::update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));
    let progress = state.run_progress().expect("run");
    assert!(!progress.terminal);
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
    assert_eq!(
        progress.stages[PipelineStage::Triaging.index()].status,
        StageStatus::Active
    );
    assert_eq!(
        progress.stages[PipelineStage::Summarizing.index()].status,
        StageStatus::Pending
    );
    assert_eq!(
        progress.stages[PipelineStage::ScoringSignals.index()].status,
        StageStatus::Pending
    );
    assert_eq!(
        progress.stages[PipelineStage::Triaging.index()].completed,
        frozen_counts.completed
    );
    assert_eq!(
        progress.stages[PipelineStage::Triaging.index()].failed,
        frozen_counts.failed
    );
    let (state, effects) = crate::update::test_support::update(state, Msg::PipelineRunAdvance);
    assert!(effects.is_empty());
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
    let (state, effects) = crate::update(
        state,
        Msg::LlmCompleted {
            request_id,
            result: LlmResultKind::Success {
                output_json: r#"{"category":"news","priority":3,"tags":["tag"],"rationale":"ok"}"#
                    .into(),
                input_tokens: 10,
                output_tokens: 5,
                prompt_version: 1,
                resolved_model: "test-triage-model".into(),
            },
            metadata: None,
        },
    );
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::RequestLlmCompletion { .. })));
    assert!(state.run_progress().unwrap().terminal);
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::Triaging.index()].completed,
        frozen_counts.completed + 1,
        "the in-flight completion must count during the Stop drain"
    );
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Idle);
    assert_eq!(
        state.batch_observation().session_state,
        crate::SessionState::Idle
    );
    assert!(state
        .run_progress()
        .unwrap()
        .stages
        .iter()
        .all(|stage| matches!(stage.status, StageStatus::Done | StageStatus::Failed)));
}

#[test]
fn disabled_stop_intent_does_not_freeze_the_run() {
    let state = add_metadata(AppState::new());
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (state, effects) = crate::update(state, Msg::StopFinishClicked);
    assert!(effects.is_empty());
    assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Requested);
    assert!(!state.run_progress().unwrap().terminal);
}
