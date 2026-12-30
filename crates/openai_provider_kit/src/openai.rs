//! The connection to OpenAI.

mod errors;
mod models;
mod rate_limit;
mod reply;
mod request_body;

use std::env;
use std::time::Duration;

use async_trait::async_trait;
use errors::scrub_echo;
use models::{chat_model_ids, OpenAiModelsResponse};
use rate_limit::parse_rate_limit_headroom;
use reqwest::header;

use crate::provider::LlmProvider;
use crate::types::{LlmError, LlmRequest, LlmResponse};

pub use request_body::openai_chat_completion_body;

const HTTP_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone)]
pub struct OpenAiProvider {
    pub(crate) client: reqwest::Client,
    pub(crate) api_key: String,
    pub(crate) base_url: String,
}

impl OpenAiProvider {
    /// Convenience constructor for applications that provision an OpenAI environment variable.
    pub fn from_env() -> Result<Self, LlmError> {
        Self::from_env_var("OPENAI_API_KEY")
    }

    fn from_env_var(name: &str) -> Result<Self, LlmError> {
        let api_key = env::var(name).map_err(|err| LlmError::Configuration {
            detail: format!("{name} missing: {err}"),
        })?;
        if api_key.trim().is_empty() {
            return Err(LlmError::Configuration {
                detail: format!("{name} is empty"),
            });
        }
        Ok(Self::new(api_key))
    }

    pub fn new(api_key: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .expect("failed to build OpenAI HTTP client");

        Self {
            client,
            api_key,
            base_url: "https://api.openai.com/v1".to_string(),
        }
    }

    pub fn with_base_url(mut self, base_url: String) -> Self {
        self.base_url = base_url;
        self
    }

    #[cfg(feature = "reqwest-passthrough")]
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    fn authorization_header(&self) -> Result<header::HeaderValue, LlmError> {
        let mut value = header::HeaderValue::from_str(&format!("Bearer {}", self.api_key))
            .map_err(|_| LlmError::Network {
                detail: "invalid OpenAI authorization header".into(),
            })?;
        value.set_sensitive(true);
        Ok(value)
    }

    fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse, LlmError> {
        let body = serde_json::to_vec(&openai_chat_completion_body(request)).map_err(|err| {
            LlmError::InvalidResponse {
                detail: format!("request serialization failed: {err}"),
            }
        })?;

        let response = self
            .client
            .post(self.endpoint())
            .header(header::AUTHORIZATION, self.authorization_header()?)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(|err| Self::map_reqwest_error(err, &self.api_key))?;

        if !response.status().is_success() {
            return Err(self.refused_reply(response).await);
        }

        let headroom = parse_rate_limit_headroom(response.headers());
        let bytes = response
            .bytes()
            .await
            .map_err(|err| Self::map_reqwest_error(err, &self.api_key))?;
        Self::parse_response_body(&bytes)
            .map(|response| response.with_rate_limit_headroom(headroom))
            .map_err(|error| Self::scrub_reply_error(error, &self.api_key))
    }

    fn provider_name(&self) -> &str {
        "openai"
    }

    async fn list_models(&self) -> Result<Vec<String>, LlmError> {
        let url = format!("{}/models", self.base_url.trim_end_matches('/'));

        let response = self
            .client
            .get(&url)
            .header(header::AUTHORIZATION, self.authorization_header()?)
            .send()
            .await
            .map_err(|err| Self::map_reqwest_error(err, &self.api_key))?;

        if !response.status().is_success() {
            return Err(self.refused_reply(response).await);
        }

        let bytes = response
            .bytes()
            .await
            .map_err(|err| Self::map_reqwest_error(err, &self.api_key))?;

        let parsed: OpenAiModelsResponse =
            serde_json::from_slice(&bytes).map_err(|err| LlmError::InvalidResponse {
                detail: scrub_echo(
                    format!("models response parse failure: {err}"),
                    &self.api_key,
                ),
            })?;

        Ok(chat_model_ids(parsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_env_missing_key_returns_configuration_error() {
        let name = "HARVESTER_TEST_OPENAI_MISSING_1DA06DD4";
        std::env::remove_var(name);
        assert!(matches!(OpenAiProvider::from_env_var(name),
            Err(LlmError::Configuration { detail }) if detail.contains(&format!("{name} missing"))));
    }

    #[test]
    fn from_env_rejects_empty_or_whitespace_key() {
        let name = "HARVESTER_TEST_OPENAI_BLANK_623D8A05";
        std::env::set_var(name, " \t ");
        let result = OpenAiProvider::from_env_var(name);
        std::env::remove_var(name);
        assert!(matches!(result, Err(LlmError::Configuration { detail })
            if detail == format!("{name} is empty")));
    }
}
