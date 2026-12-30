//! Polling one news feed: download, pick the new links, save what was seen and report.

use std::io::Read;
use std::path::Path;
use std::sync::mpsc;
use std::{error::Error as StdError, fmt};

use engine_logging::{engine_info, engine_warn};
use harvester_core::Msg;
use harvester_engine::{
    poll_rss_source, FeedPollRules, FetchSettings, RssSeenSet, SourceId, SourceKind, UrlPolicy,
};
use reqwest::blocking::Client;
use reqwest::header::ACCEPT;
use reqwest::redirect::Policy;
use url::Url;

use crate::source_log::{PollLog, PollRequest};

pub(crate) const MAX_FEED_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

pub(crate) const FEED_ACCEPT_HEADER: &str =
    "application/rss+xml, application/atom+xml, application/feed+json, application/json, application/xml, text/xml";

pub struct RssPollContext<'a> {
    pub seen_set: &'a mut RssSeenSet,
    pub seen_set_path: &'a Path,
    pub msg_tx: &'a mpsc::Sender<Msg>,
    pub(crate) source_log: Option<&'a PollLog>,
}

pub fn handle_rss_source_poll(
    source_id: &SourceId,
    feed_url: &str,
    url_policy: &UrlPolicy,
    fetch_settings: &FetchSettings,
    context: &mut RssPollContext,
    rules: &FeedPollRules,
) {
    let trial = rules.limit == 0;
    let bytes = match fetch_feed(feed_url, url_policy, fetch_settings) {
        Ok(bytes) => bytes,
        Err(reason) => {
            engine_warn!("[rss-poll] fetch failed for {}: {}", source_id, reason);
            if let Some(log) = context.source_log {
                log.unanswered(
                    source_id,
                    SourceKind::Rss,
                    trial,
                    PollRequest::Refused,
                    &reason,
                );
            }
            let _ = context.msg_tx.send(Msg::SourcePollFailed {
                source_id: source_id.clone(),
                error: reason,
            });
            return;
        }
    };
    let result = match poll_rss_source(source_id.clone(), &bytes, feed_url, context.seen_set, rules)
    {
        Ok(result) => result,
        Err(err) => {
            engine_warn!("[rss-poll] {} failed: {}", source_id, err);
            if let Some(log) = context.source_log {
                log.unreadable(source_id, SourceKind::Rss, trial, &err.to_string());
            }
            let _ = context.msg_tx.send(Msg::SourcePollFailed {
                source_id: source_id.clone(),
                error: err.to_string(),
            });
            return;
        }
    };

    // Persist seen set after successful poll
    if let Err(err) = crate::persist_seen_set(context.seen_set, context.seen_set_path) {
        engine_warn!(
            "[rss-poll] failed to persist seen set for {}: {}",
            source_id,
            err
        );
    }

    engine_info!(
        "[rss-poll] {} => {} parsed, {} after dedup, {} too old, {} emitted",
        source_id,
        result.parsed,
        result.parsed - result.dedup_filtered,
        result.too_old,
        result.urls.len()
    );
    if let Some(log) = context.source_log {
        log.answered(source_id, SourceKind::Rss, trial, &result);
    }
    let _ = context.msg_tx.send(Msg::SourcePollCompleted {
        source_id: source_id.clone(),
        urls: result.urls,
        kind: harvester_engine::SourceKind::Rss,
        parsed: result.parsed,
        dedup_filtered: result.dedup_filtered,
    });
}

#[derive(Debug)]
struct RedirectPolicyError(String);

impl fmt::Display for RedirectPolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl StdError for RedirectPolicyError {}

pub fn fetch_feed(
    feed_url: &str,
    url_policy: &UrlPolicy,
    fetch_settings: &FetchSettings,
) -> Result<Vec<u8>, String> {
    let parsed =
        Url::parse(feed_url).map_err(|err| format!("invalid feed url {}: {}", feed_url, err))?;
    if let Err(violation) = url_policy.check(&parsed) {
        return Err(format!(
            "feed url {} violates policy: {}",
            feed_url, violation
        ));
    }

    let redirect_limit = fetch_settings.redirect_limit;
    let policy = Policy::custom({
        let url_policy = url_policy.clone();
        move |attempt| {
            let count = attempt.previous().len();
            if count >= redirect_limit {
                attempt.error("redirect limit exceeded")
            } else {
                let target_url = attempt.url().clone();
                if let Err(violation) = url_policy.check(&target_url) {
                    attempt.error(RedirectPolicyError(format!(
                        "redirect target {} violated policy: {}",
                        target_url, violation
                    )))
                } else {
                    attempt.follow()
                }
            }
        }
    });

    let client = Client::builder()
        .connect_timeout(fetch_settings.connect_timeout)
        .timeout(fetch_settings.request_timeout)
        .redirect(policy)
        .user_agent(fetch_settings.user_agent.clone())
        .build()
        .map_err(|err| err.to_string())?;

    let mut response = client
        .get(parsed.clone())
        .header(ACCEPT, FEED_ACCEPT_HEADER)
        .send()
        .map_err(|err| err.to_string())?;

    if !response.status().is_success() {
        return Err(format!("HTTP error {} for {}", response.status(), feed_url));
    }

    if let Some(len) = response.content_length() {
        if len > MAX_FEED_RESPONSE_BYTES as u64 {
            return Err(format!(
                "feed {} too large: {} bytes",
                feed_url, MAX_FEED_RESPONSE_BYTES
            ));
        }
    }

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut total = 0;
    loop {
        let read = response.read(&mut chunk).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        total += read;
        if total > MAX_FEED_RESPONSE_BYTES {
            return Err(format!(
                "feed {} exceeded {} bytes",
                feed_url, MAX_FEED_RESPONSE_BYTES
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }

    Ok(buffer)
}
