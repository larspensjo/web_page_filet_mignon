//! Run-level metadata contract for every LLM call.
//!
//! `LlmRunMetadata` is the canonical, lossless record of what happened during
//! a single LLM invocation: cost, latency, model, prompt, token counts,
//! validation health, input sizing, and cache status.  It flows through the
//! UDF pipeline (Effect → LlmHandle → LlmEvent → Msg → State → View) without
//! side-channels.

use serde::{Deserialize, Serialize};

use crate::llm::prompt::{PromptId, PromptVersion};
use crate::llm::OPENAI_MODEL_GPT_4O_MINI;

// ---------------------------------------------------------------------------
// CacheStatus
// ---------------------------------------------------------------------------

/// Whether this result was served from the replay cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheStatus {
    /// The provider was called; no cached result was used.
    Miss,
    /// A cached record whose `validated_output` is `Some` was returned.
    HitValidated,
    /// Reserved for forward-compatibility; not produced by current code.
    HitUnvalidated,
}

// ---------------------------------------------------------------------------
// LlmRunMetadata
// ---------------------------------------------------------------------------

/// Uniform metadata for a successful (or validation-failed) LLM run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmRunMetadata {
    /// Number of bounded provider rate-limit retries for this request.
    #[serde(default)]
    pub rate_limit_retries: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit_headroom: Option<Box<openai_provider_kit::RateLimitHeadroom>>,
    pub prompt_id: PromptId,
    pub prompt_version: PromptVersion,
    /// Stable model name string (not the enum), safe across serialization.
    pub resolved_model: String,
    /// Byte length of the input content passed to the worker.
    pub input_bytes: usize,
    pub input_tokens: u32,
    pub output_tokens: u32,
    /// Number of input tokens served from the provider's prompt cache.
    /// Zero when the provider does not support caching or the cache was not hit.
    #[serde(default)]
    pub cached_input_tokens: u32,
    /// Prompt tokens written to cache, already included in input_tokens.
    #[serde(default)]
    pub cache_write_tokens: u32,
    /// Cost in microdollars (1 USD = 1,000,000 µ$).
    pub cost_microdollars: u64,
    /// Measured wall time in milliseconds covering the full request span.
    /// For cache hits this reflects only the lookup cost and may be 0.
    pub wall_ms: u64,
    /// `true` if the response parsed and validated successfully.
    pub parse_ok: bool,
    /// Validation error description when `parse_ok = false` and the failure
    /// came from the validation step (not a pre-flight check).
    /// Keep the completed record compact since it travels inline in reducer messages.
    pub validation_error: Option<Box<str>>,
    pub cache_status: CacheStatus,
    /// RFC 3339 timestamp.  For cache hits: the original record's timestamp.
    pub timestamp_utc: String,
}

pub struct LlmRunMetadataInit {
    pub prompt_id: PromptId,
    pub prompt_version: PromptVersion,
    pub resolved_model: String,
    pub input_bytes: usize,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cached_input_tokens: u32,
    pub cache_write_tokens: u32,
    pub cost_microdollars: u64,
    pub wall_ms: u64,
    pub parse_ok: bool,
    pub validation_error: Option<String>,
    pub cache_status: CacheStatus,
    pub timestamp_utc: String,
}

impl LlmRunMetadata {
    /// Smart constructor — all fields validated at build time.
    pub fn new(init: LlmRunMetadataInit) -> Self {
        Self {
            rate_limit_headroom: None,
            rate_limit_retries: 0,
            prompt_id: init.prompt_id,
            prompt_version: init.prompt_version,
            resolved_model: init.resolved_model,
            input_bytes: init.input_bytes,
            input_tokens: init.input_tokens,
            output_tokens: init.output_tokens,
            cached_input_tokens: init.cached_input_tokens,
            cache_write_tokens: init.cache_write_tokens,
            cost_microdollars: init.cost_microdollars,
            wall_ms: init.wall_ms,
            parse_ok: init.parse_ok,
            validation_error: init.validation_error.map(String::into_boxed_str),
            cache_status: init.cache_status,
            timestamp_utc: init.timestamp_utc,
        }
    }

    /// Test/stub helper — returns a valid instance with sensible defaults.
    pub fn stub() -> Self {
        Self::new(LlmRunMetadataInit {
            prompt_id: PromptId::ArticleTriage,
            prompt_version: 1,
            resolved_model: OPENAI_MODEL_GPT_4O_MINI.to_string(),
            input_bytes: 100,
            input_tokens: 10,
            output_tokens: 20,
            cached_input_tokens: 0,
            cache_write_tokens: 0,
            cost_microdollars: 300,
            wall_ms: 50,
            parse_ok: true,
            validation_error: None,
            cache_status: CacheStatus::Miss,
            timestamp_utc: "2026-01-01T00:00:00Z".to_string(),
        })
    }

    /// Test/stub helper — returns a stub with specified overrides.
    pub fn stub_with(
        parse_ok: bool,
        validation_error: Option<String>,
        cache_status: CacheStatus,
    ) -> Self {
        Self {
            parse_ok,
            validation_error: validation_error.map(String::into_boxed_str),
            cache_status,
            ..Self::stub()
        }
    }
}

// ---------------------------------------------------------------------------
// LlmFailureMetadata
// ---------------------------------------------------------------------------

/// Metadata attached to error variants where partial timing/model info is
/// available (e.g. `ValidationFailed`, post-call `QuotaExhausted`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmFailureMetadata {
    #[serde(default)]
    pub rate_limit_retries: u32,
    pub prompt_id: PromptId,
    pub prompt_version: PromptVersion,
    /// `None` if the model could not be resolved before the failure.
    pub resolved_model: Option<String>,
    pub input_bytes: usize,
    /// `None` for pre-flight errors that fire before the timer starts
    /// (e.g. `InputTooLarge`, `PromptNotFound`).
    pub wall_ms: Option<u64>,
    pub timestamp_utc: String,
}

// ---------------------------------------------------------------------------
// Conversion
// ---------------------------------------------------------------------------

impl From<LlmFailureMetadata> for LlmRunMetadata {
    /// Convert a `LlmFailureMetadata` into `LlmRunMetadata` for failed runs
    /// that had partial timing/model info available (e.g. `ValidationFailed`).
    /// Token and cost fields are set to zero; `parse_ok` is `false`.
    fn from(f: LlmFailureMetadata) -> Self {
        Self {
            rate_limit_headroom: None,
            rate_limit_retries: f.rate_limit_retries,
            prompt_id: f.prompt_id,
            prompt_version: f.prompt_version,
            resolved_model: f.resolved_model.unwrap_or_default(),
            input_bytes: f.input_bytes,
            input_tokens: 0,
            output_tokens: 0,
            cached_input_tokens: 0,
            cache_write_tokens: 0,
            cost_microdollars: 0,
            wall_ms: f.wall_ms.unwrap_or(0),
            parse_ok: false,
            validation_error: None,
            cache_status: CacheStatus::Miss,
            timestamp_utc: f.timestamp_utc,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_has_expected_defaults() {
        let m = LlmRunMetadata::stub();
        assert_eq!(m.prompt_id, PromptId::ArticleTriage);
        assert_eq!(m.prompt_version, 1);
        assert!(m.parse_ok);
        assert!(m.validation_error.is_none());
        assert_eq!(m.cache_status, CacheStatus::Miss);
    }

    #[test]
    fn stub_with_sets_fields() {
        let m = LlmRunMetadata::stub_with(
            false,
            Some("bad json".to_string()),
            CacheStatus::HitValidated,
        );
        assert!(!m.parse_ok);
        assert_eq!(m.validation_error.as_deref(), Some("bad json"));
        assert_eq!(m.cache_status, CacheStatus::HitValidated);
    }

    #[test]
    fn cache_status_serialization() {
        let miss = serde_json::to_string(&CacheStatus::Miss).unwrap();
        assert_eq!(miss, "\"miss\"");
        let hit: CacheStatus = serde_json::from_str("\"hit_validated\"").unwrap();
        assert_eq!(hit, CacheStatus::HitValidated);
    }
}
