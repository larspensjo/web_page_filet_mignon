//! Stage status, counts and the activity feed of a run.

use super::*;
use crate::ActivityEntry;

#[test]
fn full_run_progress_walk_preserves_every_stage_and_counts() {
    let (state, articles) = prepare_pipeline(1, 0);
    let state = run_to_completion(state, &articles, &[true]);
    let progress = state.run_progress().expect("run progress");
    assert!(progress.terminal);
    assert_eq!(progress.stages.len(), PipelineStage::ALL.len());
    assert!(
        progress
            .stages
            .iter()
            .all(|stage| stage.status == StageStatus::Done),
        "stages: {:?}; activity: {:?}",
        progress.stages,
        progress.activity
    );
    assert_eq!(
        progress.stages[PipelineStage::ScanningSources.index()].completed,
        1
    );
    assert_eq!(
        progress.stages[PipelineStage::DownloadingArticles.index()].completed,
        1
    );
    assert_eq!(
        progress.stages[PipelineStage::LoadingArticles.index()].completed,
        1
    );
    assert_eq!(
        progress.stages[PipelineStage::Triaging.index()].completed,
        1
    );
    assert_eq!(
        progress.stages[PipelineStage::Summarizing.index()].completed,
        1
    );
    assert_eq!(
        progress.stages[PipelineStage::ScoringSignals.index()].completed,
        1
    );
    assert!(progress
        .activity
        .iter()
        .all(|entry| !entry.url.starts_with("request:")));
    assert!(progress.activity.iter().any(|entry| entry.title.is_some()));
    assert_eq!(
        progress
            .activity
            .iter()
            .filter(|entry| {
                entry.stage == PipelineStage::DownloadingArticles
                    && matches!(entry.outcome, ActivityOutcome::Started)
            })
            .count(),
        1,
        "streaming progress must produce one per-item Started row"
    );
    assert_eq!(
        progress
            .activity
            .iter()
            .filter(|entry| {
                entry.stage == PipelineStage::DownloadingArticles
                    && matches!(
                        entry.outcome,
                        ActivityOutcome::Succeeded | ActivityOutcome::Failed { .. }
                    )
            })
            .count(),
        1,
        "each download must produce one terminal row"
    );
}

#[test]
fn load_progress_counts_admission_instead_of_directory_scans() {
    let state = add_metadata(AppState::new());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (state, effects) =
        crate::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let id = effects
        .iter()
        .find_map(|e| {
            if let Effect::LoadArticlesForTriage { request_id, .. } = e {
                Some(*request_id)
            } else {
                None
            }
        })
        .unwrap();
    let (state, _) = crate::update(
        state,
        Msg::TriageArticlesLoadProgress {
            request_id: id,
            files_scanned: 2,
            files_total: 4,
        },
    );
    let loading = &state.run_progress().unwrap().stages[PipelineStage::LoadingArticles.index()];
    assert_eq!(
        (
            loading.status,
            loading.completed,
            loading.total,
            loading.total_is_final
        ),
        (StageStatus::Active, 0, 0, false)
    );
    assert!(!state.pipeline_activity().is_settled());
}

#[test]
fn scoring_stays_active_from_triage_cache_hit_through_the_last_summary_wave() {
    let (mut state, articles) = prepare_pipeline(2, 0);
    seed_cached_summary(&mut state, &articles[0]);
    let id = triage_request(&state).unwrap();
    let (state, effects) = crate::update(state, triage_success(id));
    let score = request_id(&effects, PromptId::ArticleSignalCandidate).unwrap();
    let (state, effects) = crate::update(state, signal_success(score));
    let triage = request_id(&effects, PromptId::ArticleTriage).unwrap();
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()].status,
        StageStatus::Active
    );
    let (state, effects) = crate::update(state, triage_success(triage));
    let summary = request_id(&effects, PromptId::ArticleSummary).unwrap();
    assert_eq!(
        state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()].status,
        StageStatus::Active
    );
    let (state, effects) = crate::update(state, summary_result(summary, true));
    let score = request_id(&effects, PromptId::ArticleSignalCandidate).unwrap();
    let (state, _) = crate::update(state, signal_success(score));
    let scoring = &state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()];
    assert_eq!(
        (scoring.status, scoring.completed, scoring.total),
        (StageStatus::Done, 2, 2)
    );
    assert!(state.run_progress().unwrap().terminal);
}

#[test]
fn waiting_stage_starts_its_clock_when_work_is_admitted() {
    let mut state = tick(add_metadata(AppState::new()), 0);
    begin_run_if_needed(&mut state);
    state.pipeline_admission = Some(crate::pipeline_waves::PipelineAdmission::new(
        crate::PipelineRunScope::Full,
        true,
        Default::default(),
    ));
    super::super::super::waves::record_progress(&mut state);
    let waiting = &state.run_progress().unwrap().stages[PipelineStage::Triaging.index()];
    assert_eq!(waiting.status, StageStatus::Active);
    assert_eq!(waiting.started_at_utc, None);

    state = tick(state, 20);
    let now = state.last_observed_utc();
    state.pipeline_admission.as_mut().unwrap().admitted[0]
        .insert(("https://progress.invalid/admitted".into(), "hash".into()));
    super::super::super::waves::record_progress(&mut state);
    let admitted = &state.run_progress().unwrap().stages[PipelineStage::Triaging.index()];
    assert_eq!(admitted.total, 1);
    assert_eq!(admitted.started_at_utc, now);
}

#[test]
fn settle_run_terminalizes_any_residual_active_stage() {
    let mut state = tick(AppState::new(), 0);
    begin_run_if_needed(&mut state);
    let now = state.last_observed_utc();
    state
        .run_progress_mut()
        .expect("run progress")
        .activate(PipelineStage::ScoringSignals, 1, now);

    settle_run(&mut state);

    let progress = state.run_progress().expect("settled run");
    assert!(progress.terminal);
    assert!(progress
        .stages
        .iter()
        .all(|stage| stage.status != StageStatus::Active));
}

#[test]
fn partial_failures_finish_done_and_retain_failure_counts() {
    let (state, articles) = prepare_pipeline(3, 3);
    let state = run_to_completion(state, &articles, &[false, false, true]);
    let progress = state.run_progress().expect("run progress");
    let downloads = &progress.stages[PipelineStage::DownloadingArticles.index()];
    let summaries = &progress.stages[PipelineStage::Summarizing.index()];
    assert_eq!((downloads.status, downloads.failed), (StageStatus::Done, 3));
    assert_eq!((summaries.status, summaries.failed), (StageStatus::Done, 2));
}

#[test]
fn skipped_download_stage_stays_pending() {
    let snapshots = vec![crate::CompletedJobSnapshot {
        url: "https://progress.invalid/restored".into(),
        tokens: Some(100),
        bytes: Some(1_000),
        links: Vec::new(),
        final_url: None,
        fetched_utc: None,
    }];
    let state =
        crate::update::test_support::update(AppState::new(), Msg::RestoreCompletedJobs(snapshots))
            .0;
    let state = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    )
    .0;
    let stage =
        &state.run_progress().expect("run").stages[PipelineStage::DownloadingArticles.index()];
    assert_eq!((stage.status, stage.total), (StageStatus::Pending, 0));
}

#[test]
fn rerun_counts_current_triage_and_summary_hits_without_readmitting_scoring() {
    let (state, articles) = prepare_pipeline(1, 0);
    let state = run_to_completion(state, &articles, &[true]);
    let old_id = state.run_progress().unwrap().run_id;
    let (state, effects) = crate::update::test_support::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert_ne!(state.run_progress().unwrap().run_id, old_id);
    assert!(state.run_progress().unwrap().terminal);
    assert!(effects
        .iter()
        .all(|e| !matches!(e, Effect::RequestLlmCompletion { .. })));
    for stage in [PipelineStage::Triaging, PipelineStage::Summarizing] {
        let s = &state.run_progress().unwrap().stages[stage.index()];
        assert_eq!(s.reused, 1);
        assert_eq!(
            (s.status, s.completed, s.total, s.total_is_final),
            (StageStatus::Done, 1, 1, true)
        );
    }
    let scoring = &state.run_progress().unwrap().stages[PipelineStage::ScoringSignals.index()];
    assert_eq!(
        (
            scoring.status,
            scoring.completed,
            scoring.total,
            scoring.total_is_final
        ),
        (StageStatus::Done, 0, 0, true)
    );
    assert_eq!(scoring.reused, 0);
    assert!(state.pipeline_admission.as_ref().unwrap().admitted[2].is_empty());
    assert_eq!(
        state
            .pipeline_waves()
            .waves()
            .iter()
            .filter(|w| w.run_id == state.run_progress().unwrap().run_id
                && w.stage == PipelineStage::ScoringSignals)
            .count(),
        0
    );
}

#[test]
fn activity_feed_is_bounded_and_reason_truncation_is_char_safe() {
    let mut progress = RunProgress::new(1, None, 0, 0, 0);
    for index in 0..=ACTIVITY_FEED_CAPACITY {
        progress.push_activity(
            index.to_string(),
            None,
            PipelineStage::Triaging,
            ActivityOutcome::Failed {
                reason: bounded_reason(&"😀".repeat(201)),
            },
        );
    }
    assert_eq!(progress.activity.len(), ACTIVITY_FEED_CAPACITY);
    assert_eq!(progress.activity.front().map(|entry| entry.seq), Some(1));
    assert!(progress.activity.iter().all(
        |ActivityEntry { outcome, .. }| matches!(outcome, ActivityOutcome::Failed { reason } if reason.chars().count() <= ACTIVITY_REASON_MAX_CHARS)
    ));
}

#[test]
fn scoring_activity_keeps_the_failure_reason_for_both_classes() {
    use crate::ScoringFailureClass::{Content, Wait};
    for (class, reason) in [
        (Wait, "connection unavailable"),
        (Content, "invalid response"),
    ] {
        let mut state = AppState::new();
        let url = "https://example.com/scoring";
        state
            .signal_candidate_mut()
            .enqueue(url.into(), "input".into());
        state.signal_candidate_mut().fail(url, class, reason);
        assert_eq!(
            activity_outcome_after(&state, PipelineStage::ScoringSignals, url),
            Some(ActivityOutcome::Failed {
                reason: reason.into()
            })
        );
    }
}
