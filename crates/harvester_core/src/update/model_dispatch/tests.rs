//! Sending work to the AI services: order, limits and stops.

use super::*;
use crate::briefing::{ArticleSummaryResult, BriefingSession, LoadedArticle};
use crate::signal_candidate::SignalCandidateState;
use crate::triage::{ArticleTriageResult, TriageSession};
use crate::update::signal_candidate::{input_key, try_enqueue, SignalCandidateInputSnapshot};
use crate::{LlmResultKind, Msg, SummaryCacheKey};
use harvester_engine::llm::{QuotaOrigin, SignalCandidateResult};

mod adaptive_cap;
mod changed_inputs;
mod dispatch_order;
mod halts;
mod worker_stopped;

fn article(name: &str) -> LoadedArticle {
    LoadedArticle {
        url: format!("https://example.com/{name}"),
        source_title: Some(name.into()),
        prepared_text: name.into(),
        content_hash: name.into(),
        fetched_utc: None,
    }
}

fn state_with_work(triage: &[&str], summaries: &[&str], scores: &[&str]) -> AppState {
    let mut state = AppState::new();
    crate::update::test_support::arm_admitted(&mut state);
    state.set_llm_metadata(
        STAGE_PRIORITY.iter().map(|id| (*id, 1)).collect(),
        STAGE_PRIORITY
            .iter()
            .map(|id| (*id, "model".into()))
            .collect(),
    );
    state.mark_triage_metadata_ready();
    state.start_summary_cache_run();
    state.mark_briefing_metadata_ready();
    if !triage.is_empty() {
        let mut session = TriageSession::new_loading(None);
        session.set_articles(triage.iter().map(|name| article(name)).collect());
        session.transition_to_triaging();
        state.set_triage(session);
    }
    if !summaries.is_empty() {
        let mut session = BriefingSession::new_loading();
        session.set_articles(summaries.iter().map(|name| article(name)).collect());
        session.transition_to_summarizing();
        state.set_briefing(session);
    }
    for name in scores {
        admit_score(&mut state, name);
    }
    state
}

fn admit_score(state: &mut AppState, name: &str) {
    let url = article(name).url;
    let snapshot = SignalCandidateInputSnapshot {
        outlet: "example".into(),
        title: name.into(),
        published_at: String::new(),
        triage_priority: 3,
        triage_tags_sorted: vec![],
        summary: "summary".into(),
        key_points: vec![],
        upstream_summary_cache_digest: "summary-key".into(),
        context: vec![],
        prompt_version: 1,
        model_id: "model".into(),
    };
    let key = input_key(&url, &snapshot).unwrap();
    state
        .signal_candidate_mut()
        .enqueue(url.clone(), key.digest());
    state.set_signal_candidate_input_snapshot(&url, snapshot);
}

fn requests(effects: &[Effect]) -> Vec<(u64, PromptId, String)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::RequestLlmCompletion {
                request_id,
                prompt_id,
                input_content,
                ..
            } => Some((*request_id, *prompt_id, input_content.clone())),
            _ => None,
        })
        .collect()
}

fn completion(state: AppState, id: u64, result: LlmResultKind) -> (AppState, Vec<Effect>) {
    crate::update(
        state,
        Msg::LlmCompleted {
            request_id: id,
            result,
            metadata: None,
        },
    )
}

fn triage_result() -> ArticleTriageResult {
    ArticleTriageResult {
        category: "news".into(),
        priority: 3,
        tags: vec![],
        rationale: "relevant".into(),
        input_tokens: 0,
        output_tokens: 0,
    }
}

fn summary_result(text: &str) -> ArticleSummaryResult {
    ArticleSummaryResult {
        title: "title".into(),
        summary: text.into(),
        key_points: vec![],
        input_tokens: 0,
        output_tokens: 0,
        entities: Default::default(),
    }
}

fn summary_key(hash: &str, version: u32) -> SummaryCacheKey {
    SummaryCacheKey::try_new(
        hash,
        PromptId::ArticleSummary,
        Some(version),
        Some("model"),
        &[],
    )
    .unwrap()
}

fn score_result() -> SignalCandidateResult {
    use harvester_engine::llm::dto::{Confidence, SourceTier};
    SignalCandidateResult {
        signal_score: 80,
        signal_key: "event".into(),
        themes: vec![],
        draft_gist: "event".into(),
        source_tier: SourceTier::Tier1,
        confidence: Confidence::High,
        reasoning: "event".into(),
        input_tokens: 5,
        output_tokens: 5,
    }
}

fn clean_triage_result() -> LlmResultKind {
    LlmResultKind::Success {
        output_json: r#"{"category":"news","priority":1,"tags":[],"rationale":"low priority"}"#
            .into(),
        input_tokens: 1,
        output_tokens: 1,
        prompt_version: 1,
        resolved_model: "model".into(),
    }
}
