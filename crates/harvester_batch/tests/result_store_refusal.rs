use std::{fs, process::Command};

#[test]
fn cli_with_no_flags_polls_one_cycle_persists_and_exits() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output");
    fs::create_dir(&output).unwrap();
    fs::write(output.join(".sources.ron"), "(sources: [])").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_harvester_batch"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(0), "{stdout}\n{stderr}");
    assert!(stdout.contains("mode=one-cycle"), "{stdout}");
    assert_eq!(stdout.matches("Batch complete: 1 cycles").count(), 1);
    assert!(stdout.contains("Ctrl+C stops safely"), "{stdout}");
    for label in [
        "Scanning sources",
        "Downloading",
        "Triage",
        "Summaries",
        "Scoring",
    ] {
        assert!(
            stdout.contains(&format!("{label}: 0 to do | Done")),
            "{stdout}"
        );
    }
    assert!(
        !stdout.contains('\u{1b}') && !stdout.contains('\r'),
        "{stdout}"
    );
    assert!(
        !stdout.contains("--- Poll summary ---"),
        "empty intake has no summary"
    );
    let log = fs::read_to_string(dir.path().join("engine.log")).unwrap();
    assert_eq!(log.matches("[source-poll] polling requested").count(), 1);
    assert!(log.contains("[run-terminal]"), "{log}");
    assert!(output.join(".harvester_state.ron").is_file());
    assert!(!output.join(".harvester.lock").exists());
}

#[test]
fn cli_names_refused_store_at_start_and_finish_polls_and_exits_nonzero() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output");
    fs::create_dir(&output).unwrap();
    fs::write(output.join(".sources.ron"), "(sources: [])").unwrap();
    let corrupt = output.join(".summary_cache.ron");
    fs::write(&corrupt, b"damaged paid results").unwrap();
    // An empty source registry and no key keep this real CLI bootstrap keyless
    // and network-free. engine.log is confined to the temporary working folder.
    let result = Command::new(env!("CARGO_BIN_EXE_harvester_batch"))
        .current_dir(dir.path())
        .arg("--output-dir")
        .arg(&output)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(1), "{stdout}\n{stderr}");
    assert!(
        stderr.matches(".summary_cache.ron").count() >= 2,
        "{stderr}"
    );
    assert!(stderr.contains("parse RON"), "{stderr}");
    assert!(stderr.contains("Final summary: AI features unavailable"));
    assert!(stdout.contains("Batch complete: 1 cycles"), "{stdout}");
    assert_eq!(fs::read(&corrupt).unwrap(), b"damaged paid results");
    assert!(!output.join(".summary_cache.jsonl").exists());
}

#[test]
fn cli_one_cycle_refuses_any_damaged_store_before_model_setup() {
    for kind in ["triage", "summary", "signal_candidate"] {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("output");
        fs::create_dir(&output).unwrap();
        let filename = format!(".{kind}_cache.ron");
        let corrupt = output.join(&filename);
        fs::write(&corrupt, b"damaged paid results").unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_harvester_batch"))
            .current_dir(dir.path())
            .arg("--output-dir")
            .arg(&output)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success());
        assert!(stderr.contains(&filename), "{stderr}");
        assert!(stderr.contains("parse RON"), "{stderr}");
        assert_eq!(fs::read(&corrupt).unwrap(), b"damaged paid results");
        assert!(!corrupt.with_extension("jsonl").exists());
    }
}

fn run_with_unreadable_history(import: bool) -> (std::process::Output, String) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output");
    fs::create_dir(&output).unwrap();
    fs::write(output.join(".sources.ron"), "(sources: [])").unwrap();
    // Reading a directory gives a persistent read error on Windows and Unix.
    let history = output.join(".harvester_state.ron");
    fs::create_dir(&history).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_harvester_batch"));
    command.current_dir(dir.path());
    if import {
        let saved = dir.path().join("saved");
        fs::create_dir(&saved).unwrap();
        command.arg("--import-saved-web-dir").arg(saved);
    }
    let result = command.output().unwrap();
    let log = fs::read_to_string(dir.path().join("engine.log")).unwrap();
    assert!(history.is_dir());
    (result, log)
}

#[test]
fn no_save_plain_batch_exits_before_polling() {
    let (result, log) = run_with_unreadable_history(false);
    assert!(
        !log.contains("[source-poll] polling requested"),
        "no-save batch attempted to poll"
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("Saved history could not be read: .harvester_state.ron"),
        "{stdout}"
    );
    assert!(!stdout.contains("Add URLs"), "{stdout}");
}

#[test]
fn no_save_import_exits_before_importing() {
    let (result, log) = run_with_unreadable_history(true);
    assert!(
        !log.contains("[import-saved-web] start"),
        "no-save import attempted to import"
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("Saved history could not be read: .harvester_state.ron"),
        "{stdout}"
    );
}
