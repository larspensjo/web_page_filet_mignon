//! Reading saved history at startup: retries, unreadable files, first start and readiness.

use super::*;
use std::collections::HashMap;
use std::sync::mpsc;

use harvester_engine::llm::prompt::PromptId;

use crate::EffectRunner;

fn saved_history() -> (tempfile::TempDir, RuntimePaths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_owned());
    std::fs::write(
        &paths.state_path,
        r#"(completed:[
        (url:"https://example.com/a",tokens:None,bytes:None),
        (url:"https://example.com/b",tokens:None,bytes:None)],
        pending_intake:["https://example.com/queued"], links_in_store:true,
        job_list_mode:Some(Results),selected_article_url:Some("https://example.com/b"))"#,
    )
    .unwrap();
    (dir, paths)
}

fn trial(paths: &RuntimePaths, min: usize, max: usize) -> (crate::RuntimeStartup, usize) {
    let mut count = 0;
    let mut waits = vec![];
    let read = crate::read_runtime_state(
        &paths.state_path,
        &paths.output_dir,
        |p| {
            let index = count;
            count += 1;
            if index < min || index >= max {
                Err(std::io::Error::other("locked"))
            } else {
                std::fs::read(p)
            }
        },
        |delay| waits.push(delay.as_millis()),
    );
    if min == 2 || max == 0 {
        assert_eq!(waits, [250, 1000]);
    }
    if max == 0 {
        assert!(
            matches!(&read,Ok(crate::RuntimeStateRead::Unreadable{reason,attempts:3,..}) if reason=="locked")
        );
    }
    if max == usize::MAX {
        assert!(matches!(read, Ok(crate::RuntimeStateRead::Missing(_))));
    }
    (crate::persistence::startup_result(read), count)
}

fn assert_history(state: &AppState) {
    let snapshot = harvester_core::PersistenceSnapshot::capture(state);
    assert_eq!(
        snapshot
            .completed
            .iter()
            .map(|j| j.url.as_str())
            .collect::<Vec<_>>(),
        ["https://example.com/a", "https://example.com/b"],
        "lost saved jobs"
    );
    assert_eq!(
        snapshot.pending_intake,
        ["https://example.com/queued"],
        "lost pending intake"
    );
    assert_eq!(
        snapshot.job_list_mode,
        Some(harvester_core::JobListMode::Results)
    );
    assert_eq!(
        snapshot.selected_article_url.as_deref(),
        Some("https://example.com/b")
    );
}

fn with_runtime(paths: &RuntimePaths, runtime: crate::RuntimeStartup) -> StartupPersistence {
    StartupPersistence {
        runtime,
        blacklist: crate::load_blacklist(&paths.blacklist_path),
    }
}

fn exercise_worker(paths: &RuntimePaths, runtime: crate::RuntimeStartup, before: Vec<u8>) {
    let persistence = with_runtime(paths, runtime);
    let writers = persistence.writers();
    // Model a job already in flight so its completion tests the writer guard
    // independently of the reducer's no-save intake guard.
    let (state, _) = update(
        AppState::new(),
        Msg::InputChanged("https://example.com/new".into()),
    );
    let (state, _) = update(state, Msg::UrlsSubmitted);
    let (state, effects) = hydrate_state_from_disk(state, paths, persistence);
    let (tx, _rx) = mpsc::channel();
    let runner = EffectRunner::new(
        paths.clone(),
        tx,
        Box::new(crate::NoOpPlatformHandler),
        Box::new(crate::PersistenceWorker::new(
            writers,
            paths.state_path.clone(),
        )),
    );
    runner.enqueue(
        effects
            .into_iter()
            .filter(|e| matches!(e, Effect::PersistRuntimeState { .. }))
            .collect(),
    );
    let (state, recovery) = update(state, Msg::FetchTimeRecoveryCompleted);
    runner.enqueue(recovery);
    let (_, effects) = update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: harvester_core::JobResultKind::Success,
            extracted_links: vec![],
            final_url: None,
            fetched_utc: None,
        },
    );
    assert!(effects
        .iter()
        .any(|e| matches!(e,Effect::PersistRuntimeState{snapshot} if snapshot.completed.len()==1)));
    runner.enqueue(effects);
    drop(runner);
    assert!(
        std::fs::read(&paths.state_path).unwrap() == before,
        "unreadable start overwrote the runtime state file"
    );
    assert!(
        paths.blacklist_path.exists(),
        "worker skipped independent blacklist"
    );
    assert_history(&hydrate_state_from_disk(AppState::new(), paths, paths.read_startup()).0);
}

#[cfg(windows)]
#[test]
fn unreadable_start_never_overwrites_runtime_state() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_dir, paths) = saved_history();
    let before = std::fs::read(&paths.state_path).unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&paths.state_path)
        .unwrap();
    let runtime = paths.read_runtime();
    drop(lock);
    exercise_worker(&paths, runtime, before);
}

#[test]
fn unreadable_start_injected_failure_never_overwrites() {
    let (_dir, paths) = saved_history();
    let before = std::fs::read(&paths.state_path).unwrap();
    let (runtime, _) = trial(&paths, 0, 0);
    exercise_worker(&paths, runtime, before);
}

#[test]
fn startup_reads_runtime_state_once() {
    let (_dir, paths) = saved_history();
    let (runtime, count) = trial(&paths, 0, 1);
    std::fs::write(
        &paths.state_path,
        r#"(completed:[(url:"https://other.example/job",tokens:None,bytes:None)],
        pending_intake:["https://other.example/queued"], links_in_store:true)"#,
    )
    .unwrap();
    let (state, _) =
        hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
    assert_eq!(count, 1, "runtime state read more than once at startup");
    assert_history(&state);
}

#[test]
fn partial_read_failure_keeps_jobs_and_pending_together() {
    let (_dir, paths) = saved_history();
    let (runtime, _) = trial(&paths, 0, 1);
    std::fs::remove_file(&paths.state_path).unwrap();
    let (state, _) =
        hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
    assert_history(&state);
}

#[test]
fn transient_read_failure_within_retries_loads_normally() {
    let (_dir, paths) = saved_history();
    let (runtime, count) = trial(&paths, 2, 3);
    let (state, _) =
        hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
    assert_eq!(
        count, 3,
        "transient lock did not resolve on the third attempt"
    );
    assert_history(&state);
}

#[test]
fn persistent_read_failure_reports_unreadable_after_all_attempts() {
    let (_dir, paths) = saved_history();
    let ((_, count), lines) = crate::test_logs::capture(|| trial(&paths, 0, 0));
    assert_eq!(count, 3, "wrong read attempt count");
    for attempt in 1..=3 {
        let expected = format!(
            "[runtime-state] operation=read path={} attempt={attempt} error=locked",
            paths.state_path.display()
        );
        assert!(
            lines.iter().any(|line| line.contains(&expected)),
            "missing {expected}"
        );
    }
}

#[test]
fn unreadable_start_settles_article_window_and_still_hydrates_blacklist() {
    let (_dir, paths) = saved_history();
    let mut blacklist = harvester_core::blacklist::BlacklistState::default();
    for _ in 0..3 {
        blacklist.record_outcome(
            "example.com",
            harvester_engine::FetchOutcomeClass::PermanentBlock,
            None,
            Utc::now(),
        );
    }
    crate::load_blacklist(&paths.blacklist_path)
        .unwrap()
        .writer()
        .unwrap()
        .publish(&blacklist, |_| panic!("unexpected refusal"))
        .unwrap();
    let (runtime, _) = trial(&paths, 0, 0);
    let (state, effects) =
        hydrate_state_from_disk(AppState::new(), &paths, with_runtime(&paths, runtime));
    assert!(state.blacklist().is_blocked("example.com", Utc::now()));
    assert_eq!(
        state.startup_inputs().initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Withheld,
        "history was treated as empty"
    );
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistRuntimeState { .. })));
    assert!(state
        .view()
        .runtime_state_unavailable_message
        .unwrap()
        .starts_with("Saved history could not be read"));
    settle_startup(state);
}

#[test]
fn missing_state_grants_writer_and_first_save_creates_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_owned());
    let (runtime, count) = trial(&paths, 0, usize::MAX);
    assert!(!paths.state_path.exists());
    runtime
        .unwrap()
        .writer
        .publish(
            &harvester_core::PersistenceSnapshot::capture(&AppState::new()),
            |_| {},
        )
        .unwrap();
    assert!(paths.state_path.exists());
    assert_eq!(count, 1, "missing file was read again");
}

#[test]
fn hydrate_empty_output_folder_records_empty_article_window() {
    let dir = tempfile::tempdir().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
    let (state, effects) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    assert_eq!(
        state.startup_inputs().initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Empty
    );
    assert_eq!(
        state.startup_inputs().result_stores,
        harvester_core::StartupInputOutcome::Loaded
    );
    assert!(state.completed_jobs_snapshot().is_empty());
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::LoadArticlesForTriage { .. })));
    let (state, pump_effects, pumped) = pump_pre_triage_refresh(state);
    assert!(!pumped);
    assert!(pump_effects.is_empty());
    settle_startup(state);
}

fn settle_startup(mut state: AppState) {
    for msg in [
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
        Msg::PromptTemplateFilesLoaded,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
        Msg::LlmMetadataLoaded {
            active_versions: [
                PromptId::ArticleTriage,
                PromptId::ArticleSummary,
                PromptId::ArticleSignalCandidate,
            ]
            .into_iter()
            .map(|id| (id, 1))
            .collect(),
            effective_models: [
                PromptId::ArticleTriage,
                PromptId::ArticleSummary,
                PromptId::ArticleSignalCandidate,
            ]
            .into_iter()
            .map(|id| (id, "fixture-model".into()))
            .collect(),
        },
    ] {
        state = update(state, msg).0;
    }
    assert_eq!(
        state.startup_readiness(),
        harvester_core::StartupReadinessStatus::Ready
    );
    assert_eq!(
        state.archive_meter_view().status,
        harvester_core::ArchiveMeterStatus::NotScoredYet
    );
    assert_eq!(state.archive_meter_view().selected_count, 0);
}

#[test]
fn hydrate_state_schedules_llm_metadata_load_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());

    let (_, effects) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());

    assert_eq!(
        effects
            .iter()
            .filter(|effect| matches!(effect, Effect::LoadLlmMetadata))
            .count(),
        1
    );
}
