use super::*;
use harvester_core::{update, Effect, JobResultKind, PipelineRunScope, Stage};
use harvester_engine::{SourceId, SourceKind};
use harvester_io::{
    credentials::StoredKeyReads,
    host_bootstrap::{build_effect_runner, hydrate_state_from_disk},
    NoOpPlatformHandler, PersistenceWorker,
};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use tempfile::TempDir;

#[test]
fn plain_batch_with_explicit_missing_source_list_keeps_completed_pending_intake() {
    engine_logging::initialize_for_tests();
    let dir = TempDir::new().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_owned());
    let url = "https://example.invalid/pending";
    std::fs::write(
        &paths.state_path,
        format!(r#"(completed: [], pending_intake: ["{url}"], links_in_store: true)"#),
    )
    .unwrap();
    let mut args = Args::parse_from(&["harvester_batch"]);
    args.output_dir = paths.output_dir.clone();
    args.sources = Some(dir.path().join("requested.ron"));
    let replies = Rc::new(OnceCell::new());
    let connect = replies.clone();
    let services = HostServices::with_adapters(
        || StoredKeyReads {
            openai: KeyReadOutcome::NotRequested,
            brave: KeyReadOutcome::NotRequested,
        },
        move |paths, args, tx, keys, defaults, writers| {
            connect.set(tx.clone()).unwrap();
            build_effect_runner(
                paths,
                tx,
                args.llm_concurrency,
                defaults,
                Box::new(NoOpPlatformHandler),
                Box::new(PersistenceWorker::new(writers, paths.state_path.clone())),
                keys,
                BATCH_AI_DISABLED_WARNING,
            )
        },
        |_| {},
    )
    .with_effect_router(move |runner, effects| {
        for effect in effects {
            match effect {
                Effect::EnqueueUrl {
                    job_id,
                    url: actual_url,
                } => {
                    assert_eq!(actual_url, url);
                    replies
                        .get()
                        .unwrap()
                        .send(Msg::JobDone {
                            job_id,
                            result: JobResultKind::Success,
                            extracted_links: vec![],
                            fetched_utc: Some("2026-09-20T09:15:00Z".into()),
                            final_url: None,
                        })
                        .unwrap();
                }
                other => runner.enqueue(vec![other]),
            }
        }
    });
    let exit_code = run_with_services(args, services).unwrap();
    let saved = paths.read_runtime().unwrap().snapshot;
    assert!(saved.pending_intake.is_empty());
    assert_eq!(saved.jobs.len(), 1);
    assert_eq!(saved.jobs[0].url, url);
    assert_eq!(exit_code, 1);
}

const URLS: [&str; 2] = ["https://example.com/a", "https://example.com/b"];

#[derive(Clone, Copy, PartialEq)]
enum Interrupt {
    BeforeRun,
    Polling,
    Queued,
    Downloading,
    Twice,
    Stalled,
}

fn poll_reply() -> Msg {
    Msg::SourcePollCompleted {
        source_id: SourceId::new("fixture").unwrap(),
        urls: URLS.map(String::from).to_vec(),
        kind: SourceKind::Rss,
        parsed: URLS.len(),
        dedup_filtered: 0,
    }
}

fn run_interrupted(output: &Path, when: Interrupt) -> i32 {
    engine_logging::initialize_for_tests();
    let mut args = Args::parse_from(&["harvester_batch"]);
    args.output_dir = output.to_owned();
    std::fs::write(args.sources_path(), "(sources: [])").unwrap();
    let interrupt = Rc::new(OnceCell::<InterruptHandler>::new());
    let install = interrupt.clone();
    let replies = Rc::new(OnceCell::new());
    let connect = replies.clone();
    let (written, saved) = mpsc::channel();
    let interrupted = Cell::new(false);
    let downloading = matches!(when, Interrupt::Downloading | Interrupt::Stalled);
    let mut services = HostServices::with_adapters(
        || StoredKeyReads {
            openai: KeyReadOutcome::NotRequested,
            brave: KeyReadOutcome::NotRequested,
        },
        move |paths, args, tx, keys, defaults, writers| {
            connect.set(tx.clone()).unwrap();
            let observed = paths.clone();
            let worker = PersistenceWorker::new_with_file_write_observer(
                writers,
                paths.state_path.clone(),
                Arc::new(move |file, _, _| {
                    if when == Interrupt::Twice
                        && file == observed.state_path
                        && observed
                            .read_runtime()
                            .is_ok_and(|saved| saved.snapshot.pending_intake == URLS)
                    {
                        let _ = written.send(());
                    }
                }),
            );
            build_effect_runner(
                paths,
                tx,
                args.llm_concurrency,
                defaults,
                Box::new(NoOpPlatformHandler),
                Box::new(worker),
                keys,
                BATCH_AI_DISABLED_WARNING,
            )
        },
        move |handler| {
            if when == Interrupt::BeforeRun {
                handler();
            }
            assert!(install.set(handler).is_ok());
        },
    )
    .with_effect_router(move |runner, effects| {
        let tx = replies.get().unwrap();
        let signal = interrupt.get().unwrap();
        let mut interrupt_now = false;
        for effect in effects {
            match effect {
                Effect::PollAllSources => {
                    assert!(
                        when != Interrupt::BeforeRun,
                        "unavailable Stop must return before dispatching the pending Full run"
                    );
                    if when == Interrupt::Twice {
                        // Publish startup state first. This write cannot release the second signal.
                        runner.flush_runtime_state().unwrap();
                    }
                    tx.send(Msg::PollStarted { total: 1 }).unwrap();
                    if when == Interrupt::Polling {
                        interrupt_now = true;
                    } else {
                        tx.send(poll_reply()).unwrap();
                        // The inbox is reduced as one batch before effects reach this router.
                        if downloading {
                            tx.send(Msg::JobProgress {
                                job_id: 1,
                                stage: Stage::Downloading,
                                tokens: None,
                                bytes: None,
                            })
                            .unwrap();
                        }
                        tx.send(Msg::AllSourcesPollEnded).unwrap();
                    }
                }
                Effect::EnqueueUrl { .. } => {
                    assert!(
                        !interrupted.get(),
                        "no download may start after the interrupt"
                    );
                    interrupt_now = true;
                }
                Effect::StopFinish { .. } => {
                    if when == Interrupt::Polling {
                        tx.send(poll_reply()).unwrap();
                        tx.send(Msg::AllSourcesPollEnded).unwrap();
                    } else {
                        for job_id in [1, 2] {
                            let result = if downloading && job_id == 1 {
                                JobResultKind::Success
                            } else {
                                JobResultKind::Cancelled
                            };
                            tx.send(Msg::JobDone {
                                job_id,
                                result,
                                extracted_links: vec![],
                                final_url: None,
                                fetched_utc: None,
                            })
                            .unwrap();
                        }
                    }
                }
                // Keep the drain idle even if a refresh tick fires before the next receive.
                Effect::LoadArticlesForTriage { .. }
                    if when == Interrupt::Stalled && interrupted.get() => {}
                Effect::RequestLlmCompletion { .. } => panic!("unexpected model request"),
                other => runner.enqueue(vec![other]),
            }
        }
        if interrupt_now {
            interrupted.set(true);
            if when == Interrupt::Twice {
                saved
                    .recv_timeout(Duration::from_secs(10))
                    .expect("worker published a snapshot holding both queued URLs");
                signal();
            }
            signal();
        }
    });
    if when == Interrupt::Stalled {
        services.dispatch_options.drain_watchdog_timeout = Some(Duration::ZERO);
    }
    crate::run_main(args, services)
}

fn restart(output: &Path) -> Vec<String> {
    let paths = RuntimePaths::with_defaults(output.to_owned());
    let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    let (_, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
        },
    );
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { url, .. } => Some(url),
            _ => None,
        })
        .collect()
}

#[test]
fn plain_interrupt_keeps_queued_downloads_for_the_next_run() {
    let dir = TempDir::new().unwrap();
    assert_eq!(run_interrupted(dir.path(), Interrupt::Queued), 130);
    assert_eq!(
        restart(dir.path()),
        URLS,
        "first interrupt must save both queued downloads"
    );
}

#[test]
fn plain_interrupt_keeps_the_download_in_flight() {
    let dir = TempDir::new().unwrap();
    assert_eq!(run_interrupted(dir.path(), Interrupt::Downloading), 130);
    let saved = RuntimePaths::with_defaults(dir.path().to_owned())
        .read_runtime()
        .unwrap()
        .snapshot;
    assert_eq!(
        saved.jobs.len(),
        1,
        "first interrupt must drain and save the in-flight download"
    );
    assert_eq!(saved.jobs[0].url, URLS[0]);
    assert_eq!(restart(dir.path()), [URLS[1]]);
}

#[test]
fn plain_interrupt_keeps_a_late_poll_reply() {
    let dir = TempDir::new().unwrap();
    assert_eq!(run_interrupted(dir.path(), Interrupt::Polling), 130);
    assert_eq!(
        restart(dir.path()),
        URLS,
        "late poll URLs must survive the interrupt"
    );
}

#[test]
fn interrupt_when_stop_is_unavailable_returns_promptly() {
    let dir = TempDir::new().unwrap();
    assert_eq!(run_interrupted(dir.path(), Interrupt::BeforeRun), 130);
}

#[test]
fn morning_interrupt_when_stop_is_unavailable_reports_interrupted() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("archive.json");
    let paths = RuntimePaths::with_defaults(dir.path().join("output"));
    std::fs::create_dir(&paths.output_dir).unwrap();
    save_briefing_checkpoint(
        &paths.briefing_checkpoint_path,
        Some("2026-01-01T00:00:00Z"),
    )
    .unwrap();
    let (state, mut startup) =
        hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    let (mut state, effects) = update(
        state,
        Msg::BatchArchiveConfigured {
            target: target.clone(),
        },
    );
    startup.extend(effects);
    let (tx, rx) = mpsc::channel();
    let runner = EffectRunner::new(
        paths,
        tx.clone(),
        Box::new(NoOpPlatformHandler),
        Box::new(harvester_io::NoOpRuntimePersistenceSink),
    );
    let shutdown = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(5);
    runner.enqueue(startup);
    wait_for_startup(
        &mut state,
        &rx,
        &mut |effects| runner.enqueue(effects),
        &mut |_, _, _| {},
        Some(&shutdown),
        timeout,
    )
    .unwrap();
    assert!(state.batch_archive_window_ready());
    assert!(!state.stop_finish_button_state().is_enabled());

    // Interrupt the work loop with a message waiting. The archive gate still runs.
    tx.send(Msg::FetchTimeRecoveryCompleted).unwrap();
    shutdown.store(true, Ordering::Relaxed);
    run_dispatch_loop_with_state_observer(
        &mut state,
        &rx,
        &mut |_| panic!("unavailable Stop must not dispatch work"),
        &mut |_, _, _| panic!("morning interrupt must return before reducing another message"),
        &shutdown,
        DispatchLoopOptions::batch(),
        None,
    )
    .unwrap();
    let result = archive::finish_archive(
        &mut state,
        &target,
        &rx,
        &runner,
        &mut |effects| runner.enqueue(effects),
        &mut |_, _, _| {},
        &shutdown,
        timeout,
        None,
    );
    let line = result.line(None);
    let json: serde_json::Value =
        serde_json::from_str(line.strip_prefix("HARVESTER_RESULT ").unwrap()).unwrap();
    assert_eq!(json["status"], "cycle_failed");
    assert_eq!(json["reason"], "interrupted");
    assert_eq!(result.status.exit_code(), 20);
    assert!(!target.exists());
}

// Exercise the real process exit code without terminating the parent test suite.
fn interrupt_child(when: Interrupt) -> (TempDir, std::process::Output) {
    const CHILD: &str = "HARVESTER_TEST_INTERRUPT_DIR";
    if let Some(output) = std::env::var_os(CHILD) {
        let result = run_interrupted(Path::new(&output), when);
        assert!(
            when != Interrupt::Twice,
            "second signal must exit without unwinding"
        );
        std::process::exit(result);
    }
    let dir = TempDir::new().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg(std::thread::current().name().unwrap())
        .env(CHILD, dir.path())
        .output()
        .unwrap();
    (dir, child)
}

#[test]
fn second_interrupt_leaves_queued_urls_saved() {
    let (dir, child) = interrupt_child(Interrupt::Twice);
    assert_eq!(child.status.code(), Some(130));
    assert_eq!(
        restart(dir.path()),
        URLS,
        "second interrupt must recover both URLs without a final save"
    );
}

#[test]
fn disconnected_drain_keeps_fatal_exit_code() {
    let (state, _) = update(AppState::new(), Msg::InputChanged(URLS.join("\n")));
    let (mut state, _) = update(state, Msg::UrlsSubmitted);
    assert!(state.stop_finish_button_state().is_enabled());
    let shutdown = Arc::new(AtomicBool::new(true));
    let (tx, rx) = mpsc::channel();
    drop(tx);
    let error = run_dispatch_loop_with_state_observer(
        &mut state,
        &rx,
        &mut |_| {},
        &mut |_, _, _| {},
        &shutdown,
        DispatchLoopOptions::batch(),
        None,
    )
    .unwrap_err();
    let interrupted = shutdown.load(Ordering::Relaxed);
    let result = report_plain_cycle_error(error).map(|()| exit_code_with_shutdown(0, interrupted));
    assert_eq!(
        crate::report_exit(result),
        2,
        "channel failure during Stop must remain fatal"
    );
}

#[test]
fn stalled_drain_keeps_never_started_urls() {
    let (dir, child) = interrupt_child(Interrupt::Stalled);
    let stderr = String::from_utf8_lossy(&child.stderr);
    assert!(
        stderr.contains("interrupted drain failed: No progress")
            && stderr.contains("phase=Stopping"),
        "watchdog must end the interrupted drain, got {stderr}"
    );
    assert_eq!(
        child.status.code(),
        Some(130),
        "a stalled interrupt must still exit 130"
    );
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(
        stdout.contains("-- Batch complete: 1 cycles, 2 queued URLs,"),
        "stalled drain must print the final summary with cycle counts, got {stdout}"
    );
    assert_eq!(
        restart(dir.path()),
        [URLS[1]],
        "worker shutdown must save the never-started URL"
    );
}
