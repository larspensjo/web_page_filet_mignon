//! Articles that finish downloading at different times each get one scoring request.

use super::*;

fn triage_request_id(effects: &[harvester_core::Effect]) -> Option<u64> {
    effects.iter().find_map(|effect| match effect {
        harvester_core::Effect::RequestLlmCompletion {
            request_id,
            prompt_id: PromptId::ArticleTriage,
            ..
        } => Some(*request_id),
        _ => None,
    })
}

#[test]
fn synchronous_staggered_downloads_dispatch_triage_and_settle_once() {
    use harvester_core::{Effect, JobResultKind, PipelineRunScope, PipelineStage};
    use harvester_engine::{SourceId, SourceKind};

    let articles = vec![test_loaded_article(20), test_loaded_article(21)];
    let (state, _) = harvester_core::update(
        AppState::new(),
        Msg::LlmMetadataLoaded {
            active_versions: [
                (PromptId::ArticleTriage, 1),
                (PromptId::ArticleSummary, 1),
                (PromptId::ArticleSignalCandidate, 1),
            ]
            .into_iter()
            .collect(),
            effective_models: [
                (PromptId::ArticleTriage, "test-triage-model".into()),
                (PromptId::ArticleSummary, "test-summary-model".into()),
                (PromptId::ArticleSignalCandidate, "test-signal-model".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    let (state, _) = harvester_core::update(state, Msg::PromptTemplateFilesLoaded);
    let (mut state, _) = harvester_core::update(
        state,
        Msg::PromptContextsLoaded {
            contexts: Default::default(),
        },
    );
    state.set_llm_max_in_flight(2);
    let (next, configuration_effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
        },
    );
    state = next;
    let (state, _) = harvester_core::update(state, Msg::PollStarted { total: 1 });
    let (mut state, source_effects) = harvester_core::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("overlap").unwrap(),
            urls: articles.iter().map(|article| article.url.clone()).collect(),
            kind: SourceKind::Rss,
            parsed: articles.len(),
            dedup_filtered: 0,
        },
    );
    let jobs: Vec<_> = source_effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .collect();
    assert_eq!(jobs.len(), articles.len());
    for job_id in &jobs {
        state = harvester_core::update(
            state,
            Msg::JobProgress {
                job_id: *job_id,
                stage: harvester_core::Stage::Downloading,
                tokens: None,
                bytes: Some(1_024),
            },
        )
        .0;
    }
    let (state, _) = harvester_core::update(state, Msg::AllSourcesPollEnded);
    let (mut state, _) = harvester_core::fixture_support::complete_processing_configuration(
        state,
        configuration_effects,
        100_000,
    );

    state = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: jobs[0],
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: articles[0].fetched_utc.clone(),
        },
    )
    .0;
    state = harvester_core::update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec![articles[0].url.clone()],
            triggered_by_job_done: true,
        },
    )
    .0;
    let mut load_id = None;
    for tick in 1..=40 {
        let (next, tick_effects) = harvester_core::update(
            state,
            Msg::tick_at(chrono::DateTime::from_timestamp(1_700_200_000 + tick, 0).unwrap()),
        );
        let (next, advance_effects) = harvester_core::update(next, Msg::PipelineRunAdvance);
        state = next;
        load_id = tick_effects
            .iter()
            .chain(&advance_effects)
            .find_map(|effect| match effect {
                Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
                _ => None,
            });
        if load_id.is_some() {
            break;
        }
    }
    let load_id = load_id.expect("an overlap wave loads before the remaining download ends");
    assert_eq!(state.batch_observation().jobs_in_flight, 1);
    let (state, effects) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(
                vec![articles[0].clone()],
                100_000,
            ),
        },
    );
    let first_request = triage_request_id(&effects).expect("first article dispatches triage early");
    assert_eq!(state.batch_observation().jobs_in_flight, 1);
    let (mut state, _) = harvester_core::update(
        state,
        Msg::LlmCompleted {
            request_id: first_request,
            result: harvester_core::LlmResultKind::Failed {
                reason: "fake triage failure".into(),
            },
            metadata: None,
        },
    );
    assert!(state.view().run_progress.run_active);

    state = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: jobs[1],
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: articles[1].fetched_utc.clone(),
        },
    )
    .0;
    state = harvester_core::update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: true,
        },
    )
    .0;
    let mut second_load = None;
    for tick in 41..=100 {
        let (next, tick_effects) = harvester_core::update(
            state,
            Msg::tick_at(chrono::DateTime::from_timestamp(1_700_200_000 + tick, 0).unwrap()),
        );
        let (next, advance_effects) = harvester_core::update(next, Msg::PipelineRunAdvance);
        state = next;
        second_load = tick_effects
            .iter()
            .chain(&advance_effects)
            .find_map(|effect| match effect {
                Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
                _ => None,
            });
        if second_load.is_some() {
            break;
        }
    }
    let second_load = second_load.expect("the final download joins as a later wave");
    let (state, effects) = harvester_core::update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: second_load,
            delta: harvester_engine::TriageArticleDelta::full_window(articles, 100_000),
        },
    );
    let second_request = triage_request_id(&effects).expect("the later article is admitted once");
    let (state, _) = harvester_core::update(
        state,
        Msg::LlmCompleted {
            request_id: second_request,
            result: harvester_core::LlmResultKind::Failed {
                reason: "fake triage failure".into(),
            },
            metadata: None,
        },
    );
    assert!(state.pipeline_activity().is_settled());
    assert_eq!(state.batch_status(), harvester_core::BatchStatus::Settled);
    assert!(!state.view().run_progress.run_active);
    assert_eq!(
        state
            .pipeline_waves()
            .waves()
            .iter()
            .filter(|wave| wave.stage == PipelineStage::Triaging)
            .count(),
        2
    );
    let settled_notice = state.run_completion_notice().cloned();
    let (state, effects) = harvester_core::update(state, Msg::PipelineRunAdvance);
    assert!(effects.is_empty());
    assert!(!state.view().run_progress.run_active);
    assert_eq!(state.run_completion_notice().cloned(), settled_notice);
}
