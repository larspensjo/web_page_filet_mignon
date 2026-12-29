//! When the meter is loading, ready or unavailable at startup.

use super::*;

#[test]
fn empty_output_folder_startup_reaches_ready_with_zero() {
    let (mut state, effects) = update(
        Fixture::new(&[]).hydrate(),
        Msg::RestoreCompletedJobs(vec![]),
    );
    assert!(effects.is_empty());
    assert!(state.take_pre_triage_refresh_evaluation_request().is_none());
    let state = replies(state);
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    assert_zero(&state, Status::NotScoredYet);
}

#[test]
fn prompt_context_failure_reads_unavailable_with_zero() {
    let f = Fixture::selected();
    let mut state = update(
        f.hydrate(),
        Msg::PromptContextsLoadFailed {
            reason: "required context missing".into(),
        },
    )
    .0;
    assert_zero(&state, Status::Unavailable);
    for msg in [
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
        metadata(),
        Msg::PromptTemplateFilesLoaded,
    ] {
        state = update(state, msg).0;
        assert_zero(&state, Status::Unavailable);
    }
    let state = load(state, &f.articles);
    assert!(!state.triage_metadata_ready());
    assert_eq!(state.startup_readiness(), Readiness::Unavailable);
    assert_zero(&state, Status::Unavailable);
}

#[test]
fn refused_result_store_reads_unavailable() {
    // Failure takes precedence over pending and cannot be erased by another store's success.
    let f = Fixture::selected();
    let state = f.hydrate_with_store_failure(Some("refused"));
    assert_zero(&state, Status::Unavailable);
    let state = load(replies(state), &f.articles);
    assert_eq!(state.signal_candidate_selection().selected_urls.len(), 2);
    assert_eq!(state.startup_readiness(), Readiness::Unavailable);
    assert_zero(&state, Status::Unavailable);
}

#[test]
fn startup_article_load_failure_reads_unavailable_then_recovers() {
    let f = Fixture::selected();
    let (state, id) = request_load(replies(f.hydrate()), &f.articles);
    let state = update(
        state,
        Msg::TriageArticlesLoadFailed {
            request_id: id,
            reason: "scan failed".into(),
        },
    )
    .0;
    assert_zero(&state, Status::Unavailable);
    let state = load(state, &f.articles);
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    assert_eq!(state.archive_meter_view().selected_count, 2);
}

#[test]
fn excluded_scored_article_is_not_counted_between_scan_and_pre_triage() {
    let mut f = Fixture::new(&[("a", Some(5), true, Some((90, "a")))]);
    f.articles[0].prepared_text = "tiny".into();
    let (state, id) = request_load(replies(f.hydrate()), &f.articles);
    let state = scan(state, id, &f.articles);
    assert!(state.pre_triage().is_resolved_included(&f.articles[0].url));
    assert_zero(&state, Status::Loading);
    let state = resolve(state, id, &f.articles);
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    assert!(!state.pre_triage().is_resolved_included(&f.articles[0].url));
    assert_zero(&state, Status::NotScoredYet);
}

#[test]
fn startup_message_orders_never_over_count() {
    fn permutations(
        prefix: &mut Vec<usize>,
        remaining: &mut Vec<usize>,
        output: &mut Vec<Vec<usize>>,
    ) {
        if remaining.is_empty() {
            output.push(prefix.clone());
            return;
        }
        for index in 0..remaining.len() {
            let value = remaining.remove(index);
            prefix.push(value);
            permutations(prefix, remaining, output);
            prefix.pop();
            remaining.insert(index, value);
        }
    }
    let f = Fixture::selected();
    let mut orders = vec![];
    permutations(&mut vec![], &mut (0..7).collect(), &mut orders);
    let mut checked = 0;
    for order in orders.into_iter().filter(|order| {
        let position = |value| order.iter().position(|x| *x == value).unwrap();
        position(4) < position(5) && position(5) < position(6)
    }) {
        // Tick dispatch can occur before or after any independent reply; the
        // worker pair must follow the requesting effect, in scan/resolution order.
        let mut state = f.hydrate();
        let mut request_id = None;
        for step in order {
            state = match step {
                0 => {
                    update(
                        state,
                        Msg::BriefingCheckpointLoaded {
                            invalid_date: false,
                            since_utc: None,
                            portfolio: Default::default(),
                        },
                    )
                    .0
                }
                1 => update(state, Msg::PromptTemplateFilesLoaded).0,
                2 => update(state, metadata()).0,
                3 => {
                    update(
                        state,
                        Msg::PromptContextsLoaded {
                            contexts: HashMap::new(),
                        },
                    )
                    .0
                }
                4 => {
                    let (next, id) = request_load(state, &f.articles);
                    request_id = Some(id);
                    next
                }
                5 => scan(state, request_id.unwrap(), &f.articles),
                6 => resolve(state, request_id.unwrap(), &f.articles),
                _ => unreachable!(),
            };
            assert!(state.archive_meter_view().selected_count <= 2);
            if state.startup_readiness() == Readiness::Ready {
                assert_eq!(state.archive_meter_view().selected_count, 2);
            } else {
                assert_zero(&state, Status::Loading);
            }
        }
        assert_eq!(state.startup_readiness(), Readiness::Ready);
        checked += 1;
    }
    assert_eq!(checked, 840);
}

#[test]
fn missing_or_blank_startup_metadata_reads_unavailable() {
    for id in [
        PromptId::ArticleTriage,
        PromptId::ArticleSummary,
        PromptId::ArticleSignalCandidate,
    ] {
        for blank in [false, true] {
            let Msg::LlmMetadataLoaded {
                active_versions,
                mut effective_models,
            } = metadata()
            else {
                unreachable!()
            };
            if blank {
                effective_models.insert(id, "  ".into());
            } else {
                effective_models.remove(&id);
            }
            let state = Fixture::selected().ready();
            assert_eq!(state.archive_meter_view().selected_count, 2);
            let state = update(
                state,
                Msg::LlmMetadataLoaded {
                    active_versions,
                    effective_models,
                },
            )
            .0;
            assert_zero(&state, Status::Unavailable);
        }
        let Msg::LlmMetadataLoaded {
            mut active_versions,
            effective_models,
        } = metadata()
        else {
            unreachable!()
        };
        active_versions.remove(&id);
        let state = Fixture::selected().ready();
        assert_eq!(state.archive_meter_view().selected_count, 2);
        let state = update(
            state,
            Msg::LlmMetadataLoaded {
                active_versions,
                effective_models,
            },
        )
        .0;
        assert_zero(&state, Status::Unavailable);
    }
}

#[test]
fn stale_article_replies_do_not_complete_startup_readiness() {
    let f = Fixture::selected();
    let (state, id) = request_load(replies(f.hydrate()), &f.articles);
    let state = scan(state, id + 1, &f.articles);
    let state = resolve(state, id + 1, &f.articles);
    let state = update(
        state,
        Msg::TriageArticlesLoadFailed {
            request_id: id + 1,
            reason: "stale".into(),
        },
    )
    .0;
    assert_zero(&state, Status::Loading);
    assert_eq!(state.startup_readiness(), Readiness::Pending);
}

#[test]
fn startup_replies_record_outcomes_after_run_configuration_is_frozen() {
    let f = Fixture::new(&[("a", Some(5), true, None)]);
    let (state, effects) = update(
        f.ready(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (state, _) = crate::fixture_support::complete_processing_start(state, effects, 100_000);
    assert!(state.pipeline_ready());
    let state = update(
        state,
        Msg::PromptContextsLoadFailed {
            reason: "late startup failure".into(),
        },
    )
    .0;
    assert_zero(&state, Status::Unavailable);
    let state = update(
        state,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    )
    .0;
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    let Msg::LlmMetadataLoaded {
        mut active_versions,
        effective_models,
    } = metadata()
    else {
        unreachable!()
    };
    active_versions.remove(&PromptId::ArticleSignalCandidate);
    let state = update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions,
            effective_models,
        },
    )
    .0;
    assert_zero(&state, Status::Unavailable);
    let state = update(state, metadata()).0;
    assert_eq!(state.startup_readiness(), Readiness::Ready);
}
