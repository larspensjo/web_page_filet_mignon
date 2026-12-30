//! Turns a request into the exact message sent to the provider: model, prompt and settings.

use super::{LlmCompletionCommand, LlmCompletionError, LlmConfig};
use crate::llm::{
    prompt::{
        is_draft_version, render_template, PromptId, PromptTemplateOwned, PromptVersion,
        TemplateVars,
    },
    types::{ChatMessage, ChatRole, LlmRequest, ModelId},
};

/// Fully rendered synchronous completion request.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedCompletion {
    pub model: ModelId,
    pub system_message: String,
    pub user_message: String,
    pub request: LlmRequest,
    pub prompt_version: PromptVersion,
}

/// Resolves a model and renders a completion request without performing I/O.
///
/// The returned request is the one used by the synchronous worker and is safe
/// to embed unchanged in an OpenAI Batch JSONL line.
#[allow(clippy::result_large_err)]
pub fn prepare_completion(
    command: &LlmCompletionCommand,
    config: &LlmConfig,
) -> Result<PreparedCompletion, LlmCompletionError> {
    let model = resolve_model(command.prompt_id, config);
    let (template, prompt_version) =
        fetch_prompt_template(config, command.prompt_id, command.prompt_version).ok_or(
            LlmCompletionError::PromptNotFound {
                prompt_id: command.prompt_id,
            },
        )?;
    let system_template = template.system_template;
    let user_template = template.user_template;
    let mut vars = TemplateVars::new();
    vars.set_document("content", &command.input_content);
    let context_text = command
        .context
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    vars.insert("context".to_string(), context_text);
    for (key, value) in &command.context {
        vars.insert(key.clone(), value.clone());
    }
    for (key, value) in &command.extra_template_vars {
        vars.insert(key.clone(), value.clone());
    }
    let rendered = vars.to_map();
    let system_message = render_template(&system_template, &rendered).map_err(|err| {
        LlmCompletionError::TemplateRenderFailed {
            detail: format!("system template: {err}"),
        }
    })?;
    let user_message = render_template(&user_template, &rendered).map_err(|err| {
        LlmCompletionError::TemplateRenderFailed {
            detail: format!("user template: {err}"),
        }
    })?;
    let mut request = LlmRequest::new(
        model.clone(),
        vec![
            ChatMessage::new(ChatRole::System, system_message.clone()),
            ChatMessage::new(ChatRole::User, user_message.clone()),
        ],
    )
    .with_json_response();
    // Luna defaults to medium effort. Preserve the existing triage budget.
    if command.prompt_id == PromptId::ArticleTriage
        && model.provider() == crate::llm::ProviderKind::OpenAi
        && model.model_name() == crate::llm::OPENAI_MODEL_GPT_6_LUNA
    {
        request = request.without_reasoning();
    }
    Ok(PreparedCompletion {
        model,
        system_message,
        user_message,
        request,
        prompt_version,
    })
}

/// Resolve the model for a request.
///
/// Precedence (highest to lowest):
/// 1. Per-prompt-id stage model if configured.
/// 2. `config.default_model` — unconditional fallback.
fn resolve_model(prompt_id: PromptId, config: &LlmConfig) -> ModelId {
    match prompt_id {
        PromptId::ArticleTriage => config
            .triage_model
            .as_ref()
            .unwrap_or(&config.default_model)
            .clone(),
        PromptId::ArticleSummary => config
            .summary_model
            .as_ref()
            .unwrap_or(&config.default_model)
            .clone(),
        PromptId::ArticleSignalCandidate => config
            .signal_candidate_model
            .as_ref()
            .or(config.summary_model.as_ref())
            .unwrap_or(&config.default_model)
            .clone(),
    }
}

fn fetch_prompt_template(
    config: &LlmConfig,
    prompt_id: PromptId,
    prompt_version: Option<PromptVersion>,
) -> Option<(PromptTemplateOwned, PromptVersion)> {
    let registry = config.registry.read().unwrap();
    if let Some(version) = prompt_version {
        if is_draft_version(version) {
            return None;
        }
        return registry
            .get(prompt_id, version)
            .map(|template| (PromptTemplateOwned::from(template), version));
    }

    registry
        .active(prompt_id)
        .map(|template| (PromptTemplateOwned::from(template), template.version))
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use super::super::test_support::test_llm_config;
    use super::*;
    use crate::llm::{
        mock_provider::MockLlmProvider, types::ProviderKind, LlmCommand, LlmEvent, LlmHandle,
    };

    /// Simulate the TemplateVars construction that handle_completion_concurrent does,
    /// then verify that extra_template_vars are NOT folded into {{context}}.
    #[test]
    fn extra_template_vars_not_in_context_block() {
        let context: Vec<(String, String)> = vec![("analyst".to_string(), "finance".to_string())];
        let extra_template_vars: Vec<(String, String)> =
            vec![("article_url".to_string(), "old summary content".to_string())];

        // Replicate the logic in handle_completion_concurrent
        let mut vars = TemplateVars::new();
        vars.set_document("content", "some article text");
        let context_text = context
            .iter()
            .map(|(k, v)| format!("{}: {}", k, v))
            .collect::<Vec<_>>()
            .join("\n");
        vars.insert("context".to_string(), context_text);
        for (key, value) in context.iter() {
            vars.insert(key.clone(), value.clone());
        }
        for (key, value) in extra_template_vars.iter() {
            vars.insert(key.clone(), value.clone());
        }
        let rendered = vars.to_map();

        // {{context}} must NOT contain the extra var value
        let context_rendered = render_template("{{context}}", &rendered).unwrap();
        assert!(
            !context_rendered.contains("old summary content"),
            "extra_template_vars must not appear inside {{{{context}}}}: got {:?}",
            context_rendered
        );

        // {{article_url}} must render the extra var value
        let pb_rendered = render_template("{{article_url}}", &rendered).unwrap();
        assert_eq!(pb_rendered, "old summary content");
    }

    #[test]
    fn worker_request_matches_prepare_completion() {
        let output_dir = tempfile::TempDir::new().unwrap();
        let provider = Arc::new(MockLlmProvider::new());
        provider.queue_json_success(
            r#"{"category":"Technology","priority":2,"tags":["ai"],"rationale":"relevant"}"#,
        );
        let mut config = test_llm_config();
        config.provider = provider.clone();
        config.output_dir = output_dir.path().to_path_buf();
        config
            .registry
            .write()
            .unwrap()
            .register(crate::llm::PromptTemplate {
                id: PromptId::ArticleTriage,
                system_template: "Classify for {{audience}}",
                user_template: "{{content}}\n{{context}}",
                version: 17,
                description: "fixture",
                expected_format: "json",
            });
        config
            .registry
            .write()
            .unwrap()
            .set_active(PromptId::ArticleTriage, 17);
        let command = LlmCompletionCommand {
            request_id: 41,
            prompt_id: PromptId::ArticleTriage,
            prompt_version: None,
            input_content: "A compact article body".to_string(),
            context: vec![("audience".to_string(), "engineers".to_string())],
            extra_template_vars: Vec::new(),
        };
        let prepared = prepare_completion(&command, &config).unwrap();
        let handle = LlmHandle::new(config);
        let events = handle.event_receiver();
        handle
            .send(LlmCommand::Complete(Box::new(command)))
            .unwrap();
        loop {
            if matches!(
                events.lock().unwrap().recv_timeout(Duration::from_secs(5)),
                Ok(LlmEvent::Completed { request_id: 41, .. })
            ) {
                break;
            }
        }
        handle.drain_and_stop();

        let recorded = provider.recorded_requests();
        assert_eq!(recorded, vec![prepared.request.clone()]);
        assert_eq!(
            prepared.request.messages()[0].content(),
            prepared.system_message
        );
        assert_eq!(
            prepared.request.messages()[1].content(),
            prepared.user_message
        );
    }

    #[test]
    fn signal_candidate_falls_back_to_summary_model_then_default() {
        let mut cfg = test_llm_config();
        cfg.default_model = ModelId::new(ProviderKind::OpenAi, "gpt-default");
        cfg.summary_model = Some(ModelId::new(ProviderKind::OpenAi, "gpt-summary"));
        cfg.signal_candidate_model = None;

        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-summary");

        cfg.summary_model = None;
        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-default");

        cfg.signal_candidate_model = Some(ModelId::new(ProviderKind::OpenAi, "gpt-signal"));
        let m = resolve_model(PromptId::ArticleSignalCandidate, &cfg);
        assert_eq!(m.model_name(), "gpt-signal");
    }
}
