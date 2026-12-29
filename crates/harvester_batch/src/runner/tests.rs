//! Tests of a batch run, by topic. The setup several topics share is here.

use super::dispatch_loop::classify_cycle_outcome;
use super::*;
use crate::cli::Args;
use harvester_core::signal_candidate::DEFAULT_SELECTION_THRESHOLD;
use harvester_core::{AppState, Msg};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{
    prompts::register_defaults, LlmConfig, LlmQuotas, ModelId, PricingRegistry, PromptRegistry,
    ProviderKind,
};
use harvester_io::{EffectRunner, NoOpPlatformHandler, NoOpRuntimePersistenceSink, RuntimePaths};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;
use tempfile::TempDir;

mod checkpoint;
mod console_output;
mod dispatch;
mod outcomes;
mod run_results;
mod saving;
mod staggered_downloads;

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
