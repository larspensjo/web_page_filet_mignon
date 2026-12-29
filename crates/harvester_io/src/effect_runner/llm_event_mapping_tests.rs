//! How model events become reducer messages.

use super::*;
use crate::effect_helpers::map_llm_event;
use harvester_engine::llm::OPENAI_MODEL_GPT_4O_MINI;

// --- map_llm_event failure metadata propagation tests ---

fn make_failure_metadata() -> harvester_engine::llm::run_metadata::LlmFailureMetadata {
    use harvester_engine::llm::run_metadata::LlmFailureMetadata;
    LlmFailureMetadata {
        rate_limit_retries: 0,
        prompt_id: PromptId::ArticleTriage,
        prompt_version: 1,
        resolved_model: Some(OPENAI_MODEL_GPT_4O_MINI.to_string()),
        input_bytes: 100,
        wall_ms: Some(200),
        timestamp_utc: "2026-02-15T00:00:00Z".to_string(),
    }
}

#[test]
fn map_llm_event_validation_failed_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::ValidationFailed {
            reason: "bad json".to_string(),
            raw_response: "{}".to_string(),
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "ValidationFailed with metadata should propagate it"
        );
        assert!(!metadata.unwrap().parse_ok);
    } else {
        panic!("expected LlmCompleted");
    }
}

#[test]
fn map_llm_event_quota_exhausted_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::QuotaExhausted {
            description: "rate limited".to_string(),
            origin: harvester_engine::llm::QuotaOrigin::SessionBudget,
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "QuotaExhausted with metadata should propagate it"
        );
    } else {
        panic!("expected LlmCompleted");
    }
}

#[test]
fn map_llm_event_persistence_failed_with_metadata_propagates_it() {
    let failure_metadata = make_failure_metadata();
    let event = LlmEvent::Completed {
        request_id: 1,
        result: Err(LlmCompletionError::PersistenceFailed {
            detail: "disk full".to_string(),
            failure_metadata: Some(failure_metadata),
        }),
    };
    let msg = map_llm_event(event);
    if let Msg::LlmCompleted { metadata, .. } = msg {
        assert!(
            metadata.is_some(),
            "PersistenceFailed with metadata should propagate it"
        );
    } else {
        panic!("expected LlmCompleted");
    }
}

#[test]
fn map_llm_event_usage_updated_dispatches_quota_usage() {
    let budget_exceeded = Some(harvester_engine::llm::RunBudgetExceeded::Cost);
    let event = LlmEvent::UsageUpdated {
        reset_generation: 3,
        budget_exceeded,
        usage: harvester_engine::llm::LlmUsageTotals {
            calls: 37,
            input_tokens: 100,
            output_tokens: 50,
            cost_microdollars: 25,
        },
    };

    let msg = map_llm_event(event);

    assert_eq!(
        msg,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 3,
            budget_exceeded,
            usage: harvester_core::LlmQuotaUsage {
                calls: 37,
                input_tokens: 100,
                output_tokens: 50,
                cost_microdollars: 25,
            }
        }
    );
}
