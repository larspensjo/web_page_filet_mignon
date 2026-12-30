//! Starting Harvester: keys, models, the effect runner and saved state.

mod hydration;
mod model_map;
mod runner_build;
mod startup_keys;

pub use harvester_engine::llm::MAX_LLM_CONCURRENT_REQUESTS;

pub use hydration::{
    hydrate_import_state, hydrate_result_stores, hydrate_state_from_disk,
    prepare_desktop_startup_state, pump_pre_triage_refresh,
};
pub(crate) use model_map::default_effective_model_map;
pub use model_map::effective_model_map;
pub use runner_build::{
    build_effect_runner, build_effect_runner_with_provider, llm_config_with_provider,
    llm_max_concurrency_requests_from_env, llm_quota_limits_from_engine,
    parse_llm_max_concurrency_requests, EffectRunnerBuild, HostLlmDefaults,
    DEFAULT_LLM_MAX_CONCURRENT_REQUESTS,
};
pub use startup_keys::{
    host_ai_environment_from_key, read_startup_key_outcomes, HostAiEnvironment, HostKeys,
};
