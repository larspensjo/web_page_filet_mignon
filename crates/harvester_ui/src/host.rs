//! The desktop host: opens the window, answers the page and runs the connection check.

mod probe_run;
mod session;
mod startup;
mod window_size;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, RwLock};

use chrono::Utc;
use engine_logging::engine_info;
use harvester_core::{IntentContext, IntentEffect, Msg};
use harvester_io::credentials::{read_host_keys, StoredKeyAccess};
use harvester_io::{acquire_lock, RuntimePaths, DESKTOP_LOCK_IDENTITY};
use harvester_ui_bridge::{
    decode_intent, fetch_body as bridge_fetch_body, BodyKey, BodyResponse, BodyTable,
    SnapshotEnvelope, CSP,
};
use probe_run::{run_probe, ProbeMeasurements};
use session::start_driver;
use startup::{prepare_state, read_startup_keys};
use window_size::{install_resize_persistence, startup_window_size};

#[derive(Clone)]
struct HostState {
    sender: mpsc::Sender<Msg>,
    snapshot: Arc<RwLock<Option<SnapshotEnvelope>>>,
    bodies: Arc<RwLock<BodyTable>>,
    highest_emitted: Arc<AtomicU64>,
    highest_acked: Arc<AtomicU64>,
    snapshot_reads: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
    probe_data: Option<Arc<ProbeData>>,
}

#[derive(Default)]
struct ProbeData {
    measurements: Mutex<ProbeMeasurements>,
    changed: Condvar,
}

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, HostState>) -> Option<SnapshotEnvelope> {
    if let Some(probe) = &state.probe_data {
        let _measurements = probe.measurements.lock().expect("probe measurements lock");
        // This counter is the probe's predicate for detecting a newly created page's first read.
        state.snapshot_reads.fetch_add(1, Ordering::Relaxed);
        probe.changed.notify_all();
    }
    state.snapshot.read().expect("snapshot lock").clone()
}

#[tauri::command]
fn dispatch_intent(
    payload: serde_json::Value,
    state: tauri::State<'_, HostState>,
) -> Result<(), String> {
    let raw = serde_json::to_vec(&payload).map_err(|error| error.to_string())?;
    let intent = decode_intent("dispatch_intent", &raw).map_err(|error| error.to_string())?;
    match intent.into_effect(&IntentContext { now: Utc::now() }) {
        IntentEffect::Dispatch(message) => state
            .sender
            .send(message)
            .map_err(|error| error.to_string()),
        IntentEffect::Host(harvester_core::HostAction::CancelArchiveDialog) => Ok(()),
    }
}

#[tauri::command]
fn fetch_body(key: BodyKey, state: tauri::State<'_, HostState>) -> Option<BodyResponse> {
    bridge_fetch_body(&state.bodies.read().expect("body table lock"), key)
}

pub fn run(probe: bool, stored_keys: Option<StoredKeyAccess>) -> Result<(), String> {
    let root = repository_root();
    initialize_logging(&root);
    let paths = runtime_paths(&root);
    if probe {
        engine_info!("[credentials] stored keys not requested");
        let _lock = acquire_lock(&paths.output_dir, DESKTOP_LOCK_IDENTITY, false)?;
        return run_probe(root);
    }
    let _lock =
        acquire_lock(&paths.output_dir, DESKTOP_LOCK_IDENTITY, false).inspect_err(|message| {
            rfd::MessageDialog::new()
                .set_title("Harvester already running")
                .set_description(message)
                .set_level(rfd::MessageLevel::Error)
                .show();
        })?;

    let persistence = paths.read_startup();
    let (width, height) = startup_window_size(&persistence.runtime);
    let (sender, receiver) = mpsc::channel();
    let state = HostState {
        sender: sender.clone(),
        snapshot: Arc::new(RwLock::new(None)),
        bodies: Arc::new(RwLock::new(BodyTable::new())),
        highest_emitted: Arc::new(AtomicU64::new(0)),
        highest_acked: Arc::new(AtomicU64::new(0)),
        snapshot_reads: Arc::new(AtomicU64::new(0)),
        running: Arc::new(AtomicBool::new(true)),
        probe_data: None,
    };
    let (keys, key_status) = read_startup_keys(stored_keys.as_ref(), read_host_keys);
    sender
        .send(key_status)
        .map_err(|_| "desktop startup message channel disconnected".to_owned())?;
    let (app_state, effect_runner) = prepare_state(&paths, persistence, &sender, keys)?;
    let run_state = state.clone();
    let builder = tauri::Builder::default()
        .manage(state.clone())
        .register_uri_scheme_protocol("harvester", move |_context, request| {
            serve_asset(&root.join("frontend").join("dist"), request.uri().path())
        })
        .setup(move |app| {
            let url = "harvester://localhost/index.html"
                .parse()
                .map_err(|error| format!("invalid harvester URL: {error}"))?;
            let window = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::CustomProtocol(url),
            )
            .title("Harvester")
            .inner_size(f64::from(width), f64::from(height))
            .build()?;
            install_resize_persistence(&window, state.sender.clone());
            start_driver(
                app.handle().clone(),
                app_state,
                receiver,
                state.clone(),
                effect_runner,
            );
            Ok(())
        });
    let context = tauri::generate_context!();
    let result = builder
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            dispatch_intent,
            fetch_body
        ])
        .run(context)
        .map_err(|error| error.to_string());
    if !run_state.running.load(Ordering::Relaxed) {
        return Err("Harvester stopped responding — see engine.log".into());
    }
    result
}

fn serve_asset(root: &Path, path: &str) -> tauri::http::Response<Vec<u8>> {
    match harvester_ui_bridge::resolve(root, path)
        .and_then(|asset| std::fs::read(&asset.path).ok().map(|bytes| (asset, bytes)))
    {
        Some((asset, bytes)) => tauri::http::Response::builder()
            .header("content-type", asset.mime)
            .header("content-security-policy", CSP)
            .body(bytes)
            .expect("valid response"),
        None => tauri::http::Response::builder()
            .status(404)
            .header("content-security-policy", CSP)
            .body(b"not found".to_vec())
            .expect("valid response"),
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn runtime_paths(root: &Path) -> RuntimePaths {
    let output = root.join("output");
    RuntimePaths::new(
        output.clone(),
        output.join(".sources.ron"),
        root.join("contexts"),
        root.join("prompts"),
    )
}

fn initialize_logging(root: &Path) {
    let path = root.join("engine.log");
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        engine_logging::initialize_at(path);
    } else {
        engine_logging::initialize_file_only_at(path);
    }
    engine_info!("[ui-host] logging initialized");
}
