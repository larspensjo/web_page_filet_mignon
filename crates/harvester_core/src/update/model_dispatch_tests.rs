use super::*;
use crate::briefing::{ArticleSummaryResult, BriefingSession, LoadedArticle};
use crate::signal_candidate::SignalCandidateState;
use crate::triage::{ArticleTriageResult, TriageSession};
use crate::update::signal_candidate::{input_key, try_enqueue, SignalCandidateInputSnapshot};
use crate::{LlmResultKind, Msg, SummaryCacheKey};
use harvester_engine::llm::{QuotaOrigin, SignalCandidateResult};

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

#[test]
fn full_model_slots_do_not_invalidate_unfinished_work_on_ticks() {
    for (triage, summaries) in [
        (&["one", "two"][..], &[][..]),
        (&[][..], &["one", "two"][..]),
    ] {
        let mut state = state_with_work(triage, summaries, &[]);
        state.set_llm_max_in_flight(1);
        let (mut state, _) = crate::update(state, Msg::tick_at(chrono::Utc::now()));
        // A pending article already has its admission key. Probing it while
        // all slots are occupied must not trigger a corpus classification.
        let before = state.unfinished_revisions();
        for _ in 0..20 {
            let (next, effects) = crate::update(state, Msg::tick_at(chrono::Utc::now()));
            assert!(!effects
                .iter()
                .any(|e| matches!(e, Effect::RequestLlmCompletion { .. })));
            assert_eq!(next.unfinished_revisions(), before);
            state = next;
        }
    }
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

#[test]
fn synchronous_budget_is_clamped_and_zero_dispatches_one_triage_request() {
    let mut state = state_with_work(&["one", "two", "three", "four"], &[], &[]);
    state.set_llm_max_in_flight(usize::MAX);
    assert_eq!(
        state.llm_max_in_flight(),
        harvester_engine::llm::MAX_LLM_CONCURRENT_REQUESTS
    );
    state.set_llm_max_in_flight(0);
    assert_eq!(state.llm_max_in_flight(), 1);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let emitted = requests(&effects);
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].1, PromptId::ArticleTriage);
    assert_eq!(state.triage().pending_count(), 3);
    assert_eq!(state.article_model_requests_in_flight(), 1);
}

#[test]
fn shared_budget_dispatches_scoring_summary_triage_and_never_exceeds_three() {
    let mut state = state_with_work(&["triage-z", "triage-a"], &["summary"], &["score"]);
    state.set_llm_max_in_flight(3);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let emitted = requests(&effects);
    assert_eq!(
        emitted.iter().map(|r| r.1).collect::<Vec<_>>(),
        STAGE_PRIORITY
    );
    assert_eq!(state.article_model_requests_in_flight(), 3);
    assert_eq!(state.triage().pending_count(), 1);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
    assert_eq!(state.article_model_requests_in_flight(), 3);
}

#[test]
fn completion_gives_slot_to_new_highest_priority_work() {
    let state = state_with_work(&["triage-z", "triage-a"], &[], &[]);
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let id = requests(&effects)[0].0;
    admit_score(&mut state, "score");
    let (state, effects) = completion(
        state,
        id,
        LlmResultKind::Failed {
            reason: "failed".into(),
        },
    );
    assert_eq!(requests(&effects)[0].1, PromptId::ArticleSignalCandidate);
    assert_eq!(state.triage().pending_count(), 1);
    assert_eq!(state.article_model_requests_in_flight(), 1);
}

#[test]
fn summary_cache_completion_yields_to_scoring_before_next_summary() {
    let mut state = state_with_work(&["cached"], &["cached", "uncached"], &[]);
    state.store_triage_result("cached", triage_result());
    state.store_summary_result(
        summary_key("cached", 1),
        summary_result("cached"),
        "now".into(),
    );
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert_eq!(requests(&effects).len(), 1);
    assert_eq!(requests(&effects)[0].1, PromptId::ArticleSignalCandidate);
    assert_eq!(state.briefing().pending_count(), 1);
    assert_eq!(state.triage().completed_count(), 1);
}

#[test]
fn scoring_uses_run_frozen_triage_key_after_live_metadata_changes() {
    let mut state = state_with_work(&["article"], &[], &[]);
    state.store_triage_result("article", triage_result());
    state.triage_mut().complete_article(0, triage_result());
    state.store_summary_result(
        summary_key("article", 1),
        summary_result("current"),
        "now".into(),
    );
    state.set_llm_metadata(
        STAGE_PRIORITY
            .iter()
            .map(|id| (*id, if *id == PromptId::ArticleTriage { 2 } else { 1 }))
            .collect(),
        STAGE_PRIORITY
            .iter()
            .map(|id| (*id, "model".into()))
            .collect(),
    );
    assert!(try_enqueue(&mut state, &article("article").url));
}

#[test]
fn changed_in_flight_score_settles_and_caches_old_request_before_readmission() {
    let mut state = state_with_work(&["article"], &[], &[]);
    let url = article("article").url;
    state.store_triage_result("article", triage_result());
    state.store_summary_result(
        summary_key("article", 1),
        summary_result("first"),
        "now".into(),
    );
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let first_id = requests(&effects)[0].0;
    let first_key = input_key(&url, state.signal_candidate_input_snapshot(&url).unwrap()).unwrap();
    state.store_summary_result(
        summary_key("article", 1),
        summary_result("changed"),
        "later".into(),
    );
    assert!(!try_enqueue(&mut state, &url));
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
    assert_eq!(state.article_model_requests_in_flight(), 1);
    let (mut state, effects) = completion(
        state,
        first_id,
        LlmResultKind::Success {
            output_json: r#"{"signal_score":84,"signal_key":"example-signal-key","themes":["ai-infrastructure"],"draft_gist":"Example outlet reports a concrete AI infrastructure event.","source_tier":"Tier1","confidence":"High","reasoning":"Concrete event."}"#.into(),
            input_tokens: 1,
            output_tokens: 1,
            prompt_version: 1,
            resolved_model: "model".into(),
        },
    );
    assert!(requests(&effects).is_empty());
    assert!(matches!(
        state.signal_candidate().state_for(&url),
        Some(SignalCandidateState::Completed { .. })
    ));
    assert!(state.try_reuse_signal_candidate(&first_key).is_some());
    assert_eq!(state.signal_candidate().enqueued_count(), 1);
    crate::update::test_support::arm_admitted(&mut state);
    assert!(try_enqueue(&mut state, &url));
    assert_eq!(state.signal_candidate().enqueued_count(), 2);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert_eq!(requests(&effects)[0].1, PromptId::ArticleSignalCandidate);
    assert_eq!(
        state.signal_candidate_input_snapshot(&url).unwrap().summary,
        "changed"
    );
}

#[test]
fn every_stage_preserves_admission_order() {
    for stage in STAGE_PRIORITY {
        let names = ["z", "a", "m"];
        let mut state = match stage {
            PromptId::ArticleTriage => state_with_work(&names, &[], &[]),
            PromptId::ArticleSummary => state_with_work(&[], &names, &[]),
            _ => state_with_work(&[], &[], &names),
        };
        state.set_llm_max_in_flight(3);
        let (_, effects) = crate::update(state, Msg::PipelineRunAdvance);
        let emitted = requests(&effects);
        assert_eq!(emitted.len(), 3);
        for (request, name) in emitted.iter().zip(names) {
            assert_eq!(request.1, *stage);
            if *stage == PromptId::ArticleSignalCandidate {
                assert!(request.2.contains(&format!("https://example.com/{name}")));
            } else {
                assert_eq!(request.2, name);
            }
        }
    }
}

#[test]
fn cache_hits_in_all_stages_take_no_slot() {
    let mut state = state_with_work(
        &["triage-hit", "triage-miss"],
        &["summary-hit"],
        &["score-hit"],
    );
    state.store_triage_result("triage-hit", triage_result());
    state.store_summary_result(
        summary_key("summary-hit", 1),
        summary_result("cached"),
        "now".into(),
    );
    let url = article("score-hit").url;
    let key = input_key(&url, state.signal_candidate_input_snapshot(&url).unwrap()).unwrap();
    state.store_signal_candidate_result(key, score_result(), "now".into());
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert_eq!(requests(&effects).len(), 1);
    assert_eq!(requests(&effects)[0].2, "triage-miss");
    assert_eq!(state.article_model_requests_in_flight(), 1);
    assert_eq!(state.triage().completed_count(), 1);
    assert_eq!(state.briefing().completed_summary_count(), 1);
    assert_eq!(state.signal_candidate().completed_count(), 1);
}

#[test]
fn triage_cache_hit_rejects_old_summary_then_current_completion_admits_scoring() {
    let mut state = state_with_work(&["article"], &[], &[]);
    state.store_triage_result("article", triage_result());
    state.store_summary_result(
        summary_key("article", 0),
        summary_result("old"),
        "now".into(),
    );
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let url = article("article").url;
    assert!(requests(&effects).is_empty());
    assert!(state.signal_candidate().state_for(&url).is_none());
    let mut summaries = BriefingSession::new_loading();
    summaries.set_articles(vec![article("article")]);
    summaries.transition_to_summarizing();
    state.set_briefing(summaries);
    crate::update::test_support::arm_admitted(&mut state);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let id = requests(&effects)[0].0;
    let (state, effects) = completion(
        state,
        id,
        LlmResultKind::Success {
            output_json:
                r#"{"title":"current","summary":"current summary","key_points":["point"]}"#.into(),
            input_tokens: 1,
            output_tokens: 1,
            prompt_version: 1,
            resolved_model: "model".into(),
        },
    );
    assert_eq!(requests(&effects)[0].1, PromptId::ArticleSignalCandidate);
    let snapshot = state.signal_candidate_input_snapshot(&url).unwrap();
    assert_eq!(snapshot.summary, "current summary");
    assert_eq!(
        snapshot.upstream_summary_cache_digest,
        summary_key("article", 1).digest()
    );
    assert_eq!(
        state.signal_candidate().input_digest_for(&url),
        Some(input_key(&url, snapshot).unwrap().digest().as_str())
    );
}

#[test]
fn changed_summary_replaces_completed_and_failed_scores_but_same_digest_is_refused() {
    for failed in [false, true] {
        let mut state = state_with_work(&["article"], &[], &[]);
        let url = article("article").url;
        state.store_triage_result("article", triage_result());
        state.store_summary_result(
            summary_key("article", 1),
            summary_result("first"),
            "now".into(),
        );
        let effects: Vec<Effect> = vec![];
        assert!(try_enqueue(&mut state, &url));
        assert!(effects.is_empty(), "admission is queue-only");
        let first = state
            .signal_candidate()
            .input_digest_for(&url)
            .unwrap()
            .to_owned();
        if failed {
            state.signal_candidate_mut().fail(
                &url,
                crate::ScoringFailureClass::Content,
                "provider failure",
            );
        } else {
            state.signal_candidate_mut().complete(&url, score_result());
        }
        assert!(!try_enqueue(&mut state, &url));
        state.store_summary_result(
            summary_key("article", 1),
            summary_result("changed"),
            "later".into(),
        );
        assert!(!try_enqueue(&mut state, &url));
        crate::update::test_support::arm_admitted(&mut state);
        assert!(try_enqueue(&mut state, &url));
        assert_ne!(
            state.signal_candidate().input_digest_for(&url),
            Some(first.as_str())
        );
        assert!(matches!(
            state.signal_candidate().state_for(&url),
            Some(SignalCandidateState::Pending)
        ));
        assert!(!try_enqueue(&mut state, &url));
    }
}

#[test]
fn refused_key_halts_dispatch_and_fails_pending_work_unsaved() {
    let mut state = state_with_work(&["triage"], &["summary"], &["score", "pending-score"]);
    state.set_llm_max_in_flight(1);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let id = requests(&effects)[0].0;
    let (state, effects) = completion(
        state,
        id,
        LlmResultKind::AccessRefused {
            reason: "denied".into(),
        },
    );
    assert!(
        requests(&effects).is_empty(),
        "another model request after refusal"
    );
    assert_eq!(state.model_dispatch_halt_reason(), Some("denied"));
    assert!(matches!(&state.triage().articles()[0].triage_state,
        crate::triage::ArticleTriageState::Failed { reason } if reason == "denied"));
    assert!(matches!(&state.briefing().articles()[0].summary_state,
        crate::briefing::ArticleSummaryState::Failed { reason } if reason == "denied"));
    for name in ["score", "pending-score"] {
        assert!(
            matches!(state.signal_candidate().state_for(&article(name).url),
            Some(SignalCandidateState::Failed { class: ScoringFailureClass::Wait, reason }) if reason == "denied")
        );
    }
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
}

#[test]
fn quota_halts_all_stages_and_future_admissions_with_provider_reason() {
    for origin in [QuotaOrigin::Provider, QuotaOrigin::SessionBudget] {
        let state = state_with_work(&["triage"], &["summary"], &["score", "pending-score"]);
        let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
        let id = requests(&effects)[0].0;
        let (mut state, effects) = completion(
            state,
            id,
            LlmResultKind::QuotaExhausted {
                reason: "quota reason".into(),
                origin,
            },
        );
        assert!(requests(&effects).is_empty());
        assert_eq!(state.triage().pending_count(), 0);
        assert_eq!(state.briefing().pending_count(), 0);
        assert!(
            matches!(state.signal_candidate().state_for(&article("pending-score").url), Some(SignalCandidateState::Failed { class: ScoringFailureClass::Wait, reason }) if reason == "quota reason")
        );
        assert!(
            matches!(&state.triage().articles()[0].triage_state, crate::triage::ArticleTriageState::Failed { reason } if reason == "quota reason")
        );
        assert!(
            matches!(&state.briefing().articles()[0].summary_state, crate::briefing::ArticleSummaryState::Failed { reason } if reason == "quota reason")
        );
        state.reset_provider_rate_limit_failures();
        admit_score(&mut state, "later");
        let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
        assert!(requests(&effects).is_empty());
        assert!(
            matches!(state.signal_candidate().state_for(&article("later").url), Some(SignalCandidateState::Failed { class: ScoringFailureClass::Wait, reason }) if reason == "quota reason")
        );
    }
}

#[test]
fn existing_three_rate_limit_threshold_halts_all_stages() {
    let state = state_with_work(
        &["triage"],
        &["summary"],
        &["score-1", "score-2", "score-3", "score-4"],
    );
    let (mut state, mut effects) = crate::update(state, Msg::PipelineRunAdvance);
    for count in 1..=3 {
        let id = requests(&effects)[0].0;
        (state, effects) = completion(
            state,
            id,
            LlmResultKind::RateLimited {
                reason: "slow down".into(),
            },
        );
        assert_eq!(state.model_dispatch_halt_reason().is_some(), count == 3);
    }
    assert!(requests(&effects).is_empty());
    assert_eq!(state.triage().pending_count(), 0);
    assert_eq!(state.briefing().pending_count(), 0);
    assert_eq!(state.signal_candidate().in_flight_count(), 0);
}

#[test]
fn halted_dispatch_does_not_invalidate_unfinished_work_on_idle_messages() {
    let state = state_with_work(&["triage"], &["summary"], &["score"]);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let (mut state, _) = completion(
        state,
        requests(&effects)[0].0,
        LlmResultKind::QuotaExhausted {
            reason: "session quota".into(),
            origin: QuotaOrigin::SessionBudget,
        },
    );
    let revision = state.unfinished_revisions();
    for _ in 0..20 {
        (state, _) = crate::update(state, Msg::tick_at(chrono::Utc::now()));
        assert_eq!(state.unfinished_revisions(), revision);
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

fn recovered_completion(state: AppState, id: u64) -> (AppState, Vec<Effect>) {
    let mut metadata = harvester_engine::llm::LlmRunMetadata::stub();
    metadata.rate_limit_retries = 2;
    crate::update(
        state,
        Msg::LlmCompleted {
            request_id: id,
            result: clean_triage_result(),
            metadata: Some(metadata),
        },
    )
}

#[test]
fn adaptive_cap_halves_on_exhausted_rate_limit_and_recovered_success() {
    for recovered in [false, true] {
        let mut state = state_with_work(&["one", "two", "three", "four", "five"], &[], &[]);
        state.set_llm_max_in_flight(5);
        let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
        let id = requests(&effects)[0].0;
        let (state, effects) = if recovered {
            recovered_completion(state, id)
        } else {
            completion(
                state,
                id,
                LlmResultKind::RateLimited {
                    reason: "provider rate limited".into(),
                },
            )
        };
        assert_eq!(state.effective_llm_cap(), 2);
        assert_eq!(state.llm_max_in_flight(), 5);
        assert_eq!(state.llm_cap_change_count(), 1);
        assert_eq!(
            state.last_llm_cap_change(),
            Some(crate::LlmCapChange {
                from: 5,
                to: 2,
                reason: "rate_limited",
                request_id: id
            })
        );
        assert_eq!(state.article_model_requests_in_flight(), 4);
        assert!(requests(&effects).is_empty());
        assert_eq!(state.triage().in_progress_count(), 4);
        assert_eq!(state.triage().failed_count(), usize::from(!recovered));
    }
}

#[test]
fn failed_completion_with_rate_limit_retry_halves_cap_and_resets_clean_streak() {
    let names: Vec<_> = (0..35).map(|i| format!("article-{i}")).collect();
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut state = state_with_work(&refs, &[], &[]);
    state.set_llm_max_in_flight(4);
    let (mut state, _) = crate::update(state, Msg::PipelineRunAdvance);
    // A failure following a rate-limit retry must break an existing clean streak.
    for _ in 0..9 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
    }
    let id = state.pending_llm_request_ids().next().unwrap();
    let mut metadata = harvester_engine::llm::LlmRunMetadata::stub_with(
        false,
        None,
        harvester_engine::llm::CacheStatus::Miss,
    );
    metadata.rate_limit_retries = 1;
    let (mut state, effects) = crate::update(
        state,
        Msg::LlmCompleted {
            request_id: id,
            result: LlmResultKind::Failed {
                reason: "request timed out".into(),
            },
            metadata: Some(metadata),
        },
    );
    assert_eq!(state.effective_llm_cap(), 2);
    assert_eq!(state.llm_cap_change_count(), 1);
    assert_eq!(state.triage().failed_count(), 1);
    assert_eq!(state.article_model_requests_in_flight(), 3);
    assert!(requests(&effects).is_empty());
    assert!(!state.provider_dispatch_halted());
    for _ in 0..9 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
        assert_eq!(state.effective_llm_cap(), 2);
    }
    let id = state.pending_llm_request_ids().next().unwrap();
    (state, _) = completion(state, id, clean_triage_result());
    assert_eq!(state.effective_llm_cap(), 3);
}

#[test]
fn older_in_flight_signal_does_not_halve_again_and_new_epoch_can_halve() {
    let names: Vec<_> = (0..20).map(|i| format!("article-{i}")).collect();
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut state = state_with_work(&refs, &[], &[]);
    state.set_llm_max_in_flight(10);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let issued = requests(&effects);
    let (state, _) = recovered_completion(state, issued[0].0);
    assert_eq!(state.effective_llm_cap(), 5);
    let (mut state, _) = recovered_completion(state, issued[1].0);
    assert_eq!(state.effective_llm_cap(), 5);
    assert_eq!(state.llm_cap_change_count(), 1);
    let mut new_request = None;
    for old in &issued[2..] {
        let (next, effects) = completion(state, old.0, clean_triage_result());
        state = next;
        new_request = new_request.or_else(|| requests(&effects).first().map(|r| r.0));
    }
    let (state, _) = recovered_completion(state, new_request.expect("current-epoch request"));
    assert_eq!(state.effective_llm_cap(), 2);
    assert_eq!(state.llm_cap_change_count(), 2);
}

#[test]
fn adaptive_cap_floor_is_one_and_ten_clean_completions_recover_up_to_budget() {
    let names: Vec<_> = (0..45).map(|i| format!("article-{i}")).collect();
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut state = state_with_work(&refs, &[], &[]);
    state.set_llm_max_in_flight(3);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let (mut state, _) = recovered_completion(state, requests(&effects)[0].0);
    assert_eq!(state.effective_llm_cap(), 1);
    // Drain older requests, then signal once under the new cap, still at the floor.
    for _ in 0..2 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
    }
    let id = state.pending_llm_request_ids().next().unwrap();
    (state, _) = recovered_completion(state, id);
    assert_eq!(state.effective_llm_cap(), 1);
    assert_eq!(state.llm_cap_change_count(), 1);
    for clean in 1..=35 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
        assert_eq!(
            state.effective_llm_cap(),
            (1 + clean / 10).min(3),
            "completion {clean}"
        );
    }
    assert_eq!(state.llm_cap_change_count(), 3);
    assert!(matches!(
        state.last_llm_cap_change(),
        Some(crate::LlmCapChange {
            from: 2,
            to: 3,
            reason: "recovered",
            ..
        })
    ));
}

#[test]
fn rate_limit_signal_breaks_consecutive_clean_recovery_streak() {
    let names: Vec<_> = (0..30).map(|i| format!("article-{i}")).collect();
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut state = state_with_work(&refs, &[], &[]);
    state.set_llm_max_in_flight(2);
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    (state, _) = recovered_completion(state, requests(&effects)[0].0);
    for _ in 0..8 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
    }
    let id = state.pending_llm_request_ids().next().unwrap();
    (state, _) = recovered_completion(state, id);
    for _ in 0..9 {
        let id = state.pending_llm_request_ids().next().unwrap();
        (state, _) = completion(state, id, clean_triage_result());
        assert_eq!(state.effective_llm_cap(), 1);
    }
    let id = state.pending_llm_request_ids().next().unwrap();
    (state, _) = completion(state, id, clean_triage_result());
    assert_eq!(state.effective_llm_cap(), 2);
}

#[test]
fn adaptive_cap_resets_when_next_run_starts() {
    let mut state = state_with_work(&["one"], &[], &[]);
    state.set_llm_max_in_flight(3);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let (mut state, _) = recovered_completion(state, requests(&effects)[0].0);
    assert_eq!(state.effective_llm_cap(), 1);
    for _ in 0..5 {
        if state.run_progress().unwrap().is_terminal() {
            break;
        }
        state = crate::update(state, Msg::PipelineRunAdvance).0;
    }
    assert!(state.run_progress().unwrap().is_terminal());
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert_eq!(state.effective_llm_cap(), 3);
    assert_eq!(state.llm_cap_change_count(), 0);
    assert_eq!(state.last_llm_cap_change(), None);
}

#[test]
fn lowered_cap_freed_slot_still_selects_scoring_before_summary_and_triage() {
    let mut state = state_with_work(&["one", "two", "three", "four"], &[], &[]);
    state.set_llm_max_in_flight(3);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let issued = requests(&effects);
    let (mut state, _) = recovered_completion(state, issued[0].0);
    admit_score(&mut state, "score");
    let mut summaries = BriefingSession::new_loading();
    summaries.set_articles(vec![article("summary")]);
    summaries.transition_to_summarizing();
    state.set_briefing(summaries);
    let (state, effects) = completion(state, issued[1].0, clean_triage_result());
    assert!(requests(&effects).is_empty(), "still at lowered cap");
    let (state, effects) = completion(state, issued[2].0, clean_triage_result());
    assert_eq!(state.effective_llm_cap(), 1);
    assert_eq!(requests(&effects).len(), 1);
    assert_eq!(requests(&effects)[0].1, PromptId::ArticleSignalCandidate);
    assert_eq!(state.briefing().pending_count(), 1);
    assert_eq!(state.triage().pending_count(), 1);
}

#[test]
fn stop_while_lowered_withdraws_pending_work_and_drains_all_in_flight() {
    let mut state = state_with_work(&["one", "two", "three", "four", "five"], &[], &[]);
    state.set_llm_max_in_flight(3);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let issued = requests(&effects);
    let (mut state, _) = recovered_completion(state, issued[0].0);
    state.start_session();
    let (mut state, effects) = crate::update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::StopFinish { .. })));
    assert_eq!(state.effective_llm_cap(), 1);
    assert_eq!(
        state.run_state(),
        crate::RunState::Stopping { in_flight: 2 }
    );
    assert_eq!(state.triage().pending_count(), 0);
    assert_eq!(state.triage().in_progress_count(), 2);
    for old in &issued[1..] {
        let (next, effects) = completion(state, old.0, clean_triage_result());
        assert!(requests(&effects).is_empty());
        state = next;
    }
    assert!(state.run_progress().unwrap().is_terminal());
    assert_eq!(state.run_state(), crate::RunState::Idle);
    assert_eq!(state.triage().completed_count(), 3);
    assert_eq!(state.triage().failed_count(), 0);
}

#[test]
fn unowned_and_duplicate_completions_do_not_change_adaptive_cap() {
    let mut state = state_with_work(&["one", "two", "three", "four", "five"], &[], &[]);
    state.set_llm_max_in_flight(5);
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let (state, _) = recovered_completion(state, 9999);
    assert_eq!(state.effective_llm_cap(), 5);
    let id = requests(&effects)[0].0;
    let (state, _) = recovered_completion(state, id);
    let (state, _) = recovered_completion(state, id);
    assert_eq!(state.effective_llm_cap(), 2);
    assert_eq!(state.llm_cap_change_count(), 1);
}

fn worker_stop() -> Msg {
    Msg::LlmWorkerStopped {
        reason: "AI worker stopped".into(),
    }
}

#[test]
fn queued_success_is_kept_when_the_worker_dies() {
    let mut state = state_with_work(&["first", "second"], &[], &[]);
    state.set_llm_max_in_flight(2);
    state.start_triage_cache_run();
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let ids = requests(&effects);
    assert_eq!(ids.len(), 2);
    let usage = crate::LlmQuotaUsage {
        calls: 1,
        input_tokens: 42,
        ..Default::default()
    };
    let (state, _) = crate::update(
        state,
        Msg::LlmQuotaUsageUpdated {
            reset_generation: 0,
            usage,
            budget_exceeded: None,
        },
    );
    let (state, saved) = completion(state, ids[0].0, clean_triage_result());
    assert!(saved
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
    let (state, effects) = crate::update(state, worker_stop());
    assert_eq!(state.llm_quota().usage, usage);
    assert_eq!(state.triage_cache().len(), 1);
    assert!(matches!(
        state.triage().articles()[0].triage_state,
        crate::triage::ArticleTriageState::Completed { .. }
    ));
    assert!(matches!(
        &state.triage().articles()[1].triage_state,
        crate::triage::ArticleTriageState::Failed { reason } if reason == "AI worker stopped"
    ));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
}

#[test]
fn worker_stopped_settles_pending_requests_and_halts() {
    use crate::state::ModelDispatchHalt;
    let mut state = state_with_work(&["triage", "queued"], &["summary"], &["score"]);
    state.set_llm_max_in_flight(3);
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert_eq!(requests(&effects).len(), 3);
    state.halt_model_dispatch(ModelDispatchHalt::RunQuota("limit".into()));
    let (state, effects) = crate::update(state, worker_stop());
    assert!(requests(&effects).is_empty());
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
    assert!(matches!(
        state.model_dispatch_halt(),
        Some(ModelDispatchHalt::WorkerStopped)
    ));
    assert_eq!(state.pending_llm_request_ids().count(), 0);
    assert_eq!(state.triage().failed_count(), 2);
    assert_eq!(state.briefing().failed_summary_count(), 1);
    assert_eq!(state.signal_candidate().failed_count(), 1);
    assert!(state.run_progress().unwrap().is_terminal());
    let before = state.run_progress().unwrap().clone();
    let (state, effects) = crate::update(state, worker_stop());
    assert!(effects.is_empty());
    assert_eq!(state.run_progress(), Some(&before));
    let (_, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
}

#[test]
fn worker_stopped_survives_metadata_reload_and_new_runs() {
    let (state, _) = crate::update(state_with_work(&[], &[], &[]), worker_stop());
    let (state, _) = crate::update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions: [(PromptId::ArticleTriage, 1)].into(),
            effective_models: [(PromptId::ArticleTriage, "mock".into())].into(),
        },
    );
    assert!(state.worker_stopped());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(state.worker_stopped());
    assert!(!state.pipeline_run_armed());
    assert!(requests(&effects).is_empty());
    assert!(!state.run_failures().ai_stopped);
}

#[test]
fn no_request_while_ai_is_unavailable_after_triage_start_clears_halts() {
    let mut state = state_with_work(&[], &["waiting"], &[]);
    state.set_ai_availability(crate::AiAvailability::Unavailable {
        reason: crate::AiUnavailableReason::ModelWorkerStopped,
    });
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::WorkerStopped);
    crate::update::triage::start_triage_from_pretriage(&mut state);
    assert!(state.model_dispatch_halt().is_none());
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
    assert_eq!(state.article_model_requests_in_flight(), 0);
}

#[test]
fn worker_stopped_notice_says_restart() {
    let mut state = state_with_work(&[], &[], &[]);
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::AccessRefused(
        "denied".into(),
    ));
    let (state, _) = crate::update(state, worker_stop());
    assert!(matches!(
        state.model_dispatch_halt(),
        Some(crate::state::ModelDispatchHalt::AccessRefused(_))
    ));
    let expected =
        Some("AI features unavailable: the AI worker stopped unexpectedly. Restart the Harvester.");
    assert_eq!(state.view().ai_unavailable_message.as_deref(), expected);
    assert_eq!(
        state
            .run_completion_notice()
            .unwrap()
            .ai_stopped_message
            .as_deref(),
        expected
    );
}

#[test]
fn worker_stop_after_settlement_does_not_change_run_failures() {
    let (state, _) = crate::update(state_with_work(&[], &[], &[]), Msg::PipelineRunAdvance);
    assert!(state.run_progress().unwrap().is_terminal());
    let before = state.run_failures();
    let (mut state, _) = crate::update(state, worker_stop());
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::ProviderCredits(
        "credits".into(),
    ));
    assert_eq!(state.run_failures(), before);
}

#[test]
fn terminal_fault_blocks_refill_but_leaves_queued_replies_owned() {
    use crate::SystemFailureReason::*;
    for reason in [
        WorkerUnavailable,
        WorkerFault { stopping: true },
        WorkerFault { stopping: false },
    ] {
        let fatal = !matches!(reason, WorkerFault { stopping: false });
        let mut state = state_with_work(&["first", "second", "waiting"], &[], &[]);
        state.set_llm_max_in_flight(2);
        let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
        let ids = requests(&effects);
        let (state, effects) = completion(state, ids[0].0, LlmResultKind::SystemFailure { reason });
        assert_eq!(requests(&effects).is_empty(), fatal);
        assert!(state.pending_llm_request_ids().any(|id| id == ids[1].0));
        let (state, _) = completion(state, ids[1].0, clean_triage_result());
        assert_eq!(state.triage_cache().len(), 1);
        assert_eq!(state.run_failures().ai_stopped, fatal);
        assert!(
            !state.worker_stopped(),
            "only the forwarder closes the session"
        );
        if fatal {
            assert!(state.run_progress().unwrap().is_terminal());
            assert!(matches!(
                state.model_dispatch_halt(),
                Some(crate::state::ModelDispatchHalt::WorkerStopped)
            ));
        }
    }
}

#[test]
fn processing_failure_mid_run_stops_dispatch_but_keeps_in_flight_replies() {
    let mut state = state_with_work(&["first", "second", "waiting"], &[], &[]);
    state.set_llm_max_in_flight(2);
    let (mut state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    let ids = requests(&effects);
    assert_eq!(ids.len(), 2);
    crate::update::processing::fail(&mut state, "article list unreadable".into());
    assert_eq!(
        state.run_failures().processing_failure.as_deref(),
        Some("article list unreadable")
    );
    let (state, effects) = completion(state, ids[0].0, clean_triage_result());
    assert!(
        requests(&effects).is_empty(),
        "no request after the failure"
    );
    assert_eq!(state.triage_cache().len(), 1, "the in-flight reply is kept");
    assert!(state.pending_llm_request_ids().any(|id| id == ids[1].0));
    let (state, effects) = crate::update(state, Msg::PipelineRunAdvance);
    assert!(requests(&effects).is_empty());
    let (state, _) = completion(state, ids[1].0, clean_triage_result());
    assert_eq!(state.triage_cache().len(), 2);
    assert!(state.triage().articles().iter().any(|article| matches!(
        &article.triage_state,
        crate::triage::ArticleTriageState::Failed { reason } if reason == "article list unreadable"
    )));
}

#[test]
fn scoring_failure_class_table() {
    use crate::ScoringFailureClass::{Content, Wait};
    let reason = String::from("fixture failure");
    for (result, expected) in [
        (
            LlmResultKind::Success {
                output_json: "invalid JSON".into(),
                input_tokens: 0,
                output_tokens: 0,
                prompt_version: 1,
                resolved_model: "test-model".into(),
            },
            Content,
        ),
        (
            LlmResultKind::ValidationFailed {
                reason: reason.clone(),
                raw_response: "{}".into(),
            },
            Content,
        ),
        (
            LlmResultKind::Failed {
                reason: reason.clone(),
            },
            Content,
        ),
        (
            LlmResultKind::RateLimited {
                reason: reason.clone(),
            },
            Wait,
        ),
        (
            LlmResultKind::QuotaExhausted {
                reason: reason.clone(),
                origin: QuotaOrigin::Provider,
            },
            Wait,
        ),
        (LlmResultKind::AccessRefused { reason }, Wait),
        (
            LlmResultKind::SystemFailure {
                reason: crate::SystemFailureReason::WorkerUnavailable,
            },
            Wait,
        ),
    ] {
        let url = article("scoring").url;
        let mut state = state_with_work(&[], &[], &["scoring"]);
        state.signal_candidate_mut().mark_scoring(&url, 91);
        crate::update::signal_candidate::handle_signal_candidate_completion(
            &mut state, 91, &result,
        );
        assert!(
            matches!(state.signal_candidate().state_for(&url),
            Some(SignalCandidateState::Failed { class, .. }) if *class == expected),
            "{result:?}"
        );
    }

    let mut state = state_with_work(&[], &[], &["pending"]);
    let url = article("pending").url;
    state
        .signal_candidate_mut()
        .fail_all_pending(Wait, "halted");
    assert_eq!(
        state.signal_candidate().state_for(&url),
        Some(&SignalCandidateState::Failed {
            class: Wait,
            reason: "halted".into()
        })
    );

    let mut state = state_with_work(&[], &[], &["missing-snapshot"]);
    let url = article("missing-snapshot").url;
    state.clear_signal_candidate_input_snapshot(&url);
    assert!(dispatch_scoring(&mut state, &mut Vec::new()));
    assert_eq!(
        state.signal_candidate().state_for(&url),
        Some(&SignalCandidateState::Failed {
            class: Wait,
            reason: "missing scoring input snapshot".into()
        })
    );
}
