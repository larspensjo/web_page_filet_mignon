//! One request from start to finish: budget, provider call, cost, validation and replay record.

use std::{sync::Mutex, time::Instant};

use engine_logging::{engine_error, engine_info, engine_warn};
use serde_json::Value;

use super::failure::map_provider_failure;
use super::reply_validation::{log_validation_failure, validate_response};
use super::retry::{complete_with_retries, ProviderOutcome};
use super::{
    prepare_completion, LlmCompletionCommand, LlmCompletionError, LlmCompletionResult, LlmConfig,
    PreparedCompletion, QuotaOrigin,
};
use crate::llm::{
    quota::LlmQuotaTracker,
    replay::{content_hash, persist_replay_record, ReplayRecord},
    run_metadata::{CacheStatus, LlmFailureMetadata, LlmRunMetadata, LlmRunMetadataInit},
    types::{ModelId, ProviderKind},
};
use crate::persist::PersistError;

fn persist_record_with_observer(
    config: &LlmConfig,
    record: &ReplayRecord,
) -> Result<(), PersistError> {
    let started = Instant::now();
    let path = persist_replay_record(&config.replay_output_dir(), record)?;
    if let Some(observer) = &config.replay_write_observer {
        if let Ok(metadata) = std::fs::metadata(&path) {
            observer(&path, metadata.len(), started.elapsed());
        }
    }
    Ok(())
}

pub(super) fn lock_tracker(
    tracker: &Mutex<LlmQuotaTracker>,
) -> std::sync::MutexGuard<'_, LlmQuotaTracker> {
    tracker
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Reservation<'a> {
    tracker: &'a Mutex<LlmQuotaTracker>,
    outstanding: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if self.outstanding {
            lock_tracker(self.tracker).release_call();
        }
    }
}

// Keep the event's owned error (including validation metadata) intact.
#[allow(clippy::result_large_err)]
pub(super) async fn handle_completion_concurrent(
    command: LlmCompletionCommand,
    config: &LlmConfig,
    quota_tracker: &Mutex<LlmQuotaTracker>,
) -> Result<LlmCompletionResult, LlmCompletionError> {
    if quota_tracker.is_poisoned() {
        return Err(LlmCompletionError::WorkerFault { stopping: true });
    }
    let LlmCompletionCommand {
        request_id,
        prompt_id,
        prompt_version,
        input_content,
        context,
        extra_template_vars,
    } = command;

    // Capture wall clock before any work so the full span is covered.
    let start_at = Instant::now();
    let timestamp_utc = (config.timestamp_utc)();

    let input_bytes = input_content.len();
    let max_bytes = config.max_input_bytes;
    if input_bytes > max_bytes {
        let err = LlmCompletionError::InputTooLarge {
            size: input_bytes,
            limit: max_bytes,
        };
        return Err(err);
    }

    engine_info!(
        "[llm-dispatch] request_id={} prompt_id={:?} bytes={}",
        request_id,
        prompt_id,
        input_bytes
    );

    // Declare outside the lock scope: on unwind unlock before releasing the slot.
    let mut reservation = Reservation {
        tracker: quota_tracker,
        outstanding: false,
    };
    {
        let mut tracker = lock_tracker(quota_tracker);
        if quota_tracker.is_poisoned() {
            return Err(LlmCompletionError::WorkerFault { stopping: true });
        }
        if let Err(failure) = tracker.reserve_call() {
            engine_warn!(
                "[llm-quota] request_id={} rejected=pre-call reason={}",
                request_id,
                failure
            );
            return Err(LlmCompletionError::QuotaExhausted {
                description: failure.to_string(),
                origin: QuotaOrigin::SessionBudget,
                failure_metadata: None,
            });
        }
        reservation.outstanding = true;
        #[cfg(test)]
        if config.session_id == "test-poison-tracker" {
            panic!("test tracker poison");
        }
        engine_info!(
            "[llm-quota] request_id={} pre-call reservation accepted calls={}",
            request_id,
            tracker.totals().calls
        );
    }

    let prepared = prepare_completion(
        &LlmCompletionCommand {
            request_id,
            prompt_id,
            prompt_version,
            input_content: input_content.clone(),
            context,
            extra_template_vars,
        },
        config,
    )?;
    let PreparedCompletion {
        model,
        system_message,
        user_message,
        request,
        prompt_version: version,
    } = prepared;

    let input_hash = content_hash(&input_content);

    engine_info!(
        "[llm-worker] request_id={} model={} start",
        request_id,
        model.model_name()
    );

    let ProviderOutcome {
        result: run_result,
        transient_attempt,
        rate_limit_retries,
    } = complete_with_retries(config, request_id, &request).await;
    let wall_ms = start_at.elapsed().as_millis() as u64;

    if let Err(err) = run_result {
        engine_warn!(
            "[llm-worker] request_id={} provider error={} transient_attempts={} rate_limit_retries={}",
            request_id,
            err,
            transient_attempt,
            rate_limit_retries
        );
        let failure_metadata = LlmFailureMetadata {
            rate_limit_retries,
            prompt_id,
            prompt_version: version,
            resolved_model: Some(model.model_name().to_string()),
            input_bytes,
            wall_ms: Some(wall_ms),
            timestamp_utc: timestamp_utc.clone(),
        };
        return Err(map_provider_failure(err, failure_metadata));
    }

    let response = run_result.unwrap();

    let usage = response.usage();
    let cost = config
        .pricing
        .cost_microdollars(response.model_id().model_name(), &usage);
    if cost == 0 && !config.pricing.is_empty() {
        engine_warn!(
            "[llm-run] WARN missing pricing model={}",
            response.model_id().model_name()
        );
    }

    // Post-call: record actual token/cost usage and check token/cost limits.
    {
        let mut tracker = lock_tracker(quota_tracker);
        let charge =
            tracker.record_call_usage(usage.input_tokens as u64, usage.output_tokens as u64, cost);
        reservation.outstanding = false;
        if let Err(failure) = charge {
            engine_warn!(
                "[llm-quota] request_id={} budget exceeded, keeping response reason={}",
                request_id,
                failure
            );
        }
        let totals = tracker.totals();
        engine_info!(
            "[llm-quota] request_id={} calls={} input={} output={} cost={}",
            request_id,
            totals.calls,
            totals.input_tokens,
            totals.output_tokens,
            totals.cost_microdollars
        );
    }

    let raw_response = response.content().to_string();
    let validation_result = validate_response(request_id, prompt_id, &raw_response);

    let record = ReplayRecord {
        request_id: format!("{}-{request_id}", config.session_id),
        input_content_hash: input_hash.clone(),
        prompt_id,
        prompt_version: version,
        model_id: format_model_identifier(response.model_id()),
        timestamp_utc: timestamp_utc.clone(),
        rendered_system_message: system_message.clone(),
        rendered_user_message: user_message.clone(),
        raw_response: raw_response.clone(),
        usage,
        validated_output: None,
        validation_error: None,
        cost_microdollars: cost,
        wall_ms,
        cache_status: "miss".to_string(),
    };

    match validation_result {
        Ok(validated_output_json) => {
            let validated_output = match serde_json::from_str::<Value>(&validated_output_json) {
                Ok(value) => Some(value),
                Err(err) => {
                    engine_warn!(
                        "[llm-validation] request_id={} prompt_id={:?} serialization failed: {}",
                        request_id,
                        prompt_id,
                        err
                    );
                    None
                }
            };

            let success_record = ReplayRecord {
                validated_output,
                ..record
            };

            if let Err(err) = persist_record_with_observer(config, &success_record) {
                engine_error!(
                    "[llm-replay] request_id={} persist failed: {}",
                    request_id,
                    err
                );
                let failure_metadata = LlmFailureMetadata {
                    rate_limit_retries,
                    prompt_id,
                    prompt_version: version,
                    resolved_model: Some(response.model_id().model_name().to_string()),
                    input_bytes,
                    wall_ms: Some(wall_ms),
                    timestamp_utc: timestamp_utc.clone(),
                };
                return Err(LlmCompletionError::PersistenceFailed {
                    detail: err.to_string(),
                    failure_metadata: Some(failure_metadata),
                });
            }

            let mut metadata = LlmRunMetadata::new(LlmRunMetadataInit {
                prompt_id,
                prompt_version: version,
                resolved_model: response.model_id().model_name().to_string(),
                input_bytes,
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cached_input_tokens: usage.cached_input_tokens,
                cache_write_tokens: usage.cache_write_tokens,
                cost_microdollars: cost,
                wall_ms,
                parse_ok: true,
                validation_error: None,
                cache_status: CacheStatus::Miss,
                timestamp_utc: timestamp_utc.clone(),
            });
            metadata.rate_limit_headroom = response.rate_limit_headroom().cloned().map(Box::new);
            metadata.rate_limit_retries = rate_limit_retries;
            let headroom = metadata.rate_limit_headroom.as_deref();
            engine_info!(
                "[llm-run] request_id={} prompt_id={:?} version={} model={} input_bytes={} input_tokens={} output_tokens={} cached_input_tokens={} cache_write_tokens={} cost_microdollars={} wall_ms={} parse_ok=true cache_status=miss transient_attempts={} rate_limit_retries={} remaining_requests={} remaining_tokens={} limit_requests={} limit_tokens={} reset_requests={} reset_tokens={}",
                request_id, metadata.prompt_id, metadata.prompt_version, metadata.resolved_model,
                metadata.input_bytes, metadata.input_tokens, metadata.output_tokens,
                metadata.cached_input_tokens, metadata.cache_write_tokens, metadata.cost_microdollars, metadata.wall_ms,
                transient_attempt, metadata.rate_limit_retries,
                headroom_field(headroom.and_then(|h| h.remaining_requests)),
                headroom_field(headroom.and_then(|h| h.remaining_tokens)),
                headroom_field(headroom.and_then(|h| h.limit_requests)),
                headroom_field(headroom.and_then(|h| h.limit_tokens)),
                headroom_field(headroom.and_then(|h| h.reset_requests.as_deref())),
                headroom_field(headroom.and_then(|h| h.reset_tokens.as_deref())),
            );

            let result = LlmCompletionResult {
                output_json: validated_output_json,
                metadata,
            };

            Ok(result)
        }
        Err(validation_error) => {
            let reason = validation_error.to_string();
            log_validation_failure(
                request_id,
                prompt_id,
                &validation_error,
                raw_response.chars().count(),
            );

            let failure_record = ReplayRecord {
                validation_error: Some(reason.clone()),
                ..record
            };

            if let Err(err) = persist_record_with_observer(config, &failure_record) {
                engine_error!(
                    "[llm-replay] request_id={} persist failed: {}",
                    request_id,
                    err
                );
                let failure_metadata = LlmFailureMetadata {
                    rate_limit_retries,
                    prompt_id,
                    prompt_version: version,
                    resolved_model: Some(response.model_id().model_name().to_string()),
                    input_bytes,
                    wall_ms: Some(wall_ms),
                    timestamp_utc: timestamp_utc.clone(),
                };
                return Err(LlmCompletionError::PersistenceFailed {
                    detail: err.to_string(),
                    failure_metadata: Some(failure_metadata),
                });
            }

            let failure_metadata = LlmFailureMetadata {
                rate_limit_retries,
                prompt_id,
                prompt_version: version,
                resolved_model: Some(response.model_id().model_name().to_string()),
                input_bytes,
                wall_ms: Some(wall_ms),
                timestamp_utc: timestamp_utc.clone(),
            };
            Err(LlmCompletionError::ValidationFailed {
                reason,
                raw_response,
                failure_metadata: Some(failure_metadata),
            })
        }
    }
}

fn headroom_field(value: Option<impl std::fmt::Display>) -> String {
    // Provider reset strings are untrusted header values; keep each field one token.
    value.map_or_else(
        || "none".into(),
        |v| {
            v.to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("_")
        },
    )
}

fn format_model_identifier(model_id: &ModelId) -> String {
    format!(
        "{}::{}",
        provider_kind_to_str(model_id.provider()),
        model_id.model_name()
    )
}

fn provider_kind_to_str(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAi => "openai",
        ProviderKind::Anthropic => "anthropic",
        ProviderKind::Google => "google",
    }
}
