//! Starting, joining and advancing a run, and when the run actions are available.

use super::*;

#[test]
fn unarmed_full_run_settles_and_next_full_polls_again() {
    let (state, _) = crate::update(
        AppState::new(),
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert_eq!(
        crate::update::test_support::without_records(effects),
        vec![Effect::ResetRunQuotas, Effect::PollAllSources]
    );
    assert!(!state.pipeline_run_armed());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(
        effects.is_empty(),
        "a request during an active run must not reset the download quota"
    );
    let (mut state, _) = crate::update(state, Msg::AllSourcesPollEnded);
    for _ in 0..20 {
        if state.run_progress().unwrap().terminal {
            break;
        }
        state = crate::update(state, Msg::PipelineRunAdvance).0;
    }
    assert_eq!(state.batch_status(), BatchStatus::Settled);
    assert!(state.run_progress().unwrap().terminal);
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert_eq!(
        crate::update::test_support::without_records(effects),
        vec![Effect::ResetRunQuotas, Effect::PollAllSources]
    );
    assert!(!state.run_progress().unwrap().terminal);
}

#[test]
fn excluded_initial_window_does_not_disarm_later_waves() {
    let state = add_metadata(AppState::new());
    let mut excluded = loaded_article(100);
    excluded.prepared_text = "short".into();
    let (state, _) = crate::update(
        state,
        Msg::RestoreCompletedJobs(vec![crate::CompletedJobSnapshot {
            url: excluded.url.clone(),
            tokens: Some(1),
            bytes: Some(5),
            links: Vec::new(),
            final_url: None,
            fetched_utc: excluded.fetched_utc.clone(),
        }]),
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (state, effects) =
        crate::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let first_load_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .unwrap();
    let (mut state, _) = crate::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: first_load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(vec![excluded], 100_000),
        },
    );
    assert!(state.pipeline_run_armed());
    assert!(state.processing_start.is_none());

    let valid = loaded_article(101);
    let load_id = state.pre_triage_coordinator.begin_preparation_load();
    state.set_triage_in_flight(load_id);
    let (state, effects) = crate::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(vec![valid], 100_000),
        },
    );
    assert!(state.pipeline_run_armed());
    assert!(request_id(&effects, PromptId::ArticleTriage).is_some());
}

#[test]
fn desktop_run_actions_follow_lifecycle_unfinished_work_and_ai_availability() {
    let idle = AppState::new().view();
    assert!(idle.run_enabled);
    assert!(!idle.resume_enabled);
    assert_eq!(idle.unfinished_work, crate::UnfinishedWork::Unknown);

    let (state, _articles) = prepare_pipeline(2, 0);
    assert!(!state.view().run_enabled);
    assert!(!state.view().resume_enabled);

    let request_id = triage_request(&state).expect("one in-flight triage request");
    let (state, _) = crate::update(state, Msg::StopFinishClicked);
    assert!(!state.view().run_enabled);
    assert!(!state.view().resume_enabled);
    assert!(matches!(
        state.view().run_state,
        crate::RunState::Stopping { in_flight: 1 }
    ));

    let (state, effects) = crate::update(state, triage_success(request_id));
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::RequestLlmCompletion { .. })));
    assert_eq!(state.run_state(), crate::RunState::Idle);
    assert!(state.view().run_enabled);
    assert!(matches!(
        state.unfinished_work(),
        crate::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    assert!(state.view().resume_enabled);

    let (unavailable, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    assert!(unavailable.view().run_enabled);
    assert!(!unavailable.view().resume_enabled);
    assert_eq!(
        unavailable.view().resume_disabled_reason.as_deref(),
        Some("AI features unavailable: OpenAI key is unavailable (Harvester/OpenAI)")
    );

    let (complete, articles) = prepare_pipeline(1, 0);
    let complete = run_to_completion(complete, &articles, &[true]);
    assert!(complete.view().run_enabled);
    assert!(!complete.view().resume_enabled);
    assert!(matches!(
        complete.unfinished_work(),
        crate::UnfinishedWork::Known(summary) if summary.articles_with_work == 0
    ));
    assert_eq!(
        complete.view().resume_disabled_reason.as_deref(),
        Some("There is no unfinished work to process.")
    );
}

#[test]
fn triage_loading_is_never_reported_as_settled() {
    let mut state = AppState::new();
    state.set_triage(crate::triage::TriageSession::new_loading(None));
    assert!(!state.pipeline_activity().is_settled());
    assert_eq!(state.batch_status(), BatchStatus::Running);
}

#[test]
fn pipeline_request_joins_an_active_poll_run_without_resetting() {
    let state = tick(AppState::new(), 0);
    let state = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 3 }).0;
    let run_id = state.run_progress().expect("poll run").run_id;
    let state = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    )
    .0;
    assert_eq!(state.run_progress().expect("joined run").run_id, run_id);
    assert_eq!(state.run_progress().expect("joined run").stages[0].total, 3);
}

#[test]
fn advance_pulses_cannot_overtake_configuration_or_article_loading() {
    let state = add_metadata(AppState::new());
    let (mut state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::LoadProcessingConfiguration { .. })));
    for _ in 0..3 {
        let (next, effects) = crate::update(state, Msg::PipelineRunAdvance);
        state = next;
        assert!(effects.is_empty());
        assert!(!state.run_progress().unwrap().terminal);
    }
}

#[test]
fn second_pipeline_request_is_ignored_while_driver_is_active() {
    let (state, _) = prepare_pipeline(1, 0);
    let state = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    )
    .0;
    let run_id = state.run_progress().expect("run").run_id;
    let phase = state.pipeline_run_phase();
    let state = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    )
    .0;
    assert_eq!(state.pipeline_run_phase(), phase);
    assert_eq!(state.run_progress().expect("same run").run_id, run_id);
}

#[test]
fn gui_and_batch_paths_reach_the_same_terminal_pipeline_activity() {
    let articles = vec![loaded_article(0)];
    let mut prepared = add_metadata(AppState::new());
    prepared.set_pre_triage(crate::pre_triage_filter::PreTriageSession::load_articles(
        articles.clone(),
        &crate::pre_triage_filter::PreTriagePolicy::default(),
    ));
    let (gui, gui_effects) = crate::update::test_support::update(
        prepared.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (batch, batch_effects) = crate::update::test_support::update(
        prepared,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert!(request_id(&gui_effects, PromptId::ArticleTriage).is_some());
    assert!(request_id(&batch_effects, PromptId::ArticleTriage).is_some());
    let gui = run_to_completion(gui, &articles, &[true]);
    let batch = run_to_completion(batch, &articles, &[true]);
    assert_eq!(gui.pipeline_activity(), batch.pipeline_activity());
    assert_eq!(gui.batch_status(), BatchStatus::Settled);
    assert_eq!(batch.batch_status(), BatchStatus::Settled);
    assert!(gui.run_progress().unwrap().terminal && batch.run_progress().unwrap().terminal);
}
