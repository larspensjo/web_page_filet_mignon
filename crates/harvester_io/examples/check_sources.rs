//! Read a source list and print every source and setting Harvester understood.
//! Polls nothing and writes nothing. Run it on a new list before it goes live:
//! `cargo run -p harvester_io --example check_sources -- <file>`.
//! A setting this build does not know is missing from the output.
use std::{path::PathBuf, process::ExitCode};

use harvester_io::{load_sources, source_fingerprint, SourceRegistryLoad};

fn main() -> ExitCode {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: check_sources <source list>");
        return ExitCode::from(2);
    };
    engine_logging::initialize_for_tests();
    let registry = match load_sources(&path) {
        SourceRegistryLoad::Loaded(loaded) => loaded.registry,
        SourceRegistryLoad::Missing => {
            eprintln!("{} does not exist", path.display());
            return ExitCode::FAILURE;
        }
        SourceRegistryLoad::Unreadable { error } => {
            eprintln!("{} cannot be read: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    for source in &registry.sources {
        println!("{} {source:#?}", source_fingerprint(source));
    }
    let enabled = registry.sources.iter().filter(|s| s.enabled).count();
    println!("{} sources, {enabled} enabled", registry.sources.len());
    ExitCode::SUCCESS
}
