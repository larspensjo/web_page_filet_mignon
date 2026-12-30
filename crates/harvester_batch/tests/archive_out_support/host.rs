//! The batch host with canned keys and replies, and the faults each mode injects.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use std::{fs, io, thread};

use harvester_batch::{Args, HostServices, InterruptHandler};
use harvester_core::morning_archive::CheckpointWrite;
use harvester_core::{
    AiAvailability, AppState, Effect, Msg, PersistenceSnapshot, RuntimeStateFailure,
};
use harvester_io::archive_publication::PublishStep;
use harvester_io::credentials::{
    decode_blob, CredentialEntry, DecodedBlob, KeyReadOutcome, StoredKeyReads,
};
use harvester_io::host_bootstrap::{
    build_effect_runner_with_provider, llm_quota_limits_from_engine,
};
use harvester_io::{
    load_briefing_checkpoint, load_runtime_state, FileWriteObserver, NoOpPlatformHandler,
    NoOpRuntimePersistenceSink,
};

use super::fixture::damage_checkpoint;
use super::provider::ContractProvider;
use super::{
    CHECKPOINT, HISTORY_SEED, PREPARATION_HOLD, REAPPEARED_HISTORY, SINCE, URL, WATCHDOG_TIMEOUT,
};
use crate::replay_support::routing_canned_provider;

// An extension trait keeps the entire fixture constructor in this test crate.
pub trait ContractFixture {
    fn contract_fixture(args: &Args) -> Self;
}

impl ContractFixture for HostServices {
    fn contract_fixture(args: &Args) -> Self {
        assert!(!args.use_stored_keys);
        assert!(args
            .output_dir
            .join(".harvester-contract-fixture")
            .is_file());
        let mode = std::env::var("HARVESTER_ARCHIVE_CONTRACT_MODE").unwrap();
        let (mode, flush_fails) = match mode.strip_suffix("+flush-failure") {
            Some(primary) => (primary.to_owned(), true),
            None => {
                let flush_fails = mode == "flush-failure";
                (mode, flush_fails)
            }
        };
        let target = args.archive_out.clone().unwrap();
        let checkpoint_path = args.output_dir.join(CHECKPOINT);
        let interrupt = Arc::new(Mutex::new(None::<InterruptHandler>));
        let install_interrupt = Arc::clone(&interrupt);
        let (mode, isolated) = match mode.strip_prefix("isolated-503+") {
            Some(m) => (m.to_owned(), true),
            None => (mode, false),
        };
        let key_mode = mode.clone();
        let routing_mode = mode.clone();
        let (publish_tx, publish_rx) = mpsc::channel();
        let publish_rx = Arc::new(Mutex::new(publish_rx));
        let failing_record_reply = Arc::new(Mutex::new(None::<mpsc::Sender<Msg>>));
        let router_reply = Arc::clone(&failing_record_reply);
        let settled_refusal = Arc::new(Mutex::new(None));
        let on_work_settled = Arc::clone(&settled_refusal);
        let fixed_export = isolated
            || matches!(
                mode.as_str(),
                "http-503" | "triage-http-501" | "outage-retry"
            );
        let services = HostServices::with_adapters(
            move || canned_keys(&key_mode),
            move |paths, args, tx, _keys, defaults, writers| {
                if mode == "runtime-failure" {
                    return Err("fixture effect runner setup failure".to_string());
                }
                assert_ne!(mode, "panic", "fixture unexpected panic");
                if mode.ends_with("-record-failure") {
                    *failing_record_reply.lock().unwrap() = Some(tx.clone());
                }
                if mode == "runtime-recovery-failure" {
                    // The I/O tests cover the failed backup itself. Send its startup outcome
                    // through the host's normal reducer inbox without filesystem permissions.
                    tx.send(Msg::RuntimeStateUnavailable {
                        file: ".harvester_state.ron".into(),
                        cause: RuntimeStateFailure::RecoveryFailed {
                            parse_error: "fixture damaged state".into(),
                            backup_error: "fixture backup refused".into(),
                        },
                    })
                    .unwrap();
                }
                let runtime_refusal = mode.starts_with("runtime-refusal-");
                if runtime_refusal {
                    let seed =
                        load_runtime_state(&paths.output_dir.join(HISTORY_SEED), &paths.output_dir)
                            .unwrap();
                    // Give the run a publishable article while the real writer starts Missing.
                    tx.send(Msg::RestoreCompletedJobs(seed.snapshot.jobs))
                        .unwrap();
                }
                let refuse = matches!(
                    mode.as_str(),
                    "runtime-refusal-before-gate" | "runtime-refusal-after-loop-settles"
                )
                .then(|| {
                    let writer = writers.runtime.as_ref().unwrap().clone();
                    let state_path = paths.state_path.clone();
                    let tx = tx.clone();
                    move || {
                        fs::write(&state_path, REAPPEARED_HISTORY).unwrap();
                        let snapshot = PersistenceSnapshot::capture(&AppState::new());
                        let result =
                            writer.publish(&snapshot, |notice| tx.send(notice.into()).unwrap());
                        assert!(result
                            .unwrap_err()
                            .contains("runtime state appeared after startup"));
                    }
                });
                let before_gate = if mode == "runtime-refusal-after-loop-settles" {
                    *settled_refusal.lock().unwrap() = refuse;
                    None
                } else {
                    refuse
                };
                let (io_tx, io_rx) = mpsc::channel();
                let forward_mode = mode.clone();
                let forward_interrupt = Arc::clone(&interrupt);
                thread::spawn(move || {
                    forward_replies(io_rx, tx, &forward_mode, &forward_interrupt, before_gate)
                });
                let provider = Arc::new(ContractProvider {
                    canned: routing_canned_provider(URL, 5),
                    fail_scoring: mode == "scoring-failure",
                    quota_halt: mode == "quota-halt",
                    cross_budget_on_scoring: mode == "cross-budget",
                    refuse_key: mode == "refused-key",
                    outage: mode == "http-503",
                    invalid_triage: mode == "invalid-triage",
                    article_one_http_error: if isolated {
                        Some(503)
                    } else {
                        match mode.as_str() {
                            "triage-http-400" => Some(400),
                            "triage-http-501" => Some(501),
                            _ => None,
                        }
                    },
                });
                let order = paths.output_dir.join("publication-order");
                let file_observer: Option<FileWriteObserver> =
                    (mode == "observe-order").then(|| {
                        let order = order.clone();
                        let observer: FileWriteObserver = Arc::new(move |path, _, _| {
                            if path.file_name().is_some_and(|name| name == CHECKPOINT) {
                                let since = load_briefing_checkpoint(path);
                                let bytes = fs::read_to_string(path).unwrap();
                                if since.as_deref() != Some(SINCE) {
                                    append_event(&order, "checkpoint");
                                } else if bytes.contains("pending_until_utc: Some(") {
                                    append_event(&order, "intent");
                                }
                            }
                        });
                        observer
                    });
                let (mut runner, config) = if mode == "worker-dies" {
                    use harvester_engine::llm::{LlmCommand, LlmHandle};
                    use harvester_io::host_bootstrap::{
                        effective_model_map, llm_config_with_provider,
                    };
                    let (config, registry) =
                        llm_config_with_provider(paths, args.llm_concurrency, defaults, provider);
                    let (commands, inbox) = mpsc::channel();
                    let (events, replies) = mpsc::channel();
                    thread::spawn(move || {
                        while let Ok(command) = inbox.recv_timeout(Duration::from_secs(10)) {
                            if matches!(command, LlmCommand::Complete(_)) {
                                break;
                            }
                        }
                        drop(events);
                    });
                    let runner = harvester_io::EffectRunner::new_with_llm(
                        paths.clone(),
                        io_tx,
                        LlmHandle::from_channels(commands, replies),
                        config.max_input_bytes,
                        registry,
                        effective_model_map(&config),
                        Box::new(NoOpPlatformHandler),
                        Box::new(harvester_batch::persistence_sink(paths, args, writers)),
                    );
                    (runner, config)
                } else {
                    build_effect_runner_with_provider(
                        paths,
                        io_tx,
                        args.llm_concurrency,
                        defaults,
                        provider,
                        Box::new(NoOpPlatformHandler),
                        if runtime_refusal {
                            // The fixture picks the first save boundary in either order.
                            Box::new(NoOpRuntimePersistenceSink)
                        } else {
                            Box::new(harvester_batch::persistence_sink(paths, args, writers))
                        },
                        file_observer,
                    )
                };
                if mode == "delay-overrides" {
                    runner = runner.with_first_override_delay(Duration::from_millis(450));
                }
                if mode == "cycle-disconnected" || flush_fails {
                    runner = runner.with_result_sink(Box::new(FlushObserver {
                        flag: paths.output_dir.join("flush-called"),
                        fail: flush_fails,
                    }));
                }
                let checkpoint = paths.briefing_checkpoint_path.clone();
                let state_path = paths.state_path.clone();
                let publish_rx = Arc::clone(&publish_rx);
                runner = runner.with_archive_publication_observer(Arc::new(move |step| {
                    if step == PublishStep::Prepared && mode == "slow-preparation" {
                        // Hold the worker past the idle deadline. The host must neither
                        // release publication nor abandon the request during this interval.
                        assert_eq!(
                            publish_rx.lock().unwrap().recv_timeout(PREPARATION_HOLD),
                            Err(mpsc::RecvTimeoutError::Timeout)
                        );
                    }
                    if step == PublishStep::Prepared && mode == "panic-prepared" {
                        panic!("fixture worker stopped before sending its prepared reply");
                    }
                    if step == PublishStep::KeptPrevious && mode == "slow-publication" {
                        thread::sleep(Duration::from_millis(2_750));
                    }
                    if step == PublishStep::ReplacedTarget && mode == "lose-publication-receipt" {
                        panic!("fixture export worker stopped after renaming the target");
                    }
                    if mode
                        .strip_prefix("crash-")
                        .is_some_and(|name| name == format!("{step:?}"))
                    {
                        std::process::exit(91);
                    }
                    if step == PublishStep::CleanedStaleTemps && mode.starts_with("interrupt-") {
                        let handler = interrupt.lock().unwrap();
                        let handler = handler.as_ref().unwrap();
                        handler();
                        if mode == "interrupt-twice" {
                            handler();
                        }
                    }
                    if step == PublishStep::CheckedTarget
                        && matches!(
                            mode.as_str(),
                            "export-failure" | "interrupt-export-failure" | "drop-failure"
                        )
                    {
                        fs::create_dir(&target).unwrap();
                    }
                    if step == PublishStep::ReplacedTarget && mode == "observe-order" {
                        assert_eq!(
                            load_briefing_checkpoint(&checkpoint).as_deref(),
                            Some(SINCE)
                        );
                        append_event(&order, "rename");
                    }
                    if step == PublishStep::ReplacedTarget
                        && mode == "runtime-refusal-after-publication"
                    {
                        fs::copy(
                            &target,
                            state_path.with_file_name("published-archive-bytes"),
                        )
                        .unwrap();
                        fs::write(&state_path, REAPPEARED_HISTORY).unwrap();
                    }
                }));
                Ok((
                    runner,
                    Some(llm_quota_limits_from_engine(&config.quotas)),
                    AiAvailability::Available,
                ))
            },
            move |handler| *install_interrupt.lock().unwrap() = Some(handler),
        );
        let services = if routing_mode == "carry-retry" {
            services.with_archive_clock(|| "2026-09-24T12:00:00Z".parse().unwrap())
        } else if routing_mode == "replay-carry" {
            services.with_archive_clock(|| "2026-09-29T12:00:00Z".parse().unwrap())
        } else if fixed_export {
            services.with_archive_clock(|| "2026-09-21T12:00:00Z".parse().unwrap())
        } else {
            services
        };
        services
            .with_watchdog_timeout(WATCHDOG_TIMEOUT)
            .with_morning_work_settled(move || {
                if let Some(refuse) = on_work_settled.lock().unwrap().take() {
                    refuse();
                }
            })
            .with_effect_router(move |runner, effects| {
                if routing_mode == "slow-preparation"
                    && effects
                        .iter()
                        .any(|effect| matches!(effect, Effect::PublishPreparedArchive { .. }))
                {
                    let _ = publish_tx.send(());
                }
                let effects = effects
                    .into_iter()
                    .filter(|effect| {
                        let Effect::SavePortfolioRecord {
                            save_id,
                            record,
                            checkpoint,
                            ..
                        } = effect
                        else {
                            return true;
                        };
                        let damage = match routing_mode.as_str() {
                            "damage-before-intent" => record.pending_until_utc.is_some(),
                            "damage-before-completion" => {
                                matches!(checkpoint, CheckpointWrite::Set(_))
                            }
                            _ => false,
                        };
                        if damage {
                            let damaged = damage_checkpoint(&checkpoint_path);
                            fs::write(
                                checkpoint_path.with_file_name("damaged-checkpoint-bytes"),
                                damaged,
                            )
                            .unwrap();
                        }
                        let fail = match routing_mode.as_str() {
                            "startup-record-failure" => {
                                *checkpoint == CheckpointWrite::Unchanged
                                    && record.pending_until_utc.is_none()
                            }
                            "intent-record-failure" => record.pending_until_utc.is_some(),
                            "completion-record-failure" => {
                                matches!(checkpoint, CheckpointWrite::Set(_))
                            }
                            _ => false,
                        };
                        if fail {
                            router_reply
                                .lock()
                                .unwrap()
                                .as_ref()
                                .unwrap()
                                .send(Msg::PortfolioRecordSaved {
                                    save_id: *save_id,
                                    result: Err("fixture checkpoint write failure".into()),
                                })
                                .unwrap();
                        }
                        !fail
                    })
                    .collect();
                runner.enqueue(effects);
            })
    }
}

fn canned_keys(mode: &str) -> StoredKeyReads {
    let openai = match mode {
        "missing-key" => KeyReadOutcome::NotFound,
        "empty-key" => KeyReadOutcome::Empty,
        "unreadable-key" => KeyReadOutcome::Unreadable {
            entry: CredentialEntry::OpenAi,
        },
        _ => {
            let DecodedBlob::Key {
                key,
                chars,
                encoding,
            } = decode_blob(b"canned-fixture")
            else {
                unreachable!()
            };
            KeyReadOutcome::Found {
                key,
                chars,
                encoding,
            }
        }
    };
    StoredKeyReads {
        openai,
        brave: KeyReadOutcome::NotFound,
    }
}

fn forward_replies(
    rx: mpsc::Receiver<Msg>,
    tx: mpsc::Sender<Msg>,
    mode: &str,
    interrupt: &Mutex<Option<InterruptHandler>>,
    mut before_gate: Option<impl FnOnce()>,
) {
    for msg in rx {
        if mode == "startup-disconnected"
            || (mode == "cycle-disconnected" && matches!(msg, Msg::PollStarted { .. }))
            || (mode == "close-success" && matches!(msg, Msg::BatchArchivePublished { .. }))
        {
            return;
        }
        let msg = match (mode, msg) {
            ("processing-fails", Msg::ProcessingConfigurationLoaded { request_id, .. }) => {
                Msg::ProcessingConfigurationFailed {
                    request_id,
                    reason: "missing context".into(),
                }
            }
            ("startup-watchdog", Msg::LlmMetadataLoaded { .. })
            | ("drop-prepared", Msg::BatchArchivePrepared { .. })
            | ("drop-success", Msg::BatchArchivePublished { .. })
            | ("drop-failure", Msg::BatchArchivePublicationFailed { .. }) => continue,
            (
                "export-failure" | "quota-halt",
                Msg::SavedArticlesLoaded {
                    request_id,
                    mut articles,
                },
            ) => {
                articles.push(harvester_engine::WindowArticle {
                    url: "https://carry-over.synthetic/unfinished".into(),
                    content_hash: "unfinished-fixture".into(),
                    source_title: Some("Unfinished article".into()),
                    fetched_utc: Some("2026-09-20T09:15:00Z".into()),
                });
                Msg::SavedArticlesLoaded {
                    request_id,
                    articles,
                }
            }
            (_, msg) => msg,
        };
        if (mode == "interrupt-before" && matches!(msg, Msg::PollStarted { .. }))
            || (mode == "interrupt-prepared" && matches!(msg, Msg::BatchArchivePrepared { .. }))
        {
            interrupt.lock().unwrap().as_ref().unwrap()();
        }
        if matches!(msg, Msg::AllSourcesPollEnded) {
            if let Some(refuse) = before_gate.take() {
                refuse();
            }
        }
        if tx.send(msg).is_err() {
            return;
        }
    }
}

fn append_event(path: &Path, event: &str) {
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    writeln!(file, "{event}").unwrap();
}

struct FlushObserver {
    flag: PathBuf,
    fail: bool,
}

impl harvester_io::result_sink::ResultSink for FlushObserver {
    fn enqueue(&self, _: Vec<harvester_core::SavedResult>) {}

    fn flush(&self) -> io::Result<()> {
        fs::write(&self.flag, b"flush")?;
        if self.fail {
            Err(io::Error::other("fixture results flush failure"))
        } else {
            Ok(())
        }
    }

    fn request_flush(&self) -> io::Result<()> {
        Ok(())
    }
}
