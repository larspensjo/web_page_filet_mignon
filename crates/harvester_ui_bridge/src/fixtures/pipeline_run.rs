//! Pipeline runs in progress, stopping, stopped and finished.

use harvester_core::{AiAvailability, AiUnavailableReason, AppState, Effect, LlmResultKind, Msg};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::{SourceId, SourceKind};

use super::reducer_steps::{
    add_llm_metadata, completed_job, reduce, request_id, signal_success, summary_success, time,
    triage_load_id, triage_load_request, triage_success, update,
};

pub(super) fn run_in_progress_with_failures() -> AppState {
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

pub(super) fn stopping_with_in_flight_work() -> AppState {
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

pub(super) fn stopped_with_unfinished_work() -> AppState {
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

pub(super) fn overlapping_active_stages() -> AppState {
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

pub(super) fn reprocess_notice_state() -> AppState {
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

pub(super) fn run_finished_with_download_deferral() -> AppState {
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

pub(super) fn completed_run_state() -> AppState {
    completed_run_state_with_source_failure(false)
}

pub(super) fn completed_run_state_with_source_failure(with_source_failure: bool) -> AppState {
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

pub(super) fn run_stopped_by_ai_budget_state() -> AppState {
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

pub(super) fn run_in_progress_with_reused_results() -> AppState {
    let donor = completed_run_state();
    let cached = fixture_article();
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
    let request_id = triage_load_id(&effects).expect("fixture preparation request");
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
    let article = fixture_article();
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
    let run_load_id = triage_load_id(&effects);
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

fn fixture_article() -> harvester_core::LoadedArticle {
    harvester_core::LoadedArticle {
        url: "https://fixture.invalid/article".into(),
        source_title: Some("Fixture article".into()),
        prepared_text: "fixture article text ".repeat(200),
        content_hash: "fixture-content-hash".into(),
        fetched_utc: Some("2023-11-14T22:13:20Z".into()),
    }
}
