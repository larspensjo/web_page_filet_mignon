//! Which work gets a free slot first.

use super::*;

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
