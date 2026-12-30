//! Recovering missing download dates at startup, and jobs that stay hidden without one.

use super::*;
use std::sync::mpsc;

use harvester_engine::llm::prompt::PromptId;

use crate::EffectRunner;

#[test]
fn hydrate_state_from_disk_reduces_exclusions_before_startup_replies() {
    let dir = tempfile::tempdir().unwrap();
    let paths = missing_dates_fixture(dir.path());
    let overrides: std::collections::HashSet<_> = [harvester_core::OverrideKey {
        signal_key: "saved-exclusion".into(),
        prompt_id: PromptId::ArticleSignalCandidate.to_string(),
        prompt_version: 1,
    }]
    .into_iter()
    .collect();
    crate::signal_candidate_overrides_store::save(
        &paths.signal_candidate_overrides_path,
        &overrides
            .iter()
            .cloned()
            .map(Into::into)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let (state, effects) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    assert_eq!(state.signal_exclusions().excluded(), &overrides);
    let inputs = state.startup_inputs();
    assert_eq!(
        inputs.checkpoint,
        harvester_core::StartupInputOutcome::Pending
    );
    assert_eq!(
        inputs.prompt_metadata,
        harvester_core::StartupInputOutcome::Pending
    );
    assert_eq!(
        inputs.prompt_contexts,
        harvester_core::StartupInputOutcome::Pending
    );
    assert_eq!(
        inputs.initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Pending
    );
    for required in [
        Effect::LoadBriefingCheckpoint,
        Effect::LoadLlmMetadata,
        Effect::LoadPromptContexts,
        Effect::LoadPromptTemplateFiles,
    ] {
        assert!(effects.contains(&required));
    }
    let (state, _, pumped) = pump_pre_triage_refresh(state);
    assert!(pumped);
    assert_eq!(state.signal_exclusions().excluded(), &overrides);
}

fn missing_dates_fixture(output: &std::path::Path) -> RuntimePaths {
    let paths = undated_jobs(output);
    write_dated_article(output);
    paths
}

fn undated_jobs(output: &std::path::Path) -> RuntimePaths {
    let paths = RuntimePaths::with_defaults(output.to_path_buf());
    std::fs::write(&paths.state_path, r#"(completed: [
        (url: "https://example.com/recover#fragment", tokens: Some(12), bytes: Some(240), links: []),
        (url: "https://example.com/no-file", tokens: Some(10), bytes: Some(120), links: [])
    ], pending_intake: ["https://example.com/pending"])"#).unwrap();
    paths
}

fn write_dated_article(output: &std::path::Path) {
    let (_, document) = harvester_engine::build_markdown_document(
        "https://example.com/recover",
        Some("Recovered date"),
        "utf-8",
        "2026-09-20T09:15:00Z",
        "An article with frontmatter and a missing runtime timestamp.",
        &harvester_engine::WhitespaceTokenCounter,
    );
    std::fs::write(output.join("recover.md"), document).unwrap();
}

fn window(state: AppState) -> AppState {
    update(
        state,
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            portfolio: Default::default(),
            since_utc: Some("2026-09-01T00:00:00Z".into()),
        },
    )
    .0
}

#[test]
fn startup_recovers_frontmatter_fetch_time_and_lowers_hidden_count() {
    let dir = tempfile::tempdir().unwrap();
    let paths = undated_jobs(dir.path());
    let before = update(
        AppState::new(),
        Msg::RestoreCompletedJobs(paths.read_runtime().unwrap().snapshot.jobs),
    )
    .0;
    assert_eq!(
        window(before)
            .view()
            .desktop_job_list
            .hidden_without_fetch_time,
        2
    );
    write_dated_article(dir.path());
    let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    let state = window(state);
    assert_eq!(state.view().desktop_job_list.hidden_without_fetch_time, 1);
    assert_eq!(state.view().desktop_job_list.rows.len(), 1);
    assert_eq!(
        state.completed_jobs_snapshot()[0].fetched_utc.as_deref(),
        Some("2026-09-20T09:15:00+00:00")
    );
    assert_eq!(
        harvester_core::PersistenceSnapshot::capture(&state).pending_intake,
        ["https://example.com/pending"]
    );
}

#[test]
fn job_without_article_stays_hidden_survives_restart_and_blocks_redownload() {
    let dir = tempfile::tempdir().unwrap();
    let paths = missing_dates_fixture(dir.path());
    let persistence = paths.read_startup();
    assert!(persistence.runtime.is_ok());
    let writers = persistence.writers();
    let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
    let (tx, _) = mpsc::channel();
    let runner = EffectRunner::new(
        paths.clone(),
        tx,
        Box::new(crate::NoOpPlatformHandler),
        Box::new(crate::PersistenceWorker::new(
            writers,
            paths.state_path.clone(),
        )),
    );
    // Persistence still travels through the reducer-emitted effect and runner.
    let (state, effects) = update(
        state,
        Msg::FetchOutcomeClassified {
            job_id: 2,
            class: harvester_engine::FetchOutcomeClass::Success,
            failure_label: None,
            recorded_at: Utc::now(),
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));
    runner.enqueue(effects);
    drop(runner);
    let (restored, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    let restored = window(restored);
    assert_eq!(
        restored.view().desktop_job_list.hidden_without_fetch_time,
        1
    );
    assert_eq!(restored.view().desktop_job_list.rows.len(), 1);
    assert_eq!(restored.completed_jobs_snapshot().len(), 2);
    let missing = restored
        .completed_jobs_snapshot()
        .into_iter()
        .find(|job| job.url.ends_with("no-file"))
        .unwrap();
    assert!(missing.fetched_utc.is_none());
    assert_eq!(state.completed_jobs_snapshot().len(), 2);
    let (restored, _) = update(
        restored,
        Msg::InputChanged("https://example.com/no-file".into()),
    );
    let (restored, effects) = update(restored, Msg::UrlsSubmitted);
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::EnqueueUrl { .. })));
    assert_eq!(restored.completed_jobs_snapshot().len(), 2);
}

#[test]
fn recovery_persists_once_and_second_start_does_not_rescan_hidden_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let paths = missing_dates_fixture(dir.path());
    let persistence = paths.read_startup();
    assert!(persistence.runtime.is_ok());
    let writers = persistence.writers();
    let (state, effects) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
    let persistence = effects
        .into_iter()
        .filter(|effect| matches!(effect, Effect::PersistRuntimeState { .. }))
        .collect::<Vec<_>>();
    assert_eq!(persistence.len(), 1);
    let (tx, _) = mpsc::channel();
    let runner = EffectRunner::new(
        paths.clone(),
        tx,
        Box::new(crate::NoOpPlatformHandler),
        Box::new(crate::PersistenceWorker::new(
            writers,
            paths.state_path.clone(),
        )),
    );
    runner.enqueue(persistence);
    drop(runner);
    assert!(std::fs::read_to_string(&paths.state_path)
        .unwrap()
        .contains("fetch_time_recovery_done: true"));
    assert_eq!(state.completed_jobs_snapshot().len(), 2);
    // If another scan runs it would now find this previously unrecoverable date.
    std::fs::write(
        dir.path().join("late.md"),
        "---\nurl: https://example.com/no-file\nfetched_utc: 2026-09-20T09:15:00Z\n---\nBody",
    )
    .unwrap();
    let (restored, effects) =
        hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));
    assert_eq!(restored.completed_jobs_snapshot().len(), 2);
    assert!(restored
        .completed_jobs_snapshot()
        .iter()
        .find(|job| job.url.ends_with("no-file"))
        .unwrap()
        .fetched_utc
        .is_none());
    assert_eq!(
        window(restored)
            .view()
            .desktop_job_list
            .hidden_without_fetch_time,
        1
    );
}
