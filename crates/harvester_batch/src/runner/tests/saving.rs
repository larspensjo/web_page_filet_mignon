//! Saved history and the blocked-site list survive a run that must not overwrite them.

use super::*;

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
