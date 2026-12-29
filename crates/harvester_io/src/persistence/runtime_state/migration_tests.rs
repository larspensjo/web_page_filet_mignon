//! Migration, its backups and its retries never lose the original history.

use super::migration::{
    pinned_temp, MigrationPoint, BACKUP_NAME, BACKUP_TEMP_PREFIX, SLIM_TEMP_PREFIX,
};
use super::startup::read_with_checkpoint;
use super::test_support::{publish, session, slim};
use super::*;
use crate::persistence::{PersistenceWriters, StartupPersistence};
use harvester_core::PersistenceSnapshot;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
const ORIGINAL: &str = r#"(completed: [
        (url: "https://example.com/a", tokens: Some(12), bytes: Some(240), fetched_utc: Some("2026-09-20T09:15:00Z"), links: [(url: "https://example.com/link-a", downloaded_path: Some("../../ignored.md"), text: Some("Read more"), kind: Hyperlink)]),
        (url: "https://example.com/b", tokens: None, bytes: None, links: [(url: "https://example.com/image", downloaded_path: None, kind: Image)])
    ], pending_intake: ["https://example.com/pending"], window_width: Some(1280), window_height: Some(800), desktop_window_width: Some(1512), desktop_window_height: Some(982))"#;

fn original(dir: &Path) -> PathBuf {
    let path = dir.join(".harvester_state.ron");
    fs::write(&path, ORIGINAL).unwrap();
    path
}

#[test]
fn unparseable_state_without_verified_backup_reports_recovery_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    fs::write(&path, b"broken").unwrap();
    let result = read_with_checkpoint(
        &path,
        dir.path(),
        |p| fs::read(p),
        |_| panic!("retried parse error"),
        |point| {
            if point == MigrationPoint::BackupPartial {
                Err("backup blocked".into())
            } else {
                Ok(())
            }
        },
        crate::write_article_links,
    );
    let Err(failure) = result else {
        panic!("backup failure allowed saving")
    };
    assert_eq!(failure.file, ".harvester_state.ron");
    assert_eq!(
        failure.parse_error,
        ron::de::from_bytes::<PersistedState>(b"broken")
            .unwrap_err()
            .to_string()
    );
    assert_eq!(failure.backup_error, "backup blocked");
    assert!(startup_result(Err(failure)).is_err());
    assert_eq!(fs::read(path).unwrap(), b"broken");
}

fn blocked_migration(dir: &Path) -> (PathBuf, PathBuf, RuntimeSession) {
    let path = original(dir);
    let blocker = dir.join("block-write");
    fs::write(&blocker, b"blocked").unwrap();
    let runtime = startup_result(read_with_checkpoint(
        &path,
        dir,
        |p| fs::read(p),
        |_| {},
        |_| Ok(()),
        |output, url, links| {
            if output.join("block-write").exists() {
                return Err("link store write failed".into());
            }
            crate::write_article_links(output, url, links)
        },
    ))
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
    (path, blocker, runtime)
}

#[test]
fn missing_runtime_state_refuses_saves_after_history_reappears() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    let runtime = session(&path);
    fs::write(&path, ORIGINAL).unwrap();
    let snapshot = PersistenceSnapshot::from_history(&runtime.snapshot);
    let mut notices = Vec::new();
    for _ in 0..2 {
        let saved = runtime
            .writer
            .publish(&snapshot, |message| notices.push(message));
        assert!(
            fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
            "publication overwrote history that appeared after startup"
        );
        assert!(saved.is_err());
    }
    assert!(runtime
        .writer
        .set_desktop_geometry(990, 700, |message| notices.push(message))
        .is_err());
    assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
    fs::remove_file(&path).unwrap();
    assert!(runtime
        .writer
        .publish(&snapshot, |message| notices.push(message))
        .is_err());
    assert!(!path.exists());
    assert_eq!(notices.len(), 1);
    let RuntimeWriteNotice::Reappeared(message) = &notices[0] else {
        panic!("expected a permanent runtime-state refusal");
    };
    assert!(message.contains(".harvester_state.ron appeared"));
    assert!(message.contains("Restart the Harvester"));
}

#[test]
fn missing_runtime_state_creates_then_replaces_its_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    let runtime = session(&path);
    assert!(!path.exists());

    let first = "https://example.com/first".to_owned();
    publish(&runtime, &[], std::slice::from_ref(&first)).unwrap();
    assert_eq!(loaded(&path).snapshot.pending_intake, [first]);

    let second = "https://example.com/second".to_owned();
    publish(&runtime, &[], std::slice::from_ref(&second)).unwrap();
    assert_eq!(loaded(&path).snapshot.pending_intake, [second]);
}

#[test]
fn migration_retains_malformed_link_file_and_allows_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let link = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
    fs::write(&link, b"broken json").unwrap();
    let session = loaded(&path);
    let migrated: PersistedState = ron::de::from_bytes(&fs::read(&path).unwrap()).unwrap();
    assert!(
        migrated.links_in_store,
        "malformed link file blocked migration"
    );
    assert_eq!(
        fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
        ORIGINAL.as_bytes()
    );
    assert_eq!(
        crate::load_article_links(dir.path(), "https://example.com/b")[0].url,
        "https://example.com/image"
    );
    publish(
        &session,
        &slim(&session.snapshot.jobs),
        &["https://example.com/new".into()],
    )
    .unwrap();
    assert_eq!(
        loaded(&path).snapshot.pending_intake,
        ["https://example.com/new"]
    );
    assert_eq!(fs::read(link).unwrap(), b"broken json");
}

#[test]
fn migration_retries_reuse_one_verified_dated_backup() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(BACKUP_NAME), b"owner backup").unwrap();
    let (path, _, session) = blocked_migration(dir.path());
    let snapshot = PersistenceSnapshot::from_history(&session.snapshot);
    let mut notices = session.notices;
    for _ in 0..2 {
        let error = session
            .writer
            .publish(&snapshot, |notice| notices.push(notice.to_string()))
            .unwrap_err();
        assert!(error.contains("link store write failed"));
    }
    let dated = dated_backups(dir.path());
    assert_eq!(
        dated.len(),
        1,
        "migration retries created extra dated backups"
    );
    assert_eq!(fs::read(&dated[0]).unwrap(), ORIGINAL.as_bytes());
    assert_eq!(fs::read(path).unwrap(), ORIGINAL.as_bytes());
    assert_eq!(
        fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
        b"owner backup"
    );
    let backups: Vec<_> = notices
        .iter()
        .filter(|n| n.contains(".pre-slim-"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert!(backups[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
}

#[test]
fn refused_flush_notifies_reducer_once_and_retries_until_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (path, blocker, session) = blocked_migration(dir.path());
    let mut snapshot = PersistenceSnapshot::from_history(&session.snapshot);
    snapshot.pending_intake = vec!["https://example.com/new".into()];
    let (sender, messages) = std::sync::mpsc::channel();
    let (flushed, flushes) = std::sync::mpsc::channel();
    let blacklist = dir.path().join(".domain_blacklist.ron");
    let mut worker = crate::PersistenceWorker::new_with_file_write_observer(
        PersistenceWriters {
            runtime: Some(session.writer),
            blacklist: crate::load_blacklist(&blacklist).unwrap().writer(),
        },
        path.clone(),
        Arc::new(move |written, _, _| {
            // Blacklist publication follows each runtime attempt, even a refusal.
            if written == blacklist {
                flushed.send(()).unwrap();
            }
        }),
    );
    worker.set_message_sender(sender);
    for _ in 0..2 {
        worker.enqueue(snapshot.clone());
        flushes.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
    }
    let notices: Vec<_> = messages.try_iter().collect();
    assert_eq!(notices.len(), 1, "expected one migration refusal notice");
    let (state, effects) = harvester_core::update(
        harvester_core::AppState::new(),
        notices.into_iter().next().unwrap(),
    );
    assert!(effects.is_empty());
    let view = state.view();
    assert!(view.add_urls_enabled && view.run_enabled && view.archive_enabled);
    let header = view.checkpoint_status_message.unwrap();
    assert!(header.contains(".harvester_state.ron"));
    assert!(header.contains("link store write failed"));
    assert!(header.contains("Each save retries"));
    assert!(!header.ends_with("runtime saving continues."));
    fs::remove_file(blocker).unwrap();
    worker.enqueue(snapshot);
    worker.shutdown();
    assert!(messages.try_recv().is_err());
    let saved = loaded(&path).snapshot;
    assert!(saved.links_in_store);
    assert_eq!(saved.pending_intake, ["https://example.com/new"]);
    assert_eq!(
        crate::load_article_links(dir.path(), "https://example.com/a")[0].url,
        "https://example.com/link-a"
    );
}

#[test]
fn missing_runtime_state_worker_notifies_reducer_once_when_history_reappears() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    let runtime = session(&path);
    fs::write(&path, ORIGINAL).unwrap();
    let snapshot = PersistenceSnapshot::from_history(&runtime.snapshot);
    let (sender, messages) = std::sync::mpsc::channel();
    let (flushed, flushes) = std::sync::mpsc::channel();
    let blacklist = dir.path().join(".domain_blacklist.ron");
    let mut worker = crate::PersistenceWorker::new_with_file_write_observer(
        PersistenceWriters {
            runtime: Some(runtime.writer),
            blacklist: crate::load_blacklist(&blacklist).unwrap().writer(),
        },
        path.clone(),
        Arc::new(move |written, _, _| {
            if written == blacklist {
                flushed.send(()).unwrap();
            }
        }),
    );
    worker.set_message_sender(sender);
    for _ in 0..2 {
        worker.enqueue(snapshot.clone());
        flushes.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    worker.shutdown();
    let notices: Vec<_> = messages.try_iter().collect();
    assert_eq!(notices.len(), 1, "expected one restored-history notice");
    let (state, effects) = harvester_core::update(
        harvester_core::AppState::new(),
        notices.into_iter().next().unwrap(),
    );
    assert!(effects.is_empty());
    let view = state.view();
    assert!(!view.add_urls_enabled && !view.run_enabled && !view.archive_enabled);
    let warning = view.runtime_state_unavailable_message.unwrap();
    assert!(warning.contains(".harvester_state.ron appeared"));
    assert!(warning.contains("This session will not save its history"));
    assert_eq!(fs::read(&path).unwrap(), ORIGINAL.as_bytes());
}

#[test]
fn failed_migration_refuses_every_publication_until_retry_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let (path, blocker, hydration) = blocked_migration(dir.path());
    let jobs = slim(&hydration.snapshot.jobs);
    let mut worker = crate::PersistenceWorker::new(
        PersistenceWriters {
            runtime: Some(hydration.writer.clone()),
            blacklist: crate::load_blacklist(&crate::default_blacklist_path(dir.path()))
                .unwrap()
                .writer(),
        },
        path.clone(),
    );
    let mut snapshot =
        harvester_core::PersistenceSnapshot::capture(&harvester_core::AppState::new());
    snapshot.completed = jobs.clone();
    snapshot.pending_intake = vec!["https://example.com/pending".into()];
    worker.enqueue(snapshot);
    worker.shutdown();
    assert!(
        fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
        "publication dropped unmigrated legacy links"
    );
    assert!(hydration
        .writer
        .set_desktop_geometry(990, 700, |_| {})
        .is_err());
    assert!(
        fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
        "geometry dropped unmigrated legacy links"
    );
    fs::remove_file(blocker).unwrap();
    fs::write(&path, "(completed:[],links_in_store:true)").unwrap();
    publish(&hydration, &jobs, &hydration.snapshot.pending_intake).unwrap();
    assert_migrated(dir.path(), &path);
}

#[test]
fn migration_retry_uses_retained_bytes_not_a_reread() {
    let dir = tempfile::tempdir().unwrap();
    let (path, blocker, hydration) = blocked_migration(dir.path());
    fs::write(&path, "(completed:[],links_in_store:true)").unwrap();
    fs::remove_file(blocker).unwrap();
    hydration
        .writer
        .set_desktop_geometry(1512, 982, |_| {})
        .unwrap();
    assert!(
        !crate::load_article_links(dir.path(), "https://example.com/a").is_empty(),
        "migration lost the retained links"
    );
    assert_migrated(dir.path(), &path);
}

#[test]
fn geometry_save_ignores_whatever_is_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let mut slim: PersistedState = ron::from_str(ORIGINAL).unwrap();
    slim.links_in_store = true;
    fs::write(&path, ron::to_string(&slim).unwrap()).unwrap();
    let hydration = loaded(&path);
    let replacement = r#"(completed:[(url:"https://sentinel.example",tokens:None,bytes:None)],links_in_store:true)"#;
    fs::write(&path, replacement).unwrap();
    hydration
        .writer
        .set_desktop_geometry(990, 700, |_| {})
        .unwrap();
    let saved = loaded(&path);
    assert_eq!(
        saved.snapshot.jobs, hydration.snapshot.jobs,
        "geometry save read the state file"
    );
    assert_eq!(saved.snapshot.desktop_window_size, Some((990, 700)));
}

#[test]
fn geometry_save_after_unreadable_start_keeps_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let runtime = startup_result(read_runtime_state(
        &path,
        dir.path(),
        |_| Err(std::io::Error::other("locked")),
        |_| {},
    ));
    let paths = crate::RuntimePaths::with_defaults(dir.path().to_owned());
    let worker = crate::PersistenceWorker::new(
        StartupPersistence {
            runtime,
            blacklist: crate::load_blacklist(&paths.blacklist_path),
        }
        .writers(),
        path.clone(),
    );
    let runner = crate::EffectRunner::new(
        paths,
        std::sync::mpsc::channel().0,
        Box::new(crate::NoOpPlatformHandler),
        Box::new(worker),
    );
    runner.enqueue(vec![harvester_core::Effect::PersistDesktopWindowSize {
        width: 990,
        height: 700,
    }]);
    drop(runner);
    assert!(
        fs::read(&path).unwrap() == ORIGINAL.as_bytes(),
        "geometry overwrote unreadable history"
    );
}

fn assert_migrated(dir: &Path, path: &Path) {
    assert_eq!(
        fs::read(dir.join(BACKUP_NAME)).unwrap(),
        ORIGINAL.as_bytes()
    );
    let bytes = fs::read(path).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(!text.contains("links:"));
    assert!(!text.contains("downloaded_path"));
    let state: PersistedState = ron::de::from_bytes(&bytes).unwrap();
    assert!(state.links_in_store);
    assert_eq!(state.completed.len(), 2);
    assert_eq!(
        state.completed[0].fetched_utc.as_deref(),
        Some("2026-09-20T09:15:00Z")
    );
    assert_eq!(
        crate::persistence::loaded(path).snapshot.pending_intake,
        ["https://example.com/pending"]
    );
    assert_eq!(
        state.window_width.zip(state.window_height),
        Some((1280, 800))
    );
    assert_eq!(
        crate::persistence::loaded(path)
            .snapshot
            .desktop_window_size,
        Some((1512, 982))
    );
    let a = crate::load_article_links(dir, "https://example.com/a");
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].text.as_deref(), Some("Read more"));
    assert_eq!(a[0].url, "https://example.com/link-a");
    let b = crate::load_article_links(dir, "https://example.com/b");
    assert_eq!(b[0].kind, harvester_engine::LinkKind::Image);
    assert_eq!(b[0].url, "https://example.com/image");
}

#[test]
fn old_state_migrates_with_identical_backup_and_older_reader_can_load_slim_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let runtime = loaded(&path);
    assert_eq!(runtime.snapshot.jobs.len(), 2);
    assert!(!runtime.snapshot.links_in_store);
    assert!(
        runtime.snapshot.jobs.iter().all(|job| job.links.is_empty()),
        "startup retained migrated links in memory"
    );
    assert_migrated(dir.path(), &path);
    #[derive(Deserialize)]
    struct OldState {
        completed: Vec<OldJob>,
    }
    #[derive(Deserialize)]
    struct OldJob {
        url: String,
        #[serde(default)]
        links: Vec<LinkSnapshotRecord>,
    }
    let old: OldState = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(old.completed.len(), 2);
    assert_eq!(old.completed[0].url, "https://example.com/a");
    assert!(old.completed.iter().all(|job| job.links.is_empty()));
}

#[test]
fn second_start_does_not_migrate_or_rewrite_backup_or_link_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    loaded(&path);
    let link = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
    let before = fs::metadata(&link).unwrap().modified().unwrap();
    let active = fs::read(&path).unwrap();
    assert!(loaded(&path).snapshot.links_in_store);
    assert_eq!(fs::read(&path).unwrap(), active);
    assert_eq!(fs::metadata(link).unwrap().modified().unwrap(), before);
    assert_migrated(dir.path(), &path);
}

fn interrupted_start(
    path: &Path,
    checkpoint: impl FnMut(MigrationPoint) -> Result<(), String>,
) -> Result<(), String> {
    let session = startup_result(read_with_checkpoint(
        path,
        path.parent().unwrap(),
        |p| fs::read(p),
        |_| {},
        checkpoint,
        crate::write_article_links,
    ))
    .unwrap();
    if session.writer.held.lock().unwrap().state.links_in_store {
        Ok(())
    } else {
        Err("migration pending".into())
    }
}

fn interrupted(point: MigrationPoint) {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let result = interrupted_start(&path, |step| {
        if step == point {
            Err(format!("simulated interruption at {step:?}"))
        } else {
            Ok(())
        }
    });
    assert!(result.is_err());
    assert_eq!(
        fs::read(&path).unwrap(),
        ORIGINAL.as_bytes(),
        "active stays original until publication"
    );
    if point != MigrationPoint::BackupPartial {
        assert_eq!(
            fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
            ORIGINAL.as_bytes()
        );
    }
    assert!(!loaded(&path).snapshot.links_in_store);
    assert_migrated(dir.path(), &path);
    assert!(loaded(&path).snapshot.links_in_store);
}

#[test]
fn restart_after_interrupted_backup_copy() {
    interrupted(MigrationPoint::BackupPartial);
}
#[test]
fn restart_after_backup_before_links() {
    interrupted(MigrationPoint::BackupPublished);
}
#[test]
fn restart_after_partial_link_publication() {
    interrupted(MigrationPoint::LinkPublished);
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    assert!(
        interrupted_start(&path, |step| if step == MigrationPoint::BackupPublished {
            Err("interrupted".into())
        } else {
            Ok(())
        })
        .is_err()
    );
    fs::create_dir_all(dir.path().join(".article_links")).unwrap();
    let torn = dir.path().join(".article_links/.partial-torn");
    fs::write(&torn, "[{\"url\":").unwrap();
    loaded(&path);
    assert!(!torn.exists());
    assert_migrated(dir.path(), &path);
}
#[test]
fn restart_after_interrupted_slim_write() {
    interrupted(MigrationPoint::SlimPartial);
}
#[test]
fn restart_after_slim_verification_before_replace() {
    interrupted(MigrationPoint::SlimVerified);
}

#[test]
fn existing_verified_backup_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let backup = dir.path().join(BACKUP_NAME);
    fs::write(&backup, ORIGINAL).unwrap();
    let modified = fs::metadata(&backup).unwrap().modified().unwrap();
    loaded(&path);
    assert_eq!(fs::metadata(backup).unwrap().modified().unwrap(), modified);
    assert_migrated(dir.path(), &path);
    let race_dir = tempfile::tempdir().unwrap();
    let race_path = original(race_dir.path());
    let race_backup = race_dir.path().join(BACKUP_NAME);
    assert!(interrupted_start(&race_path, |step| {
        if step == MigrationPoint::BackupPartial {
            fs::write(&race_backup, ORIGINAL).unwrap();
        }
        Ok(())
    })
    .is_err());
    assert_eq!(fs::read(&race_path).unwrap(), ORIGINAL.as_bytes());
    let published = fs::metadata(&race_backup).unwrap().modified().unwrap();
    loaded(&race_path);
    assert_eq!(
        fs::metadata(race_backup).unwrap().modified().unwrap(),
        published
    );
    assert_migrated(race_dir.path(), &race_path);
}

#[test]
fn mismatched_backup_preserves_both_files_and_allows_runtime_save_with_notice() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    fs::write(dir.path().join(BACKUP_NAME), "owner backup").unwrap();
    let runtime = loaded(&path);
    let notices = &runtime.notices;
    assert!(!runtime.snapshot.links_in_store);
    let dated = dated_backups(dir.path());
    assert_eq!(dated.len(), 1);
    assert_eq!(fs::read(&dated[0]).unwrap(), ORIGINAL.as_bytes());
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
    let jobs = slim(&runtime.snapshot.jobs);
    publish(&runtime, &jobs, &runtime.snapshot.pending_intake).unwrap();
    publish(&runtime, &jobs, &[]).unwrap();
    runtime
        .writer
        .set_desktop_geometry(900, 700, |_| {})
        .unwrap();
    assert_eq!(crate::persistence::loaded(&path).snapshot.jobs.len(), 2);
    assert_eq!(
        fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
        b"owner backup"
    );
}

fn dated_backups(output: &Path) -> Vec<PathBuf> {
    fs::read_dir(output)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.starts_with(".harvester_state.pre-slim-") && !name.starts_with(BACKUP_TEMP_PREFIX)
        })
        .collect()
}

#[test]
fn unparseable_original_is_backed_up_before_saves_resume() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".harvester_state.ron");
    let corrupt = b"(completed: [\xff truncated";
    fs::write(&path, corrupt).unwrap();
    let Ok(RuntimeStateRead::RecoveredAfterVerifiedBackup(hydration)) = read_runtime_state(
        &path,
        dir.path(),
        |p| fs::read(p),
        |_| panic!("retried parse error"),
    ) else {
        panic!("parse error disabled saving")
    };
    assert!(hydration.notices[0].ends_with("runtime saving continues."));
    let dated = dated_backups(dir.path());
    assert_eq!(dated.len(), 1);
    assert_eq!(fs::read(&dated[0]).unwrap(), corrupt);
    assert_eq!(hydration.notices.len(), 1);
    assert!(hydration.snapshot.jobs.is_empty());
    assert!(hydration.notices[0].contains(dated[0].file_name().unwrap().to_str().unwrap()));
    publish(&hydration, &[], &[]).unwrap();
    publish(&hydration, &[], &["https://pending.example".into()]).unwrap();
    assert_eq!(
        crate::persistence::loaded(&path).snapshot.pending_intake,
        ["https://pending.example"]
    );
    // A second corrupt restore gets another backup; all earlier bytes survive.
    fs::write(&path, b"another truncated restore").unwrap();
    publish(&session(&path), &[], &[]).unwrap();
    assert_eq!(dated_backups(dir.path()).len(), 2);
    assert_eq!(fs::read(&dated[0]).unwrap(), corrupt);
}

#[test]
fn remigration_skips_empty_lists_and_merges_restored_links() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    loaded(&path);
    let a_path = crate::article_links::link_path(dir.path(), "https://example.com/a").unwrap();
    let before = fs::read(&a_path).unwrap();
    fs::write(&path, r#"(completed: [(url: "https://example.com/a", tokens: None, bytes: None, links: []), (url: "https://example.com/empty", tokens: None, bytes: None)])"#).unwrap();
    loaded(&path);
    assert_eq!(fs::read(&a_path).unwrap(), before);
    assert_eq!(
        fs::read_dir(dir.path().join(".article_links"))
            .unwrap()
            .count(),
        2
    );
    fs::write(&path, r#"(completed: [(url: "https://example.com/a", tokens: None, bytes: None, links: [(url: "https://example.com/new", downloaded_path: None)])])"#).unwrap();
    loaded(&path);
    let links = crate::load_article_links(dir.path(), "https://example.com/a");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].text.as_deref(), Some("Read more"));
    assert_eq!(
        fs::read(dir.path().join(BACKUP_NAME)).unwrap(),
        ORIGINAL.as_bytes()
    );
}

#[test]
fn geometry_save_on_slim_state_does_not_run_migration_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let runtime = loaded(&path);
    let sentinel = dir.path().join(format!("{BACKUP_TEMP_PREFIX}sentinel.ron"));
    fs::write(&sentinel, "sentinel").unwrap();
    runtime
        .writer
        .set_desktop_geometry(900, 700, |_| {})
        .unwrap();
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
    assert_eq!(
        crate::persistence::loaded(&path)
            .snapshot
            .desktop_window_size,
        Some((900, 700))
    );
}

#[test]
fn pinned_leftovers_match_marker_and_are_removed_on_old_and_slim_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let path = original(dir.path());
    let marker = harvester_engine::build_corpus_manifest("2026-10-01T00:00:00Z");
    for slim_active in [false, true] {
        let leftovers =
            [BACKUP_TEMP_PREFIX, SLIM_TEMP_PREFIX].map(|prefix| pinned_temp(dir.path(), prefix));
        for temp in &leftovers {
            let name = temp.file_name().unwrap().to_str().unwrap();
            assert!(marker["layout"]["internal_state"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_str())
                .any(
                    |pattern| pattern.split_once('*').is_some_and(|(prefix, suffix)| name
                        .starts_with(prefix)
                        && name.ends_with(suffix))
                ));
            fs::write(temp, "torn temporary").unwrap();
        }
        assert_eq!(loaded(&path).snapshot.links_in_store, slim_active);
        assert!(leftovers.iter().all(|temp| !temp.exists()));
        assert_migrated(dir.path(), &path);
    }
}
