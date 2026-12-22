use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_logging::{engine_info, engine_warn};
use harvester_core::PersistenceSnapshot;

use crate::{FileWriteObserver, PersistenceWriters};

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(350);
const MAX_FLUSH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug)]
struct PendingSnapshot {
    snapshot: PersistenceSnapshot,
    seq: u64,
    first_enqueued_at: Instant,
    last_updated_at: Instant,
    overwritten_count: u64,
}

struct PendingLinks {
    output: PathBuf,
    url: String,
    links: Vec<harvester_engine::ExtractedLink>,
    observer: Option<FileWriteObserver>,
}

#[derive(Default)]
struct WorkerState {
    pending: Option<PendingSnapshot>,
    links: std::collections::VecDeque<PendingLinks>,
    next_seq: u64,
    flush_through: u64,
    finished_seq: u64,
    shutting_down: bool,
    message_sender: Option<std::sync::mpsc::Sender<harvester_core::Msg>>,
}

pub struct PersistenceWorker {
    state_path: PathBuf,
    pub(crate) writer: Option<Arc<crate::RuntimeStateWriter>>,
    shared: Arc<(Mutex<WorkerState>, Condvar)>,
    join_handle: Option<thread::JoinHandle<()>>,
    pub(crate) source_log: Option<Arc<crate::SourceLog>>,
}

impl PersistenceWorker {
    pub(crate) fn enqueue_links(
        &self,
        output: PathBuf,
        url: String,
        links: Vec<harvester_engine::ExtractedLink>,
        observer: Option<FileWriteObserver>,
    ) {
        if links.is_empty() {
            return;
        }
        let (lock, condvar) = &*self.shared;
        lock.lock()
            .expect("persistence worker lock")
            .links
            .push_back(PendingLinks {
                output,
                url,
                links,
                observer,
            });
        condvar.notify_one();
    }
    pub fn set_message_sender(&self, sender: std::sync::mpsc::Sender<harvester_core::Msg>) {
        self.shared
            .0
            .lock()
            .expect("persistence worker lock")
            .message_sender = Some(sender);
    }
    pub fn new(writers: PersistenceWriters, state_path: PathBuf) -> Self {
        Self::with_file_write_observer(writers, state_path, None)
    }

    pub fn new_with_file_write_observer(
        writers: PersistenceWriters,
        state_path: PathBuf,
        observer: FileWriteObserver,
    ) -> Self {
        Self::with_file_write_observer(writers, state_path, Some(observer))
    }

    fn with_file_write_observer(
        writers: PersistenceWriters,
        state_path: PathBuf,
        observer: Option<FileWriteObserver>,
    ) -> Self {
        let shared = Arc::new((Mutex::new(WorkerState::default()), Condvar::new()));
        let writer = writers.runtime.clone();
        let worker_shared = Arc::clone(&shared);
        let worker_path = state_path.clone();
        let join_handle =
            thread::spawn(move || run_worker(writers, worker_shared, worker_path, observer));
        Self {
            state_path,
            writer,
            shared,
            join_handle: Some(join_handle),
            source_log: None,
        }
    }

    /// Also keep the record of where links came from. Off unless a host asks.
    pub fn with_source_log(mut self, log: Arc<crate::SourceLog>) -> Self {
        self.source_log = Some(log);
        self
    }

    pub fn enqueue(&self, snapshot: PersistenceSnapshot) {
        let (lock, condvar) = &*self.shared;
        let mut state = lock.lock().expect("persistence worker lock");
        state.next_seq = state.next_seq.saturating_add(1);
        let seq = state.next_seq.max(1);
        let now = Instant::now();
        let pending = match state.pending.take() {
            Some(existing) => PendingSnapshot {
                snapshot,
                seq,
                first_enqueued_at: existing.first_enqueued_at,
                last_updated_at: now,
                overwritten_count: existing.overwritten_count.saturating_add(1),
            },
            None => PendingSnapshot {
                snapshot,
                seq,
                first_enqueued_at: now,
                last_updated_at: now,
                overwritten_count: 0,
            },
        };
        engine_info!(
            "[persist] enqueued seq={} overwritten_count={}",
            pending.seq,
            pending.overwritten_count
        );
        state.pending = Some(pending);
        condvar.notify_one();
    }

    /// Bypass the debounce and wait for the latest accepted snapshot, including
    /// a write already in progress. A cancelled close can keep using this worker.
    pub(crate) fn flush(&self) -> std::io::Result<()> {
        self.flush_with_timeout(Duration::from_secs(10))
    }

    fn flush_with_timeout(&self, timeout: Duration) -> std::io::Result<()> {
        let deadline = Instant::now() + timeout;
        let (lock, condvar) = &*self.shared;
        let mut state = lock.lock().expect("persistence worker lock");
        let target = state.next_seq;
        state.flush_through = target;
        condvar.notify_all();
        while state.finished_seq < target {
            if self
                .join_handle
                .as_ref()
                .is_none_or(thread::JoinHandle::is_finished)
            {
                return Err(std::io::Error::other("runtime persistence worker stopped"));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "runtime state flush timed out path={} seq={target}",
                        self.state_path.display()
                    ),
                ));
            }
            state = condvar
                .wait_timeout(state, remaining.min(Duration::from_secs(1)))
                .expect("flush wait")
                .0;
        }
        Ok(())
    }

    pub fn shutdown(&mut self) {
        if self.join_handle.is_none() {
            return;
        }
        {
            let (lock, condvar) = &*self.shared;
            let mut state = lock.lock().expect("persistence worker lock");
            state.shutting_down = true;
            condvar.notify_one();
        }
        if let Some(join_handle) = self.join_handle.take() {
            let _ = join_handle.join();
        }
    }
}

impl Drop for PersistenceWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_worker(
    writers: PersistenceWriters,
    shared: Arc<(Mutex<WorkerState>, Condvar)>,
    state_path: PathBuf,
    observer: Option<FileWriteObserver>,
) {
    let mut last_flush_at = Instant::now();
    loop {
        let (pending, links) = {
            let (lock, condvar) = &*shared;
            let mut state = lock.lock().expect("persistence worker lock");
            loop {
                if !state.links.is_empty() || state.flush_through > state.finished_seq {
                    break;
                }
                match (&state.pending, state.shutting_down) {
                    (None, false) => {
                        state = condvar.wait(state).expect("wait");
                    }
                    (None, true) => return,
                    (Some(_), true) => break,
                    (Some(existing), false) => {
                        let now = Instant::now();
                        let debounce_wait = DEBOUNCE_WINDOW
                            .checked_sub(now.saturating_duration_since(existing.last_updated_at));
                        let max_wait = MAX_FLUSH_INTERVAL
                            .checked_sub(now.saturating_duration_since(last_flush_at));
                        if let (Some(wait), Some(max_wait_remaining)) = (debounce_wait, max_wait) {
                            let sleep_for = wait.min(max_wait_remaining);
                            let (guard, timeout) = condvar
                                .wait_timeout(state, sleep_for)
                                .expect("wait_timeout");
                            state = guard;
                            if !timeout.timed_out() {
                                continue;
                            }
                        }
                        break;
                    }
                }
            }
            // Link arrivals should not defeat snapshot coalescing. Drain them
            // promptly, except when an explicit flush or shutdown is waiting.
            let pending = if !state.links.is_empty()
                && !state.shutting_down
                && state.flush_through <= state.finished_seq
            {
                None
            } else {
                state.pending.take()
            };
            (pending, std::mem::take(&mut state.links))
        };

        // Link effects are FIFO and never coalesced. Publish them before the
        // runtime snapshot captured after those completions, including at shutdown.
        for pending in links {
            crate::article_links::store_observed(
                &pending.output,
                &pending.url,
                &pending.links,
                &pending.observer,
            );
        }

        let Some(pending) = pending else {
            continue;
        };
        let state_write_started = Instant::now();
        engine_info!(
            "[persist] flushing seq={} path={} jobs={} queue_delay_ms={}",
            pending.seq,
            state_path.display(),
            pending.snapshot.completed.len(),
            state_write_started
                .saturating_duration_since(pending.first_enqueued_at)
                .as_millis()
        );
        let sender = shared
            .0
            .lock()
            .expect("persistence worker lock")
            .message_sender
            .clone();
        if let Some(writer) = &writers.runtime {
            if let Err(error) = writer.publish(&pending.snapshot, |notice| {
                if let Some(sender) = &sender {
                    let _ = sender.send(notice.into());
                }
            }) {
                engine_warn!(
                    "[persist] failed to save runtime state {}: {}",
                    state_path.display(),
                    error
                );
            } else {
                observe_write(&observer, &state_path, state_write_started.elapsed());
            }
        } else {
            engine_logging::engine_debug!(
                "[persist] skipping runtime flush path={} seq={}",
                state_path.display(),
                pending.seq
            );
        }
        if let Some(writer) = &writers.blacklist {
            let started = Instant::now();
            if let Err(error) = writer.publish(&pending.snapshot.blacklist, |message| {
                if let Some(sender) = &sender {
                    let _ = sender.send(harvester_core::Msg::BlacklistNotice { message });
                }
            }) {
                engine_warn!("[persist] failed to save blacklist: {error}");
            } else {
                observe_write(&observer, writer.path(), started.elapsed());
            }
        }
        let flush_started = state_write_started;
        let flush_latency_ms = flush_started.elapsed().as_millis();
        engine_info!(
            "[persist] flushed seq={} queue_delay_ms={} flush_latency_ms={} overwritten_count={}",
            pending.seq,
            flush_started
                .saturating_duration_since(pending.first_enqueued_at)
                .as_millis(),
            flush_latency_ms,
            pending.overwritten_count
        );
        if pending.overwritten_count > 0 {
            engine_info!(
                "[persist] coalesced seq={} overwritten_count={}",
                pending.seq,
                pending.overwritten_count
            );
        }
        last_flush_at = Instant::now();
        let (lock, condvar) = &*shared;
        let mut state = lock.lock().expect("persistence worker lock");
        state.finished_seq = pending.seq;
        condvar.notify_all();
    }
}

fn observe_write(observer: &Option<FileWriteObserver>, path: &Path, elapsed: Duration) {
    if let Some(observer) = observer {
        let bytes = std::fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        observer(path, bytes, elapsed);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn enqueue_and_model_completion_do_not_wait_for_an_in_flight_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".harvester_state.ron");
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let gate = std::sync::Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let writer_gate = gate.clone();
        let observer: crate::FileWriteObserver = std::sync::Arc::new(move |_, _, _| {
            let _ = entered_tx.send(());
            let (lock, changed) = &*writer_gate;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = changed.wait(released).unwrap();
            }
        });
        let worker = super::PersistenceWorker::new_with_file_write_observer(
            writers(&path),
            path.clone(),
            observer,
        );
        worker.enqueue(harvester_core::PersistenceSnapshot::capture(
            &harvester_core::AppState::new(),
        ));
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let (messages, replies) = std::sync::mpsc::channel();
        let runner = crate::EffectRunner::new(
            crate::RuntimePaths::with_defaults(dir.path().to_path_buf()),
            messages,
            Box::new(crate::NoOpPlatformHandler),
            Box::new(worker),
        );
        let (done, finished) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            runner.enqueue(vec![
                harvester_core::Effect::PersistRuntimeState {
                    snapshot: harvester_core::PersistenceSnapshot::capture(
                        &harvester_core::AppState::new(),
                    ),
                },
                harvester_core::Effect::RequestLlmCompletion {
                    request_id: 1,
                    prompt_id: harvester_engine::llm::prompt::PromptId::ArticleTriage,
                    prompt_version: None,
                    input_content: "fixture".into(),
                    context: vec![],
                    extra_template_vars: vec![],
                },
            ]);
            done.send(()).unwrap();
            runner
        });
        let responsive = finished
            .recv_timeout(std::time::Duration::from_secs(1))
            .is_ok();
        let reply = replies.recv_timeout(std::time::Duration::from_secs(1));
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        drop(handle.join().unwrap());
        assert!(responsive, "effect loop waited for the persistence worker");
        assert!(matches!(
            reply,
            Ok(harvester_core::Msg::LlmCompleted { request_id: 1, .. })
        ));
    }
    use std::fs;
    use std::path::Path;
    use std::thread;
    use std::time::Duration;

    use harvester_core::{update, Msg};
    use harvester_engine::FetchOutcomeClass;

    use super::*;
    use crate::{load_blacklist, persistence::loaded, read_blacklist, BlacklistRead};

    fn writers(path: &Path) -> PersistenceWriters {
        crate::RuntimePaths::with_defaults(path.parent().unwrap().to_path_buf())
            .read_startup()
            .writers()
    }

    fn state_path(dir: &Path) -> PathBuf {
        dir.join(".harvester_state.ron")
    }

    fn snapshot() -> PersistenceSnapshot {
        PersistenceSnapshot::capture(&harvester_core::AppState::new())
    }

    #[test]
    fn flush_publishes_pending_links_before_returning() {
        let temp = tempfile::tempdir().unwrap();
        let path = state_path(temp.path());
        let worker = PersistenceWorker::new(writers(&path), path.clone());
        let article = "https://example.com/article";
        let target = "https://example.com/link";
        worker.enqueue_links(
            temp.path().to_owned(),
            article.into(),
            vec![harvester_engine::ExtractedLink {
                url: target.into(),
                text: None,
                kind: harvester_engine::LinkKind::Hyperlink,
            }],
            None,
        );
        worker.enqueue(snapshot());
        worker.flush().unwrap();
        assert_eq!(
            crate::load_article_links(temp.path(), article)[0].url,
            target
        );
        assert!(path.exists());
    }

    #[test]
    fn flush_completes_without_a_writer() {
        let temp = tempfile::tempdir().unwrap();
        let path = state_path(temp.path());
        let worker = PersistenceWorker::new(
            PersistenceWriters {
                runtime: None,
                blacklist: None,
            },
            path.clone(),
        );
        worker.enqueue(snapshot());
        worker.flush().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn flush_reports_a_stopped_worker_promptly() {
        let temp = tempfile::tempdir().unwrap();
        let path = state_path(temp.path());
        let mut worker = PersistenceWorker::new(writers(&path), path);
        worker.shutdown();
        worker.enqueue(snapshot());
        let start = Instant::now();
        let error = worker.flush().unwrap_err();
        assert!(error.to_string().contains("worker stopped"));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn flush_times_out_while_a_write_is_blocked() {
        let temp = tempfile::tempdir().unwrap();
        let path = state_path(temp.path());
        let (entered, started) = std::sync::mpsc::channel();
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let blocked = Mutex::new(blocked);
        let observed_path = path.clone();
        let worker = PersistenceWorker::new_with_file_write_observer(
            writers(&path),
            path.clone(),
            Arc::new(move |file, _, _| {
                if file == observed_path {
                    entered.send(()).unwrap();
                    // Safety release also lets the test fail cleanly if the deadline is lost.
                    let _ = blocked.lock().unwrap().recv_timeout(Duration::from_secs(2));
                }
            }),
        );
        worker.enqueue(snapshot());
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        let timeout = Duration::from_millis(40);
        let start = Instant::now();
        let result = worker.flush_with_timeout(timeout);
        let elapsed = start.elapsed();
        let _ = release.send(());
        let error = result.expect_err("blocked runtime write must reach the close deadline");
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(
            elapsed >= timeout && elapsed < Duration::from_secs(1),
            "flush took {elapsed:?}"
        );
        assert!(error.to_string().contains(&path.display().to_string()));
        assert!(error.to_string().contains("seq=1"));
        worker.flush().unwrap();
    }

    #[test]
    fn latest_wins_and_shutdown_flushes_latest_snapshot() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = state_path(temp.path());
        let mut worker = PersistenceWorker::new(writers(&path), path.clone());
        let first_jobs = vec![harvester_core::CompletedJobSnapshot {
            url: "https://example.com/a".to_string(),
            tokens: Some(1),
            bytes: Some(1),
            links: vec![],
            final_url: None,
            fetched_utc: None,
        }];
        let second_jobs = vec![
            first_jobs[0].clone(),
            harvester_core::CompletedJobSnapshot {
                url: "https://example.com/b".to_string(),
                tokens: Some(2),
                bytes: Some(2),
                links: vec![],
                final_url: None,
                fetched_utc: None,
            },
        ];
        let (first_state, _) = update(
            harvester_core::AppState::new(),
            Msg::RestoreCompletedJobs(first_jobs),
        );
        let (second_state, _) = update(
            harvester_core::AppState::new(),
            Msg::RestoreCompletedJobs(second_jobs.clone()),
        );

        worker.enqueue(PersistenceSnapshot::capture(&first_state));
        worker.enqueue(PersistenceSnapshot::capture(&second_state));
        worker.shutdown();

        assert_eq!(loaded(&path).snapshot.jobs, second_jobs);
    }

    #[test]
    fn worker_persists_even_without_explicit_shutdown_once_debounce_elapsed() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = state_path(temp.path());
        let worker = PersistenceWorker::new(writers(&path), path.clone());

        let (state_with_completed, _) = update(
            harvester_core::AppState::new(),
            Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
                url: "https://example.com/x".to_string(),
                tokens: Some(1),
                bytes: Some(1),
                links: vec![],
                final_url: None,
                fetched_utc: None,
            }]),
        );
        let snapshot = PersistenceSnapshot::capture(&state_with_completed);
        worker.enqueue(snapshot);
        thread::sleep(Duration::from_millis(500));

        let completed = loaded(&path).snapshot.jobs;
        assert_eq!(completed.len(), 1);
    }

    #[test]
    fn capture_builds_full_snapshot_from_app_state() {
        let (state, _) = update(
            harvester_core::AppState::new(),
            Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
                url: "https://example.com/x".to_string(),
                tokens: Some(1),
                bytes: Some(1),
                links: vec![],
                final_url: None,
                fetched_utc: None,
            }]),
        );
        let t0 = chrono::DateTime::from_timestamp(0, 0).unwrap();
        let mut blacklist = harvester_core::blacklist::BlacklistState::default();
        blacklist.record_outcome(
            "example.com",
            FetchOutcomeClass::PermanentBlock,
            Some("http status 403"),
            t0,
        );
        let mut state = state;
        state.set_blacklist(blacklist.clone());

        let snapshot = PersistenceSnapshot::capture(&state);
        assert_eq!(snapshot.completed.len(), 1);
        assert_eq!(snapshot.blacklist, blacklist);
    }

    #[test]
    fn unreadable_blacklist_never_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let paths = crate::RuntimePaths::with_defaults(temp.path().to_path_buf());
        let before =
            br#"(domains: {"example.com": (strikes: 3, total_failures: 3, cooldown_streak: 1)})"#;
        fs::write(&paths.blacklist_path, before).unwrap();

        let assert_preserved = |blacklist| {
            let persistence = crate::StartupPersistence {
                runtime: paths.read_runtime(),
                blacklist,
            };
            let mut worker =
                PersistenceWorker::new(persistence.writers(), paths.state_path.clone());
            worker.enqueue(PersistenceSnapshot::capture(
                &harvester_core::AppState::new(),
            ));
            worker.shutdown();
            assert!(
                fs::read(&paths.blacklist_path).unwrap() == before,
                "unreadable start overwrote the domain block list"
            );
            assert!(matches!(
                persistence.blacklist,
                Ok(BlacklistRead::Unreadable { attempts: 3, .. })
            ));
            assert!(
                paths.state_path.exists(),
                "blacklist failure blocked runtime saving"
            );
        };

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let exclusive = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&paths.blacklist_path)
                .unwrap();
            let blacklist = read_blacklist(&paths.blacklist_path, |path| fs::read(path), |_| {});
            drop(exclusive);
            assert_preserved(blacklist);
        }

        let mut delays = Vec::new();
        let blacklist = read_blacklist(
            &paths.blacklist_path,
            |_| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "injected lock",
                ))
            },
            |delay| delays.push(delay),
        );
        assert_eq!(delays, [Duration::from_millis(250), Duration::from_secs(1)]);
        assert_preserved(blacklist);
    }

    #[test]
    fn blacklist_entry_survives_worker_shutdown() {
        let temp = tempfile::tempdir().expect("tempdir");
        let s_path = state_path(temp.path());
        let bl_path = temp.path().join(".domain_blacklist.ron");
        let persistence =
            crate::RuntimePaths::with_defaults(temp.path().to_path_buf()).read_startup();
        assert!(matches!(
            persistence.blacklist,
            Ok(BlacklistRead::Missing(_))
        ));
        let mut worker = PersistenceWorker::new(persistence.writers(), s_path);

        let t0 = chrono::DateTime::from_timestamp(0, 0).unwrap();
        let mut blacklist = harvester_core::blacklist::BlacklistState::default();
        for _ in 0..3 {
            blacklist.record_outcome(
                "example.com",
                FetchOutcomeClass::PermanentBlock,
                Some("http status 403"),
                t0,
            );
        }
        let snapshot = PersistenceSnapshot {
            fetch_time_recovery_done: false,
            job_list_mode: None,
            selected_article_url: None,
            completed: vec![],
            pending_intake: vec![],
            blacklist,
        };
        worker.enqueue(snapshot);
        worker.shutdown();

        let BlacklistRead::Loaded(loaded) = load_blacklist(&bl_path).unwrap() else {
            panic!("worker did not save block list");
        };
        assert!(
            loaded.state.is_blocked("example.com", t0),
            "3-strike entry must survive shutdown and reload"
        );
    }

    #[test]
    fn queued_links_publish_in_order_before_runtime_snapshot_and_shutdown_drains_them() {
        let dir = tempfile::tempdir().unwrap();
        let writes = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let observed = writes.clone();
        let observer: FileWriteObserver =
            Arc::new(move |path, _, _| observed.lock().unwrap().push(path.to_path_buf()));
        let mut worker = PersistenceWorker::new_with_file_write_observer(
            writers(&state_path(dir.path())),
            state_path(dir.path()),
            observer.clone(),
        );
        let url = "https://example.com/article";
        for target in ["https://example.com/first", "https://example.com/latest"] {
            worker.enqueue_links(
                dir.path().to_path_buf(),
                url.into(),
                vec![harvester_engine::ExtractedLink {
                    url: target.into(),
                    text: None,
                    kind: harvester_engine::LinkKind::Hyperlink,
                }],
                Some(observer.clone()),
            );
        }
        let (state, _) = update(
            harvester_core::AppState::new(),
            Msg::RestoreCompletedJobs(vec![harvester_core::CompletedJobSnapshot {
                url: url.into(),
                tokens: None,
                bytes: None,
                links: vec![],
                final_url: None,
                fetched_utc: None,
            }]),
        );
        worker.enqueue(PersistenceSnapshot::capture(&state));
        worker.shutdown();
        assert_eq!(
            crate::load_article_links(dir.path(), url)[0].url,
            "https://example.com/latest"
        );
        assert_eq!(loaded(&state_path(dir.path())).snapshot.jobs.len(), 1);
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 4);
        assert_eq!(writes[0], writes[1]);
        assert_eq!(writes[0].extension().unwrap(), "json");
        assert_eq!(writes[2], state_path(dir.path()));
    }
}
