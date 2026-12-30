//! The screen contents agree with the state they are built from.

use super::*;
use std::collections::HashMap;

use chrono::Utc;
use harvester_engine::llm::dto::SourceTier;

use super::super::JobState;
use crate::tabs::JobListMode;
use crate::{
    ArticleSummaryResult, ArticleTriageResult, JobOrigin, JobResultKind, Stage, SummaryCache,
    SummaryCacheEntry, SummaryCacheKey, TriageSession,
};
use harvester_engine::llm::prompt::PromptId;

#[test]
fn run_progress_accessor_matches_embedded_view() {
    let state = AppState::new();
    assert_eq!(state.run_progress_view(), state.view().run_progress);
    let (state, _) = crate::update(
        state,
        crate::Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (state, _) = crate::update(state, crate::Msg::PollStarted { total: 2 });
    let snapshot = state.run_progress_view();
    assert!(snapshot.run_active);
    assert_eq!(
        snapshot.stages[crate::PipelineStage::ScanningSources.index()].total,
        2
    );
    assert_eq!(snapshot, state.view().run_progress);
}

#[test]
fn archive_view_estimates_track_triage_job_url_cache_and_checkpoint_inputs() {
    let url = "https://view-cost.example/article";
    let content_hash = "view-cost-content";
    let mut triage = TriageSession::new_loading(None);
    triage.set_articles(vec![crate::LoadedArticle {
        url: url.to_string(),
        source_title: Some("View cost fixture".into()),
        prepared_text: "article body".into(),
        content_hash: content_hash.into(),
        fetched_utc: None,
    }]);
    triage.transition_to_triaging();
    triage.complete_article(
        0,
        ArticleTriageResult {
            category: "news".into(),
            priority: 3,
            tags: Vec::new(),
            rationale: "fixture".into(),
            input_tokens: 1,
            output_tokens: 1,
        },
    );
    triage.complete();

    let fetched_utc = chrono::DateTime::parse_from_rfc3339("2026-09-01T12:00:00Z")
        .expect("valid fetched timestamp")
        .with_timezone(&Utc);
    let mut state = AppState::new();
    state.set_triage(triage);
    state.job_list_mode = JobListMode::SinceCheckpoint;
    state.jobs.insert(
        1,
        JobState {
            url: url.to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            tokens: Some(1_200),
            origin: JobOrigin::Direct,
            fetched_utc: Some(fetched_utc),
            ..Default::default()
        },
    );
    state.rebuild_archive_job_tokens();
    crate::fixture_support::save_session_results(&mut state);
    state = crate::fixture_support::complete_archive_meter_startup(state);
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        1_200
    );

    state.jobs.get_mut(&1).expect("fixture job").tokens = Some(2_400);
    state.rebuild_archive_job_tokens();
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        2_400
    );

    state
        .jobs
        .get_mut(&1)
        .expect("fixture job")
        .set_url(format!("{url}#section"));
    state.rebuild_archive_job_tokens();
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        2_400
    );

    state.jobs.insert(
        2,
        JobState {
            url: format!("{url}#duplicate"),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            tokens: Some(3_600),
            origin: JobOrigin::Direct,
            fetched_utc: Some(fetched_utc),
            ..Default::default()
        },
    );
    state.rebuild_archive_job_tokens();
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        3_600
    );

    let summary_key = SummaryCacheKey::try_new(
        content_hash,
        PromptId::ArticleSummary,
        Some(1),
        Some("summary-model"),
        &[],
    )
    .expect("complete summary cache key");
    let mut cache = SummaryCache::new();
    cache.insert(
        summary_key.clone(),
        SummaryCacheEntry {
            result: ArticleSummaryResult {
                title: "Current summary".into(),
                summary: "Summary body".into(),
                key_points: Vec::new(),
                input_tokens: 300,
                output_tokens: 700,
                entities: crate::SummaryEntities::default(),
            },
            created_at_utc: "2026-09-25T12:00:00Z".into(),
        },
    );
    state.set_summary_cache(cache.clone());
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        700
    );

    cache.insert(
        summary_key,
        SummaryCacheEntry {
            result: ArticleSummaryResult {
                title: "Updated summary".into(),
                summary: "Updated summary body".into(),
                key_points: Vec::new(),
                input_tokens: 320,
                output_tokens: 880,
                entities: crate::SummaryEntities::default(),
            },
            created_at_utc: "2026-09-25T12:01:00Z".into(),
        },
    );
    state.set_summary_cache(cache);
    assert_archive_view_matches_full_lookup(&state);
    assert_eq!(
        state
            .archive_token_estimates(state.archive_corpus().ordered_urls())
            .summary_tokens,
        880
    );

    let mut versions = std::collections::HashMap::new();
    let mut models = std::collections::HashMap::new();
    for (id, model) in [
        (PromptId::ArticleTriage, "fixture-triage"),
        (PromptId::ArticleSummary, "summary-model"),
        (PromptId::ArticleSignalCandidate, "fixture-scoring"),
    ] {
        versions.insert(id, 1);
        models.insert(id, model.to_owned());
    }
    state = crate::update(
        state,
        crate::Msg::LlmMetadataLoaded {
            active_versions: versions,
            effective_models: models,
        },
    )
    .0;
    let key = state
        .saved_results_for_url(url)
        .unwrap()
        .signal_key
        .clone()
        .expect("current summary permits scoring");
    state.store_signal_candidate_result(
        key,
        harvester_engine::llm::dto::SignalCandidateResult {
            signal_key: "view-cost-cluster".into(),
            signal_score: 90,
            themes: vec![],
            draft_gist: "fixture".into(),
            source_tier: SourceTier::Tier1,
            confidence: harvester_engine::llm::dto::Confidence::High,
            reasoning: "fixture".into(),
            input_tokens: 1,
            output_tokens: 1,
        },
        "2026-09-25T12:02:00Z".into(),
    );
    assert_eq!(
        state.startup_readiness(),
        crate::StartupReadinessStatus::Ready
    );
    assert_eq!(state.view().archive_meter.selected_count, 1);
    assert_eq!(
        state.view().archive_meter.status,
        crate::ArchiveMeterStatus::Scored
    );
    assert_eq!(state.view().archive_meter.token_estimate, 880);
    assert_archive_view_matches_full_lookup(&state);

    state.briefing_since_utc = Some(
        chrono::DateTime::parse_from_rfc3339("2026-09-02T00:00:00Z")
            .expect("valid checkpoint")
            .with_timezone(&Utc),
    );
    assert!(state.view().desktop_job_list.rows.is_empty());
    state.briefing_since_utc = Some(
        chrono::DateTime::parse_from_rfc3339("2026-08-31T00:00:00Z")
            .expect("valid checkpoint")
            .with_timezone(&Utc),
    );
    let view = state.view();
    assert_eq!(view.desktop_job_list.rows.len(), 2);
    assert!(view
        .desktop_job_list
        .rows
        .iter()
        .all(|row| row.is_since_checkpoint));
    assert_archive_view_matches_full_lookup(&state);
}

fn assert_archive_view_matches_full_lookup(state: &AppState) {
    let corpus = state.archive_corpus();
    let expected = state.archive_token_estimates(corpus.ordered_urls());
    let (_, effects) = crate::update(state.clone(), crate::Msg::ArchiveClicked);
    assert!(effects
        .iter()
        .any(|e| matches!(e, crate::Effect::OpenArchiveDialog {
        article_count, token_estimates, ..
    } if *article_count == corpus.count() && *token_estimates == expected)));
    let view = state.view();
    assert_eq!(view.archive_meter, state.archive_meter_view());
    assert_eq!(view.archive_partial_coverage, None);
}

#[test]
fn archive_job_token_index_matches_from_scratch_after_restore_progress_and_url_change() {
    use crate::{CompletedJobSnapshot, Msg};
    let url = "https://archive-index.example/article";
    let snapshots = [
        (url.to_string(), Some(100)),
        (format!("{url}#later"), Some(200)),
        ("https://archive-index.example/other".to_string(), None),
    ]
    .into_iter()
    .map(|(url, tokens)| CompletedJobSnapshot {
        url,
        tokens,
        bytes: None,
        links: Vec::new(),
        final_url: None,
        fetched_utc: None,
    })
    .collect();
    let (mut state, _) = crate::update(AppState::new(), Msg::RestoreCompletedJobs(snapshots));
    assert_archive_job_tokens_match_scan(&state);
    assert_eq!(
        state.archive_article_token_lookup().tokens_for_url(url),
        200
    );

    state = crate::update(
        state,
        Msg::JobProgress {
            job_id: 3,
            stage: Stage::Downloading,
            tokens: Some(300),
            bytes: None,
        },
    )
    .0;
    assert_archive_job_tokens_match_scan(&state);

    state
        .jobs
        .get_mut(&2)
        .unwrap()
        .set_url("https://archive-index.example/replaced".into());
    state.rebuild_archive_job_tokens();
    assert_archive_job_tokens_match_scan(&state);
    assert_eq!(
        state.archive_article_token_lookup().tokens_for_url(url),
        100
    );

    state.set_summary_cache(SummaryCache::new());
    assert_archive_job_tokens_match_scan(&state);
}

fn assert_archive_job_tokens_match_scan(state: &AppState) {
    let mut expected = HashMap::new();
    for job in state.jobs.values() {
        if let Some(tokens) = job.tokens {
            expected.insert(harvester_engine::archive_url_key(&job.url), tokens as u64);
        }
    }
    for job in state.jobs.values() {
        let key = harvester_engine::archive_url_key(&job.url);
        assert_eq!(
            state
                .archive_article_token_lookup()
                .tokens_for_url(&job.url),
            expected.get(&key).copied().unwrap_or(0)
        );
    }
}
