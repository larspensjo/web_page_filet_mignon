//! How the count follows new scores, exclusions, configuration and checkpoints.

use super::*;

#[test]
fn mid_session_result_write_failure_keeps_meter_and_dialog_selection() {
    let state = Fixture::selected().ready();
    let meter = state.archive_meter_view();
    assert_eq!(meter.selected_count, 2);
    assert!(meter.token_estimate > 0);
    let state = update(
        state,
        Msg::ResultStoreUnavailable {
            reason: "result write failed: disk full".into(),
        },
    )
    .0;
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    assert_eq!(state.archive_meter_view(), meter);
    dialog(state, DialogDefault::OnAllSettled);
}

#[test]
fn late_exclusions_lower_the_count_like_a_toggle() {
    let mut f = Fixture::selected();
    let overrides = std::mem::take(&mut f.exclusions);
    let state = f.ready();
    assert_eq!(state.archive_meter_view().selected_count, 3);
    let state = update(
        state,
        Msg::SignalCandidateOverridesLoaded {
            overrides: overrides.into_iter().map(Into::into).collect(),
        },
    )
    .0;
    assert_eq!(state.archive_meter_view().selected_count, 2);
    let state = update(
        state,
        Msg::ToggleSignalCandidateExclusion {
            signal_key: "excluded".into(),
        },
    )
    .0;
    assert_eq!(state.archive_meter_view().selected_count, 3);
}

#[test]
fn scoring_key_invalidation_drops_to_zero_without_triage_fallback() {
    for case in 0..3 {
        let state = Fixture::selected().ready();
        // Re-sending startup replies is a test shortcut for a configuration change.
        let msg = if case == 1 {
            Msg::PromptContextsLoaded {
                contexts: [(
                    PromptId::ArticleSignalCandidate,
                    vec![("topic".into(), "changed".into())],
                )]
                .into_iter()
                .collect(),
            }
        } else {
            let Msg::LlmMetadataLoaded {
                mut active_versions,
                mut effective_models,
            } = metadata()
            else {
                unreachable!()
            };
            if case == 0 {
                active_versions.insert(PromptId::ArticleSignalCandidate, 2);
            } else {
                effective_models.insert(PromptId::ArticleSummary, "changed-model".into());
            }
            Msg::LlmMetadataLoaded {
                active_versions,
                effective_models,
            }
        };
        let state = update(state, msg).0;
        let meter = state.archive_meter_view();
        assert_eq!(meter.status, Status::NotScoredYet);
        assert_eq!(meter.selected_count, 0);
        assert_eq!(meter.token_estimate, 0);
        assert_eq!(meter.unsettled_count, 4);
        assert_eq!(state.archive_corpus().count(), 4);
    }
}

#[test]
fn fresh_window_after_checkpoint_archive_reads_zero_then_grows() {
    let f = Fixture::selected();
    let state = dialog(f.ready(), DialogDefault::OnAllSettled);
    let request_id = state.archive_request_id();
    let (state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: true,
            submitted_at: now(),
            use_summaries: true,
            use_signal_candidates: true,
        },
    );
    assert!(!state.signal_exclusions().excluded().is_empty());
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { .. })));
    let (state, effects) = update(
        state,
        Msg::ArchiveExportCompleted {
            request_id,
            path: "archive.md".into(),
            doc_count: 2,
            requested_checkpoint: Some(now()),
        },
    );
    let save_id = effects
        .iter()
        .find_map(|e| match e {
            Effect::SaveBriefingCheckpoint { save_id, .. } => Some(*save_id),
            _ => None,
        })
        .unwrap();
    let (state, effects) = update(
        state,
        Msg::BriefingCheckpointSaveSucceeded {
            write_sequence: 1,
            save_id,
        },
    );
    assert!(state.signal_exclusions().excluded().is_empty());
    assert!(effects.iter().any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { overrides } if overrides.is_empty())));

    assert_zero(&state, Status::NotScoredYet);
    let mut fresh = Fixture::new(&[
        ("new-a", Some(5), true, None),
        ("new-b", Some(5), true, None),
        ("new-c", Some(5), true, None),
    ]);
    for a in &mut fresh.articles {
        a.fetched_utc = Some("2026-10-03T13:00:00Z".into());
    }
    // Re-sending cache hydration is a test shortcut for a configuration change.
    let state = update(
        state,
        Msg::TriageCacheHydrated {
            cache: fresh.triages.clone(),
        },
    )
    .0;
    let state = update(
        state,
        Msg::SummaryCacheHydrated {
            cache: fresh.summaries.clone(),
        },
    )
    .0;
    let mut state = load(state, &fresh.articles);
    for (index, cluster) in ["one", "one", "two"].into_iter().enumerate() {
        state = save_score(state, &fresh.articles[index], cluster);
        assert_eq!(
            state.archive_meter_view().selected_count,
            if index < 2 { 1 } else { 2 }
        );
    }
}

#[test]
fn newly_scored_early_key_regroups_meter_from_three_groups_to_two() {
    let f = Fixture::new(&[
        ("a", Some(5), true, None),
        ("b", Some(5), true, None),
        ("c", Some(5), true, None),
        ("d", Some(5), true, None),
        ("k", Some(5), true, None),
    ]);
    let mut state = f.ready();
    for (index, key) in crate::signal_key_merge::REGROUPING_KEYS.iter().enumerate() {
        state = save_score(state, &f.articles[index], key);
        let count = state.archive_meter_view().selected_count;
        assert_eq!(
            count,
            state.signal_candidate_selection().selected_urls.len()
        );
        assert_eq!(count, [1, 1, 2, 3, 2][index]);
        assert_eq!(state.archive_meter_view().unsettled_count, 4 - index);
    }
    let count = state.archive_meter_view().selected_count;
    let state = dialog(state, DialogDefault::OnAllSettled);
    let request_id = state.archive_request_id();
    let (_, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "regroup-test.md".into(),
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
    assert_eq!(urls.len(), count);
    assert_eq!(folds.values().map(Vec::len).sum::<usize>(), 3);
    assert!(folds
        .values()
        .flatten()
        .all(|member| member.reason == harvester_engine::ArchiveFoldReason::SameEvent));
}

#[test]
fn mid_run_count_equals_recomputed_selection_while_scoring_is_pending() {
    let f = Fixture::new(&[
        ("a", Some(5), true, None),
        ("b", Some(5), true, None),
        ("c", Some(5), true, None),
        ("d", Some(5), true, None),
    ]);
    let state = f.ready();
    let (state, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (mut state, mut effects) =
        crate::fixture_support::complete_processing_start(state, effects, 100_000);
    let mut completed = 0;
    loop {
        let selected_count = state.archive_meter_view().selected_count;
        assert_eq!(
            selected_count,
            state.signal_candidate_selection().selected_urls.len()
        );
        assert!(selected_count <= 2);
        assert!(selected_count < f.articles.len());
        let Some(id) = super::super::support::request_id_for_prompt(
            &effects,
            PromptId::ArticleSignalCandidate,
        ) else {
            break;
        };
        let url = state.signal_candidate().url_for_request(id).unwrap();
        assert!(
            state.saved_results_for_url(url).is_some(),
            "scoring must have an indexed article before completion"
        );
        let cluster = if completed < 2 {
            "first-event-cluster"
        } else {
            "second-event-cluster"
        };
        let result = serde_json::to_string(&score(cluster, 90)).unwrap();
        let mut metadata = super::super::support::summary_metadata("score-model", 100, 10);
        metadata.prompt_id = PromptId::ArticleSignalCandidate;
        (state, effects) = update(
            state,
            Msg::LlmCompleted {
                request_id: id,
                result: crate::LlmResultKind::Success {
                    output_json: result,
                    input_tokens: 100,
                    output_tokens: 10,
                    prompt_version: 1,
                    resolved_model: "score-model".into(),
                },
                metadata: Some(metadata),
            },
        );
        completed += 1;
        if completed == 1 {
            // A download joins an already active run. It gains index membership at
            // the resolved article load, before its asynchronous score can return.
            let downloaded = article("downloaded");
            for msg in [
                Msg::InputChanged(downloaded.url.clone()),
                Msg::UrlsSubmitted,
                Msg::JobDone {
                    job_id: 5,
                    result: crate::JobResultKind::Success,
                    extracted_links: vec![],
                    final_url: None,
                    fetched_utc: Some(now().to_rfc3339()),
                },
            ] {
                state = update(state, msg).0;
                assert_eq!(state.archive_meter_view().selected_count, 1);
            }
            assert!(state.saved_results_for_url(&downloaded.url).is_none());
            let tkey = state
                .current_triage_cache_key(&downloaded.content_hash)
                .unwrap();
            let skey = state
                .current_summary_cache_key(&downloaded.content_hash)
                .unwrap();
            for record in [
                SavedResult::Triage(
                    tkey,
                    TriageCacheEntry {
                        result: triage(5),
                        created_at_utc: DATE.into(),
                    },
                ),
                SavedResult::Summary(
                    skey,
                    SummaryCacheEntry {
                        result: summary(),
                        created_at_utc: DATE.into(),
                    },
                ),
            ] {
                state = update(
                    state,
                    Msg::ValidatedResultReceived {
                        record: Box::new(record),
                    },
                )
                .0;
                assert_eq!(state.archive_meter_view().selected_count, 1);
            }
            let mut articles = f.articles.clone();
            articles.push(downloaded.clone());
            state = load(state, &articles);
            assert!(state.saved_results_for_url(&downloaded.url).is_some());
            assert_eq!(state.archive_meter_view().selected_count, 1);
        }
    }
    assert_eq!(completed, 5);
    assert_eq!(state.archive_meter_view().selected_count, 2);
    assert_eq!(state.archive_meter_view().unsettled_count, 0);
}
