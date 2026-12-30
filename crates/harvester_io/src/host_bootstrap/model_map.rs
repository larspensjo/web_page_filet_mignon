//! Which AI model each kind of request uses.

use std::collections::HashMap;

use harvester_engine::llm::prompt::PromptId;
use harvester_engine::llm::{
    LlmConfig, ModelId, ProviderKind, DEFAULT_SUMMARY_MODEL, DEFAULT_TRIAGE_MODEL,
};

pub fn effective_model_map(config: &LlmConfig) -> HashMap<PromptId, String> {
    resolved_model_map(
        &config.default_model,
        config.triage_model.as_ref(),
        config.summary_model.as_ref(),
        config.signal_candidate_model.as_ref(),
    )
}

pub(super) struct HostPromptModels {
    pub(super) triage: Option<ModelId>,
    pub(super) summary: Option<ModelId>,
    pub(super) signal_candidate: Option<ModelId>,
}

impl Default for HostPromptModels {
    fn default() -> Self {
        Self {
            triage: Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_TRIAGE_MODEL)),
            summary: Some(ModelId::new(ProviderKind::OpenAi, DEFAULT_SUMMARY_MODEL)),
            signal_candidate: None,
        }
    }
}

pub(crate) fn default_effective_model_map() -> HashMap<PromptId, String> {
    let models = HostPromptModels::default();
    resolved_model_map(
        &ModelId::new(ProviderKind::OpenAi, DEFAULT_SUMMARY_MODEL),
        models.triage.as_ref(),
        models.summary.as_ref(),
        models.signal_candidate.as_ref(),
    )
}

fn resolved_model_map(
    default_model: &ModelId,
    triage_model: Option<&ModelId>,
    summary_model: Option<&ModelId>,
    signal_candidate_model: Option<&ModelId>,
) -> HashMap<PromptId, String> {
    let mut map = HashMap::new();

    let triage_model = triage_model
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleTriage, triage_model);

    let summary_name = summary_model
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleSummary, summary_name);

    let signal_candidate_model = signal_candidate_model
        .or(summary_model)
        .unwrap_or(default_model)
        .model_name()
        .to_string();
    map.insert(PromptId::ArticleSignalCandidate, signal_candidate_model);

    map
}
