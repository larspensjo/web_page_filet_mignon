//! Why a request failed, and whether the cause is the system, the content or a limit.

use serde::{Deserialize, Serialize};

use crate::llm::{prompt::PromptId, run_metadata::LlmFailureMetadata, types::LlmError};

/// Typed error categories surfaced by the worker.
#[derive(Debug)]
pub enum LlmCompletionError {
    WorkerFault {
        stopping: bool,
    },
    ProviderError {
        error: LlmError,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    ValidationFailed {
        reason: String,
        raw_response: String,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    QuotaExhausted {
        description: String,
        origin: QuotaOrigin,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    PromptNotFound {
        prompt_id: PromptId,
    },
    PersistenceFailed {
        detail: String,
        failure_metadata: Option<LlmFailureMetadata>,
    },
    InputTooLarge {
        size: usize,
        limit: usize,
    },
    TemplateRenderFailed {
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCause {
    System(SystemFailureKind),
    Content,
    AccessRefused,
    RateLimited,
    Quota,
}

/// Safe to display at run scope. Provider bodies belong only to the request detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemFailureKind {
    Http(u16),
    Network,
    Timeout,
    UnreadableReply,
    Configuration,
    Persistence,
    WorkerFault,
}

impl std::fmt::Display for SystemFailureKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(status) => write!(f, "HTTP {status}"),
            Self::Network => f.write_str("network failure"),
            Self::Timeout => f.write_str("request timed out"),
            Self::UnreadableReply => f.write_str("unreadable provider reply"),
            Self::Configuration => f.write_str("configuration problem"),
            Self::Persistence => f.write_str("result could not be saved"),
            Self::WorkerFault => f.write_str("AI worker fault"),
        }
    }
}

impl LlmCompletionError {
    pub fn failure_cause(&self) -> FailureCause {
        use FailureCause::*;
        use SystemFailureKind as Kind;
        match self {
            Self::WorkerFault { .. } => System(Kind::WorkerFault),
            Self::PersistenceFailed { .. } => System(Kind::Persistence),
            Self::PromptNotFound { .. } | Self::TemplateRenderFailed { .. } => {
                System(Kind::Configuration)
            }
            Self::InputTooLarge { .. } | Self::ValidationFailed { .. } => Content,
            Self::QuotaExhausted { .. } => Quota,
            Self::ProviderError { error, .. } => match error {
                LlmError::AuthenticationFailed
                | LlmError::Http {
                    status: 401 | 403, ..
                } => AccessRefused,
                LlmError::RateLimited { .. } | LlmError::Http { status: 429, .. } => RateLimited,
                LlmError::QuotaExhausted { .. } => Quota,
                LlmError::Http {
                    status: status @ (404 | 408 | 500..=599),
                    ..
                } => System(Kind::Http(*status)),
                LlmError::Network { .. } => System(Kind::Network),
                LlmError::Timeout => System(Kind::Timeout),
                LlmError::UnreadableReply { .. } => System(Kind::UnreadableReply),
                LlmError::Configuration { .. } => System(Kind::Configuration),
                LlmError::Http { .. }
                | LlmError::ContentFiltered
                | LlmError::InvalidResponse { .. } => Content,
            },
        }
    }
}

/// Where a quota-exhausted stop originated. Provider = the LLM vendor refused
/// the call (e.g. OpenAI insufficient_quota / out of credits). SessionBudget =
/// Harvester's own per-run call/token/cost limit tripped (name kept for compatibility).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuotaOrigin {
    Provider,
    SessionBudget,
}

pub(super) fn map_provider_failure(
    err: LlmError,
    failure_metadata: LlmFailureMetadata,
) -> LlmCompletionError {
    match err {
        LlmError::QuotaExhausted { description } => LlmCompletionError::QuotaExhausted {
            description: format!("provider quota exhausted: {description}"),
            origin: QuotaOrigin::Provider,
            failure_metadata: Some(failure_metadata),
        },
        other => LlmCompletionError::ProviderError {
            error: other,
            failure_metadata: Some(failure_metadata),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::OPENAI_MODEL_GPT_4O_MINI;

    fn stub_failure_metadata() -> LlmFailureMetadata {
        LlmFailureMetadata {
            rate_limit_retries: 0,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: 1,
            resolved_model: Some(OPENAI_MODEL_GPT_4O_MINI.to_string()),
            input_bytes: 100,
            wall_ms: Some(50),
            timestamp_utc: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn failure_cause_table() {
        use FailureCause::*;
        use LlmCompletionError as E;
        use SystemFailureKind as Kind;
        let provider = |error| E::ProviderError {
            error,
            failure_metadata: None,
        };
        for (status, cause) in [
            (400, Content),
            (401, AccessRefused),
            (403, AccessRefused),
            (404, System(Kind::Http(404))),
            (408, System(Kind::Http(408))),
            (413, Content),
            (422, Content),
            (429, RateLimited),
            (499, Content),
            (500, System(Kind::Http(500))),
            (501, System(Kind::Http(501))),
            (503, System(Kind::Http(503))),
            (599, System(Kind::Http(599))),
        ] {
            assert_eq!(
                provider(LlmError::Http {
                    status,
                    body: String::new()
                })
                .failure_cause(),
                cause,
                "HTTP {status}"
            );
        }
        for (error, cause) in [
            (provider(LlmError::AuthenticationFailed), AccessRefused),
            (
                provider(LlmError::RateLimited {
                    retry_after_secs: None,
                }),
                RateLimited,
            ),
            (
                provider(LlmError::QuotaExhausted {
                    description: String::new(),
                }),
                Quota,
            ),
            (provider(LlmError::Timeout), System(Kind::Timeout)),
            (
                provider(LlmError::Network {
                    detail: String::new(),
                }),
                System(Kind::Network),
            ),
            (
                provider(LlmError::Configuration {
                    detail: String::new(),
                }),
                System(Kind::Configuration),
            ),
            (
                provider(LlmError::UnreadableReply {
                    detail: String::new(),
                }),
                System(Kind::UnreadableReply),
            ),
            (
                provider(LlmError::InvalidResponse {
                    detail: String::new(),
                }),
                Content,
            ),
            (provider(LlmError::ContentFiltered), Content),
            (
                E::WorkerFault { stopping: false },
                System(Kind::WorkerFault),
            ),
            (E::WorkerFault { stopping: true }, System(Kind::WorkerFault)),
            (
                E::PromptNotFound {
                    prompt_id: PromptId::ArticleTriage,
                },
                System(Kind::Configuration),
            ),
            (
                E::PersistenceFailed {
                    detail: String::new(),
                    failure_metadata: None,
                },
                System(Kind::Persistence),
            ),
            (
                E::TemplateRenderFailed {
                    detail: String::new(),
                },
                System(Kind::Configuration),
            ),
            (E::InputTooLarge { size: 2, limit: 1 }, Content),
            (
                E::ValidationFailed {
                    reason: String::new(),
                    raw_response: String::new(),
                    failure_metadata: None,
                },
                Content,
            ),
            (
                E::QuotaExhausted {
                    description: String::new(),
                    origin: QuotaOrigin::SessionBudget,
                    failure_metadata: None,
                },
                Quota,
            ),
        ] {
            assert_eq!(error.failure_cause(), cause, "{error:?}");
        }
    }

    #[test]
    fn provider_quota_error_maps_to_quota_exhausted_with_provider_origin() {
        let metadata = stub_failure_metadata();
        let mapped = map_provider_failure(
            LlmError::QuotaExhausted {
                description: "billing hard limit reached".to_string(),
            },
            metadata,
        );
        match mapped {
            LlmCompletionError::QuotaExhausted {
                description,
                origin,
                failure_metadata,
            } => {
                assert!(description.contains("billing hard limit reached"));
                assert_eq!(origin, QuotaOrigin::Provider);
                assert!(failure_metadata.is_some());
            }
            other => panic!("expected QuotaExhausted, got {other:?}"),
        }
    }

    #[test]
    fn rate_limited_error_stays_provider_error() {
        let mapped = map_provider_failure(
            LlmError::RateLimited {
                retry_after_secs: None,
            },
            stub_failure_metadata(),
        );
        assert!(matches!(
            mapped,
            LlmCompletionError::ProviderError {
                error: LlmError::RateLimited { .. },
                ..
            }
        ));
    }

    #[test]
    fn http_error_stays_provider_error() {
        let mapped = map_provider_failure(
            LlmError::Http {
                status: 500,
                body: "boom".to_string(),
            },
            stub_failure_metadata(),
        );
        assert!(matches!(mapped, LlmCompletionError::ProviderError { .. }));
    }
}
