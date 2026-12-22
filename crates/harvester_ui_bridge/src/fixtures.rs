use std::collections::HashMap;

use chrono::{DateTime, Utc};
use harvester_core::morning_archive::PortfolioRecord;
use harvester_core::{
    AiAvailability, AiUnavailableReason, AppState, CompletedJobSnapshot, Effect, JobListMode,
    LinkSnapshotRecord, LlmResultKind, Msg, SelectedJobVisibility, StoredKeyState,
};
use harvester_engine::{llm::prompt::PromptId, SourceId, SourceKind};

use crate::{partition_effects, project, SnapshotEnvelope, UiCommand};

const FIXTURE_TIME: i64 = 1_700_000_000;

pub fn named_snapshots() -> Vec<(&'static str, SnapshotEnvelope)> {
    let empty = reduce(AppState::new(), Msg::tick_at(time(0)));
    let hydrated_empty =
        add_llm_metadata(reduce(empty.clone(), Msg::RestoreCompletedJobs(Vec::new())));
    assert_eq!(
        hydrated_empty.startup_inputs().initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Empty
    );
    assert_eq!(
        hydrated_empty.startup_readiness(),
        harvester_core::StartupReadinessStatus::Ready
    );
    let with_corpus = idle_with_corpus(&empty);
    let (archive_working, archive_done, archive_failed) = archive_export_states(&with_corpus);
    let last_24_hours = idle_last_24_hours(&empty);
    let with_selection = selected_fixture_state(&empty);
    let run_in_progress = run_in_progress_with_failures();
    let run_finished = completed_run_state();
    let run_with_deferral = run_finished_with_download_deferral();
    let run_budget_stopped = run_stopped_by_ai_budget_state();
    let run_source_failures = completed_run_state_with_source_failure(true);
    assert!(run_source_failures
        .view()
        .run_completion_notice
        .is_some_and(|notice| notice.source_failure_message.is_some()));
    let overlapping_stages = overlapping_active_stages();
    let unfinished_work = idle_with_corpus(&empty);
    let stopping = stopping_with_in_flight_work();
    let stopped_unfinished = stopped_with_unfinished_work();
    let reprocessing = reprocess_notice_state();
    assert!(matches!(
        unfinished_work.unfinished_work(),
        harvester_core::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    assert!(unfinished_work.view().resume_enabled);
    assert!(matches!(
        stopping.run_state(),
        harvester_core::RunState::Stopping { in_flight: 1 }
    ));
    assert!(!stopping.view().archive_enabled);
    assert!(stopped_unfinished.view().archive_enabled);
    assert!(stopped_unfinished.view().resume_enabled);
    assert!(matches!(
        stopped_unfinished.unfinished_work(),
        harvester_core::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    assert!(!run_in_progress_with_failures().view().archive_enabled);
    assert!(reprocessing.view().reprocess_notice.is_some());
    let ai_unavailable = reduce(
        empty.clone(),
        Msg::AiAvailabilityDetected {
            availability: AiAvailability::Unavailable {
                reason: AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let with_stored_key_status = reduce(
        empty.clone(),
        Msg::StoredKeyStatusDetected {
            openai: StoredKeyState::Found,
            brave: StoredKeyState::Missing,
        },
    );
    let states = [
        ("idle_empty_corpus", empty),
        ("idle_empty_output_folder_started", hydrated_empty),
        ("idle_with_corpus", with_corpus),
        ("idle_last_24_hours", last_24_hours),
        ("idle_with_selection", with_selection),
        ("idle_with_stored_key_status", with_stored_key_status),
        ("run_in_progress_with_failures", run_in_progress),
        (
            "run_in_progress_with_reused_results",
            run_in_progress_with_reused_results(),
        ),
        ("run_finished_with_notice", run_finished),
        ("run_finished_with_download_deferral", run_with_deferral),
        ("run_stopped_by_ai_budget", run_budget_stopped),
        ("run_finished_with_source_failures", run_source_failures),
        ("ai_unavailable", ai_unavailable),
        ("overlapping_active_stages", overlapping_stages),
        ("unfinished_work_available", unfinished_work),
        ("stopping_with_in_flight_work", stopping),
        (
            "stopped_with_unfinished_work_export_enabled",
            stopped_unfinished,
        ),
        (
            "export_unavailable_during_run",
            run_in_progress_with_failures(),
        ),
        ("reprocess_notice", reprocessing),
        ("archive_export_working", archive_working),
        ("archive_export_done", archive_done),
        ("archive_export_failed", archive_failed),
    ];
    states
        .into_iter()
        .map(|(name, state)| {
            use harvester_core::ArchiveMeterStatus as Status;
            let expected = match name {
                "idle_empty_corpus"
                | "idle_last_24_hours"
                | "idle_with_selection"
                | "idle_with_stored_key_status"
                | "ai_unavailable"
                | "run_finished_with_download_deferral" => Status::Loading,
                "run_finished_with_notice"
                | "run_finished_with_source_failures"
                | "run_in_progress_with_reused_results" => Status::Scored,
                "idle_empty_output_folder_started"
                | "idle_with_corpus"
                | "run_in_progress_with_failures"
                | "overlapping_active_stages"
                | "unfinished_work_available"
                | "stopping_with_in_flight_work"
                | "stopped_with_unfinished_work_export_enabled"
                | "export_unavailable_during_run"
                | "reprocess_notice"
                | "archive_export_working"
                | "archive_export_done"
                | "archive_export_failed"
                | "run_stopped_by_ai_budget" => Status::NotScoredYet,
                _ => unreachable!("every named fixture must pin its meter status"),
            };
            let view = state.view();
            assert_eq!(view.archive_meter.status, expected, "{name}");
            if name == "idle_empty_output_folder_started" {
                assert_eq!(view.archive_meter.selected_count, 0, "{name}");
                assert_eq!(view.archive_meter.token_estimate, 0, "{name}");
                assert_eq!(view.archive_meter.unsettled_count, 0, "{name}");
            }
            if expected == Status::Scored {
                assert_eq!(view.archive_meter.selected_count, 1, "{name}");
                assert_eq!(view.archive_meter.token_estimate, 5, "{name}");
            }
            (name, project(&view).0.with_generation(1))
        })
        .collect()
}

fn archive_export_states(idle: &AppState) -> (AppState, AppState, AppState) {
    let (state, effects) = update(idle.clone(), Msg::ArchiveClicked);
    let request_id = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::OpenArchiveDialog { request_id, .. } => Some(request_id),
            _ => None,
        })
        .expect("ArchiveClicked opens the archive dialog");
    let (submitted, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: false,
            submitted_at: time(1),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ArchiveRequested { request_id: id, .. } if *id == request_id
    )));
    let working = reduce(
        submitted,
        Msg::ArchiveExportProgress {
            request_id,
            files_checked: 4_000,
            files_total: 17_981,
        },
    );
    let done = reduce(
        working.clone(),
        Msg::ArchiveExportCompleted {
            request_id,
            path: "archive.md".into(),
            doc_count: 194,
            requested_checkpoint: None,
        },
    );
    let failed = reduce(
        working.clone(),
        Msg::ArchiveExportFailed {
            request_id,
            basename: "archive.md".into(),
            reason: "disk full".into(),
        },
    );
    (working, done, failed)
}

/// Channel-2 payloads the frontend renders without a snapshot: the archive dialog
/// rides `UiCommand::ShowArchiveDialog`, never the envelope.
pub fn named_ui_commands() -> Vec<(&'static str, UiCommand)> {
    vec![("show_archive_dialog", show_archive_dialog())]
}

fn show_archive_dialog() -> UiCommand {
    let empty = reduce(AppState::new(), Msg::tick_at(time(0)));
    let state = reduce(
        idle_with_corpus(&empty),
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: [(
                "portfolio-archive".into(),
                PortfolioRecord {
                    window_start_utc: Some(time(0)),
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    assert!(state.export_available());
    let (state, effects) = update(state, Msg::ArchiveClicked);
    let ready = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::OpenArchiveDialog {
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
            } => Some(Msg::ArchiveDialogReady {
                request_id,
                article_count,
                since_utc,
                portfolio_record: portfolio_record.map(Box::new),
                default_basename,
                default_file_exists: true,
                export_dir: std::path::PathBuf::from("output"),
                pending_pre_triage_count,
                token_estimates,
                signal_candidate_default,
                signal_candidate_count,
                signal_candidate_scoring_done,
                signal_candidate_scoring_total,
                signal_candidate_token_estimates,
            }),
            _ => None,
        })
        .expect("ArchiveClicked opens the archive dialog");
    let (_, effects) = update(state, ready);
    let (runner, mut commands) = partition_effects(effects);
    assert!(
        runner.is_empty(),
        "ArchiveDialogReady must produce only the channel-2 command"
    );
    assert_eq!(commands.len(), 1);
    commands.remove(0)
}

fn idle_with_corpus(empty: &AppState) -> AppState {
    let articles = vec![
        harvester_core::LoadedArticle {
            url: "https://example.invalid/lower-priority".into(),
            source_title: Some("Lower-priority fixture".into()),
            prepared_text: "lower-priority fixture article text ".repeat(200),
            content_hash: "fixture-content-hash-lower".into(),
            fetched_utc: Some("1970-01-01T00:00:00Z".into()),
        },
        harvester_core::LoadedArticle {
            url: "https://example.invalid/higher-priority".into(),
            source_title: Some("Higher-priority fixture".into()),
            prepared_text: "higher-priority fixture article text ".repeat(200),
            content_hash: "fixture-content-hash-higher".into(),
            fetched_utc: Some("1970-01-01T00:00:01Z".into()),
        },
    ];
    let state = reduce(
        empty.clone(),
        Msg::RestoreCompletedJobs(vec![
            completed_job(&articles[0].url, 0),
            completed_job(&articles[1].url, 1),
        ]),
    );
    let state = reduce(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: false,
        },
    );
    let (state, load_request_id) = triage_load_request(state);
    let state = reduce(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles.clone(), 100_000),
        },
    );
    let state = add_llm_metadata(state);
    let (state, load_effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let run_load_id = load_effects.iter().find_map(|effect| match effect {
        Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
        _ => None,
    });
    let (state, first_effects) = if let Some(run_load_id) = run_load_id {
        update(
            state,
            Msg::TriageArticlesLoaded {
                request_id: run_load_id,
                delta: harvester_engine::TriageArticleDelta::full_window(articles, 100_000),
            },
        )
    } else {
        (state, load_effects)
    };
    let first_request_id = request_id(&first_effects, PromptId::ArticleTriage, "first triage");
    let (state, second_effects) = update(state, triage_success(first_request_id, 2));
    let second_request_id = request_id(&second_effects, PromptId::ArticleTriage, "second triage");
    let (state, stop_effects) = update(state, Msg::StopFinishClicked);
    assert!(stop_effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));
    let (state, drain_effects) = update(state, triage_success(second_request_id, 5));
    assert!(drain_effects
        .iter()
        .all(|effect| !matches!(effect, Effect::RequestLlmCompletion { .. })));

    let view = state.view();
    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![2, 1]
    );
    assert!(
        state.export_available(),
        "run={:?} activity={:?}",
        state.run_state(),
        state.pipeline_activity()
    );
    state
}

fn idle_last_24_hours(empty: &AppState) -> AppState {
    let now = time(0);
    let state = reduce(
        empty.clone(),
        Msg::RestoreCompletedJobs(vec![
            completed_job_with_fetch("https://example.invalid/recent", Some(now)),
            completed_job_with_fetch(
                "https://example.invalid/outside-window",
                Some(now - chrono::Duration::hours(24) - chrono::Duration::seconds(1)),
            ),
            completed_job_with_fetch(
                "https://example.invalid/before-checkpoint",
                Some(now - chrono::Duration::hours(2)),
            ),
            completed_job_with_fetch("https://example.invalid/missing-fetch-time", None),
        ]),
    );
    let state = reduce(
        state,
        Msg::BriefingCheckpointSet(Some((now - chrono::Duration::hours(1)).to_rfc3339())),
    );
    let state = reduce(
        state,
        Msg::JobListModeSet {
            mode: JobListMode::Last24Hours,
        },
    );
    let view = state.view();
    assert_eq!(view.desktop_job_list.mode, JobListMode::Last24Hours);
    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
    state
}

fn selected_fixture_state(empty: &AppState) -> AppState {
    // Early startup: restored jobs can be selected before the initial article window resolves.
    let state = reduce(
        empty.clone(),
        Msg::RestoreCompletedJobs(vec![
            CompletedJobSnapshot {
                url: "https://example.invalid/outside-checkpoint".into(),
                tokens: Some(42),
                bytes: Some(1024),
                links: vec![LinkSnapshotRecord {
                    url: "https://example.invalid/outside-checkpoint-link".into(),
                    downloaded_path: None,
                }],
                final_url: None,
                fetched_utc: Some("1970-01-01T00:00:00Z".into()),
            },
            CompletedJobSnapshot {
                url: "https://example.invalid/inside-checkpoint".into(),
                tokens: Some(43),
                bytes: Some(1025),
                links: Vec::new(),
                final_url: None,
                fetched_utc: Some("1970-01-01T00:00:02Z".into()),
            },
        ]),
    );
    let state = reduce(
        state,
        Msg::BriefingCheckpointSet(Some("1970-01-01T00:00:01Z".into())),
    );
    let state = reduce(state, Msg::JobSelected { job_id: 1 });
    let selected_view = state.view();
    assert_eq!(selected_view.desktop_job_list.rows.len(), 1);
    assert!(matches!(
        selected_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .map(|selected| selected.list_visibility),
        Some(SelectedJobVisibility::OutsideScope)
    ));
    state
}

fn run_in_progress_with_failures() -> AppState {
    let (state, _, _, _) = prepared_article_state_with_source_failure(true);
    let state = add_llm_metadata(state);
    let state = reduce(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let state = reduce(state, Msg::PipelineRunAdvance);
    assert!(state.view().run_progress.run_active);
    state
}

fn stopping_with_in_flight_work() -> AppState {
    let (state, _, _, effects) = prepared_article_state();
    let request = request_id(&effects, PromptId::ArticleTriage, "stopping triage");
    let (state, effects) = update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));
    assert!(matches!(
        state.run_state(),
        harvester_core::RunState::Stopping { in_flight: 1 }
    ));
    assert!(state
        .pending_llm_request_ids()
        .any(|request_id| request_id == request));
    state
}

fn stopped_with_unfinished_work() -> AppState {
    let (state, _, _, effects) = prepared_article_state();
    let request = request_id(&effects, PromptId::ArticleTriage, "stopped triage");
    let state = reduce(state, Msg::StopFinishClicked);
    let state = reduce(state, triage_success(request, 5));
    assert!(state.export_available());
    assert!(matches!(
        state.unfinished_work(),
        harvester_core::UnfinishedWork::Known(summary) if summary.articles_with_work > 0
    ));
    state
}

fn overlapping_active_stages() -> AppState {
    let (mut state, first, _, first_effects) = prepared_article_state();
    state.set_llm_max_in_flight(1);
    let mut second = first.clone();
    second.url = "https://fixture.invalid/overlap-second".into();
    second.source_title = Some("Second overlapping fixture article".into());
    second.content_hash = "fixture-content-hash-second".into();
    let (next, _) = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec![first.url.clone(), second.url.clone()],
            triggered_by_job_done: true,
        },
    );
    state = next;
    let (state, load_id) = triage_load_request(state);
    let (state, effects) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![first.clone(), second],
                100_000,
            ),
        },
    );
    let first_request = request_id(&first_effects, PromptId::ArticleTriage, "overlap triage");
    let first_request = if state
        .pending_llm_request_ids()
        .any(|id| id == first_request)
    {
        first_request
    } else {
        request_id(&effects, PromptId::ArticleTriage, "second overlap triage")
    };
    let (state, _) = update(state, triage_success(first_request, 5));
    let active_stages = state
        .view()
        .run_progress
        .stages
        .iter()
        .filter(|stage| stage.status == harvester_core::StageStatus::Active)
        .count();
    assert!(active_stages >= 2, "expected overlapping active rows");
    state
}

fn reprocess_notice_state() -> AppState {
    let state = add_llm_metadata(reduce(AppState::new(), Msg::tick_at(time(0))));
    let articles = (0..151)
        .map(|index| harvester_core::LoadedArticle {
            url: format!("https://fixture.invalid/reprocess-{index}"),
            source_title: Some(format!("Reprocess fixture article {index}")),
            prepared_text: "A complete fixture article used to pin the large reprocess notice. "
                .repeat(100),
            content_hash: format!("fixture-reprocess-hash-{index}"),
            fetched_utc: Some("2023-11-14T22:13:20Z".into()),
        })
        .collect::<Vec<_>>();
    let (state, _) = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: false,
        },
    );
    let (state, load_id) = triage_load_request(state);
    let state = reduce(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles.clone(), 100_000),
        },
    );
    let (state, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::RequestLlmCompletion { .. })));
    assert!(state.reprocess_notice().is_some());
    state
}

fn run_finished_with_download_deferral() -> AppState {
    let state = reduce(AppState::new(), Msg::tick_at(time(0)));
    let state = reduce(
        state,
        Msg::AiAvailabilityDetected {
            availability: AiAvailability::Unavailable {
                reason: AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let state = reduce(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    );
    let state = reduce(state, Msg::PollStarted { total: 1 });
    let (state, effects) = update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("cap-fixture").unwrap(),
            urls: vec!["https://fixture.invalid/held".into()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("fixture URL is enqueued");
    let state = reduce(state, Msg::AllSourcesPollEnded);
    let state = reduce(state, Msg::JobDeferred { job_id });
    assert!(
        state.run_completion_notice().is_some(),
        "keyless fixture must settle"
    );
    state
}

fn completed_run_state() -> AppState {
    completed_run_state_with_source_failure(false)
}

fn completed_run_state_with_source_failure(with_source_failure: bool) -> AppState {
    let (mut state, _article, job_id, triage_effects) =
        prepared_article_state_with_source_failure(with_source_failure);
    state = add_llm_metadata(state);
    let triage_request_id = request_id(&triage_effects, PromptId::ArticleTriage, "triage");
    let (next, summary_effects) = update(state, triage_success(triage_request_id, 4));
    state = next;
    assert!(summary_effects
        .iter()
        .all(|effect| !matches!(effect, Effect::LoadArticlesForTriage { .. })));
    let summary_request_id = request_id(&summary_effects, PromptId::ArticleSummary, "summary");
    let (next, signal_effects) = update(state, summary_success(summary_request_id));
    state = next;
    let signal_request_id = request_id(
        &signal_effects,
        PromptId::ArticleSignalCandidate,
        "signal candidate",
    );
    state = reduce(state, signal_success(signal_request_id));
    state = reduce(state, Msg::PipelineRunAdvance);
    state = reduce(state, Msg::PipelineRunAdvance);
    state = reduce(state, Msg::JobSelected { job_id });
    assert!(state.view().run_completion_notice.is_some());
    assert!(!state.view().signal_candidate_rows.is_empty());
    state
}

fn run_stopped_by_ai_budget_state() -> AppState {
    let (mut state, _article, _job_id, triage_effects) = prepared_article_state();
    state = add_llm_metadata(state);
    let triage_request_id = request_id(&triage_effects, PromptId::ArticleTriage, "triage");
    state = reduce(
        state,
        Msg::LlmCompleted {
            request_id: triage_request_id,
            result: LlmResultKind::QuotaExhausted {
                reason: "too many LLM input tokens this run".into(),
                origin: harvester_engine::llm::QuotaOrigin::SessionBudget,
            },
            metadata: None,
        },
    );
    state = reduce(state, Msg::PipelineRunAdvance);
    state = reduce(state, Msg::PipelineRunAdvance);
    assert!(state
        .view()
        .run_completion_notice
        .is_some_and(|notice| notice.ai_stopped_message.is_some()));
    state
}

fn run_in_progress_with_reused_results() -> AppState {
    let donor = completed_run_state();
    let cached = harvester_core::LoadedArticle {
        url: "https://fixture.invalid/article".into(),
        source_title: Some("Fixture article".into()),
        prepared_text: "fixture article text ".repeat(200),
        content_hash: "fixture-content-hash".into(),
        fetched_utc: Some("2023-11-14T22:13:20Z".into()),
    };
    let key = harvester_core::SummaryCacheKey::try_new(
        &cached.content_hash,
        PromptId::ArticleSummary,
        Some(1),
        Some("fixture-summary-model"),
        &[],
    )
    .expect("fixture summary key");
    let mut summaries = harvester_core::SummaryCache::new();
    summaries.insert(
        key,
        harvester_core::SummaryCacheEntry {
            result: harvester_core::ArticleSummaryResult {
                title: "Fixture summary".into(),
                summary:
                    "A fixture **summary** with a [Fixture link](https://fixture.invalid/link)."
                        .into(),
                key_points: vec!["Fixture point".into()],
                input_tokens: 10,
                output_tokens: 5,
                entities: Default::default(),
            },
            created_at_utc: time(0).to_rfc3339(),
        },
    );
    let mut state = add_llm_metadata(AppState::new());
    state.set_llm_max_in_flight(1);
    let state = reduce(
        state,
        Msg::TriageCacheHydrated {
            cache: donor.triage_cache().clone(),
        },
    );
    let state = reduce(state, Msg::SummaryCacheHydrated { cache: summaries });
    let state = reduce(
        state,
        Msg::SignalCandidateCacheLoaded {
            cache: donor.signal_candidate_cache().clone(),
        },
    );
    let mut articles: Vec<_> = (0..4)
        .map(|index| {
            let mut article = cached.clone();
            article.url = format!("https://fixture.invalid/new-{index}");
            article.content_hash = format!("fixture-new-hash-{index}");
            article
        })
        .collect();
    articles.push(cached);
    let state = reduce(
        state,
        Msg::RestoreCompletedJobs(articles.iter().map(|a| completed_job(&a.url, 0)).collect()),
    );
    let (state, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let (state, effects) =
        harvester_core::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let request_id = effects
        .iter()
        .find_map(|e| match e {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .expect("fixture preparation request");
    let (state, effects) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles, 100_000),
        },
    );
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::RequestLlmCompletion { .. }))
            .count(),
        1
    );
    assert_eq!(state.pipeline_activity().triage_pending_or_in_flight, 4);
    assert_eq!(state.batch_observation().triage_in_flight, 1);
    assert_eq!(state.batch_observation().triage_pending, 3);
    for stage in state.view().run_progress.stages {
        if matches!(
            stage.stage,
            harvester_core::PipelineStage::Triaging
                | harvester_core::PipelineStage::Summarizing
                | harvester_core::PipelineStage::ScoringSignals
        ) {
            assert_eq!(stage.reused, 1);
            assert!(stage.reused <= stage.completed);
        } else {
            assert_eq!(stage.reused, 0);
        }
    }
    state
}

fn prepared_article_state() -> (AppState, harvester_core::LoadedArticle, u64, Vec<Effect>) {
    prepared_article_state_with_source_failure(false)
}

fn prepared_article_state_with_source_failure(
    with_source_failure: bool,
) -> (AppState, harvester_core::LoadedArticle, u64, Vec<Effect>) {
    let article = harvester_core::LoadedArticle {
        url: "https://fixture.invalid/article".into(),
        source_title: Some("Fixture article".into()),
        prepared_text: "fixture article text ".repeat(200),
        content_hash: "fixture-content-hash".into(),
        fetched_utc: Some("2023-11-14T22:13:20Z".into()),
    };
    let state = reduce(add_llm_metadata(AppState::new()), Msg::tick_at(time(0)));
    let (state, configuration_effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    );
    let (state, _) = harvester_core::fixture_support::complete_processing_configuration(
        state,
        configuration_effects,
        100_000,
    );
    let state = reduce(
        state,
        Msg::PollStarted {
            total: if with_source_failure { 2 } else { 1 },
        },
    );
    let state = if with_source_failure {
        reduce(
            state,
            Msg::SourcePollFailed {
                source_id: SourceId::new("fixture-failed-source").expect("fixture source id"),
                error: "fixture source failure".into(),
            },
        )
    } else {
        state
    };
    let (state, effects) = update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("fixture-source").expect("fixture source id"),
            urls: vec![article.url.clone()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("fixture job is enqueued");
    let state = reduce(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let state = reduce(state, Msg::AllSourcesPollEnded);
    let state = reduce(
        state,
        Msg::JobProgress {
            job_id,
            stage: harvester_core::Stage::Downloading,
            tokens: None,
            bytes: Some(1024),
        },
    );
    let state = reduce(
        state,
        Msg::JobDone {
            job_id,
            result: harvester_core::JobResultKind::Success,
            extracted_links: vec![harvester_engine::ExtractedLink {
                url: "https://fixture.invalid/link".into(),
                text: Some("Fixture link".into()),
                kind: harvester_engine::LinkKind::Hyperlink,
            }],
            final_url: None,
            fetched_utc: article.fetched_utc.clone(),
        },
    );
    let state = reduce(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec![article.url.clone()],
            triggered_by_job_done: true,
        },
    );
    let (state, load_request_id) = triage_load_request(state);
    let (state, effects) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![article.clone()],
                100_000,
            ),
        },
    );
    let run_load_id = effects.iter().find_map(|effect| match effect {
        Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
        _ => None,
    });
    let (state, effects) = if let Some(run_load_id) = run_load_id {
        update(
            state,
            Msg::TriageArticlesLoaded {
                request_id: run_load_id,
                delta: harvester_engine::TriageArticleDelta::full_window(
                    vec![article.clone()],
                    100_000,
                ),
            },
        )
    } else {
        (state, effects)
    };
    (state, article, job_id, effects)
}

fn triage_load_request(mut state: AppState) -> (AppState, u64) {
    for second in 1..=20 {
        let (next, effects) = update(state, Msg::tick_at(time(second)));
        state = next;
        if let Some(request_id) = effects.iter().find_map(|effect| match effect {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        }) {
            return (state, request_id);
        }
    }
    panic!("fixture triage load request was not emitted");
}

fn add_llm_metadata(state: AppState) -> AppState {
    // These fixtures model completed startup hydration, preserving their existing stores.
    let state = harvester_core::fixture_support::hydrate_fixture_result_stores(state);
    let state = reduce(
        state,
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
    );
    let active_versions = HashMap::from([
        (PromptId::ArticleTriage, 1),
        (PromptId::ArticleSummary, 1),
        (PromptId::ArticleSignalCandidate, 1),
    ]);
    let effective_models = HashMap::from([
        (PromptId::ArticleTriage, "fixture-triage-model".to_string()),
        (
            PromptId::ArticleSummary,
            "fixture-summary-model".to_string(),
        ),
        (
            PromptId::ArticleSignalCandidate,
            "fixture-signal-model".to_string(),
        ),
    ]);
    let state = reduce(
        state,
        Msg::LlmMetadataLoaded {
            active_versions,
            effective_models,
        },
    );
    let state = reduce(state, Msg::PromptTemplateFilesLoaded);
    reduce(
        state,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    )
}

fn request_id(effects: &[Effect], prompt_id: PromptId, stage: &str) -> u64 {
    effects
        .iter()
        .find_map(|effect| match effect {
            Effect::RequestLlmCompletion {
                request_id,
                prompt_id: actual,
                ..
            } if *actual == prompt_id => Some(*request_id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("fixture {stage} LLM request: {effects:?}"))
}

fn triage_success(request_id: u64, priority: u8) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: format!(
                r#"{{"category":"news","priority":{priority},"tags":["fixture","review"],"rationale":"fixture"}}"#
            ),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-triage-model".into(),
        },
        metadata: None,
    }
}

fn summary_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{"title":"Fixture summary","summary":"A fixture **summary** with a [Fixture link](https://fixture.invalid/link).","key_points":["Fixture point"]}"#.into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-summary-model".into(),
        },
        metadata: None,
    }
}

fn signal_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{"signal_score":84,"signal_key":"fixture-signal","themes":["fixture-theme"],"draft_gist":"Fixture outlet reports a concrete event with enough detail for review.","source_tier":"Tier1","confidence":"High","reasoning":"Fixture evidence is concrete and relevant."}"#.into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-signal-model".into(),
        },
        metadata: None,
    }
}

fn completed_job(url: &str, seconds: i64) -> CompletedJobSnapshot {
    CompletedJobSnapshot {
        url: url.into(),
        tokens: Some(42),
        bytes: Some(1024),
        links: vec![LinkSnapshotRecord {
            url: "https://example.invalid/link".into(),
            downloaded_path: None,
        }],
        final_url: None,
        fetched_utc: Some(format!("1970-01-01T00:00:0{seconds}Z")),
    }
}

fn completed_job_with_fetch(url: &str, fetched_utc: Option<DateTime<Utc>>) -> CompletedJobSnapshot {
    CompletedJobSnapshot {
        url: url.into(),
        tokens: Some(42),
        bytes: Some(1024),
        links: Vec::new(),
        final_url: None,
        fetched_utc: fetched_utc.map(|timestamp| timestamp.to_rfc3339()),
    }
}

fn reduce(state: AppState, msg: Msg) -> AppState {
    update(state, msg).0
}

fn time(offset_seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(FIXTURE_TIME + offset_seconds, 0)
        .expect("fixture timestamp")
        .with_timezone(&Utc)
}

fn update(mut state: AppState, msg: Msg) -> (AppState, Vec<Effect>) {
    // Mirror the effect worker's metadata publication before its window delta.
    if let Msg::TriageArticlesLoaded { request_id, delta } = &msg {
        state = harvester_core::update(
            state,
            Msg::SavedArticlesLoaded {
                request_id: *request_id,
                articles: delta.members.clone(),
            },
        )
        .0;
    }
    let (state, effects) = harvester_core::update(state, msg);
    harvester_core::fixture_support::complete_processing_start(state, effects, 100_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_in_snapshot_fixtures_match_core_projection() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/snapshots");
        for (name, envelope) in named_snapshots() {
            let path = root.join(format!("{name}.json"));
            let actual = serde_json::to_string_pretty(&envelope).unwrap() + "\n";
            if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
                std::fs::create_dir_all(&root).unwrap();
                std::fs::write(&path, actual).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&path).expect("checked-in UI fixture"),
                    actual,
                    "regenerate with UPDATE_UI_FIXTURES=1 cargo test -p harvester_ui_bridge"
                );
            }
        }
    }

    #[test]
    fn checked_in_ui_command_fixtures_match_core_effects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/ui_commands");
        for (name, command) in named_ui_commands() {
            let path = root.join(format!("{name}.json"));
            let actual = serde_json::to_string_pretty(&command).unwrap()
                + "
";
            if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
                std::fs::create_dir_all(&root).unwrap();
                std::fs::write(&path, actual).unwrap();
            } else {
                assert_eq!(
                    std::fs::read_to_string(&path).expect("checked-in UI command fixture"),
                    actual,
                    "regenerate with UPDATE_UI_FIXTURES=1 cargo test -p harvester_ui_bridge"
                );
            }
        }
    }

    #[test]
    fn archive_dialog_fixture_carries_a_populated_corpus() {
        let UiCommand::ShowArchiveDialog(request) = named_ui_commands()
            .into_iter()
            .find(|(name, _)| *name == "show_archive_dialog")
            .map(|(_, command)| command)
            .expect("archive dialog fixture");
        assert_eq!(request.article_count, 2);
        assert!(request.token_estimates.full_tokens > 0);
        assert!(request.default_file_exists);
        assert_eq!(request.default_basename, "archive.md");
        assert_eq!(request.portfolio_start_utc, Some(time(0)));
    }

    #[test]
    fn last_24_hours_fixture_has_expected_mode_and_rows() {
        let (_, envelope) = named_snapshots()
            .into_iter()
            .find(|(name, _)| *name == "idle_last_24_hours")
            .expect("last 24 hours fixture");
        assert_eq!(envelope.view["desktop_job_list"]["mode"], "Last24Hours");
        let row_ids = envelope.view["desktop_job_list"]["rows"]
            .as_array()
            .expect("desktop rows")
            .iter()
            .map(|row| row["job_id"].as_u64().expect("job id"))
            .collect::<Vec<_>>();
        assert_eq!(row_ids, vec![1, 3]);
        assert_eq!(
            envelope.view["desktop_job_list"]["hidden_without_fetch_time"],
            1
        );
    }
}
