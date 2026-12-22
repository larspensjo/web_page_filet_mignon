//! Whole snapshots, in reducer order. A barrier also covers a write already in progress.
use super::{observe_file_write, EffectRunner};
use engine_logging::engine_warn;
use harvester_core::{Msg, SignalOverride};
use std::sync::{mpsc, OnceLock};
use std::time::Instant;

pub(super) enum Command {
    Write(Vec<SignalOverride>),
    Flush(mpsc::Sender<()>),
}

pub(super) type Writer = OnceLock<mpsc::Sender<Command>>;

impl EffectRunner {
    pub(super) fn persist_overrides(&self, entries: Vec<SignalOverride>) {
        let writer = self.override_writer.get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            let replies = self.msg_tx.clone();
            let path = self.paths.signal_candidate_overrides_path.clone();
            let observer = self.file_write_observer.clone();
            #[cfg(any(test, feature = "test-engine-config"))]
            let mut first_delay = self.override_delay;
            std::thread::spawn(move || {
                for command in rx {
                    match command {
                        Command::Flush(done) => {
                            let _ = done.send(());
                        }
                        Command::Write(entries) => {
                            #[cfg(any(test, feature = "test-engine-config"))]
                            std::thread::sleep(std::mem::take(&mut first_delay));
                            let started = Instant::now();
                            let result = crate::save_signal_candidate_overrides(&path, &entries)
                                .map_err(|e| format!("{}: {e}", path.display()));
                            if let Err(error) = &result {
                                // The host may already be draining and no longer reducing replies.
                                engine_warn!("[signal-overrides] write failed: {error}");
                            } else {
                                observe_file_write(&observer, &path, started.elapsed());
                            }
                            let _ = replies.send(Msg::SignalCandidateOverridesSaved { result });
                        }
                    }
                }
            });
            tx
        });
        if writer.send(Command::Write(entries)).is_err() {
            let error = format!(
                "{}: writer stopped",
                self.paths.signal_candidate_overrides_path.display()
            );
            engine_warn!("[signal-overrides] {error}");
            let _ = self
                .msg_tx
                .send(Msg::SignalCandidateOverridesSaved { result: Err(error) });
        }
    }

    pub fn flush_overrides(&self) {
        let Some(writer) = self.override_writer.get() else {
            return;
        };
        let (done, wait) = mpsc::channel();
        if writer.send(Command::Flush(done)).is_err() || wait.recv().is_err() {
            engine_warn!(
                "[signal-overrides] writer stopped during flush of {}",
                self.paths.signal_candidate_overrides_path.display()
            );
        }
    }
}
