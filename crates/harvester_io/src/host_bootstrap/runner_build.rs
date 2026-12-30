//! Building the effect runner: limits, model settings and the AI provider.

use std::sync::{mpsc, Arc, RwLock};

use chrono::Utc;
use engine_logging::engine_info;
use harvester_core::{AiAvailability, LlmQuotaLimits, Msg};
use harvester_engine::llm::prompts::register_defaults;
use harvester_engine::llm::{
    LlmConfig, LlmHandle, LlmQuotas, ModelId, OpenAiProvider, PricingRegistry, PromptRegistry,
    MAX_LLM_CONCURRENT_REQUESTS,
};

use super::model_map::{effective_model_map, HostPromptModels};
use super::startup_keys::{host_ai_environment_from_key, HostKeys};
use crate::{EffectRunner, PlatformEffectHandler, RuntimePaths, RuntimePersistenceSink};

/// The LLM settings that intentionally differ between executable hosts.
#[derive(Debug, Clone)]
pub struct HostLlmDefaults {
    pub default_model: ModelId,
    pub session_id_prefix: &'static str,
}

pub const DEFAULT_LLM_MAX_CONCURRENT_REQUESTS: usize = 10;

pub fn parse_llm_max_concurrency_requests(raw: Option<&str>) -> usize {
    raw.and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_LLM_MAX_CONCURRENT_REQUESTS)
        .clamp(1, MAX_LLM_CONCURRENT_REQUESTS)
}

pub fn llm_max_concurrency_requests_from_env() -> usize {
    let raw = std::env::var("LLM_MAX_CONCURRENT_REQUESTS").ok();
    let value = parse_llm_max_concurrency_requests(raw.as_deref());
    if let Some(raw) = raw {
        engine_info!("[llm-concurrency] LLM_MAX_CONCURRENT_REQUESTS='{raw}' -> {value}");
    }
    value
}

pub type EffectRunnerBuild = (EffectRunner, Option<LlmQuotaLimits>, AiAvailability);

pub fn llm_quota_limits_from_engine(quotas: &LlmQuotas) -> LlmQuotaLimits {
    LlmQuotaLimits {
        max_calls_per_run: quotas.max_calls_per_run.map(u64::from),
        max_input_tokens_per_run: quotas.max_input_tokens_per_run,
        max_output_tokens_per_run: quotas.max_output_tokens_per_run,
        max_cost_microdollars_per_run: quotas.max_cost_microdollars_per_run,
    }
}

/// Builds a host's runner while leaving host-specific batch scheduling and UI
/// platform handling with their owning crates.
#[allow(clippy::too_many_arguments)]
pub fn build_effect_runner(
    paths: &RuntimePaths,
    msg_tx: mpsc::Sender<Msg>,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    platform_handler: Box<dyn PlatformEffectHandler>,
    persistence_sink: Box<dyn RuntimePersistenceSink>,
    keys: HostKeys,
    disabled_warning: &'static str,
) -> Result<EffectRunnerBuild, String> {
    let ai_environment = host_ai_environment_from_key(keys.openai, disabled_warning);
    if let Some(api_key) = ai_environment.api_key {
        let provider: Arc<dyn harvester_engine::llm::provider::LlmProvider> =
            Arc::new(OpenAiProvider::new(api_key.expose().to_owned()));
        let (runner, config) = build_effect_runner_with_provider(
            paths,
            msg_tx,
            llm_concurrency,
            defaults,
            provider,
            platform_handler,
            persistence_sink,
            None,
        );
        let quota_limits = llm_quota_limits_from_engine(&config.quotas);
        Ok((
            runner.with_brave_key(keys.brave),
            Some(quota_limits),
            ai_environment.availability,
        ))
    } else {
        Ok((
            EffectRunner::new(paths.clone(), msg_tx, platform_handler, persistence_sink)
                .with_brave_key(keys.brave),
            None,
            ai_environment.availability,
        ))
    }
}

/// Build the real effect runner while substituting only the model provider.
#[allow(clippy::too_many_arguments)]
pub fn build_effect_runner_with_provider(
    paths: &RuntimePaths,
    msg_tx: mpsc::Sender<Msg>,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    provider: Arc<dyn harvester_engine::llm::provider::LlmProvider>,
    platform_handler: Box<dyn PlatformEffectHandler>,
    persistence_sink: Box<dyn RuntimePersistenceSink>,
    file_write_observer: Option<crate::FileWriteObserver>,
) -> (EffectRunner, LlmConfig) {
    let (mut config, registry) =
        llm_config_with_provider(paths, llm_concurrency, defaults, provider);
    config.replay_write_observer = file_write_observer.clone();
    let model_map = effective_model_map(&config);
    let handle = LlmHandle::new(config.clone());
    let runner = if let Some(observer) = file_write_observer {
        EffectRunner::new_with_llm_and_file_write_observer(
            paths.clone(),
            msg_tx,
            handle,
            config.max_input_bytes,
            registry,
            model_map,
            platform_handler,
            persistence_sink,
            observer,
        )
    } else {
        EffectRunner::new_with_llm(
            paths.clone(),
            msg_tx,
            handle,
            config.max_input_bytes,
            registry,
            model_map,
            platform_handler,
            persistence_sink,
        )
    };
    (runner, config)
}

/// Keep the model and quota configuration shared between real and canned providers.
pub fn llm_config_with_provider(
    paths: &RuntimePaths,
    llm_concurrency: usize,
    defaults: &HostLlmDefaults,
    provider: Arc<dyn harvester_engine::llm::provider::LlmProvider>,
) -> (LlmConfig, Arc<RwLock<PromptRegistry>>) {
    let mut registry = PromptRegistry::new();
    register_defaults(&mut registry);
    let registry = Arc::new(RwLock::new(registry));
    let models = HostPromptModels::default();
    let config = LlmConfig {
        provider,
        default_model: defaults.default_model.clone(),
        triage_model: models.triage,
        summary_model: models.summary,
        signal_candidate_model: models.signal_candidate,
        registry: Arc::clone(&registry),
        quotas: LlmQuotas::default(),
        output_dir: paths.output_dir.clone(),
        pricing: PricingRegistry::with_defaults(),
        max_input_bytes: 100_000,
        timestamp_utc: Arc::new(|| Utc::now().to_rfc3339()),
        session_id: format!(
            "{}{}",
            defaults.session_id_prefix,
            Utc::now().format("%Y%m%d-%H%M%S")
        ),
        replay_write_observer: None,
        max_concurrent_requests: llm_concurrency,
        retry_delays: Default::default(),
    };
    (config, registry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use harvester_core::AppState;
    use harvester_engine::llm::prompt::PromptId;
    use harvester_engine::llm::ProviderKind;

    use super::super::hydration::prepare_desktop_startup_state;
    use super::super::model_map::default_effective_model_map;

    #[test]
    fn parse_llm_max_concurrency_uses_default_when_missing_or_invalid() {
        assert_eq!(parse_llm_max_concurrency_requests(None), 10);
        assert_eq!(
            parse_llm_max_concurrency_requests(Some("not-a-number")),
            DEFAULT_LLM_MAX_CONCURRENT_REQUESTS
        );
        assert_eq!(
            parse_llm_max_concurrency_requests(Some("")),
            DEFAULT_LLM_MAX_CONCURRENT_REQUESTS
        );
    }

    #[test]
    fn parse_llm_max_concurrency_clamps_to_valid_range() {
        assert_eq!(parse_llm_max_concurrency_requests(Some("1")), 1);
        assert_eq!(parse_llm_max_concurrency_requests(Some("3")), 3);
        assert_eq!(parse_llm_max_concurrency_requests(Some("999")), 10);
        assert_eq!(parse_llm_max_concurrency_requests(Some("0")), 1);
        assert_eq!(parse_llm_max_concurrency_requests(Some(" 2 ")), 2);
    }

    #[test]
    fn both_hosts_and_keyless_startup_agree_on_article_models() {
        let expected = HashMap::from([
            (PromptId::ArticleTriage, "gpt-6-luna".to_owned()),
            (PromptId::ArticleSummary, "gpt-5.4-mini".to_owned()),
            (PromptId::ArticleSignalCandidate, "gpt-5.4-mini".to_owned()),
        ]);
        assert_eq!(default_effective_model_map(), expected);
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_owned());
        for (prefix, fallback) in [("session-", "gpt-6-luna"), ("batch-", "gpt-4o-mini")] {
            let defaults = HostLlmDefaults {
                default_model: ModelId::new(ProviderKind::OpenAi, fallback),
                session_id_prefix: prefix,
            };
            let (config, _) = llm_config_with_provider(
                &paths,
                1,
                &defaults,
                Arc::new(harvester_engine::llm::MockLlmProvider::new()),
            );
            assert_eq!(effective_model_map(&config), expected);
        }
    }

    #[test]
    fn desktop_default_budget_reaches_startup_state_and_llm_worker() {
        use harvester_engine::llm::{MockLlmProvider, ModelId, ProviderKind};

        let dir = tempfile::tempdir().expect("tempdir");
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        let llm_concurrency = parse_llm_max_concurrency_requests(None);
        let defaults = HostLlmDefaults {
            default_model: ModelId::new(ProviderKind::OpenAi, "host-fallback"),
            session_id_prefix: "test-",
        };
        let provider = Arc::new(MockLlmProvider::new());
        let (msg_tx, _msg_rx) = mpsc::channel();
        let (_runner, config) = build_effect_runner_with_provider(
            &paths,
            msg_tx,
            llm_concurrency,
            &defaults,
            provider,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(crate::NoOpRuntimePersistenceSink),
            None,
        );
        let (state, _) = prepare_desktop_startup_state(
            AppState::new(),
            &paths,
            paths.read_startup(),
            llm_concurrency,
            None,
            None,
        );

        assert_eq!(state.llm_max_in_flight(), 10);
        assert_eq!(config.max_concurrent_requests, 10);
    }
}
