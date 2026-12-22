//! Harvester IO: shared runtime paths, effect execution, and persistence.

mod archive_history;
pub mod archive_observation;
pub mod archive_publication;
mod article_links;
mod blacklist_store;
pub mod credentials;
mod effect_helpers;
mod effect_runner;
pub mod host_bootstrap;
#[cfg(test)]
mod morning_archive_tests;
mod persistence;
mod persistence_worker;
mod prompt_template_store;
pub mod run_lock;
pub mod run_timeline;
mod runtime_paths;
mod seen_set_store;
pub mod signal_candidate_cache_store;
pub mod signal_candidate_overrides_store;
mod source_loader;
mod source_log;
mod summary_cache_store;
#[cfg(test)]
mod test_logs;
mod triage_cache_store;

pub use article_links::{load_article_links, write_article_links};
pub use blacklist_store::{
    default_blacklist_path, load_blacklist, read_blacklist, BlacklistRead, BlacklistRecoveryFailed,
    BlacklistSession, BlacklistStartup, BlacklistWriter,
};
pub use effect_runner::{
    EffectRunner, FileWriteObserver, NoOpPlatformHandler, NoOpRuntimePersistenceSink,
    PlatformEffectHandler, RuntimePersistenceSink,
};
pub use persistence::{
    load_briefing_checkpoint, load_checkpoint_record, load_runtime_state, read_runtime_state,
    save_briefing_checkpoint, CheckpointRead, PersistenceWriters, RuntimeSession, RuntimeStartup,
    RuntimeStateRead, RuntimeStateRecoveryFailed, RuntimeStateWriter, RuntimeUnavailable,
    RuntimeWriteNotice, StartupPersistence,
};
pub use persistence_worker::PersistenceWorker;
pub use prompt_template_store::load_prompt_templates;
pub use run_lock::{
    acquire_lock, LockGuard, LockIdentity, COMMAND_LINE_LOCK_IDENTITY, DESKTOP_LOCK_IDENTITY,
    LOCK_FILENAME,
};
pub use runtime_paths::{
    default_sources_path, RuntimePaths, ARCHIVE_HISTORY_DIR, DEFAULT_SOURCES_FILENAME,
};
pub use seen_set_store::{
    load_brave_search_log, load_brave_seen_set, load_seen_set, persist_brave_metadata,
    persist_brave_search_log, persist_brave_seen_set, persist_seen_set, BraveMetadataEntry,
};
pub use signal_candidate_cache_store::load as load_signal_candidate_cache;
pub use signal_candidate_overrides_store::{
    load as load_signal_candidate_overrides, save as save_signal_candidate_overrides,
};
pub use source_loader::{load_sources, LoadedSources, SourceRegistryLoad};
pub use source_log::{source_fingerprint, MorningEnd, PollRequest, RunKind, SourceLog};
pub use summary_cache_store::load_summary_cache;
#[cfg(test)]
pub(crate) use summary_cache_store::persist_summary_cache;
pub use triage_cache_store::load_triage_cache;
#[cfg(test)]
pub(crate) use triage_cache_store::persist_triage_cache;

pub mod result_sink;
pub mod result_store;
