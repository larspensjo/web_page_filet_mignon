//! Counts the archive dialog pins when it opens.

use super::*;

fn archive_dialog_reply(effect: Effect) -> Msg {
    let Effect::OpenArchiveDialog {
        request_id,
        article_count,
        since_utc,
        portfolio_record,
        default_basename,
        pending_pre_triage_count,
        token_estimates,
        signal_candidate_default,
        signal_candidate_count,
        signal_candidate_scoring_done,
        signal_candidate_scoring_total,
        signal_candidate_token_estimates,
    } = effect
    else {
        panic!("expected OpenArchiveDialog");
    };
    Msg::ArchiveDialogReady {
        request_id,
        article_count,
        since_utc,
        portfolio_record: portfolio_record.map(Box::new),
        default_basename,
        default_file_exists: false,
        export_dir: Default::default(),
        pending_pre_triage_count,
        token_estimates,
        signal_candidate_default,
        signal_candidate_count,
        signal_candidate_scoring_done,
        signal_candidate_scoring_total,
        signal_candidate_token_estimates,
    }
}

fn shown_dialog_counts(
    state: AppState,
    ready: Msg,
) -> (DialogDefault, usize, usize, u32, u32, u32) {
    let (_, effects) = update(state, ready);
    match effects.as_slice() {
        [Effect::ShowArchiveDialog {
            signal_candidate_default,
            signal_candidate_excluded_count,
            full_archive_excluded_count,
            signal_candidate_scored_count,
            signal_candidate_failed_count,
            signal_candidate_scoring_total,
            ..
        }] => (
            *signal_candidate_default,
            *signal_candidate_excluded_count,
            *full_archive_excluded_count,
            *signal_candidate_scored_count,
            *signal_candidate_failed_count,
            *signal_candidate_scoring_total,
        ),
        _ => panic!("expected ShowArchiveDialog, got {effects:?}"),
    }
}

fn click_dialog(state: AppState) -> (AppState, Msg) {
    let (state, mut effects) = update(state, Msg::ArchiveClicked);
    assert_eq!(effects.len(), 1);
    (state, archive_dialog_reply(effects.remove(0)))
}

#[test]
fn archive_dialog_counts_left_out_articles_per_mode() {
    let cases = [
        (
            "only excluded",
            (90, 1, None, false),
            (DialogDefault::OffEmpty, 1, 1),
        ),
        (
            "one of two",
            (90, 1, Some((91, "other-event")), false),
            (DialogDefault::OnAllSettled, 1, 1),
        ),
        (
            "excluded below threshold",
            (40, 1, None, false),
            (DialogDefault::OffEmpty, 0, 1),
        ),
        (
            "identical excluded twins",
            (90, 1, Some((91, "excluded")), true),
            (DialogDefault::OffEmpty, 2, 1),
        ),
        (
            "older exclusion",
            (90, 0, None, false),
            (DialogDefault::OnAllSettled, 0, 0),
        ),
    ];
    let mut actual = Vec::new();
    let mut expected = Vec::new();
    for (name, (first_score, version, second, identical), expectation) in cases {
        let mut rows = vec![("a", Some(5), true, Some((first_score, "excluded")))];
        if second.is_some() {
            rows.push(("b", Some(5), true, if identical { None } else { second }));
        }
        let mut fixture = Fixture::new(&rows);
        if identical {
            fixture.articles[1].content_hash = fixture.articles[0].content_hash.clone();
        }
        fixture.exclusions.insert(OverrideKey {
            prompt_version: version,
            ..exclusion("excluded")
        });
        let mut state = fixture.ready();
        if identical {
            state = save_score(state, &fixture.articles[1], "excluded");
        }
        let (state, ready) = click_dialog(state);
        let (default, scored_excluded, full_excluded, _, _, _) = shown_dialog_counts(state, ready);
        actual.push((name, (default, scored_excluded, full_excluded)));
        expected.push((name, expectation));
    }
    assert_eq!(actual, expected);
}

fn mark_failed_attempt(state: &mut AppState, article: &LoadedArticle) {
    let session = state.signal_candidate_mut();
    session.enqueue(article.url.clone(), "fixture input".into());
    session.fail(
        &article.url,
        crate::ScoringFailureClass::Content,
        "invalid response",
    );
}

#[test]
fn archive_dialog_scored_count_ignores_failed_attempts() {
    for has_score in [true, false] {
        let fixture = Fixture::new(&[
            ("a", Some(5), true, has_score.then_some((90, "picked"))),
            ("b", Some(5), true, None),
        ]);
        let mut state = fixture.ready();
        mark_failed_attempt(&mut state, &fixture.articles[1]);
        let (state, ready) = click_dialog(state);
        let (default, _, _, scored, failed, attempts) = shown_dialog_counts(state, ready);
        assert_eq!(
            default,
            if has_score {
                DialogDefault::OnAllSettled
            } else {
                DialogDefault::OffEmpty
            }
        );
        assert_eq!(scored, u32::from(has_score));
        assert_eq!(attempts, scored + 1);
        assert_eq!(failed, 1);
    }
}

#[test]
fn dialog_counts_come_from_the_dialog_pin() {
    let mut fixture = Fixture::new(&[
        ("a", Some(5), true, Some((90, "excluded"))),
        ("b", Some(5), true, None),
    ]);
    fixture.exclusions.insert(exclusion("excluded"));
    let mut state = fixture.ready();
    mark_failed_attempt(&mut state, &fixture.articles[1]);
    let (state, ready) = click_dialog(state);
    let state = update(
        state,
        Msg::ToggleSignalCandidateExclusion {
            signal_key: "excluded".into(),
        },
    )
    .0;
    let state = save_score(state, &fixture.articles[1], "new-result");
    assert_eq!(state.saved_signal_count(), 2);
    assert!(state.signal_exclusions().excluded().is_empty());
    assert_eq!(
        shown_dialog_counts(state, ready),
        (DialogDefault::OffEmpty, 1, 1, 1, 1, 2)
    );
}

#[test]
fn archive_dialog_failed_count_follows_the_checkpoint_and_current_scores() {
    let fixture = Fixture::new(&[("a", Some(5), true, None)]);
    let article = &fixture.articles[0];
    for later_score in [false, true] {
        let mut state = fixture.ready();
        mark_failed_attempt(&mut state, article);
        if later_score {
            state = save_score(state, article, "later-score");
        }
        let (opened, ready) = click_dialog(state.clone());
        let (_, _, _, _, failed, _) = shown_dialog_counts(opened, ready);
        assert_eq!(failed, u32::from(!later_score));

        let state = move_checkpoint_past_fixture_articles(state);
        assert_eq!(state.signal_candidate().failed_count(), 1);
        let (state, ready) = click_dialog(state);
        assert_eq!(
            shown_dialog_counts(state, ready),
            (DialogDefault::OffEmpty, 0, 0, 0, 0, 1)
        );
    }
}
