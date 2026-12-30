//! Tests of the archive the morning run writes, by topic.

mod archive_out_support;
#[path = "../examples/replay_support/mod.rs"]
#[allow(dead_code)]
mod replay_support;

#[path = "archive_out_contract/archive_files.rs"]
mod archive_files;
#[path = "archive_out_contract/command_line.rs"]
mod command_line;
#[path = "archive_out_contract/damaged_checkpoint.rs"]
mod damaged_checkpoint;
#[path = "archive_out_contract/failed_runs.rs"]
mod failed_runs;
#[path = "archive_out_contract/left_out_articles.rs"]
mod left_out_articles;
#[path = "archive_out_contract/manual_exclusions.rs"]
mod manual_exclusions;
#[path = "archive_out_contract/publication_faults.rs"]
mod publication_faults;
#[path = "archive_out_contract/unreadable_inputs.rs"]
mod unreadable_inputs;
#[path = "archive_out_contract/waiting_articles.rs"]
mod waiting_articles;

use archive_out_support::{ContractFixture, Fixture, CHILD_MARKER, SINCE};
use harvester_batch::{run_main, Args, HostServices};
use std::fs;

#[test]
fn archive_contract_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let argv: Vec<String> = serde_json::from_str(&std::env::var(CHILD_MARKER).unwrap()).unwrap();
    let args = Args::try_parse_cli(argv).unwrap();
    let services = HostServices::contract_fixture(&args);
    harvester_batch::initialize_logging();
    std::process::exit(run_main(args, services));
}

/// Puts an earlier archive in place that the reader has already confirmed.
fn seed_processed_archive(fixture: &Fixture, until: &str) -> String {
    let archive = fixture.seed_target(SINCE, until);
    fixture.seed_record(until);
    fixture.confirm(until);
    archive
}

/// Stops a run as soon as polling starts: the startup record is saved, but nothing is taken in.
fn stop_before_intake(fixture: &Fixture) {
    fixture
        .run("interrupt-before")
        .result(20, "cycle_failed", Some("interrupted"));
}

fn previous_archive(fixture: &Fixture) -> (Vec<u8>, Vec<u8>) {
    let old_until = "2026-09-19T00:00:00Z";
    seed_processed_archive(fixture, old_until);
    (
        fs::read(&fixture.target).unwrap(),
        fs::read(fixture.sidecar()).unwrap(),
    )
}
