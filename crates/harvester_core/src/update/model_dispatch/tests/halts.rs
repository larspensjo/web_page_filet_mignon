//! Failures that stop all further requests, and how a failed score is classed.

use super::*;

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
