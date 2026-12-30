//! The stand-in AI service, with a failure for each fault mode.

use std::sync::Arc;

use openai_provider_kit::{LlmError, LlmProvider, LlmRequest, LlmResponse};

use crate::replay_support::canned_prompt_kind;

pub(super) struct ContractProvider {
    pub(super) canned: Arc<dyn LlmProvider>,
    pub(super) fail_scoring: bool,
    pub(super) quota_halt: bool,
    pub(super) cross_budget_on_scoring: bool,
    pub(super) refuse_key: bool,
    pub(super) outage: bool,
    pub(super) invalid_triage: bool,
    pub(super) article_one_http_error: Option<u16>,
}

#[async_trait::async_trait]
impl LlmProvider for ContractProvider {
    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse, LlmError> {
        if self.outage {
            return Err(LlmError::Http {
                status: 503,
                body: "outage".into(),
            });
        }
        if self.refuse_key {
            return Err(LlmError::AuthenticationFailed);
        }
        if let Some(status) = self.article_one_http_error {
            if canned_prompt_kind(request) == "ArticleTriage"
                && request
                    .messages()
                    .iter()
                    .any(|m| m.content().contains("for article 1."))
            {
                return Err(LlmError::Http {
                    status,
                    body: "isolated article failure".into(),
                });
            }
        }
        if self.invalid_triage && canned_prompt_kind(request) == "ArticleTriage" {
            let valid = self.canned.complete(request).await?;
            return Ok(LlmResponse::new(
                "{}",
                valid.usage(),
                valid.model_id().clone(),
                valid.finish_reason(),
            ));
        }
        if self.quota_halt {
            return Err(LlmError::QuotaExhausted {
                description: "canned quota halt".into(),
            });
        }
        if self.fail_scoring && canned_prompt_kind(request) == "ArticleSignalCandidate" {
            return Err(LlmError::InvalidResponse {
                detail: "canned scoring failure".into(),
            });
        }
        let response = self.canned.complete(request).await?;
        if self.cross_budget_on_scoring && canned_prompt_kind(request) == "ArticleSignalCandidate" {
            // Cross the default output limit on the last response, with no later refusal.
            return Ok(LlmResponse::new(
                response.content(),
                openai_provider_kit::TokenUsage::new(10, 500_000),
                response.model_id().clone(),
                response.finish_reason(),
            ));
        }
        Ok(response)
    }

    fn provider_name(&self) -> &str {
        "archive-contract-canned"
    }
}
