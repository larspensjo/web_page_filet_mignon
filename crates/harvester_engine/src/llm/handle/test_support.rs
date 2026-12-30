//! A worker configuration with a mock provider, for the tests in this module.

use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
};

use super::LlmConfig;
use crate::llm::{
    mock_provider::MockLlmProvider,
    pricing::PricingRegistry,
    prompt::PromptRegistry,
    quota::LlmQuotas,
    types::{ModelId, ProviderKind},
    OPENAI_MODEL_GPT_4O_MINI,
};

pub(super) fn test_llm_config() -> LlmConfig {
    let provider = Arc::new(MockLlmProvider::new());
    let registry = Arc::new(RwLock::new(PromptRegistry::with_defaults()));
    {
        LlmConfig {
            provider,
            default_model: ModelId::new(ProviderKind::OpenAi, OPENAI_MODEL_GPT_4O_MINI),
            triage_model: None,
            summary_model: None,
            signal_candidate_model: None,
            registry,
            quotas: LlmQuotas::default(),
            output_dir: PathBuf::from("."),
            pricing: PricingRegistry::with_defaults(),
            max_input_bytes: 100_000,
            timestamp_utc: Arc::new(|| "2026-01-01T00:00:00Z".to_string()),
            session_id: "test-session".to_string(),
            replay_write_observer: None,
            max_concurrent_requests: 1,
            retry_delays: Default::default(),
        }
    }
}
