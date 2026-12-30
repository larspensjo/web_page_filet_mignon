//! Command-line options and the shape of the result line.

use super::*;
use crate::archive_out_support::Capture;

#[test]
fn real_batch_reports_the_startup_commit_on_argument_errors() {
    const ENV: &str = "HARVESTER_MORNING_COMMIT";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    let fixture = Fixture::empty();
    for (flag, reason) in [
        (Some("--unknown-option"), "invalid_arguments"),
        (None, "invalid_archive_out"),
    ] {
        for (commit, expected) in [
            (None, serde_json::Value::Null),
            (Some("invalid"), serde_json::Value::Null),
            (Some(COMMIT), serde_json::Value::from(COMMIT)),
        ] {
            let mut command = fixture.binary();
            command.args(["--archive-out", "relative.md"]).args(flag);
            if let Some(commit) = commit {
                command.env(ENV, commit);
            } else {
                command.env_remove(ENV);
            }
            let result = command.capture().result(2, "usage_error", Some(reason));
            assert_eq!(result.get("commit"), Some(&expected));
        }
    }
}

#[test]
fn archive_result_v2_keys_are_in_contract_order() {
    let fixture = Fixture::with_article();
    let run = fixture.run("normal");
    let result = run.result(0, "exported", None);
    assert_eq!(result["v"], 2);
    assert_eq!(result["left_out_articles"], 0);
    assert_eq!(result["left_out"], serde_json::json!([]));
    run.assert_result_key_order(&[
        "v",
        "status",
        "articles",
        "path",
        "previous_kept",
        "previous_superseded",
        "cost_usd",
        "cost_basis",
        "archive_schema",
        "since_utc",
        "until_utc",
        "failed_sources",
        "left_out_articles",
        "left_out",
        "lock_holder",
        "reason",
        "commit",
    ]);
}

#[test]
fn invalid_cli_paths_and_conflicts_use_the_binary_result_contract() {
    let fixture = Fixture::empty();
    for target in [
        "relative.md".into(),
        fixture.target.with_file_name("missing").join("archive.md"),
        fixture.output.join("archive.md"),
        fixture.output.join("inner/../archive.md"),
    ] {
        fs::create_dir_all(fixture.output.join("inner")).unwrap();
        fixture
            .binary()
            .arg("--archive-out")
            .arg(target)
            .capture()
            .result(2, "usage_error", Some("invalid_archive_out"));
    }
    for flag in [
        "--unknown-option",
        "--show-checkpoint",
        "--clear-checkpoint",
        "--set-checkpoint-now",
    ] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .arg(flag)
            .capture()
            .result(2, "usage_error", Some("invalid_arguments"));
    }
    for (flag, value) in [
        ("--set-checkpoint", SINCE),
        ("--import-saved-web-dir", "saved"),
    ] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .args([flag, value])
            .capture()
            .result(2, "usage_error", Some("invalid_arguments"));
    }
    fixture.binary().arg("--archive-out").capture().result(
        2,
        "usage_error",
        Some("invalid_arguments"),
    );
    fixture
        .binary()
        .arg(format!("--archive-out={}", fixture.target.display()))
        .arg("--unknown-option")
        .capture()
        .result(2, "usage_error", Some("invalid_arguments"));
}

#[test]
fn help_and_version_keep_clap_output_and_exit_without_a_result_line() {
    let fixture = Fixture::empty();
    for flag in ["--help", "--version"] {
        fixture
            .binary()
            .arg("--archive-out")
            .arg(&fixture.target)
            .arg(flag)
            .capture()
            .crash(0);
    }
}
