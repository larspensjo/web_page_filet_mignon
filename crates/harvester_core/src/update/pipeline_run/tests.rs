//! Tests for pipeline runs, by topic; this file holds the fixtures several topics share.

use super::*;
use crate::briefing::{ArticleSummaryResult, LoadedArticle};
use crate::{BatchStatus, Stage, SummaryCacheKey, ACTIVITY_FEED_CAPACITY};
use chrono::{DateTime, Utc};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::{SourceId, SourceKind};
use std::collections::HashMap;

#[path = "download_deferral_tests.rs"]
mod download_deferral_tests;

#[path = "pending_intake_tests.rs"]
mod pending_intake_tests;

#[path = "reused_work_tests.rs"]
mod reused_work_tests;

#[path = "run_lifecycle_tests.rs"]
mod run_lifecycle_tests;

#[path = "run_notice_tests.rs"]
mod run_notice_tests;

#[path = "run_stop_tests.rs"]
mod run_stop_tests;

#[path = "source_poll_tests.rs"]
mod source_poll_tests;

#[path = "stage_progress_tests.rs"]
mod stage_progress_tests;

#[path = "wave_tests.rs"]
mod wave_tests;

const BASE_TIME: i64 = 1_700_000_000;

fn tick(state: AppState, second: i64) -> AppState {
    crate::update::test_support::update(
        state,
        Msg::Tick {
            now: DateTime::from_timestamp(BASE_TIME + second, 0)
                .expect("valid test timestamp")
                .with_timezone(&Utc),
        },
    )
    .0
}

fn request_id(effects: &[Effect], prompt_id: PromptId) -> Option<u64> {
    effects.iter().find_map(|effect| match effect {
        Effect::RequestLlmCompletion {
            request_id,
            prompt_id: actual,
            ..
        } if *actual == prompt_id => Some(*request_id),
        _ => None,
    })
}

fn loaded_article(index: usize) -> LoadedArticle {
    LoadedArticle {
        url: format!("https://progress.invalid/article-{index}"),
        source_title: Some(format!("Progress article {index}")),
        prepared_text: std::iter::repeat_n(format!("article-{index}-content"), 220)
            .collect::<Vec<_>>()
            .join(" "),
        content_hash: format!("progress-hash-{index}"),
        fetched_utc: Some("2026-09-07T12:00:00Z".into()),
    }
}

fn seed_cached_summary(state: &mut AppState, article: &LoadedArticle) {
    state.store_summary_result(
        SummaryCacheKey::try_new(
            &article.content_hash,
            PromptId::ArticleSummary,
            Some(1),
            Some("test-summary-model"),
            &[],
        )
        .expect("summary cache key"),
        ArticleSummaryResult {
            title: article.source_title.clone().expect("article title"),
            summary: "Cached summary".into(),
            key_points: vec!["cached point".into()],
            input_tokens: 10,
            output_tokens: 5,
            entities: Default::default(),
        },
        "2026-09-07T12:00:00Z".into(),
    );
}

fn add_metadata(state: AppState) -> AppState {
    let active_versions = HashMap::from([
        (PromptId::ArticleTriage, 1),
        (PromptId::ArticleSummary, 1),
        (PromptId::ArticleSignalCandidate, 1),
    ]);
    let effective_models = HashMap::from([
        (PromptId::ArticleTriage, "test-triage-model".to_string()),
        (PromptId::ArticleSummary, "test-summary-model".to_string()),
        (
            PromptId::ArticleSignalCandidate,
            "test-signal-model".to_string(),
        ),
    ]);
    let (state, _) = crate::update::test_support::update(
        state,
        Msg::LlmMetadataLoaded {
            active_versions,
            effective_models,
        },
    );
    let (state, _) = crate::update::test_support::update(state, Msg::PromptTemplateFilesLoaded);
    crate::update::test_support::update(
        state,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    )
    .0
}

fn triage_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{"category":"news","priority":3,"tags":["tag"],"rationale":"ok"}"#
                .into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "test-triage-model".into(),
        },
        metadata: None,
    }
}

fn summary_result(request_id: u64, succeeds: bool) -> Msg {
    let result = if succeeds {
        LlmResultKind::Success {
            output_json: format!(
                "{{\"title\":\"Summary {request_id}\",\"summary\":\"Summary\",\"key_points\":[\"point\"]}}"
            ),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "test-summary-model".into(),
        }
    } else {
        LlmResultKind::Failed {
            reason: format!("summary failure {request_id}"),
        }
    };
    Msg::LlmCompleted {
        request_id,
        result,
        metadata: None,
    }
}

fn signal_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{
                "signal_score": 84,
                "signal_key": "example-signal-key",
                "themes": ["ai-infrastructure"],
                "draft_gist": "Example outlet reports a concrete AI infrastructure event.",
                "source_tier": "Tier1",
                "confidence": "High",
                "reasoning": "Concrete event."
            }"#
            .into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "test-signal-model".into(),
        },
        metadata: None,
    }
}

fn prepare_pipeline(
    download_successes: usize,
    download_failures: usize,
) -> (AppState, Vec<LoadedArticle>) {
    let total = download_successes + download_failures;
    let state = tick(add_metadata(AppState::new()), 0);
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.contains(&Effect::PollAllSources));
    let (state, _) =
        crate::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let (state, _) = crate::update::test_support::update(state, Msg::PollStarted { total: 1 });
    let urls = (0..total)
        .map(|index| format!("https://progress.invalid/article-{index}"))
        .collect::<Vec<_>>();
    let (mut state, effects) = crate::update::test_support::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("progress-source").expect("valid source id"),
            urls,
            kind: SourceKind::Rss,
            parsed: total,
            dedup_filtered: 0,
        },
    );
    let job_ids = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(job_ids.len(), total);
    let (next, _) = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    state = next;
    state = crate::update::test_support::update(state, Msg::AllSourcesPollEnded).0;

    for (index, job_id) in job_ids.into_iter().enumerate() {
        let progress_repetitions = if index == 0 { 8 } else { 1 };
        for _ in 0..progress_repetitions {
            state = crate::update::test_support::update(
                state,
                Msg::JobProgress {
                    job_id,
                    stage: Stage::Downloading,
                    tokens: None,
                    bytes: Some(1_024),
                },
            )
            .0;
        }
        let succeeds = index < download_successes;
        state = crate::update::test_support::update(
            state,
            Msg::JobDone {
                job_id,
                result: if succeeds {
                    JobResultKind::Success
                } else {
                    JobResultKind::Failed {
                        reason: format!("download failure {index}"),
                    }
                },

                extracted_links: Vec::new(),
                final_url: None,
                fetched_utc: Some("2026-09-07T12:00:00Z".into()),
            },
        )
        .0;
    }
    let articles = (0..download_successes)
        .map(loaded_article)
        .collect::<Vec<_>>();
    let (next, _) = crate::update::test_support::update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: true,
        },
    );
    state = next;
    let (next, effects) = crate::update::test_support::update(state, Msg::PipelineRunAdvance);
    state = next;
    let load_request_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .expect("settled intake releases the fresh run window");
    state = crate::update::test_support::update(
        state,
        Msg::TriageArticlesLoadProgress {
            request_id: load_request_id,
            files_scanned: articles.len().saturating_sub(1),
            files_total: articles.len(),
        },
    )
    .0;
    state = crate::update::test_support::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles.clone(), 100_000),
        },
    )
    .0;
    assert!(state.triage().in_progress_count() > 0);
    (state, articles)
}

fn run_to_completion(
    mut state: AppState,
    _articles: &[LoadedArticle],
    summary_outcomes: &[bool],
) -> AppState {
    let mut previous = progress_snapshot(&state);
    let mut summary_index = 0;
    for _ in 0..1000 {
        let msg = if let Some(id) = scoring_request(&state) {
            signal_success(id)
        } else if let Some(id) = summary_request(&state) {
            let succeeds = summary_outcomes[summary_index];
            summary_index += 1;
            summary_result(id, succeeds)
        } else if let Some(id) = triage_request(&state) {
            triage_success(id)
        } else {
            break;
        };
        let (next, effects) = crate::update(state, msg);
        state = next;
        assert!(effects
            .iter()
            .all(|e| !matches!(e, Effect::LoadProcessingConfiguration { .. })));
        assert_progress_does_not_regress(&mut previous, &state);
    }
    assert!(
        state.pipeline_activity().is_settled(),
        "activity={:?}",
        state.pipeline_activity()
    );
    assert!(state.run_progress().unwrap().terminal);
    state
}

fn triage_request(state: &AppState) -> Option<u64> {
    state.triage().articles().iter().find_map(|a| {
        if let crate::triage::ArticleTriageState::InProgress { request_id } = a.triage_state {
            Some(request_id)
        } else {
            None
        }
    })
}

fn summary_request(state: &AppState) -> Option<u64> {
    state.briefing().articles().iter().find_map(|a| {
        if let crate::briefing::ArticleSummaryState::InProgress { request_id } = a.summary_state {
            Some(request_id)
        } else {
            None
        }
    })
}

fn scoring_request(state: &AppState) -> Option<u64> {
    state.signal_candidate().iter_states().find_map(|(_, a)| {
        if let crate::SignalCandidateState::Scoring { request_id } = a {
            Some(*request_id)
        } else {
            None
        }
    })
}

type ProgressSnapshot = [(u8, u32, u32, u32, u32); 6];

fn progress_snapshot(state: &AppState) -> ProgressSnapshot {
    let progress = state.run_progress().expect("run progress");
    std::array::from_fn(|index| {
        let stage = &progress.stages[index];
        let rank = match stage.status {
            StageStatus::Pending => 0,
            StageStatus::Active => 1,
            StageStatus::Done | StageStatus::Failed => 2,
        };
        (
            rank,
            stage.completed,
            stage.failed,
            stage.total,
            stage.reused,
        )
    })
}

fn assert_progress_does_not_regress(previous: &mut ProgressSnapshot, state: &AppState) {
    let current = progress_snapshot(state);
    for (prior, next) in previous.iter().zip(current.iter()) {
        assert!(
            next.0 >= prior.0,
            "stage status regressed: {prior:?} -> {next:?}"
        );
        assert!(
            next.1 >= prior.1,
            "completed count regressed: {prior:?} -> {next:?}"
        );
        assert!(
            next.2 >= prior.2,
            "failed count regressed: {prior:?} -> {next:?}"
        );
        assert!(
            next.3 >= prior.3,
            "total count regressed: {prior:?} -> {next:?}"
        );
    }
    for (index, (prior, next)) in previous.iter().zip(current.iter()).enumerate() {
        assert!(next.4 <= next.1, "reused exceeds completed: {next:?}");
        assert!(next.4 >= prior.4, "reuse regressed: {prior:?} -> {next:?}");
        assert!(
            next.3 - next.4 >= prior.3 - prior.4,
            "new work regressed: {prior:?} -> {next:?}"
        );
        if index < 3 {
            assert_eq!(next.4, 0);
        }
    }
    *previous = current;
}
