//! Batch progress, pre-triage readiness and whether work is still running.

use super::*;
use crate::{BatchStatus, PreTriageActionability};

#[test]
fn batch_observation_poll_in_progress_tracks_source_poll_state() {
    let mut state = AppState::new();
    assert!(!state.batch_observation().poll_in_progress);

    assert!(state.start_poll());
    assert!(state.batch_observation().poll_in_progress);

    state.end_poll();
    assert!(!state.batch_observation().poll_in_progress);
}

#[test]
fn batch_observation_counts_queued_jobs_as_in_flight() {
    let mut state = AppState::new();
    state.jobs.insert(
        1,
        JobState {
            url: "https://queued.example".to_string(),
            stage: Stage::Queued,
            outcome: None,
            ..Default::default()
        },
    );
    state.jobs.insert(
        2,
        JobState {
            url: "https://done.example".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            fetched_utc: Some(utc("2026-09-28T12:00:00Z")),
            ..Default::default()
        },
    );
    state.jobs.insert(
        3,
        JobState {
            url: "https://failed.example".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Failed {
                reason: "boom".to_string(),
            }),
            ..Default::default()
        },
    );

    let obs = state.batch_observation();
    assert_eq!(obs.jobs_total, 3);
    assert_eq!(obs.jobs_in_flight, 1);
    assert_eq!(obs.jobs_done, 1);
    assert_eq!(obs.jobs_failed, 1);
}

#[test]
fn settled_poll_article_jobs_clear_pipeline_tracker() {
    let mut state = AppState::new();
    assert!(state.start_poll());
    for job_id in [1, 2] {
        state.jobs.insert(
            job_id,
            JobState {
                url: format!("https://example.com/{job_id}"),
                stage: Stage::Queued,
                outcome: None,
                ..Default::default()
            },
        );
    }
    state.record_poll_pipeline_jobs(&[1, 2]);
    state.end_poll();
    assert_eq!(state.poll_pipeline_job_total(), Some(2));

    state.apply_done(1, JobResultKind::Success, Vec::new(), None, None);
    assert_eq!(state.poll_pipeline_job_total(), Some(2));

    state.apply_done(2, JobResultKind::Success, Vec::new(), None, None);
    assert_eq!(state.poll_pipeline_job_total(), None);
}

fn article_with_words(url: &str, word_count: usize) -> crate::LoadedArticle {
    crate::LoadedArticle {
        url: url.to_string(),
        source_title: None,
        prepared_text: std::iter::repeat_n("contentword", word_count)
            .collect::<Vec<_>>()
            .join(" "),
        content_hash: format!("hash-{url}"),
        fetched_utc: None,
    }
}

#[test]
fn pre_triage_actionability_is_ready_when_pre_triage_is_ready() {
    let mut state = AppState::new();
    let pre_triage = PreTriageSession::load_articles(
        vec![article_with_words("https://example.com/ready", 220)],
        &PreTriagePolicy::default(),
    );
    state.set_pre_triage(pre_triage);

    assert_eq!(
        state.pre_triage_actionability(),
        PreTriageActionability::Ready
    );
    assert!(state.can_start_triage_from_pre_triage());
}

#[test]
fn pre_triage_actionability_is_ready_with_pending_review_when_reviewing() {
    let mut state = AppState::new();
    let mut pre_triage = PreTriageSession::load_articles(
        vec![
            article_with_words("https://example.com/review-a", 100),
            article_with_words("https://example.com/review-b", 100),
        ],
        &PreTriagePolicy::default(),
    );
    let key = pre_triage
        .entry_for_url("https://example.com/review-a")
        .expect("review entry exists")
        .key
        .clone();
    pre_triage
        .set_manual_decision(&key, ManualDecision::Exclude)
        .expect("interactive reviewing should accept manual decisions");
    state.set_pre_triage(pre_triage);

    assert_eq!(
        state.pre_triage_actionability(),
        PreTriageActionability::ReadyWithPendingReview
    );
    assert!(state.can_start_triage_from_pre_triage());
}

#[test]
fn unrequested_review_work_does_not_enter_a_stage_queue() {
    let mut state = AppState::new();
    let mut pre_triage = PreTriageSession::load_articles(
        vec![
            article_with_words("https://example.com/review-a", 100),
            article_with_words("https://example.com/review-b", 100),
        ],
        &PreTriagePolicy::default(),
    );
    let key = pre_triage
        .entry_for_url("https://example.com/review-a")
        .expect("review entry exists")
        .key
        .clone();
    pre_triage
        .set_manual_decision(&key, ManualDecision::Exclude)
        .expect("interactive reviewing should accept manual decisions");
    state.set_pre_triage(pre_triage);

    assert_eq!(state.batch_status(), BatchStatus::Settled);
}

#[test]
fn batch_status_is_running_when_pre_triage_load_is_in_flight() {
    let mut state = AppState::new();
    state.set_pre_triage(PreTriageSession::new_loading());

    assert_eq!(state.batch_status(), BatchStatus::Running);
}

#[test]
fn batch_status_is_running_when_summary_article_load_is_in_flight() {
    let mut state = AppState::new();
    state.set_briefing(crate::briefing::BriefingSession::new_loading());

    assert_eq!(state.batch_status(), BatchStatus::Running);
}
