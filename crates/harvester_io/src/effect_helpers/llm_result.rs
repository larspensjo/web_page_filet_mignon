//! Turns what the AI worker reports into messages for the rest of Harvester.

use harvester_core::{LlmQuotaUsage, LlmResultKind, Msg, SystemFailureReason};
use harvester_engine::llm::handle::FailureCause;
use harvester_engine::llm::{LlmCompletionError, LlmError, LlmEvent, LlmRunMetadata};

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
