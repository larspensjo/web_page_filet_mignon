use super::*;
use harvester_core::{
    update, AiAvailability, AiUnavailableReason, Effect, JobResultKind, LlmResultKind,
    PipelineStage,
};
use harvester_engine::{SourceId, SourceKind};

fn download_only(reason: AiUnavailableReason) -> AppState {
    update(
        AppState::new(),
        Msg::AiAvailabilityDetected {
            availability: AiAvailability::Unavailable { reason },
        },
    )
    .0
}

pub(super) fn keyless() -> AppState {
    download_only(AiUnavailableReason::MissingApiKey)
}

fn failed(id: &str) -> Msg {
    Msg::SourcePollFailed {
        source_id: SourceId::new(id).unwrap(),
        error: "timeout".into(),
    }
}

fn polled(urls: Vec<String>) -> Msg {
    Msg::SourcePollCompleted {
        source_id: SourceId::new("working").unwrap(),
        parsed: urls.len(),
        urls,
        kind: SourceKind::Rss,
        dedup_filtered: 0,
    }
}

fn poll_cycle(mut state: AppState, polls: Vec<Msg>) -> (AppState, i32) {
    engine_logging::initialize_for_tests();
    let (tx, rx) = mpsc::channel();
    let mut polls = Some(polls);
    let mut sink = |effects: Vec<Effect>| {
        for effect in effects {
            match effect {
                Effect::PollAllSources => {
                    let polls = polls.take().unwrap();
                    tx.send(Msg::PollStarted { total: polls.len() }).unwrap();
                    for poll in polls {
                        tx.send(poll).unwrap();
                    }
                    tx.send(Msg::AllSourcesPollEnded).unwrap();
                }
                Effect::EnqueueUrl { job_id, url } => {
                    tx.send(Msg::JobDone {
                        job_id,
                        result: if url.ends_with("/ok") {
                            JobResultKind::Success
                        } else {
                            JobResultKind::Failed {
                                reason: "offline".into(),
                            }
                        },
                        extracted_links: vec![],
                        fetched_utc: None,
                        final_url: None,
                    })
                    .unwrap();
                }
                Effect::LoadArticlesForTriage { request_id, .. } => {
                    tx.send(Msg::TriageArticlesLoaded {
                        request_id,
                        delta: harvester_engine::TriageArticleDelta::full_window(vec![], 100_000),
                    })
                    .unwrap();
                }
                Effect::LoadProcessingConfiguration { .. }
                | Effect::RequestLlmCompletion { .. } => panic!("unexpected AI work"),
                _ => {}
            }
        }
    };
    let outcome = dispatch_cycle_with_sink(
        &mut state,
        &tx,
        &rx,
        &mut sink,
        &mut |_, _| {},
        &Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert!(polls.is_none());
    assert!(state.run_progress().unwrap().is_terminal());
    (state, determine_exit_code(outcome, false))
}

#[test]
fn all_sources_failed_and_nothing_else_exits_1_and_says_why() {
    let (state, exit) = poll_cycle(keyless(), vec![failed("alpha"), failed("beta")]);
    assert_eq!(state.batch_observation().jobs_total, 0);
    assert_eq!(exit, 1);
    assert!(summary(&state).lines().any(|line| line == SOURCE_LINE));
}

const SOURCE_LINE: &str = "2 of 2 sources failed. timeout: 2 sources (alpha, beta).";

fn summary(state: &AppState) -> String {
    reporting::format_final_summary(
        1,
        state.batch_observation().jobs_total,
        Duration::ZERO,
        state.run_progress(),
        state.run_failures(),
    )
}

#[test]
fn all_sources_failed_but_a_queued_download_succeeded_exits_0_and_says_why() {
    let (state, _) = update(
        keyless(),
        Msg::RestorePendingIntake(vec!["https://example.invalid/ok".into()]),
    );
    let (state, exit) = poll_cycle(state, vec![failed("alpha"), failed("beta")]);
    assert_eq!(exit, 0);
    assert!(summary(&state).lines().any(|line| line == SOURCE_LINE));
}

#[test]
fn one_of_two_sources_failed_idle_run_exits_0() {
    let (_, exit) = poll_cycle(keyless(), vec![failed("alpha"), polled(vec![])]);
    assert_eq!(exit, 0);
}

#[test]
fn run_without_sources_exits_0() {
    assert_eq!(poll_cycle(keyless(), vec![]).1, 0);
}

#[test]
fn keyless_run_is_classified_by_downloads() {
    for reason in [
        AiUnavailableReason::MissingApiKey,
        AiUnavailableReason::NoTriageModel,
    ] {
        for (path, expected) in [("ok", 0), ("failed", 1)] {
            let (state, exit) = poll_cycle(
                download_only(reason),
                vec![polled(vec![format!("https://example.invalid/{path}")])],
            );
            assert!(!state.triage_ai_available());
            assert_eq!(exit, expected);
        }
    }
}

fn begin_processing(state: AppState) -> (AppState, Vec<Effect>) {
    let (state, _) = update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions: HashMap::from([(PromptId::ArticleTriage, 1)]),
            effective_models: HashMap::from([(PromptId::ArticleTriage, "mock".into())]),
        },
    );
    update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    )
}

fn finish_poll(state: AppState) -> (i32, String) {
    let (state, _) = update(state, Msg::AllSourcesPollEnded);
    result(state)
}

fn result(state: AppState) -> (i32, String) {
    assert!(state.run_progress().unwrap().is_terminal());
    let outcome = classify_cycle_outcome(state.run_progress(), state.run_failures());
    (determine_exit_code(outcome, false), summary(&state))
}

#[test]
fn processing_configuration_failure_exits_1_and_says_why() {
    let (state, effects) = begin_processing(AppState::new());
    let request_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::LoadProcessingConfiguration { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .unwrap();
    let (state, _) = update(
        state,
        Msg::ProcessingConfigurationFailed {
            request_id,
            reason: "missing prompt context".into(),
        },
    );
    let (exit, text) = finish_poll(state);
    assert_eq!(exit, 1);
    assert!(text.contains("Processing failed: missing prompt context"));
}

#[test]
fn ai_configured_idle_run_exits_0_without_failure_lines() {
    let (state, effects) = begin_processing(AppState::new());
    assert!(state.pipeline_run_armed());
    let (state, _) = update(state, Msg::PollStarted { total: 1 });
    let (state, _) = update(state, polled(vec![]));
    let (state, _) = update(state, Msg::AllSourcesPollEnded);
    let (state, _) =
        harvester_core::fixture_support::complete_processing_start(state, effects, 100_000);
    assert!(state.run_progress().unwrap().is_terminal());
    let outcome = classify_cycle_outcome(state.run_progress(), state.run_failures());
    assert_eq!(outcome, CycleOutcome::Success);
    assert_eq!(determine_exit_code(outcome, false), 0);
    assert_eq!(
        summary(&state).trim().lines().count(),
        2,
        "header and counts only"
    );
}

const RESTORED_URL: &str = "https://example.invalid/restored";

fn restore_article(state: AppState) -> AppState {
    update(
        state,
        Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
            url: RESTORED_URL.into(),
            tokens: None,
            bytes: None,
            links: vec![],
            final_url: None,
            fetched_utc: None,
        }]),
    )
    .0
}

fn request_article_refresh(state: AppState) -> AppState {
    update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec![RESTORED_URL.into()],
            triggered_by_job_done: false,
        },
    )
    .0
}

fn fail_article_refresh(state: AppState) -> AppState {
    let mut state = request_article_refresh(state);
    for _ in 0..200 {
        let (next, effects) = update(state, Msg::tick_at(chrono::Utc::now()));
        state = next;
        if let Some(request_id) = effects.iter().find_map(|effect| match effect {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        }) {
            assert!(!state.run_progress().unwrap().is_terminal());
            return update(
                state,
                Msg::TriageArticlesLoadFailed {
                    request_id,
                    reason: "article list unreadable".into(),
                },
            )
            .0;
        }
    }
    panic!("expected an article list request");
}

#[test]
fn later_article_list_failure_exits_1_and_says_why() {
    let (state, effects) = begin_processing(restore_article(AppState::new()));
    // Let preparation finish while the poll stays open, then request a second read.
    let (state, _) = harvester_core::fixture_support::complete_processing_start(
        request_article_refresh(state),
        effects,
        100_000,
    );
    assert!(state.pipeline_run_armed());
    assert!(state.batch_observation().poll_in_progress);
    assert!(!state.pipeline_activity().intake_refresh_pending);
    let (exit, text) = finish_poll(fail_article_refresh(state));
    assert_eq!(exit, 1);
    assert!(text.contains("Processing failed: article list unreadable"));
}

#[test]
fn keyless_article_refresh_failure_does_not_count_as_processing() {
    let (state, _) = update(
        restore_article(keyless()),
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    );
    assert!(!state.pipeline_run_armed());
    let state = fail_article_refresh(state);
    let (state, _) = update(state, Msg::AllSourcesPollEnded);
    let failure = state.run_failures().processing_failure;
    let (exit, text) = result(state);
    assert_eq!(exit, 0, "{text}");
    assert_eq!(failure, None);
    assert!(!text.contains("Processing failed"));
}

#[test]
fn halt_without_new_success_names_the_halt() {
    let (state, effects) = begin_processing(AppState::new());
    let (state, _) = update(state, Msg::AllSourcesPollEnded);
    let (state, _) = update(
        state,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 1,
            usage: Default::default(),
            budget_exceeded: Some(harvester_engine::llm::RunBudgetExceeded::InputTokens),
        },
    );
    let (state, _) =
        harvester_core::fixture_support::complete_processing_start(state, effects, 100_000);
    let (exit, text) = result(state);
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("AI budget for this run used up"));
}

#[test]
fn provider_halts_without_new_success_exit_1_and_print_safe_notices() {
    for (count, failure, notice) in [
        (3, LlmResultKind::RateLimited { reason: "too many requests".into() },
            "AI requests stopped after repeated rate limits (too many requests). Start another run later to process the rest."),
        (1, LlmResultKind::AccessRefused { reason: "raw provider error: sk-fake-secret".into() },
            "The AI provider refused the API key. Check the key, then start another run."),
    ] {
        let state = complete_failed_triage(count, failure);
        let (exit, text) = result(state);
        assert_eq!(exit, 1, "{text}");
        assert!(text.lines().any(|line| line == notice), "{text}");
        assert!(!text.contains("raw provider error"));
        assert!(!text.contains("sk-fake-secret"));
    }
}

#[test]
fn every_plain_download_is_tracked() {
    // A plain Full run can enqueue both restored pending intake and fresh poll URLs.
    let (state, _) = update(
        keyless(),
        Msg::RestorePendingIntake(vec!["https://example.invalid/carried".into()]),
    );
    let (state, exit) = poll_cycle(
        state,
        vec![polled(vec!["https://example.invalid/fresh".into()])],
    );
    let downloads = state
        .run_progress()
        .unwrap()
        .stage(PipelineStage::DownloadingArticles);
    assert_eq!(state.batch_observation().jobs_total, 2);
    assert_eq!((downloads.total, downloads.failed), (2, 2));
    assert_eq!(exit, 1);
}

#[test]
fn worker_stopped_plain_run_exits_1_and_says_why() {
    let (state, effects) = begin_processing(AppState::new());
    let (state, _) =
        harvester_core::fixture_support::complete_processing_start(state, effects, 100_000);
    let (state, _) = update(
        state,
        Msg::LlmWorkerStopped {
            reason: "AI worker stopped".into(),
        },
    );
    assert!(state.run_failures().ai_stopped);
    let (exit, text) = finish_poll(state);
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains(
        "AI features unavailable: the AI worker stopped unexpectedly. Restart the Harvester."
    ));
}

#[test]
fn silent_model_requests_stall_after_15_minutes() {
    use super::super::dispatch_loop::{run_dispatch_loop_with_sink_inner, DispatchError};
    for stopping in [false, true] {
        let (state, effects) = begin_processing(AppState::new());
        let (state, _) = update(state, Msg::AllSourcesPollEnded);
        let (state, _) = harvester_core::fixture_support::complete_processing_configuration(
            state, effects, 100_000,
        );
        let request_id = state.triage_in_flight_request_id().unwrap();
        let (mut state, _) = update(
            state,
            Msg::TriageArticlesLoaded {
                request_id,
                delta: harvester_engine::TriageArticleDelta::full_window(
                    vec![test_loaded_article(1)],
                    100_000,
                ),
            },
        );
        assert_eq!(state.article_model_requests_in_flight(), 1);
        let (tx, rx) = mpsc::channel();
        let start = std::time::Instant::now();
        let mut seconds = [0, 899, 900, 1799, 1800].into_iter();
        let error = run_dispatch_loop_with_sink_inner(
            &mut state,
            &rx,
            &mut |_| {},
            &mut |_, _, _| {},
            &Arc::new(AtomicBool::new(stopping)),
            DispatchLoopOptions {
                receive_timeout: Duration::ZERO,
                ..DispatchLoopOptions::batch()
            },
            None,
            || {
                let elapsed = seconds.next().expect("model deadline missed");
                if elapsed == 899 {
                    tx.send(Msg::LlmQuotaUsageUpdated {
                        reset_generation: 1,
                        usage: Default::default(),
                        budget_exceeded: None,
                    })
                    .unwrap();
                } else {
                    tx.send(Msg::PipelineRunAdvance).unwrap();
                }
                start + Duration::from_secs(elapsed)
            },
        )
        .unwrap_err();
        assert_eq!(seconds.next(), None);
        assert_eq!(
            matches!(error, DispatchError::InterruptedDrainStalled(_)),
            stopping
        );
        assert!(String::from(error).contains("No model reply for 15 minutes"));
    }
}

#[test]
fn system_failure_halt_plain_run_names_the_halt() {
    let count = 3;
    let failure = LlmResultKind::SystemFailure {
        reason: harvester_core::SystemFailureReason::WorkerFault { stopping: false },
    };
    let notice = "AI requests stopped after repeated connection or system failures (AI worker fault). Start another run later to process the rest.";
    let state = complete_failed_triage(count, failure);
    assert_eq!(state.run_failures().halt_notice.as_deref(), Some(notice));
    let (exit, text) = result(state);
    assert_eq!(exit, 1, "{text}");
    assert!(text.lines().any(|line| line == notice), "{text}");
}

fn complete_failed_triage(count: usize, failure: LlmResultKind) -> AppState {
    let (state, effects) = begin_processing(AppState::new());
    let (state, _) = update(state, Msg::AllSourcesPollEnded);
    let (state, _) =
        harvester_core::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let request_id = state.triage_in_flight_request_id().unwrap();
    let (mut state, _) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(
                (0..count).map(test_loaded_article).collect(),
                100_000,
            ),
        },
    );
    for _ in 0..count {
        let request_id = state.pending_llm_request_ids().next().unwrap();
        state = update(
            state,
            Msg::LlmCompleted {
                request_id,
                result: failure.clone(),
                metadata: None,
            },
        )
        .0;
    }
    state
}
