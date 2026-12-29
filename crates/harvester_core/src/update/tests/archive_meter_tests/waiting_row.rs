//! What a row waiting for its score promises.

use super::*;

#[test]
fn waiting_row_only_promises_a_retry_inside_the_current_scoring_window() {
    use crate::{ScoringFailureClass, SignalCandidateRowState};
    let fixture = Fixture::new(&[("a", Some(5), true, None)]);
    let article = &fixture.articles[0];
    let mut state = fixture.ready();
    state
        .signal_candidate_mut()
        .enqueue(article.url.clone(), "fixture input".into());
    state
        .signal_candidate_mut()
        .fail(&article.url, ScoringFailureClass::Wait, "connection lost");
    let row_state = |state: &AppState| {
        state
            .view()
            .signal_candidate_rows
            .into_iter()
            .find(|row| row.url == article.url)
            .expect("waiting article is still visible")
            .state_label
    };
    assert_eq!(
        row_state(&state),
        SignalCandidateRowState::Waiting {
            reason: "connection lost".into(),
            retries_next_run: true,
        }
    );
    let state = move_checkpoint_past_fixture_articles(state);
    assert_eq!(
        row_state(&state),
        SignalCandidateRowState::Waiting {
            reason: "connection lost".into(),
            retries_next_run: false,
        }
    );
}
