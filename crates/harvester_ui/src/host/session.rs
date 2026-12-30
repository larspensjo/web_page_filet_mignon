//! The running desktop: the driver thread, the clock and saving on close.

use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use chrono::Utc;
use engine_logging::{engine_error, engine_warn};
use harvester_core::{update, AppState, Msg};
use harvester_io::EffectRunner;
use harvester_ui_bridge::{DriverTermination, SnapshotEnvelope, SnapshotSignal};

use super::HostState;
use tauri::{Emitter, Manager};

pub(super) fn flush_on_close(runner: &EffectRunner) {
    runner.flush_overrides();
    if let Err(error) = runner.flush_results() {
        engine_error!("[results] desktop close flush failed: {}", error);
    }
    if let Err(error) = runner.flush_runtime_state() {
        engine_warn!("[persist] desktop close flush failed: {}", error);
    }
}

pub(super) fn start_driver(
    app: tauri::AppHandle,
    state: AppState,
    receiver: mpsc::Receiver<Msg>,
    host: HostState,
    effect_runner: EffectRunner,
) {
    let sender = host.sender.clone();
    let running = Arc::clone(&host.running);
    thread::spawn(move || {
        while running.load(Ordering::Relaxed) && sender.send(Msg::tick_at(Utc::now())).is_ok() {
            thread::sleep(Duration::from_millis(75));
        }
    });
    let runner = Arc::new(Mutex::new(effect_runner));
    if let Some(window) = app.get_webview_window("main") {
        let close_runner = Arc::clone(&runner);
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                flush_on_close(&close_runner.lock().expect("effect runner close lock"));
            }
        });
    }
    let driver_host = host.clone();
    let command_app = app.clone();
    let signal_app = app.clone();
    thread::spawn(move || {
        let snapshot = Arc::clone(&driver_host.snapshot);
        let emitted = Arc::clone(&driver_host.highest_emitted);
        let bodies = Arc::clone(&driver_host.bodies);
        let effect_runner = Arc::clone(&runner);
        let reducer_observer = runner
            .lock()
            .expect("effect runner lock")
            .reducer_observer("desktop");
        let result = harvester_ui_bridge::driver::run_driver_with_observers(
            state,
            receiver,
            update,
            move |effects| {
                effect_runner
                    .lock()
                    .expect("effect runner lock")
                    .enqueue(effects)
            },
            move |command| {
                let _ = command_app.emit("harvester://ui-command", command);
            },
            move |signal| match signal {
                SnapshotSignal::Snapshot(envelope) => {
                    emitted.store(envelope.generation, Ordering::Relaxed);
                    *snapshot.write().expect("snapshot lock") = Some(envelope.clone());
                    let _ = signal_app.emit("harvester://snapshot", envelope);
                }
                SnapshotSignal::Fatal { message } => {
                    engine_error!("[ui-host] {message}");
                    driver_host.running.store(false, Ordering::Relaxed);
                    let envelope = SnapshotEnvelope::fatal(
                        emitted.load(Ordering::Relaxed).saturating_add(1),
                        message,
                    );
                    *snapshot.write().expect("snapshot lock") = Some(envelope.clone());
                    let _ = signal_app.emit("harvester://snapshot", envelope);
                }
            },
            bodies,
            {
                let started = std::time::Instant::now();
                move || started.elapsed()
            },
            reducer_observer,
            |_| {},
            None::<fn(harvester_ui_bridge::driver::DriverIterationTiming)>,
            |_| false,
        );
        if result == DriverTermination::Fatal {
            engine_error!("[ui-host] driver terminated fatally");
        }
    });
}
