use std::io::Read;
use std::path::Path;
use std::sync::mpsc;
use std::{error::Error as StdError, fmt};

use engine_logging::{engine_info, engine_warn};
use harvester_core::{LlmQuotaUsage, LlmResultKind, Msg, Stage, SystemFailureReason};
use harvester_engine::llm::handle::FailureCause;
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{LlmCompletionError, LlmError, LlmEvent, LlmRunMetadata};
use harvester_engine::{
    brave_skip_reason, poll_rss_source, BraveSearchLog, BraveSeenSet, FeedPollRules, FetchSettings,
    LinkOffer, OfferedLink, RssSeenSet, SourceId, SourceKind, SourcePollResult, UrlPolicy,
};
use reqwest::blocking::Client;
use reqwest::header::{HeaderValue, ACCEPT};
use reqwest::redirect::Policy;
use url::Url;

use crate::credentials::{scrub, ApiKey};
use crate::source_log::{PollLog, PollRequest};

pub(crate) const MAX_FEED_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const FEED_ACCEPT_HEADER: &str =
    "application/rss+xml, application/atom+xml, application/feed+json, application/json, application/xml, text/xml";

pub fn prompt_context_filename(prompt_id: PromptId) -> &'static str {
    match prompt_id {
        PromptId::ArticleTriage => "article_triage.toml",
        PromptId::ArticleSummary => "article_summary.toml",
        PromptId::ArticleSignalCandidate => "article_signal_candidate.toml",
    }
}

#[cfg(test)]
mod prompt_context_filename_tests {
    use super::*;

    #[test]
    fn every_prompt_id_has_a_context_filename() {
        for id in [
            PromptId::ArticleTriage,
            PromptId::ArticleSummary,
            PromptId::ArticleSignalCandidate,
        ] {
            let fname = prompt_context_filename(id);
            assert!(!fname.is_empty(), "missing filename for {id:?}");
        }
    }
}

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

pub struct PollGuard {
    msg_tx: mpsc::Sender<Msg>,
    timeline: Option<std::sync::Arc<std::sync::Mutex<crate::run_timeline::RunTimeline>>>,
}

impl PollGuard {
    pub fn with_timeline(
        msg_tx: mpsc::Sender<Msg>,
        timeline: std::sync::Arc<std::sync::Mutex<crate::run_timeline::RunTimeline>>,
    ) -> Self {
        Self {
            msg_tx,
            timeline: Some(timeline),
        }
    }
}

impl Drop for PollGuard {
    fn drop(&mut self) {
        let _ = self.msg_tx.send(Msg::AllSourcesPollEnded);
        if let Some(timeline) = &self.timeline {
            timeline
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .poll_ended(std::time::Instant::now());
        }
    }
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

pub fn map_stage(stage: harvester_engine::Stage) -> Stage {
    match stage {
        harvester_engine::Stage::Queued => Stage::Queued,
        harvester_engine::Stage::Downloading => Stage::Downloading,
        harvester_engine::Stage::Sanitizing => Stage::Sanitizing,
        harvester_engine::Stage::Converting => Stage::Converting,
        harvester_engine::Stage::Tokenizing => Stage::Tokenizing,
        harvester_engine::Stage::Writing => Stage::Writing,
        harvester_engine::Stage::Done => Stage::Done,
    }
}

pub fn map_llm_event(event: LlmEvent) -> Msg {
    match event {
        LlmEvent::Completed { request_id, result } => {
            let (result_kind, metadata) = match result {
                Ok(outcome) => {
                    let kind = LlmResultKind::Success {
                        output_json: outcome.output_json,
                        input_tokens: outcome.metadata.input_tokens,
                        output_tokens: outcome.metadata.output_tokens,
                        prompt_version: outcome.metadata.prompt_version,
                        resolved_model: outcome.metadata.resolved_model.clone(),
                    };
                    (kind, Some(outcome.metadata))
                }
                Err(LlmCompletionError::ValidationFailed {
                    reason,
                    raw_response,
                    failure_metadata,
                }) => (
                    LlmResultKind::ValidationFailed {
                        reason,
                        raw_response,
                    },
                    failure_metadata.map(LlmRunMetadata::from),
                ),
                Err(LlmCompletionError::QuotaExhausted {
                    description,
                    origin,
                    failure_metadata,
                }) => (
                    LlmResultKind::QuotaExhausted {
                        reason: description,
                        origin,
                    },
                    failure_metadata.map(LlmRunMetadata::from),
                ),
                Err(LlmCompletionError::WorkerFault { stopping }) => (
                    LlmResultKind::SystemFailure {
                        reason: SystemFailureReason::WorkerFault { stopping },
                    },
                    None,
                ),
                Err(error) => {
                    let cause = error.failure_cause();
                    let (reason, metadata) = llm_error_detail(error);
                    let kind = match cause {
                        FailureCause::System(kind) => LlmResultKind::SystemFailure {
                            reason: SystemFailureReason::Request {
                                kind,
                                detail: reason,
                            },
                        },
                        FailureCause::Content => LlmResultKind::Failed { reason },
                        FailureCause::AccessRefused => LlmResultKind::AccessRefused { reason },
                        FailureCause::RateLimited => LlmResultKind::RateLimited { reason },
                        FailureCause::Quota => LlmResultKind::QuotaExhausted {
                            reason,
                            origin: harvester_engine::llm::QuotaOrigin::Provider,
                        },
                    };
                    (kind, metadata)
                }
            };
            Msg::LlmCompleted {
                request_id,
                result: result_kind,
                metadata,
            }
        }
        LlmEvent::UsageUpdated {
            reset_generation,
            usage,
            budget_exceeded,
        } => Msg::LlmQuotaUsageUpdated {
            reset_generation,
            budget_exceeded,
            usage: LlmQuotaUsage {
                calls: usage.calls,
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cost_microdollars: usage.cost_microdollars,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harvester_engine::llm::QuotaOrigin;

    #[test]
    fn map_llm_event_preserves_rate_limit_retries_on_recovered_success() {
        let mut metadata = LlmRunMetadata::stub();
        metadata.rate_limit_retries = 2;
        let event = LlmEvent::Completed {
            request_id: 7,
            result: Ok(harvester_engine::llm::handle::LlmCompletionResult {
                output_json: "{}".into(),
                metadata: metadata.clone(),
            }),
        };
        match map_llm_event(event) {
            Msg::LlmCompleted {
                result,
                metadata: Some(mapped),
                ..
            } => {
                assert!(matches!(result, LlmResultKind::Success { .. }));
                assert_eq!(mapped, metadata);
                assert_eq!(mapped.rate_limit_retries, 2);
            }
            _ => panic!("expected completion with metadata"),
        }
    }

    #[test]
    fn map_llm_event_preserves_rate_limit_retries_on_validation_failure() {
        let event = LlmEvent::Completed {
            request_id: 7,
            result: Err(LlmCompletionError::ValidationFailed {
                reason: "invalid response".into(),
                raw_response: "{}".into(),
                failure_metadata: Some(harvester_engine::llm::LlmFailureMetadata {
                    rate_limit_retries: 1,
                    prompt_id: harvester_engine::llm::PromptId::ArticleTriage,
                    prompt_version: 1,
                    resolved_model: Some("model".into()),
                    input_bytes: 100,
                    wall_ms: Some(50),
                    timestamp_utc: "2026-10-12T00:00:00Z".into(),
                }),
            }),
        };
        assert!(matches!(
            map_llm_event(event),
            Msg::LlmCompleted {
                result: LlmResultKind::ValidationFailed { .. },
                metadata: Some(LlmRunMetadata {
                    rate_limit_retries: 1,
                    ..
                }),
                ..
            }
        ));
    }

    #[test]
    fn system_failures_reach_the_reducer_as_system_failures() {
        let provider = |error| LlmCompletionError::ProviderError {
            error,
            failure_metadata: None,
        };
        for error in [
            provider(LlmError::Http {
                status: 503,
                body: "outage".into(),
            }),
            provider(LlmError::Network {
                detail: "offline".into(),
            }),
            provider(LlmError::Timeout),
            LlmCompletionError::PersistenceFailed {
                detail: "disk full".into(),
                failure_metadata: None,
            },
        ] {
            let msg = map_llm_event(LlmEvent::Completed {
                request_id: 7,
                result: Err(error),
            });
            assert!(
                matches!(
                    msg,
                    Msg::LlmCompleted {
                        result: LlmResultKind::SystemFailure { .. },
                        ..
                    }
                ),
                "{msg:?}"
            );
        }
    }

    #[test]
    fn map_llm_event_distinguishes_access_refusals_from_article_failures() {
        let http = |status| LlmError::Http {
            status,
            body: "response <redacted>".into(),
        };
        for (error, refused) in [
            (LlmError::AuthenticationFailed, true),
            (http(403), true),
            (http(400), false),
            (http(500), false),
            (LlmError::ContentFiltered, false),
        ] {
            let reason = error.to_string();
            let expected = if matches!(error, LlmError::Http { status: 500, .. }) {
                LlmResultKind::SystemFailure {
                    reason: SystemFailureReason::Request {
                        kind: harvester_engine::llm::handle::SystemFailureKind::Http(500),
                        detail: reason.clone(),
                    },
                }
            } else if refused {
                LlmResultKind::AccessRefused {
                    reason: reason.clone(),
                }
            } else {
                LlmResultKind::Failed {
                    reason: reason.clone(),
                }
            };
            let Msg::LlmCompleted { result, .. } = map_llm_event(LlmEvent::Completed {
                request_id: 7,
                result: Err(LlmCompletionError::ProviderError {
                    error,
                    failure_metadata: None,
                }),
            }) else {
                panic!("expected completion")
            };
            assert_eq!(result, expected, "wrong result for {reason}");
        }
    }

    #[test]
    fn map_llm_event_preserves_retry_metadata_on_provider_failure() {
        for error in [
            LlmError::Timeout,
            LlmError::RateLimited {
                retry_after_secs: Some(20),
            },
        ] {
            let exhausted = matches!(error, LlmError::RateLimited { .. });
            let failure_metadata = harvester_engine::llm::LlmFailureMetadata {
                rate_limit_retries: if exhausted { 3 } else { 1 },
                prompt_id: harvester_engine::llm::PromptId::ArticleTriage,
                prompt_version: 1,
                resolved_model: Some("model".into()),
                input_bytes: 100,
                wall_ms: Some(50),
                timestamp_utc: "2026-10-12T00:00:00Z".into(),
            };
            let expected = LlmRunMetadata::from(failure_metadata.clone());
            let event = LlmEvent::Completed {
                request_id: 7,
                result: Err(LlmCompletionError::ProviderError {
                    error,
                    failure_metadata: Some(failure_metadata),
                }),
            };
            match map_llm_event(event) {
                Msg::LlmCompleted {
                    request_id: 7,
                    result,
                    metadata: Some(metadata),
                } => {
                    if exhausted {
                        assert!(matches!(result, LlmResultKind::RateLimited { .. }));
                    } else {
                        assert!(matches!(result, LlmResultKind::SystemFailure { .. }));
                    }
                    assert_eq!(metadata, expected);
                }
                _ => panic!("expected provider failure with metadata"),
            }
        }
    }

    #[test]
    fn map_llm_event_rate_limited_provider_error_maps_to_rate_limited_kind() {
        let event = LlmEvent::Completed {
            request_id: 7,
            result: Err(LlmCompletionError::ProviderError {
                error: LlmError::RateLimited {
                    retry_after_secs: Some(20),
                },
                failure_metadata: None,
            }),
        };
        match map_llm_event(event) {
            Msg::LlmCompleted { result, .. } => match result {
                LlmResultKind::RateLimited { reason } => {
                    assert!(reason.contains("rate limited"))
                }
                other => panic!("expected RateLimited, got {other:?}"),
            },
            other => panic!("expected LlmCompleted, got {other:?}"),
        }
    }

    #[test]
    fn map_llm_event_quota_exhausted_preserves_origin() {
        let event = LlmEvent::Completed {
            request_id: 8,
            result: Err(LlmCompletionError::QuotaExhausted {
                description: "provider quota exhausted: billing".to_string(),
                origin: QuotaOrigin::Provider,
                failure_metadata: None,
            }),
        };
        match map_llm_event(event) {
            Msg::LlmCompleted { result, .. } => match result {
                LlmResultKind::QuotaExhausted { origin, .. } => {
                    assert_eq!(origin, QuotaOrigin::Provider)
                }
                other => panic!("expected QuotaExhausted, got {other:?}"),
            },
            other => panic!("expected LlmCompleted, got {other:?}"),
        }
    }
}

fn llm_error_detail(error: LlmCompletionError) -> (String, Option<LlmRunMetadata>) {
    match error {
        LlmCompletionError::ProviderError {
            error,
            failure_metadata,
        } => {
            let reason = match error {
                LlmError::RateLimited {
                    retry_after_secs: Some(secs),
                } => format!("provider rate limited; retry after {secs}s"),
                LlmError::RateLimited {
                    retry_after_secs: None,
                } => "provider rate limited".into(),
                _ => error.to_string(),
            };
            (reason, failure_metadata.map(Into::into))
        }
        LlmCompletionError::PersistenceFailed {
            detail,
            failure_metadata,
        } => (
            format!("replay persistence failed: {detail}"),
            failure_metadata.map(Into::into),
        ),
        LlmCompletionError::PromptNotFound { prompt_id } => {
            (format!("prompt {prompt_id:?} not found"), None)
        }
        LlmCompletionError::InputTooLarge { size, limit } => {
            (format!("input too large ({size} > {limit})"), None)
        }
        LlmCompletionError::TemplateRenderFailed { detail } => {
            (format!("template rendering failed: {detail}"), None)
        }
        LlmCompletionError::WorkerFault { .. }
        | LlmCompletionError::ValidationFailed { .. }
        | LlmCompletionError::QuotaExhausted { .. } => unreachable!("handled as a typed result"),
    }
}

pub(crate) const BRAVE_NEWS_API_URL: &str = "https://api.search.brave.com/res/v1/news/search";
pub(crate) const MAX_BRAVE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Brave refusals name the account action a person can take, since every
/// later source in the run fails the same way.
fn brave_http_error(status: reqwest::StatusCode) -> String {
    let hint = match status.as_u16() {
        429 => "rate-limited",
        402 => "check the Brave plan and billing",
        401 | 403 => "check the Brave API key",
        _ => "error",
    };
    format!("Brave API HTTP {status} ({hint})")
}

fn brave_refusal(mut response: reqwest::blocking::Response, key: &ApiKey) -> String {
    const MAX_ERROR_BYTES: u64 = 4096;
    const MAX_DETAIL_CHARS: usize = 200;
    let message = brave_http_error(response.status());
    let mut body = Vec::new();
    if response
        .by_ref()
        .take(MAX_ERROR_BYTES + 1)
        .read_to_end(&mut body)
        .is_err()
        || body.len() as u64 > MAX_ERROR_BYTES
    {
        return message;
    }
    let detail = String::from_utf8_lossy(&body);
    let scrubbed = scrub(&detail, key);
    let single_line = scrubbed.split_whitespace().collect::<Vec<_>>().join(" ");
    let excerpt: String = single_line.chars().take(MAX_DETAIL_CHARS).collect();
    let detail = excerpt.trim_end();
    if detail.is_empty() {
        message
    } else {
        format!("{message}: {detail}")
    }
}

pub(crate) fn fetch_brave_results_with_url(
    base_url: &str,
    query: &str,
    api_key: &ApiKey,
    count: Option<usize>,
    freshness: Option<&str>,
    fetch_settings: &FetchSettings,
) -> Result<Vec<u8>, String> {
    let client = Client::builder()
        .connect_timeout(fetch_settings.connect_timeout)
        .timeout(fetch_settings.request_timeout)
        .user_agent(fetch_settings.user_agent.clone())
        .build()
        .map_err(|err| scrub(&err.to_string(), api_key))?;

    let mut url = reqwest::Url::parse(base_url).map_err(|err| scrub(&err.to_string(), api_key))?;
    url.query_pairs_mut().append_pair("q", query);
    if let Some(c) = count {
        url.query_pairs_mut().append_pair("count", &c.to_string());
    }
    if let Some(f) = freshness {
        url.query_pairs_mut().append_pair("freshness", f);
    }

    let mut subscription_token =
        HeaderValue::from_str(api_key.expose()).map_err(|err| scrub(&err.to_string(), api_key))?;
    subscription_token.set_sensitive(true);
    let mut response = client
        .get(url)
        .header("X-Subscription-Token", subscription_token)
        .header(ACCEPT, "application/json")
        .send()
        .map_err(|err| scrub(&err.to_string(), api_key))?;

    if !response.status().is_success() {
        return Err(brave_refusal(response, api_key));
    }

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut total = 0;
    loop {
        let read = response
            .read(&mut chunk)
            .map_err(|err| scrub(&err.to_string(), api_key))?;
        if read == 0 {
            break;
        }
        total += read;
        if total > MAX_BRAVE_RESPONSE_BYTES {
            return Err(format!(
                "Brave API response exceeded {} bytes",
                MAX_BRAVE_RESPONSE_BYTES
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }

    Ok(buffer)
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
mod brave_fetch_tests {
    use super::*;
    use wiremock::matchers::{header, method, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn synthetic_key(value: &str) -> ApiKey {
        ApiKey::from_trusted(value.to_owned())
    }

    fn default_settings() -> FetchSettings {
        FetchSettings::default()
    }

    // wiremock 0.6 is async; reqwest blocking must run in spawn_blocking
    // to avoid nesting a blocking runtime inside a tokio runtime.

    #[tokio::test]
    async fn fetch_sends_auth_header_and_query_param() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("X-Subscription-Token", "test-key"))
            .and(header("Accept", "application/json"))
            .and(query_param("q", "AI chips"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let uri = server.uri();
        let result = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "AI chips",
                &synthetic_key("test-key"),
                None,
                None,
                &default_settings(),
            )
        })
        .await
        .unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_includes_count_param_when_provided() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("count", "20"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let uri = server.uri();
        let result = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "q",
                &synthetic_key("key"),
                Some(20),
                None,
                &default_settings(),
            )
        })
        .await
        .unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_includes_freshness_param_when_provided() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("freshness", "pd"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let uri = server.uri();
        let result = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "q",
                &synthetic_key("key"),
                None,
                Some("pd"),
                &default_settings(),
            )
        })
        .await
        .unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_maps_429_to_rate_limit_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;

        let uri = server.uri();
        let err = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "q",
                &synthetic_key("key"),
                None,
                None,
                &default_settings(),
            )
        })
        .await
        .unwrap()
        .unwrap_err();
        assert!(
            err.contains("rate-limited"),
            "expected 'rate-limited' in: {err}"
        );
    }

    #[tokio::test]
    async fn fetch_maps_401_to_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        let uri = server.uri();
        let err = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "q",
                &synthetic_key("key"),
                None,
                None,
                &default_settings(),
            )
        })
        .await
        .unwrap()
        .unwrap_err();
        assert!(err.contains("401"), "expected 401 in: {err}");
    }

    #[tokio::test]
    async fn fetch_maps_402_to_billing_hint() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(402))
            .mount(&server)
            .await;

        let uri = server.uri();
        let err = tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                "q",
                &synthetic_key("key"),
                None,
                None,
                &default_settings(),
            )
        })
        .await
        .unwrap()
        .unwrap_err();
        assert_eq!(
            err,
            "Brave API HTTP 402 Payment Required (check the Brave plan and billing)"
        );
    }

    fn brave_test_id() -> harvester_engine::SourceId {
        harvester_engine::SourceId::new("brave-test").unwrap()
    }

    fn poll_brave(
        search_log: &mut BraveSearchLog,
        force_search: bool,
        api_key: Option<&crate::credentials::ApiKey>,
        url: &str,
    ) -> Msg {
        poll_brave_recorded(search_log, force_search, api_key, url, None)
    }

    fn poll_brave_recorded(
        search_log: &mut BraveSearchLog,
        force_search: bool,
        api_key: Option<&crate::credentials::ApiKey>,
        url: &str,
        source_log: Option<&PollLog>,
    ) -> Msg {
        let (tx, rx) = mpsc::channel();
        let cfg = harvester_engine::BraveNewsSourceConfig {
            query: "test".to_string(),
            api_key_env: Default::default(),
            count: None,
            freshness: None,
        };
        let temp = tempfile::TempDir::new().unwrap();
        let mut seen_set = harvester_engine::BraveSeenSet::new();
        let mut context = BravePollContext {
            api_key,
            brave_seen_set: &mut seen_set,
            brave_seen_set_path: &temp.path().join(".brave_seen_set.ron"),
            brave_metadata_path: &temp.path().join(".brave_metadata.ron"),
            search_log,
            search_log_path: &temp.path().join(".brave_search_log.ron"),
            force_search,
            msg_tx: &tx,
            source_log,
        };
        handle_brave_source_poll_with_url(
            url,
            &brave_test_id(),
            &cfg,
            None,
            &default_settings(),
            &mut context,
        );
        rx.try_recv().unwrap()
    }

    #[tokio::test]
    async fn a_paid_search_with_an_unreadable_answer_is_recorded_as_accepted() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let uri = server.uri();
        let line: serde_json::Value = tokio::task::spawn_blocking(move || {
            let dir = tempfile::TempDir::new().unwrap();
            let paths = crate::RuntimePaths::with_defaults(dir.path().to_path_buf());
            let log = crate::SourceLog::start(&paths, crate::RunKind::Plain, None);
            let message = poll_brave_recorded(
                &mut BraveSearchLog::new(),
                false,
                Some(&synthetic_key("key")),
                &uri,
                Some(&PollLog::new(log.clone())),
            );
            assert!(matches!(message, Msg::SourcePollFailed { .. }));
            log.flush().unwrap();
            let file = std::fs::read_dir(dir.path())
                .unwrap()
                .next()
                .unwrap()
                .unwrap();
            serde_json::from_str(&std::fs::read_to_string(file.path()).unwrap()).unwrap()
        })
        .await
        .unwrap();
        assert_eq!(line["request"], "accepted");
        assert_eq!(line["answer"], "unreadable");
    }

    fn poll_without_key(search_log: &mut BraveSearchLog, force_search: bool) -> Msg {
        poll_brave(search_log, force_search, None, "http://127.0.0.1:1")
    }

    #[tokio::test]
    async fn poll_sends_the_supplied_brave_key_in_the_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("X-Subscription-Token", "synthetic-brave-poll-key"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .expect(1)
            .mount(&server)
            .await;
        let url = server.uri();
        let message = tokio::task::spawn_blocking(move || {
            let key = synthetic_key("synthetic-brave-poll-key");
            poll_brave(&mut BraveSearchLog::new(), false, Some(&key), &url)
        })
        .await
        .unwrap();
        assert!(matches!(message, Msg::SourcePollCompleted { .. }));
    }

    #[tokio::test]
    async fn brave_poll_failure_and_log_use_a_short_scrubbed_single_line() {
        const KEY: &str = "synthetic-brave-echo-sentinel";
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("X-Subscription-Token", KEY))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(format!("invalid\r\n\ttoken {KEY}\n{}", "é".repeat(220))),
            )
            .expect(1)
            .mount(&server)
            .await;
        let url = server.uri();
        let (message, logs) = tokio::task::spawn_blocking(move || {
            let key = synthetic_key(KEY);
            crate::test_logs::capture(|| {
                poll_brave(&mut BraveSearchLog::new(), false, Some(&key), &url)
            })
        })
        .await
        .unwrap();
        let Msg::SourcePollFailed { source_id, error } = message else {
            panic!("expected SourcePollFailed");
        };
        assert_eq!(source_id, brave_test_id());
        let start = "invalid token <redacted> ";
        let expected = format!("{start}{}", "é".repeat(200 - start.len()));
        assert_eq!(
            error,
            format!("Brave API HTTP 401 Unauthorized (check the Brave API key): {expected}")
        );
        assert!(!error.contains(KEY));
        assert!(logs
            .iter()
            .any(|line| line.ends_with(&format!("fetch failed for brave-test: {error}"))));
        assert!(logs.iter().all(|line| !line.contains(KEY)));
    }

    #[test]
    fn handle_brave_poll_fails_with_missing_stored_key() {
        let mut search_log = BraveSearchLog::new();
        match poll_without_key(&mut search_log, false) {
            harvester_core::Msg::SourcePollFailed { source_id, error } => {
                assert_eq!(source_id, brave_test_id());
                assert_eq!(
                    error,
                    "Brave Search key not found in Credential Manager (Harvester/BraveSearch)"
                );
            }
            other => panic!("expected SourcePollFailed, got {other:?}"),
        }
        assert_eq!(
            search_log,
            BraveSearchLog::new(),
            "a failed search must not delay the next attempt"
        );
    }

    #[test]
    fn handle_brave_poll_skips_source_searched_recently_even_without_key() {
        let mut search_log = BraveSearchLog::new();
        let searched = chrono::Utc::now() - chrono::Duration::hours(3);
        search_log.record_success(&brave_test_id(), searched);

        match poll_without_key(&mut search_log, false) {
            harvester_core::Msg::SourcePollSkipped {
                source_id,
                kind,
                reason,
            } => {
                assert_eq!(source_id, brave_test_id());
                assert_eq!(kind, SourceKind::Brave);
                assert!(reason.starts_with("searched 3 hours ago"), "{reason}");
            }
            other => panic!("expected SourcePollSkipped, got {other:?}"),
        }
    }

    #[test]
    fn handle_brave_poll_searches_again_after_the_interval() {
        let mut search_log = BraveSearchLog::new();
        let searched = chrono::Utc::now()
            - chrono::Duration::hours(harvester_engine::BRAVE_MIN_SEARCH_INTERVAL_HOURS + 1);
        search_log.record_success(&brave_test_id(), searched);

        let msg = poll_brave(
            &mut search_log,
            false,
            Some(&synthetic_key("key")),
            "invalid URL",
        );
        assert!(
            matches!(&msg, Msg::SourcePollFailed { error, .. } if error.contains("relative URL")),
            "expected a search attempt, got {msg:?}"
        );
    }

    #[test]
    fn forced_brave_poll_ignores_a_recent_search() {
        let mut search_log = BraveSearchLog::new();
        search_log.record_success(&brave_test_id(), chrono::Utc::now());

        let msg = poll_brave(
            &mut search_log,
            true,
            Some(&synthetic_key("key")),
            "invalid URL",
        );
        assert!(
            matches!(&msg, Msg::SourcePollFailed { error, .. } if error.contains("relative URL")),
            "expected a search attempt, got {msg:?}"
        );
    }

    #[test]
    fn the_monthly_ceiling_skips_even_a_forced_search() {
        let mut search_log = BraveSearchLog::new();
        for _ in 0..harvester_engine::BRAVE_MONTHLY_LIMIT {
            search_log.record_success(&brave_test_id(), chrono::Utc::now());
        }

        let msg = poll_brave(
            &mut search_log,
            true,
            Some(&synthetic_key("key")),
            "invalid URL",
        );
        assert!(
            matches!(&msg, Msg::SourcePollSkipped { reason, .. } if reason.contains("1000 searches this month")),
            "expected a skipped source, got {msg:?}"
        );
    }

    #[tokio::test]
    async fn a_paid_search_with_an_unreadable_answer_counts_towards_the_month() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let uri = server.uri();
        tokio::task::spawn_blocking(move || {
            let mut search_log = BraveSearchLog::new();
            for _ in 1..harvester_engine::BRAVE_MONTHLY_LIMIT {
                search_log.record_success(&brave_test_id(), chrono::Utc::now());
            }
            let key = synthetic_key("key");
            let paid = poll_brave(&mut search_log, true, Some(&key), &uri);
            assert!(matches!(paid, Msg::SourcePollFailed { .. }), "{paid:?}");
            let next = poll_brave(&mut search_log, true, Some(&key), &uri);
            assert!(matches!(next, Msg::SourcePollSkipped { .. }), "{next:?}");
        })
        .await
        .unwrap();
    }
}
