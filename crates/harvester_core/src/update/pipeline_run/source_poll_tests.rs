//! How source polling settles and how its failures are reported.

use super::*;

#[test]
fn total_source_failure_marks_scanning_failed() {
    let state = tick(AppState::new(), 0);
    let state = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 2 }).0;
    let source_id = SourceId::new("failed-source").expect("valid source id");
    let state = crate::update::test_support::update(
        state,
        Msg::SourcePollFailed {
            source_id: source_id.clone(),
            error: "first failure".into(),
        },
    )
    .0;
    let state = crate::update::test_support::update(
        state,
        Msg::SourcePollFailed {
            source_id,
            error: "second failure".into(),
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;
    let scan = &state.run_progress().expect("run").stages[PipelineStage::ScanningSources.index()];
    assert_eq!(
        (scan.status, scan.completed, scan.failed),
        (StageStatus::Failed, 0, 2)
    );
}

#[test]
fn poll_only_run_becomes_terminal_when_source_poll_settles() {
    let state = tick(AppState::new(), 0);
    let (state, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert_eq!(
        crate::update::test_support::without_records(effects),
        vec![Effect::ResetRunQuotas, Effect::PollAllSources]
    );
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 1 }).0;
    let state = crate::update::test_support::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("poll-only-source").expect("valid source id"),
            urls: Vec::new(),
            kind: SourceKind::Rss,
            parsed: 0,
            dedup_filtered: 0,
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;

    assert!(matches!(state.pipeline_run_phase(), PipelineRunPhase::Idle));
    assert!(state.run_progress().expect("poll run").terminal);
    assert!(!state.view().run_progress.run_active);
}

#[test]
fn desktop_notice_names_the_unreadable_source_list() {
    let state = tick(AppState::new(), 0);
    let (state, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let state = crate::update::test_support::update(
        state,
        Msg::SourceRegistryProblem {
            path: ".sources.ron".into(),
            problem: crate::SourceRegistryProblem::Unreadable {
                error: "parse error".into(),
            },
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 0 }).0;
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;
    let notice = state
        .view()
        .run_completion_notice
        .expect("completion notice");
    assert_eq!(
        notice.source_failure_message.as_deref(),
        Some("Source list .sources.ron could not be read: parse error. No sources were polled."),
    );
}

#[test]
fn source_list_problem_from_a_manual_poll_is_not_repeated_by_a_run_without_a_poll() {
    let state = tick(AppState::new(), 0);
    let (mut state, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let effects = crate::update::polling::handle_poll_sources_clicked(&mut state);
    assert_eq!(effects, [Effect::PollAllSources]);
    let state = crate::update::test_support::update(
        state,
        Msg::SourceRegistryProblem {
            path: ".sources.ron".into(),
            problem: crate::SourceRegistryProblem::Unreadable {
                error: "parse error".into(),
            },
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 0 }).0;
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;
    assert!(
        state.source_registry_failure_message().is_some(),
        "the manual poll must keep its problem"
    );
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let state = crate::update::test_support::update(state, Msg::PipelineRunAdvance).0;
    let notice = state
        .view()
        .run_completion_notice
        .expect("completion notice");
    assert_eq!(
        notice.source_failure_message, None,
        "a run that did not poll repeated an old source-list problem"
    );
}

#[test]
fn failed_sources_are_summarized_on_the_run_notice() {
    let state = tick(AppState::new(), 0);
    let (state, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let mut state = crate::update::test_support::update(state, Msg::PollStarted { total: 6 }).0;
    let payment = "Brave API HTTP 402 Payment Required (check the Brave plan and billing)";
    let failures = [
        ("brave-a", payment),
        ("feed-rss", "HTTP error 429 Too Many Requests"),
        ("brave-b", payment),
        ("brave-c", payment),
        ("brave-d", payment),
    ];
    for (source, error) in failures {
        state = crate::update::test_support::update(
            state,
            Msg::SourcePollFailed {
                source_id: SourceId::new(source).expect("valid source id"),
                error: error.into(),
            },
        )
        .0;
    }
    state = crate::update::test_support::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("working-source").expect("valid source id"),
            urls: Vec::new(),
            kind: SourceKind::Rss,
            parsed: 0,
            dedup_filtered: 0,
        },
    )
    .0;
    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;

    let notice = state.run_completion_notice().expect("completion notice");
    assert_eq!(
        notice.source_failure_message.as_deref(),
        Some(
            "5 of 6 sources failed. \
             Brave API HTTP 402 Payment Required (check the Brave plan and billing): \
             4 sources (brave-a, brave-b and 2 more). \
             HTTP error 429 Too Many Requests: feed-rss."
        )
    );
    assert!(notice.ai_stopped_message.is_none());
}

#[test]
fn skipped_sources_count_as_scanned_not_failed() {
    let state = tick(AppState::new(), 0);
    let (state, _) = crate::update(
        state,
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let state = crate::update::test_support::update(state, Msg::PollStarted { total: 1 }).0;
    let state = crate::update::test_support::update(
        state,
        Msg::SourcePollSkipped {
            source_id: SourceId::new("brave-a").expect("valid source id"),
            kind: SourceKind::Brave,
            reason: "searched 3 hours ago".into(),
        },
    )
    .0;
    let scanned =
        &state.run_progress().expect("active run").stages[PipelineStage::ScanningSources.index()];
    assert_eq!((scanned.completed, scanned.failed), (1, 0));

    let state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;
    let stats = state.source_states().last_completed_poll_stats();
    assert_eq!(stats.len(), 1);
    assert_eq!(stats[0].skipped.as_deref(), Some("searched 3 hours ago"));
    let notice = state.run_completion_notice().expect("completion notice");
    assert!(notice.source_failure_message.is_none());
}

#[test]
fn run_without_source_failures_has_no_source_message() {
    let (state, articles) = prepare_pipeline(1, 0);
    let state = run_to_completion(state, &articles, &[true]);
    let notice = state.run_completion_notice().expect("completion notice");
    assert!(notice.source_failure_message.is_none());
}
