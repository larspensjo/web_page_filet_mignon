//! The size of the desktop window: what it starts with, and saving it after a resize.

use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_logging::engine_warn;
use harvester_core::{Msg, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH};
use harvester_io::RuntimeStartup;

const RESIZE_DEBOUNCE: Duration = Duration::from_millis(350);

#[derive(Default)]
struct ResizeDebounceState {
    deadline_ms: AtomicU64,
    logical_width: AtomicI32,
    logical_height: AtomicI32,
    gate: Mutex<()>,
    changed: Condvar,
}

pub(super) fn install_resize_persistence(window: &tauri::WebviewWindow, sender: mpsc::Sender<Msg>) {
    let state = Arc::new(ResizeDebounceState::default());
    let clock = Instant::now();
    let worker_state = Arc::clone(&state);
    thread::spawn(move || {
        let mut guard = worker_state.gate.lock().expect("resize debounce lock");
        loop {
            let deadline_ms = worker_state.deadline_ms.load(Ordering::Acquire);
            if deadline_ms == 0 {
                guard = worker_state
                    .changed
                    .wait(guard)
                    .expect("resize debounce wait");
                continue;
            }
            let now_ms = clock.elapsed().as_millis() as u64;
            if now_ms < deadline_ms {
                let (next, _) = worker_state
                    .changed
                    .wait_timeout(guard, Duration::from_millis(deadline_ms - now_ms))
                    .expect("resize debounce wait timeout");
                guard = next;
                continue;
            }
            if worker_state
                .deadline_ms
                .compare_exchange(deadline_ms, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let _ = sender.send(Msg::DesktopWindowResizeCompleted {
                    inner_width: worker_state.logical_width.load(Ordering::Relaxed),
                    inner_height: worker_state.logical_height.load(Ordering::Relaxed),
                });
            }
        }
    });

    let resize_window = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Resized(size) = event {
            let scale_factor = match resize_window.scale_factor() {
                Ok(scale_factor) => scale_factor,
                Err(error) => {
                    engine_warn!("[desktop-window-size] failed to read scale factor: {error}");
                    return;
                }
            };
            let Some((width, height)) = harvester_ui_bridge::window::logical_inner_size(
                size.width,
                size.height,
                scale_factor,
            ) else {
                engine_warn!(
                    "[desktop-window-size] rejected physical size {}x{} scale_factor={}",
                    size.width,
                    size.height,
                    scale_factor
                );
                return;
            };
            state.logical_width.store(width, Ordering::Relaxed);
            state.logical_height.store(height, Ordering::Relaxed);
            let deadline_ms = (clock.elapsed() + RESIZE_DEBOUNCE).as_millis() as u64;
            state
                .deadline_ms
                .store(deadline_ms.max(1), Ordering::Release);
            state.changed.notify_one();
        }
    });
}

pub(super) fn startup_window_size(runtime: &RuntimeStartup) -> (i32, i32) {
    runtime
        .as_ref()
        .ok()
        .and_then(|s| s.snapshot.desktop_window_size)
        .filter(|(width, height)| {
            *width >= DEFAULT_WINDOW_WIDTH && *height >= DEFAULT_WINDOW_HEIGHT
        })
        .unwrap_or((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT))
}
