//! Starting and closing the desktop: saved downloads, unreadable files, window size and keys.

use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;
use harvester_core::{update, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH};

use super::super::runtime_paths;
use super::super::session::flush_on_close;
use super::super::window_size::startup_window_size;

struct StartupFolder(PathBuf);

impl StartupFolder {
    fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "harvester-desktop-{}-{}-{}",
            std::process::id(),
            Utc::now().timestamp_millis(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn paths(&self) -> RuntimePaths {
        let paths = runtime_paths(&self.0);
        fs::create_dir(&paths.output_dir).unwrap();
        paths
    }
}

impl Drop for StartupFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const HISTORY: &str = r#"(completed:[(url:"https://example.com/saved",tokens:None,bytes:None)],
    links_in_store:true,fetch_time_recovery_done:true,
    desktop_window_width:Some(1512),desktop_window_height:Some(982))"#;

fn prepare_and_flush(paths: &RuntimePaths, persistence: StartupPersistence) -> AppState {
    let (sender, _receiver) = mpsc::channel();
    let keys = HostKeys {
        openai: KeyReadOutcome::NotRequested,
        brave: None,
    };
    let (state, runner) = prepare_state(paths, persistence, &sender, keys).unwrap();
    let (state, effects) = update(state, Msg::FetchTimeRecoveryCompleted);
    runner.enqueue(effects);
    drop(runner);
    assert!(paths.blacklist_path.exists(), "worker did not flush");
    state
}

#[test]
fn desktop_close_mid_run_keeps_queued_downloads() {
    use harvester_core::{Effect, PipelineRunScope};
    let folder = StartupFolder::new();
    let paths = folder.paths();
    let (sender, _receiver) = mpsc::channel();
    let keys = HostKeys {
        openai: KeyReadOutcome::NotRequested,
        brave: None,
    };
    let (state, runner) = prepare_state(&paths, paths.read_startup(), &sender, keys).unwrap();
    let urls = ["https://example.com/first", "https://example.com/second"];
    let (state, _) = update(state, Msg::InputChanged(urls.join("\n")));
    let (state, effects) = update(state, Msg::UrlsSubmitted);
    assert_eq!(state.batch_observation().jobs_in_flight, 2);
    // Keep the downloads queued. Only the real persistence worker runs.
    runner.enqueue(
        effects
            .into_iter()
            .filter(|e| matches!(e, Effect::PersistRuntimeState { .. }))
            .collect(),
    );
    let (_, effects) = update(state, Msg::FetchTimeRecoveryCompleted);
    runner.enqueue(effects);
    flush_on_close(&runner);
    // Tauri exits without dropping the driver. Read the file while it still owns the runner.
    let startup = paths.read_startup();
    assert!(
        startup
            .runtime
            .as_ref()
            .unwrap()
            .snapshot
            .fetch_time_recovery_done,
        "desktop close must finish the debounced runtime write before returning"
    );
    let (state, _) = prepare_desktop_startup_state(AppState::new(), &paths, startup, 1, None, None);
    let (_, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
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
        queued, urls,
        "desktop restart must queue both saved URLs once"
    );
}

#[test]
fn desktop_unreadable_start_withholds_worker_writer_and_reports_unavailable() {
    let folder = StartupFolder::new();
    let paths = folder.paths();
    fs::create_dir(&paths.state_path).unwrap();
    let persistence = paths.read_startup();
    assert!(persistence.runtime.is_err());
    fs::remove_dir(&paths.state_path).unwrap();
    fs::write(&paths.state_path, HISTORY).unwrap();
    let state = prepare_and_flush(&paths, persistence);
    assert_eq!(
        state.startup_inputs().initial_article_window,
        harvester_core::InitialArticleWindowOutcome::Withheld
    );
    assert!(state
        .runtime_state_notice()
        .unwrap()
        .contains("Saved history could not be read"));
    assert_eq!(
        fs::read_to_string(&paths.state_path).unwrap(),
        HISTORY,
        "unreadable desktop start published history"
    );
}

#[test]
fn desktop_loaded_start_restores_jobs_and_publishes_with_startup_writer() {
    let folder = StartupFolder::new();
    let paths = folder.paths();
    fs::write(&paths.state_path, HISTORY).unwrap();
    let persistence = paths.read_startup();
    fs::write(&paths.state_path, "(completed:[],links_in_store:true)").unwrap();
    let state = prepare_and_flush(&paths, persistence);
    let jobs = state.completed_jobs_snapshot();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].url, "https://example.com/saved");
    let saved = paths.read_runtime().unwrap().snapshot;
    assert_eq!(saved.jobs, jobs);
    assert_eq!(
        saved.desktop_window_size,
        Some((1512, 982)),
        "worker lost startup geometry"
    );
}

#[test]
fn desktop_window_size_uses_startup_read() {
    let folder = StartupFolder::new();
    let paths = folder.paths();
    fs::write(&paths.state_path, HISTORY).unwrap();
    let runtime = paths.read_runtime();
    fs::remove_file(&paths.state_path).unwrap();
    assert_eq!(
        startup_window_size(&runtime),
        (1512, 982),
        "ignored startup geometry"
    );
    assert_eq!(
        startup_window_size(&paths.read_runtime()),
        (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
    );
}

#[test]
fn desktop_without_launch_flag_makes_zero_credential_reads() {
    let reads = std::cell::Cell::new(0);
    let (keys, key_status) = read_startup_keys(None, |_| {
        reads.set(reads.get() + 1);
        StoredKeyReads {
            openai: KeyReadOutcome::NotFound,
            brave: KeyReadOutcome::NotFound,
        }
    });
    assert_eq!(reads.get(), 0);
    assert!(keys.brave.is_none());
    assert!(matches!(keys.openai, KeyReadOutcome::NotRequested));
    assert_eq!(
        key_status,
        Msg::StoredKeyStatusDetected {
            openai: StoredKeyState::NotRequested,
            brave: StoredKeyState::NotRequested,
        }
    );
}

#[test]
fn desktop_maps_all_key_read_outcomes_to_status_only() {
    use harvester_core::StoredKeyState::{Found, Missing, NotRequested, Unreadable};
    use harvester_io::credentials::{decode_blob, CredentialEntry, DecodedBlob};

    let DecodedBlob::Key {
        key,
        chars,
        encoding,
    } = decode_blob(b"synthetic-test-value")
    else {
        panic!("synthetic key must decode");
    };
    for (outcome, expected) in [
        (
            KeyReadOutcome::Found {
                key,
                chars,
                encoding,
            },
            Found,
        ),
        (KeyReadOutcome::NotFound, Missing),
        (KeyReadOutcome::Empty, Missing),
        (
            KeyReadOutcome::Unreadable {
                entry: CredentialEntry::BraveSearch,
            },
            Unreadable,
        ),
        (KeyReadOutcome::NotRequested, NotRequested),
    ] {
        assert_eq!(stored_key_state(&outcome), expected);
    }
}
