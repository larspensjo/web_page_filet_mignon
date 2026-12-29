//! A scored result for tests of the session and the selection.

use harvester_engine::llm::dto::{Confidence, SignalCandidateResult, SourceTier};

pub(super) fn sample_result(score: u8, key: &str, tier: SourceTier) -> SignalCandidateResult {
    SignalCandidateResult {
        signal_score: score,
        signal_key: key.into(),
        themes: vec!["t".into()],
        draft_gist: "x".repeat(120),
        source_tier: tier,
        confidence: Confidence::High,
        reasoning: "r".into(),
        input_tokens: 100,
        output_tokens: 10,
    }
}
