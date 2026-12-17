//! Measure repeated saves on a private copy of a runtime state file.
//! This example loads/migrates and writes the supplied file; never pass the
//! owner's real output folder. Run with `cargo run --offline -p harvester_io
//! --example runtime_save_bench -- .local/bench/<copy>/.harvester_state.ron`.
use std::{path::PathBuf, time::Instant};
fn main() {
    let path = PathBuf::from(std::env::args().nth(1).expect("private state path"));
    engine_logging::initialize_at(path.with_extension("save-bench.log"));
    let start = Instant::now();
    let runtime = harvester_io::load_runtime_state(&path, path.parent().unwrap()).unwrap();
    println!(
        "load jobs={} elapsed_ms={}",
        runtime.snapshot.jobs.len(),
        start.elapsed().as_millis()
    );
    let snapshot = harvester_core::PersistenceSnapshot::from_history(&runtime.snapshot);
    for index in 0..3 {
        let start = Instant::now();
        runtime
            .writer
            .publish(&snapshot, |message| println!("{message}"))
            .unwrap();
        println!("save={index} elapsed_ms={}", start.elapsed().as_millis());
    }
}
