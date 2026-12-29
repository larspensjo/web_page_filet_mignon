//! When Stop, Archive and the AI features are available, and the reasons shown.

use super::*;

#[test]
fn missing_api_key_disables_ai_and_explains_why() {
    let mut state = AppState::new();
    state.set_ai_availability(AiAvailability::Unavailable {
        reason: AiUnavailableReason::MissingApiKey,
    });
    assert_eq!(
        state.view().ai_unavailable_message.as_deref(),
        Some("AI features unavailable: OpenAI key is unavailable (Harvester/OpenAI)")
    );
    assert_eq!(
        state.view().llm_quota.severity,
        crate::llm_quota_view::LlmQuotaSeverity::Unavailable
    );
    assert!(!state.triage_ai_available());
    assert!(!state.briefing_ai_available());
}

#[test]
fn available_ai_has_no_unavailable_message() {
    let mut state = AppState::new();
    state.set_ai_availability(AiAvailability::Available);
    assert!(state.view().ai_unavailable_message.is_none());
    assert_ne!(
        state.view().llm_quota.severity,
        crate::llm_quota_view::LlmQuotaSeverity::Unavailable
    );
}

#[test]
fn missing_triage_model_disables_ai_and_explains_why() {
    let mut state = AppState::new();
    state.set_ai_availability(AiAvailability::Unavailable {
        reason: AiUnavailableReason::NoTriageModel,
    });
    assert_eq!(
        state.view().ai_unavailable_message.as_deref(),
        Some("AI features unavailable: no triage model is available")
    );
    assert_eq!(
        state.view().llm_quota.severity,
        crate::llm_quota_view::LlmQuotaSeverity::Unavailable
    );
    assert!(!state.triage_ai_available());
}

#[test]
fn stop_button_disables_when_session_is_running_but_work_has_settled() {
    use crate::briefing::LoadedArticle;
    use crate::triage::{ArticleTriageResult, TriageSession};

    let mut state = AppState::new();
    state.start_session();

    let mut triage = TriageSession::new_loading(None);
    triage.set_articles(vec![LoadedArticle {
        url: "https://example.com/1".to_string(),
        source_title: None,
        prepared_text: "text".to_string(),
        content_hash: "hash-1".to_string(),
        fetched_utc: None,
    }]);
    triage.transition_to_triaging();
    triage.complete_article(
        0,
        ArticleTriageResult {
            category: "News".to_string(),
            priority: 5,
            tags: Vec::new(),
            rationale: "ok".to_string(),
            input_tokens: 1,
            output_tokens: 1,
        },
    );
    triage.complete();
    state.set_triage(triage);
    crate::fixture_support::save_session_results(&mut state);

    let view = state.view();
    assert_eq!(state.session, SessionState::Running);
    assert!(
        !view.stop_finish_button.is_enabled(),
        "settled triage should not leave Stop / Finish active"
    );
}

#[test]
fn stop_button_enables_when_running_session_has_in_flight_jobs() {
    let mut state = AppState::new();
    state.start_session();
    state.jobs.insert(
        1,
        JobState {
            url: "https://queued.example".to_string(),
            stage: Stage::Queued,
            outcome: None,
            ..Default::default()
        },
    );

    let view = state.view();
    assert!(view.stop_finish_button.is_enabled());
}

#[test]
fn archive_disabled_reason_explains_run_and_export() {
    let mut state = AppState::new();
    assert!(state.view().archive_enabled);
    state.begin_archive_export(1);
    assert!(!state.view().archive_enabled);
    assert_eq!(
        state.view().archive_disabled_reason.as_deref(),
        Some("An archive export is already running.")
    );
    state.finish_archive_export(1);

    crate::update::test_support::arm_admitted(&mut state);
    for (phase, expected_state) in [
        (crate::PipelineRunPhase::Requested, crate::RunState::Active),
        (
            crate::PipelineRunPhase::Stopping,
            crate::RunState::Stopping { in_flight: 0 },
        ),
    ] {
        state.set_pipeline_run_phase(phase);
        let view = state.view();
        assert_eq!(view.run_state, expected_state);
        assert!(!view.archive_enabled);
        assert_eq!(
            view.archive_disabled_reason.as_deref(),
            Some("Archive is available when the run has finished.")
        );
    }
    state = update(
        state,
        Msg::RuntimeStateUnavailable {
            file: ".harvester_state.ron".into(),
            cause: crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            },
        },
    )
    .0;
    let view = state.view();
    assert!(!view.archive_enabled);
    assert_eq!(view.archive_disabled_reason, view.run_disabled_reason);
    assert!(view
        .archive_disabled_reason
        .unwrap()
        .contains("Run, Resume, Add URLs and Archive are off"));
}
