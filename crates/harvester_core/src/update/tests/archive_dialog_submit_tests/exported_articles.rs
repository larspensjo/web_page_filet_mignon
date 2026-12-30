//! Which articles are exported, compared with what the dialog showed.

use super::*;

#[test]
fn archive_submit_drops_future_scored_article_in_full_and_signal_modes() {
    init_logging();
    let mut state = complete_triage_state_for_test(2);
    complete_signal_candidate(&mut state, 0, 90, "before-until");
    complete_signal_candidate(&mut state, 1, 90, "at-until");
    crate::fixture_support::save_session_results(&mut state);
    state.saved_articles_loaded(
        state
            .saved_results_entries()
            .map(|entry| {
                let mut article = entry.article.clone();
                if article.url.ends_with("/1") {
                    article.fetched_utc = Some("2026-09-28T12:00:01Z".into());
                }
                article
            })
            .collect(),
    );
    let submitted_at = "2026-09-28T12:00:00.1Z".parse().unwrap();
    for use_signal_candidates in [false, true] {
        let (state, _) = update(state.clone(), Msg::ArchiveClicked);
        let request_id = state.archive_request_id();
        let (_, effects) = update(
            state,
            Msg::ArchiveDialogSubmitted {
                request_id,
                basename: "archive.md".into(),
                set_checkpoint: true,
                submitted_at,
                use_summaries: false,
                use_signal_candidates,
            },
        );
        let ordered_urls = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::ArchiveRequested { ordered_urls, .. } => Some(ordered_urls),
                _ => None,
            })
            .expect("export requested");
        assert_eq!(
            ordered_urls,
            ["https://triage-complete.com/0"],
            "signal mode: {use_signal_candidates}"
        );
    }
}

#[test]
fn archive_submit_promotes_first_in_window_fold_member_and_drops_out_of_window_members() {
    use crate::signal_candidate::SignalCandidateArchiveSelection;
    use harvester_engine::{
        archive_url_key, ArchiveFoldReason, ArchiveFoldedArticle, WindowArticle,
    };

    init_logging();
    let since = "2026-09-28T12:00:00Z";
    let until = "2026-09-28T12:00:02Z";
    let before = "2026-09-28T11:59:59Z";
    let inside = "2026-09-28T12:00:01Z";
    let future = "2026-09-28T12:00:03Z";
    let url = |index| format!("https://triage-complete.com/{index}");
    let member = |index| ArchiveFoldedArticle {
        url: url(index),
        reason: ArchiveFoldReason::SameEvent,
        signal_key: None,
    };
    let dates = [
        future, future, since, inside, future, until, inside, until, before, since,
    ];
    let mut state = complete_triage_state_for_test(dates.len());
    state.saved_articles_loaded(
        dates
            .into_iter()
            .enumerate()
            .map(|(index, date)| WindowArticle {
                url: url(index),
                source_title: None,
                content_hash: format!("hash-tc-{index}"),
                fetched_utc: Some(date.into()),
            })
            .collect(),
    );
    let (mut state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    state.pin_signal_candidate_selection(SignalCandidateArchiveSelection::new(
        vec![url(0), url(4), url(6)],
        [
            (
                archive_url_key(&url(0)),
                vec![member(1), member(2), member(3)],
            ),
            (archive_url_key(&url(4)), vec![member(5)]),
            (
                archive_url_key(&url(6)),
                vec![member(7), member(8), member(9)],
            ),
        ]
        .into(),
        60,
        String::new(),
        String::new(),
        Default::default(),
        false,
    ));
    state.set_briefing_since_utc(Some(since.parse().unwrap()));
    let (_, effects) = submit_archive(state, request_id, until.parse().unwrap(), true);
    let (ordered_urls, folds) = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::ArchiveRequested {
                ordered_urls,
                folds,
                ..
            } => Some((ordered_urls, folds)),
            _ => None,
        })
        .expect("export requested");
    assert_eq!(ordered_urls, [url(2), url(6)]);
    assert_eq!(
        folds,
        [
            (archive_url_key(&url(2)), vec![member(3)]),
            (archive_url_key(&url(6)), vec![member(9)]),
        ]
        .into()
    );
}

#[test]
fn archive_open_and_submit_use_identical_pinned_corpus() {
    init_logging();
    let state = complete_triage_state_for_test(2);

    let (state, open_effects) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();

    let open_effect = open_effects
        .into_iter()
        .find(|e| matches!(e, Effect::OpenArchiveDialog { .. }))
        .expect("OpenArchiveDialog effect expected");
    let open_count = match open_effect {
        Effect::OpenArchiveDialog { article_count, .. } => article_count,
        _ => unreachable!(),
    };
    assert_eq!(
        open_count, 2,
        "open dialog should report 2 pinned triage articles"
    );

    let (_state, submit_effects) = submit_archive(
        state,
        request_id,
        "2026-09-29T00:00:00Z".parse().unwrap(),
        false,
    );
    let submit_effect = submit_effects
        .into_iter()
        .find(|e| matches!(e, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match submit_effect {
        Effect::ArchiveRequested { ordered_urls, .. } => {
            assert_eq!(
                ordered_urls,
                vec![
                    "https://triage-complete.com/0".to_string(),
                    "https://triage-complete.com/1".to_string()
                ],
                "submitted export must use the pinned triage corpus"
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn refresh_between_open_and_submit_uses_pinned_snapshot() {
    init_logging();

    let triage_url = "https://triage-complete.com/0";
    let state = complete_triage_state_for_test(1);

    let (state, open_effects) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let open_count = open_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::OpenArchiveDialog { article_count, .. } => Some(article_count),
            _ => None,
        })
        .expect("OpenArchiveDialog effect expected");
    assert_eq!(open_count, 1, "open dialog must see 1 triage article");

    let pre_triage_url = "https://pretriage.com/1";
    let state = add_completed_job_for_test(state, pre_triage_url);
    let (state, request_id2) = tick_until_dispatch(state);
    let retained = state
        .triage()
        .articles()
        .iter()
        .map(|a| LoadedArticle {
            url: a.url.clone(),
            source_title: a.source_title.clone(),
            prepared_text: a.prepared_text.clone(),
            content_hash: a.content_hash.clone(),
            fetched_utc: a.fetched_utc.clone(),
        })
        .collect::<Vec<_>>();
    let (state, _) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: request_id2,
            delta: harvester_engine::TriageArticleDelta::full_window(
                retained
                    .into_iter()
                    .chain(loaded_pre_triage_articles(&[pre_triage_url]))
                    .collect(),
                100_000,
            ),
        },
    );
    assert_eq!(
        state.archive_corpus().count(),
        1,
        "archive corpus must still see 1 triage article after pre-triage refresh"
    );

    let (_state, submit_effects) = submit_archive(
        state,
        request_id,
        "2026-09-29T00:00:00Z".parse().unwrap(),
        false,
    );
    let submit_effect = submit_effects
        .into_iter()
        .find(|e| matches!(e, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match submit_effect {
        Effect::ArchiveRequested { ordered_urls, .. } => {
            assert_eq!(
                ordered_urls,
                vec![triage_url.to_string()],
                "submit must use pinned triage corpus from open time, not pre-triage"
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn parity_a_pre_triage_ready_archive_count_is_zero_pending_count_is_nonzero() {
    init_logging();
    let urls = &["https://parity-a.com/1", "https://parity-a.com/2"];
    let state = ready_pre_triage_state(urls);
    let since = chrono::DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    let (state, open_effects) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let (archive_count, pending_count) = open_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::OpenArchiveDialog {
                article_count,
                pending_pre_triage_count,
                ..
            } => Some((article_count, pending_pre_triage_count)),
            _ => None,
        })
        .expect("OpenArchiveDialog effect expected");
    assert_eq!(
        archive_count, 0,
        "archive must be empty when only pre-triage is ready"
    );
    assert_eq!(
        pending_count,
        urls.len(),
        "pending count must equal the number of pre-triage ready articles"
    );

    let (_state, submit_effects) = submit_archive(state, request_id, since, false);
    let submit_urls = submit_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::ArchiveRequested { ordered_urls, .. } => Some(ordered_urls),
            _ => None,
        })
        .expect("ArchiveRequested effect expected");
    assert_eq!(
        submit_urls,
        Vec::<String>::new(),
        "submit must export zero URLs when only pre-triage is ready"
    );
}

#[test]
fn parity_b_triage_complete_corpus_count_dialog_count_urls_match() {
    init_logging();
    let state = complete_triage_state_for_test(2);

    let expected_count = state.archive_corpus().count();
    let expected_urls: Vec<String> = state.archive_corpus().ordered_urls().to_vec();
    assert!(
        expected_count > 0,
        "corpus must be non-empty for a meaningful parity test"
    );

    let (state, open_effects) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let dialog_count = open_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::OpenArchiveDialog { article_count, .. } => Some(article_count),
            _ => None,
        })
        .expect("OpenArchiveDialog effect expected");
    assert_eq!(
        dialog_count, expected_count,
        "OpenArchiveDialog article_count must equal corpus.count()"
    );

    let (_state, submit_effects) = submit_archive(
        state,
        request_id,
        "2026-09-29T00:00:00Z".parse().unwrap(),
        false,
    );
    let submit_urls = submit_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::ArchiveRequested { ordered_urls, .. } => Some(ordered_urls),
            _ => None,
        })
        .expect("ArchiveRequested effect expected");
    assert_eq!(
        submit_urls.len(),
        expected_count,
        "ArchiveRequested url count must equal corpus.count()"
    );
    assert_eq!(
        submit_urls, expected_urls,
        "ArchiveRequested URLs must match corpus.ordered_urls()"
    );
}

#[test]
fn checkpoint_set_does_not_reduce_corpus_count_to_zero() {
    init_logging();
    let mut state = complete_triage_state_for_test(2);

    let checkpoint = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    state.set_briefing_since_utc(Some(checkpoint));
    assert_eq!(
        state.briefing_since_utc(),
        Some(checkpoint),
        "checkpoint must be set before the test"
    );

    assert!(
        state.archive_corpus().count() > 0,
        "corpus count must be non-zero even when briefing checkpoint is set"
    );
    let expected_count = state.archive_corpus().count();
    let expected_urls: Vec<String> = state.archive_corpus().ordered_urls().to_vec();

    let (state, open_effects) = update(state, Msg::ArchiveClicked);
    let dialog_since_utc = open_effects
        .iter()
        .find_map(|e| match e {
            Effect::OpenArchiveDialog { since_utc, .. } => Some(*since_utc),
            _ => None,
        })
        .expect("OpenArchiveDialog effect expected");
    let dialog_count = open_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::OpenArchiveDialog { article_count, .. } => Some(article_count),
            _ => None,
        })
        .expect("OpenArchiveDialog effect (article_count) expected");

    assert_eq!(
        dialog_since_utc,
        Some(checkpoint),
        "OpenArchiveDialog must propagate the briefing checkpoint as since_utc"
    );
    assert_eq!(
        dialog_count, expected_count,
        "OpenArchiveDialog article_count must equal corpus.count() — checkpoint must not reduce it"
    );
    assert!(
        dialog_count > 0,
        "article_count must be non-zero when checkpoint is set and triage has completed articles"
    );

    let request_id = state.archive_request_id();
    let (_state, submit_effects) = submit_archive(
        state,
        request_id,
        "2026-09-29T00:00:00Z".parse().unwrap(),
        false,
    );
    let submit_urls = submit_effects
        .into_iter()
        .find_map(|e| match e {
            Effect::ArchiveRequested { ordered_urls, .. } => Some(ordered_urls),
            _ => None,
        })
        .expect("ArchiveRequested effect expected");
    assert_eq!(
        submit_urls.len(),
        expected_count,
        "ArchiveRequested url count must equal corpus.count() even with checkpoint set"
    );
    assert_eq!(
        submit_urls, expected_urls,
        "submit URLs must match corpus URLs even with checkpoint set"
    );
}
