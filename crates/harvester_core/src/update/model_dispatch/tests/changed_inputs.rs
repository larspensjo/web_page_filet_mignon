//! What happens to waiting and running work when an earlier result changes.

use super::*;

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
