//! Older files and older payloads still load and save correctly.

use super::test_support::{publish, slim};
use super::*;
use std::fs;

#[test]
fn old_link_paths_load_but_runtime_saves_drop_them_and_preserve_geometry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    fs::write(&path, r#"(completed: [(url: "https://example.com/article", tokens: Some(42), bytes: Some(1024), links: [(url: "https://example.com/link", downloaded_path: Some("linked/old.md"))], fetched_utc: Some("2026-09-20T09:15:00Z"))], window_width: Some(1280), window_height: Some(800), desktop_window_width: Some(1512), desktop_window_height: Some(982))"#).unwrap();
    let runtime = pending_legacy_session(&path);
    let loaded = runtime.snapshot.jobs.clone();
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        loaded[0].links[0].downloaded_path.as_deref(),
        Some("linked/old.md")
    );
    let (state, _) = harvester_core::update(
        harvester_core::AppState::new(),
        harvester_core::Msg::RestoreCompletedJobs(loaded),
    );
    let (state, _) = harvester_core::update(state, harvester_core::Msg::JobSelected { job_id: 1 });
    assert_eq!(
        state.view().desktop_job_list.selected_job.unwrap().links[0].url,
        "https://example.com/link"
    );
    let snapshot = state.completed_jobs_snapshot();
    assert!(snapshot[0].links[0].downloaded_path.is_none());
    publish(&runtime, &slim(&snapshot), &[]).unwrap();
    assert!(crate::persistence::loaded(&path).snapshot.jobs[0]
        .links
        .is_empty());
    assert_eq!(
        crate::load_article_links(dir.path(), &snapshot[0].url)[0].url,
        snapshot[0].links[0].url
    );
    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((1512, 982))
    );
    let persisted: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        persisted.window_width.zip(persisted.window_height),
        Some((1280, 800))
    );
}

#[test]
fn runtime_save_ignores_old_completed_payload_and_preserves_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    fs::write(&path,r#"(completed: [],links_in_store:true,pending_intake:["https://pending.example"],desktop_window_width:Some(960),desktop_window_height:Some(720))"#).unwrap();
    let runtime = loaded(&path);
    // A malformed replacement after hydration cannot change the held settings.
    fs::write(&path, r#"(completed: "not a job collection", links_in_store: true, pending_intake: ["https://pending.example"], desktop_window_width: Some(960), desktop_window_height: Some(720))"#).unwrap();
    let completed = vec![CompletedJobSnapshot {
        url: "https://new.example/article".into(),
        tokens: Some(42),
        bytes: Some(1024),
        links: vec![LinkSnapshotRecord {
            url: "https://new.example/link".into(),
            downloaded_path: None,
        }],
        final_url: None,
        fetched_utc: Some("2026-09-20T09:15:00Z".into()),
    }];

    publish(
        &runtime,
        &slim(&completed),
        &runtime.snapshot.pending_intake,
    )
    .unwrap();
    let loaded = crate::persistence::loaded(&path).snapshot.jobs;
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].url, completed[0].url);
    assert!(loaded[0].links.is_empty());
    assert_eq!(
        crate::persistence::loaded(&path).snapshot.pending_intake,
        vec!["https://pending.example"]
    );
    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((960, 720))
    );

    publish(&runtime, &slim(&completed), &[]).unwrap();
    assert!(crate::persistence::loaded(&path)
        .snapshot
        .pending_intake
        .is_empty());
    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((960, 720))
    );
}
