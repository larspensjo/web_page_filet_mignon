//! Reading the reply from the chat endpoint: text, refusals and token use.

use serde::Deserialize;

use super::OpenAiProvider;
use crate::types::{FinishReason, LlmError, LlmResponse, ModelId, ProviderKind, TokenUsage};

impl OpenAiProvider {
    pub(super) fn parse_response_body(bytes: &[u8]) -> Result<LlmResponse, LlmError> {
        let parsed: OpenAiChatResponse =
            serde_json::from_slice(bytes).map_err(|err| LlmError::UnreadableReply {
                detail: format!("response parse failure: {err}"),
            })?;

        let choice = parsed
            .choices
            .first()
            .ok_or_else(|| LlmError::UnreadableReply {
                detail: "response missing choices".to_string(),
            })?;

        let finish_reason = Self::finish_reason(choice.finish_reason.as_deref());
        let content =
            choice
                .message
                .extract_text()
                .map_err(|detail| LlmError::InvalidResponse {
                    detail: append_finish_reason(detail, choice.finish_reason.as_deref()),
                })?;

        let details = parsed.usage.prompt_tokens_details.unwrap_or_default();
        let usage = TokenUsage::new(
            parsed.usage.prompt_tokens.unwrap_or(0),
            parsed.usage.completion_tokens.unwrap_or(0),
        )
        .with_cached_input_tokens(details.cached_tokens.unwrap_or(0))
        .with_cache_write_tokens(details.cache_write_tokens.unwrap_or(0));
        let model_id = ModelId::new(ProviderKind::OpenAi, parsed.model);

        Ok(LlmResponse::new(content, usage, model_id, finish_reason))
    }

    fn finish_reason(reason: Option<&str>) -> FinishReason {
        match reason {
            Some("stop") => FinishReason::Stop,
            Some("length") => FinishReason::MaxTokens,
            Some("max_tokens") => FinishReason::MaxTokens,
            Some("content_filter") => FinishReason::ContentFilter,
            _ => FinishReason::Unknown,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct OpenAiChatResponse {
    model: String,
    choices: Vec<OpenAiChoice>,
    #[serde(default)]
    usage: OpenAiUsage,
}

#[derive(Deserialize)]
pub(crate) struct OpenAiChoice {
    message: OpenAiMessage,
    #[serde(rename = "finish_reason")]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct OpenAiMessage {
    #[serde(default)]
    content: Option<OpenAiMessageContent>,
    #[serde(default)]
    refusal: Option<String>,
}

impl OpenAiMessage {
    fn extract_text(&self) -> Result<String, String> {
        let mut text_parts = Vec::new();
        let mut refusals = Vec::new();

        match &self.content {
            Some(OpenAiMessageContent::Text(text)) if !text.is_empty() => {
                text_parts.push(text.clone());
            }
            Some(OpenAiMessageContent::Text(_)) => {}
            Some(OpenAiMessageContent::Parts(parts)) => {
                for part in parts {
                    match part.kind.as_str() {
                        "text" => {
                            if let Some(text) = part.text.as_ref().filter(|text| !text.is_empty()) {
                                text_parts.push(text.clone());
                            }
                        }
                        "refusal" => {
                            if let Some(refusal) =
                                part.refusal.as_ref().filter(|text| !text.is_empty())
                            {
                                refusals.push(refusal.clone());
                            }
                        }
                        _ => {}
                    }
                }
            }
            None => {}
        }

        let joined = text_parts.join("");
        if !joined.trim().is_empty() {
            return Ok(joined);
        }

        if let Some(refusal) = self
            .refusal
            .as_ref()
            .filter(|text| !text.trim().is_empty())
            .cloned()
            .or_else(|| refusals.into_iter().find(|text| !text.trim().is_empty()))
        {
            return Err(format!("assistant refusal: {refusal}"));
        }

        Err("choice missing content".to_string())
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum OpenAiMessageContent {
    Text(String),
    Parts(Vec<OpenAiContentPart>),
}

#[derive(Deserialize)]
pub(crate) struct OpenAiContentPart {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct OpenAiPromptTokensDetails {
    #[serde(default)]
    cached_tokens: Option<u32>,
    #[serde(default)]
    cache_write_tokens: Option<u32>,
}

#[derive(Deserialize, Default)]
pub(crate) struct OpenAiUsage {
    #[serde(rename = "prompt_tokens")]
    prompt_tokens: Option<u32>,
    #[serde(rename = "completion_tokens")]
    completion_tokens: Option<u32>,
    #[serde(default)]
    prompt_tokens_details: Option<OpenAiPromptTokensDetails>,
}

fn append_finish_reason(detail: String, finish_reason: Option<&str>) -> String {
    match finish_reason {
        Some(reason) if !reason.is_empty() => format!("{detail} (finish_reason={reason})"),
        _ => detail,
    }
}

#[cfg(test)]
mod tests;
