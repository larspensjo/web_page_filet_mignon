//! Downloads refused by the download cap and held for the next run.

use super::*;

const HELD_URL: &str = "https://progress.invalid/held-for-next-run";

fn keyless_download_run() -> AppState {
    crate::update(
        tick(AppState::new(), 0),
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    )
    .0
}

fn cap_refusal(job_id: crate::JobId) -> Msg {
    Msg::JobDeferred { job_id }
}

fn test_download_done(job_id: crate::JobId, result: JobResultKind) -> Msg {
    Msg::JobDone {
        job_id,
        result,
        extracted_links: Vec::new(),
        fetched_utc: None,
        final_url: None,
    }
}

fn poll_with_held_url(state: AppState) -> (AppState, crate::JobId) {
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (state, _) = crate::update(state, Msg::PollStarted { total: 1 });
    let (state, effects) = crate::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("cap-test").unwrap(),
            urls: vec![HELD_URL.into()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    let id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("source enqueued URL");
    (state, id)
}

#[test]
fn deferred_job_settles_the_download_stage() {
    // Keep processing configuration open so terminalizing the run cannot mask
    // a download stage that failed to settle on its own.
    for poll_ends_first in [true, false] {
        let (state, id) = poll_with_held_url(tick(add_metadata(AppState::new()), 0));
        let (first, last) = if poll_ends_first {
            (Msg::AllSourcesPollEnded, cap_refusal(id))
        } else {
            (cap_refusal(id), Msg::AllSourcesPollEnded)
        };
        let (state, _) = crate::update(state, first);
        let (state, _) = crate::update(state, last);
        assert!(
            state.run_progress_is_active(),
            "configuration is still open"
        );
        let run = state.run_progress().unwrap();
        let downloads = run.stage(PipelineStage::DownloadingArticles);
        assert_eq!(
            downloads.status,
            StageStatus::Done,
            "download stage did not settle"
        );
        assert!(downloads.total_is_final);
        assert!(!run.download_started_job_ids.contains(&id));
        assert_eq!(state.batch_observation().jobs_in_flight, 0);
    }
}

#[test]
fn deferred_job_goes_to_pending_intake_and_is_not_a_failure() {
    let (state, id) = poll_with_held_url(keyless_download_run());
    let blacklist = state.blacklist().clone();
    let (state, _) = crate::update(state, Msg::AllSourcesPollEnded);
    let (state, _) = crate::update(state, cap_refusal(id));
    let obs = state.batch_observation();
    assert_eq!(obs.jobs_failed, 0, "a cap refusal is not a failed download");
    assert_eq!(obs.jobs_done, 0);
    assert_eq!(obs.jobs_deferred, 1);
    assert_eq!(obs.jobs_in_flight, 0);
    assert_eq!(state.pending_intake_urls(), [HELD_URL]);
    assert_eq!(state.blacklist(), &blacklist);
    assert_eq!(state.batch_status(), BatchStatus::Settled);
    assert!(state.run_completion_notice().is_some());
}

#[test]
fn reingest_accepts_cancelled_and_deferred_urls_by_type() {
    let cancelled = "https://progress.invalid/cancelled";
    let failed = "https://progress.invalid/actual-failure";
    let candidates = [cancelled, HELD_URL, failed].map(String::from);
    let mut state = AppState::new();
    let ids = state
        .ingest_urls(candidates.to_vec(), Utc::now())
        .enqueued_job_ids;
    // Add a previous cancelled attempt for the URL also held by the cap.
    state.set_urls(vec![HELD_URL.into()]);
    let previous = state.enqueue_jobs_from_ui()[0].0;
    let cancelled_reason = harvester_engine::FailureKind::Cancelled.to_string();
    let (state, _) = crate::update(state, test_download_done(ids[0], JobResultKind::Cancelled));
    let (state, _) = crate::update(
        state,
        test_download_done(previous, JobResultKind::Cancelled),
    );
    let (state, _) = crate::update(state, cap_refusal(ids[1]));
    let (mut state, _) = crate::update(
        state,
        test_download_done(
            ids[2],
            JobResultKind::Failed {
                reason: cancelled_reason,
            },
        ),
    );
    assert_eq!(
        state.pending_intake_for_reingest(candidates.to_vec()),
        [cancelled, HELD_URL],
        "retry eligibility must use the job outcome type"
    );
}

#[test]
fn stop_settles_mixed_cancellation_and_deferral_in_either_order() {
    const CANCELLED_URL: &str = "https://progress.invalid/cancelled-by-stop";

    for deferred_first in [true, false] {
        let (state, held_id) = poll_with_held_url(keyless_download_run());
        let (state, _) = crate::update(state, Msg::InputChanged(CANCELLED_URL.into()));
        let (state, effects) = crate::update(state, Msg::UrlsSubmitted);
        let cancelled_id = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
                _ => None,
            })
            .expect("second URL was queued");
        let (state, _) = crate::update(state, Msg::AllSourcesPollEnded);
        assert_eq!(state.unstarted_download_urls().count(), 2);

        let (state, mut effects) = crate::update(state, Msg::StopFinishClicked);
        assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
        let deferred = cap_refusal(held_id);
        let cancelled = test_download_done(cancelled_id, JobResultKind::Cancelled);
        let [first, last] = if deferred_first {
            [deferred, cancelled]
        } else {
            [cancelled, deferred]
        };
        let (state, first_effects) = crate::update(state, first);
        assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Stopping);
        let (state, last_effects) = crate::update(state, last);
        effects.extend(first_effects);
        effects.extend(last_effects);

        assert_eq!(state.pipeline_run_phase(), PipelineRunPhase::Idle);
        assert_eq!(state.batch_status(), BatchStatus::Settled);
        assert_eq!(state.pending_intake_urls(), [HELD_URL, CANCELLED_URL]);
        let saves = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::PersistRuntimeState { snapshot } => {
                    Some(snapshot.pending_intake.as_slice())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(saves, [vec![HELD_URL, CANCELLED_URL]]);
    }
}

#[test]
fn deferral_after_download_started_settles_without_retrying() {
    let (state, id) = poll_with_held_url(keyless_download_run());
    let (state, _) = crate::update(state, Msg::AllSourcesPollEnded);
    let (state, _) = crate::update(
        state,
        Msg::JobProgress {
            job_id: id,
            stage: Stage::Writing,
            tokens: None,
            bytes: None,
        },
    );
    let (state, effects) = crate::update(state, cap_refusal(id));

    assert_eq!(
        state.batch_observation().jobs_deferred,
        1,
        "an already-started job must settle as Deferred"
    );
    assert_eq!(state.batch_status(), BatchStatus::Settled);
    assert_eq!(
        state
            .run_progress()
            .unwrap()
            .stage(PipelineStage::DownloadingArticles)
            .deferred,
        1
    );
    assert!(state.pending_intake_urls().is_empty());
    assert!(state
        .run_completion_notice()
        .unwrap()
        .deferred_message
        .is_none());
    assert!(effects.contains(&Effect::LogUnexpectedDownloadDeferral {
        job_id: id,
        url: HELD_URL.into(),
    }));
}

#[test]
fn deferred_job_is_not_saved_twice() {
    let (state, id) = poll_with_held_url(keyless_download_run());
    let (state, effects) = crate::update(state, cap_refusal(id));
    assert_eq!(
        state.pending_intake_urls(),
        [HELD_URL],
        "the settled job belongs to live intake"
    );
    assert_eq!(state.unstarted_download_urls().count(), 0);
    let saves = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::PersistRuntimeState { snapshot } => Some(snapshot.pending_intake.as_slice()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(saves, [vec![HELD_URL]]);
    let (_, duplicate_effects) = crate::update(state, cap_refusal(id));
    assert!(!duplicate_effects
        .iter()
        .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));
}

#[test]
fn held_url_is_retried_before_polling_again_in_the_same_session() {
    let (state, id) = poll_with_held_url(keyless_download_run());
    let (state, _) = crate::update(state, Msg::AllSourcesPollEnded);
    let (state, _) = crate::update(state, cap_refusal(id));
    let (_, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let queued = effects.iter().position(|effect| {
        matches!(effect,
        Effect::EnqueueUrl { url, .. } if url == HELD_URL)
    });
    let poll = effects
        .iter()
        .position(|effect| matches!(effect, Effect::PollAllSources));
    assert!(
        matches!((queued, poll), (Some(queued), Some(poll)) if queued < poll),
        "the next run must enqueue the held URL before polling"
    );
}
