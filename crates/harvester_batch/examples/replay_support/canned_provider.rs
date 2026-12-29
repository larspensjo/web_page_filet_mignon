//! The model provider that answers every request without a network.

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use harvester_engine::llm::prompts::register_defaults;
use harvester_engine::llm::{LlmProvider, PromptRegistry};
use harvester_engine::normalize_url_for_dedupe;
use openai_provider_kit::{FinishReason, LlmError, LlmRequest, LlmResponse, TokenUsage};
use serde_json::json;

use super::measurements::Measurements;
use super::HeldArticle;

const MAX_INPUT_BYTES: usize = 100_000;

#[derive(Default)]
pub(super) struct ProviderRoutes {
    prepared_text_to_url: HashMap<String, String>,
    url_to_priority: HashMap<String, u8>,
}

pub(super) fn prepare_provider_routes(articles: &[HeldArticle]) -> Result<ProviderRoutes, String> {
    if articles.is_empty() {
        return Ok(ProviderRoutes::default());
    }
    let scratch =
        tempfile::tempdir().map_err(|error| format!("create replay scratch folder: {error}"))?;
    for article in articles {
        let filename = article
            .path
            .file_name()
            .ok_or_else(|| format!("article path has no filename: {}", article.path.display()))?;
        fs::write(scratch.path().join(filename), &article.markdown)
            .map_err(|error| format!("write replay scratch article: {error}"))?;
    }
    let registry = prompt_registry();
    let guard = registry.read().expect("replay prompt registry");
    let urls = articles.iter().map(|a| a.url.clone()).collect::<Vec<_>>();
    let (delta, _) = harvester_engine::CorpusScanIndex::default().load_url_delta(
        scratch.path(),
        MAX_INPUT_BYTES,
        &guard,
        &urls,
        None,
        &[],
        |_| {},
    )?;
    let prepared = delta.articles;
    let mut routes = ProviderRoutes::default();
    for article in prepared {
        routes
            .prepared_text_to_url
            .insert(article.prepared_text, article.url);
    }
    let mut urls = articles
        .iter()
        .map(|article| article.url.as_str())
        .collect::<Vec<_>>();
    urls.sort_by_key(|url| stable_url_hash(url));
    for (index, url) in urls.into_iter().enumerate() {
        routes
            .url_to_priority
            .insert(normalize_url_for_dedupe(url), (index % 5 + 1) as u8);
    }
    Ok(routes)
}

fn prompt_registry() -> Arc<RwLock<PromptRegistry>> {
    let mut registry = PromptRegistry::new();
    register_defaults(&mut registry);
    Arc::new(RwLock::new(registry))
}

pub(super) struct RoutingCannedProvider {
    latency: Duration,
    routes: Arc<ProviderRoutes>,
    measurements: Arc<Mutex<Measurements>>,
}

impl RoutingCannedProvider {
    pub(super) fn new(
        latency: Duration,
        routes: ProviderRoutes,
        measurements: Arc<Mutex<Measurements>>,
    ) -> Self {
        Self {
            latency,
            routes: Arc::new(routes),
            measurements,
        }
    }
}

// Shared by the archive child process and the replay example.
#[allow(dead_code)]
pub fn routing_canned_provider(url: &str, priority: u8) -> Arc<dyn LlmProvider> {
    let mut routes = ProviderRoutes::default();
    routes
        .url_to_priority
        .insert(normalize_url_for_dedupe(url), priority);
    routes
        .prepared_text_to_url
        .insert(String::new(), url.to_owned());
    Arc::new(RoutingCannedProvider::new(
        Duration::ZERO,
        routes,
        Arc::new(Mutex::new(Measurements::default())),
    ))
}

pub fn canned_prompt_kind(request: &LlmRequest) -> &'static str {
    let system = request
        .messages()
        .first()
        .map(|message| message.content().to_ascii_lowercase())
        .unwrap_or_default();
    let user = request
        .messages()
        .get(1)
        .map(|message| message.content())
        .unwrap_or_default();
    if system.contains("signallog") || user.to_ascii_lowercase().contains("signallog candidate") {
        "ArticleSignalCandidate"
    } else if system.contains("triage") {
        "ArticleTriage"
    } else {
        "ArticleSummary"
    }
}

#[async_trait::async_trait]
impl openai_provider_kit::LlmProvider for RoutingCannedProvider {
    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse, LlmError> {
        if !self.latency.is_zero() {
            tokio::time::sleep(self.latency).await;
        }
        let user = request
            .messages()
            .get(1)
            .map(|message| message.content())
            .unwrap_or_default();
        let prompt_kind = canned_prompt_kind(request);
        let url = extract_url(user).or_else(|| {
            self.routes
                .prepared_text_to_url
                .iter()
                .find(|(prepared, _)| user.contains(prepared.as_str()))
                .map(|(_, url)| url.as_str())
        });
        let url = url.unwrap_or("https://replay.invalid/unmapped");
        let hash = stable_url_hash(url);
        let priority = self
            .routes
            .url_to_priority
            .get(&normalize_url_for_dedupe(url))
            .copied()
            .unwrap_or_else(|| (hash % 5 + 1) as u8);
        self.measurements
            .lock()
            .expect("benchmark measurements")
            .record_llm_call(prompt_kind);
        let content = match prompt_kind {
            "ArticleTriage" => json!({
                "category": "technology",
                "priority": priority,
                "tags": ["replay", "business-signal"],
                "rationale": "Canned replay response distributed by stable URL hash."
            }),
            "ArticleSignalCandidate" => json!({
                "signal_score": hash % 101,
                "signal_key": format!("replay-event-{hash:08x}"),
                "themes": ["ai-infrastructure"],
                "draft_gist": "A replayed article describes a dated business development relevant to AI markets.",
                "source_tier": "Tier1",
                "confidence": "High",
                "reasoning": "Synthetic replay scoring response."
            }),
            _ => json!({
                "title": "Replay article",
                "summary": "A canned summary for deterministic replay measurement.",
                "key_points": ["A measurable business change occurred.", "The change affects an AI market participant.", "The implementation provides no live model dependency."],
                "entities": {"companies": ["OpenAI"], "technologies": ["large language model"], "products": []}
            }),
        }
        .to_string();
        Ok(LlmResponse::new(
            content,
            TokenUsage::new(1200, 128),
            request.model().clone(),
            FinishReason::Stop,
        ))
    }

    fn provider_name(&self) -> &str {
        "routing-canned"
    }
}

fn extract_url(user_message: &str) -> Option<&str> {
    user_message
        .lines()
        .find_map(|line| line.trim().strip_prefix("URL:"))
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
}

fn stable_url_hash(url: &str) -> u32 {
    url.as_bytes().iter().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(16_777_619)
    })
}
