//! What a runtime state file restores and what a save keeps.

use super::migration::{BACKUP_NAME, SLIM_TEMP_PREFIX};
use super::test_support::{publish, session, slim};
use super::*;
use harvester_core::SlimJobRecord;
use std::path::PathBuf;

#[test]
fn corpus_scale_saves_are_bounded_and_do_not_recover_or_read_backups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    let jobs: Vec<_> = (0..12_000)
        .map(|i| SlimJobRecord {
            url: format!("https://example.com/article/{i}"),
            tokens: Some(123),
            bytes: Some(456),
            final_url: None,
            fetched_utc: Some("2026-10-01T00:00:00Z".into()),
        })
        .collect();
    let runtime = session(&path);
    publish(&runtime, &jobs, &[]).unwrap();
    // These would be removed by migration recovery. Normal snapshots must
    // leave both namespaces alone, even with a large existing link store.
    let leftover = dir.path().join(format!("{SLIM_TEMP_PREFIX}sentinel.ron"));
    fs::write(&leftover, "retain").unwrap();
    let store = dir.path().join(".article_links");
    fs::create_dir(&store).unwrap();
    for i in 0..12_000 {
        fs::write(store.join(format!("{i}.json")), "[]").unwrap();
    }
    let partial = store.join(".partial-sentinel");
    fs::write(&partial, "retain").unwrap();
    let backup = dir.path().join(BACKUP_NAME);
    fs::write(&backup, "owner backup").unwrap();
    #[cfg(windows)]
    let _exclusive_backup = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&backup)
            .unwrap()
    };
    let started = std::time::Instant::now();
    for _ in 0..2 {
        publish(&runtime, &jobs, &[]).unwrap();
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "two slim saves exceeded the old single-save baseline: {:?}",
        started.elapsed()
    );
    assert!(leftover.exists());
    assert!(partial.exists());
    assert_eq!(
        crate::persistence::loaded(&path).snapshot.jobs.len(),
        jobs.len()
    );
}
use std::fs;
use tempfile::tempdir;

fn write_state(dir: &Path, content: &str) {
    let path = dir.join(".harvester_state.ron");
    fs::write(&path, content).expect("write state");
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join(".harvester_state.ron")
}

#[test]
fn load_state_without_links_still_parses_snapshot() {
    let temp = tempdir().expect("tempdir");
    let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
    ),
  ],
)
"#;

    write_state(temp.path(), content);

    let snapshot = crate::persistence::loaded(&state_path(temp.path()))
        .snapshot
        .jobs;
    assert_eq!(snapshot.len(), 1);
    assert!(snapshot[0].links.is_empty());
    assert_eq!(snapshot[0].final_url, None);
    assert!(crate::persistence::loaded(&state_path(temp.path()))
        .snapshot
        .pending_intake
        .is_empty());
}

#[test]
fn completed_job_final_url_survives_a_runtime_state_roundtrip() {
    use harvester_core::{update, AppState, Effect, JobResultKind, Msg};

    let temp = tempdir().unwrap();
    let path = state_path(temp.path());
    let requested = "https://example.com/requested";
    let final_url = "https://example.com/final?article=214";
    let unchanged = "https://example.com/unchanged";
    write_state(
        temp.path(),
        &format!(
            r#"(completed: [(url: "{requested}", tokens: None, bytes: None, final_url: Some("{final_url}"))])"#
        ),
    );
    let runtime = loaded(&path);
    let jobs = runtime.snapshot.jobs.clone();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].url, requested);
    assert_eq!(jobs[0].final_url.as_deref(), Some(final_url));
    let (restored, _) = update(AppState::new(), Msg::RestoreCompletedJobs(jobs.clone()));
    let (state, _) = update(restored, Msg::InputChanged(unchanged.into()));
    let (state, effects) = update(state, Msg::UrlsSubmitted);
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("unchanged URL is enqueued");
    let (state, _) = update(
        state,
        Msg::JobDone {
            job_id,
            result: JobResultKind::Success,
            extracted_links: Vec::new(),
            fetched_utc: None,
            final_url: Some(unchanged.into()),
        },
    );
    let mut slim = state.slim_completed_jobs_snapshot();
    let unchanged_job = slim.iter_mut().find(|job| job.url == unchanged).unwrap();
    assert_eq!(unchanged_job.final_url, None);
    // Older snapshots can carry a redundant final URL. Omit it on save too.
    unchanged_job.final_url = Some(unchanged.into());
    publish(&runtime, &slim, &[]).unwrap();
    let saved = crate::persistence::loaded(&path).snapshot.jobs;
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0], jobs[0]);
    assert_eq!(saved[1].url, unchanged);
    assert_eq!(saved[1].final_url, None);

    #[derive(serde::Deserialize)]
    struct LegacyState {
        completed: Vec<LegacyJob>,
    }
    #[derive(serde::Deserialize)]
    struct LegacyJob {
        url: String,
    }
    let content = fs::read_to_string(&path).unwrap();
    assert_eq!(content.matches("final_url:").count(), 1);
    let legacy: LegacyState = ron::from_str(&content).unwrap();
    assert_eq!(legacy.completed[0].url, requested);
    assert_eq!(legacy.completed[1].url, unchanged);
}

#[test]
fn pending_intake_roundtrips_in_runtime_state() {
    let temp = tempdir().expect("tempdir");
    let path = state_path(temp.path());
    let jobs = vec![CompletedJobSnapshot {
        url: "https://example.com/completed".to_string(),
        tokens: Some(10),
        bytes: Some(512),
        links: vec![],
        final_url: None,
        fetched_utc: None,
    }];
    let pending = vec!["https://example.com/pending".to_string()];

    publish(&session(&path), &slim(&jobs), &pending).expect("persist snapshot");

    assert_eq!(
        crate::persistence::loaded(&path).snapshot.pending_intake,
        pending
    );
    assert_eq!(crate::persistence::loaded(&path).snapshot.jobs, jobs);
}

#[test]
fn link_store_roundtrips_links_and_runtime_state_stays_slim() {
    let temp = tempdir().expect("tempdir");
    let snapshot = vec![CompletedJobSnapshot {
        url: "https://example.com".to_string(),
        tokens: Some(10),
        bytes: Some(512),
        links: vec![
            LinkSnapshotRecord {
                url: "https://a".to_string(),
                downloaded_path: None,
            },
            LinkSnapshotRecord {
                url: "https://b".to_string(),
                downloaded_path: Some("linked/alpha.md".to_string()),
            },
        ],
        final_url: None,
        fetched_utc: None,
    }];

    let links = snapshot[0]
        .links
        .iter()
        .map(|link| harvester_engine::ExtractedLink {
            url: link.url.clone(),
            text: None,
            kind: hyperlink_kind(),
        })
        .collect::<Vec<_>>();
    crate::write_article_links(temp.path(), &snapshot[0].url, &links).unwrap();
    publish(&session(&state_path(temp.path())), &slim(&snapshot), &[]).unwrap();
    let loaded = crate::persistence::loaded(&state_path(temp.path()))
        .snapshot
        .jobs;

    assert_eq!(loaded[0].url, snapshot[0].url);
    assert!(loaded[0].links.is_empty());
    assert_eq!(
        crate::load_article_links(temp.path(), &snapshot[0].url),
        links
    );
}

#[test]
fn load_state_without_window_size_deserializes_to_none() {
    let temp = tempdir().expect("tempdir");
    let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
    ),
  ],
)
"#;
    write_state(temp.path(), content);
    let path = state_path(temp.path());
    let text = fs::read_to_string(&path).unwrap();
    let state: super::PersistedState = ron::from_str(&text).unwrap();
    let runtime = loaded(&path);
    assert!(runtime.snapshot.window_size.is_none());
    assert!(runtime.snapshot.desktop_window_size.is_none());
    assert_eq!(state.window_width, None);
    assert_eq!(state.window_height, None);
    assert_eq!(state.desktop_window_width, None);
    assert_eq!(state.desktop_window_height, None);
}

#[test]
fn legacy_pre_triage_overrides_are_ignored_on_read() {
    let temp = tempdir().expect("tempdir");
    write_state(
        temp.path(),
        include_str!("../../../fixtures/legacy_pre_triage_overrides.ron"),
    );
    let path = state_path(temp.path());

    let completed = crate::persistence::loaded(&path).snapshot.jobs;
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0].url, "https://example.com/completed");
    assert_eq!(
        {
            let state: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            state.window_width.zip(state.window_height)
        },
        Some((1200, 900))
    );
}

#[test]
fn persist_runtime_state_preserves_window_size() {
    let temp = tempdir().expect("tempdir");
    let path = state_path(temp.path());
    write_state(
        temp.path(),
        "(completed: [], window_width: Some(1200), window_height: Some(900))",
    );
    let jobs = vec![CompletedJobSnapshot {
        url: "https://example.com".to_string(),
        tokens: Some(10),
        bytes: Some(512),
        links: vec![],
        final_url: None,
        fetched_utc: None,
    }];
    publish(&session(&path), &slim(&jobs), &[]).unwrap();
    let loaded_size = {
        let state: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        state.window_width.zip(state.window_height)
    };
    assert_eq!(loaded_size, Some((1200, 900)));
}

#[test]
fn desktop_window_size_roundtrips_without_changing_legacy_window_size() {
    let temp = tempdir().expect("tempdir");
    let path = state_path(temp.path());
    write_state(
        temp.path(),
        "(completed: [], window_width: Some(1200), window_height: Some(900))",
    );

    loaded(&path)
        .writer
        .set_desktop_geometry(960, 720, |_| {})
        .unwrap();

    assert_eq!(
        {
            let state: PersistedState = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            state.window_width.zip(state.window_height)
        },
        Some((1200, 900))
    );
    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((960, 720))
    );
}

#[test]
fn persist_runtime_state_preserves_desktop_window_size() {
    let temp = tempdir().expect("tempdir");
    let path = state_path(temp.path());
    let runtime = session(&path);
    runtime
        .writer
        .set_desktop_geometry(1200, 900, |_| {})
        .unwrap();
    let jobs = vec![CompletedJobSnapshot {
        url: "https://example.com".to_string(),
        tokens: Some(10),
        bytes: Some(512),
        links: vec![],
        final_url: None,
        fetched_utc: None,
    }];

    publish(&runtime, &slim(&jobs), &[]).unwrap();

    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((1200, 900))
    );
}

#[test]
fn load_state_discards_poisoned_downloaded_path() {
    let temp = tempdir().expect("tempdir");
    let content = r#"
(
  completed: [
    (
      url: "https://example.com",
      tokens: Some(42u32),
      bytes: Some(1024u64),
      links: [
        (
          url: "https://attacker.com",
          downloaded_path: Some("../../etc/passwd"),
        ),
      ],
    ),
  ],
)
"#;

    write_state(temp.path(), content);

    let snapshot = crate::persistence::pending_legacy_session(&state_path(temp.path()))
        .snapshot
        .jobs;
    assert_eq!(snapshot.len(), 1);
    assert!(snapshot[0].links.len() == 1);
    assert!(snapshot[0].links[0].downloaded_path.is_none());
}
