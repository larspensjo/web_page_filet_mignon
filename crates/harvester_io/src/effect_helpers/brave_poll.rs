//! Polling one Brave search: when it may run, what is passed on and how it is reported.

use std::path::Path;
use std::sync::mpsc;

use engine_logging::{engine_info, engine_warn};
use harvester_core::Msg;
use harvester_engine::{
    brave_skip_reason, BraveSearchLog, BraveSeenSet, FetchSettings, LinkOffer, OfferedLink,
    SourceId, SourceKind, SourcePollResult,
};

use super::brave_search::{fetch_brave_results_with_url, BRAVE_NEWS_API_URL};
use crate::credentials::{scrub, ApiKey};
use crate::source_log::{PollLog, PollRequest};

pub struct BravePollContext<'a> {
    pub api_key: Option<&'a ApiKey>,
    pub brave_seen_set: &'a mut BraveSeenSet,
    pub brave_seen_set_path: &'a Path,
    pub brave_metadata_path: &'a Path,
    pub search_log: &'a mut BraveSearchLog,
    pub search_log_path: &'a Path,
    /// Search even when the source was searched within the minimum interval.
    pub force_search: bool,
    pub msg_tx: &'a mpsc::Sender<Msg>,
    pub(crate) source_log: Option<&'a PollLog>,
}

/// Environment variable that lifts the once-per-interval Brave limit, for
/// testing Brave-related features. Any non-empty value other than `0` enables it.
pub const FORCE_BRAVE_SEARCH_ENV: &str = "HARVESTER_FORCE_BRAVE_SEARCH";

pub fn force_brave_search_from_env() -> bool {
    std::env::var(FORCE_BRAVE_SEARCH_ENV).is_ok_and(|value| !value.is_empty() && value != "0")
}

/// Handle a single Brave News source poll.
///
/// Flow: skip sources searched within the minimum interval or stopped by the
/// monthly ceiling, require the startup key,
/// fetch and record the accepted search, parse results, select unseen URLs
/// up to the per-poll limit, persist seen state, then emit the selected URLs.
pub fn handle_brave_source_poll(
    source_id: &SourceId,
    cfg: &harvester_engine::BraveNewsSourceConfig,
    max_urls_per_poll: Option<usize>,
    fetch_settings: &FetchSettings,
    context: &mut BravePollContext,
) {
    handle_brave_source_poll_with_url(
        BRAVE_NEWS_API_URL,
        source_id,
        cfg,
        max_urls_per_poll,
        fetch_settings,
        context,
    );
}

fn handle_brave_source_poll_with_url(
    endpoint: &str,
    source_id: &SourceId,
    cfg: &harvester_engine::BraveNewsSourceConfig,
    max_urls_per_poll: Option<usize>,
    fetch_settings: &FetchSettings,
    context: &mut BravePollContext,
) {
    let msg_tx = context.msg_tx;
    let trial = max_urls_per_poll == Some(0);
    let source_log = context.source_log;
    let unanswered = |request, reason: &str| {
        if let Some(log) = source_log {
            log.unanswered(source_id, SourceKind::Brave, trial, request, reason);
        }
    };
    let brave_seen_set = &mut context.brave_seen_set;
    let brave_seen_set_path = context.brave_seen_set_path;
    let brave_metadata_path = context.brave_metadata_path;
    let now = chrono::Utc::now();
    let searched_recently = if context.force_search {
        None
    } else {
        context.search_log.recent_search_age(source_id, now)
    };
    let skip_reason = searched_recently
        .map(brave_skip_reason)
        .or_else(|| context.search_log.monthly_stop(trial, now));
    if let Some(reason) = skip_reason {
        engine_info!("[brave-poll] {} skipped: {}", source_id, reason);
        unanswered(PollRequest::Skipped, &reason);
        let _ = msg_tx.send(Msg::SourcePollSkipped {
            source_id: source_id.clone(),
            kind: SourceKind::Brave,
            reason,
        });
        return;
    }
    let Some(api_key) = context.api_key else {
        let entry = crate::credentials::CredentialEntry::BraveSearch.target_name();
        let error = format!("Brave Search key not found in Credential Manager ({entry})");
        engine_warn!("[brave-poll] {source_id} failed: {error}");
        unanswered(PollRequest::Skipped, &error);
        let _ = msg_tx.send(Msg::SourcePollFailed {
            source_id: source_id.clone(),
            error,
        });
        return;
    };
    let bytes = match fetch_brave_results_with_url(
        endpoint,
        &cfg.query,
        api_key,
        cfg.count,
        cfg.freshness.as_deref(),
        fetch_settings,
    ) {
        Ok(bytes) => {
            // Brave billed this request, so it counts even if parsing fails.
            context
                .search_log
                .record_success(source_id, chrono::Utc::now());
            if let Err(err) =
                crate::persist_brave_search_log(context.search_log, context.search_log_path)
            {
                engine_warn!(
                    "[brave-poll] failed to persist search log for {}: {}",
                    source_id,
                    err
                );
            }
            bytes
        }
        Err(reason) => {
            engine_warn!("[brave-poll] fetch failed for {}: {}", source_id, reason);
            unanswered(PollRequest::Refused, &reason);
            let _ = msg_tx.send(Msg::SourcePollFailed {
                source_id: source_id.clone(),
                error: reason,
            });
            return;
        }
    };

    match harvester_engine::parse_brave_news_response(&bytes) {
        Ok(items) => {
            let parsed_count = items.len();

            // Select only emitted URLs into the seen-set so the next poll can
            // continue through entries beyond this poll's cap.
            let offers = brave_seen_set.offer_limited(
                items.iter().map(|item| item.url.as_str()),
                max_urls_per_poll.unwrap_or(usize::MAX),
            );
            let links: Vec<_> = items
                .iter()
                .zip(offers)
                .map(|(item, offer)| OfferedLink {
                    url: item.url.clone(),
                    title: Some(item.title.clone()),
                    published: item.page_age.clone().or_else(|| item.age.clone()),
                    updated: None,
                    offer,
                })
                .collect();
            let emitted_urls: Vec<String> = links
                .iter()
                .filter(|link| link.offer == LinkOffer::PassedOn)
                .map(|link| link.url.clone())
                .collect();
            let dedup_filtered = links
                .iter()
                .filter(|link| link.offer == LinkOffer::Repeat)
                .count();
            let deduped_count = parsed_count - dedup_filtered;

            // Persist seen set after successful dedup.
            if let Err(err) = crate::persist_brave_seen_set(brave_seen_set, brave_seen_set_path) {
                engine_warn!(
                    "[brave-poll] failed to persist seen set for {}: {}",
                    source_id,
                    err
                );
            }

            // Persist metadata sidecar for emitted items.
            let emitted_items: Vec<&harvester_engine::BraveNewsItem> = items
                .iter()
                .filter(|i| emitted_urls.contains(&i.url))
                .collect();
            if let Err(err) =
                crate::persist_brave_metadata(&emitted_items, source_id, brave_metadata_path)
            {
                engine_warn!(
                    "[brave-poll] failed to persist metadata for {}: {}",
                    source_id,
                    err
                );
            }

            engine_info!(
                "[brave-poll] {} => {} parsed, {} after dedup, {} emitted",
                source_id,
                parsed_count,
                deduped_count,
                emitted_urls.len()
            );
            if let Some(log) = source_log {
                log.answered(
                    source_id,
                    SourceKind::Brave,
                    trial,
                    &SourcePollResult {
                        source_id: source_id.clone(),
                        urls: Vec::new(),
                        parsed: parsed_count,
                        dedup_filtered,
                        too_old: 0,
                        links,
                    },
                );
            }
            let _ = msg_tx.send(Msg::SourcePollCompleted {
                source_id: source_id.clone(),
                urls: emitted_urls,
                kind: harvester_engine::SourceKind::Brave,
                parsed: parsed_count,
                dedup_filtered,
            });
        }
        Err(err) => {
            let error = scrub(&err.to_string(), api_key);
            engine_warn!("[brave-poll] {source_id} parse failed: {error}");
            if let Some(log) = source_log {
                log.unreadable(source_id, SourceKind::Brave, trial, &error);
            }
            let _ = msg_tx.send(Msg::SourcePollFailed {
                source_id: source_id.clone(),
                error,
            });
        }
    }
}

#[cfg(test)]
mod tests;
