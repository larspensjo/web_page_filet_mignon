//! A missing or unreadable source list, and when it fails the morning.

use super::*;

fn report_source_list_problem(state: AppState, problem: crate::SourceRegistryProblem) -> AppState {
    let (state, effects) = update(
        state,
        Msg::SourceRegistryProblem {
            path: ".sources.ron".into(),
            problem,
        },
    );
    assert!(effects.is_empty());
    state
}

#[test]
fn missing_source_list_counts_for_morning_and_explicit_path_only() {
    let ordinary =
        report_source_list_problem(AppState::new(), crate::SourceRegistryProblem::Missing);
    assert!(ordinary.source_registry_failure_message().is_none());
    let mut explicit = AppState::new();
    explicit.set_source_registry_path_explicit(true);
    let explicit = report_source_list_problem(explicit, crate::SourceRegistryProblem::Missing);
    assert!(
        explicit.source_registry_failure_message().is_some(),
        "explicit source path must count"
    );
    let morning = report_source_list_problem(
        normal(&Fixture::selected()),
        crate::SourceRegistryProblem::Missing,
    );
    assert!(
        morning.source_registry_failure_message().is_some(),
        "morning must count"
    );
}

#[test]
fn source_list_problem_survives_a_poll_without_a_run() {
    let mut state = AppState::new();
    let effects = crate::update::polling::handle_poll_sources_clicked(&mut state);
    assert_eq!(effects, [Effect::PollAllSources]);
    assert!(state.run_progress().is_none());
    let state = report_source_list_problem(
        state,
        crate::SourceRegistryProblem::Unreadable {
            error: "parse error".into(),
        },
    );
    let state = update(state, Msg::PollStarted { total: 0 }).0;
    let state = update(state, Msg::AllSourcesPollEnded).0;
    assert!(
        state.source_registry_failure_message().is_some(),
        "unreadable list was lost"
    );
    let mut next = state;
    let effects = crate::update::polling::handle_poll_sources_clicked(&mut next);
    assert_eq!(effects, [Effect::PollAllSources]);
    assert!(
        next.source_registry_failure_message().is_none(),
        "old problem survived a new poll"
    );
}

#[test]
fn source_list_problem_is_read_at_gate_time_whatever_the_message_order() {
    let fixture = Fixture::selected();
    for problem_arrives_first in [true, false] {
        let state = fixture.hydrate();
        let state = if problem_arrives_first {
            report_source_list_problem(state, crate::SourceRegistryProblem::Missing)
        } else {
            state
        };
        let (state, _) = set_up(
            metadata_replies(state),
            persisted(A, record(START, Some(LAST), None)),
            observation(SidecarObservation::Missing, None),
            true,
        );
        let state = if problem_arrives_first {
            state
        } else {
            report_source_list_problem(state, crate::SourceRegistryProblem::Missing)
        };
        let state = load_window(state, &fixture.articles, START);
        let (state, effects) = request(state, now());
        assert_eq!(
            state
                .batch_archive_outcome()
                .and_then(|outcome| outcome.reason),
            Some(BatchArchiveReason::SourceRegistryUnreadable),
            "problem_arrives_first={problem_arrives_first}"
        );
        assert!(effects.is_empty());
    }
}

#[test]
fn unreadable_source_list_fails_morning_with_its_reason() {
    use crate::state::ModelDispatchHalt;
    let fixture = Fixture::selected();
    for halt in [
        None,
        Some(ModelDispatchHalt::RunQuota("budget".into())),
        Some(ModelDispatchHalt::AccessRefused("denied".into())),
    ] {
        let mut state = normal(&fixture);
        if let Some(halt) = halt {
            state.halt_model_dispatch(halt);
        }
        let state = report_source_list_problem(
            state,
            crate::SourceRegistryProblem::Unreadable {
                error: "parse error".into(),
            },
        );
        let (state, effects) = request(state, now());
        assert_eq!(
            state
                .batch_archive_outcome()
                .and_then(|outcome| outcome.reason),
            Some(BatchArchiveReason::SourceRegistryUnreadable),
        );
        assert!(effects.is_empty());
        assert_eq!(
            state.batch_archive_outcome().unwrap().status,
            BatchArchiveStatus::CycleFailed
        );
        assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    }

    let (state, _) = set_up(
        metadata_replies(fixture.hydrate()),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    let state = report_source_list_problem(
        state,
        crate::SourceRegistryProblem::Unreadable {
            error: "parse error".into(),
        },
    );
    assert_cycle_failed(state, BatchArchiveReason::SavedResultsUnavailable);
}
