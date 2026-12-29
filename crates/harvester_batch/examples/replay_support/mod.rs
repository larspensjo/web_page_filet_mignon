mod canned_provider;
mod effect_routing;
mod held_articles;
mod measurements;
mod work_copy;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use clap::Parser;
use harvester_batch::{runner, Args};
use harvester_core::{update, AppState, Msg};
use harvester_engine::llm::LlmProvider;
use harvester_engine::ExtractedLink;
use harvester_io::{
    host_bootstrap::{build_effect_runner_with_provider, prepare_desktop_startup_state},
    NoOpPlatformHandler, PersistenceWorker, RuntimePaths,
};
use harvester_ui_bridge::driver::{run_driver_with_observers, SnapshotSignal};
use harvester_ui_bridge::snapshot::BodyTable;

#[allow(unused_imports)] // Used by the archive contract tests.
pub use canned_provider::{canned_prompt_kind, routing_canned_provider};
pub use measurements::BenchmarkReport;

use canned_provider::{prepare_provider_routes, RoutingCannedProvider};
use effect_routing::route_effects;
use held_articles::hold_back_newest;
use measurements::{make_file_observer, make_report, wait_for_cache_writes, Measurements};
use work_copy::prepare_work_copy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // The integration test includes this shared example support module.
pub enum BenchmarkHost {
    Batch,
    Desktop,
}

#[derive(Clone, Debug)]
pub struct HarnessOptions {
    pub source_dir: PathBuf,
    pub work_dir: PathBuf,
    pub hold_back: usize,
    pub reuse_copy: bool,
    pub host: BenchmarkHost,
    pub llm_latency_ms: u64,
}

#[derive(Clone)]
struct HeldArticle {
    url: String,
    fetched_utc: Option<String>,
    path: PathBuf,
    markdown: String,
    links: Vec<ExtractedLink>,
}

#[allow(dead_code)] // Used by replay_bench.rs; the integration test supplies its own temp folder.
pub fn default_work_dir() -> PathBuf {
    let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
    PathBuf::from(".local")
        .join("bench")
        .join(timestamp.to_string())
}

#[allow(dead_code)] // Used by integration fixtures with the unchanged default budget.
pub fn run_benchmark(options: HarnessOptions) -> Result<BenchmarkReport, String> {
    run_benchmark_with_concurrency(options, None)
}

pub fn run_benchmark_with_concurrency(
    options: HarnessOptions,
    concurrency: Option<usize>,
) -> Result<BenchmarkReport, String> {
    let (source_dir, work_dir) = prepare_work_copy(&options)?;

    let paths = RuntimePaths::new(
        work_dir.clone(),
        work_dir.join(".sources.ron"),
        workspace_root().join("contexts"),
        workspace_root().join("prompts"),
    );
    let _lock_guard = if options.host == BenchmarkHost::Batch {
        Some(harvester_io::acquire_lock(
            &paths.output_dir,
            harvester_io::COMMAND_LINE_LOCK_IDENTITY,
            false,
        )?)
    } else {
        None
    };
    let mut runtime = paths
        .read_runtime()
        .map_err(|error| format!("benchmark history: {error:?}"))?;
    let held_articles = hold_back_newest(&paths, options.hold_back, &mut runtime)?;
    let poll_urls = if held_articles.is_empty() {
        runtime
            .snapshot
            .jobs
            .iter()
            .map(|job| job.url.clone())
            .collect::<Vec<_>>()
    } else {
        held_articles
            .iter()
            .map(|article| article.url.clone())
            .collect::<Vec<_>>()
    };
    let provider_routes = prepare_provider_routes(&held_articles)?;

    let mut args = Args::try_parse_from([
        "harvester_batch",
        "--output-dir",
        work_dir.to_str().ok_or("work path is not valid UTF-8")?,
        "--sources",
        paths
            .sources_path
            .to_str()
            .ok_or("source path is not valid UTF-8")?,
        "--contexts-dir",
        paths
            .contexts_dir
            .to_str()
            .ok_or("context path is not valid UTF-8")?,
        "--prompts-dir",
        paths
            .prompts_dir
            .to_str()
            .ok_or("prompt path is not valid UTF-8")?,
    ])
    .map_err(|error| error.to_string())?;

    if let Some(concurrency) = concurrency {
        if !(1..=10).contains(&concurrency) {
            return Err("LLM concurrency must be between 1 and 10".into());
        }
        args.llm_concurrency = concurrency;
    }
    let measurements = Arc::new(Mutex::new(Measurements::default()));
    let file_observer = make_file_observer(Arc::clone(&measurements));
    let (msg_tx, msg_rx) = mpsc::channel();
    let provider = Arc::new(RoutingCannedProvider::new(
        Duration::from_millis(options.llm_latency_ms),
        provider_routes,
        Arc::clone(&measurements),
    ));
    let provider_trait: Arc<dyn LlmProvider> = provider;
    let persistence = harvester_io::StartupPersistence {
        runtime: Ok(runtime),
        blacklist: harvester_io::load_blacklist(&paths.blacklist_path),
    };
    let writers = persistence.writers();
    let (effect_runner, _) = build_effect_runner_with_provider(
        &paths,
        msg_tx.clone(),
        args.llm_concurrency,
        &harvester_io::host_bootstrap::HostLlmDefaults {
            default_model: harvester_engine::llm::ModelId::new(
                harvester_engine::llm::ProviderKind::OpenAi,
                harvester_engine::llm::OPENAI_MODEL_GPT_4O_MINI,
            ),
            session_id_prefix: "batch-",
        },
        provider_trait,
        Box::new(NoOpPlatformHandler),
        Box::new(PersistenceWorker::new_with_file_write_observer(
            writers.clone(),
            paths.state_path.clone(),
            file_observer,
        )),
        Some(make_file_observer(Arc::clone(&measurements))),
    );

    let run_started = Instant::now();
    let mut effect_sink = |effects| {
        route_effects(
            effects,
            &effect_runner,
            &msg_tx,
            &paths,
            &poll_urls,
            &held_articles,
            &measurements,
        );
    };
    let mut timeline_observer = effect_runner.reducer_observer(match options.host {
        BenchmarkHost::Batch => "batch",
        BenchmarkHost::Desktop => "desktop",
    });
    let mut reducer_observer = |kind: &str, elapsed, state: &AppState| {
        timeline_observer(kind, elapsed, state);
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_reducer(kind, elapsed);
    };
    let mut state = match options.host {
        BenchmarkHost::Batch => runner::prepare_cycle_state_with_effect_sink(
            persistence,
            &paths,
            &args,
            &msg_rx,
            &mut effect_sink,
            &mut reducer_observer,
        )?,
        BenchmarkHost::Desktop => {
            let (state, startup_effects) = prepare_desktop_startup_state(
                AppState::new(),
                &paths,
                persistence,
                args.llm_concurrency,
                None,
                None,
            );
            if !startup_effects.is_empty() {
                effect_sink(startup_effects);
            }
            state
        }
    };

    let (completed, wall_time) = match options.host {
        BenchmarkHost::Batch => {
            runner::run_single_cycle_with_effect_sink(
                &writers,
                &mut state,
                &paths,
                &msg_tx,
                &msg_rx,
                &mut effect_sink,
                &mut reducer_observer,
                &make_file_observer(Arc::clone(&measurements)),
            )?;
            effect_runner.flush_results().map_err(|e| e.to_string())?;
            drop(effect_runner);
            runner::persist_final_cycle_state(
                &writers,
                &paths,
                &state,
                Some(&make_file_observer(Arc::clone(&measurements))),
            );
            (true, run_started.elapsed())
        }
        BenchmarkHost::Desktop => {
            msg_tx
                .send(Msg::PipelineRunRequested {
                    scope: harvester_core::PipelineRunScope::Full,
                })
                .map_err(|error| format!("send desktop run request: {error}"))?;
            let tick_running = Arc::new(AtomicBool::new(true));
            let tick_flag = Arc::clone(&tick_running);
            let tick_tx = msg_tx.clone();
            let tick_thread = thread::spawn(move || {
                while tick_flag.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(75));
                    if tick_flag.load(Ordering::Relaxed)
                        && tick_tx.send(Msg::tick_at(Utc::now())).is_err()
                    {
                        break;
                    }
                }
            });
            let desktop_started = Instant::now();
            let termination = run_driver_with_observers(
                state,
                msg_rx,
                update,
                effect_sink,
                |_| {},
                {
                    let measurements = Arc::clone(&measurements);
                    move |signal| {
                        if matches!(signal, SnapshotSignal::Snapshot(_)) {
                            measurements
                                .lock()
                                .expect("benchmark measurements")
                                .record_snapshot();
                        }
                    }
                },
                Arc::new(RwLock::new(BodyTable::new())),
                move || desktop_started.elapsed(),
                {
                    let measurements = Arc::clone(&measurements);
                    move |kind, elapsed, state: &AppState| {
                        timeline_observer(kind, elapsed, state);
                        measurements
                            .lock()
                            .expect("benchmark measurements")
                            .record_reducer(kind, elapsed);
                    }
                },
                {
                    let measurements = Arc::clone(&measurements);
                    move |elapsed| {
                        measurements
                            .lock()
                            .expect("benchmark measurements")
                            .record_view_build(elapsed);
                    }
                },
                Some({
                    let measurements = Arc::clone(&measurements);
                    move |iteration| {
                        measurements
                            .lock()
                            .expect("benchmark measurements")
                            .record_desktop_iteration(iteration);
                    }
                }),
                |state: &AppState| {
                    state.pipeline_run_phase() == harvester_core::PipelineRunPhase::Idle
                },
            );
            tick_running.store(false, Ordering::Relaxed);
            tick_thread
                .join()
                .map_err(|_| "desktop tick thread panicked")?;
            effect_runner.flush_results().map_err(|e| e.to_string())?;
            drop(effect_runner);
            (
                termination == harvester_ui_bridge::DriverTermination::Clean,
                run_started.elapsed(),
            )
        }
    };

    drop(msg_tx);
    wait_for_cache_writes(&measurements, Duration::from_secs(30))?;

    let report_path = work_dir.join("report.json");
    let report = make_report(
        completed,
        options.host,
        &source_dir,
        &work_dir,
        &report_path,
        held_articles.len(),
        options.llm_latency_ms,
        wall_time,
        &measurements,
    );
    let report_json = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("serialize replay report: {error}"))?;
    fs::write(&report_path, &report_json)
        .map_err(|error| format!("write {}: {error}", report_path.display()))?;
    println!("{report_json}");
    if let Some(reconciliation) = &report.desktop_reconciliation {
        println!(
            "desktop driver phases + idle: {:.1} ms / {:.1} ms driver wall ({:.1}% accounted); {:.1} ms outside driver",
            reconciliation.phase_and_idle_total_ms,
            reconciliation.driver_wall_ms,
            reconciliation.accounted_percent,
            reconciliation.outside_driver_ms
        );
    }

    if !report.completed {
        return Err("replay host did not complete cleanly".into());
    }
    let errors = measurements
        .lock()
        .expect("benchmark measurements")
        .errors()
        .to_vec();
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(report)
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("harvester_batch is two directories below the workspace root")
        .to_path_buf()
}
