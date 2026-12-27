use harvester_engine::llm::{
    ModelPricing, PricingRegistry, TokenUsage, DEFAULT_SUMMARY_MODEL, DEFAULT_TRIAGE_MODEL,
};

#[test]
fn default_pricing_covers_configured_default_models() {
    let registry = PricingRegistry::with_defaults();
    let usage = TokenUsage::new(10_000, 5_000);

    for model in [DEFAULT_TRIAGE_MODEL, DEFAULT_SUMMARY_MODEL] {
        assert!(
            registry.get(model).is_some(),
            "default model {model} must have pricing"
        );
        assert!(
            registry.cost_microdollars(model, &usage) > 0,
            "default model {model} should cost more than zero for non-zero usage"
        );
    }
}

#[test]
fn luna_bills_disjoint_input_categories_and_switches_the_whole_request_to_long_rates() {
    let registry = PricingRegistry::with_defaults();
    let usage = |input| {
        TokenUsage::new(input, 1_000)
            .with_cached_input_tokens(100_000)
            .with_cache_write_tokens(80_000)
    };
    // 92k ordinary, 100k reads, 80k writes and 1k output.
    assert_eq!(
        registry.cost_microdollars("gpt-6-luna", &usage(272_000)),
        9_200 + 1_000 + 10_000 + 500
    );
    assert_eq!(
        registry.cost_microdollars("gpt-6-luna-2026-12-01", &usage(272_001)),
        18_401 + 2_000 + 20_000 + 750
    );
}

#[test]
fn unknown_model_returns_zero_cost() {
    let registry = PricingRegistry::with_defaults();
    let usage = TokenUsage::new(1_000_000, 1_000_000);

    assert_eq!(registry.cost_microdollars("nonexistent", &usage), 0);
}

#[test]
fn cost_with_cached_tokens_applies_exact_half_rate() {
    // Use an odd rate (15_001 microdollars/million = 0.015001 dollars/million) to verify
    // that we do NOT truncate the rate before dividing.
    // If we had halved the rate via integer division (15_001 / 2 = 7_500), cached tokens
    // would cost 7_500 per million instead of the correct 7_500.5 (rounded up to 7_501).
    let pricing = ModelPricing::new(0.015001, 0.06);

    // Regular input: 1_000_000 tokens, no cache.
    let regular_usage = TokenUsage::new(1_000_000, 0);
    let regular_cost = pricing.cost_microdollars(&regular_usage);

    // Cached: same 1_000_000 tokens, all served from cache.
    let cached_usage = TokenUsage::new(1_000_000, 0).with_cached_input_tokens(1_000_000);
    let cached_cost = pricing.cost_microdollars(&cached_usage);

    // Cached cost must be exactly half of regular cost (ceiling applied correctly).
    // regular: ceil(1_000_000 * 15_001 / 1_000_000) = 15_001
    // cached:  ceil(1_000_000 * 15_001 / 2_000_000) = ceil(7_500.5) = 7_501
    assert_eq!(regular_cost, 15_001);
    assert_eq!(cached_cost, 7_501);
    assert!(cached_cost < regular_cost);
}

#[test]
fn cost_with_no_cached_tokens_unchanged() {
    // Existing behavior: zero cached tokens means full input rate applies.
    let pricing = ModelPricing::new(0.015, 0.06);
    let usage = TokenUsage::new(1_000_000, 0);
    let cost = pricing.cost_microdollars(&usage);
    assert_eq!(cost, 15_000);
}

#[test]
fn cost_calculation_saturates_on_overflow() {
    // Use a very large rate so that saturating_mul overflows internally.
    // The saturating arithmetic must not panic (in debug mode) and must return
    // a finite value even for maximum token counts.
    let mut registry = PricingRegistry::new();
    registry.insert(
        "expensive",
        // 1e12 dollars/million = 1e18 microdollars/million stored internally.
        harvester_engine::llm::ModelPricing::new(1_000_000_000_000.0, 1_000_000_000_000.0),
    );

    let usage = TokenUsage::new(u32::MAX, u32::MAX);
    let cost = registry.cost_microdollars("expensive", &usage);
    // Must not panic and must be a large (but bounded) value.
    assert!(cost > 0);
}

#[test]
fn cost_with_partial_cached_tokens() {
    // 500k input tokens, 300k of which are cached. Rate: $0.015/million input, $0.06/million output.
    let pricing = ModelPricing::new(0.015, 0.06);

    let usage = TokenUsage::new(500_000, 0).with_cached_input_tokens(300_000);

    let cost = pricing.cost_microdollars(&usage);

    // Regular input: 500_000 - 300_000 = 200_000 tokens
    // regular_cost = ceil(200_000 * 15_000 / 1_000_000) = ceil(3_000) = 3_000
    // cached_cost  = ceil(300_000 * 15_000 / 2_000_000) = ceil(2_250) = 2_250
    // output_cost  = 0
    // total        = 3_000 + 2_250 = 5_250
    assert_eq!(cost, 5_250);
}
