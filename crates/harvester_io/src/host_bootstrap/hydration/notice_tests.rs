//! Startup messages about a damaged block list and about backups of saved state.

use super::*;

#[test]
fn blacklist_unavailable_sets_notice() {
    let dir = tempfile::tempdir().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
    let unreadable = crate::read_blacklist(
        &paths.blacklist_path,
        |_| Err(std::io::Error::other("locked")),
        |_| {},
    );
    let recovery_failed = Err(BlacklistRecoveryFailed {
        file: ".domain_blacklist.ron".into(),
        parse_error: "invalid RON".into(),
        backup_error: "write denied".into(),
    });
    for (blacklist, reason) in [
        (unreadable, "read: .domain_blacklist.ron (locked)"),
        (
            recovery_failed,
            "recovered: .domain_blacklist.ron (invalid RON; backup: write denied)",
        ),
    ] {
        let persistence = StartupPersistence {
            runtime: paths.read_runtime(),
            blacklist,
        };
        assert!(persistence.writers().blacklist.is_none());
        let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
        let notice = format!("Domain block list could not be {reason}. This session does not save it; the file was not changed.");
        assert_eq!(state.blacklist_notice(), Some(notice.as_str()));
        let view = state.view();
        assert_eq!(view.checkpoint_status_message, Some(notice));
        assert!(view.add_urls_enabled);
        assert!(state.runtime_state_unavailable_notice().is_none());
    }
}

#[test]
fn recovered_blacklist_sets_notice_naming_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
    std::fs::write(&paths.blacklist_path, b"(domains: invalid").unwrap();

    let persistence = paths.read_startup();
    let Ok(BlacklistRead::RecoveredAfterVerifiedBackup { backup, .. }) = &persistence.blacklist
    else {
        panic!("startup did not recover the damaged block list");
    };
    let backup_name = backup.file_name().unwrap().to_str().unwrap();
    let notice = format!(
        "Domain block list could not be read and was kept as {backup_name}. This session starts with an empty list. Blocked sites may be tried again."
    );
    assert!(persistence.writers().blacklist.is_some());
    let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, persistence);
    assert_eq!(state.blacklist_notice(), Some(notice.as_str()));
    assert!(state.blacklist().is_empty());
    let view = state.view();
    assert_eq!(view.checkpoint_status_message, Some(notice));
    assert!(view.add_urls_enabled);
    assert!(state.runtime_state_unavailable_notice().is_none());
}

#[test]
fn startup_backup_notices_reach_the_existing_owner_status() {
    for corrupt in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let paths = RuntimePaths::with_defaults(dir.path().to_path_buf());
        let original = if corrupt {
            "truncated state"
        } else {
            "(completed: [])"
        };
        std::fs::write(&paths.state_path, original).unwrap();
        std::fs::write(
            dir.path().join(".harvester_state.pre-slim.ron"),
            "owner backup",
        )
        .unwrap();
        let (state, _) = hydrate_state_from_disk(AppState::new(), &paths, paths.read_startup());
        let notice = state.view().checkpoint_status_message.unwrap();
        assert_eq!(notice.lines().count(), 1);
        let name = notice
            .split("preserved in ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert!(name.starts_with(".harvester_state.pre-slim-"));
        assert!(!name.starts_with(".harvester_state.pre-slim-partial-"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            original
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".harvester_state.pre-slim.ron")).unwrap(),
            "owner backup"
        );
    }
}
