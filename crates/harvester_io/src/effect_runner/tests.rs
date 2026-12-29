//! Tests for the effect runner, by topic; this file holds the fixtures several topics share.

use super::{forward_llm_events, EffectRunner, NoOpPlatformHandler};
use crate::{NoOpRuntimePersistenceSink, PersistenceWorker, RuntimePaths};
use harvester_core::{AppState, Effect, JobResultKind, Msg};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{LlmCompletionError, LlmEvent};
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use tempfile::tempdir;

#[path = "archive_export_tests.rs"]
mod archive_export_tests;

#[path = "checkpoint_tests.rs"]
mod checkpoint_tests;

#[path = "download_tests.rs"]
mod download_tests;

#[path = "exclusion_tests.rs"]
mod exclusion_tests;

#[path = "llm_event_mapping_tests.rs"]
mod llm_event_mapping_tests;

#[path = "model_request_tests.rs"]
mod model_request_tests;

#[path = "prompt_context_tests.rs"]
mod prompt_context_tests;

#[path = "runtime_persistence_tests.rs"]
mod runtime_persistence_tests;

#[path = "source_poll_tests.rs"]
mod source_poll_tests;

#[path = "triage_load_tests.rs"]
mod triage_load_tests;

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

fn write_markdown_with_fetched_utc(dir: &Path, filename: &str, url: &str, fetched_utc: &str) {
    use harvester_engine::{build_markdown_document, WhitespaceTokenCounter};
    let counter = WhitespaceTokenCounter;
    let (_, markdown) =
        build_markdown_document(url, Some("Title"), "utf-8", fetched_utc, "body", &counter);
    fs::write(dir.join(filename), markdown).expect("write markdown");
}
