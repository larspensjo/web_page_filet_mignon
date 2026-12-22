use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use harvester_core::{AppState, Effect, JobResultKind, Msg, PersistenceSnapshot};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::OPENAI_MODEL_GPT_4O_MINI;
use harvester_engine::llm::{LlmCompletionError, LlmEvent};
use harvester_engine::{FailureKind, Stage};
use tempfile::tempdir;

use crate::effect_helpers::map_llm_event;
use crate::{persistence::loaded, NoOpRuntimePersistenceSink, PersistenceWorker, RuntimePaths};

use super::{is_actionable_job_failure, EffectRunner, NoOpPlatformHandler};

fn make_test_runtime_paths(base: &Path) -> RuntimePaths {
    RuntimePaths {
        output_dir: base.to_path_buf(),
        contexts_dir: base.join("contexts"),
        prompts_dir: base.join("prompts"),
        sources_path: base.join("sources.ron"),
        seen_set_path: base.join("seen_set.ron"),
        summary_cache_path: base.join("summary_cache.ron"),
        triage_cache_path: base.join("triage_cache.ron"),
        signal_candidate_cache_path: base.join(".signal_candidate_cache.ron"),
        signal_candidate_overrides_path: base.join(".signal_candidate_overrides.ron"),
        state_path: base.join("state.json"),
        briefing_checkpoint_path: base.join(".briefing_checkpoint.ron"),
        brave_seen_set_path: base.join(".brave_seen_set.ron"),
        brave_metadata_path: base.join(".brave_metadata.ron"),
        brave_search_log_path: base.join(".brave_search_log.ron"),
        blacklist_path: base.join(".domain_blacklist.ron"),
    }
}

fn runner_with_receiver(base: &Path) -> (EffectRunner, mpsc::Receiver<Msg>) {
    let (tx, rx) = mpsc::channel();
    let paths = make_test_runtime_paths(base);
    let platform_handler = Box::new(NoOpPlatformHandler);
    let persistence_sink = Box::new(PersistenceWorker::new(
        paths.read_startup().writers(),
        paths.state_path.clone(),
    ));
    (
        EffectRunner::new(paths, tx, platform_handler, persistence_sink),
        rx,
    )
}

#[test]
fn poll_reports_source_list_problem_before_poll_started() {
    for truncated in [false, true] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sources.ron");
        if truncated {
            fs::write(&path, "(sources: [").unwrap();
        }
        let (runner, rx) = runner_with_receiver(dir.path());
        runner.enqueue(vec![Effect::PollAllSources]);

        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let Msg::SourceRegistryProblem {
            path: reported_path,
            problem,
        } = first
        else {
            panic!("expected source registry problem before poll start, got {first:?}");
        };
        assert_eq!(reported_path, path);
        if truncated {
            assert!(
                matches!(problem, harvester_core::SourceRegistryProblem::Unreadable { error } if error.starts_with("parse error:"))
            );
        } else {
            assert_eq!(problem, harvester_core::SourceRegistryProblem::Missing);
        }
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Msg::PollStarted { total: 0 }
        ));
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Msg::AllSourcesPollEnded
        ));
    }
}

#[test]
fn keyless_and_keyed_default_model_maps_match() {
    use crate::host_bootstrap::{effective_model_map, llm_config_with_provider, HostLlmDefaults};
    use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind};
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let (runner, _) = runner_with_receiver(dir.path());
    let defaults = HostLlmDefaults {
        default_model: ModelId::new(ProviderKind::OpenAi, "host-fallback"),
        session_id_prefix: "test-",
    };
    let provider = Arc::new(MockLlmProvider::new());
    let (config, _) = llm_config_with_provider(
        &make_test_runtime_paths(dir.path()),
        3,
        &defaults,
        provider.clone(),
    );
    assert_eq!(runner.llm_metadata_models, effective_model_map(&config));
    assert!(provider.recorded_requests().is_empty());
}

#[test]
fn consecutive_completions_are_forwarded_even_when_the_worker_disconnects() {
    let (events, receiver) = mpsc::channel();
    let (messages, rx) = mpsc::channel();
    for request_id in [1, 2] {
        events
            .send(LlmEvent::Completed {
                request_id,
                result: Err(LlmCompletionError::InputTooLarge { size: 2, limit: 1 }),
            })
            .unwrap();
    }
    drop(events);
    super::forward_llm_events(
        &std::sync::Mutex::new(receiver),
        &messages,
        &Default::default(),
        &Default::default(),
    );
    for expected in [1, 2] {
        assert!(
            matches!(rx.try_recv(), Ok(Msg::LlmCompleted { request_id, .. }) if request_id == expected)
        );
    }
}

#[test]
fn usage_reaches_the_host_before_the_completion_can_settle_the_run() {
    use crate::host_bootstrap::{build_effect_runner_with_provider, HostLlmDefaults};
    use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind, DEFAULT_TRIAGE_MODEL};
    let dir = tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let provider = std::sync::Arc::new(MockLlmProvider::new());
    provider.queue_json_success(r#"{"category":"news","priority":3,"tags":[],"rationale":"ok"}"#);
    let (runner, _) = build_effect_runner_with_provider(
        &make_test_runtime_paths(dir.path()),
        tx,
        1,
        &HostLlmDefaults {
            default_model: ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL),
            session_id_prefix: "test-",
        },
        provider,
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
        None,
    );
    runner.enqueue(vec![Effect::RequestLlmCompletion {
        request_id: 1,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: None,
        input_content: "fixture".into(),
        context: vec![],
        extra_template_vars: vec![],
    }]);
    let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(next(), Msg::LlmQuotaUsageUpdated { usage, .. } if usage.calls == 1));
    assert!(matches!(next(), Msg::LlmCompleted { request_id: 1, .. }));
}

#[test]
fn rejected_model_effect_returns_a_terminal_completion() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    runner.llm_max_input_bytes = Some(10);
    for prompt_id in [
        PromptId::ArticleTriage,
        PromptId::ArticleSummary,
        PromptId::ArticleSignalCandidate,
    ] {
        runner.enqueue(vec![Effect::RequestLlmCompletion {
            request_id: 42,
            prompt_id,
            prompt_version: None,
            input_content: "too much input for this request".into(),
            context: vec![],
            extra_template_vars: vec![],
        }]);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            Msg::LlmCompleted { request_id: 42, result: harvester_core::LlmResultKind::Failed { reason }, .. }
                if reason.contains("input too large")));
    }
}

#[test]
fn completed_download_stores_links_and_restored_selection_loads_and_opens_them() {
    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let url = "https://example.com/article";
    let (state, _) = harvester_core::update(AppState::new(), Msg::InputChanged(url.into()));
    let (state, _) = harvester_core::update(state, Msg::UrlsSubmitted);
    let links = vec![harvester_engine::ExtractedLink {
        url: "https://example.com/resource".into(),
        text: Some("Resource".into()),
        kind: harvester_engine::LinkKind::Hyperlink,
    }];
    let (_, effects) = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: JobResultKind::Success,
            extracted_links: links.clone(),
            final_url: None,
            fetched_utc: None,
        },
    );
    assert!(
        matches!(&effects[0], Effect::StoreArticleLinks { links: stored, .. } if stored == &links)
    );
    runner.enqueue(effects);
    drop(runner);
    let snapshots = loaded(&temp.path().join("state.json")).snapshot.jobs;
    assert_eq!(snapshots.len(), 1);
    assert!(snapshots[0].links.is_empty());
    assert_eq!(crate::load_article_links(temp.path(), url), links);
    let (restored, _) =
        harvester_core::update(AppState::new(), Msg::RestoreCompletedJobs(snapshots));
    let (restored, effects) = harvester_core::update(restored, Msg::JobSelected { job_id: 1 });
    assert_eq!(
        effects,
        [
            Effect::LoadArticleLinks {
                job_id: 1,
                url: url.into()
            },
            Effect::PersistRuntimeState {
                snapshot: harvester_core::PersistenceSnapshot::capture(&restored)
            }
        ]
    );
    let (runner, rx2) = runner_with_receiver(temp.path());
    runner.enqueue(effects);
    let reply = rx2.recv_timeout(Duration::from_secs(5)).unwrap();
    let (restored, effects) = harvester_core::update(restored, reply);
    assert!(effects.is_empty());
    assert_eq!(
        restored.view().desktop_job_list.selected_job.unwrap().links[0].label,
        "Resource"
    );
    let (_, effects) = harvester_core::update(
        restored,
        Msg::ExtractedLinkOpenRequested {
            job_id: 1,
            link_index: 0,
        },
    );
    assert_eq!(
        effects,
        [Effect::OpenUrlInBrowser {
            url: links[0].url.clone()
        }]
    );
    drop(rx);
}

#[test]
fn persistence_recovery_notice_returns_through_reducer_message() {
    let dir = tempdir().unwrap();
    // A retry can still report a dated backup through the worker. A corrupt
    // file discovered at startup is reported by hydration itself.
    fs::write(dir.path().join("state.json"), "(completed:[])").unwrap();
    fs::write(
        dir.path().join(".harvester_state.pre-slim.ron"),
        "owner backup",
    )
    .unwrap();
    // Block cleanup before backup creation. A later fault would reuse the
    // startup backup and correctly send no second notice through the worker.
    let blocker = dir
        .path()
        .join(".harvester_state.pre-slim-partial-blocked.ron");
    fs::create_dir(&blocker).unwrap();
    let (runner, rx) = runner_with_receiver(dir.path());
    fs::remove_dir(blocker).unwrap();
    let (state, effects) = harvester_core::update(AppState::new(), Msg::FetchTimeRecoveryCompleted);
    runner.enqueue(effects);
    drop(runner);
    let notice = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        matches!(&notice, Msg::RuntimeStateNotice { message } if message.contains(".harvester_state.pre-slim-"))
    );
    let (state, effects) = harvester_core::update(state, notice);
    assert!(effects.is_empty());
    assert!(state
        .view()
        .checkpoint_status_message
        .unwrap()
        .contains("runtime saving continues"));
}

#[test]
fn empty_link_effect_creates_no_files() {
    let dir = tempdir().unwrap();
    let (runner, _) = runner_with_receiver(dir.path());
    runner.enqueue(vec![Effect::StoreArticleLinks {
        url: "https://example.com/empty".into(),
        links: vec![],
    }]);
    drop(runner);
    assert!(!dir.path().join(".article_links").exists());
}

fn receive_delta(rx: &mpsc::Receiver<Msg>) -> harvester_engine::TriageArticleDelta {
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::TriageArticlesLoadProgress { .. } => {}
            Msg::SavedArticlesLoaded { .. } => {}
            Msg::TriageArticlesLoaded { delta, .. } => return delta,
            other => panic!("unexpected load response: {other:?}"),
        }
    }
}

#[test]
fn incremental_load_prepares_only_arrivals_then_rebudgets_all_held_articles() {
    let temp = tempdir().unwrap();
    write_markdown(temp.path(), "a.md", "https://example.com/a");
    let a_path = temp.path().join("a.md");
    fs::write(
        &a_path,
        format!(
            "{}\n{}",
            fs::read_to_string(&a_path).unwrap(),
            "long content ".repeat(2000)
        ),
    )
    .unwrap();
    let (mut runner, rx) = runner_with_receiver(temp.path());
    runner.llm_max_input_bytes = Some(10_000);
    let urls = [
        "https://example.com/a".to_string(),
        "https://example.com/b".to_string(),
    ];
    let load = |id, held| Effect::LoadArticlesForTriage {
        membership: Default::default(),
        request_id: id,
        ordered_entries: urls
            .iter()
            .cloned()
            .map(harvester_engine::TriageLoadEntry::Url)
            .collect(),
        since_utc: None,
        held,
    };
    runner.enqueue(vec![load(1, vec![])]);
    let first = receive_delta(&rx);
    let held = |delta: &harvester_engine::TriageArticleDelta| {
        delta
            .members
            .iter()
            .map(|a| harvester_engine::HeldArticle {
                url: a.url.clone(),
                content_hash: a.content_hash.clone(),
                preparation_budget: delta.preparation_budget,
            })
            .collect()
    };
    write_markdown(temp.path(), "b.md", "https://example.com/b");
    let b_path = temp.path().join("b.md");
    fs::write(
        &b_path,
        format!(
            "{}\n{}",
            fs::read_to_string(&b_path).unwrap(),
            "long content ".repeat(2000)
        ),
    )
    .unwrap();
    runner.enqueue(vec![load(2, held(&first))]);
    let second = receive_delta(&rx);
    assert_eq!(second.members.len(), 2);
    assert_eq!(second.articles.len(), 1);
    assert_eq!(second.articles[0].url, urls[1]);
    {
        let mut registry = runner.prompt_registry.write().unwrap();
        let mut template = harvester_engine::llm::prompt::PromptTemplateOwned::from(
            registry.active(PromptId::ArticleSummary).unwrap(),
        );
        template
            .system_template
            .push_str(&" extra instructions".repeat(50));
        registry.register_overlay(template);
    }
    runner.enqueue(vec![load(3, held(&second))]);
    let third = receive_delta(&rx);
    assert!(third.preparation_budget < second.preparation_budget);
    assert_eq!(third.members, second.members);
    assert_eq!(third.articles.len(), 2);
    assert!(third.articles[0].prepared_text.len() < first.articles[0].prepared_text.len());
    assert!(third
        .articles
        .iter()
        .all(|a| a.prepared_text.len() <= third.preparation_budget));
    for a in &third.articles {
        assert_eq!(
            a.content_hash,
            second
                .members
                .iter()
                .find(|m| m.url == a.url)
                .unwrap()
                .content_hash
        );
    }
    runner.enqueue(vec![Effect::ResetCorpusScanIndex]);
    assert!(runner
        .corpus_scan_reset_requested
        .load(std::sync::atomic::Ordering::Acquire));
    runner.enqueue(vec![load(4, held(&third))]);
    let fourth = receive_delta(&rx);
    assert_eq!(fourth.members, third.members);
    assert!(!runner
        .corpus_scan_reset_requested
        .load(std::sync::atomic::Ordering::Acquire));
}

#[test]
fn runtime_persistence_effect_is_flushed_when_the_runner_shuts_down() {
    let temp = tempdir().expect("tempdir");
    let paths = make_test_runtime_paths(temp.path());
    let state_path = paths.state_path.clone();
    let (tx, _rx) = mpsc::channel();
    let persistence_sink = Box::new(PersistenceWorker::new(
        paths.read_startup().writers(),
        paths.state_path.clone(),
    ));
    let runner = EffectRunner::new(paths, tx, Box::new(NoOpPlatformHandler), persistence_sink);
    let (state, _) = harvester_core::update(
        AppState::default(),
        Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
            url: "https://example.com/persisted".to_string(),
            tokens: Some(1),
            bytes: Some(2),
            links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        }]),
    );

    runner.enqueue(vec![Effect::PersistRuntimeState {
        snapshot: PersistenceSnapshot::capture(&state),
    }]);
    drop(runner);

    assert_eq!(
        loaded(&state_path).snapshot.jobs[0].url,
        "https://example.com/persisted"
    );
}

#[test]
fn runner_without_persistence_does_not_write_runtime_state() {
    let temp = tempdir().expect("tempdir");
    let paths = make_test_runtime_paths(temp.path());
    let state_path = paths.state_path.clone();
    let blacklist_path = paths.blacklist_path.clone();
    let (tx, _rx) = mpsc::channel();
    let runner = EffectRunner::new(
        paths,
        tx,
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let (_, effects) = harvester_core::update(
        AppState::default(),
        Msg::JobDone {
            job_id: 1,
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));

    runner.enqueue(effects);
    drop(runner);

    assert!(!state_path.exists());
    assert!(!blacklist_path.exists());
}

fn write_prompt_context(dir: &Path, filename: &str, prompt_id: PromptId) {
    fs::create_dir_all(dir).expect("create contexts dir");
    fs::write(
        dir.join(filename),
        format!(
            "[meta]\nprompt_id = \"{}\"\nschema_version = 1\nversion = 1\nupdated = \"2026-04-24\"\n\n[variables]\npolicy = \"test policy\"\n",
            prompt_id
        ),
    )
    .expect("write context");
}

fn write_markdown(dir: &Path, filename: &str, url: &str) {
    use harvester_engine::{build_markdown_document, WhitespaceTokenCounter};
    let counter = WhitespaceTokenCounter;
    let (_, markdown) = build_markdown_document(
        url,
        Some("Title"),
        "utf-8",
        "2026-02-14T00:00:00Z",
        "body",
        &counter,
    );
    fs::write(dir.join(filename), markdown).expect("write markdown");
}

fn write_markdown_with_fetched_utc(dir: &Path, filename: &str, url: &str, fetched_utc: &str) {
    use harvester_engine::{build_markdown_document, WhitespaceTokenCounter};
    let counter = WhitespaceTokenCounter;
    let (_, markdown) =
        build_markdown_document(url, Some("Title"), "utf-8", fetched_utc, "body", &counter);
    fs::write(dir.join(filename), markdown).expect("write markdown");
}

#[test]
fn load_prompt_contexts_fails_when_required_triage_context_is_missing() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).expect("create contexts dir");
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );

    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadPromptContexts]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected contexts loaded msg");
    match msg {
        Msg::PromptContextsLoaded { contexts } => {
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {:?}", other),
    }

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected context load failed msg");

    match msg {
        Msg::PromptContextsLoadFailed { reason } => {
            assert!(reason.contains("required ArticleTriage context file missing"));
            assert!(reason.contains("article_triage.toml"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn standalone_summary_configuration_accepts_missing_triage_context() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).unwrap();
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );
    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadProcessingConfiguration {
        request_id: 44,
        require_triage_context: false,
    }]);
    match rx.recv_timeout(Duration::from_secs(1)).unwrap() {
        Msg::ProcessingConfigurationLoaded {
            request_id,
            contexts,
            ..
        } => {
            assert_eq!(request_id, 44);
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn load_prompt_contexts_fails_when_required_triage_context_is_invalid() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).expect("create contexts dir");
    fs::write(contexts_dir.join("article_triage.toml"), "bad toml").expect("write invalid file");
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );

    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadPromptContexts]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected contexts loaded msg");
    match msg {
        Msg::PromptContextsLoaded { contexts } => {
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {:?}", other),
    }

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected context load failed msg");

    match msg {
        Msg::PromptContextsLoadFailed { reason } => {
            assert!(reason.contains("required ArticleTriage context failed to load"));
            assert!(reason.contains("article_triage.toml"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn enqueue_url_effect_is_rejected_by_url_policy() {
    let temp = tempdir().expect("tempdir");
    let (runner, rx) = runner_with_receiver(temp.path());
    let job_id = 42;
    runner.enqueue(vec![Effect::EnqueueUrl {
        job_id,
        url: "file:///etc/passwd".to_string(),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected job done msg");

    match msg {
        Msg::JobDone {
            job_id: received,
            result: JobResultKind::Failed { reason },
            ..
        } => {
            assert_eq!(received, job_id);
            assert!(reason.contains("url policy"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn checkpoint_load_reports_io_error_instead_of_empty_checkpoint() {
    let temp = tempdir().expect("tempdir");
    let checkpoint = temp.path().join(".briefing_checkpoint.ron");
    fs::create_dir(&checkpoint).expect("make checkpoint unreadable as a file");
    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadBriefingCheckpoint]);
    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("checkpoint load reply");
    assert!(matches!(msg, Msg::BriefingCheckpointLoadFailed { reason }
        if reason.contains(&*checkpoint.to_string_lossy())));
    assert!(checkpoint.is_dir());
    assert!(fs::read_dir(temp.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".briefing_checkpoint.unreadable-")
    }));
}

#[test]
fn save_briefing_checkpoint_dispatches_success_ack() {
    let temp = tempdir().expect("tempdir");
    let (runner, rx) = runner_with_receiver(temp.path());
    let since_utc = chrono::DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    runner.enqueue(vec![Effect::SaveBriefingCheckpoint {
        save_id: 7,
        since_utc: Some(since_utc),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected checkpoint saved msg");

    match msg {
        Msg::BriefingCheckpointSaveSucceeded {
            write_sequence: _,
            save_id,
        } => {
            assert_eq!(save_id, 7);
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn recovered_checkpoint_acknowledgement_names_the_kept_copy() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(".briefing_checkpoint.ron");
    let damaged = b"(since_utc: None, portfolio: {";
    fs::write(&path, damaged).unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let (state, effects) = harvester_core::update(
        AppState::new(),
        Msg::BriefingCheckpointSet(Some("2026-03-22T00:00:00Z".into())),
    );
    runner.enqueue(effects);
    let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let (state, _) = harvester_core::update(state, reply);
    let aside = fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".briefing_checkpoint.unreadable-")
        })
        .expect("desktop recovery kept the damaged bytes");
    assert_eq!(fs::read(&aside).unwrap(), damaged);
    assert!(
        state
            .view()
            .checkpoint_status_message
            .is_some_and(|notice| notice.contains(&*aside.file_name().unwrap().to_string_lossy())),
        "desktop recovery acknowledgement did not name the kept copy"
    );
}

#[test]
fn save_briefing_checkpoint_dispatches_failure_ack() {
    let temp = tempdir().expect("tempdir");
    fs::create_dir_all(temp.path().join(".briefing_checkpoint.ron"))
        .expect("create conflicting checkpoint directory");
    let (runner, rx) = runner_with_receiver(temp.path());
    let since_utc = chrono::DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    runner.enqueue(vec![Effect::SaveBriefingCheckpoint {
        save_id: 9,
        since_utc: Some(since_utc),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected checkpoint save failed msg");

    match msg {
        Msg::BriefingCheckpointSaveFailed {
            write_sequence: _,
            save_id,
            reason,
        } => {
            assert_eq!(save_id, 9);
            assert!(!reason.is_empty());
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn load_articles_for_triage_respects_since_utc_filter() {
    let temp = tempdir().expect("tempdir");
    write_markdown_with_fetched_utc(
        temp.path(),
        "old.md",
        "https://example.com/old",
        "2026-03-20T00:00:00Z",
    );
    write_markdown_with_fetched_utc(
        temp.path(),
        "new.md",
        "https://example.com/new",
        "2026-03-22T00:00:00Z",
    );
    let (runner, rx) = runner_with_receiver(temp.path());
    let since = chrono::DateTime::parse_from_rfc3339("2026-03-21T18:17:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    runner.enqueue(vec![Effect::LoadArticlesForTriage {
        membership: Default::default(),
        held: Vec::new(),
        request_id: 1,
        ordered_entries: ["https://example.com/old", "https://example.com/new"]
            .map(|url| harvester_engine::TriageLoadEntry::Url(url.into()))
            .into(),
        since_utc: Some(since),
    }]);

    let mut saw_progress = false;
    loop {
        let msg = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected triage load message");
        match msg {
            Msg::TriageArticlesLoadProgress {
                request_id,
                files_scanned,
                files_total,
                ..
            } => {
                assert_eq!(request_id, 1);
                assert_eq!(files_total, 2);
                assert!(files_scanned >= 1);
                saw_progress = true;
            }
            Msg::SavedArticlesLoaded {
                request_id,
                articles,
            } => {
                assert_eq!(request_id, 1);
                assert_eq!(
                    articles.len(),
                    2,
                    "display metadata also includes pre-checkpoint articles"
                );
                assert!(articles
                    .iter()
                    .all(|article| !article.content_hash.is_empty()));
            }
            Msg::TriageArticlesLoaded { request_id, delta } => {
                assert_eq!(request_id, 1);
                assert_eq!(delta.articles.len(), 1);
                assert_eq!(delta.articles[0].url, "https://example.com/new");
                assert!(
                    saw_progress,
                    "triage loads should emit progress before completion"
                );
                break;
            }
            other => panic!("unexpected message: {:?}", other),
        }
    }
}

// --- map_llm_event failure metadata propagation tests ---

fn make_failure_metadata() -> harvester_engine::llm::run_metadata::LlmFailureMetadata {
    use harvester_engine::llm::run_metadata::LlmFailureMetadata;
    LlmFailureMetadata {
        rate_limit_retries: 0,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: 1,
        resolved_model: Some(OPENAI_MODEL_GPT_4O_MINI.to_string()),
        input_bytes: 100,
        wall_ms: Some(200),
        timestamp_utc: "2026-02-15T00:00:00Z".to_string(),
    }
}

#[test]
fn map_llm_event_validation_failed_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::ValidationFailed {
            reason: "bad json".to_string(),
            raw_response: "{}".to_string(),
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "ValidationFailed with metadata should propagate it"
        );
        assert!(!metadata.unwrap().parse_ok);
    } else {
        panic!("expected LlmCompleted");
    }
}

#[test]
fn map_llm_event_quota_exhausted_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::QuotaExhausted {
            description: "rate limited".to_string(),
            origin: harvester_engine::llm::QuotaOrigin::SessionBudget,
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "QuotaExhausted with metadata should propagate it"
        );
    } else {
        panic!("expected LlmCompleted");
    }
}

#[test]
fn map_llm_event_persistence_failed_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::PersistenceFailed {
            detail: "disk full".to_string(),
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "PersistenceFailed with metadata should propagate it"
        );
    } else {
        panic!("expected LlmCompleted");
    }
}

/// Verifies the boundary contract: the effect runner always emits
/// `FetchOutcomeClassified` before `JobDone` for the same `job_id`.
#[tokio::test]
async fn job_completed_emits_fetch_outcome_classified_before_job_done() {
    use std::time::Instant;

    use harvester_engine::{EngineConfig, UrlPolicy};
    use wiremock::matchers::method as http_method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(http_method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            b"<html><body>test</body></html>",
            "text/html; charset=utf-8",
        ))
        .mount(&server)
        .await;
    let url = format!("{}/test", server.uri());

    tokio::task::spawn_blocking(move || {
        let temp = tempdir().expect("tempdir");
        let (tx, rx) = mpsc::channel();
        let paths = make_test_runtime_paths(temp.path());

        let mut config = EngineConfig::default_with_output(temp.path().to_path_buf());
        config.url_policy = UrlPolicy {
            block_private_ips: false,
            ..Default::default()
        };

        let runner = EffectRunner::with_engine_config(
            paths,
            tx,
            config,
            Box::new(NoOpPlatformHandler),
            Box::new(NoOpRuntimePersistenceSink),
        );
        runner.enqueue(vec![Effect::EnqueueUrl { job_id: 1, url }]);

        let mut msgs = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(msg) => {
                    let done = matches!(msg, Msg::JobDone { .. });
                    msgs.push(msg);
                    if done {
                        break;
                    }
                }
                Err(_) if Instant::now() >= deadline => {
                    panic!("timed out waiting for JobDone");
                }
                Err(_) => {}
            }
        }

        let classified_idx = msgs
            .iter()
            .position(|m| matches!(m, Msg::FetchOutcomeClassified { job_id: 1, .. }));
        let done_idx = msgs
            .iter()
            .position(|m| matches!(m, Msg::JobDone { job_id: 1, .. }));
        assert!(
            classified_idx.is_some(),
            "FetchOutcomeClassified not received"
        );
        assert!(done_idx.is_some(), "JobDone not received");
        assert!(
            classified_idx.unwrap() < done_idx.unwrap(),
            "FetchOutcomeClassified must precede JobDone in the message stream"
        );
    })
    .await
    .expect("spawn_blocking panicked");
}

#[test]
fn job_failure_warning_classification_keeps_expected_fetch_failures_in_info() {
    assert!(!is_actionable_job_failure(&FailureKind::HttpStatus(403)));
    assert!(!is_actionable_job_failure(&FailureKind::Timeout));
    assert!(!is_actionable_job_failure(&FailureKind::BlockedContent {
        description: "consent interstitial".to_string(),
    }));

    assert!(is_actionable_job_failure(&FailureKind::InvalidUrl));
    assert!(is_actionable_job_failure(
        &FailureKind::UrlPolicyViolation {
            description: "blocked host".to_string(),
        }
    ));
    assert!(is_actionable_job_failure(&FailureKind::ProcessingTimeout {
        stage: Stage::Converting,
    }));
}

#[test]
fn map_llm_event_usage_updated_dispatches_quota_usage() {
    let budget_exceeded = Some(harvester_engine::llm::RunBudgetExceeded::Cost);
    let event = LlmEvent::UsageUpdated {
        reset_generation: 3,
        budget_exceeded,
        usage: harvester_engine::llm::LlmUsageTotals {
            calls: 37,
            input_tokens: 100,
            output_tokens: 50,
            cost_microdollars: 25,
        },
    };

    let msg = map_llm_event(event);

    assert_eq!(
        msg,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 3,
            budget_exceeded,
            usage: harvester_core::LlmQuotaUsage {
                calls: 37,
                input_tokens: 100,
                output_tokens: 50,
                cost_microdollars: 25,
            }
        }
    );
}

#[test]
fn archive_requested_writes_archive_markdown_for_selected_urls() {
    let temp = tempdir().expect("tempdir");
    let output = temp.path();
    let md_a = "---\nurl: \"https://example.com/a\"\ntitle: \"A\"\ntoken_count: 1\nfetched_utc: \"2026-02-10T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nA body\n";
    let md_b = "---\nurl: \"https://example.com/b\"\ntitle: \"B\"\ntoken_count: 2\nfetched_utc: \"2026-02-11T00:00:00Z\"\nencoding: \"UTF-8\"\n---\n\nB body\n";
    fs::write(output.join("a.md"), md_a).expect("write a");
    fs::write(output.join("b.md"), md_b).expect("write b");

    let (runner, rx) = runner_with_receiver(output);
    runner.enqueue(vec![Effect::ArchiveRequested {
        request_id: 7,
        basename: "archive.md".to_string(),
        external: None,
        ordered_urls: vec!["https://example.com/b".to_string()],
        window: harvester_engine::ArchiveWindow::from_submission(
            None,
            "2026-02-12T00:00:00Z".parse().unwrap(),
        ),
        requested_checkpoint: None,
        use_summaries: false,
        summaries: HashMap::new(),
        annotations: HashMap::new(),
        priority_snapshot: HashMap::new(),
        folds: [(
            harvester_engine::archive_url_key("https://example.com/b"),
            vec![harvester_engine::ArchiveFoldedArticle {
                url: "https://example.com/a".into(),
                reason: harvester_engine::ArchiveFoldReason::SameEvent,
                signal_key: None,
            }],
        )]
        .into_iter()
        .collect(),
    }]);

    let mut progress = Vec::new();
    let msg = loop {
        let msg = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected archive export completed message");
        match msg {
            Msg::ArchiveExportProgress {
                request_id,
                files_checked,
                files_total,
            } => {
                assert_eq!(request_id, 7);
                assert_eq!(files_total, 2);
                progress.push(files_checked);
            }
            other => break other,
        }
    };
    assert_eq!(progress.first(), Some(&0));
    assert_eq!(progress.last(), Some(&2));
    let archive_path = match msg {
        Msg::ArchiveExportCompleted {
            request_id,
            path,
            doc_count,
            requested_checkpoint,
        } => {
            assert_eq!(request_id, 7);
            assert_eq!(doc_count, 1);
            assert_eq!(requested_checkpoint, None);
            path
        }
        other => panic!("unexpected message: {:?}", other),
    };
    assert_eq!(
        archive_path.file_name().and_then(|n| n.to_str()),
        Some("archive.md")
    );
    let archive = fs::read_to_string(&archive_path).expect("read archive");
    assert!(archive.starts_with("===== DOC START ====="));
    assert!(archive.contains("https://example.com/b"));
    assert!(archive.contains("B body"));
    assert!(archive.contains(
        r#"folded: [{"reason":"same_event","url":"https://example.com/a","title":"A"}]"#
    ));
    assert_eq!(archive.matches("===== DOC START =====").count(), 1);
    assert!(!archive.contains("A body"));
}

#[test]
fn unticked_desktop_archive_export_records_until_without_saving_a_checkpoint() {
    use harvester_core::{update, AppState};

    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let (state, _) = update(AppState::new(), Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: false,
            submitted_at: "2026-03-22T00:00:00.1Z".parse().unwrap(),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::SaveBriefingCheckpoint { .. })));
    runner.enqueue(effects);
    let completed = loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            msg @ Msg::ArchiveExportCompleted {
                requested_checkpoint: None,
                ..
            } => break msg,
            Msg::ArchiveExportProgress { .. } => {}
            other => panic!("unexpected archive export message: {other:?}"),
        }
    };
    let (_, effects) = update(state, completed);
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::SaveBriefingCheckpoint { .. })));
    let archive = fs::read_to_string(temp.path().join("archive.md")).unwrap();
    assert!(archive.contains("\nwindow_until_utc: 2026-03-22T00:00:01Z\ndoc | line |"));
    assert!(!archive.contains("\nwindow_since_utc: "));
}

#[test]
fn archive_requested_uses_read_hints_from_the_triage_load() {
    const FIXTURE_DIR: &str = "HARVESTER_ARCHIVE_HINTS_TEST_DIR";
    let Some(output) = std::env::var_os(FIXTURE_DIR).map(std::path::PathBuf::from) else {
        // Isolate the process-wide logger from the other tests' loggers.
        let temp = tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(FIXTURE_DIR, temp.path())
            .current_dir(temp.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "archive fixture test failed:\n{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let log = fs::read_to_string(temp.path().join("engine.log")).unwrap();
        assert!(
            log.lines().any(|line| {
                line.contains("[archive-export] hints=2 hints_wait_ms=")
                    && line.contains("files_read=1 files_skipped=1 request_id=2 ")
            }),
            "expected the export to skip the old article:\n{log}"
        );
        return;
    };

    engine_logging::initialize_file_only_at(output.join("engine.log"));
    let new_url = "https://example.com/new";
    write_markdown_with_fetched_utc(
        &output,
        "old.md",
        "https://example.com/old",
        "2026-03-20T00:00:00Z",
    );
    write_markdown_with_fetched_utc(&output, "new.md", new_url, "2026-03-22T00:00:00Z");
    let since = "2026-03-21T00:00:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap();
    let (runner, rx) = runner_with_receiver(&output);
    runner.enqueue(vec![Effect::LoadArticlesForTriage {
        membership: Default::default(),
        request_id: 1,
        ordered_entries: vec![harvester_engine::TriageLoadEntry::Url(new_url.into())],
        since_utc: Some(since),
        held: Vec::new(),
    }]);
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::TriageArticlesLoaded { request_id: 1, .. } => break,
            Msg::TriageArticlesLoadProgress { .. } | Msg::SavedArticlesLoaded { .. } => {}
            other => panic!("unexpected triage load message: {other:?}"),
        }
    }

    runner.enqueue(vec![Effect::ArchiveRequested {
        request_id: 2,
        basename: "archive.md".into(),
        external: None,
        ordered_urls: vec![new_url.into()],
        window: harvester_engine::ArchiveWindow::from_submission(
            Some(since),
            "2026-03-23T00:00:00Z".parse().unwrap(),
        ),
        requested_checkpoint: None,
        use_summaries: false,
        summaries: HashMap::new(),
        annotations: HashMap::new(),
        priority_snapshot: HashMap::new(),
        folds: Default::default(),
    }]);
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::ArchiveExportCompleted {
                request_id: 2,
                doc_count: 1,
                ..
            } => break,
            Msg::ArchiveExportProgress { .. } => {}
            other => panic!("unexpected archive export message: {other:?}"),
        }
    }
}

#[tokio::test]
async fn run_timeline_observes_real_poll_engine_handoff_and_terminal_without_new_effects() {
    use harvester_core::{update, AiAvailability, AiUnavailableReason, PipelineRunScope};
    use harvester_engine::{
        EngineConfig, SourceConfig, SourceId, SourceRegistry, SourceType, UrlPolicy,
    };
    use std::time::Instant;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/article"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(format!("<html><head><title>Boundary timing</title></head><body><article><p>{}</p></article></body></html>", "Detailed news report with meaningful article content. ".repeat(60)), "text/html; charset=utf-8"))
        .expect(1).mount(&server).await;
    let dir = tempdir().unwrap();
    let paths = make_test_runtime_paths(dir.path());
    let registry = SourceRegistry {
        sources: vec![SourceConfig {
            id: SourceId::new("timing-fixture").unwrap(),
            source_type: SourceType::CuratedList {
                urls: vec![format!("{}/article", server.uri())],
            },
            enabled: true,
            max_urls_per_poll: None,
            description: String::new(),
        }],
    };
    fs::write(&paths.sources_path, ron::to_string(&registry).unwrap()).unwrap();
    let mut config = EngineConfig::default_with_output(paths.output_dir.clone());
    config.url_policy = UrlPolicy {
        block_private_ips: false,
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    let runner = EffectRunner::with_engine_config(
        paths,
        tx,
        config,
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let state = update(
        AppState::new(),
        Msg::AiAvailabilityDetected {
            availability: AiAvailability::Unavailable {
                reason: AiUnavailableReason::MissingApiKey,
            },
        },
    )
    .0;
    let (mut state, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
        },
    );
    let run_id = state.run_progress().unwrap().run_id();
    // A diagnostics panic must not interrupt poll, enqueue, or JobDone forwarding.
    let timeline = std::sync::Arc::clone(&runner.timeline);
    assert!(std::thread::spawn(move || {
        let _guard = timeline.lock().unwrap();
        panic!("poison diagnostics for regression coverage");
    })
    .join()
    .is_err());
    let mut host_observer = runner.reducer_observer("batch");
    host_observer("PipelineRunRequested", Duration::ZERO, &state);
    runner.send_llm_message(Msg::LlmCompleted {
        request_id: u64::MAX,
        result: harvester_core::LlmResultKind::RateLimited {
            reason: "fixture".into(),
        },
        metadata: None,
    });
    assert!(matches!(
        rx.recv().unwrap(),
        Msg::LlmCompleted {
            request_id: u64::MAX,
            ..
        }
    ));
    let observe = |state: &AppState, kind| {
        runner
            .timeline
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .observe_reducer(state, kind, Duration::ZERO, Instant::now(), "batch")
    };
    assert!(observe(&state, "PipelineRunRequested").is_empty());
    assert_eq!(
        effects,
        vec![
            Effect::RecordActivity {
                records: vec![harvester_core::ActivityRecord::RunStarted { run_id: 1 }]
            },
            Effect::ResetRunQuotas,
            Effect::PollAllSources
        ]
    );
    runner.enqueue(effects);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut lines = Vec::new();
    let mut job_messages = Vec::new();
    while lines.is_empty() {
        assert!(
            Instant::now() < deadline,
            "run must settle: {:?}",
            state.pipeline_activity()
        );
        if let Ok(msg) = rx.try_recv() {
            let kind = msg.kind();
            if matches!(
                msg,
                Msg::FetchOutcomeClassified { .. } | Msg::JobDone { .. }
            ) {
                job_messages.push(kind);
            }
            let (next, effects) = update(state, msg);
            state = next;
            lines.extend(observe(&state, kind));
            runner.enqueue(effects);
        }
        let (next, effects, refreshed) = crate::host_bootstrap::pump_pre_triage_refresh(state);
        state = next;
        if refreshed {
            lines.extend(observe(&state, "EvaluatePreTriageRefresh"));
        }
        runner.enqueue(effects);
        let (next, effects) = update(state, Msg::tick_at(chrono::Utc::now()));
        state = next;
        lines.extend(observe(&state, "Tick"));
        runner.enqueue(effects);
        let (next, effects) = update(state, Msg::PipelineRunAdvance);
        state = next;
        lines.extend(observe(&state, "PipelineRunAdvance"));
        runner.enqueue(effects);
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    assert_eq!(job_messages, ["FetchOutcomeClassified", "JobDone"]);
    assert_eq!(state.batch_observation().jobs_done, 1);
    assert!(state.run_progress().unwrap().is_terminal());
    let summary = &lines[0];
    for field in [
        format!("run_id={run_id}"),
        "host=batch".into(),
        "downloads=1".into(),
        "download_successes=1".into(),
        "max_downloads_in_flight=1".into(),
        "triage_requests=0".into(),
    ] {
        assert!(
            summary.split_whitespace().any(|v| v == field),
            "missing {field}: {summary}"
        );
    }
    assert!(!summary.contains("poll_end_ms=none"));
    assert!(!summary.contains("first_download_start_ms=none"));
    assert!(!summary.contains("last_download_completion_ms=none"));
    assert!(observe(&state, "Tick").is_empty());
}

#[tokio::test]
async fn second_download_at_run_cap_emits_job_deferred_without_a_fetch_signal() {
    use std::time::Instant;

    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/first"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let base_url = server.uri();
    tokio::task::spawn_blocking(move || {
        let dir = tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut config = harvester_engine::EngineConfig::default_with_output(dir.path().to_owned());
        config.run_quotas.max_urls_per_run = Some(1);
        config.url_policy.block_private_ips = false;
        let runner = EffectRunner::with_engine_config(
            make_test_runtime_paths(dir.path()),
            tx,
            config,
            Box::new(NoOpPlatformHandler),
            Box::new(NoOpRuntimePersistenceSink),
        );
        runner.enqueue(vec![
            Effect::EnqueueUrl {
                job_id: 1,
                url: format!("{base_url}/first"),
            },
            Effect::EnqueueUrl {
                job_id: 2,
                url: format!("{base_url}/second"),
            },
        ]);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut second_fetch_signal = false;
        loop {
            let message = rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("engine completion");
            match message {
                Msg::JobDeferred { job_id: 2 } => break,
                Msg::JobDone { job_id: 2, .. } => {
                    panic!("second job sent JobDone instead of JobDeferred")
                }
                Msg::JobProgress { job_id: 2, .. }
                | Msg::FetchOutcomeClassified { job_id: 2, .. } => {
                    second_fetch_signal = true;
                }
                _ => {}
            }
        }
        assert!(!second_fetch_signal, "a refused job has no fetch activity");
    })
    .await
    .unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.url.path())
            .collect::<Vec<_>>(),
        ["/first"]
    );
}

fn failed_send(runner: &mut EffectRunner) {
    let (tx, cmds) = mpsc::channel();
    drop(cmds);
    runner.llm_handle = Some(harvester_engine::llm::LlmHandle::from_channels(
        tx,
        mpsc::channel().1,
    ));
    runner.enqueue(vec![Effect::RequestLlmCompletion {
        request_id: 99,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: None,
        input_content: "fixture".into(),
        context: vec![],
        extra_template_vars: vec![],
    }]);
}

#[test]
fn failed_send_answers_only_that_request() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    failed_send(&mut runner);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Msg::LlmCompleted {
            request_id: 99,
            result: harvester_core::LlmResultKind::SystemFailure { .. },
            ..
        }
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn worker_death_is_announced_after_queued_replies() {
    let dir = tempdir().unwrap();
    let (mut runner, rx) = runner_with_receiver(dir.path());
    let (state, _) = harvester_core::update(
        AppState::new(),
        Msg::LlmMetadataLoaded {
            active_versions: [(PromptId::ArticleTriage, 1)].into(),
            effective_models: [(PromptId::ArticleTriage, "mock".into())].into(),
        },
    );
    let (state, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let (state, _) =
        harvester_core::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let load = state.triage_in_flight_request_id().unwrap();
    let (mut state, _) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![harvester_engine::LoadedArticle {
                    url: "https://example.com/queued".into(),
                    source_title: None,
                    prepared_text: "article ".repeat(220),
                    content_hash: "queued".into(),
                    fetched_utc: None,
                }],
                100_000,
            ),
        },
    );
    let request_id = state.pending_llm_request_ids().next().unwrap();
    let (events, receiver) = mpsc::channel();
    events
        .send(LlmEvent::Completed {
            request_id,
            result: Ok(harvester_engine::llm::LlmCompletionResult {
                output_json: r#"{"category":"news","priority":1,"tags":[],"rationale":"ok"}"#
                    .into(),
                metadata: harvester_engine::llm::LlmRunMetadata::stub(),
            }),
        })
        .unwrap();
    events
        .send(LlmEvent::UsageUpdated {
            reset_generation: 1,
            usage: harvester_engine::llm::LlmUsageTotals {
                calls: 1,
                input_tokens: 10,
                output_tokens: 8,
                cost_microdollars: 12,
            },
            budget_exceeded: None,
        })
        .unwrap();
    drop(events);
    // A racing send fails before the forwarder has seen the queued success.
    state.record_pending_llm_request(99, PromptId::ArticleTriage);
    failed_send(&mut runner);
    let tx = runner.msg_tx.clone();
    std::thread::spawn(move || {
        super::forward_llm_events(
            &std::sync::Mutex::new(receiver),
            &tx,
            &Default::default(),
            &Default::default(),
        )
    });
    let mut order = Vec::new();
    for _ in 0..4 {
        let msg = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        order.push(msg.kind());
        state = harvester_core::update(state, msg).0;
    }
    assert_eq!(
        state.triage_cache().len(),
        1,
        "queued success was discarded"
    );
    assert_eq!(state.llm_quota().usage.calls, 1);
    assert_eq!(
        order,
        [
            "LlmCompleted",
            "LlmQuotaUsageUpdated",
            "LlmCompleted",
            "LlmWorkerStopped"
        ]
    );
}

#[test]
fn orderly_stop_is_not_announced() {
    for explicit in [true, false] {
        let (events, rx) = mpsc::channel();
        let (commands, _) = mpsc::channel();
        let handle = harvester_engine::llm::LlmHandle::from_channels(commands, rx);
        let stop = handle.stop_requested();
        let receiver = handle.event_receiver();
        let clone = handle.clone();
        drop(handle);
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
        if explicit {
            clone.drain_and_stop()
        } else {
            drop(clone)
        }
        drop(events);
        let (messages, rx) = mpsc::channel();
        super::forward_llm_events(&receiver, &messages, &Default::default(), &stop);
        assert!(rx.try_recv().is_err());
    }
}

fn override_entry() -> harvester_core::SignalOverride {
    harvester_core::SignalOverride {
        key: harvester_core::OverrideKey {
            signal_key: "manual".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        },
        window: Some(harvester_core::ExclusionWindow {
            since_utc: Some("2026-10-01T10:00:00Z".parse().unwrap()),
        }),
    }
}

#[test]
fn invalid_checkpoint_date_ends_no_exclusion() {
    use harvester_core::{
        morning_archive::{BriefingCheckpoint, PortfolioRecord},
        update, AppState,
    };
    let temp = tempdir().unwrap();
    let record = PortfolioRecord {
        window_start_utc: override_entry().window.unwrap().since_utc,
        ..Default::default()
    };
    let checkpoint = BriefingCheckpoint {
        since_utc: Some("not-a-timestamp".into()),
        portfolio: [("target".into(), record.clone())].into(),
    };
    fs::write(
        temp.path().join(".briefing_checkpoint.ron"),
        ron::to_string(&checkpoint).unwrap(),
    )
    .unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let state = update(
        AppState::new(),
        Msg::SignalCandidateOverridesLoaded {
            overrides: vec![override_entry()],
        },
    )
    .0;
    runner.enqueue(vec![Effect::LoadBriefingCheckpoint]);
    let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(
        reply,
        Msg::BriefingCheckpointLoaded {
            invalid_date: true,
            ..
        }
    ));
    let (state, effects) = update(state, reply);
    assert!(state
        .signal_exclusions()
        .excluded()
        .contains(&override_entry().key));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { .. })));
    let (_, effects) = update(state, Msg::ArchiveClicked);
    assert!(
        matches!(effects.as_slice(), [Effect::OpenArchiveDialog { portfolio_record: Some(r), .. }] if r == &record)
    );
}

#[test]
fn override_writes_land_in_order() {
    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let runner = runner.with_first_override_delay(Duration::from_millis(150));
    runner.enqueue(vec![
        Effect::PersistSignalCandidateOverrides {
            overrides: vec![override_entry()],
        },
        Effect::PersistSignalCandidateOverrides { overrides: vec![] },
    ]);
    runner.flush_overrides();
    for _ in 0..2 {
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Msg::SignalCandidateOverridesSaved { result: Ok(()) })
        ));
    }
    let path = temp.path().join(".signal_candidate_overrides.ron");
    assert!(path.is_file());
    assert!(crate::load_signal_candidate_overrides(&path)
        .unwrap()
        .is_empty());
}

#[test]
fn override_flush_waits_for_the_last_write() {
    let temp = tempdir().unwrap();
    let (runner, _rx) = runner_with_receiver(temp.path());
    let runner = runner.with_first_override_delay(Duration::from_millis(150));
    runner.enqueue(vec![Effect::PersistSignalCandidateOverrides {
        overrides: vec![override_entry()],
    }]);
    runner.flush_overrides();
    let path = temp.path().join(".signal_candidate_overrides.ron");
    assert_eq!(
        crate::load_signal_candidate_overrides(&path).unwrap(),
        [override_entry()]
    );
}

#[test]
fn failed_override_write_is_reported_and_rewritten_with_the_next_change() {
    engine_logging::initialize_for_tests();
    use harvester_core::{update, AppState};
    let temp = tempdir().unwrap();
    let path = temp.path().join(".signal_candidate_overrides.ron");
    fs::create_dir(&path).unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let toggle = |k: &str| Msg::ToggleSignalCandidateExclusion {
        signal_key: k.into(),
    };
    let (state, effects) = update(AppState::new(), toggle("one"));
    runner.enqueue(effects);
    let reply = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("override failure reply");
    assert!(
        matches!(&reply, Msg::SignalCandidateOverridesSaved { result: Err(error) } if error.contains(&*path.to_string_lossy()))
    );
    let (state, effects) = update(state, reply);
    assert!(effects.is_empty());
    fs::remove_dir(&path).unwrap();
    let (_, effects) = update(state, toggle("two"));
    runner.enqueue(effects);
    runner.flush_overrides();
    let mut keys: Vec<_> = crate::load_signal_candidate_overrides(&path)
        .unwrap()
        .into_iter()
        .map(|e| e.key.signal_key)
        .collect();
    keys.sort();
    assert_eq!(keys, ["one", "two"]);
}
