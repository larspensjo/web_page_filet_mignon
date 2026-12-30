//! How long a manual exclusion lasts, and what it keeps out of the archive.

use super::*;

const OVERRIDES: &str = ".signal_candidate_overrides.ron";

fn seed_override(f: &Fixture, key: &str, prompt: &str, version: u32) {
    let text = format!(
        r#"(version:1,overrides:[(signal_key:"{key}",prompt_id:"{prompt}",prompt_version:{version},window:Some((since_utc:Some("{SINCE}"))))])"#
    );
    fs::write(f.output.join(OVERRIDES), text).unwrap();
}

fn override_keys(f: &Fixture) -> Vec<String> {
    harvester_io::load_signal_candidate_overrides(&f.output.join(OVERRIDES))
        .unwrap()
        .into_iter()
        .map(|e| e.key.signal_key)
        .collect()
}

fn with_exclusion() -> Fixture {
    let f = Fixture::with_article();
    seed_override(&f, "manual", "ArticleSignalCandidate", 1);
    f
}

#[test]
fn failed_morning_export_keeps_the_exclusion_file() {
    let f = with_exclusion();
    f.run("export-failure")
        .result(21, "export_failed", Some("export_write_failed"));
    assert_eq!(override_keys(&f), ["manual"]);
}

#[test]
fn published_morning_ends_the_exclusion_file_entry() {
    for (mode, reason) in [("normal", None), ("drop-success", Some("export_ack_lost"))] {
        let f = with_exclusion();
        f.run(mode).result(0, "exported", reason);
        assert!(override_keys(&f).is_empty(), "{mode}");
        assert!(f
            .log()
            .lines()
            .any(|line| line.contains("cause=publication") && line.contains("ended=1")));
        assert!(!fs::read_to_string(f.output.join(OVERRIDES))
            .unwrap()
            .contains("manual"));
    }
}

#[test]
fn batch_exit_drains_the_final_override_write() {
    let f = with_exclusion();
    f.run("delay-overrides").result(0, "exported", None);
    assert!(override_keys(&f).is_empty());
}

#[test]
fn completion_write_failure_keeps_the_exclusion_until_the_next_run_reconciles() {
    for crash in [false, true] {
        let f = with_exclusion();
        if crash {
            f.seed_target(SINCE, "2026-09-19T00:00:00Z");
            f.run("crash-ReplacedTarget").crash(91);
            #[cfg(not(windows))]
            f.clear_crash_lock();
        } else {
            f.run("completion-record-failure")
                .result(0, "exported", Some("checkpoint_not_saved"));
        }
        assert_eq!(override_keys(&f), ["manual"]);
        let archive = f.archive();
        let until = archive
            .lines()
            .find_map(|line| line.strip_prefix("window_until_utc: "))
            .unwrap();
        f.confirm(until);
        f.run("normal").result(10, "nothing_new", None);
        assert_eq!(f.checkpoint_since().as_deref(), Some(until));
        assert!(override_keys(&f).is_empty());
    }
}

#[test]
fn excluded_story_stays_out_of_the_retry() {
    let control = Fixture::with_article();
    control.run("normal").result(0, "exported", None);
    assert!(control.archive().contains(archive_out_support::URL));
    let cache = harvester_io::load_signal_candidate_cache(
        &control.output.join(".signal_candidate_cache.jsonl"),
    )
    .unwrap();
    assert_eq!(cache.len(), 1);
    let (prompt, entry) = cache.entries.iter().next().unwrap();
    let key = &entry.result.signal_key;
    // Keep a second publishable story so the worker reaches the injected write failure.
    let f = Fixture::with_two_articles();
    seed_override(
        &f,
        key,
        &prompt.prompt_id.to_string(),
        prompt.prompt_version,
    );
    f.run("export-failure")
        .result(21, "export_failed", Some("export_write_failed"));
    fs::remove_dir(&f.target).unwrap();
    f.run("normal").result(0, "exported", None);
    assert!(!f.archive().contains(archive_out_support::URL));
    assert!(f
        .archive()
        .contains("https://carry-over.synthetic/article-1"));
    assert!(override_keys(&f).is_empty());
    let only = Fixture::with_article();
    seed_override(
        &only,
        key,
        &prompt.prompt_id.to_string(),
        prompt.prompt_version,
    );
    only.run("normal").result(10, "nothing_new", None);
    assert_eq!(override_keys(&only), std::slice::from_ref(key));
}

#[test]
fn cli_exclusion_write_failure_still_exits_0_and_says_so() {
    let f = with_exclusion();
    let path = f.output.join(OVERRIDES);
    #[cfg(windows)]
    let _locked = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap()
    };
    #[cfg(not(windows))]
    {
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
    }
    let output = f.binary().arg("--clear-checkpoint").output().unwrap();
    assert!(output.status.success());
    assert_eq!(f.checkpoint_since(), None);
    assert!(String::from_utf8_lossy(&output.stderr).contains(OVERRIDES));
}
