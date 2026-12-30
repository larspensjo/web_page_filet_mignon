//! The request sent to the chat endpoint.

use serde::Serialize;

use super::OpenAiProvider;
use crate::types::{ChatRole, LlmRequest, ResponseFormat};

impl OpenAiProvider {
    fn build_request_body(request: &LlmRequest) -> OpenAiChatCompletionRequest {
        OpenAiChatCompletionRequest::from_llm_request(request)
    }
}

/// Builds the exact JSON object sent to OpenAI's Chat Completions endpoint.
///
/// Serializes the synchronous transport payload.
pub fn openai_chat_completion_body(request: &LlmRequest) -> serde_json::Value {
    serde_json::to_value(OpenAiProvider::build_request_body(request))
        .expect("OpenAI chat completion request must be serializable")
}

#[derive(Serialize)]
struct OpenAiChatCompletionRequest {
    model: String,
    messages: Vec<OpenAiChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_completion_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<OpenAiResponseFormat>,
}

impl OpenAiChatCompletionRequest {
    fn from_llm_request(request: &LlmRequest) -> Self {
        let max_output_tokens = request.max_output_tokens();
        let model_name = request.model().model_name().to_string();
        let use_completion_tokens = prefers_max_completion_tokens(&model_name);
        Self {
            model: model_name,
            messages: request
                .messages()
                .iter()
                .map(|message| OpenAiChatMessage {
                    role: chat_role_to_str(message.role()),
                    content: message.content().to_string(),
                })
                .collect(),
            temperature: request.temperature(),
            reasoning_effort: request.reasoning_disabled().then_some("none"),
            max_tokens: if use_completion_tokens {
                None
            } else {
                max_output_tokens
            },
            max_completion_tokens: if use_completion_tokens {
                max_output_tokens
            } else {
                None
            },
            response_format: OpenAiResponseFormat::from_response_format(request.response_format()),
        }
    }
}

fn prefers_max_completion_tokens(model_name: &str) -> bool {
    let lower = model_name.to_ascii_lowercase();
    lower.starts_with("gpt-5")
        || lower.starts_with("gpt-6")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
}

#[derive(Serialize)]
pub(crate) struct OpenAiChatMessage {
    role: &'static str,
    content: String,
}

fn chat_role_to_str(role: ChatRole) -> &'static str {
    match role {
        ChatRole::System => "system",
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
    }
}

#[derive(Serialize)]
pub(crate) struct OpenAiResponseFormat {
    #[serde(rename = "type")]
    kind: &'static str,
}

impl OpenAiResponseFormat {
    fn from_response_format(format: ResponseFormat) -> Option<Self> {
        match format {
            ResponseFormat::Json => Some(Self {
                kind: "json_object",
            }),
            ResponseFormat::Text => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ChatMessage, ModelId, ProviderKind};

    fn sample_request() -> LlmRequest {
        LlmRequest::new(
            ModelId::new(ProviderKind::OpenAi, "gpt-4.1"),
            vec![
                ChatMessage::new(ChatRole::System, "system prompt"),
                ChatMessage::new(ChatRole::User, "user prompt"),
            ],
        )
    }

    #[test]
    fn request_serialization_matches_openai_api_format() {
        let request = sample_request()
            .with_temperature(0.2)
            .with_max_output_tokens(128)
            .with_json_response();

        let body = OpenAiProvider::build_request_body(&request);
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["model"], "gpt-4.1");
        assert_eq!(json["messages"][0]["role"], "system");
        assert_eq!(json["messages"][0]["content"], "system prompt");
        assert_eq!(json["messages"][1]["role"], "user");
        assert_eq!(json["messages"][1]["content"], "user prompt");
        assert_eq!(json["max_tokens"], 128);
        assert!(json["max_completion_tokens"].is_null());
        assert_eq!(json["response_format"]["type"], "json_object");
        let temperature = json["temperature"].as_f64().unwrap();
        assert!((temperature - 0.2).abs() < 1e-6);
    }

    #[test]
    fn request_serialization_uses_max_completion_tokens_for_gpt5_models() {
        let request = LlmRequest::new(
            ModelId::new(ProviderKind::OpenAi, "gpt-5.4-nano"),
            vec![ChatMessage::new(ChatRole::User, "hello")],
        )
        .with_max_output_tokens(64);

        let body = OpenAiProvider::build_request_body(&request);
        let json = serde_json::to_value(&body).unwrap();

        assert_eq!(json["model"], "gpt-5.4-nano");
        assert_eq!(json["max_completion_tokens"], 64);
        assert!(json["max_tokens"].is_null());
    }
}
