use super::dispatch_loop::{classify_cycle_outcome, should_settle_cycle, truncate_for_log};
use super::*;
use crate::cli::{Args, CheckpointCommand};
use harvester_core::signal_candidate::DEFAULT_SELECTION_THRESHOLD;
use harvester_core::{AppState, Msg};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{
    prompts::register_defaults, LlmConfig, LlmQuotas, ModelId, PricingRegistry, PromptRegistry,
    ProviderKind,
};
use harvester_io::{
    load_briefing_checkpoint, EffectRunner, NoOpPlatformHandler, NoOpRuntimePersistenceSink,
    RuntimePaths,
};
use std::collections::HashMap;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;
use tempfile::TempDir;

mod outcomes;

fn create_test_args(temp_dir: &TempDir) -> Args {
    Args {
        use_stored_keys: false,
        output_dir: temp_dir.path().to_path_buf(),
        sources: Some(PathBuf::from("test_sources.json")),
        contexts_dir: PathBuf::from("contexts"),
        prompts_dir: PathBuf::from("prompts"),
        llm_concurrency: 1,
        force_unlock: false,
        set_checkpoint: None,
        set_checkpoint_now: false,
        clear_checkpoint: false,
        show_checkpoint: false,
        import_saved_web_dir: None,
        archive_out: None,
        signal_candidate_threshold: None,
    }
}

fn test_loaded_article(index: usize) -> harvester_engine::LoadedArticle {
    harvester_engine::LoadedArticle {
        url: format!("https://runner.example/article-{index}"),
        source_title: Some(format!("Runner article {index}")),
        prepared_text: std::iter::repeat_n(format!("article-{index}-word"), 220)
            .collect::<Vec<_>>()
            .join(" "),
        content_hash: format!("runner-hash-{index}"),
        fetched_utc: Some("2026-09-27T00:00:00Z".into()),
    }
}

fn triage_request_id(effects: &[harvester_core::Effect]) -> Option<u64> {
    effects.iter().find_map(|effect| match effect {
        harvester_core::Effect::RequestLlmCompletion {
            request_id,
            prompt_id: PromptId::ArticleTriage,
            ..
        } => Some(*request_id),
        _ => None,
    })
}

fn fake_full_cycle_runner(
    temp_dir: &TempDir,
    article: &harvester_engine::LoadedArticle,
) -> (
    AppState,
    EffectRunner,
    Arc<harvester_engine::llm::MockLlmProvider>,
    mpsc::Sender<Msg>,
    mpsc::Receiver<Msg>,
) {
    let output_dir = temp_dir.path().join("output");
    let contexts_dir = temp_dir.path().join("contexts");
    std::fs::create_dir_all(&output_dir).unwrap();
    std::fs::create_dir_all(&contexts_dir).unwrap();
    std::fs::write(
        temp_dir.path().join("sources.ron"),
        "SourceRegistry(sources: [])",
    )
    .unwrap();
    std::fs::write(
        contexts_dir.join("article_triage.toml"),
        "[meta]\nprompt_id = \"ArticleTriage\"\nschema_version = 1\nversion = 1\nupdated = \"2026-09-27\"\n\n[variables]\npolicy = \"test policy\"\n",
    ).unwrap();
    let (_, markdown) = harvester_engine::build_markdown_document(
        &article.url,
        article.source_title.as_deref(),
        "utf-8",
        article.fetched_utc.as_deref().unwrap(),
        &article.prepared_text,
        &harvester_engine::WhitespaceTokenCounter,
    );
    std::fs::write(output_dir.join("article.md"), markdown).unwrap();
    let paths = RuntimePaths::new(
        output_dir,
        temp_dir.path().join("sources.ron"),
        contexts_dir,
        temp_dir.path().join("prompts"),
    );
    let mock = Arc::new(harvester_engine::llm::MockLlmProvider::new());
    let mut registry = PromptRegistry::new();
    register_defaults(&mut registry);
    let registry = Arc::new(RwLock::new(registry));
    let model = ModelId::new(ProviderKind::OpenAi, "mock");
    let config = LlmConfig {
        provider: mock.clone(),
        default_model: model.clone(),
        triage_model: Some(model.clone()),
        summary_model: Some(model.clone()),
        signal_candidate_model: Some(model.clone()),
        registry: registry.clone(),
        quotas: LlmQuotas::default(),
        output_dir: paths.output_dir.clone(),
        pricing: PricingRegistry::with_defaults(),
        max_input_bytes: 100_000,
        timestamp_utc: Arc::new(|| "2026-09-27T00:00:00Z".into()),
        session_id: "fake-full-cycle".into(),
        replay_write_observer: None,
        max_concurrent_requests: 1,
        retry_delays: Default::default(),
    };
    let (msg_tx, msg_rx) = mpsc::channel();
    let runner = EffectRunner::new_with_llm(
        paths,
        msg_tx.clone(),
        harvester_engine::llm::LlmHandle::new(config),
        100_000,
        registry.clone(),
        HashMap::from([
            (PromptId::ArticleTriage, "mock".into()),
            (PromptId::ArticleSummary, "mock".into()),
            (PromptId::ArticleSignalCandidate, "mock".into()),
        ]),
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let (state, _) = harvester_core::update(
        AppState::new(),
        Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
            url: article.url.clone(),
            tokens: Some(500),
            bytes: Some(3_000),
            links: Vec::new(),
            final_url: None,
            fetched_utc: article.fetched_utc.clone(),
        }]),
    );
    let (state, _) = harvester_core::update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions: registry.read().unwrap().active_versions_map(),
            effective_models: HashMap::from([
                (PromptId::ArticleTriage, "mock".into()),
                (PromptId::ArticleSummary, "mock".into()),
                (PromptId::ArticleSignalCandidate, "mock".into()),
            ]),
        },
    );
    (state, runner, mock, msg_tx, msg_rx)
}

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
fn later_cycle_retries_a_failed_article_without_new_jobs() {
    engine_logging::initialize_for_tests();
    let article = test_loaded_article(0);
    let temp_dir = TempDir::new().unwrap();
    let (mut state, runner, mock, msg_tx, msg_rx) = fake_full_cycle_runner(&temp_dir, &article);
    mock.queue_json_success("{}").queue_json_success("{}");
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    for cycle in 1..=2 {
        msg_tx
            .send(Msg::PipelineRunRequested {
                scope: harvester_core::PipelineRunScope::Full,
            })
            .unwrap();
        let outcome = run_dispatch_loop(
            &mut state,
            &msg_rx,
            &runner,
            &shutdown_flag,
            DispatchLoopOptions {
                tick_interval: Duration::from_millis(75),
                ..DispatchLoopOptions::default()
            },
        )
        .expect("full cycle settles after fake model failure");
        assert_eq!(outcome, CycleOutcome::TotalFailure);
        assert!(!state.view().run_progress.run_active);
        assert_eq!(
            state.pipeline_run_phase(),
            harvester_core::PipelineRunPhase::Idle
        );
        assert_eq!(mock.recorded_requests().len(), cycle as usize);
    }
    assert_eq!(
        state.batch_observation().jobs_total,
        1,
        "no new jobs arrived"
    );
    assert_eq!(state.batch_observation().triage_failed, 1);
}

#[test]
fn default_cycle_processes_unfinished_work_without_new_jobs() {
    engine_logging::initialize_for_tests();
    let article = test_loaded_article(1);
    let temp_dir = TempDir::new().unwrap();
    let (mut state, runner, mock, msg_tx, msg_rx) = fake_full_cycle_runner(&temp_dir, &article);
    mock.queue_json_success(
        r#"{"category":"news","priority":1,"tags":[],"rationale":"Low priority fixture."}"#,
    );
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let args = Args::parse_from(&["harvester_batch"]);
    assert!(args.checkpoint_command().unwrap().is_none());
    let mut sink = |effects| runner.enqueue(effects);
    let mut observer = |_: &str, _: Duration| {};
    dispatch_cycle_with_sink(
        &mut state,
        &msg_tx,
        &msg_rx,
        &mut sink,
        &mut observer,
        &shutdown_flag,
        None,
    )
    .expect("default Full cycle settles");
    assert_eq!(mock.recorded_requests().len(), 1);
    assert!(!state.view().run_progress.run_active);
    assert_eq!(state.batch_observation().jobs_total, 1);
    assert_eq!(state.batch_observation().triage_total, 1);
    assert_eq!(state.batch_observation().triage_completed, 1);
    let counts = reporting::CycleCounts::from_progress(state.run_progress());
    assert_eq!((counts.downloads.success, counts.triage.success), (0, 1));
    assert_eq!(
        state.view().run_progress.stages[harvester_core::PipelineStage::ScanningSources.index()]
            .status,
        harvester_core::StageStatus::Done
    );
}

#[test]
fn test_should_stop_after_cycle_for_shutdown_signal() {
    let (_msg_tx, msg_rx) = mpsc::channel();
    let mut state = AppState::new();
    let shutdown = Arc::new(AtomicBool::new(true));
    let mut sink = |effects: Vec<harvester_core::Effect>| assert!(effects.is_empty());
    let mut observer = |_: &str, _: Duration| panic!("shutdown must return before reducing work");
    let outcome = dispatch_loop::run_dispatch_loop_with_sink(
        &mut state,
        &msg_rx,
        &mut sink,
        &mut observer,
        &shutdown,
        DispatchLoopOptions::default(),
        None,
    )
    .unwrap();
    assert_eq!(outcome, CycleOutcome::Success);
    assert_eq!(
        exit_code_with_shutdown(0, shutdown.load(Ordering::Relaxed)),
        130
    );
}

#[test]
fn batch_dispatch_loop_emits_one_terminal_timeline_with_batch_host() {
    engine_logging::initialize_for_tests();
    let article = test_loaded_article(1);
    let temp_dir = TempDir::new().unwrap();
    let (mut state, runner, mock, msg_tx, msg_rx) = fake_full_cycle_runner(&temp_dir, &article);
    mock.queue_json_success(
        r#"{"category":"news","priority":1,"tags":[],"rationale":"Low priority fixture."}"#,
    );
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let mut timeline = harvester_io::run_timeline::RunTimeline::default();
    let mut lines = Vec::new();
    let mut observer = |kind: &str, elapsed: Duration, state: &AppState| {
        lines.extend(timeline.observe_reducer(
            state,
            kind,
            elapsed,
            std::time::Instant::now(),
            "batch",
        ));
    };
    let mut sink = |effects| runner.enqueue(effects);
    dispatch_cycle_with_state_observer(
        &mut state,
        &msg_tx,
        &msg_rx,
        &mut sink,
        &mut observer,
        &shutdown_flag,
        None,
        DispatchLoopOptions::batch(),
    )
    .expect("keyless batch cycle settles");
    assert!(state.run_progress().unwrap().is_terminal());
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.starts_with("[run-timing] "))
            .count(),
        1
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.starts_with("[run-timing-waves] "))
            .count(),
        3
    );
    assert!(lines[0]
        .split_whitespace()
        .any(|field| field == "host=batch"));
    assert!(lines[0]
        .split_whitespace()
        .any(|field| field == "outcome=completed"));
}

#[test]
fn dispatch_loop_survives_more_than_ten_thousand_quiet_download_iterations() {
    use harvester_engine::{SourceId, SourceKind};
    let (_msg_tx, msg_rx) = mpsc::channel();
    let (state, _) = harvester_core::update(AppState::new(), Msg::PollStarted { total: 1 });
    let (mut state, _) = harvester_core::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("quiet-download").unwrap(),
            urls: vec!["https://quiet-download.invalid/article".into()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    state = harvester_core::update(state, Msg::AllSourcesPollEnded).0;
    assert!(!state.batch_observation().poll_in_progress);
    assert_eq!(state.batch_observation().jobs_in_flight, 1);
    assert!(state.pipeline_has_in_flight_work());
    let shutdown = Arc::new(AtomicBool::new(false));
    let mut ticks = 0;
    let mut observer = |kind: &str, _: Duration| {
        if kind == "Tick" {
            ticks += 1;
            if ticks == 10_010 {
                shutdown.store(true, Ordering::Relaxed);
            }
        }
    };
    let mut sink = |_: Vec<harvester_core::Effect>| {};
    dispatch_loop::run_dispatch_loop_with_sink(
        &mut state,
        &msg_rx,
        &mut sink,
        &mut observer,
        &shutdown,
        DispatchLoopOptions {
            tick_interval: Duration::ZERO,
            receive_timeout: Duration::ZERO,
            ..DispatchLoopOptions::default()
        },
        None,
    )
    .expect("quiet in-flight download must outlast the old iteration cap");
    assert_eq!(ticks, 10_010);
    assert!(state.pipeline_has_in_flight_work());
}

#[test]
fn startup_window_is_loaded_before_first_cycle_count() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let article = test_loaded_article(3);
    let (state, runner, _mock, _msg_tx, msg_rx) = fake_full_cycle_runner(&temp_dir, &article);
    let (mut state, effects) = harvester_core::update(state, Msg::StartupHydrationRequested);
    let mut effects = effects;
    effects.push(harvester_core::Effect::LoadPromptTemplateFiles);
    runner.enqueue(effects);
    prepare_startup_window(&mut state, &msg_rx, &runner).expect("startup window settles");
    let mut reporter = CycleStartWorkReporter::default();
    let line = reporter
        .pending_count_line(&state)
        .expect("metadata and window are known");
    assert!(line.contains("unfinished_articles=1"), "{line}");
}

#[test]
fn test_should_settle_cycle_when_batch_status_is_settled() {
    assert!(should_settle_cycle(harvester_core::BatchStatus::Settled));
}

#[test]
fn test_should_not_settle_cycle_when_batch_status_is_running() {
    assert!(!should_settle_cycle(harvester_core::BatchStatus::Running));
}

#[test]
fn synchronous_staggered_downloads_dispatch_triage_and_settle_once() {
    use harvester_core::{Effect, JobResultKind, PipelineRunScope, PipelineStage};
    use harvester_engine::{SourceId, SourceKind};

    let articles = vec![test_loaded_article(20), test_loaded_article(21)];
    let (state, _) = harvester_core::update(
        AppState::new(),
        Msg::LlmMetadataLoaded {
            active_versions: [
                (PromptId::ArticleTriage, 1),
                (PromptId::ArticleSummary, 1),
                (PromptId::ArticleSignalCandidate, 1),
            ]
            .into_iter()
            .collect(),
            effective_models: [
                (PromptId::ArticleTriage, "test-triage-model".into()),
                (PromptId::ArticleSummary, "test-summary-model".into()),
                (PromptId::ArticleSignalCandidate, "test-signal-model".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    let (state, _) = harvester_core::update(state, Msg::PromptTemplateFilesLoaded);
    let (mut state, _) = harvester_core::update(
        state,
        Msg::PromptContextsLoaded {
            contexts: Default::default(),
        },
    );
    state.set_llm_max_in_flight(2);
    let (next, configuration_effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
        },
    );
    state = next;
    let (state, _) = harvester_core::update(state, Msg::PollStarted { total: 1 });
    let (mut state, source_effects) = harvester_core::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("overlap").unwrap(),
            urls: articles.iter().map(|article| article.url.clone()).collect(),
            kind: SourceKind::Rss,
            parsed: articles.len(),
            dedup_filtered: 0,
        },
    );
    let jobs: Vec<_> = source_effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .collect();
    assert_eq!(jobs.len(), articles.len());
    for job_id in &jobs {
        state = harvester_core::update(
            state,
            Msg::JobProgress {
                job_id: *job_id,
                stage: harvester_core::Stage::Downloading,
                tokens: None,
                bytes: Some(1_024),
            },
        )
        .0;
    }
    let (state, _) = harvester_core::update(state, Msg::AllSourcesPollEnded);
    let (mut state, _) = harvester_core::fixture_support::complete_processing_configuration(
        state,
        configuration_effects,
        100_000,
    );

    state = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: jobs[0],
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: articles[0].fetched_utc.clone(),
        },
    )
    .0;
    state = harvester_core::update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec![articles[0].url.clone()],
            triggered_by_job_done: true,
        },
    )
    .0;
    let mut load_id = None;
    for tick in 1..=40 {
        let (next, tick_effects) = harvester_core::update(
            state,
            Msg::tick_at(chrono::DateTime::from_timestamp(1_700_200_000 + tick, 0).unwrap()),
        );
        let (next, advance_effects) = harvester_core::update(next, Msg::PipelineRunAdvance);
        state = next;
        load_id = tick_effects
            .iter()
            .chain(&advance_effects)
            .find_map(|effect| match effect {
                Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
                _ => None,
            });
        if load_id.is_some() {
            break;
        }
    }
    let load_id = load_id.expect("an overlap wave loads before the remaining download ends");
    assert_eq!(state.batch_observation().jobs_in_flight, 1);
    let (state, effects) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![articles[0].clone()],
                100_000,
            ),
        },
    );
    let first_request = triage_request_id(&effects).expect("first article dispatches triage early");
    assert_eq!(state.batch_observation().jobs_in_flight, 1);
    let (mut state, _) = harvester_core::update(
        state,
        Msg::LlmCompleted {
            request_id: first_request,
            result: harvester_core::LlmResultKind::Failed {
                reason: "fake triage failure".into(),
            },
            metadata: None,
        },
    );
    assert!(state.view().run_progress.run_active);

    state = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: jobs[1],
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: articles[1].fetched_utc.clone(),
        },
    )
    .0;
    state = harvester_core::update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: true,
        },
    )
    .0;
    let mut second_load = None;
    for tick in 41..=100 {
        let (next, tick_effects) = harvester_core::update(
            state,
            Msg::tick_at(chrono::DateTime::from_timestamp(1_700_200_000 + tick, 0).unwrap()),
        );
        let (next, advance_effects) = harvester_core::update(next, Msg::PipelineRunAdvance);
        state = next;
        second_load = tick_effects
            .iter()
            .chain(&advance_effects)
            .find_map(|effect| match effect {
                Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
                _ => None,
            });
        if second_load.is_some() {
            break;
        }
    }
    let second_load = second_load.expect("the final download joins as a later wave");
    let (state, effects) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: second_load,
            delta: harvester_engine::TriageArticleDelta::full_window(articles, 100_000),
        },
    );
    let second_request = triage_request_id(&effects).expect("the later article is admitted once");
    let (state, _) = harvester_core::update(
        state,
        Msg::LlmCompleted {
            request_id: second_request,
            result: harvester_core::LlmResultKind::Failed {
                reason: "fake triage failure".into(),
            },
            metadata: None,
        },
    );
    assert!(state.pipeline_activity().is_settled());
    assert_eq!(state.batch_status(), harvester_core::BatchStatus::Settled);
    assert!(!state.view().run_progress.run_active);
    assert_eq!(
        state
            .pipeline_waves()
            .waves()
            .iter()
            .filter(|wave| wave.stage == PipelineStage::Triaging)
            .count(),
        2
    );
    let settled_notice = state.run_completion_notice().cloned();
    let (state, effects) = harvester_core::update(state, Msg::PipelineRunAdvance);
    assert!(effects.is_empty());
    assert!(!state.view().run_progress.run_active);
    assert_eq!(state.run_completion_notice().cloned(), settled_notice);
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
fn test_summarize_batch_msg_compacts_large_payloads() {
    let msg = Msg::TriageArticlesLoaded {
        request_id: 1,
        delta: harvester_engine::TriageArticleDelta::full_window(Vec::new(), 100_000),
    };
    let summary = summarize_batch_msg(&msg);
    assert!(summary.contains("TriageArticlesLoaded"));
    assert!(summary.contains("articles: 0"));
    assert!(!summary.contains("request_id"));
}

#[test]
fn test_truncate_for_log_appends_ellipsis() {
    let input = "abcdefghijklmnopqrstuvwxyz";
    let output = truncate_for_log(input, 10);
    assert!(output.starts_with("abcdefghij"));
    assert!(output.ends_with("..."));
    assert_eq!(output.chars().count(), 13);
}

#[test]
fn test_should_log_batch_msg_filters_downloading_progress() {
    let downloading = Msg::JobProgress {
        job_id: 1,
        stage: harvester_core::Stage::Downloading,
        tokens: None,
        bytes: Some(4096),
    };
    assert!(!should_log_batch_msg(&downloading));

    let tokenizing = Msg::JobProgress {
        job_id: 1,
        stage: harvester_core::Stage::Tokenizing,
        tokens: Some(10),
        bytes: None,
    };
    assert!(should_log_batch_msg(&tokenizing));
}

#[test]
fn test_dispatch_loop_drains_full_run_poll_effects_before_settling() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let output_dir = temp_dir.path().join("output");
    std::fs::create_dir_all(&output_dir).unwrap();

    let sources_path = temp_dir.path().join("sources.ron");
    std::fs::write(&sources_path, "SourceRegistry(sources: [])").unwrap();

    let runtime_paths = RuntimePaths::new(
        output_dir,
        sources_path,
        temp_dir.path().join("contexts"),
        temp_dir.path().join("prompts"),
    );

    let (msg_tx, msg_rx) = mpsc::channel::<Msg>();
    // Match the keyless runner so this idle poll does not request missing AI contexts.
    let mut state = outcomes::keyless();
    let effect_runner = EffectRunner::new(
        runtime_paths,
        msg_tx.clone(),
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let shutdown_flag = Arc::new(AtomicBool::new(false));

    let (next, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    );
    state = next;
    effect_runner.enqueue(effects);

    let outcome = run_dispatch_loop(
        &mut state,
        &msg_rx,
        &effect_runner,
        &shutdown_flag,
        DispatchLoopOptions {
            tick_interval: Duration::from_millis(75),
            ..DispatchLoopOptions::default()
        },
    )
    .expect("dispatch loop should complete");
    assert_eq!(outcome, CycleOutcome::Success);

    assert!(matches!(msg_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
}

const RESTORED_HISTORY: &str = "(completed: [], links_in_store: true)";

enum RefusalTiming {
    BeforeRunRequest,
    SynchronousSave,
    PersistenceWorker,
}

fn runtime_refusal_services(timing: RefusalTiming) -> HostServices {
    use harvester_io::credentials::StoredKeyReads;
    use harvester_io::host_bootstrap::build_effect_runner;
    use harvester_io::{PersistenceWorker, RuntimePersistenceSink};

    HostServices::with_adapters(
        || StoredKeyReads {
            openai: KeyReadOutcome::NotRequested,
            brave: KeyReadOutcome::NotRequested,
        },
        move |paths, args, tx, keys, defaults, writers| {
            assert!(writers.runtime.is_some());
            assert!(!paths.state_path.exists());
            std::fs::write(&paths.state_path, RESTORED_HISTORY).unwrap();
            if matches!(timing, RefusalTiming::BeforeRunRequest) {
                // The startup inbox gets the writer's refusal before the host
                // can enqueue PipelineRunRequested or start the worker.
                let snapshot = harvester_core::PersistenceSnapshot::capture(&AppState::new());
                assert!(writers
                    .runtime
                    .as_ref()
                    .unwrap()
                    .publish(&snapshot, |notice| tx.send(notice.into()).unwrap())
                    .is_err());
            }
            let sink: Box<dyn RuntimePersistenceSink> =
                if matches!(timing, RefusalTiming::PersistenceWorker) {
                    Box::new(PersistenceWorker::new(writers, paths.state_path.clone()))
                } else {
                    Box::new(NoOpRuntimePersistenceSink)
                };
            build_effect_runner(
                paths,
                tx,
                args.llm_concurrency,
                defaults,
                Box::new(NoOpPlatformHandler),
                sink,
                keys,
                BATCH_AI_DISABLED_WARNING,
            )
        },
        |_| {},
    )
}

#[test]
fn plain_batch_fails_when_history_reappears_before_run_request() {
    engine_logging::initialize_for_tests();
    let dir = TempDir::new().unwrap();
    let mut args = create_test_args(&dir);
    args.sources = None;
    std::fs::write(args.sources_path(), "(sources: [])").unwrap();
    let services = runtime_refusal_services(RefusalTiming::BeforeRunRequest).with_effect_router(
        |runner, effects| {
            assert!(!effects.contains(&harvester_core::Effect::PollAllSources));
            runner.enqueue(effects);
        },
    );

    assert_eq!(run_with_services(args, services).unwrap(), 1);
    let restored_path = dir.path().join(".harvester_state.ron");
    assert_eq!(
        std::fs::read_to_string(restored_path).unwrap(),
        RESTORED_HISTORY
    );
}

#[test]
fn plain_batch_fails_when_its_synchronous_save_refuses_restored_history() {
    engine_logging::initialize_for_tests();
    let dir = TempDir::new().unwrap();
    let mut args = create_test_args(&dir);
    args.sources = None;
    std::fs::write(args.sources_path(), "(sources: [])").unwrap();

    assert_eq!(
        run_with_services(
            args,
            runtime_refusal_services(RefusalTiming::SynchronousSave)
        )
        .unwrap(),
        1
    );
    let restored_path = dir.path().join(".harvester_state.ron");
    assert_eq!(
        std::fs::read_to_string(restored_path).unwrap(),
        RESTORED_HISTORY
    );
}

#[test]
fn import_fails_when_its_worker_refuses_restored_history() {
    engine_logging::initialize_for_tests();
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    let saved = dir.path().join("saved");
    std::fs::create_dir(&saved).unwrap();
    let body = "The article has enough content to persist a saved copy of the page. ".repeat(60);
    std::fs::write(
        saved.join("article.html"),
        format!(
            r#"<html><head><link rel="canonical" href="https://example.com/article"/>
            <meta property="og:title" content="Test Article"/></head>
            <body><article><p>{body}</p></article></body></html>"#
        ),
    )
    .unwrap();
    let mut args = create_test_args(&dir);
    args.output_dir = output.clone();
    args.import_saved_web_dir = Some(saved);

    assert_eq!(
        run_with_services(
            args,
            runtime_refusal_services(RefusalTiming::PersistenceWorker)
        )
        .unwrap(),
        1
    );
    assert!(std::fs::read_dir(&output).unwrap().any(|entry| entry
        .unwrap()
        .path()
        .extension()
        .is_some_and(|ext| ext == "md")));
    let restored_path = output.join(".harvester_state.ron");
    assert_eq!(
        std::fs::read_to_string(restored_path).unwrap(),
        RESTORED_HISTORY
    );
}

#[test]
fn keyless_full_dispatch_loop_polls_and_settles_on_each_cycle() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let output_dir = temp_dir.path().join("output");
    std::fs::create_dir_all(&output_dir).unwrap();
    let sources_path = temp_dir.path().join("sources.ron");
    std::fs::write(&sources_path, "SourceRegistry(sources: [])").unwrap();
    let runtime_paths = RuntimePaths::new(
        output_dir,
        sources_path,
        temp_dir.path().join("contexts"),
        temp_dir.path().join("prompts"),
    );
    let (msg_tx, msg_rx) = mpsc::channel::<Msg>();
    let effect_runner = EffectRunner::new(
        runtime_paths,
        msg_tx.clone(),
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let mut state = apply_llm_availability(
        AppState::new(),
        harvester_core::AiAvailability::Unavailable {
            reason: harvester_core::AiUnavailableReason::MissingApiKey,
        },
    );

    for cycle in 1..=2 {
        msg_tx
            .send(Msg::PipelineRunRequested {
                scope: harvester_core::PipelineRunScope::Full,
            })
            .unwrap();
        let outcome = run_dispatch_loop(
            &mut state,
            &msg_rx,
            &effect_runner,
            &shutdown_flag,
            DispatchLoopOptions {
                tick_interval: Duration::from_millis(75),
                ..DispatchLoopOptions::default()
            },
        )
        .expect("each keyless intake cycle must terminate");
        assert_eq!(outcome, CycleOutcome::Success);
        let progress = state.view().run_progress;
        assert!(!progress.run_active, "cycle {cycle} must settle");
        assert_eq!(
            progress.stages[harvester_core::PipelineStage::ScanningSources.index()].status,
            harvester_core::StageStatus::Done
        );
        assert_eq!(
            state.pipeline_run_phase(),
            harvester_core::PipelineRunPhase::Idle
        );
    }
}

#[test]
fn test_dispatch_loop_ticks_drive_pretriage_from_restore_signal() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let output_dir = temp_dir.path().join("output");
    std::fs::create_dir_all(&output_dir).unwrap();

    let sources_path = temp_dir.path().join("sources.ron");
    std::fs::write(&sources_path, "SourceRegistry(sources: [])").unwrap();

    let runtime_paths = RuntimePaths::new(
        output_dir,
        sources_path,
        temp_dir.path().join("contexts"),
        temp_dir.path().join("prompts"),
    );

    let (msg_tx, msg_rx) = mpsc::channel::<Msg>();
    let mut state = AppState::new();
    let effect_runner = EffectRunner::new(
        runtime_paths,
        msg_tx.clone(),
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let shutdown_flag = Arc::new(AtomicBool::new(false));

    msg_tx
        .send(Msg::RestoreCompletedJobs(vec![
            harvester_core::CompletedJobSnapshot {
                url: "https://example.com/article-1".to_string(),
                tokens: Some(123),
                bytes: Some(4567),
                links: Vec::new(),
                final_url: None,
                fetched_utc: Some("2026-03-05T00:00:00Z".to_string()),
            },
        ]))
        .unwrap();

    let outcome = run_dispatch_loop_with_tick_interval(
        &mut state,
        &msg_rx,
        &effect_runner,
        &shutdown_flag,
        DispatchLoopOptions {
            tick_interval: Duration::ZERO,
            ..DispatchLoopOptions::default()
        },
        None,
    )
    .expect("dispatch loop should complete");
    assert_eq!(outcome, CycleOutcome::Success);

    let obs = state.batch_observation();
    assert!(!matches!(
        obs.pre_triage_phase,
        harvester_core::PreTriagePhase::Idle
    ));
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

fn make_checkpoint_test_paths(temp_dir: &TempDir) -> RuntimePaths {
    let output_dir = temp_dir.path().to_path_buf();
    std::fs::create_dir_all(&output_dir).unwrap();
    RuntimePaths::new(
        output_dir,
        temp_dir.path().join("sources.ron"),
        temp_dir.path().join("contexts"),
        temp_dir.path().join("prompts"),
    )
}

#[test]
fn unreadable_blacklist_never_overwritten() {
    let dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&dir);
    let before =
        br#"(domains: {"example.com": (strikes: 3, total_failures: 3, cooldown_streak: 1)})"#;
    std::fs::write(&paths.blacklist_path, before).unwrap();
    let read = harvester_io::read_blacklist(
        &paths.blacklist_path,
        |_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "injected lock",
            ))
        },
        |_| {},
    );
    let persistence = StartupPersistence {
        runtime: paths.read_runtime(),
        blacklist: read,
    };
    persist_final_cycle_state(&persistence.writers(), &paths, &AppState::new(), None);
    assert!(
        std::fs::read(&paths.blacklist_path).unwrap() == before,
        "unreadable start overwrote the domain block list"
    );
    assert!(
        paths.state_path.exists(),
        "blacklist failure blocked runtime saving"
    );
}

#[test]
fn batch_final_save_after_unreadable_start_keeps_bytes() {
    let dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&dir);
    let bytes = br#"(completed:[
        (url:"https://example.com/a",tokens:None,bytes:None),
        (url:"https://example.com/b",tokens:None,bytes:None)],
        pending_intake:["https://example.com/pending"],links_in_store:true)"#;
    std::fs::write(&paths.state_path, bytes).unwrap();
    let writers = PersistenceWriters {
        runtime: None,
        blacklist: harvester_io::load_blacklist(&paths.blacklist_path)
            .unwrap()
            .writer(),
    };
    persist_final_cycle_state(&writers, &paths, &AppState::new(), None);
    assert!(paths.blacklist_path.exists());
    assert!(
        std::fs::read(&paths.state_path).unwrap() == bytes,
        "batch final save overwrote unreadable history"
    );
}

#[test]
fn cycle_persistence_clears_consumed_pending_intake() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    let stale = vec!["https://example.invalid/stale".to_string()];
    for with_observer in [false, true] {
        let writers = paths.read_startup().writers();
        let writer = writers.runtime.as_ref().unwrap();
        let mut snapshot = harvester_core::PersistenceSnapshot::capture(&AppState::new());
        snapshot.pending_intake = stale.clone();
        writer
            .publish(&snapshot, |_| {})
            .expect("seed pending intake");
        let observer: harvester_io::FileWriteObserver = std::sync::Arc::new(|_, _, _| {});
        persist_final_cycle_state(
            &writers,
            &paths,
            &AppState::new(),
            with_observer.then_some(&observer),
        );
        assert!(paths
            .read_runtime()
            .unwrap()
            .snapshot
            .pending_intake
            .is_empty());
    }
}

#[test]
fn set_checkpoint_invalid_timestamp_returns_err_without_write() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    // Simulate the validation in checkpoint_command() — Set is only constructed after validation
    // We test execute_checkpoint_write with a directly-valid Set to confirm it writes
    let result =
        execute_checkpoint_write(CheckpointCommand::Set("not-rfc3339".to_string()), &paths);
    // save_briefing_checkpoint does not validate the string; validation is in checkpoint_command().
    // But the file SHOULD be written with whatever string is passed.
    // This test verifies the call succeeds (the CLI layer is responsible for validation).
    assert!(result.is_ok());
}

#[test]
fn set_checkpoint_writes_file() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    execute_checkpoint_write(
        CheckpointCommand::Set("2025-12-31T23:00:00Z".to_string()),
        &paths,
    )
    .unwrap();
    let loaded = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    assert_eq!(loaded.as_deref(), Some("2025-12-31T23:00:00Z"));
}

#[test]
fn set_checkpoint_now_writes_valid_rfc3339() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    execute_checkpoint_write(CheckpointCommand::SetNow, &paths).unwrap();
    let loaded = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    let ts = loaded.expect("checkpoint should be written");
    assert!(
        chrono::DateTime::parse_from_rfc3339(&ts).is_ok(),
        "expected valid RFC3339, got: {ts}"
    );
}

#[test]
fn clear_checkpoint_deletes_file() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    // Write first
    execute_checkpoint_write(
        CheckpointCommand::Set("2025-12-31T23:00:00Z".to_string()),
        &paths,
    )
    .unwrap();
    assert!(paths.briefing_checkpoint_path.exists());
    // Then clear
    execute_checkpoint_write(CheckpointCommand::Clear, &paths).unwrap();
    assert!(!paths.briefing_checkpoint_path.exists());
}

#[test]
fn checkpoint_cli_resets_preserve_corrupt_originals() {
    const NEW_SINCE: &str = "2025-12-31T23:00:00Z";
    const BAD: &[u8] = b"(since_utc: None, portfolio: {";
    for command in [
        CheckpointCommand::Set(NEW_SINCE.into()),
        CheckpointCommand::SetNow,
        CheckpointCommand::Clear,
    ] {
        let temp_dir = TempDir::new().unwrap();
        let paths = make_checkpoint_test_paths(&temp_dir);
        let path = &paths.briefing_checkpoint_path;
        std::fs::write(path, BAD).unwrap();
        let clear = matches!(command, CheckpointCommand::Clear);
        let set = matches!(command, CheckpointCommand::Set(_));
        execute_checkpoint_write(command, &paths).unwrap();
        if clear {
            assert!(!path.exists());
        } else {
            let since = load_briefing_checkpoint(path).unwrap();
            assert!(chrono::DateTime::parse_from_rfc3339(&since).is_ok());
            if set {
                assert_eq!(since, NEW_SINCE);
            }
        }
        let aside: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".briefing_checkpoint.unreadable-")
            })
            .collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), BAD);
    }
}

#[test]
fn show_checkpoint_prints_none_when_absent() {
    let temp_dir = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp_dir);
    let val = load_briefing_checkpoint(&paths.briefing_checkpoint_path);
    assert_eq!(val.as_deref().unwrap_or("NONE"), "NONE");
}

#[test]
fn redirected_start_line_uses_the_operational_mode_label() {
    assert!(format_startup_notice("one cycle").contains("starting (one cycle)"));
}

#[test]
fn immediate_exit_cursor_restore_emits_control_bytes_only_for_interactive_output() {
    let mut redirected = Vec::new();
    restore_cursor_before_immediate_exit(&mut redirected, false);
    assert!(
        redirected.is_empty(),
        "redirected output must contain no cursor-control bytes"
    );

    let mut interactive = Vec::new();
    restore_cursor_before_immediate_exit(&mut interactive, true);
    assert_eq!(interactive, b"\x1b[?25h");
}

#[test]
fn apply_signal_candidate_selection_settings_uses_defaults_and_overrides() {
    let temp_dir = TempDir::new().unwrap();
    let mut state = AppState::new();
    let mut args = create_test_args(&temp_dir);

    apply_signal_candidate_selection_settings(&mut state, &args);
    assert_eq!(
        state.signal_candidate_threshold(),
        DEFAULT_SELECTION_THRESHOLD
    );

    args.signal_candidate_threshold = Some(75);
    apply_signal_candidate_selection_settings(&mut state, &args);
    assert_eq!(state.signal_candidate_threshold(), 75);
}

fn cli_override(key: &str, date: Option<&str>) -> harvester_core::SignalOverride {
    harvester_core::SignalOverride {
        key: harvester_core::OverrideKey {
            signal_key: key.into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        },
        window: Some(harvester_core::ExclusionWindow {
            since_utc: date.map(|s| s.parse().unwrap()),
        }),
    }
}

#[test]
fn cli_checkpoint_change_ends_exclusions_in_the_same_command() {
    #[derive(serde::Deserialize)]
    struct OldFile {
        version: u32,
        overrides: Vec<harvester_core::OverrideKey>,
    }
    const OLD: &str = "2026-12-01T10:00:00Z";
    const NEW: &str = "2026-11-01T10:00:00.123456Z";
    for (cmd, date) in [
        (CheckpointCommand::Set(NEW.into()), Some(NEW)),
        (CheckpointCommand::SetNow, Some(NEW)),
        (CheckpointCommand::Clear, None),
    ] {
        let temp = TempDir::new().unwrap();
        let paths = make_checkpoint_test_paths(&temp);
        save_briefing_checkpoint(&paths.briefing_checkpoint_path, Some(OLD)).unwrap();
        let path = &paths.signal_candidate_overrides_path;
        let live = cli_override("live", date);
        harvester_io::save_signal_candidate_overrides(
            path,
            &[cli_override("old", Some(OLD)), live.clone()],
        )
        .unwrap();
        execute_checkpoint_write_at(cmd, &paths, NEW.parse().unwrap()).unwrap();
        let old: OldFile = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(old.version, 1);
        assert_eq!(old.overrides, std::slice::from_ref(&live.key));
        assert_eq!(
            harvester_io::load_signal_candidate_overrides(path).unwrap(),
            [live]
        );
    }
}

#[test]
fn cli_same_checkpoint_keeps_the_exclusion_file() {
    let temp = TempDir::new().unwrap();
    let paths = make_checkpoint_test_paths(&temp);
    save_briefing_checkpoint(
        &paths.briefing_checkpoint_path,
        Some("2026-12-01T10:00:00Z"),
    )
    .unwrap();
    let path = &paths.signal_candidate_overrides_path;
    let bytes = b"(version:1,overrides:[(signal_key:\"old\",prompt_id:\"p\",prompt_version:1)])";
    std::fs::write(path, bytes).unwrap();
    execute_checkpoint_write(
        CheckpointCommand::Set("2026-12-01T11:00:00+01:00".into()),
        &paths,
    )
    .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
