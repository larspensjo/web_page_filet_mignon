//! Idle states: a loaded corpus, the last 24 hours and a selected article.

use harvester_core::{
    AppState, CompletedJobSnapshot, Effect, JobListMode, LinkSnapshotRecord, Msg,
    SelectedJobVisibility,
};
use harvester_engine::llm::prompt::PromptId;

use super::reducer_steps::{
    add_llm_metadata, completed_job, completed_job_with_fetch, reduce, request_id, time,
    triage_load_id, triage_load_request, triage_success, update,
};

pub(super) fn idle_with_corpus(empty: &AppState) -> AppState {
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
    let run_load_id = triage_load_id(&load_effects);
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

pub(super) fn idle_last_24_hours(empty: &AppState) -> AppState {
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

pub(super) fn selected_fixture_state(empty: &AppState) -> AppState {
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
