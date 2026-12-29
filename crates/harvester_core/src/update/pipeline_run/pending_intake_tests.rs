//! URLs a stop leaves for the next run.

use super::*;

#[test]
fn post_stop_poll_urls_persist_and_full_run_reingests_before_polling_after_restore() {
    let state = tick(add_metadata(AppState::new()), 0);
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::PollAllSources)));
    let (state, _) = crate::update(state, Msg::PollStarted { total: 1 });
    let (state, effects) = crate::update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));

    let (state, effects) = crate::update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new("stop-first-poll").expect("valid source id"),
            urls: vec!["https://progress.invalid/returned-after-stop".into()],
            kind: SourceKind::Rss,
            parsed: 1,
            dedup_filtered: 0,
        },
    );
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::EnqueueUrl { .. })));
    let snapshot = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::PersistRuntimeState { snapshot } => Some(snapshot.clone()),
            _ => None,
        })
        .expect("post-stop poll persists pending intake");
    assert_eq!(
        snapshot.pending_intake,
        ["https://progress.invalid/returned-after-stop"]
    );
    let state = crate::update(state, Msg::AllSourcesPollEnded).0;
    assert!(state.run_progress().unwrap().terminal);
    assert_eq!(
        state.batch_observation().session_state,
        crate::SessionState::Idle
    );

    let restored = crate::update(
        AppState::new(),
        Msg::RestorePendingIntake(snapshot.pending_intake.clone()),
    )
    .0;
    assert_eq!(restored.pending_intake_urls(), snapshot.pending_intake);

    let (resume_state, resume_effects) = crate::update(
        restored.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert!(resume_effects
        .iter()
        .all(|effect| !matches!(effect, Effect::PollAllSources | Effect::EnqueueUrl { .. })));
    assert_eq!(resume_state.pending_intake_urls(), snapshot.pending_intake);

    let (full_state, effects) = crate::update(
        restored,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let enqueue_index = effects
        .iter()
        .position(|effect| {
            matches!(
                effect,
                Effect::EnqueueUrl { url, .. }
                    if url == "https://progress.invalid/returned-after-stop"
            )
        })
        .expect("pending URL is re-enqueued");
    let poll_index = effects
        .iter()
        .position(|effect| matches!(effect, Effect::PollAllSources))
        .expect("Full run polls sources");
    assert!(
        enqueue_index < poll_index,
        "pending intake precedes polling"
    );
    assert!(full_state.pending_intake_urls().is_empty());
}

#[test]
fn stop_preserves_downloads_that_were_queued_but_never_started() {
    let (state, _) = crate::update(
        tick(AppState::new(), 0),
        Msg::InputChanged("https://progress.invalid/cancelled-before-start".into()),
    );
    let (state, effects) = crate::update(state, Msg::UrlsSubmitted);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::EnqueueUrl { .. })));
    let (state, stop_effects) = crate::update(state, Msg::StopFinishClicked);

    assert!(stop_effects.iter().any(|effect| matches!(
        effect,
        Effect::PersistRuntimeState { snapshot }
            if snapshot.pending_intake == ["https://progress.invalid/cancelled-before-start"]
    )));
    assert_eq!(
        state.pending_intake_urls(),
        ["https://progress.invalid/cancelled-before-start"],
        "queued work cancelled before its first download progress event is retried"
    );

    let (state, _) = crate::update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: crate::JobResultKind::Cancelled,

            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        },
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert_eq!(effects.iter().filter(|effect| matches!(effect,
        Effect::EnqueueUrl { url, .. } if url == "https://progress.invalid/cancelled-before-start"
    )).count(), 1);
    assert!(state.pending_intake_urls().is_empty());
}

#[test]
fn pending_url_matching_restored_completed_job_is_not_downloaded_again() {
    let url = "https://progress.invalid/already-downloaded";
    let (state, _) = crate::update(
        AppState::new(),
        Msg::RestoreCompletedJobs(vec![crate::CompletedJobSnapshot {
            url: url.into(),
            tokens: None,
            bytes: None,
            links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        }]),
    );
    let (state, _) = crate::update(state, Msg::RestorePendingIntake(vec![url.into()]));
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.iter().all(|effect| !matches!(effect,
        Effect::EnqueueUrl { url: enqueued, .. } if enqueued == url
    )));
    assert!(state.pending_intake_urls().is_empty());
}

#[test]
fn pending_url_completed_successfully_during_stop_is_not_downloaded_again() {
    let url = "https://progress.invalid/finished-during-stop";
    let (state, _) = crate::update(tick(AppState::new(), 0), Msg::InputChanged(url.into()));
    let (state, _) = crate::update(state, Msg::UrlsSubmitted);
    let (state, _) = crate::update(state, Msg::StopFinishClicked);
    assert_eq!(state.pending_intake_urls(), [url]);
    let (state, _) = crate::update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: crate::JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        },
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.iter().all(|effect| !matches!(effect,
        Effect::EnqueueUrl { url: enqueued, .. } if enqueued == url
    )));
    assert!(state.pending_intake_urls().is_empty());
}

#[test]
fn stop_without_new_pending_intake_skips_runtime_snapshot() {
    let (state, _) = crate::update(
        tick(add_metadata(AppState::new()), 0),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (_, effects) = crate::update(state, Msg::StopFinishClicked);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::StopFinish { .. })));
    assert!(effects
        .iter()
        .all(|effect| !matches!(effect, Effect::PersistRuntimeState { .. })));
}
