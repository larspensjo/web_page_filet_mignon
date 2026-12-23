//! The private record of where every link came from and what became of it.
//!
//! One JSON object per line, appended to a monthly file in the output folder.
//! A thread of its own does the writing, so neither the reducer's effects nor
//! the poll wait for the disk. The record never stops a run: a line that
//! cannot be written is logged and dropped.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use engine_logging::{engine_info, engine_warn};
use harvester_core::{ActivityRecord, DownloadOutcome, IntakeOrigin, RunEndOutcome};
use harvester_engine::{
    normalize_url_for_dedupe, LinkOffer, OfferedLink, SourceConfig, SourceId, SourceKind,
    SourcePollResult,
};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{load_sources, RuntimePaths, SourceRegistryLoad};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Morning,
    Plain,
    Desktop,
}

/// Whether the source answered the request at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PollRequest {
    Accepted,
    Refused,
    Skipped,
}

/// The poll worker's view of the record. It keeps the name of the run it
/// started in, because a poll can outlast its run.
pub(crate) struct PollLog {
    log: Arc<SourceLog>,
    run: String,
}

impl PollLog {
    pub(crate) fn new(log: Arc<SourceLog>) -> Self {
        let run = log.current_run();
        Self { log, run }
    }

    pub(crate) fn answered(
        &self,
        source_id: &SourceId,
        kind: SourceKind,
        trial: bool,
        result: &SourcePollResult,
    ) {
        self.log.record_poll(
            &self.run,
            &PollRecord {
                readable: Some(true),
                returned: result.parsed,
                repeats: result.dedup_filtered,
                too_old: result.too_old,
                links: &result.links,
                ..PollRecord::new(source_id, kind, trial, PollRequest::Accepted)
            },
        );
    }

    /// The request was accepted, and for a search paid for, but the answer was no use.
    pub(crate) fn unreadable(
        &self,
        source_id: &SourceId,
        kind: SourceKind,
        trial: bool,
        reason: &str,
    ) {
        self.log.record_poll(
            &self.run,
            &PollRecord {
                readable: Some(false),
                reason: Some(reason),
                ..PollRecord::new(source_id, kind, trial, PollRequest::Accepted)
            },
        );
    }

    pub(crate) fn unanswered(
        &self,
        source_id: &SourceId,
        kind: SourceKind,
        trial: bool,
        request: PollRequest,
        reason: &str,
    ) {
        self.log.record_poll(
            &self.run,
            &PollRecord {
                reason: Some(reason),
                ..PollRecord::new(source_id, kind, trial, request)
            },
        );
    }
}

struct PollRecord<'a> {
    source_id: &'a SourceId,
    kind: SourceKind,
    trial: bool,
    request: PollRequest,
    /// `None` when there was no answer to read.
    readable: Option<bool>,
    reason: Option<&'a str>,
    returned: usize,
    repeats: usize,
    too_old: usize,
    links: &'a [OfferedLink],
}

impl<'a> PollRecord<'a> {
    fn new(source_id: &'a SourceId, kind: SourceKind, trial: bool, request: PollRequest) -> Self {
        Self {
            source_id,
            kind,
            trial,
            request,
            readable: None,
            reason: None,
            returned: 0,
            repeats: 0,
            too_old: 0,
            links: &[],
        }
    }
}

/// How a morning run ended, as its result line reports it.
#[derive(Debug, Clone, Default)]
pub struct MorningEnd {
    pub status: String,
    pub reason: Option<String>,
    pub since_utc: Option<DateTime<Utc>>,
    pub until_utc: Option<DateTime<Utc>>,
}

enum Command {
    Line { at: DateTime<Utc>, line: Value },
    RunStart { at: DateTime<Utc>, run: String },
    Flush(mpsc::Sender<()>),
}

#[derive(Default)]
struct CurrentRun {
    name: Option<String>,
    ended: bool,
}

pub struct SourceLog {
    kind: RunKind,
    /// Tells apart processes whose own run numbers all start at 1.
    process: String,
    current: Mutex<CurrentRun>,
    commands: Mutex<Option<mpsc::Sender<Command>>>,
    writer: Option<thread::JoinHandle<()>>,
}

impl SourceLog {
    pub fn start(paths: &RuntimePaths, kind: RunKind, commit: Option<String>) -> Arc<Self> {
        let (commands, inbox) = mpsc::channel();
        let mut writer = Writer {
            output_dir: paths.output_dir.clone(),
            sources_path: paths.sources_path.clone(),
            contexts_dir: paths.contexts_dir.clone(),
            kind,
            commit,
            open: None,
        };
        let handle = thread::spawn(move || {
            for command in inbox {
                writer.handle(command);
            }
        });
        Arc::new(Self {
            kind,
            process: format!(
                "{}-{}",
                Utc::now().format("%Y%m%dT%H%M%S%.9fZ"),
                std::process::id()
            ),
            current: Mutex::default(),
            commands: Mutex::new(Some(commands)),
            writer: Some(handle),
        })
    }

    fn current_run(&self) -> String {
        self.lock_current()
            .name
            .clone()
            .unwrap_or_else(|| format!("{}-0", self.process))
    }

    /// Write what the reducer decided. A morning run's end waits for
    /// [`Self::end_morning`], because only the host knows its result.
    pub(crate) fn record(&self, records: Vec<ActivityRecord>) {
        for record in records {
            match record {
                ActivityRecord::RunStarted { run_id } => {
                    let run = format!("{}-{run_id}", self.process);
                    *self.lock_current() = CurrentRun {
                        name: Some(run.clone()),
                        ended: false,
                    };
                    self.send(Command::RunStart {
                        at: Utc::now(),
                        run,
                    });
                }
                ActivityRecord::RunEnded { outcome, .. } => {
                    if self.kind != RunKind::Morning {
                        self.end_run(json!({ "outcome": outcome }));
                    }
                }
                ActivityRecord::Intake { origin, links } => {
                    let source = match &origin {
                        IntakeOrigin::Source(id) => Some(id.as_str()),
                        IntakeOrigin::EarlierRun => None,
                    };
                    for (url, outcome) in links {
                        self.line(json!({
                            "line": "intake",
                            "source": source,
                            "from_earlier_run": source.is_none(),
                            "key": normalize_url_for_dedupe(&url),
                            "url": url,
                            "outcome": outcome,
                        }));
                    }
                }
                ActivityRecord::Download {
                    url,
                    final_url,
                    outcome,
                } => {
                    let (outcome, words, reason) = match outcome {
                        DownloadOutcome::Saved { words } => ("saved", words, None),
                        DownloadOutcome::Failed { reason } => ("failed", None, Some(reason)),
                        DownloadOutcome::Cancelled => ("cancelled", None, None),
                        DownloadOutcome::Deferred => ("deferred", None, None),
                    };
                    let stored = final_url.as_deref().unwrap_or(&url);
                    self.line(json!({
                        "line": "download",
                        "key": normalize_url_for_dedupe(&url),
                        "archive_key": harvester_engine::archive_url_key(stored),
                        "url": url,
                        "final_url": final_url,
                        "outcome": outcome,
                        "words": words,
                        "reason": reason,
                    }));
                }
                ActivityRecord::Text {
                    url,
                    usable,
                    reasons,
                } => self.line(json!({
                    "line": "text",
                    "key": normalize_url_for_dedupe(&url),
                    "archive_key": harvester_engine::archive_url_key(&url),
                    "url": url,
                    "outcome": if usable { "usable" } else { "excluded" },
                    "reasons": reasons,
                })),
            }
        }
    }

    /// Record how a morning run ended. Does nothing if no run was started.
    pub fn end_morning(&self, end: &MorningEnd) {
        let outcome = match (end.status.as_str(), end.reason.as_deref()) {
            ("exported" | "nothing_new", _) => RunEndOutcome::Finished,
            (_, Some("interrupted")) => RunEndOutcome::Stopped,
            _ => RunEndOutcome::Failed,
        };
        self.end_run(json!({
            "outcome": outcome,
            "status": end.status,
            "reason": end.reason,
            "since_utc": end.since_utc.map(harvester_engine::format_archive_timestamp),
            "until_utc": end.until_utc.map(harvester_engine::format_archive_timestamp),
        }));
    }

    fn end_run(&self, mut line: Value) {
        let run = {
            let mut current = self.lock_current();
            if current.name.is_none() || std::mem::replace(&mut current.ended, true) {
                return;
            }
            current.name.clone().unwrap_or_default()
        };
        line["line"] = json!("run_end");
        self.line_for(&run, line);
    }

    fn record_poll(&self, run: &str, poll: &PollRecord) {
        let count = |offer| poll.links.iter().filter(|link| link.offer == offer).count();
        self.line_for(
            run,
            json!({
                "line": "poll",
                "source": poll.source_id,
                "kind": poll.kind,
                "trial": poll.trial,
                "request": poll.request,
                "answer": poll.readable.map(|read| if read { "read" } else { "unreadable" }),
                "reason": poll.reason,
                "returned": poll.returned,
                "repeats": poll.repeats,
                "too_old": poll.too_old,
                "held_back": count(LinkOffer::HeldBack),
                "trial_links": count(LinkOffer::Trial),
                "passed_on": count(LinkOffer::PassedOn),
            }),
        );
        for link in poll.links {
            self.line_for(
                run,
                json!({
                    "line": "link",
                    "source": poll.source_id,
                    "key": normalize_url_for_dedupe(&link.url),
                    "url": link.url,
                    "title": link.title,
                    "published": link.published,
                    "updated": link.updated,
                    "outcome": link.offer,
                }),
            );
        }
    }

    /// Wait until everything recorded so far has been handed to the disk.
    pub fn flush(&self) -> io::Result<()> {
        let (done, wait) = mpsc::channel();
        self.send(Command::Flush(done));
        wait.recv_timeout(FLUSH_TIMEOUT)
            .map_err(|error| io::Error::other(format!("source record flush: {error}")))
    }

    fn line(&self, line: Value) {
        self.line_for(&self.current_run(), line);
    }

    fn line_for(&self, run: &str, mut line: Value) {
        line["run"] = json!(run);
        self.send(Command::Line {
            at: Utc::now(),
            line,
        });
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &*self.commands.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = commands.send(command);
        }
    }

    fn lock_current(&self) -> std::sync::MutexGuard<'_, CurrentRun> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for SourceLog {
    fn drop(&mut self) {
        // Closing the channel lets the writer finish what is queued.
        self.commands
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

struct Writer {
    output_dir: PathBuf,
    sources_path: PathBuf,
    contexts_dir: PathBuf,
    kind: RunKind,
    commit: Option<String>,
    open: Option<(PathBuf, File)>,
}

impl Writer {
    fn handle(&mut self, command: Command) {
        match command {
            Command::Line { at, line } => self.append(at, line),
            Command::RunStart { at, run } => {
                let line = self.run_start(&run);
                self.append(at, line);
            }
            Command::Flush(done) => {
                let _ = done.send(());
            }
        }
    }

    fn append(&mut self, at: DateTime<Utc>, mut line: Value) {
        line["at"] = json!(at.to_rfc3339_opts(SecondsFormat::Millis, true));
        let path = self.output_dir.join(source_log_filename(at));
        if let Err(error) = self.try_append(&path, format!("{line}\n").as_bytes()) {
            self.open = None;
            let text = |name: &str| line[name].as_str().unwrap_or("-").to_owned();
            engine_warn!(
                "[source-record] path={} line={} source={} url={} not written: {error}",
                path.display(),
                text("line"),
                text("source"),
                text("url")
            );
        }
    }

    fn try_append(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if self.open.as_ref().is_none_or(|(open, _)| open != path) {
            self.open = Some((path.to_owned(), open_for_append(path)?));
        }
        let (_, file) = self.open.as_mut().expect("record file was just opened");
        file.write_all(bytes)
    }

    fn run_start(&self, run: &str) -> Value {
        let (sources, problem) = match load_sources(&self.sources_path) {
            SourceRegistryLoad::Loaded(loaded) => {
                let sources: Vec<_> = loaded
                    .registry
                    .sources
                    .iter()
                    .filter(|source| source.enabled)
                    .map(|source| {
                        json!({
                            "id": source.id,
                            "kind": source.source_type.kind(),
                            "trial": source.max_urls_per_poll == Some(0),
                            "fingerprint": source_fingerprint(source),
                        })
                    })
                    .collect();
                (Some(sources), None)
            }
            SourceRegistryLoad::Missing => (None, Some("missing".to_string())),
            SourceRegistryLoad::Unreadable { error } => (None, Some(error)),
        };
        engine_info!(
            "[source-record] run={run} started sources={}",
            sources.as_ref().map_or(0, Vec::len)
        );
        json!({
            "line": "run_start",
            "run": run,
            "kind": self.kind,
            "commit": self.commit,
            "contexts": folder_fingerprint(&self.contexts_dir),
            "sources": sources,
            "source_list_problem": problem,
        })
    }
}

fn source_log_filename(at: DateTime<Utc>) -> String {
    format!(".source_log-{}.jsonl", at.format("%Y-%m"))
}

fn open_for_append(path: &Path) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    // A process that died mid-line must not swallow the next one as well.
    if file.seek(SeekFrom::End(0))? > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            file.write_all(b"\n")?;
        }
    }
    Ok(file)
}

fn short_hash(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Changes when any setting of the source does. Settings left out are ignored,
/// so a setting added by a later version does not make every source look changed.
/// The description is only a note, so it does not count.
pub fn source_fingerprint(source: &SourceConfig) -> String {
    fn without_nulls(value: Value) -> Value {
        match value {
            Value::Object(map) => map
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, value)| (key, without_nulls(value)))
                .collect(),
            other => other,
        }
    }
    let mut settings = without_nulls(serde_json::to_value(source).unwrap_or_default());
    if let Some(settings) = settings.as_object_mut() {
        settings.remove("description");
    }
    let mut hasher = Sha256::new();
    hasher.update(settings.to_string());
    short_hash(hasher)
}

/// One value for the names and contents of the files directly in a folder.
fn folder_fingerprint(folder: &Path) -> Option<String> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    let mut hasher = Sha256::new();
    for path in files {
        let content = std::fs::read(&path).ok()?;
        hasher.update(path.file_name()?.as_encoded_bytes());
        hasher.update([0]);
        hasher.update((content.len() as u64).to_le_bytes());
        hasher.update(content);
    }
    Some(short_hash(hasher))
}

#[cfg(test)]
mod tests;
