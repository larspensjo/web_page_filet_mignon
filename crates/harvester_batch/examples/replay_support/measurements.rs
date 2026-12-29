//! What a replay measures while it runs, and the report made from it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use harvester_io::FileWriteObserver;
use harvester_ui_bridge::driver::DriverIterationTiming;
use serde::Serialize;

use super::BenchmarkHost;

#[derive(Clone, Debug, Serialize)]
pub struct TimingSummary {
    pub count: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub total_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PrivateFileSummary {
    pub writes: u64,
    pub bytes_written: u64,
    pub latency: TimingSummary,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SkippedRssSources {
    pub sources: usize,
    pub entries: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct DriverReconciliation {
    pub phase_and_idle_total_ms: f64,
    pub driver_wall_ms: f64,
    pub outside_driver_ms: f64,
    pub accounted_percent: f64,
}

type DriverPhase = (&'static str, fn(&DriverIterationTiming) -> Duration);

#[derive(Clone, Debug, Serialize)]
pub struct BenchmarkReport {
    pub completed: bool,
    pub host: String,
    pub source_dir: PathBuf,
    pub work_dir: PathBuf,
    pub report_path: PathBuf,
    pub held_back_articles: usize,
    pub llm_latency_ms: u64,
    pub model_call_path: String,
    pub wall_time_to_completion_ms: f64,
    pub reducer_time_by_message_kind: BTreeMap<String, TimingSummary>,
    pub effects_by_kind: BTreeMap<String, u64>,
    pub private_file_writes: BTreeMap<String, PrivateFileSummary>,
    pub view_builds: TimingSummary,
    pub snapshots_emitted: u64,
    pub llm_calls_by_prompt: BTreeMap<String, u64>,
    pub skipped_persisted_rss: SkippedRssSources,
    pub desktop_driver_iterations: u64,
    pub desktop_iteration_wall_time: TimingSummary,
    pub desktop_phase_totals_ms: BTreeMap<String, f64>,
    pub desktop_reconciliation: Option<DriverReconciliation>,
    pub harness_synchronous_effect_handling: BTreeMap<String, TimingSummary>,
}

#[derive(Default)]
pub(super) struct Measurements {
    reducer_ns: BTreeMap<String, Vec<u128>>,
    effects: BTreeMap<String, u64>,
    private_writes: BTreeMap<String, (u64, u64, Vec<u128>)>,
    view_ns: Vec<u128>,
    snapshots: u64,
    llm_calls: BTreeMap<String, u64>,
    errors: Vec<String>,
    skipped_persisted_rss: SkippedRssSources,
    desktop_iterations: Vec<DriverIterationTiming>,
    harness_sync_effect_ns: BTreeMap<String, Vec<u128>>,
}

impl Measurements {
    pub(super) fn record_reducer(&mut self, kind: &str, elapsed: Duration) {
        self.reducer_ns
            .entry(kind.to_owned())
            .or_default()
            .push(elapsed.as_nanos());
    }

    fn record_write(&mut self, path: &Path, bytes: u64, elapsed: Duration) {
        let name = if path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some("llm_results")
        {
            "llm_results/*.json".to_owned()
        } else if path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some(".article_links")
        {
            ".article_links/*.json".to_owned()
        } else {
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("unknown-private-file")
                .to_owned()
        };
        let entry = self.private_writes.entry(name).or_default();
        entry.0 = entry.0.saturating_add(1);
        entry.1 = entry.1.saturating_add(bytes);
        entry.2.push(elapsed.as_nanos());
    }

    pub(super) fn record_effect(&mut self, kind: &str) {
        self.effects
            .entry(kind.to_owned())
            .and_modify(|count| *count = count.saturating_add(1))
            .or_insert(1);
    }

    pub(super) fn record_llm_call(&mut self, prompt_kind: &str) {
        self.llm_calls
            .entry(prompt_kind.to_owned())
            .and_modify(|count| *count = count.saturating_add(1))
            .or_insert(1);
    }

    pub(super) fn record_snapshot(&mut self) {
        self.snapshots += 1;
    }

    pub(super) fn record_view_build(&mut self, elapsed: Duration) {
        self.view_ns.push(elapsed.as_nanos());
    }

    pub(super) fn record_desktop_iteration(&mut self, iteration: DriverIterationTiming) {
        self.desktop_iterations.push(iteration);
    }

    pub(super) fn record_skipped_rss(&mut self, skipped: SkippedRssSources) {
        self.skipped_persisted_rss = skipped;
    }

    pub(super) fn record_error(&mut self, error: String) {
        self.errors.push(error);
    }

    pub(super) fn errors(&self) -> &[String] {
        &self.errors
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_report(
    completed: bool,
    host: BenchmarkHost,
    source_dir: &Path,
    work_dir: &Path,
    report_path: &Path,
    held_back_articles: usize,
    llm_latency_ms: u64,
    wall_time: Duration,
    measurements: &Arc<Mutex<Measurements>>,
) -> BenchmarkReport {
    let measurements = measurements.lock().expect("benchmark measurements");
    let phases: [DriverPhase; 7] = [
        ("reduce", |item: &DriverIterationTiming| item.reduce),
        ("pre_triage_pump", |item: &DriverIterationTiming| {
            item.pre_triage_pump
        }),
        ("effect_hand_off", |item: &DriverIterationTiming| {
            item.effect_hand_off
        }),
        ("view_build", |item: &DriverIterationTiming| item.view_build),
        ("view_compare", |item: &DriverIterationTiming| {
            item.view_compare
        }),
        ("snapshot_push_flush", |item: &DriverIterationTiming| {
            item.snapshot
        }),
        ("idle_recv", |item: &DriverIterationTiming| item.idle_recv),
    ];
    let desktop_phase_totals_ms = phases
        .into_iter()
        .map(|(name, phase)| {
            (
                name.to_owned(),
                millis(
                    measurements
                        .desktop_iterations
                        .iter()
                        .map(|item| phase(item).as_nanos())
                        .sum(),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let phase_total = desktop_phase_totals_ms.values().sum::<f64>();
    let desktop_iteration_wall_time = timing_summary(
        &measurements
            .desktop_iterations
            .iter()
            .map(|item| item.wall.as_nanos())
            .collect::<Vec<_>>(),
    );
    let desktop_reconciliation = (host == BenchmarkHost::Desktop).then(|| DriverReconciliation {
        phase_and_idle_total_ms: phase_total,
        driver_wall_ms: desktop_iteration_wall_time.total_ms,
        outside_driver_ms: (millis(wall_time.as_nanos()) - desktop_iteration_wall_time.total_ms)
            .max(0.0),
        accounted_percent: if desktop_iteration_wall_time.total_ms == 0.0 {
            0.0
        } else {
            phase_total / desktop_iteration_wall_time.total_ms * 100.0
        },
    });
    BenchmarkReport {
        completed,
        host: match host {
            BenchmarkHost::Batch => "batch",
            BenchmarkHost::Desktop => "desktop",
        }
        .to_owned(),
        source_dir: source_dir.to_path_buf(),
        work_dir: work_dir.to_path_buf(),
        report_path: report_path.to_path_buf(),
        held_back_articles,
        llm_latency_ms,
        model_call_path: "synchronous".to_owned(),
        wall_time_to_completion_ms: millis(wall_time.as_nanos()),
        reducer_time_by_message_kind: measurements
            .reducer_ns
            .iter()
            .map(|(kind, values)| (kind.clone(), timing_summary(values)))
            .collect(),
        effects_by_kind: measurements.effects.clone(),
        private_file_writes: measurements
            .private_writes
            .iter()
            .map(|(name, (writes, bytes, values))| {
                (
                    name.clone(),
                    PrivateFileSummary {
                        writes: *writes,
                        bytes_written: *bytes,
                        latency: timing_summary(values),
                    },
                )
            })
            .collect(),
        view_builds: timing_summary(&measurements.view_ns),
        snapshots_emitted: measurements.snapshots,
        llm_calls_by_prompt: measurements.llm_calls.clone(),
        skipped_persisted_rss: measurements.skipped_persisted_rss.clone(),
        desktop_driver_iterations: measurements.desktop_iterations.len() as u64,
        desktop_iteration_wall_time,
        desktop_phase_totals_ms,
        desktop_reconciliation,
        harness_synchronous_effect_handling: measurements
            .harness_sync_effect_ns
            .iter()
            .map(|(kind, values)| (kind.clone(), timing_summary(values)))
            .collect(),
    }
}

fn timing_summary(values: &[u128]) -> TimingSummary {
    if values.is_empty() {
        return TimingSummary {
            count: 0,
            p50_ms: 0.0,
            p95_ms: 0.0,
            max_ms: 0.0,
            total_ms: 0.0,
        };
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let total = sorted.iter().copied().sum::<u128>();
    let percentile = |numerator: usize| {
        let rank = (sorted.len() * numerator).div_ceil(100).max(1) - 1;
        millis(sorted[rank])
    };
    TimingSummary {
        count: sorted.len() as u64,
        p50_ms: percentile(50),
        p95_ms: percentile(95),
        max_ms: millis(*sorted.last().unwrap_or(&0)),
        total_ms: millis(total),
    }
}

fn millis(nanos: u128) -> f64 {
    nanos as f64 / 1_000_000.0
}

pub(super) fn make_file_observer(measurements: Arc<Mutex<Measurements>>) -> FileWriteObserver {
    Arc::new(move |path, bytes, elapsed| {
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_write(path, bytes, elapsed);
    })
}

pub(super) fn wait_for_cache_writes(
    measurements: &Arc<Mutex<Measurements>>,
    timeout: Duration,
) -> Result<(), String> {
    let started = Instant::now();
    let mut last_write_count = 0;
    let mut quiet_since = Instant::now();
    loop {
        let write_count = measurements
            .lock()
            .expect("benchmark measurements")
            .private_writes
            .values()
            .map(|item| item.0)
            .sum::<u64>();
        if write_count != last_write_count {
            last_write_count = write_count;
            quiet_since = Instant::now();
        }
        // Allow the host persistence sink to finish its pending writes.
        if quiet_since.elapsed() >= Duration::from_millis(250) {
            return Ok(());
        }
        if started.elapsed() >= timeout {
            let values = measurements.lock().expect("benchmark measurements");
            return Err(format!(
                "timed out waiting for result-cache writes: effects={:?} writes={:?}",
                values.effects,
                values
                    .private_writes
                    .iter()
                    .map(|(name, (count, _, _))| (name, count))
                    .collect::<Vec<_>>()
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn record_harness_sync(
    measurements: &Arc<Mutex<Measurements>>,
    kind: &str,
    elapsed: Duration,
) {
    measurements
        .lock()
        .expect("benchmark measurements")
        .harness_sync_effect_ns
        .entry(kind.to_owned())
        .or_default()
        .push(elapsed.as_nanos());
}

pub(super) fn record_write_from_path(
    measurements: &Arc<Mutex<Measurements>>,
    path: &Path,
    elapsed: Duration,
) {
    let bytes = fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    measurements
        .lock()
        .expect("benchmark measurements")
        .record_write(path, bytes, elapsed);
}
