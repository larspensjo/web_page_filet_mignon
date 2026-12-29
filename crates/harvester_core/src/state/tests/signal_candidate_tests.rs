use super::*;
use crate::{SignalCandidateOutcome, SignalCandidateRow};

#[test]
fn signal_candidate_rows_leave_gists_empty_for_scoring_and_failed_states() {
    let mut state = AppState::new();
    let scoring_url = "https://example.com/signal/scoring/".to_string() + &"a".repeat(96);
    let failed_url = "https://example.com/signal/failed/".to_string() + &"b".repeat(96);

    insert_done_job(&mut state, 1, &scoring_url);
    insert_done_job(&mut state, 2, &failed_url);
    state
        .signal_candidate_mut()
        .enqueue(scoring_url.clone(), "fixture-input".to_string());
    state.signal_candidate_mut().mark_scoring(&scoring_url, 7);
    state
        .signal_candidate_mut()
        .enqueue(failed_url.clone(), "fixture-input".to_string());
    state
        .signal_candidate_mut()
        .fail(&failed_url, crate::ScoringFailureClass::Content, "boom");

    let rows = state.build_signal_candidate_rows();

    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.gist_truncated.is_empty()));
}

fn complete_candidate(
    state: &mut AppState,
    url: &str,
    score: u8,
    signal_key: &str,
    tier: harvester_engine::llm::dto::SourceTier,
    gist: &str,
) {
    use harvester_engine::llm::dto::{Confidence, SignalCandidateResult};
    state
        .signal_candidate_mut()
        .enqueue(url.to_string(), "fixture-input".to_string());
    state.signal_candidate_mut().mark_scoring(url, 1);
    state.signal_candidate_mut().complete(
        url,
        SignalCandidateResult {
            signal_score: score,
            signal_key: signal_key.to_string(),
            themes: vec!["theme".to_string()],
            draft_gist: gist.to_string(),
            source_tier: tier,
            confidence: Confidence::High,
            reasoning: "r".to_string(),
            input_tokens: 100,
            output_tokens: 10,
        },
    );
    crate::fixture_support::save_session_results(state);
}

fn outcome_for<'a>(
    rows: &'a [SignalCandidateRow],
    url: &str,
) -> &'a Option<SignalCandidateOutcome> {
    &rows
        .iter()
        .find(|r| r.url == url)
        .expect("row present")
        .outcome
}

#[test]
fn outcome_classifies_selected_dedup_and_below_threshold() {
    use harvester_engine::llm::dto::SourceTier;
    let mut state = AppState::new();
    state.set_signal_candidate_threshold(60);

    let rep = "https://example.com/rep/".to_string() + &"a".repeat(96);
    let dupe = "https://example.com/dupe/".to_string() + &"b".repeat(96);
    let low = "https://example.com/low/".to_string() + &"c".repeat(96);
    insert_done_job(&mut state, 1, &rep);
    insert_done_job(&mut state, 2, &dupe);
    insert_done_job(&mut state, 3, &low);

    // rep and dupe share a signal_key; rep is Tier1 so it wins the cluster.
    complete_candidate(
        &mut state,
        &rep,
        90,
        "shared",
        SourceTier::Tier1,
        "kept gist text",
    );
    complete_candidate(
        &mut state,
        &dupe,
        85,
        "shared",
        SourceTier::Tier2,
        "dupe gist text",
    );
    complete_candidate(
        &mut state,
        &low,
        50,
        "solo",
        SourceTier::Tier1,
        "low gist text",
    );

    let rows = state.build_signal_candidate_rows();

    assert_eq!(
        outcome_for(&rows, &rep),
        &Some(SignalCandidateOutcome::Selected)
    );
    assert_eq!(
        outcome_for(&rows, &dupe),
        &Some(SignalCandidateOutcome::Deduplicated {
            kept_gist: "kept gist text".to_string()
        })
    );
    assert_eq!(
        outcome_for(&rows, &low),
        &Some(SignalCandidateOutcome::BelowThreshold)
    );
}

#[test]
fn outcome_deduplicates_canonical_model_access_restriction_keys() {
    use harvester_engine::llm::dto::SourceTier;
    let mut state = AppState::new();
    state.set_signal_candidate_threshold(60);

    let rep = "https://example.com/anthropic-rep/".to_string() + &"a".repeat(96);
    let dupe = "https://example.com/anthropic-dupe/".to_string() + &"b".repeat(96);
    insert_done_job(&mut state, 1, &rep);
    insert_done_job(&mut state, 2, &dupe);
    complete_candidate(
        &mut state,
        &rep,
        92,
        "anthropic-model-access-suspension-foreign-national-order",
        SourceTier::Tier2,
        "kept Anthropic access restriction gist",
    );
    complete_candidate(
        &mut state,
        &dupe,
        86,
        "anthropic-disables-fable-mythos-export-controls",
        SourceTier::Tier2,
        "duplicate Anthropic access restriction gist",
    );

    let rows = state.build_signal_candidate_rows();
    let dupe_row = rows.iter().find(|row| row.url == dupe).expect("dupe row");

    assert_eq!(
        outcome_for(&rows, &rep),
        &Some(SignalCandidateOutcome::Selected)
    );
    assert_eq!(
        &dupe_row.outcome,
        &Some(SignalCandidateOutcome::Deduplicated {
            kept_gist: "kept Anthropic access restriction gist".to_string()
        })
    );
    assert_eq!(dupe_row.dupes_count, 1);
}

#[test]
fn outcome_deduplicates_merged_event_keys() {
    use harvester_engine::llm::dto::SourceTier;
    let mut state = AppState::new();
    state.set_signal_candidate_threshold(60);

    let rep = "https://example.com/anthropic-rep/".to_string() + &"a".repeat(96);
    let dupe = "https://example.com/anthropic-dupe/".to_string() + &"b".repeat(96);
    let low = "https://example.com/vistra-low/".to_string() + &"c".repeat(96);
    insert_done_job(&mut state, 1, &rep);
    insert_done_job(&mut state, 2, &dupe);
    insert_done_job(&mut state, 3, &low);
    complete_candidate(
        &mut state,
        &rep,
        92,
        "vistra-4b-loan-nuclear-plant-upgrades",
        SourceTier::Tier2,
        "kept Vistra loan gist",
    );
    complete_candidate(
        &mut state,
        &dupe,
        86,
        "doe-loan-vistra-nuclear-fleet-uprates",
        SourceTier::Tier2,
        "duplicate Vistra loan gist",
    );
    complete_candidate(
        &mut state,
        &low,
        40,
        "doe-loan-vistra-nuclear-fleet-uprates",
        SourceTier::Tier2,
        "below-threshold Vistra loan gist",
    );

    let rows = state.build_signal_candidate_rows();
    let dupe_row = rows.iter().find(|row| row.url == dupe).expect("dupe row");

    assert_eq!(
        outcome_for(&rows, &rep),
        &Some(SignalCandidateOutcome::Selected)
    );
    assert_eq!(
        &dupe_row.outcome,
        &Some(SignalCandidateOutcome::Deduplicated {
            kept_gist: "kept Vistra loan gist".to_string()
        })
    );
    assert_eq!(dupe_row.dupes_count, 1);
    let low_row = rows.iter().find(|row| row.url == low).expect("low row");
    assert_eq!(
        low_row.outcome,
        Some(SignalCandidateOutcome::BelowThreshold)
    );
    assert_eq!(low_row.dupes_count, 1);
    let version = state
        .active_version_for(harvester_engine::llm::prompt::PromptId::ArticleSignalCandidate)
        .unwrap_or_default();
    state
        .signal_exclusions_mut()
        .add_exclusion(crate::signal_candidate::OverrideKey {
            signal_key: "vistra-4b-loan-nuclear-plant-upgrades".into(),
            prompt_id: harvester_engine::llm::prompt::PromptId::ArticleSignalCandidate.to_string(),
            prompt_version: version,
        });
    let rows = state.build_signal_candidate_rows();
    assert_eq!(
        outcome_for(&rows, &rep),
        &Some(SignalCandidateOutcome::Excluded)
    );
    assert_eq!(
        outcome_for(&rows, &dupe),
        &Some(SignalCandidateOutcome::Selected)
    );
    assert_eq!(
        rows.iter().find(|row| row.url == dupe).unwrap().dupes_count,
        1
    );
    assert_eq!(
        rows.iter().find(|row| row.url == low).unwrap().dupes_count,
        1
    );
}

#[test]
fn outcome_marks_excluded_clusters() {
    use harvester_engine::llm::dto::SourceTier;
    let mut state = AppState::new();
    state.set_signal_candidate_threshold(60);
    let url = "https://example.com/excl/".to_string() + &"d".repeat(96);
    insert_done_job(&mut state, 1, &url);
    complete_candidate(&mut state, &url, 90, "drop-me", SourceTier::Tier1, "gist");

    let version = state
        .active_version_for(harvester_engine::llm::prompt::PromptId::ArticleSignalCandidate)
        .unwrap_or_default();
    state
        .signal_exclusions_mut()
        .add_exclusion(crate::signal_candidate::OverrideKey {
            signal_key: "drop-me".to_string(),
            prompt_id: harvester_engine::llm::prompt::PromptId::ArticleSignalCandidate.to_string(),
            prompt_version: version,
        });

    let rows = state.build_signal_candidate_rows();
    assert_eq!(
        outcome_for(&rows, &url),
        &Some(SignalCandidateOutcome::Excluded)
    );
}

#[test]
fn rows_order_selected_then_dedup_then_below_threshold() {
    use harvester_engine::llm::dto::SourceTier;
    let mut state = AppState::new();
    state.set_signal_candidate_threshold(60);
    let rep = "https://example.com/o-rep/".to_string() + &"a".repeat(96);
    let dupe = "https://example.com/o-dupe/".to_string() + &"b".repeat(96);
    let low = "https://example.com/o-low/".to_string() + &"c".repeat(96);
    insert_done_job(&mut state, 1, &rep);
    insert_done_job(&mut state, 2, &dupe);
    insert_done_job(&mut state, 3, &low);
    complete_candidate(&mut state, &rep, 90, "shared", SourceTier::Tier1, "rep");
    complete_candidate(&mut state, &dupe, 88, "shared", SourceTier::Tier2, "dupe");
    complete_candidate(&mut state, &low, 50, "solo", SourceTier::Tier1, "low");

    let rows = state.build_signal_candidate_rows();
    let order: Vec<&Option<SignalCandidateOutcome>> = rows.iter().map(|r| &r.outcome).collect();
    assert_eq!(order[0], &Some(SignalCandidateOutcome::Selected));
    assert!(matches!(
        order[1],
        Some(SignalCandidateOutcome::Deduplicated { .. })
    ));
    assert_eq!(order[2], &Some(SignalCandidateOutcome::BelowThreshold));
}

#[test]
fn results_rows_carry_scoring_waiting_and_failed_states() {
    use crate::{LlmResultKind, SignalCandidateRowState, SystemFailureReason};
    use harvester_engine::llm::dto::SourceTier;

    let mut state = AppState::new();
    let selected = "https://example.com/picked";
    let failed = "https://example.com/a-failed";
    let scoring = "https://example.com/scoring";
    let waiting = "https://example.com/z-wait";
    for (index, url) in [selected, failed, scoring, waiting].into_iter().enumerate() {
        insert_done_job(&mut state, index as u64 + 1, url);
    }
    complete_candidate(
        &mut state,
        selected,
        84,
        "picked",
        SourceTier::Tier1,
        "picked gist",
    );
    for (url, id) in [(scoring, 1), (waiting, 2), (failed, 3)] {
        state
            .signal_candidate_mut()
            .enqueue(url.into(), "input".into());
        state.signal_candidate_mut().mark_scoring(url, id);
    }
    for (id, result) in [
        (
            2,
            LlmResultKind::SystemFailure {
                reason: SystemFailureReason::WorkerStopped("connection".into()),
            },
        ),
        (
            3,
            LlmResultKind::Failed {
                reason: "bad response".into(),
            },
        ),
    ] {
        crate::update::signal_candidate::handle_signal_candidate_completion(
            &mut state, id, &result,
        );
    }
    state.job_list_mode = JobListMode::Results;
    let states = state
        .view()
        .signal_candidate_rows
        .into_iter()
        .map(|row| row.state_label)
        .collect::<Vec<_>>();
    assert_eq!(
        states,
        [
            SignalCandidateRowState::Scored,
            SignalCandidateRowState::Scoring,
            SignalCandidateRowState::Waiting {
                reason: "connection".into(),
                retries_next_run: false
            },
            SignalCandidateRowState::Failed {
                reason: "bad response".into()
            },
        ]
    );
}

#[test]
fn saved_score_replaces_a_session_failure_row() {
    use crate::{ScoringFailureClass, SignalCandidateRowState};
    use harvester_engine::llm::dto::SourceTier;

    let mut state = AppState::new();
    let url = "https://example.com/saved-score";
    insert_done_job(&mut state, 1, url);
    complete_candidate(
        &mut state,
        url,
        93,
        "saved-result",
        SourceTier::Tier1,
        "saved gist",
    );
    *state.signal_candidate_mut() = Default::default();
    state
        .signal_candidate_mut()
        .enqueue(url.into(), "another input".into());
    state
        .signal_candidate_mut()
        .fail(url, ScoringFailureClass::Wait, "later session failure");
    let rows = state.build_signal_candidate_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state_label, SignalCandidateRowState::Scored);
    assert_eq!(rows[0].score, 93);
}
