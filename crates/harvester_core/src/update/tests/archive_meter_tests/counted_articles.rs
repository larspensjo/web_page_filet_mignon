//! Which saved articles the meter counts as picked or unsettled.

use super::*;

#[test]
fn idle_meter_count_equals_dialog_default_export_count() {
    let state = Fixture::selected().ready();
    assert_eq!(state.archive_meter_view().selected_count, 2);
    assert_eq!(state.archive_meter_view().unsettled_count, 0);
    dialog(state, DialogDefault::OnAllSettled);
}

#[test]
fn identical_content_with_different_slugs_agrees_in_meter_rows_dialog_and_export() {
    use harvester_engine::{archive_url_key, ArchiveFoldReason};
    let mut f = Fixture::new(&[
        ("a", Some(5), true, None),
        ("b", Some(5), true, None),
        ("c", Some(5), true, None),
    ]);
    f.articles[1].content_hash = f.articles[0].content_hash.clone();
    let keys = [
        "vistra-loan-nuclear-uprates",
        "entirely-different-slug",
        "doe-loan-vistra-nuclear-fleet-uprates",
    ];
    let mut state = f.ready();
    for (i, key) in keys.iter().enumerate() {
        state = save_score(state, &f.articles[i], key);
        assert_eq!(state.archive_meter_view().selected_count, 1);
        assert_eq!(
            state.archive_meter_view().selected_count,
            state.signal_candidate_selection().selected_urls.len()
        );
    }
    let rows = state.build_signal_candidate_rows();
    assert_eq!(rows.len(), 3);
    let rep = rows
        .iter()
        .find(|row| row.url == f.articles[0].url)
        .unwrap();
    assert_eq!(rep.outcome, Some(crate::SignalCandidateOutcome::Selected));
    for row in &rows {
        // Content twins do not enlarge the article's canonical-key group.
        let expected_dupes = usize::from(row.url != f.articles[1].url);
        assert_eq!(row.dupes_count, expected_dupes);
        if row.url != rep.url {
            assert_eq!(
                row.outcome,
                Some(crate::SignalCandidateOutcome::Deduplicated {
                    kept_gist: rep.gist_truncated.clone()
                })
            );
        }
    }
    let meter = state.archive_meter_view();
    let state = dialog(state, DialogDefault::OnAllSettled);
    let full_pin = state.pinned_full_archive_selection().unwrap();
    assert_eq!(full_pin.ordered_urls.len(), 2);
    assert!(full_pin
        .folds
        .values()
        .flatten()
        .all(|member| member.reason == ArchiveFoldReason::IdenticalContent));
    let request_id = state.archive_request_id();
    let (_, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "identical-test.md".into(),
            set_checkpoint: false,
            submitted_at: now(),
            use_summaries: true,
            use_signal_candidates: true,
        },
    );
    let (urls, folds) = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::ArchiveRequested {
                ordered_urls,
                folds,
                ..
            } => Some((ordered_urls, folds)),
            _ => None,
        })
        .unwrap();
    assert_eq!(urls.len(), meter.selected_count);
    assert_eq!(meter.token_estimate, 20);
    assert_eq!(urls, &[f.articles[0].url.clone()]);
    let members = &folds[&archive_url_key(&urls[0])];
    assert_eq!(members.len(), 2);
    assert_eq!(
        (&members[0].url, members[0].reason),
        (&f.articles[1].url, ArchiveFoldReason::IdenticalContent)
    );
    assert_eq!(
        (&members[1].url, members[1].reason),
        (&f.articles[2].url, ArchiveFoldReason::SameEvent)
    );
}

#[test]
fn restart_without_run_shows_saved_selection() {
    let state = Fixture::selected().ready();
    assert!(state.run_progress().is_none());
    assert_eq!(state.archive_meter_view().status, Status::Scored);
    assert_eq!(state.archive_meter_view().selected_count, 2);
    assert!(state.archive_meter_view().token_estimate > 0);
    dialog(state, DialogDefault::OnAllSettled);
}

#[test]
fn scored_but_none_selected_reads_zero_while_dialog_defaults_to_full_set() {
    let state = Fixture::new(&[("a", Some(5), true, Some((1, "low")))]).ready();
    assert_zero(&state, Status::Scored);
    let state = dialog(state, DialogDefault::OffEmpty);
    assert_eq!(state.archive_corpus().count(), 1);
}

#[test]
fn meter_does_not_read_scoring_session_state() {
    let mut state = Fixture::selected().ready();
    let meter = state.archive_meter_view();
    for a in Fixture::selected().articles {
        state
            .signal_candidate_mut()
            .enqueue(a.url.clone(), "input".into());
        assert_eq!(state.archive_meter_view(), meter);
        state.signal_candidate_mut().mark_scoring(&a.url, 99);
        assert_eq!(state.archive_meter_view(), meter);
        state
            .signal_candidate_mut()
            .fail(&a.url, crate::ScoringFailureClass::Content, "failed");
        assert_eq!(state.archive_meter_view(), meter);
    }
}

#[test]
fn meter_ignores_out_of_window_and_non_actionable_scores() {
    let mut f = Fixture::new(&[
        ("a", Some(5), true, Some((90, "a"))),
        ("old", Some(5), true, Some((90, "old"))),
        ("excluded", Some(5), true, Some((90, "excluded"))),
    ]);
    f.articles[1].fetched_utc = Some("2026-10-03T01:00:00Z".into());
    f.articles[2].prepared_text = "tiny".into();
    // Fetch date is part of the score input, so rebuild that entry's saved score under its actual identity.
    let configured = replies(AppState::new());
    let a = &f.articles[1];
    let skey = configured
        .current_summary_cache_key(&a.content_hash)
        .unwrap();
    let key = crate::update::signal_candidate::input_key_for_current_results(
        &configured,
        a,
        &triage(5),
        &skey,
        &summary(),
    )
    .unwrap();
    f.scores.insert(
        key,
        SignalCandidateCacheEntry {
            result: score("old", 90),
            created_at_utc: DATE.into(),
        },
    );
    let state = update(
        replies(f.hydrate()),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            portfolio: Default::default(),
            since_utc: Some("2026-10-03T06:00:00Z".into()),
        },
    )
    .0;
    let state = load(state, &f.articles);
    assert_eq!(state.archive_meter_view().selected_count, 1);
    for a in &f.articles {
        assert!(state
            .saved_results_for_url(&a.url)
            .unwrap()
            .signal
            .is_some());
    }
    assert_eq!(
        state
            .view()
            .signal_candidate_rows
            .iter()
            .filter(|r| r.outcome == Some(crate::SignalCandidateOutcome::Selected))
            .count(),
        3
    );
}

#[test]
fn unsettled_count_counts_only_unsettled_window_articles() {
    let cutoff = AppState::new().briefing_triage_policy().cutoff_exclusive;
    let scoring_cutoff = crate::update::signal_candidate::PRIORITY_CUTOFF_INCLUSIVE;
    let mut f = Fixture::new(&[
        ("triage", None, false, None),
        ("summary", Some(5), false, None),
        ("scoring", Some(5), true, None),
        ("failed", Some(5), true, None),
        ("below-summary", Some(cutoff), false, None),
        ("below-scoring", Some(scoring_cutoff - 1), true, None),
        ("scored", Some(5), true, Some((90, "scored"))),
        ("excluded", None, false, None),
        ("outside", None, false, None),
    ]);
    f.articles[7].prepared_text = "tiny".into();
    f.articles[8].fetched_utc = Some("2026-10-03T01:00:00Z".into());
    let state = update(
        replies(f.hydrate()),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            portfolio: Default::default(),
            since_utc: Some("2026-10-03T06:00:00Z".into()),
        },
    )
    .0;
    let mut state = load(state, &f.articles);
    let url = &f.articles[3].url;
    state
        .signal_candidate_mut()
        .enqueue(url.clone(), "input".into());
    state.signal_candidate_mut().fail(
        url,
        crate::ScoringFailureClass::Content,
        "last attempt failed",
    );
    let state = update(state, Msg::InputChanged(String::new())).0;
    assert_eq!(state.archive_meter_view().unsettled_count, 4);
    let UnfinishedWork::Known(work) = state.unfinished_work() else {
        panic!("unfinished work unknown")
    };
    assert_eq!(
        state.archive_meter_view().unsettled_count,
        work.in_progress + work.articles_with_work
    );
}
