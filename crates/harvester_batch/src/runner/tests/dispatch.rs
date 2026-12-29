//! How a cycle starts, keeps going and settles.

use super::super::dispatch_loop::should_settle_cycle;
use super::*;

/// A runner without AI whose source list is empty, so a poll finds nothing.
fn runner_without_sources(
    temp_dir: &TempDir,
) -> (EffectRunner, mpsc::Sender<Msg>, mpsc::Receiver<Msg>) {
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
    (effect_runner, msg_tx, msg_rx)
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
fn test_dispatch_loop_drains_full_run_poll_effects_before_settling() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let (effect_runner, _msg_tx, msg_rx) = runner_without_sources(&temp_dir);
    // Match the keyless runner so this idle poll does not request missing AI contexts.
    let mut state = outcomes::keyless();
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

#[test]
fn keyless_full_dispatch_loop_polls_and_settles_on_each_cycle() {
    engine_logging::initialize_for_tests();
    let temp_dir = TempDir::new().unwrap();
    let (effect_runner, msg_tx, msg_rx) = runner_without_sources(&temp_dir);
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
    let (effect_runner, msg_tx, msg_rx) = runner_without_sources(&temp_dir);
    let mut state = AppState::new();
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
