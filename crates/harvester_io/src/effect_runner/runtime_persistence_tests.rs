//! Saving runtime state and article links.

use super::*;
use crate::persistence::loaded;
use harvester_core::PersistenceSnapshot;

#[test]
fn completed_download_stores_links_and_restored_selection_loads_and_opens_them() {
    let temp = tempdir().unwrap();
    let (runner, rx) = runner_with_receiver(temp.path());
    let url = "https://example.com/article";
    let (state, _) = harvester_core::update(AppState::new(), Msg::InputChanged(url.into()));
    let (state, _) = harvester_core::update(state, Msg::UrlsSubmitted);
    let links = vec![harvester_engine::ExtractedLink {
        url: "https://example.com/resource".into(),
        text: Some("Resource".into()),
        kind: harvester_engine::LinkKind::Hyperlink,
    }];
    let (_, effects) = harvester_core::update(
        state,
        Msg::JobDone {
            job_id: 1,
            result: JobResultKind::Success,
            extracted_links: links.clone(),
            final_url: None,
            fetched_utc: None,
        },
    );
    assert!(
        matches!(&effects[0], Effect::StoreArticleLinks { links: stored, .. } if stored == &links)
    );
    runner.enqueue(effects);
    drop(runner);
    let snapshots = loaded(&temp.path().join("state.json")).snapshot.jobs;
    assert_eq!(snapshots.len(), 1);
    assert!(snapshots[0].links.is_empty());
    assert_eq!(crate::load_article_links(temp.path(), url), links);
    let (restored, _) =
        harvester_core::update(AppState::new(), Msg::RestoreCompletedJobs(snapshots));
    let (restored, effects) = harvester_core::update(restored, Msg::JobSelected { job_id: 1 });
    assert_eq!(
        effects,
        [
            Effect::LoadArticleLinks {
                job_id: 1,
                url: url.into()
            },
            Effect::PersistRuntimeState {
                snapshot: harvester_core::PersistenceSnapshot::capture(&restored)
            }
        ]
    );
    let (runner, rx2) = runner_with_receiver(temp.path());
    runner.enqueue(effects);
    let reply = rx2.recv_timeout(Duration::from_secs(5)).unwrap();
    let (restored, effects) = harvester_core::update(restored, reply);
    assert!(effects.is_empty());
    assert_eq!(
        restored.view().desktop_job_list.selected_job.unwrap().links[0].label,
        "Resource"
    );
    let (_, effects) = harvester_core::update(
        restored,
        Msg::ExtractedLinkOpenRequested {
            job_id: 1,
            link_index: 0,
        },
    );
    assert_eq!(
        effects,
        [Effect::OpenUrlInBrowser {
            url: links[0].url.clone()
        }]
    );
    drop(rx);
}

#[test]
fn persistence_recovery_notice_returns_through_reducer_message() {
    let dir = tempdir().unwrap();
    // A retry can still report a dated backup through the worker. A corrupt
    // file discovered at startup is reported by hydration itself.
    fs::write(dir.path().join("state.json"), "(completed:[])").unwrap();
    fs::write(
        dir.path().join(".harvester_state.pre-slim.ron"),
        "owner backup",
    )
    .unwrap();
    // Block cleanup before backup creation. A later fault would reuse the
    // startup backup and correctly send no second notice through the worker.
    let blocker = dir
        .path()
        .join(".harvester_state.pre-slim-partial-blocked.ron");
    fs::create_dir(&blocker).unwrap();
    let (runner, rx) = runner_with_receiver(dir.path());
    fs::remove_dir(blocker).unwrap();
    let (state, effects) = harvester_core::update(AppState::new(), Msg::FetchTimeRecoveryCompleted);
    runner.enqueue(effects);
    drop(runner);
    let notice = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        matches!(&notice, Msg::RuntimeStateNotice { message } if message.contains(".harvester_state.pre-slim-"))
    );
    let (state, effects) = harvester_core::update(state, notice);
    assert!(effects.is_empty());
    assert!(state
        .view()
        .checkpoint_status_message
        .unwrap()
        .contains("runtime saving continues"));
}

#[test]
fn empty_link_effect_creates_no_files() {
    let dir = tempdir().unwrap();
    let (runner, _) = runner_with_receiver(dir.path());
    runner.enqueue(vec![Effect::StoreArticleLinks {
        url: "https://example.com/empty".into(),
        links: vec![],
    }]);
    drop(runner);
    assert!(!dir.path().join(".article_links").exists());
}

#[test]
fn runtime_persistence_effect_is_flushed_when_the_runner_shuts_down() {
    let temp = tempdir().expect("tempdir");
    let paths = make_test_runtime_paths(temp.path());
    let state_path = paths.state_path.clone();
    let (tx, _rx) = mpsc::channel();
    let persistence_sink = Box::new(PersistenceWorker::new(
        paths.read_startup().writers(),
        paths.state_path.clone(),
    ));
    let runner = EffectRunner::new(paths, tx, Box::new(NoOpPlatformHandler), persistence_sink);
    let (state, _) = harvester_core::update(
        AppState::default(),
        Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
            url: "https://example.com/persisted".to_string(),
            tokens: Some(1),
            bytes: Some(2),
            links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        }]),
    );

    runner.enqueue(vec![Effect::PersistRuntimeState {
        snapshot: PersistenceSnapshot::capture(&state),
    }]);
    drop(runner);

    assert_eq!(
        loaded(&state_path).snapshot.jobs[0].url,
        "https://example.com/persisted"
    );
}

#[test]
fn runner_without_persistence_does_not_write_runtime_state() {
    let temp = tempdir().expect("tempdir");
    let paths = make_test_runtime_paths(temp.path());
    let state_path = paths.state_path.clone();
    let blacklist_path = paths.blacklist_path.clone();
    let (tx, _rx) = mpsc::channel();
    let runner = EffectRunner::new(
        paths,
        tx,
        Box::new(NoOpPlatformHandler),
        Box::new(NoOpRuntimePersistenceSink),
    );
    let (_, effects) = harvester_core::update(
        AppState::default(),
        Msg::JobDone {
            job_id: 1,
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::PersistRuntimeState { .. })));

    runner.enqueue(effects);
    drop(runner);

    assert!(!state_path.exists());
    assert!(!blacklist_path.exists());
}
