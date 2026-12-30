//! Checks that a reply has the format its prompt asked for.

use engine_logging::{engine_info, engine_warn};

use crate::llm::{
    prompt::PromptId,
    validation::{validate_summary_with_repairs, validate_triage, ValidationError},
};

pub(super) fn validate_response(
    request_id: u64,
    prompt_id: PromptId,
    content: &str,
) -> Result<String, ValidationError> {
    match prompt_id {
        PromptId::ArticleTriage => {
            let _ = validate_triage(content)?;
            Ok(content.to_string())
        }
        PromptId::ArticleSummary => {
            let (_, repairs) = validate_summary_with_repairs(content)?;
            if repairs.any() {
                engine_info!(
                    "[llm-validation] request_id={} prompt_id={:?} accepted with repairs: empty_entity_names={} extra_key_points={}",
                    request_id,
                    prompt_id,
                    repairs.empty_entity_names,
                    repairs.extra_key_points
                );
            }
            Ok(content.to_string())
        }
        PromptId::ArticleSignalCandidate => {
            let _ = crate::llm::validation::validate_signal_candidate(content)?;
            Ok(content.to_string())
        }
    }
}

pub(super) fn log_validation_failure(
    request_id: u64,
    prompt_id: PromptId,
    error: &ValidationError,
    raw_response_chars: usize,
) {
    match error {
        ValidationError::FieldTooLong {
            field,
            max_chars,
            actual_chars,
        } => {
            engine_warn!(
                "[llm-validation] request_id={} prompt_id={:?} failure=field too long field={} actual_chars={} max_chars={} raw_response_chars={}",
                request_id,
                prompt_id,
                field,
                actual_chars,
                max_chars,
                raw_response_chars
            );
        }
        _ => {
            engine_warn!(
                "[llm-validation] request_id={} prompt_id={:?} failure={} raw_response_chars={}",
                request_id,
                prompt_id,
                error,
                raw_response_chars
            );
        }
    }
}
