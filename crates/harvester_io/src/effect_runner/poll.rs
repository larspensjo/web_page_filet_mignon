use std::thread;
use std::time::Instant;

use engine_logging::{engine_info, engine_warn};
use harvester_core::{Msg, SourceRegistryProblem};
use harvester_engine::{
    poll_curated_source, poll_file_source, FeedPollRules, SourceKind, SourcePollResult, SourceType,
    DEFAULT_FEED_MAX_AGE_DAYS,
};

use crate::effect_helpers::{
    force_brave_search_from_env, handle_brave_source_poll, handle_rss_source_poll,
    BravePollContext, PollGuard, RssPollContext, FORCE_BRAVE_SEARCH_ENV,
};
use crate::{
    load_brave_search_log, load_brave_seen_set, load_seen_set, load_sources, SourceRegistryLoad,
};

use super::EffectRunner;
use crate::source_log::{PollLog, PollRequest};

impl EffectRunner {
    pub(super) fn execute_poll_all_sources(&self) {
        let msg_tx = self.msg_tx.clone();
        let sources_path = self.paths.sources_path.clone();
        let seen_set_path = self.paths.seen_set_path.clone();
        let brave_seen_set_path = self.paths.brave_seen_set_path.clone();
        let brave_metadata_path = self.paths.brave_metadata_path.clone();
        let brave_search_log_path = self.paths.brave_search_log_path.clone();
        let output_dir = self.paths.output_dir.clone();
        let url_policy = self.url_policy.clone();
        let fetch_settings = self.fetch_settings.clone();
        let brave_key = self.brave_key.clone();

        let source_log = self.source_log().map(PollLog::new);
        let timeline = std::sync::Arc::clone(&self.timeline);
        thread::spawn(move || {
            let poll_started = Instant::now();
            timeline
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .poll_started(poll_started);
            let _guard = PollGuard::with_timeline(msg_tx.clone(), timeline);

            engine_info!("[source-config] loading {}", sources_path.display());
            let problem = match load_sources(&sources_path) {
                SourceRegistryLoad::Loaded(loaded) => Ok(loaded),
                SourceRegistryLoad::Missing => Err(SourceRegistryProblem::Missing),
                SourceRegistryLoad::Unreadable { error } => {
                    Err(SourceRegistryProblem::Unreadable { error })
                }
            };
            let loaded = match problem {
                Ok(loaded) => loaded,
                Err(problem) => {
                    let _ = msg_tx.send(Msg::SourceRegistryProblem {
                        path: sources_path,
                        problem,
                    });
                    let _ = msg_tx.send(Msg::PollStarted { total: 0 });
                    return;
                }
            };
            if !loaded.legacy_key_sources.is_empty() {
                let ids = loaded
                    .legacy_key_sources
                    .iter()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>();
                engine_info!(
                    "[sources] api_key_env is ignored; Brave sources use Credential Manager entry {}; sources carrying it: {}",
                    crate::credentials::CredentialEntry::BraveSearch.target_name(),
                    ids.join(", "),
                );
            }
            let config_dir = sources_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .to_path_buf();
            let allowed_dirs = vec![config_dir.clone(), output_dir.clone()];
            let enabled_sources: Vec<_> = loaded
                .registry
                .sources
                .into_iter()
                .filter(|s| s.enabled)
                .collect();

            let mut seen_set = load_seen_set(&seen_set_path);
            let mut brave_seen_set = load_brave_seen_set(&brave_seen_set_path);
            let mut brave_search_log = load_brave_search_log(&brave_search_log_path);
            let force_brave_search = force_brave_search_from_env();
            if force_brave_search {
                engine_info!(
                    "[brave-poll] {} is set; searching every Brave source this run",
                    FORCE_BRAVE_SEARCH_ENV
                );
            }

            let _ = msg_tx.send(Msg::PollStarted {
                total: enabled_sources.len(),
            });

            for config in &enabled_sources {
                let config = config.clone();
                let source_id = config.id.clone();
                let source_started = Instant::now();
                let trial = config.max_urls_per_poll == Some(0);
                let record_result = |result: &SourcePollResult, kind| {
                    if let Some(log) = &source_log {
                        log.answered(&result.source_id, kind, trial, result);
                    }
                };
                match config.source_type {
                    SourceType::File { path } => match poll_file_source(
                        source_id.clone(),
                        &path,
                        &config_dir,
                        &allowed_dirs,
                        config.max_urls_per_poll,
                    ) {
                        Ok(result) => {
                            record_result(&result, SourceKind::File);
                            engine_info!(
                                "[file-poll] {} => {} URL(s)",
                                source_id,
                                result.urls.len()
                            );
                            engine_info!(
                                "[poll-all-timing] source={} kind=file status=ok urls={} elapsed_ms={}",
                                source_id,
                                result.urls.len(),
                                source_started.elapsed().as_millis()
                            );
                            let _ = msg_tx.send(Msg::SourcePollCompleted {
                                source_id,
                                urls: result.urls,
                                kind: SourceKind::File,
                                parsed: result.parsed,
                                dedup_filtered: result.dedup_filtered,
                            });
                        }
                        Err(err) => {
                            engine_warn!("[file-poll] {} failed: {}", source_id, err);
                            engine_warn!(
                                "[poll-all-timing] source={} kind=file status=err elapsed_ms={} error={}",
                                source_id,
                                source_started.elapsed().as_millis(),
                                err
                            );
                            if let Some(log) = &source_log {
                                log.unanswered(
                                    &source_id,
                                    SourceKind::File,
                                    trial,
                                    PollRequest::Refused,
                                    &err.to_string(),
                                );
                            }
                            let _ = msg_tx.send(Msg::SourcePollFailed {
                                source_id,
                                error: err.to_string(),
                            });
                        }
                    },
                    SourceType::CuratedList { urls } => {
                        let result =
                            poll_curated_source(source_id.clone(), &urls, config.max_urls_per_poll);
                        record_result(&result, SourceKind::Curated);
                        engine_info!(
                            "[curated-poll] {} => {} URL(s)",
                            source_id,
                            result.urls.len()
                        );
                        engine_info!(
                            "[poll-all-timing] source={} kind=curated status=ok urls={} elapsed_ms={}",
                            source_id,
                            result.urls.len(),
                            source_started.elapsed().as_millis()
                        );
                        let _ = msg_tx.send(Msg::SourcePollCompleted {
                            source_id,
                            urls: result.urls,
                            kind: SourceKind::Curated,
                            parsed: result.parsed,
                            dedup_filtered: result.dedup_filtered,
                        });
                    }
                    SourceType::Rss {
                        feed_url,
                        max_age_days,
                    } => {
                        let rules = FeedPollRules {
                            max_age: chrono::Duration::days(
                                max_age_days.unwrap_or(DEFAULT_FEED_MAX_AGE_DAYS),
                            ),
                            limit: config.max_urls_per_poll.unwrap_or(usize::MAX),
                            now: chrono::Utc::now(),
                        };
                        let mut context = RssPollContext {
                            seen_set: &mut seen_set,
                            seen_set_path: &seen_set_path,
                            msg_tx: &msg_tx,
                            source_log: source_log.as_ref(),
                        };
                        handle_rss_source_poll(
                            &source_id,
                            &feed_url,
                            &url_policy,
                            &fetch_settings,
                            &mut context,
                            &rules,
                        );
                        engine_info!(
                            "[poll-all-timing] source={} kind=rss elapsed_ms={}",
                            source_id,
                            source_started.elapsed().as_millis()
                        );
                    }
                    SourceType::BraveNews(ref cfg) => {
                        let mut context = BravePollContext {
                            api_key: brave_key.as_deref(),
                            brave_seen_set: &mut brave_seen_set,
                            brave_seen_set_path: &brave_seen_set_path,
                            brave_metadata_path: &brave_metadata_path,
                            search_log: &mut brave_search_log,
                            search_log_path: &brave_search_log_path,
                            force_search: force_brave_search,
                            msg_tx: &msg_tx,
                            source_log: source_log.as_ref(),
                        };
                        handle_brave_source_poll(
                            &source_id,
                            cfg,
                            config.max_urls_per_poll,
                            &fetch_settings,
                            &mut context,
                        );
                        engine_info!(
                            "[poll-all-timing] source={} kind=brave elapsed_ms={}",
                            source_id,
                            source_started.elapsed().as_millis()
                        );
                    }
                }
            }
            engine_info!(
                "[poll-all-timing] all-sources completed enabled_sources={} elapsed_ms={}",
                enabled_sources.len(),
                poll_started.elapsed().as_millis()
            );
        });
    }
}
