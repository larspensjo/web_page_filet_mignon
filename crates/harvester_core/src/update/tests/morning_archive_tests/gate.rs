//! What blocks a morning archive, in which order, and what does not.

use super::*;

#[test]
fn no_save_morning_fails_cycle_with_runtime_state_unreadable() {
    let fixture = Fixture::selected();
    let (state, _) = update(
        metadata_replies(fixture.hydrate()),
        Msg::RuntimeStateUnavailable {
            file: ".harvester_state.ron".into(),
            cause: crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            },
        },
    );
    let (state, startup) = set_up(
        state,
        persisted(A, record(START, Some(LAST), None)),
        observation(sidecar(LAST), Some(windowed(START, LAST))),
        true,
    );
    let (state, effects) = acknowledge(state, &startup);
    no_load(&effects);
    assert!(state.batch_archive_window_ready());
    assert_eq!(state.batch_archive_since_utc(), Some(date(LAST)));
    let state = load_window(state, &fixture.articles, LAST);
    let (running, polling) = update(
        state.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (finished, publication) = request(running, now());
    assert!(
        polling.iter().chain(&publication).all(|effect| !matches!(
            effect,
            Effect::PollAllSources | Effect::ArchiveRequested { .. }
        )),
        "no-save morning run polled or published"
    );
    assert!(publication.is_empty(), "the gate should not save an intent");
    let outcome = finished
        .batch_archive_outcome()
        .expect("terminal morning outcome");
    assert_eq!(outcome.status, BatchArchiveStatus::CycleFailed);
    assert_eq!(
        outcome.reason.map(BatchArchiveReason::as_str),
        Some("runtime_state_unreadable")
    );

    let state = update(
        state,
        Msg::ResultStoreUnavailable {
            reason: "refused".into(),
        },
    )
    .0;
    assert_cycle_failed(
        update(state.clone(), Msg::BatchArchiveInterrupted).0,
        BatchArchiveReason::Interrupted,
    );
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    let outcome = state
        .batch_archive_outcome()
        .expect("terminal morning outcome");
    assert_eq!(
        outcome.reason.map(BatchArchiveReason::as_str),
        Some("runtime_state_unreadable")
    );
}

#[test]
fn no_save_session_rules_apply_to_morning() {
    let (state, _) = update(
        normal(&Fixture::selected()),
        Msg::RuntimeStateUnavailable {
            file: ".harvester_state.ron".into(),
            cause: crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            },
        },
    );
    let view = state.view();
    assert!(!view.run_enabled);
    assert!(!view.archive_enabled);
    let notice = state.runtime_state_notice().unwrap();
    let view_notice = view.runtime_state_unavailable_message.as_deref().unwrap();
    assert!(view_notice.starts_with(notice));
    assert!(view_notice.contains("Add URLs"), "{view_notice}");
    let (_, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.is_empty());
}

#[test]
fn refused_key_morning_gate_commits_no_omissions() {
    let fixture = Fixture::new(&[
        ("retry", Some(5), true, None),
        ("other", Some(5), true, Some((95, "other"))),
    ]);
    let mut prior = record(START, Some(LAST), None);
    prior
        .left_out
        .insert("https://example.org/older".into(), None);
    let state = ready(
        &fixture,
        persisted(A, prior.clone()),
        observation(SidecarObservation::Missing, None),
        true,
        START,
    );
    let state = fail_article(
        state,
        &fixture.articles[0],
        FailedStage::Scoring,
        crate::LlmResultKind::AccessRefused {
            reason: "denied".into(),
        },
    );
    let (state, effects) = request(state, now());
    assert!(
        effects.is_empty(),
        "refused run attempted a save or publication"
    );
    let outcome = state.batch_archive_outcome().unwrap();
    assert_eq!(outcome.status, BatchArchiveStatus::CycleFailed);
    assert_eq!(outcome.reason, Some(BatchArchiveReason::AiAccessRefused));
    assert!(outcome.left_out.is_empty());
    assert_eq!(
        state
            .morning_archive
            .as_ref()
            .unwrap()
            .resolved_record()
            .left_out,
        prior.left_out
    );
}

#[test]
fn morning_gate_reports_refusal_after_credit_halt() {
    let fixture = Fixture::new(&[("retry", Some(5), true, None)]);
    let mut state = normal(&fixture);
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::ProviderCredits(
        "credits".into(),
    ));
    let state = fail_article(
        state,
        &fixture.articles[0],
        FailedStage::Scoring,
        crate::LlmResultKind::AccessRefused {
            reason: "denied".into(),
        },
    );
    assert_cycle_failed(state, BatchArchiveReason::AiAccessRefused);
}

#[test]
fn morning_gate_orders_refusal_against_other_run_failures() {
    use BatchArchiveReason as R;
    let refusal = GateFacts {
        interrupted: false,
        runtime_state_withheld: false,
        result_store_refused: false,
        readiness: Readiness::Ready,
        processing_failed: false,
        ai_available: true,
        source_registry_failed: false,
        model_halt: Some(&crate::state::ModelDispatchHalt::AccessRefused(
            "denied".into(),
        )),
        sources_scanned: 1,
        failed_sources: 0,
    };
    for (facts, expected) in [
        (
            GateFacts {
                interrupted: true,
                ..refusal
            },
            R::Interrupted,
        ),
        (
            GateFacts {
                runtime_state_withheld: true,
                ..refusal
            },
            R::RuntimeStateUnreadable,
        ),
        (
            GateFacts {
                result_store_refused: true,
                ..refusal
            },
            R::ResultStoreUnavailable,
        ),
        (
            GateFacts {
                readiness: Readiness::Unavailable,
                ..refusal
            },
            R::SavedResultsUnavailable,
        ),
        (
            GateFacts {
                failed_sources: 1,
                ..refusal
            },
            R::AiAccessRefused,
        ),
    ] {
        assert_eq!(morning_block_reason(facts), Some(expected), "{facts:?}");
    }
}

#[test]
fn quota_halt_blocks_even_with_a_selection_and_keeps_the_window() {
    use crate::state::ModelDispatchHalt;
    let mut fixture = Fixture::selected();
    fixture.articles.push(article("unfinished"));
    for halt in [
        ModelDispatchHalt::RunQuota("limit".into()),
        ModelDispatchHalt::ProviderCredits("credits".into()),
        ModelDispatchHalt::RateLimit("rate".into()),
    ] {
        let mut state = normal(&fixture);
        state.halt_model_dispatch(halt);
        let (state, effects) = request(state, now());
        assert!(effects.is_empty());
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::QuotaHalted),
        );
        let outcome = state.batch_archive_outcome().unwrap();
        assert!(outcome.left_out.is_empty());
        assert_eq!(outcome.window, None);
        assert_eq!(state.batch_archive_since_utc(), Some(date(START)));
    }
}

#[test]
fn stop_before_archive_blocks_without_saving_omissions() {
    let (state, effects) = update(
        normal(&Fixture::new(&[("withdrawn", Some(5), false, None)])),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.contains(&Effect::PollAllSources));
    let state = update(state, Msg::StopFinishClicked).0;
    assert_cycle_failed(state, BatchArchiveReason::Interrupted);
}

#[test]
fn gate_interrupt_precedes_all_other_reasons() {
    let state = update(normal(&Fixture::selected()), Msg::BatchArchiveInterrupted).0;
    let state = update(
        state,
        Msg::ResultStoreUnavailable {
            reason: "refused".into(),
        },
    )
    .0;
    assert_cycle_failed(state, BatchArchiveReason::Interrupted);
}

#[test]
fn gate_store_refusal_precedes_readiness() {
    let fixture = Fixture::selected();
    let (state, _) = set_up(
        metadata_replies(fixture.hydrate_with_store_failure(Some("refused"))),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert_ne!(state.startup_readiness(), Readiness::Ready);
    assert_cycle_failed(state, BatchArchiveReason::ResultStoreUnavailable);
}

#[test]
fn gate_requires_readiness() {
    let (state, _) = set_up(
        metadata_replies(Fixture::selected().hydrate()),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert_cycle_failed(state, BatchArchiveReason::SavedResultsUnavailable);
}

#[test]
fn gate_total_failure_is_based_on_current_source_intake() {
    let (mut state, effects) = update(
        normal(&Fixture::selected()),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.contains(&Effect::PollAllSources));
    state = update(state, Msg::PollStarted { total: 1 }).0;
    state = update(
        state,
        Msg::SourcePollFailed {
            source_id: harvester_engine::SourceId::new("bad").unwrap(),
            error: "failed".into(),
        },
    )
    .0;
    state = update(state, Msg::AllSourcesPollEnded).0;
    assert_cycle_failed(state, BatchArchiveReason::TotalFailure);
}

#[test]
fn gate_ignores_failed_downloads_with_no_download_successes() {
    let mut state = normal(&Fixture::selected());
    crate::update::pipeline_run::begin_run_if_needed(&mut state);
    let run = state.run_progress_mut().unwrap();
    run.stage_mut(crate::PipelineStage::ScanningSources).total = 1;
    run.stage_mut(crate::PipelineStage::ScanningSources)
        .completed = 1;
    run.stage_mut(crate::PipelineStage::DownloadingArticles)
        .failed = 3;
    let (_, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested {
            use_summaries: true,
            ..
        }
    ));
}

#[test]
fn morning_gate_ignores_deferrals_when_no_download_succeeds() {
    let mut state = normal(&Fixture::selected());
    crate::update::pipeline_run::begin_run_if_needed(&mut state);
    let run = state.run_progress_mut().unwrap();
    run.stage_mut(crate::PipelineStage::ScanningSources).total = 1;
    run.stage_mut(crate::PipelineStage::ScanningSources)
        .completed = 1;
    let id = state
        .ingest_urls(vec!["https://example.com/held".into()], now())
        .enqueued_job_ids[0];
    let (state, _) = update(state, Msg::JobDeferred { job_id: id });
    let (_, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested {
            use_summaries: true,
            ..
        }
    ));
}

#[test]
fn gate_ignores_whole_state_source_failures_from_earlier_runs() {
    let mut state = normal(&Fixture::selected());
    state.record_source_error(
        &harvester_engine::SourceId::new("bad").unwrap(),
        "prior run".into(),
    );
    export(state, now());
}

#[test]
fn gate_zero_selected_does_not_fall_back_to_full_mode() {
    let f = Fixture::new(&[("below", Some(5), true, Some((1, "below")))]);
    let state = normal(&f);
    let (_, desktop) = update(state.clone(), Msg::ArchiveClicked);
    assert!(desktop.iter().any(|effect| matches!(
        effect,
        Effect::OpenArchiveDialog {
            signal_candidate_default: DialogDefault::OffEmpty,
            ..
        }
    )));
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(state.briefing_since_utc(), Some(date(START)));
}

#[test]
fn gate_exports_signal_with_summaries_even_when_desktop_defaults_to_full() {
    let mut state = normal(&Fixture::selected());
    state
        .signal_candidate_mut()
        .enqueue("https://other.example/article".into(), "fixture".into());
    state
        .signal_candidate_mut()
        .mark_scoring("https://other.example/article", 987);
    let (_, desktop) = update(state.clone(), Msg::ArchiveClicked);
    assert!(desktop.iter().any(|effect| matches!(
        effect,
        Effect::OpenArchiveDialog {
            signal_candidate_default: DialogDefault::OffPartial,
            ..
        }
    )));
    let (_, effect) = export(state, now());
    assert!(
        matches!(effect, Effect::ArchiveRequested { external: Some(_), use_summaries: true, ordered_urls, summaries, requested_checkpoint, .. }
        if ordered_urls.len() == 2 && !summaries.is_empty() && requested_checkpoint == Some(now()))
    );
}

#[test]
fn morning_processing_failure_at_start() {
    check_processing_failure(false);
}

#[test]
fn morning_processing_failure_on_later_load() {
    check_processing_failure(true);
}

fn check_processing_failure(later: bool) {
    let f = Fixture::new(&[
        ("low", Some(1), false, None),
        ("missing", None, false, None),
    ]);
    let stored = persisted(A, record(START, Some(LAST), None));
    let (state, _) = set_up(
        metadata_replies(f.hydrate()),
        stored,
        observation(SidecarObservation::Missing, None),
        true,
    );
    let state = load_window_with_projection(state, &f.articles[..1], &f.articles, START);
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let state = crate::update(state, Msg::PollStarted { total: 1 }).0;
    let state = if later {
        let (state, _) = crate::fixture_support::complete_processing_start(state, effects, 100_000);
        assert!(state.processing_start.is_none());
        let mut state = crate::update(
            state,
            Msg::EvaluatePreTriageRefresh {
                ordered_urls: f.articles.iter().map(|a| a.url.clone()).collect(),
                triggered_by_job_done: true,
            },
        )
        .0;
        for _ in 0..200 {
            state = crate::update(state, Msg::tick_at(now())).0;
            if state.triage_in_flight_request_id().is_some() {
                break;
            }
        }
        let request_id = state.triage_in_flight_request_id().unwrap();
        crate::update(
            state,
            Msg::TriageArticlesLoadFailed {
                request_id,
                reason: "load".into(),
            },
        )
        .0
    } else {
        let request_id = state
            .processing_start
            .as_ref()
            .unwrap()
            .configuration_request
            .unwrap();
        crate::update(
            state,
            Msg::ProcessingConfigurationFailed {
                request_id,
                reason: "configuration".into(),
            },
        )
        .0
    };
    let state = crate::update(state, Msg::AllSourcesPollEnded).0;
    assert!(state.run_progress().unwrap().is_terminal());
    assert!(state.run_failures().processing_failure.is_some());
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::SavedResultsUnavailable),
    );
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn morning_gate_orders_ai_unavailable_and_emits_no_effects() {
    use crate::state::ModelDispatchHalt as H;
    use BatchArchiveReason as R;
    let facts = GateFacts {
        interrupted: false,
        runtime_state_withheld: false,
        result_store_refused: false,
        readiness: Readiness::Ready,
        processing_failed: false,
        source_registry_failed: false,
        ai_available: false,
        model_halt: None,
        sources_scanned: 1,
        failed_sources: 0,
    };
    for (input, expected) in [
        (facts, R::AiUnavailable),
        (
            GateFacts {
                runtime_state_withheld: true,
                ..facts
            },
            R::RuntimeStateUnreadable,
        ),
        (
            GateFacts {
                processing_failed: true,
                ..facts
            },
            R::SavedResultsUnavailable,
        ),
        (
            GateFacts {
                source_registry_failed: true,
                ..facts
            },
            R::SourceRegistryUnreadable,
        ),
        (
            GateFacts {
                model_halt: Some(&H::AccessRefused("denied".into())),
                ..facts
            },
            R::AiAccessRefused,
        ),
        (
            GateFacts {
                model_halt: Some(&H::RunQuota("quota".into())),
                ..facts
            },
            R::AiUnavailable,
        ),
        (
            GateFacts {
                ai_available: true,
                model_halt: Some(&H::WorkerStopped),
                ..facts
            },
            R::AiUnavailable,
        ),
    ] {
        assert_eq!(morning_block_reason(input), Some(expected));
    }
    let state = normal(&Fixture::selected());
    let (state, _) = update(
        state,
        Msg::LlmWorkerStopped {
            reason: "AI worker stopped".into(),
        },
    );
    assert_cycle_failed(state, R::AiUnavailable);
}
