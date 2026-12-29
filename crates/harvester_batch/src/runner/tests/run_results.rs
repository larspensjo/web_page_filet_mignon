//! What a finished run counts, and the exit code it gives.

use super::*;

#[derive(Clone, Copy, PartialEq)]
enum History {
    Empty,
    Restored,
    Triaged,
}

fn plain_cycle(history: History, successes: usize, failures: usize) -> (AppState, i32) {
    use harvester_core::{Effect, JobResultKind};
    use harvester_engine::{SourceId, SourceKind};

    engine_logging::initialize_for_tests();
    let dir = TempDir::new().unwrap();
    let (mut state, runner, mock, tx, rx) = fake_full_cycle_runner(&dir, &test_loaded_article(1));
    let shutdown = Arc::new(AtomicBool::new(false));
    if history == History::Empty {
        state = AppState::new();
    } else if history == History::Triaged {
        mock.queue_json_success(
            r#"{"category":"news","priority":1,"tags":[],"rationale":"Low priority fixture."}"#,
        );
        dispatch_cycle_with_sink(
            &mut state,
            &tx,
            &rx,
            &mut |effects| runner.enqueue(effects),
            &mut |_, _| {},
            &shutdown,
            None,
        )
        .unwrap();
        assert_eq!(mock.recorded_requests().len(), 1);
    }
    let mut sink = |effects: Vec<Effect>| {
        for effect in effects {
            match effect {
                Effect::PollAllSources => {
                    tx.send(Msg::PollStarted { total: 1 }).unwrap();
                    tx.send(Msg::SourcePollCompleted {
                        source_id: SourceId::new("fixture").unwrap(),
                        urls: (0..successes)
                            .map(|i| format!("https://example.invalid/ok-{i}"))
                            .chain(
                                (0..failures).map(|i| format!("https://example.invalid/fail-{i}")),
                            )
                            .collect(),
                        kind: SourceKind::Rss,
                        parsed: successes + failures,
                        dedup_filtered: 0,
                    })
                    .unwrap();
                    tx.send(Msg::AllSourcesPollEnded).unwrap();
                }
                Effect::EnqueueUrl { job_id, url } => tx
                    .send(Msg::JobDone {
                        job_id,
                        result: if url.contains("/ok-") {
                            JobResultKind::Success
                        } else {
                            JobResultKind::Failed {
                                reason: "fixture".into(),
                            }
                        },
                        extracted_links: vec![],
                        fetched_utc: None,
                        final_url: None,
                    })
                    .unwrap(),
                Effect::LoadArticlesForTriage { request_id, .. } if history != History::Triaged => {
                    tx.send(Msg::TriageArticlesLoaded {
                        request_id,
                        delta: harvester_engine::TriageArticleDelta::full_window(vec![], 100_000),
                    })
                    .unwrap()
                }
                Effect::RequestLlmCompletion { .. } => panic!("unexpected model request"),
                other => runner.enqueue(vec![other]),
            }
        }
    };
    let outcome = dispatch_cycle_with_sink(
        &mut state,
        &tx,
        &rx,
        &mut sink,
        &mut |_, _| {},
        &shutdown,
        None,
    )
    .unwrap();
    assert!(state.run_progress().unwrap().is_terminal());
    assert_eq!(
        state.batch_observation().jobs_done,
        successes + usize::from(history != History::Empty)
    );
    let exit = determine_exit_code(outcome, false);
    (state, exit)
}

#[test]
fn restored_success_does_not_hide_total_failure() {
    let (empty, first) = plain_cycle(History::Empty, 0, 2);
    let (restored, second) = plain_cycle(History::Restored, 0, 2);
    assert_eq!((first, second), (1, 1));
    let counts = |state: &AppState| {
        state
            .run_progress_view()
            .stages
            .into_iter()
            .map(|s| (s.completed, s.failed, s.reused))
            .collect::<Vec<_>>()
    };
    assert_eq!(counts(&empty), counts(&restored));
    assert_eq!(
        counts(&restored)[harvester_core::PipelineStage::DownloadingArticles.index()],
        (0, 2, 0)
    );
}

#[test]
fn reused_triage_does_not_hide_total_failure() {
    let (state, exit) = plain_cycle(History::Triaged, 0, 2);
    let stages = state.run_progress_view().stages;
    let triage = &stages[harvester_core::PipelineStage::Triaging.index()];
    assert_eq!((triage.completed, triage.reused), (1, 1));
    assert_eq!(
        stages[harvester_core::PipelineStage::DownloadingArticles.index()].failed,
        2
    );
    assert_eq!(exit, 1);
}

#[test]
fn idle_run_with_saved_history_exits_0() {
    let (_, exit) = plain_cycle(History::Restored, 0, 0);
    assert_eq!(exit, 0);
}

#[test]
fn summary_reports_this_runs_counts_and_queued_urls() {
    let (state, _) = plain_cycle(History::Triaged, 0, 2);
    let summary = reporting::format_final_summary(
        1,
        queued_urls(1, state.batch_observation().jobs_total),
        Duration::ZERO,
        state.run_progress(),
        state.run_failures(),
    );
    assert_eq!(
        summary,
        "\n-- Batch complete: 1 cycles, 2 queued URLs, 0 triaged, 0 summarized --\n\
         intake_success=0 intake_failed=2 intake_deferred=0 triage_success=0 triage_failed=0 \
         summaries_success=0 summaries_failed=0 signals_success=0 signals_failed=0 elapsed=0m"
    );
}

#[test]
fn determine_exit_code_returns_zero_when_only_partial_failures_occur() {
    assert_eq!(determine_exit_code(CycleOutcome::PartialFailure, false), 0);
}

#[test]
fn determine_exit_code_returns_nonzero_when_total_failure_occurs() {
    assert_eq!(determine_exit_code(CycleOutcome::TotalFailure, false), 1);
}

#[test]
fn shutdown_overrides_each_modes_default_exit_code() {
    assert_eq!(exit_code_with_shutdown(0, true), 130);
    assert_eq!(exit_code_with_shutdown(1, true), 130);
    assert_eq!(exit_code_with_shutdown(1, false), 1);
}

#[test]
fn restored_download_is_not_counted_as_this_runs_success() {
    assert_eq!(queued_urls(577, 578), 1);
    let (state, _) = plain_cycle(History::Restored, 1, 0);
    let counts = reporting::CycleCounts::from_progress(state.run_progress());
    assert_eq!((counts.downloads.success, counts.downloads.failed), (1, 0));
}

#[test]
fn test_classify_outcome_success() {
    let (state, _) = plain_cycle(History::Empty, 5, 0);
    assert_eq!(
        classify_cycle_outcome(state.run_progress(), state.run_failures()),
        CycleOutcome::Success
    );
    assert_eq!(
        classify_cycle_outcome(None, Default::default()),
        CycleOutcome::Success
    );
}

#[test]
fn test_classify_outcome_partial_failure() {
    let (state, _) = plain_cycle(History::Empty, 3, 2);
    assert_eq!(
        classify_cycle_outcome(state.run_progress(), state.run_failures()),
        CycleOutcome::PartialFailure
    );
}

#[test]
fn test_classify_outcome_total_failure() {
    let (state, _) = plain_cycle(History::Empty, 0, 5);
    assert_eq!(
        classify_cycle_outcome(state.run_progress(), state.run_failures()),
        CycleOutcome::TotalFailure
    );
}
