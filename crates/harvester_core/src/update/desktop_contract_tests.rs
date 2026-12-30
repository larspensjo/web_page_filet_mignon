//! What the desktop window relies on: saving, restarting, stopping and opening links.

use chrono::{DateTime, Utc};

use super::update;
use crate::{AppState, Effect, Msg};

#[test]
fn snapshot_saves_never_started_downloads_as_pending_intake() {
    let urls = [
        "https://example.com/queued",
        "https://example.com/downloading",
        "https://example.com/saved",
        "https://example.com/other",
        "https://example.com/last",
    ];
    let (mut state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
    state.consume_dirty();
    let (mut state, queued) = update(state, Msg::UrlsSubmitted);
    assert!(state.consume_dirty(), "queueing marks state dirty");
    let (mut state, started) = update(
        state,
        Msg::JobProgress {
            job_id: 2,
            stage: crate::Stage::Downloading,
            tokens: None,
            bytes: None,
        },
    );
    assert!(state.consume_dirty(), "starting marks state dirty");
    let (state, _) = update(
        state,
        Msg::JobDone {
            job_id: 3,
            result: crate::JobResultKind::Success,
            extracted_links: vec![],
            fetched_utc: None,
            final_url: None,
        },
    );
    let pending = vec![
        "https://example.com/first".to_owned(),
        "https://EXAMPLE.com/OTHER/".into(),
    ];
    for importing in [false, true] {
        let msg = if importing {
            Msg::ImportHistoryRestored {
                snapshot: Box::new(crate::RuntimeStateSnapshot {
                    pending_intake: pending.clone(),
                    ..Default::default()
                }),
            }
        } else {
            Msg::RestorePendingIntake(pending.clone())
        };
        let (state, _) = update(state.clone(), msg);
        let before = state.pending_intake_urls().to_vec();
        let snapshot = crate::PersistenceSnapshot::capture(&state);
        assert_eq!(
            snapshot.pending_intake,
            [&pending[0], &pending[1], urls[0], urls[4]],
            "snapshot must append only never-started URLs in job order (import={importing})"
        );
        assert_eq!(state.pending_intake_urls(), before);
    }
    assert!(
        matches!(queued.last(), Some(Effect::PersistRuntimeState { snapshot })
        if snapshot.pending_intake == urls),
        "queueing must emit the new retry set"
    );
    assert!(
        matches!(started.last(), Some(Effect::PersistRuntimeState { snapshot })
        if snapshot.pending_intake == [urls[0], urls[2], urls[3], urls[4]]),
        "starting must remove the in-flight URL from the next save"
    );
    let (_, failed) = update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: crate::JobResultKind::Failed {
                reason: "connection failed".into(),
            },
            extracted_links: vec![],
            fetched_utc: None,
            final_url: None,
        },
    );
    assert!(
        matches!(failed.last(), Some(Effect::PersistRuntimeState { snapshot })
        if snapshot.pending_intake == [urls[3], urls[4]]),
        "a failure before first progress must also leave the saved queue"
    );
}

#[test]
fn stop_cancellations_do_not_resave_pending_downloads() {
    const COUNT: crate::JobId = 32;
    let mut urls: Vec<_> = (1..=COUNT)
        .map(|id| format!("https://example.com/{id}"))
        .collect();
    let (state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
    let (state, _) = update(state, Msg::UrlsSubmitted);
    // An earlier discovery of the same URL can have a different spelling.
    urls[0] = "https://EXAMPLE.com/1/".into();
    let (state, _) = update(state, Msg::RestorePendingIntake(vec![urls[0].clone()]));
    let (mut state, stopped) = update(state, Msg::StopFinishClicked);
    assert!(
        matches!(stopped.last(), Some(Effect::PersistRuntimeState { snapshot })
        if snapshot.pending_intake == urls),
        "Stop must save every waiting URL once"
    );
    let mut saves = 0;
    for job_id in 1..=COUNT {
        let (next, effects) = update(
            state,
            Msg::JobDone {
                job_id,
                result: crate::JobResultKind::Cancelled,
                extracted_links: vec![],
                fetched_utc: None,
                final_url: None,
            },
        );
        state = next;
        saves += effects
            .iter()
            .filter(|effect| matches!(effect, Effect::PersistRuntimeState { .. }))
            .count();
    }
    assert_eq!(
        saves, 0,
        "cancellations must not recapture URLs already saved by Stop"
    );
    assert_eq!(
        crate::PersistenceSnapshot::capture(&state).pending_intake,
        urls
    );
}

#[test]
fn restart_queues_each_saved_url_exactly_once() {
    let urls = [
        "https://example.com/a",
        "https://example.com/b",
        "https://example.com/c",
    ];
    let (state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
    let (state, _) = update(state, Msg::UrlsSubmitted);
    let (state, _) = update(
        state,
        Msg::JobDone {
            job_id: 2,
            result: crate::JobResultKind::Success,
            extracted_links: vec![],
            fetched_utc: None,
            final_url: None,
        },
    );
    // A late duplicate discovery can overlap saved history.
    let (state, _) = update(state, Msg::RestorePendingIntake(vec![urls[1].into()]));
    let snapshot = crate::PersistenceSnapshot::capture(&state);
    let jobs = snapshot
        .completed
        .into_iter()
        .map(|job| crate::CompletedJobSnapshot {
            url: job.url,
            final_url: job.final_url,
            tokens: job.tokens,
            bytes: job.bytes,
            fetched_utc: job.fetched_utc,
            links: vec![],
        })
        .collect();
    let (state, _) = update(AppState::new(), Msg::RestoreCompletedJobs(jobs));
    let (state, _) = update(state, Msg::RestorePendingIntake(snapshot.pending_intake));
    let (_, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let queued: Vec<_> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { url, .. } => Some(url),
            _ => None,
        })
        .collect();
    assert_eq!(
        queued,
        [urls[0], urls[2]],
        "restart must queue each unsaved download once"
    );
}

#[test]
fn successful_job_completion_emits_a_runtime_persistence_snapshot() {
    let (state, _effects) = update(
        AppState::default(),
        Msg::InputChanged("https://example.com/article".to_string()),
    );
    let (state, effects) = update(state, Msg::UrlsSubmitted);
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("URL submission must enqueue a job");

    let (_state, effects) = update(
        state,
        Msg::JobDone {
            job_id,
            result: crate::JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        },
    );

    assert!(matches!(
        effects.last(),
        Some(Effect::PersistRuntimeState { snapshot })
            if snapshot.completed.len() == 1 && snapshot.completed[0].url == "https://example.com/article"
    ));
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::StoreArticleLinks { .. })));
}

#[test]
fn urls_submitted_clears_the_pasted_input_buffer() {
    let input = "https://a.example.com \n\n  https://b.example.com\n   \n";
    let (state, _) = update(AppState::new(), Msg::InputChanged(input.into()));
    assert_eq!(state.input_buffer(), input);

    let (state, effects) = update(state, Msg::UrlsSubmitted);
    assert!(state.input_buffer().is_empty());
    assert_eq!(state.view().job_count, 2);
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::EnqueueUrl { .. }))
            .count(),
        2
    );

    let (state, effects) = update(state, Msg::UrlsSubmitted);
    assert!(state.input_buffer().is_empty());
    assert_eq!(state.view().job_count, 2);
    assert!(effects.is_empty());
}

#[test]
fn tick_observes_time_and_makes_view_deterministic() {
    let now = DateTime::parse_from_rfc3339("2026-09-03T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let (state, _) = update(AppState::default(), Msg::tick_at(now));
    assert_eq!(state.last_observed_utc(), Some(now));
    assert_eq!(state.view(), state.view());
}

#[test]
fn extracted_link_opening_is_resolved_by_core_index() {
    let (state, _) = update(
        AppState::default(),
        Msg::InputChanged("https://article.example".into()),
    );
    let (state, _) = update(state, Msg::UrlsSubmitted);
    let (state, _) = update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: crate::JobResultKind::Success,
            extracted_links: vec![harvester_engine::ExtractedLink {
                url: "https://linked.example".into(),
                text: None,
                kind: harvester_engine::LinkKind::Hyperlink,
            }],
            final_url: None,
            fetched_utc: None,
        },
    );
    let (_, effects) = update(
        state.clone(),
        Msg::ExtractedLinkOpenRequested {
            job_id: 1,
            link_index: 0,
        },
    );
    assert_eq!(
        effects,
        vec![Effect::OpenUrlInBrowser {
            url: "https://linked.example/".into()
        }]
    );
    let (_, effects) = update(
        state,
        Msg::ExtractedLinkOpenRequested {
            job_id: 1,
            link_index: 1,
        },
    );
    assert!(effects.is_empty());
}
