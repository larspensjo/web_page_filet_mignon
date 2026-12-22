use super::*;
use crate::fixture_support::ManualPreTriageDecisions;
use crate::morning_archive::*;
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const A: &str = r"C:\Portfolio\Archive.md";
const B: &str = r"C:\Portfolio\Other.md";
const START: &str = "2026-10-03T06:00:00.123456Z";
const DESKTOP: &str = "2026-10-03T07:00:00Z";
const LAST: &str = "2026-10-03T10:00:00Z";
const PENDING: &str = "2026-10-03T11:00:00Z";

fn date(raw: &str) -> DateTime<Utc> {
    raw.parse().unwrap()
}

fn key(path: &str) -> String {
    target_key(Path::new(path))
}

fn persisted(target: &str, record: PortfolioRecord) -> BriefingCheckpoint {
    BriefingCheckpoint {
        since_utc: Some(DESKTOP.into()),
        portfolio: [(key(target), record)].into(),
    }
}

fn record(start: &str, last: Option<&str>, pending: Option<&str>) -> PortfolioRecord {
    PortfolioRecord {
        window_start_utc: Some(date(start)),
        last_archive_until_utc: last.map(date),
        pending_until_utc: pending.map(date),
        ..Default::default()
    }
}

fn sidecar(until: &str) -> SidecarObservation {
    SidecarObservation::Parsed(Some(date(until)))
}

fn observation(sidecar: SidecarObservation, index: Option<ArchiveIndex>) -> TargetObservation {
    TargetObservation {
        sidecar,
        archive: index.map_or(ObservedArchive::Absent, |index| ObservedArchive::Present {
            stamp: Some(ArchiveFileStamp {
                len: 42,
                modified: UNIX_EPOCH,
            }),
            index,
        }),
    }
}

fn windowed(since: &str, until: &str) -> ArchiveIndex {
    ArchiveIndex::Schema2 {
        window_since_utc: Some(date(since)),
        window_until_utc: Some(date(until)),
        fetched_from: None,
        fetched_to: None,
    }
}

#[test]
fn seeded_start_keeps_unconfirmed_archive_aside() {
    for desktop in [LAST, PENDING] {
        let checkpoint = BriefingCheckpoint {
            since_utc: Some(desktop.into()),
            ..Default::default()
        };
        for mark in [
            SidecarObservation::Missing,
            SidecarObservation::Parsed(None),
        ] {
            let seen = observation(mark, Some(windowed(START, LAST)));
            let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
            assert_eq!(
                resolved.disposition,
                PreviousArchiveDisposition::KeepAside,
                "seeded window start authorized replacement"
            );
            assert_eq!(resolved.since_utc, date(desktop));
            assert_eq!(resolved.record.consumer_confirmed_until_utc, None);
        }
    }
}

#[test]
fn valid_confirmation_permits_replacement() {
    let checkpoint = persisted(
        A,
        PortfolioRecord {
            confirmation_tracked: true,
            ..record(START, Some(LAST), None)
        },
    );
    let seen = observation(sidecar(LAST), Some(windowed(START, LAST)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert!(matches!(
        resolved.disposition,
        PreviousArchiveDisposition::Replace { .. }
    ));
    assert_eq!(
        resolved.record.consumer_confirmed_until_utc,
        Some(date(LAST))
    );
}

#[test]
fn confirmation_survives_restart_after_seeding() {
    let mut checkpoint = BriefingCheckpoint {
        since_utc: Some(LAST.into()),
        ..Default::default()
    };
    let archive = Some(windowed(START, LAST));
    let fixture = Fixture::selected_at(LAST);
    let (state, startup) = set_up(
        metadata_replies(fixture.hydrate()),
        checkpoint.clone(),
        observation(SidecarObservation::Missing, archive),
        true,
    );
    assert!(!state.batch_archive_window_ready());
    let state = ready_after_setup(state, &startup, &fixture.articles, LAST, |effects| {
        apply_portfolio_writes(&mut checkpoint, effects)
    });
    let seeded = &checkpoint.portfolio[&key(A)];
    assert!(seeded.confirmation_tracked);
    assert_eq!(seeded.consumer_confirmed_until_utc, None);
    let (_, publication) = export(state, date(PENDING));
    assert!(matches!(
        publication,
        Effect::ArchiveRequested {
            external: Some(ExternalArchiveTarget {
                disposition: PreviousArchiveDisposition::KeepAside,
                ..
            }),
            ..
        }
    ));

    let (_, startup) = set_up(
        metadata_replies(Fixture::selected().hydrate()),
        checkpoint.clone(),
        observation(sidecar(LAST), archive),
        false,
    );
    apply_portfolio_writes(&mut checkpoint, &startup);
    assert_eq!(
        checkpoint.portfolio[&key(A)].consumer_confirmed_until_utc,
        Some(date(LAST))
    );

    let persisted = serde_json::to_string(&checkpoint).unwrap();
    let restarted: BriefingCheckpoint = serde_json::from_str(&persisted).unwrap();
    let seen = observation(SidecarObservation::Parsed(None), archive);
    let resolved = resolve_window(&restarted, &key(A), &seen, now()).unwrap();
    assert!(matches!(
        resolved.disposition,
        PreviousArchiveDisposition::Replace { .. }
    ));
}

#[test]
fn null_sidecar_keeps_recorded_confirmation() {
    let durable = PortfolioRecord {
        consumer_confirmed_until_utc: Some(date(LAST)),
        confirmation_tracked: true,
        ..record(LAST, Some(LAST), None)
    };
    let seen = observation(
        SidecarObservation::Parsed(None),
        Some(windowed(START, LAST)),
    );
    let resolved = resolve_window(&persisted(A, durable), &key(A), &seen, now()).unwrap();
    assert_eq!(
        resolved.record.consumer_confirmed_until_utc,
        Some(date(LAST)),
        "null sidecar removed recorded confirmation"
    );
}

#[test]
fn equal_or_older_sidecar_supplies_missing_evidence() {
    for mark in [DESKTOP, START] {
        let checkpoint = persisted(A, record(DESKTOP, Some(LAST), None));
        let seen = observation(sidecar(mark), None);
        let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
        assert_eq!(resolved.record.window_start_utc, Some(date(DESKTOP)));
        assert_eq!(
            resolved.record.consumer_confirmed_until_utc,
            Some(date(mark))
        );
    }
}

#[test]
fn sidecar_beyond_last_archive_records_no_confirmation() {
    // Even an equal or older sidecar cannot bypass the evidence cap.
    for start in [START, PENDING, "2026-10-03T11:30:00Z"] {
        let checkpoint = persisted(A, record(start, Some(LAST), None));
        let seen = observation(sidecar(PENDING), Some(windowed(START, LAST)));
        let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
        assert_eq!(resolved.record.consumer_confirmed_until_utc, None);
    }
}

#[test]
fn future_or_unparseable_sidecar_records_no_confirmation() {
    let checkpoint = BriefingCheckpoint {
        since_utc: Some(LAST.into()),
        ..Default::default()
    };
    for mark in [
        sidecar("2026-10-03T13:00:00Z"),
        SidecarObservation::Unparseable,
    ] {
        let seen = observation(mark, Some(windowed(START, LAST)));
        let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
        assert_eq!(resolved.record.consumer_confirmed_until_utc, None);
        assert_eq!(resolved.disposition, PreviousArchiveDisposition::KeepAside);
    }
}

#[test]
fn reconciled_publication_is_not_confirmation() {
    let checkpoint = persisted(
        A,
        PortfolioRecord {
            pending_until_utc: Some(date(PENDING)),
            pending_under_tracking: true,
            ..Default::default()
        },
    );
    let seen = observation(SidecarObservation::Missing, Some(windowed(START, PENDING)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert_eq!(resolved.record.last_archive_until_utc, Some(date(PENDING)));
    assert_eq!(resolved.checkpoint_advance, Some(date(PENDING)));
    assert_eq!(resolved.since_utc, date(PENDING));
    assert_eq!(resolved.record.consumer_confirmed_until_utc, None);
    assert_eq!(resolved.disposition, PreviousArchiveDisposition::KeepAside);
}

#[test]
fn older_build_intent_reconciled_does_not_complete_migration() {
    let checkpoint = persisted(A, pre_tracking_record(Some(PENDING)));
    let seen = observation(sidecar(PENDING), Some(windowed(START, PENDING)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert!(
        !resolved.record.confirmation_tracked,
        "publication started by an older build completed the migration"
    );
    assert_eq!(resolved.record.pending_until_utc, None);
    assert!(!resolved.record.pending_under_tracking);
    assert_eq!(resolved.record.last_archive_until_utc, Some(date(PENDING)));
    assert_eq!(
        resolved.record.consumer_confirmed_until_utc,
        Some(date(PENDING))
    );
    assert_eq!(resolved.disposition, PreviousArchiveDisposition::KeepAside);
}

fn pre_tracking_record(pending: Option<&str>) -> PortfolioRecord {
    serde_json::from_value(serde_json::json!({
        "confirmed_until_utc": START,
        "last_archive_until_utc": LAST,
        "pending_until_utc": pending,
    }))
    .unwrap()
}

#[test]
fn older_build_strips_tracking_and_the_next_publication_keeps_aside_again() {
    let mut checkpoint = persisted(
        A,
        PortfolioRecord {
            confirmation_tracked: true,
            ..record(START, Some(LAST), None)
        },
    );
    let seen = observation(sidecar(LAST), Some(windowed(START, LAST)));
    let confirmed = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert!(matches!(
        confirmed.disposition,
        PreviousArchiveDisposition::Replace { .. }
    ));
    // Emulate the older serialization shape after it edits the record.
    let mut old = serde_json::to_value(confirmed.record).unwrap();
    let fields = old.as_object_mut().unwrap();
    fields.remove("confirmation_tracked");
    fields.remove("pending_under_tracking");
    fields.remove("consumer_confirmed_until_utc");
    checkpoint
        .portfolio
        .insert(key(A), serde_json::from_value(old).unwrap());
    // The sidecar supplies fresh evidence, but the record has to migrate again.
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert_eq!(
        resolved.record.consumer_confirmed_until_utc,
        Some(date(LAST))
    );
    assert_eq!(resolved.disposition, PreviousArchiveDisposition::KeepAside);
}

#[test]
fn legacy_archive_replaces_only_on_sidecar_not_earlier_than_fetched_to() {
    let checkpoint = persisted(
        A,
        PortfolioRecord {
            confirmation_tracked: true,
            consumer_confirmed_until_utc: Some(date(PENDING)),
            ..record(PENDING, Some(PENDING), None)
        },
    );
    for index in [
        ArchiveIndex::Schema1 {
            fetched_from: Some(date(START)),
            fetched_to: Some(date(LAST)),
        },
        ArchiveIndex::Schema2 {
            window_since_utc: None,
            window_until_utc: None,
            fetched_from: Some(date(START)),
            fetched_to: Some(date(LAST)),
        },
    ] {
        for (mark, replace) in [
            (SidecarObservation::Missing, false),
            (SidecarObservation::Parsed(None), false),
            (SidecarObservation::Unparseable, false),
            (sidecar(START), false),
            (sidecar(LAST), true),
            (sidecar(PENDING), true),
            (sidecar("2026-10-03T11:30:00Z"), true),
            (sidecar("2026-10-03T13:00:00Z"), false),
        ] {
            let seen = observation(mark, Some(index));
            let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
            assert_eq!(
                matches!(
                    resolved.disposition,
                    PreviousArchiveDisposition::Replace { .. }
                ),
                replace,
                "{mark:?} for {index:?}"
            );
            assert_eq!(
                resolved.record.consumer_confirmed_until_utc,
                Some(date(PENDING))
            );
        }
    }
    let unknown_end = ArchiveIndex::Schema1 {
        fetched_from: None,
        fetched_to: None,
    };
    let seen = observation(sidecar(PENDING), Some(unknown_end));
    assert!(matches!(
        resolve_window(&checkpoint, &key(A), &seen, now())
            .unwrap()
            .disposition,
        PreviousArchiveDisposition::Replace { .. }
    ));
}

#[test]
fn sidecar_seeds_new_target_without_last_publication() {
    let resolved = resolve_window(
        &BriefingCheckpoint::default(),
        &key(A),
        &observation(sidecar(START), None),
        now(),
    )
    .unwrap();
    assert_eq!(
        resolved.record,
        PortfolioRecord {
            consumer_confirmed_until_utc: Some(date(START)),
            confirmation_tracked: true,
            ..record(START, None, None)
        }
    );
    assert_eq!(resolved.since_utc, date(START));
}

#[test]
fn checkpoint_seeds_new_target_without_sidecar() {
    let checkpoint = BriefingCheckpoint {
        since_utc: Some(START.into()),
        ..Default::default()
    };
    let resolved = resolve_window(
        &checkpoint,
        &key(A),
        &observation(SidecarObservation::Missing, None),
        now(),
    )
    .unwrap();
    assert_eq!(
        resolved.record,
        PortfolioRecord {
            consumer_confirmed_until_utc: None,
            confirmation_tracked: true,
            ..record(START, None, None)
        }
    );
}

#[test]
fn no_seed_reports_no_window_start() {
    assert_eq!(
        resolve_window(
            &BriefingCheckpoint::default(),
            &key(A),
            &observation(SidecarObservation::Missing, None),
            now()
        ),
        Err(BatchArchiveReason::NoWindowStart)
    );
}

#[test]
fn later_sidecar_advances_confirmed_start() {
    let resolved = resolve_window(
        &persisted(A, record(START, Some(LAST), None)),
        &key(A),
        &observation(sidecar(DESKTOP), None),
        now(),
    )
    .unwrap();
    assert_eq!(
        resolved.record,
        PortfolioRecord {
            consumer_confirmed_until_utc: Some(date(DESKTOP)),

            ..record(DESKTOP, Some(LAST), None)
        }
    );
    assert_eq!(resolved.since_utc, date(DESKTOP));
    assert_eq!(resolved.checkpoint_advance, None);
}

fn assert_sidecar_preserves_start(
    mark: SidecarObservation,
    last: Option<&str>,
    status: SidecarStatus,
    accepted: Option<DateTime<Utc>>,
) {
    for existing in [None, Some(date(START))] {
        let durable = PortfolioRecord {
            consumer_confirmed_until_utc: existing,
            ..record(START, last, None)
        };
        let resolved = resolve_window(
            &persisted(A, durable),
            &key(A),
            &observation(mark, None),
            now(),
        )
        .unwrap();
        assert_eq!(resolved.record.window_start_utc, Some(date(START)));
        assert_eq!(
            resolved.record.consumer_confirmed_until_utc,
            existing.max(accepted)
        );
        assert_eq!(resolved.since_utc, date(START));
        assert_eq!(resolved.sidecar_status, status);
    }
}

#[test]
fn null_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        SidecarObservation::Parsed(None),
        Some(LAST),
        SidecarStatus::Null,
        None,
    );
}

#[test]
fn older_sidecar_preserves_record() {
    let older = "2026-10-03T06:00:00Z";
    assert_sidecar_preserves_start(
        sidecar(older),
        Some(LAST),
        SidecarStatus::Older,
        Some(date(older)),
    );
}

#[test]
fn equal_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        sidecar("2026-10-03T07:00:00.123456+01:00"),
        Some(LAST),
        SidecarStatus::Equal,
        Some(date(START)),
    );
}

#[test]
fn missing_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        SidecarObservation::Missing,
        Some(LAST),
        SidecarStatus::Missing,
        None,
    );
}

#[test]
fn unreadable_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        SidecarObservation::Unreadable,
        Some(LAST),
        SidecarStatus::Unreadable,
        None,
    );
}

#[test]
fn unparseable_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        SidecarObservation::Unparseable,
        Some(LAST),
        SidecarStatus::Unparseable,
        None,
    );
}

#[test]
fn future_sidecar_preserves_record() {
    assert_sidecar_preserves_start(
        sidecar("2026-10-03T13:00:00Z"),
        Some("2026-10-04T06:00:00Z"),
        SidecarStatus::Future,
        None,
    );
}

#[test]
fn sidecar_beyond_last_archive_preserves_record() {
    assert_sidecar_preserves_start(
        sidecar(PENDING),
        Some(LAST),
        SidecarStatus::BeyondLastArchive,
        None,
    );
}

#[test]
fn seeded_target_without_last_publication_cannot_advance() {
    assert_sidecar_preserves_start(
        sidecar(LAST),
        None,
        SidecarStatus::NoLastArchive,
        Some(date(LAST)),
    );
}

#[test]
fn reconcile_failed_checkpoint_save_before_advancing_from_sidecar() {
    let checkpoint = persisted(A, record(START, Some(LAST), Some(PENDING)));
    let seen = observation(sidecar(PENDING), Some(windowed(START, PENDING)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert_eq!(
        resolved.record,
        PortfolioRecord {
            consumer_confirmed_until_utc: Some(date(PENDING)),

            ..record(PENDING, Some(PENDING), None)
        }
    );
    assert_eq!(resolved.checkpoint_advance, Some(date(PENDING)));
}

#[test]
fn unpublished_intent_is_cleared_without_advancing_last_archive() {
    let checkpoint = persisted(A, record(START, Some(LAST), Some(PENDING)));
    let seen = observation(sidecar(PENDING), Some(windowed(START, LAST)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert_eq!(resolved.record, record(START, Some(LAST), None));
    assert_eq!(resolved.checkpoint_advance, None);
}

#[test]
fn crash_after_publication_recovers_even_before_consumer_confirmation() {
    let checkpoint = persisted(A, record(START, Some(LAST), Some(PENDING)));
    let seen = observation(SidecarObservation::Missing, Some(windowed(START, PENDING)));
    let resolved = resolve_window(&checkpoint, &key(A), &seen, now()).unwrap();
    assert_eq!(resolved.record, record(START, Some(PENDING), None));
    assert_eq!(resolved.checkpoint_advance, Some(date(PENDING)));
    assert_eq!(resolved.disposition, PreviousArchiveDisposition::KeepAside);
    let newer_checkpoint = BriefingCheckpoint {
        since_utc: Some(now().to_rfc3339()),
        ..checkpoint
    };
    assert_eq!(
        resolve_window(&newer_checkpoint, &key(A), &seen, now())
            .unwrap()
            .checkpoint_advance,
        None
    );
}

#[test]
fn export_a_then_b_then_a_keeps_a_record() {
    let mut checkpoint = persisted(A, record(START, Some(LAST), None));
    let a = observation(sidecar(LAST), Some(windowed(START, LAST)));
    let first = resolve_window(&checkpoint, &key(A), &a, now()).unwrap();
    checkpoint.portfolio.insert(key(A), first.record.clone());
    checkpoint.since_utc = Some(LAST.into());
    let b = resolve_window(
        &checkpoint,
        &key(B),
        &observation(SidecarObservation::Missing, None),
        now(),
    )
    .unwrap();
    assert_eq!(b.since_utc, date(LAST));
    checkpoint
        .portfolio
        .insert(key(B), record(LAST, Some(PENDING), None));
    checkpoint.since_utc = Some(PENDING.into());
    let again = resolve_window(&checkpoint, &key(r"c:\PORTFOLIO\archive.MD"), &a, now()).unwrap();
    assert_eq!(again.record, first.record);
}

fn set_up(
    state: AppState,
    checkpoint: BriefingCheckpoint,
    seen: TargetObservation,
    checkpoint_first: bool,
) -> (AppState, Vec<Effect>) {
    set_up_for(state, A, checkpoint, seen, checkpoint_first)
}

#[test]
fn configuring_after_the_checkpoint_reply_reloads_the_durable_record() {
    let fixture = Fixture::selected();
    let checkpoint = persisted(A, record(START, Some(LAST), None));
    let reply = Msg::BriefingCheckpointLoaded {
        invalid_date: false,
        since_utc: checkpoint.since_utc,
        portfolio: checkpoint.portfolio,
    };
    let state = update(metadata_replies(fixture.hydrate()), reply.clone()).0;
    assert_eq!(state.briefing_since_utc(), Some(date(DESKTOP)));
    let target = PathBuf::from(A);
    let (state, effects) = update(
        state,
        Msg::BatchArchiveConfigured {
            target: target.clone(),
        },
    );
    assert!(effects.contains(&Effect::LoadBriefingCheckpoint));
    no_load(&effects);
    let (state, effects) = update(
        state,
        Msg::ArchiveTargetObserved {
            target,
            observation: observation(SidecarObservation::Missing, None),
            observed_at: now(),
        },
    );
    assert!(!state.batch_archive_window_ready());
    assert!(effects.is_empty());
    let (state, effects) = update(state, reply);
    assert!(effects.is_empty());
    assert!(state.batch_archive_window_ready());
    load_window(state, &fixture.articles, START);
}

#[test]
fn no_save_morning_fails_cycle_with_runtime_state_unreadable() {
    let fixture = Fixture::selected();
    let (state, _) = update(
        metadata_replies(fixture.hydrate()),
        Msg::RuntimeStateUnavailable {
            file: ".harvester_state.ron".into(),
            cause: crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            },
        },
    );
    let (state, startup) = set_up(
        state,
        persisted(A, record(START, Some(LAST), None)),
        observation(sidecar(LAST), Some(windowed(START, LAST))),
        true,
    );
    let (state, effects) = acknowledge(state, &startup);
    no_load(&effects);
    assert!(state.batch_archive_window_ready());
    assert_eq!(state.batch_archive_since_utc(), Some(date(LAST)));
    let state = load_window(state, &fixture.articles, LAST);
    let (running, polling) = update(
        state.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let (finished, publication) = request(running, now());
    assert!(
        polling.iter().chain(&publication).all(|effect| !matches!(
            effect,
            Effect::PollAllSources | Effect::ArchiveRequested { .. }
        )),
        "no-save morning run polled or published"
    );
    assert!(publication.is_empty(), "the gate should not save an intent");
    let outcome = finished
        .batch_archive_outcome()
        .expect("terminal morning outcome");
    assert_eq!(outcome.status, BatchArchiveStatus::CycleFailed);
    assert_eq!(
        outcome.reason.map(BatchArchiveReason::as_str),
        Some("runtime_state_unreadable")
    );

    let state = update(
        state,
        Msg::ResultStoreUnavailable {
            reason: "refused".into(),
        },
    )
    .0;
    assert_cycle_failed(
        update(state.clone(), Msg::BatchArchiveInterrupted).0,
        BatchArchiveReason::Interrupted,
    );
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    let outcome = state
        .batch_archive_outcome()
        .expect("terminal morning outcome");
    assert_eq!(
        outcome.reason.map(BatchArchiveReason::as_str),
        Some("runtime_state_unreadable")
    );
}

#[test]
fn no_save_session_rules_apply_to_morning() {
    let (state, _) = update(
        normal(&Fixture::selected()),
        Msg::RuntimeStateUnavailable {
            file: ".harvester_state.ron".into(),
            cause: crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            },
        },
    );
    let view = state.view();
    assert!(!view.run_enabled);
    assert!(!view.archive_enabled);
    let notice = state.runtime_state_notice().unwrap();
    let view_notice = view.runtime_state_unavailable_message.as_deref().unwrap();
    assert!(view_notice.starts_with(notice));
    assert!(view_notice.contains("Add URLs"), "{view_notice}");
    let (_, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.is_empty());
}

#[test]
fn malformed_checkpoint_stops_morning_without_replacing() {
    let fixture = Fixture::selected();
    let target = PathBuf::from(A);
    for malformed_first in [false, true] {
        let (mut state, _) = update(
            metadata_replies(fixture.hydrate()),
            Msg::BatchArchiveConfigured {
                target: target.clone(),
            },
        );
        let malformed = Msg::BriefingCheckpointMalformed {
            recovered_since_utc: Some(PENDING.into()),
            position: "3:27".into(),
        };
        let observed = Msg::ArchiveTargetObserved {
            target: target.clone(),
            observation: observation(sidecar(LAST), Some(windowed(START, LAST))),
            observed_at: now(),
        };
        let replies = if malformed_first {
            [malformed, observed]
        } else {
            [observed, malformed]
        };
        for message in replies.into_iter().chain([
            Msg::PipelineRunRequested {
                scope: crate::PipelineRunScope::Full,
            },
            Msg::BatchArchiveRequested {
                request_id: 1,
                submitted_at: now(),
            },
        ]) {
            let (next, effects) = update(state, message);
            assert!(
                effects.iter().all(|effect| !matches!(
                    effect,
                    Effect::SavePortfolioRecord { .. }
                        | Effect::ArchiveRequested { .. }
                        | Effect::PollAllSources
                )),
                "malformed checkpoint was read as having no records"
            );
            no_load(&effects);
            state = next;
        }
        assert!(!state.batch_archive_window_ready());
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::RecordUnreadable),
        );
    }
}

#[test]
fn malformed_checkpoint_sets_desktop_notice_and_keeps_since() {
    let (state, _) = update(
        AppState::new(),
        Msg::BriefingCheckpointMalformed {
            recovered_since_utc: Some(DESKTOP.into()),
            position: "3:27".into(),
        },
    );
    assert_eq!(state.briefing_since_utc(), Some(date(DESKTOP)));
    assert_eq!(
        state.view().checkpoint_status_message.as_deref(),
        Some(concat!(
            "The checkpoint file .briefing_checkpoint.ron is damaged (at 3:27). ",
            "The desktop uses its start date. The morning run stops until the file is repaired. ",
            "The next checkpoint change keeps the damaged file as ",
            ".briefing_checkpoint.unreadable-<stamp>.ron and starts the morning record anew."
        )),
        "desktop did not show the damaged checkpoint notice"
    );
    assert_eq!(
        state.startup_inputs().checkpoint,
        crate::StartupInputOutcome::Loaded
    );
}

#[test]
fn morning_checkpoint_read_failure_stops_without_loading_polling_or_reseeding() {
    let fixture = Fixture::selected();
    let target = PathBuf::from(A);
    for error_first in [false, true] {
        let mut state = update(
            metadata_replies(fixture.hydrate()),
            Msg::BatchArchiveConfigured {
                target: target.clone(),
            },
        )
        .0;
        let error = Msg::BriefingCheckpointLoadFailed {
            reason: "sharing violation".into(),
        };
        let observed = Msg::ArchiveTargetObserved {
            target: target.clone(),
            observation: observation(sidecar(START), None),
            observed_at: now(),
        };
        let replies = if error_first {
            [error, observed]
        } else {
            [observed, error]
        };
        for message in replies.into_iter().chain([
            Msg::EvaluatePreTriageRefresh {
                ordered_urls: vec!["https://meter.example/a".into()],
                triggered_by_job_done: false,
            },
            Msg::PipelineRunRequested {
                scope: crate::PipelineRunScope::Full,
            },
            Msg::tick_at(now()),
        ]) {
            let (next, effects) = update(state, message);
            no_load(&effects);
            assert!(!effects
                .iter()
                .any(|effect| matches!(effect, Effect::SavePortfolioRecord { .. })));
            state = next;
        }
        assert!(!state.batch_archive_window_ready());
        assert_eq!(
            state.startup_inputs().checkpoint,
            crate::StartupInputOutcome::Failed
        );
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::RecordUnreadable),
        );
    }

    let desktop = update(
        AppState::new(),
        Msg::BriefingCheckpointLoadFailed {
            reason: "sharing violation".into(),
        },
    )
    .0;
    assert_eq!(desktop.briefing_since_utc(), None);
    assert_eq!(
        desktop.startup_inputs().checkpoint,
        crate::StartupInputOutcome::Loaded
    );
}

fn set_up_for(
    state: AppState,
    target: &str,
    checkpoint: BriefingCheckpoint,
    seen: TargetObservation,
    checkpoint_first: bool,
) -> (AppState, Vec<Effect>) {
    let target = PathBuf::from(target);
    let (state, effects) = update(
        state,
        Msg::BatchArchiveConfigured {
            target: target.clone(),
        },
    );
    assert_eq!(
        effects,
        [Effect::ObserveArchiveTarget {
            target: target.clone()
        }]
    );
    let checkpoint = Msg::BriefingCheckpointLoaded {
        invalid_date: false,
        since_utc: checkpoint.since_utc,
        portfolio: checkpoint.portfolio,
    };
    let observed = Msg::ArchiveTargetObserved {
        target,
        observation: seen,
        observed_at: now(),
    };
    let replies = if checkpoint_first {
        [checkpoint, observed]
    } else {
        [observed, checkpoint]
    };
    let [first, second] = replies;
    let (mut state, effects) = update(state, first);
    no_load(&effects);
    assert!(!state.batch_archive_window_ready());
    assert_eq!(
        state.startup_inputs().checkpoint,
        crate::StartupInputOutcome::Pending
    );
    let (next, effects) = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: vec!["https://meter.example/before-ready".into()],
            triggered_by_job_done: false,
        },
    );
    no_load(&effects);
    state = next;
    for _ in 0..12 {
        let (next, effects) = update(state, Msg::tick_at(now()));
        no_load(&effects);
        state = next;
    }
    update(state, second)
}

fn no_load(effects: &[Effect]) {
    assert!(effects.iter().all(|e| !matches!(
        e,
        Effect::LoadArticlesForTriage { .. } | Effect::PollAllSources
    )));
}

fn save_id(effects: &[Effect]) -> u64 {
    effects
        .iter()
        .find_map(|e| match e {
            Effect::SavePortfolioRecord { save_id, .. } => Some(*save_id),
            _ => None,
        })
        .expect("record save must be requested")
}

fn load_window(state: AppState, articles: &[LoadedArticle], since: &str) -> AppState {
    load_window_with_projection(state, articles, articles, since)
}

fn load_window_with_projection(
    mut state: AppState,
    articles: &[LoadedArticle],
    saved: &[LoadedArticle],
    since: &str,
) -> AppState {
    state = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|a| a.url.clone()).collect(),
            triggered_by_job_done: false,
        },
    )
    .0;
    for _ in 0..40 {
        let (next, effects) = update(state, Msg::tick_at(now()));
        state = next;
        for effect in effects {
            if let Effect::LoadArticlesForTriage {
                request_id,
                since_utc,
                membership,
                ..
            } = effect
            {
                assert_eq!(since_utc, Some(date(since)));
                let window = articles
                    .iter()
                    .filter(|a| {
                        membership.includes(
                            since_utc,
                            &a.url,
                            a.fetched_utc.as_deref().and_then(|s| s.parse().ok()),
                        )
                    })
                    .cloned()
                    .collect();
                return update(
                    scan(state, request_id, saved),
                    Msg::TriageArticlesLoaded {
                        request_id,
                        delta: harvester_engine::TriageArticleDelta::full_window(window, 100_000),
                    },
                )
                .0;
            }
        }
    }
    panic!("resolved window load did not dispatch");
}

fn metadata_replies(state: AppState) -> AppState {
    let state = update(state, metadata()).0;
    update(
        state,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    )
    .0
}

fn ready(
    f: &Fixture,
    checkpoint: BriefingCheckpoint,
    seen: TargetObservation,
    first: bool,
    expected: &str,
) -> AppState {
    ready_for(f, A, checkpoint, seen, first, expected)
}

fn ready_for(
    f: &Fixture,
    target: &str,
    checkpoint: BriefingCheckpoint,
    seen: TargetObservation,
    first: bool,
    expected: &str,
) -> AppState {
    let (state, effects) = set_up_for(
        metadata_replies(f.hydrate()),
        target,
        checkpoint,
        seen,
        first,
    );
    ready_after_setup(state, &effects, &f.articles, expected, |_| {})
}

fn ready_after_setup(
    mut state: AppState,
    startup_effects: &[Effect],
    articles: &[LoadedArticle],
    expected: &str,
    save: impl FnOnce(&[Effect]),
) -> AppState {
    no_load(startup_effects);
    if let Some(id) = startup_effects.iter().find_map(|e| match e {
        Effect::SavePortfolioRecord { save_id, .. } => Some(*save_id),
        _ => None,
    }) {
        assert!(!state.batch_archive_window_ready());
        assert_eq!(
            state.startup_inputs().checkpoint,
            crate::StartupInputOutcome::Pending
        );
        let (next, effects) = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: id + 1,
                result: Ok(()),
            },
        );
        no_load(&effects);
        assert!(!next.batch_archive_window_ready());
        state = next;
        save(startup_effects);
        state = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: id,
                result: Ok(()),
            },
        )
        .0;
    }
    assert!(state.batch_archive_window_ready());
    let state = load_window(state, articles, expected);
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    state
}

fn request(state: AppState, submitted_at: DateTime<Utc>) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::BatchArchiveRequested {
            request_id: 9,
            submitted_at,
        },
    )
}

fn acknowledge(state: AppState, effects: &[Effect]) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(effects),
            result: Ok(()),
        },
    )
}

fn export(state: AppState, submitted_at: DateTime<Utc>) -> (AppState, Effect) {
    let (state, effects) = request(state, submitted_at);
    assert!(effects
        .iter()
        .all(|e| !matches!(e, Effect::ArchiveRequested { .. })));
    let (state, effects) = acknowledge(state, &effects);
    let effect = effects
        .into_iter()
        .find(|e| matches!(e, Effect::ArchiveRequested { .. }))
        .expect("intent acknowledgement should request publication");
    (state, effect)
}

fn startup_reply_order(checkpoint_first: bool) {
    let f = Fixture::selected();
    let state = ready(
        &f,
        persisted(A, record("2026-10-03T05:00:00Z", Some(LAST), None)),
        observation(sidecar(START), None),
        checkpoint_first,
        START,
    );
    let (run, effects) = update(
        state.clone(),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let (_, effects) =
        crate::fixture_support::complete_processing_configuration(run, effects, 100_000);
    let since: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::LoadArticlesForTriage { since_utc, .. } => Some(*since_utc),
            _ => None,
        })
        .collect();
    assert_eq!(since, [Some(date(START))]);
    let (_, effect) = export(state, now());
    assert!(
        matches!(effect, Effect::ArchiveRequested { window, .. } if window.since_utc() == Some(date(START)))
    );
}

#[test]
fn startup_checkpoint_reply_then_target_observation() {
    startup_reply_order(true);
}

#[test]
fn startup_target_observation_then_checkpoint_reply() {
    startup_reply_order(false);
}

#[test]
fn startup_record_save_failure_prevents_polls_loads_and_archive() {
    let f = Fixture::selected();
    let checkpoint = BriefingCheckpoint {
        since_utc: Some(START.into()),
        ..Default::default()
    };
    let (state, effects) = set_up(
        metadata_replies(f.hydrate()),
        checkpoint,
        observation(SidecarObservation::Missing, None),
        true,
    );
    let (state, effects) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&effects),
            result: Err("write refused".into()),
        },
    );
    no_load(&effects);
    assert!(!state.batch_archive_window_ready());
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::RecordNotSaved),
    );
    let (state, effects) = update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.is_empty());
    assert!(request(state, now()).1.is_empty());
}

fn normal(f: &Fixture) -> AppState {
    ready(
        f,
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
        START,
    )
}

fn assert_outcome(
    state: &AppState,
    status: BatchArchiveStatus,
    reason: Option<BatchArchiveReason>,
) {
    let outcome = state
        .batch_archive_outcome()
        .expect("terminal morning outcome");
    assert_eq!((outcome.status, outcome.reason), (status, reason));
}

fn assert_cycle_failed(state: AppState, reason: BatchArchiveReason) {
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::CycleFailed, Some(reason));
}

#[test]
fn morning_reports_missing_results_even_when_the_pipeline_has_no_work() {
    let mut fixture = Fixture::new(&[
        ("low", Some(1), false, None),
        ("excluded", None, false, None),
        ("missing-a", None, false, None),
        ("missing-b", None, false, None),
        ("missing-c", None, false, None),
        ("needs-summary", Some(5), false, None),
    ]);
    fixture.articles[1].prepared_text = "tiny".into();
    fixture.articles[4].source_title = None;
    let (state, effects) = set_up(
        metadata_replies(fixture.hydrate()),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert!(effects.is_empty());
    let state =
        load_window_with_projection(state, &fixture.articles[..2], &fixture.articles, START);
    assert_eq!(state.startup_readiness(), Readiness::Ready);
    for article in &fixture.articles[2..5] {
        assert!(state.pre_triage().entry_for_url(&article.url).is_none());
    }
    assert!(matches!(
        state.unfinished_work(),
        crate::UnfinishedWork::Known(work) if work.articles_with_work == 0
    ));
    let (state, effects) = request(state, now());
    let (state, effects) = acknowledge(state, &effects);
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out,
        fixture.articles[2..]
            .iter()
            .map(|article| LeftOutArticle {
                url: article.url.clone(),
                title: article.source_title.clone(),
                reason: "not_finished".into(),
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn morning_triages_redirects_and_keeps_legacy_matches_before_the_window_out() {
    let redirect =
        "https://digitimes.com/news/a20261126VL214/huawei-ascend-chips-nvidia-atlas.html";
    let final_url =
        "https://www.digitimes.com/newsshow/article.asp?datePublish=2026/11/26&pages=vl&seq=214";
    let old_requested = "https://example.com/old-request";
    let old_url = "https://example.com/old-article";
    let old_date = "2026-10-02T09:00:00Z";
    let dir = tempfile::tempdir().unwrap();
    for (filename, url, fetched, word) in [
        ("today.md", final_url, DATE, "in-window "),
        ("old.md", old_url, old_date, "historical "),
    ] {
        std::fs::write(
            dir.path().join(filename),
            format!(
                "---\nurl: {url}\ntitle: {filename}\nfetched_utc: {fetched}\n---\n\n{}",
                word.repeat(300)
            ),
        )
        .unwrap();
    }
    let state = Fixture::new(&[]).hydrate();
    let state = update(
        state,
        Msg::RestoreCompletedJobs(vec![CompletedJobSnapshot {
            url: old_requested.into(),
            tokens: Some(1000),
            bytes: None,
            links: vec![],
            final_url: None,
            fetched_utc: Some(old_date.into()),
        }]),
    )
    .0;
    let state = update(state, Msg::InputChanged(redirect.into())).0;
    let (state, effects) = update(state, Msg::UrlsSubmitted);
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("requested URL is enqueued");
    let state = update(
        state,
        Msg::JobDone {
            job_id,
            result: crate::JobResultKind::Success,
            extracted_links: vec![],
            final_url: Some(final_url.into()),
            fetched_utc: Some(DATE.into()),
        },
    )
    .0;
    let (state, effects) = set_up(
        metadata_replies(state),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert!(effects.is_empty());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let registry = harvester_engine::llm::PromptRegistry::with_defaults();
    let input_limit = 20_000;
    let budget = harvester_engine::summary_preparation_budget(input_limit, &registry).unwrap();
    let (state, effects) =
        crate::fixture_support::complete_processing_configuration(state, effects, budget);
    let Effect::LoadArticlesForTriage {
        request_id,
        ordered_entries,
        membership,
        since_utc,
        held,
    } = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::LoadArticlesForTriage { .. }))
        .expect("morning pre-triage load")
    else {
        unreachable!()
    };
    assert_eq!(since_utc, Some(date(START)));
    assert!(ordered_entries.iter().any(|entry| matches!(
        entry,
        harvester_engine::TriageLoadEntry::Job { id: Some(id), final_url: Some(url), .. }
            if *id == job_id && url == final_url
    )));
    let mut index = harvester_engine::CorpusScanIndex::default();
    let (whole_corpus, _) = index
        .load_delta(
            dir.path(),
            input_limit,
            &registry,
            &ordered_entries,
            None,
            &membership,
            &held,
            Some(request_id),
            |_| {},
        )
        .unwrap();
    assert!(whole_corpus
        .members
        .iter()
        .any(|article| article.url == old_url));
    let (delta, _) = index
        .load_delta(
            dir.path(),
            input_limit,
            &registry,
            &ordered_entries,
            since_utc,
            &membership,
            &held,
            Some(request_id),
            |_| {},
        )
        .unwrap();
    let state = crate::update(
        state,
        Msg::SavedArticlesLoaded {
            request_id,
            articles: index.article_metadata(),
        },
    )
    .0;
    let (mut state, mut effects) =
        crate::update(state, Msg::TriageArticlesLoaded { request_id, delta });
    assert_eq!(
        state
            .triage()
            .articles()
            .iter()
            .map(|article| article.url.as_str())
            .collect::<Vec<_>>(),
        [final_url]
    );

    for (prompt, model, output_json) in [
        (
            PromptId::ArticleTriage,
            "triage-model",
            r#"{"category":"news","priority":5,"tags":["ai"],"rationale":"ok"}"#,
        ),
        (
            PromptId::ArticleSummary,
            "summary-model",
            r#"{"title":"Summary","summary":"Summary","key_points":["point"]}"#,
        ),
        (
            PromptId::ArticleSignalCandidate,
            "score-model",
            r#"{"signal_score":95,"signal_key":"redirect","themes":["ai"],"draft_gist":"Publisher reports an infrastructure event.","source_tier":"Tier1","confidence":"High","reasoning":"Concrete event."}"#,
        ),
    ] {
        let request_id = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::RequestLlmCompletion {
                    request_id,
                    prompt_id,
                    ..
                } if *prompt_id == prompt => Some(*request_id),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{prompt:?} was not dispatched"));
        (state, effects) = crate::update(
            state,
            Msg::LlmCompleted {
                request_id,
                result: crate::LlmResultKind::Success {
                    output_json: output_json.into(),
                    input_tokens: 10,
                    output_tokens: 5,
                    prompt_version: 1,
                    resolved_model: model.into(),
                },
                metadata: None,
            },
        );
    }
    let (state, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested { window, ordered_urls, .. }
            if window.since_utc() == Some(date(START)) && window.until_utc() == now()
                && ordered_urls == [final_url]
    ));
    let (state, effects) = completed(state);
    let (state, _) = acknowledge(state, &effects);
    assert_outcome(&state, BatchArchiveStatus::Exported, None);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn scoring_failure_is_left_out_and_other_articles_are_published() {
    let fixture = Fixture::new(&[
        ("retry", Some(5), true, None),
        ("other", Some(5), true, Some((95, "other"))),
    ]);
    for failure in [
        crate::LlmResultKind::Failed {
            reason: "fixture failure".into(),
        },
        crate::LlmResultKind::RateLimited {
            reason: "isolated throttle".into(),
        },
    ] {
        let state = fail_article(
            normal(&fixture),
            &fixture.articles[0],
            FailedStage::Scoring,
            failure,
        );
        let (state, effects) = request(state, now());
        let (state, publication) = acknowledge(state, &effects);
        assert!(publication.iter().any(|effect| matches!(
            effect,
            Effect::ArchiveRequested { ordered_urls, .. } if ordered_urls == &["https://meter.example/other"]
        )));
        let (state, save) = completed(state);
        let (state, _) = acknowledge(state, &save);
        assert_outcome(&state, BatchArchiveStatus::Exported, None);
        assert_eq!(
            state.batch_archive_outcome().unwrap().left_out,
            [LeftOutArticle {
                url: fixture.articles[0].url.clone(),
                title: fixture.articles[0].source_title.clone(),
                reason: "failed:scoring".into(),
            }]
        );
    }
}

#[test]
fn refused_key_morning_gate_commits_no_omissions() {
    let fixture = Fixture::new(&[
        ("retry", Some(5), true, None),
        ("other", Some(5), true, Some((95, "other"))),
    ]);
    let mut prior = record(START, Some(LAST), None);
    prior
        .left_out
        .insert("https://example.org/older".into(), None);
    let state = ready(
        &fixture,
        persisted(A, prior.clone()),
        observation(SidecarObservation::Missing, None),
        true,
        START,
    );
    let state = fail_article(
        state,
        &fixture.articles[0],
        FailedStage::Scoring,
        crate::LlmResultKind::AccessRefused {
            reason: "denied".into(),
        },
    );
    let (state, effects) = request(state, now());
    assert!(
        effects.is_empty(),
        "refused run attempted a save or publication"
    );
    let outcome = state.batch_archive_outcome().unwrap();
    assert_eq!(outcome.status, BatchArchiveStatus::CycleFailed);
    assert_eq!(outcome.reason, Some(BatchArchiveReason::AiAccessRefused));
    assert!(outcome.left_out.is_empty());
    assert_eq!(
        state
            .morning_archive
            .as_ref()
            .unwrap()
            .resolved_record()
            .left_out,
        prior.left_out
    );
}

#[test]
fn morning_gate_reports_refusal_after_credit_halt() {
    let fixture = Fixture::new(&[("retry", Some(5), true, None)]);
    let mut state = normal(&fixture);
    state.halt_model_dispatch(crate::state::ModelDispatchHalt::ProviderCredits(
        "credits".into(),
    ));
    let state = fail_article(
        state,
        &fixture.articles[0],
        FailedStage::Scoring,
        crate::LlmResultKind::AccessRefused {
            reason: "denied".into(),
        },
    );
    assert_cycle_failed(state, BatchArchiveReason::AiAccessRefused);
}

fn report_source_list_problem(state: AppState, problem: crate::SourceRegistryProblem) -> AppState {
    let (state, effects) = update(
        state,
        Msg::SourceRegistryProblem {
            path: ".sources.ron".into(),
            problem,
        },
    );
    assert!(effects.is_empty());
    state
}

#[test]
fn missing_source_list_counts_for_morning_and_explicit_path_only() {
    let ordinary =
        report_source_list_problem(AppState::new(), crate::SourceRegistryProblem::Missing);
    assert!(ordinary.source_registry_failure_message().is_none());
    let mut explicit = AppState::new();
    explicit.set_source_registry_path_explicit(true);
    let explicit = report_source_list_problem(explicit, crate::SourceRegistryProblem::Missing);
    assert!(
        explicit.source_registry_failure_message().is_some(),
        "explicit source path must count"
    );
    let morning = report_source_list_problem(
        normal(&Fixture::selected()),
        crate::SourceRegistryProblem::Missing,
    );
    assert!(
        morning.source_registry_failure_message().is_some(),
        "morning must count"
    );
}

#[test]
fn source_list_problem_survives_a_poll_without_a_run() {
    let mut state = AppState::new();
    let effects = crate::update::polling::handle_poll_sources_clicked(&mut state);
    assert_eq!(effects, [Effect::PollAllSources]);
    assert!(state.run_progress().is_none());
    let state = report_source_list_problem(
        state,
        crate::SourceRegistryProblem::Unreadable {
            error: "parse error".into(),
        },
    );
    let state = update(state, Msg::PollStarted { total: 0 }).0;
    let state = update(state, Msg::AllSourcesPollEnded).0;
    assert!(
        state.source_registry_failure_message().is_some(),
        "unreadable list was lost"
    );
    let mut next = state;
    let effects = crate::update::polling::handle_poll_sources_clicked(&mut next);
    assert_eq!(effects, [Effect::PollAllSources]);
    assert!(
        next.source_registry_failure_message().is_none(),
        "old problem survived a new poll"
    );
}

#[test]
fn source_list_problem_is_read_at_gate_time_whatever_the_message_order() {
    let fixture = Fixture::selected();
    for problem_arrives_first in [true, false] {
        let state = fixture.hydrate();
        let state = if problem_arrives_first {
            report_source_list_problem(state, crate::SourceRegistryProblem::Missing)
        } else {
            state
        };
        let (state, _) = set_up(
            metadata_replies(state),
            persisted(A, record(START, Some(LAST), None)),
            observation(SidecarObservation::Missing, None),
            true,
        );
        let state = if problem_arrives_first {
            state
        } else {
            report_source_list_problem(state, crate::SourceRegistryProblem::Missing)
        };
        let state = load_window(state, &fixture.articles, START);
        let (state, effects) = request(state, now());
        assert_eq!(
            state
                .batch_archive_outcome()
                .and_then(|outcome| outcome.reason),
            Some(BatchArchiveReason::SourceRegistryUnreadable),
            "problem_arrives_first={problem_arrives_first}"
        );
        assert!(effects.is_empty());
    }
}

#[test]
fn unreadable_source_list_fails_morning_with_its_reason() {
    use crate::state::ModelDispatchHalt;
    let fixture = Fixture::selected();
    for halt in [
        None,
        Some(ModelDispatchHalt::RunQuota("budget".into())),
        Some(ModelDispatchHalt::AccessRefused("denied".into())),
    ] {
        let mut state = normal(&fixture);
        if let Some(halt) = halt {
            state.halt_model_dispatch(halt);
        }
        let state = report_source_list_problem(
            state,
            crate::SourceRegistryProblem::Unreadable {
                error: "parse error".into(),
            },
        );
        let (state, effects) = request(state, now());
        assert_eq!(
            state
                .batch_archive_outcome()
                .and_then(|outcome| outcome.reason),
            Some(BatchArchiveReason::SourceRegistryUnreadable),
        );
        assert!(effects.is_empty());
        assert_eq!(
            state.batch_archive_outcome().unwrap().status,
            BatchArchiveStatus::CycleFailed
        );
        assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    }

    let (state, _) = set_up(
        metadata_replies(fixture.hydrate()),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    let state = report_source_list_problem(
        state,
        crate::SourceRegistryProblem::Unreadable {
            error: "parse error".into(),
        },
    );
    assert_cycle_failed(state, BatchArchiveReason::SavedResultsUnavailable);
}

#[test]
fn morning_gate_orders_refusal_against_other_run_failures() {
    use BatchArchiveReason as R;
    let refusal = GateFacts {
        interrupted: false,
        runtime_state_withheld: false,
        result_store_refused: false,
        readiness: Readiness::Ready,
        processing_failed: false,
        ai_available: true,
        source_registry_failed: false,
        model_halt: Some(&crate::state::ModelDispatchHalt::AccessRefused(
            "denied".into(),
        )),
        sources_scanned: 1,
        failed_sources: 0,
    };
    for (facts, expected) in [
        (
            GateFacts {
                interrupted: true,
                ..refusal
            },
            R::Interrupted,
        ),
        (
            GateFacts {
                runtime_state_withheld: true,
                ..refusal
            },
            R::RuntimeStateUnreadable,
        ),
        (
            GateFacts {
                result_store_refused: true,
                ..refusal
            },
            R::ResultStoreUnavailable,
        ),
        (
            GateFacts {
                readiness: Readiness::Unavailable,
                ..refusal
            },
            R::SavedResultsUnavailable,
        ),
        (
            GateFacts {
                failed_sources: 1,
                ..refusal
            },
            R::AiAccessRefused,
        ),
    ] {
        assert_eq!(morning_block_reason(facts), Some(expected), "{facts:?}");
    }
}

#[test]
fn quota_halt_blocks_even_with_a_selection_and_keeps_the_window() {
    use crate::state::ModelDispatchHalt;
    let mut fixture = Fixture::selected();
    fixture.articles.push(article("unfinished"));
    for halt in [
        ModelDispatchHalt::RunQuota("limit".into()),
        ModelDispatchHalt::ProviderCredits("credits".into()),
        ModelDispatchHalt::RateLimit("rate".into()),
    ] {
        let mut state = normal(&fixture);
        state.halt_model_dispatch(halt);
        let (state, effects) = request(state, now());
        assert!(effects.is_empty());
        assert_outcome(
            &state,
            BatchArchiveStatus::CycleFailed,
            Some(BatchArchiveReason::QuotaHalted),
        );
        let outcome = state.batch_archive_outcome().unwrap();
        assert!(outcome.left_out.is_empty());
        assert_eq!(outcome.window, None);
        assert_eq!(state.batch_archive_since_utc(), Some(date(START)));
    }
}

#[test]
fn stop_before_archive_blocks_without_saving_omissions() {
    let (state, effects) = update(
        normal(&Fixture::new(&[("withdrawn", Some(5), false, None)])),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.contains(&Effect::PollAllSources));
    let state = update(state, Msg::StopFinishClicked).0;
    assert_cycle_failed(state, BatchArchiveReason::Interrupted);
}

#[test]
fn gate_interrupt_precedes_all_other_reasons() {
    let state = update(normal(&Fixture::selected()), Msg::BatchArchiveInterrupted).0;
    let state = update(
        state,
        Msg::ResultStoreUnavailable {
            reason: "refused".into(),
        },
    )
    .0;
    assert_cycle_failed(state, BatchArchiveReason::Interrupted);
}

#[test]
fn gate_store_refusal_precedes_readiness() {
    let fixture = Fixture::selected();
    let (state, _) = set_up(
        metadata_replies(fixture.hydrate_with_store_failure(Some("refused"))),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert_ne!(state.startup_readiness(), Readiness::Ready);
    assert_cycle_failed(state, BatchArchiveReason::ResultStoreUnavailable);
}

#[test]
fn gate_requires_readiness() {
    let (state, _) = set_up(
        metadata_replies(Fixture::selected().hydrate()),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert_cycle_failed(state, BatchArchiveReason::SavedResultsUnavailable);
}

#[test]
fn gate_total_failure_is_based_on_current_source_intake() {
    let (mut state, effects) = update(
        normal(&Fixture::selected()),
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    assert!(effects.contains(&Effect::PollAllSources));
    state = update(state, Msg::PollStarted { total: 1 }).0;
    state = update(
        state,
        Msg::SourcePollFailed {
            source_id: harvester_engine::SourceId::new("bad").unwrap(),
            error: "failed".into(),
        },
    )
    .0;
    state = update(state, Msg::AllSourcesPollEnded).0;
    assert_cycle_failed(state, BatchArchiveReason::TotalFailure);
}

#[test]
fn gate_ignores_failed_downloads_with_no_download_successes() {
    let mut state = normal(&Fixture::selected());
    crate::update::pipeline_run::begin_run_if_needed(&mut state);
    let run = state.run_progress_mut().unwrap();
    run.stage_mut(crate::PipelineStage::ScanningSources).total = 1;
    run.stage_mut(crate::PipelineStage::ScanningSources)
        .completed = 1;
    run.stage_mut(crate::PipelineStage::DownloadingArticles)
        .failed = 3;
    let (_, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested {
            use_summaries: true,
            ..
        }
    ));
}

#[test]
fn morning_gate_ignores_deferrals_when_no_download_succeeds() {
    let mut state = normal(&Fixture::selected());
    crate::update::pipeline_run::begin_run_if_needed(&mut state);
    let run = state.run_progress_mut().unwrap();
    run.stage_mut(crate::PipelineStage::ScanningSources).total = 1;
    run.stage_mut(crate::PipelineStage::ScanningSources)
        .completed = 1;
    let id = state
        .ingest_urls(vec!["https://example.com/held".into()], now())
        .enqueued_job_ids[0];
    let (state, _) = update(state, Msg::JobDeferred { job_id: id });
    let (_, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested {
            use_summaries: true,
            ..
        }
    ));
}

#[test]
fn gate_ignores_whole_state_source_failures_from_earlier_runs() {
    let mut state = normal(&Fixture::selected());
    state.record_source_error(
        &harvester_engine::SourceId::new("bad").unwrap(),
        "prior run".into(),
    );
    export(state, now());
}

#[test]
fn gate_zero_selected_does_not_fall_back_to_full_mode() {
    let f = Fixture::new(&[("below", Some(5), true, Some((1, "below")))]);
    let state = normal(&f);
    let (_, desktop) = update(state.clone(), Msg::ArchiveClicked);
    assert!(desktop.iter().any(|effect| matches!(
        effect,
        Effect::OpenArchiveDialog {
            signal_candidate_default: DialogDefault::OffEmpty,
            ..
        }
    )));
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(state.briefing_since_utc(), Some(date(START)));
}

#[test]
fn gate_exports_signal_with_summaries_even_when_desktop_defaults_to_full() {
    let mut state = normal(&Fixture::selected());
    state
        .signal_candidate_mut()
        .enqueue("https://other.example/article".into(), "fixture".into());
    state
        .signal_candidate_mut()
        .mark_scoring("https://other.example/article", 987);
    let (_, desktop) = update(state.clone(), Msg::ArchiveClicked);
    assert!(desktop.iter().any(|effect| matches!(
        effect,
        Effect::OpenArchiveDialog {
            signal_candidate_default: DialogDefault::OffPartial,
            ..
        }
    )));
    let (_, effect) = export(state, now());
    assert!(
        matches!(effect, Effect::ArchiveRequested { external: Some(_), use_summaries: true, ordered_urls, summaries, requested_checkpoint, .. }
        if ordered_urls.len() == 2 && !summaries.is_empty() && requested_checkpoint == Some(now()))
    );
}

#[test]
fn desktop_and_batch_share_the_signal_selection_and_request_payload() {
    let state = normal(&Fixture::selected());
    let (desktop, _) = update(state.clone(), Msg::ArchiveClicked);
    let request_id = desktop.archive_request_id();
    let (_, desktop) = update(
        desktop,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".into(),
            set_checkpoint: true,
            submitted_at: now(),
            use_summaries: true,
            use_signal_candidates: true,
        },
    );
    let (_, batch) = export(state, now());
    fn parts(effect: Effect) -> impl PartialEq {
        let Effect::ArchiveRequested {
            ordered_urls,
            summaries,
            annotations,
            priority_snapshot,
            folds,
            ..
        } = effect
        else {
            panic!("expected export effect")
        };
        (
            ordered_urls,
            summaries,
            annotations,
            priority_snapshot,
            folds,
        )
    }
    assert!(
        parts(batch)
            == parts(
                desktop
                    .into_iter()
                    .find(|e| matches!(e, Effect::ArchiveRequested { .. }))
                    .unwrap()
            )
    );
}

fn release_publication(state: AppState) -> AppState {
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 2,
            unavailable: Vec::new(),
        },
    );
    let (state, publish) = acknowledge(state, &save);
    assert!(matches!(
        publish.as_slice(),
        [Effect::PublishPreparedArchive { request_id: 9 }]
    ));
    state
}

fn completed(state: AppState) -> (AppState, Vec<Effect>) {
    let state = release_publication(state);
    published(state, 2)
}

fn published(state: AppState, doc_count: usize) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::BatchArchivePublished {
            request_id: 9,
            doc_count,
            previous_kept: None,
            previous_superseded: false,
        },
    )
}

#[test]
fn existing_record_keeps_aside_once_then_replaces_on_confirmation() {
    let mut checkpoint = persisted(A, pre_tracking_record(None));
    let seen = observation(sidecar(LAST), Some(windowed(START, LAST)));

    // An empty selection still has a new omission to save.
    let mut quiet = Fixture::selected();
    let mut omitted = article("omitted");
    omitted.fetched_utc = Some(LAST.into());
    quiet.articles = vec![omitted];
    let (state, startup) = set_up(
        metadata_replies(quiet.hydrate()),
        checkpoint.clone(),
        seen.clone(),
        true,
    );
    let state = ready_after_setup(state, &startup, &quiet.articles, LAST, |effects| {
        apply_portfolio_writes(&mut checkpoint, effects)
    });
    let (state, save) = request(state, now());
    apply_portfolio_writes(&mut checkpoint, &save);
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    let durable = &checkpoint.portfolio[&key(A)];
    assert!(durable.pending_until_utc.is_none());
    assert!(!durable.pending_under_tracking);

    let fixture = Fixture::selected_at(LAST);
    let state = ready(&fixture, checkpoint.clone(), seen, false, LAST);
    let (state, intent) = request(state, date(PENDING));
    apply_portfolio_writes(&mut checkpoint, &intent);
    let (state, effects) = acknowledge(state, &intent);
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::ArchiveRequested {
                external: Some(ExternalArchiveTarget {
                    disposition: PreviousArchiveDisposition::KeepAside,
                    ..
                }),
                ..
            }
        )),
        "record from before confirmation tracking was trusted"
    );
    let durable = &checkpoint.portfolio[&key(A)];
    assert!(!durable.confirmation_tracked);
    assert!(durable.pending_under_tracking);

    let (state, save) = completed(state);
    apply_portfolio_writes(&mut checkpoint, &save);
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::Exported, None);
    let durable = &checkpoint.portfolio[&key(A)];
    assert!(durable.confirmation_tracked);
    assert!(!durable.pending_under_tracking);
    assert_eq!(durable.pending_until_utc, None);

    let next = Fixture::selected_at(PENDING);
    let seen = observation(sidecar(PENDING), Some(windowed(LAST, PENDING)));
    let state = ready(&next, checkpoint, seen, true, PENDING);
    let (_, publication) = export(state, now());
    assert!(matches!(
        publication,
        Effect::ArchiveRequested {
            external: Some(ExternalArchiveTarget {
                disposition: PreviousArchiveDisposition::Replace { .. },
                ..
            }),
            ..
        }
    ));
}

#[test]
fn migration_completes_when_completion_save_failed_and_startup_reconciles() {
    let fixture = Fixture::selected_at(LAST);
    let mut checkpoint = persisted(A, pre_tracking_record(None));
    let seen = observation(sidecar(LAST), Some(windowed(START, LAST)));
    let state = ready(&fixture, checkpoint.clone(), seen, true, LAST);
    let (state, intent) = request(state, date(PENDING));
    apply_portfolio_writes(&mut checkpoint, &intent);
    let (state, publish) = acknowledge(state, &intent);
    assert!(publish
        .iter()
        .any(|effect| matches!(effect, Effect::ArchiveRequested { .. })));
    assert!(checkpoint.portfolio[&key(A)].pending_under_tracking);
    let (state, save) = completed(state);
    let (state, _) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&save),
            result: Err("completion save failed".into()),
        },
    );
    assert_outcome(
        &state,
        BatchArchiveStatus::Exported,
        Some(BatchArchiveReason::CheckpointNotSaved),
    );
    assert!(!checkpoint.portfolio[&key(A)].confirmation_tracked);

    let seen = observation(sidecar(PENDING), Some(windowed(LAST, PENDING)));
    let (_, startup) = set_up(
        metadata_replies(fixture.hydrate()),
        checkpoint.clone(),
        seen.clone(),
        false,
    );
    apply_portfolio_writes(&mut checkpoint, &startup);
    let durable = &checkpoint.portfolio[&key(A)];
    assert!(durable.confirmation_tracked);
    assert!(!durable.pending_under_tracking);
    assert_eq!(durable.pending_until_utc, None);
    assert_eq!(durable.last_archive_until_utc, Some(date(PENDING)));
    assert!(matches!(
        resolve_window(&checkpoint, &key(A), &seen, now())
            .unwrap()
            .disposition,
        PreviousArchiveDisposition::Replace { .. }
    ));
}

#[test]
fn refusal_between_gate_and_publication_does_not_publish() {
    let (state, intent) = request(normal(&Fixture::selected()), now());
    let (state, _) = update(
        state,
        Msg::RuntimeStateReappeared {
            message: "saved history reappeared".into(),
        },
    );
    let (state, effects) = acknowledge(state, &intent);
    assert!(
        effects.is_empty(),
        "the acknowledgement released publication"
    );
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::RuntimeStateUnreadable),
    );
}

#[test]
fn stop_after_archive_requested_preserves_publication_outcome() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let state = release_publication(state);
    let state = update(state, Msg::StopFinishClicked).0;
    let state = update(state, Msg::BatchArchiveInterrupted).0;
    let (state, effects) = published(state, 2);
    let (state, _) = acknowledge(state, &effects);
    assert_outcome(&state, BatchArchiveStatus::Exported, None);
}

#[test]
fn intent_save_failure_prevents_publication() {
    let mut fixture = Fixture::selected();
    fixture.articles.push(article("unfinished"));
    let (state, effects) = request(normal(&fixture), now());
    let (state, effects) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&effects),
            result: Err("intent refused".into()),
        },
    );
    assert!(effects.is_empty());
    assert_outcome(
        &state,
        BatchArchiveStatus::ExportFailed,
        Some(BatchArchiveReason::RecordNotSaved),
    );
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn failed_nothing_new_record_write_does_not_report_omissions() {
    let fixture = Fixture::new(&[("unfinished", None, false, None)]);
    let (state, effects) = request(normal(&fixture), now());
    let (state, effects) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&effects),
            result: Err("record refused".into()),
        },
    );
    assert!(effects.is_empty());
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::RecordNotSaved),
    );
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn completion_acknowledgement_reports_exported() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let (state, effects) = completed(state);
    assert!(state.batch_archive_outcome().is_none());
    assert!(effects.iter().any(|e| matches!(e, Effect::SavePortfolioRecord { record, checkpoint: CheckpointWrite::Set(until), .. }
        if record.last_archive_until_utc == Some(now()) && record.pending_until_utc.is_none() && *until == now())));
    let (state, _) = acknowledge(state, &effects);
    assert_outcome(&state, BatchArchiveStatus::Exported, None);
    assert_eq!(state.briefing_since_utc(), Some(date(START)));
}

#[test]
fn completion_save_failure_reports_exported_with_checkpoint_not_saved() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let (state, effects) = completed(state);
    let (state, _) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&effects),
            result: Err("checkpoint refused".into()),
        },
    );
    assert_outcome(
        &state,
        BatchArchiveStatus::Exported,
        Some(BatchArchiveReason::CheckpointNotSaved),
    );
}

#[test]
fn worker_failure_reports_export_failed_without_checkpoint_save() {
    let mut fixture = Fixture::selected();
    let unfinished = article("unfinished");
    fixture.articles.push(unfinished.clone());
    let mut checkpoint = persisted(A, record(START, Some(LAST), None));
    let (state, save) = request(normal(&fixture), now());
    apply_portfolio_writes(&mut checkpoint, &save);
    assert!(checkpoint.portfolio[&key(A)]
        .pending_left_out
        .contains_key(&unfinished.url));
    let (state, effects) = acknowledge(state, &save);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::ArchiveRequested { .. })));
    let (state, effects) = update(
        state,
        Msg::BatchArchivePublicationFailed {
            request_id: 9,
            reason: "rename".into(),
            previous_kept: None,
            previous_superseded: false,
        },
    );
    assert!(effects.is_empty());
    assert_outcome(
        &state,
        BatchArchiveStatus::ExportFailed,
        Some(BatchArchiveReason::ExportWriteFailed),
    );
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());

    let retry = ready(
        &fixture,
        checkpoint,
        observation(SidecarObservation::Missing, None),
        true,
        START,
    );
    let (retry, _) = export(retry, now());
    let (retry, save) = completed(retry);
    let (retry, _) = acknowledge(retry, &save);
    assert_outcome(&retry, BatchArchiveStatus::Exported, None);
    assert_eq!(
        retry.batch_archive_outcome().unwrap().left_out[0].url,
        unfinished.url
    );
}

fn fail_article(
    mut state: AppState,
    retry: &LoadedArticle,
    stage: FailedStage,
    result: crate::LlmResultKind,
) -> AppState {
    let request_id = 89;
    let prompt = match stage {
        FailedStage::Summary => {
            state.briefing_mut().set_articles(vec![retry.clone()]);
            state.briefing_mut().start_article(0, request_id);
            PromptId::ArticleSummary
        }
        FailedStage::Scoring => {
            state
                .signal_candidate_mut()
                .enqueue(retry.url.clone(), "score-attempt".into());
            state
                .signal_candidate_mut()
                .mark_scoring(&retry.url, request_id);
            PromptId::ArticleSignalCandidate
        }
        FailedStage::Triage => unreachable!(),
    };
    state.record_pending_llm_request(request_id, prompt);
    update(
        state,
        Msg::LlmCompleted {
            request_id,
            result,
            metadata: None,
        },
    )
    .0
}

#[test]
fn a_left_out_article_reports_each_failed_stage_once_in_pipeline_order() {
    let fixture = Fixture::new(&[("retry", Some(5), false, None)]);
    let article = &fixture.articles[0];
    let mut state = fail_article(
        normal(&fixture),
        article,
        FailedStage::Summary,
        crate::LlmResultKind::Failed {
            reason: "fixture failure".into(),
        },
    );
    let morning = state.morning_archive.as_mut().unwrap();
    for stage in [
        FailedStage::Scoring,
        FailedStage::Summary,
        FailedStage::Triage,
        FailedStage::Summary,
    ] {
        morning.note_failure(&article.url, stage);
    }
    let (state, save) = request(state, now());
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out,
        [LeftOutArticle {
            url: article.url.clone(),
            title: article.source_title.clone(),
            reason: "failed:triage+summary+scoring".into(),
        }]
    );
}

fn apply_portfolio_writes(stored: &mut BriefingCheckpoint, effects: &[Effect]) {
    for effect in effects {
        if let Effect::SavePortfolioRecord {
            target_key,
            record,
            checkpoint,
            ..
        } = effect
        {
            merge_portfolio_record(stored, target_key, record, *checkpoint);
        }
    }
}

#[test]
fn relaxed_fetch_timestamp_is_retained_as_undated_after_confirmation() {
    let relaxed = "2026-10-03T09:00:00UTC";
    assert!(date(relaxed) < date(LAST));
    assert!(DateTime::parse_from_rfc3339(relaxed).is_err());

    let mut fixture = Fixture::selected();
    let mut unfinished = article("unfinished");
    unfinished.fetched_utc = Some(relaxed.into());
    let url = unfinished.url.clone();
    fixture.articles.push(unfinished);

    let mut checkpoint = persisted(A, record(START, Some(LAST), None));
    let (_, intent) = request(normal(&fixture), date(LAST));
    apply_portfolio_writes(&mut checkpoint, &intent);
    assert!(checkpoint.portfolio[&key(A)]
        .pending_left_out
        .contains_key(&url));

    let confirmed = resolve_window(
        &checkpoint,
        &key(A),
        &observation(sidecar(LAST), Some(windowed(START, LAST))),
        now(),
    )
    .unwrap();
    assert_eq!(confirmed.since_utc, date(LAST));
    assert_eq!(confirmed.record.left_out.get(&url), Some(&None));
}

#[test]
fn window_sequence_accounts_for_membership_export_uniqueness_and_selection() {
    let bootstrap = "2026-09-27T06:00:00.123456Z";
    let boundary = "2026-09-30T10:00:00Z";
    let skipped = "2026-09-28T08:00:00Z";
    let quota_day = "2026-09-29T08:30:00Z";
    let second = "2026-10-01T11:00:00Z";
    let quiet_day = "2026-10-02T11:15:00Z";
    let final_until = "2026-10-03T12:00:00Z";
    let future = "2026-10-03T11:30:00Z";
    let rows = [
        ("first", bootstrap, 99, "first"),
        ("boundary", boundary, 99, "boundary"),
        ("future", future, 99, "future"),
        ("folded", bootstrap, 95, "first"),
        ("excluded", bootstrap, 90, "excluded"),
        ("low", bootstrap, 1, "low"),
    ];
    let mut fixture = Fixture::new(&rows.map(|(name, _, _, _)| (name, Some(5), true, None)));
    let configured = replies(AppState::new());
    for (a, (_, fetched, value, cluster)) in fixture.articles.iter_mut().zip(rows) {
        a.fetched_utc = Some(fetched.into());
        let skey = configured
            .current_summary_cache_key(&a.content_hash)
            .unwrap();
        let key = crate::update::signal_candidate::input_key_for_current_results(
            &configured,
            a,
            &triage(5),
            &skey,
            &summary(),
        )
        .unwrap();
        fixture.scores.insert(
            key,
            SignalCandidateCacheEntry {
                result: score(cluster, value),
                created_at_utc: DATE.into(),
            },
        );
    }
    fixture.exclusions.insert(exclusion("excluded"));
    let mut incomplete = article("incomplete");
    incomplete.fetched_utc = Some(bootstrap.into());
    let mut incomplete_next = article("incomplete-next");
    incomplete_next.fetched_utc = Some(boundary.into());
    let mut incomplete_replay = article("incomplete-replay");
    incomplete_replay.fetched_utc = Some("2026-09-29T09:00:00Z".into());
    let mut incomplete_quiet = article("incomplete-quiet");
    incomplete_quiet.fetched_utc = Some("2026-10-02T09:00:00Z".into());
    let omissions = [
        incomplete,
        incomplete_replay,
        incomplete_next,
        incomplete_quiet,
    ];
    fixture.articles.extend(omissions.iter().cloned());
    let mut recovered = fixture.clone();
    let formerly_incomplete = &omissions[0];
    let triage_key = configured
        .current_triage_cache_key(&formerly_incomplete.content_hash)
        .unwrap();
    let summary_key = configured
        .current_summary_cache_key(&formerly_incomplete.content_hash)
        .unwrap();
    let signal_key = crate::update::signal_candidate::input_key_for_current_results(
        &configured,
        formerly_incomplete,
        &triage(5),
        &summary_key,
        &summary(),
    )
    .unwrap();
    recovered.triages.insert_entry(
        triage_key,
        TriageCacheEntry {
            result: triage(5),
            created_at_utc: DATE.into(),
        },
    );
    recovered.summaries.insert(
        summary_key,
        SummaryCacheEntry {
            result: summary(),
            created_at_utc: DATE.into(),
        },
    );
    recovered.scores.insert(
        signal_key,
        SignalCandidateCacheEntry {
            result: score("recovered", 99),
            created_at_utc: DATE.into(),
        },
    );
    let mut cp = BriefingCheckpoint {
        since_utc: Some(bootstrap.into()),
        ..Default::default()
    };
    let mut confirmed = Vec::new();
    let mut previous = Some(windowed("2026-09-26T00:00:00Z", bootstrap));
    let mut reported = HashSet::new();
    for (until, mark, publish, confirm) in [
        (skipped, SidecarObservation::Missing, true, false),
        (quota_day, sidecar(bootstrap), false, false),
        (boundary, SidecarObservation::Parsed(None), true, true),
        (second, sidecar(boundary), true, true),
        (quiet_day, sidecar(second), false, false),
        (final_until, SidecarObservation::Parsed(None), true, true),
    ] {
        let seen = observation(mark, previous);
        let resolved = resolve_window(&cp, &key(A), &seen, now()).unwrap();
        let active = if until == boundary {
            &recovered
        } else {
            &fixture
        };
        let (state, startup_effects) =
            set_up(metadata_replies(active.hydrate()), cp.clone(), seen, false);
        let mut state = ready_after_setup(
            state,
            &startup_effects,
            &fixture.articles,
            &resolved.since_utc.to_rfc3339(),
            |effects| apply_portfolio_writes(&mut cp, effects),
        );
        let durable = &cp.portfolio[&key(A)];
        if until == skipped {
            assert_eq!(durable.window_start_utc, Some(date(bootstrap)));
            assert_eq!(durable.consumer_confirmed_until_utc, None);
        } else if until == second {
            assert!(durable.confirmation_tracked);
            assert!(!durable.pending_under_tracking);
            assert_eq!(durable.pending_until_utc, None);
            assert_eq!(durable.last_archive_until_utc, Some(date(boundary)));
            assert_eq!(durable.consumer_confirmed_until_utc, Some(date(boundary)));
        }
        let threshold = state.signal_candidate_threshold();
        let excluded = state.signal_exclusions().excluded();
        let deliberate_omissions: HashSet<_> = state
            .saved_results_entries()
            .filter(|entry| {
                entry.signal.as_ref().is_some_and(|score| {
                    score.signal_score < threshold
                        || excluded.contains(&exclusion(&score.signal_key))
                })
            })
            .map(|entry| entry.article.url.clone())
            .collect();
        if until == quota_day {
            state.halt_model_dispatch(crate::state::ModelDispatchHalt::RunQuota("limit".into()));
        }
        let (state, effects) = request(state, date(until));
        apply_portfolio_writes(&mut cp, &effects);
        if !publish {
            if until == quota_day {
                assert!(effects.is_empty());
                assert_outcome(
                    &state,
                    BatchArchiveStatus::CycleFailed,
                    Some(BatchArchiveReason::QuotaHalted),
                );
                assert_eq!(state.batch_archive_since_utc(), Some(date(bootstrap)));
            } else {
                let (state, effects) = acknowledge(state, &effects);
                assert!(effects.is_empty());
                assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
                let left_out = &state.batch_archive_outcome().unwrap().left_out;
                assert_eq!(left_out.len(), 1);
                assert_eq!(left_out[0].url, omissions[3].url);
                assert!(reported.insert(left_out[0].url.clone()));
            }
            continue;
        }
        assert_eq!(cp.portfolio[&key(A)].pending_until_utc, Some(date(until)));
        let (state, effects) = acknowledge(state, &effects);
        let (window, ordered_urls, folds, disposition) = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::ArchiveRequested {
                    window,
                    ordered_urls,
                    folds,
                    external: Some(external),
                    ..
                } => Some((window, ordered_urls, folds, external.disposition)),
                _ => None,
            })
            .expect("durable intent releases publication");
        let replaced = matches!(disposition, PreviousArchiveDisposition::Replace { .. });
        assert_eq!(replaced, until == second || until == final_until);
        if replaced {
            let replaced_end = previous.and_then(ArchiveIndex::window_until).unwrap();
            assert!(cp.portfolio[&key(A)]
                .consumer_confirmed_until_utc
                .is_some_and(|evidence| evidence >= replaced_end));
        }
        previous = Some(windowed(&resolved.since_utc.to_rfc3339(), until));
        let (state, save) = completed(state);
        let state = if until == boundary {
            let (state, _) = update(
                state,
                Msg::PortfolioRecordSaved {
                    save_id: save_id(&save),
                    result: Err("crash before checkpoint".into()),
                },
            );
            assert_outcome(
                &state,
                BatchArchiveStatus::Exported,
                Some(BatchArchiveReason::CheckpointNotSaved),
            );
            let stored = &cp.portfolio[&key(A)];
            assert_eq!(stored.pending_until_utc, Some(date(boundary)));
            assert!(stored.pending_under_tracking);
            assert_eq!(stored.last_archive_until_utc, Some(date(skipped)));
            assert!(stored.pending_left_out.contains_key(&omissions[1].url));
            assert!(!ordered_urls.contains(&formerly_incomplete.url));
            state
        } else {
            apply_portfolio_writes(&mut cp, &save);
            let (state, _) = acknowledge(state, &save);
            assert_outcome(&state, BatchArchiveStatus::Exported, None);
            state
        };
        for omission in &state.batch_archive_outcome().unwrap().left_out {
            assert_eq!(omission.reason, "not_finished");
            assert!(fixture.articles.iter().any(|a| a.url == omission.url
                && a.source_title == omission.title
                && window.contains(a.fetched_utc.as_deref())));
            assert!(reported.insert(omission.url.clone()));
        }
        if confirm {
            confirmed.push((window, ordered_urls, folds, deliberate_omissions));
        }
        if until == boundary {
            // Set the desktop checkpoint, run B against its own seed, then clear
            // the desktop checkpoint before returning to A and reconciling P.
            cp.set_since_utc(Some(boundary.into()));
            let (other, startup_effects) = set_up_for(
                metadata_replies(fixture.hydrate()),
                B,
                cp.clone(),
                observation(SidecarObservation::Missing, None),
                true,
            );
            let other = ready_after_setup(
                other,
                &startup_effects,
                &fixture.articles,
                boundary,
                |effects| apply_portfolio_writes(&mut cp, effects),
            );
            let (other, save) = request(other, date(second));
            apply_portfolio_writes(&mut cp, &save);
            let (other, effects) = acknowledge(other, &save);
            assert!(effects
                .iter()
                .any(|effect| matches!(effect, Effect::ArchiveRequested { .. })));
            let (other, save) = completed(other);
            apply_portfolio_writes(&mut cp, &save);
            let _ = acknowledge(other, &save);
            assert_eq!(cp.portfolio[&key(B)].window_start_utc, Some(date(boundary)));
            cp.set_since_utc(None);
        }
    }
    // 1. Window membership is exhaustive and disjoint for dated corpus articles.
    for article in &fixture.articles {
        assert_eq!(
            confirmed
                .iter()
                .filter(|(w, _, _, _)| w.contains(article.fetched_utc.as_deref()))
                .count(),
            1,
            "{}",
            article.url
        );
    }
    // 2. Each exported URL belongs to that archive's half-open window.
    for (window, urls, _, _) in &confirmed {
        assert!(urls.iter().all(|url| fixture
            .articles
            .iter()
            .any(|a| a.url == *url && window.contains(a.fetched_utc.as_deref()))));
    }
    // 3. No document appears in two confirmed archives.
    let mut once = HashSet::new();
    for (_, urls, _, _) in &confirmed {
        for url in urls {
            assert!(once.insert(url));
        }
    }
    // 4. Each unexported member has a concrete selection or left-out explanation.
    assert_eq!(reported, omissions.into_iter().map(|a| a.url).collect());
    for (window, urls, folds, deliberate_omissions) in &confirmed {
        for a in fixture
            .articles
            .iter()
            .filter(|a| window.contains(a.fetched_utc.as_deref()) && !urls.contains(&a.url))
        {
            assert!(
                deliberate_omissions.contains(&a.url)
                    || reported.contains(&a.url)
                    || folds.values().flatten().any(|member| member.url == a.url),
                "unexplained omission: {}",
                a.url
            );
        }
    }
}

#[test]
fn stale_prepared_reply_cannot_save_or_publish() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    assert_eq!(state.batch_archive_preparing(), Some(9));
    let (state, effects) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 8,
            doc_count: 1,
            unavailable: Vec::new(),
        },
    );
    assert!(effects.is_empty());
    assert_eq!(state.batch_archive_preparing(), Some(9));
    assert!(state.batch_archive_pending_record_save().is_none());
    assert!(state.batch_archive_publication().is_none());
}

fn prepared_with_missing_article(survivor: bool) -> (AppState, Vec<Effect>) {
    let mut articles = vec![
        ("z-unfinished", None, false, None),
        ("missing", Some(5), true, Some((95, "missing"))),
    ];
    if survivor {
        articles.push(("good", Some(5), true, Some((90, "good"))));
    }
    let (state, _) = export(normal(&Fixture::new(&articles)), now());
    update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: usize::from(survivor),
            unavailable: vec![article("missing").url],
        },
    )
}

#[test]
fn survivors_put_unavailable_urls_in_the_intent_before_publishing() {
    let (state, save) = prepared_with_missing_article(true);
    let [Effect::SavePortfolioRecord {
        record, checkpoint, ..
    }] = save.as_slice()
    else {
        panic!("only the intent save may precede publication");
    };
    assert_eq!(
        record.pending_left_out.get(&article("missing").url),
        Some(&Some(date(DATE)))
    );
    assert_eq!(
        record.pending_left_out.get(&article("z-unfinished").url),
        Some(&Some(date(DATE)))
    );
    assert_eq!(record.pending_until_utc, Some(now()));
    assert_eq!(*checkpoint, CheckpointWrite::Unchanged);
    let (state, publish) = acknowledge(state, &save);
    assert!(matches!(
        publish.as_slice(),
        [Effect::PublishPreparedArchive { request_id: 9 }]
    ));
    let (state, completion) = published(state, 1);
    let (state, _) = acknowledge(state, &completion);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out[0].reason,
        "article_unavailable"
    );
}

#[test]
fn no_survivor_moves_pending_omissions_and_unavailable_urls_to_left_out() {
    let (state, save) = prepared_with_missing_article(false);
    let [Effect::SavePortfolioRecord {
        record, checkpoint, ..
    }] = save.as_slice()
    else {
        panic!("expected a record save only");
    };
    assert_eq!(*checkpoint, CheckpointWrite::Unchanged);
    assert_eq!(record.pending_until_utc, None);
    assert!(!record.pending_under_tracking);
    assert!(record.pending_left_out.is_empty());
    assert_eq!(record.last_archive_until_utc, Some(date(LAST)));
    for name in ["missing", "z-unfinished"] {
        assert_eq!(
            record.left_out.get(&article(name).url),
            Some(&Some(date(DATE)))
        );
    }
    let (state, effects) = acknowledge(state, &save);
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(state.archive_export_in_flight(), None);
    assert_eq!(state.view().archive_export_notice, None);
    let omitted = &state.batch_archive_outcome().unwrap().left_out;
    assert_eq!(omitted.len(), 2);
    assert_eq!(omitted[0].reason, "article_unavailable");
    assert_eq!(omitted[0].title.as_deref(), Some("missing"));
    assert_eq!(omitted[1].reason, "not_finished");
}

fn check_prepared_save_failure(survivor: bool, status: BatchArchiveStatus) {
    let (state, save) = prepared_with_missing_article(survivor);
    let (state, effects) = update(
        state,
        Msg::PortfolioRecordSaved {
            save_id: save_id(&save),
            result: Err("record write refused".into()),
        },
    );
    assert!(effects.is_empty());
    assert_outcome(&state, status, Some(BatchArchiveReason::RecordNotSaved));
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    assert_eq!(state.archive_export_in_flight(), None);
    assert_eq!(state.view().archive_export_notice, None);
}

#[test]
fn no_survivor_save_failure_reports_record_not_saved() {
    check_prepared_save_failure(false, BatchArchiveStatus::CycleFailed);
}

#[test]
fn survivor_intent_save_failure_reports_record_not_saved() {
    check_prepared_save_failure(true, BatchArchiveStatus::ExportFailed);
}

#[test]
fn morning_processing_failure_at_start() {
    check_processing_failure(false);
}

#[test]
fn morning_processing_failure_on_later_load() {
    check_processing_failure(true);
}

fn check_processing_failure(later: bool) {
    let f = Fixture::new(&[
        ("low", Some(1), false, None),
        ("missing", None, false, None),
    ]);
    let stored = persisted(A, record(START, Some(LAST), None));
    let (state, _) = set_up(
        metadata_replies(f.hydrate()),
        stored,
        observation(SidecarObservation::Missing, None),
        true,
    );
    let state = load_window_with_projection(state, &f.articles[..1], &f.articles, START);
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        },
    );
    let state = crate::update(state, Msg::PollStarted { total: 1 }).0;
    let state = if later {
        let (state, _) = crate::fixture_support::complete_processing_start(state, effects, 100_000);
        assert!(state.processing_start.is_none());
        let mut state = crate::update(
            state,
            Msg::EvaluatePreTriageRefresh {
                ordered_urls: f.articles.iter().map(|a| a.url.clone()).collect(),
                triggered_by_job_done: true,
            },
        )
        .0;
        for _ in 0..200 {
            state = crate::update(state, Msg::tick_at(now())).0;
            if state.triage_in_flight_request_id().is_some() {
                break;
            }
        }
        let request_id = state.triage_in_flight_request_id().unwrap();
        crate::update(
            state,
            Msg::TriageArticlesLoadFailed {
                request_id,
                reason: "load".into(),
            },
        )
        .0
    } else {
        let request_id = state
            .processing_start
            .as_ref()
            .unwrap()
            .configuration_request
            .unwrap();
        crate::update(
            state,
            Msg::ProcessingConfigurationFailed {
                request_id,
                reason: "configuration".into(),
            },
        )
        .0
    };
    let state = crate::update(state, Msg::AllSourcesPollEnded).0;
    assert!(state.run_progress().unwrap().is_terminal());
    assert!(state.run_failures().processing_failure.is_some());
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::SavedResultsUnavailable),
    );
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn morning_gate_orders_ai_unavailable_and_emits_no_effects() {
    use crate::state::ModelDispatchHalt as H;
    use BatchArchiveReason as R;
    let facts = GateFacts {
        interrupted: false,
        runtime_state_withheld: false,
        result_store_refused: false,
        readiness: Readiness::Ready,
        processing_failed: false,
        source_registry_failed: false,
        ai_available: false,
        model_halt: None,
        sources_scanned: 1,
        failed_sources: 0,
    };
    for (input, expected) in [
        (facts, R::AiUnavailable),
        (
            GateFacts {
                runtime_state_withheld: true,
                ..facts
            },
            R::RuntimeStateUnreadable,
        ),
        (
            GateFacts {
                processing_failed: true,
                ..facts
            },
            R::SavedResultsUnavailable,
        ),
        (
            GateFacts {
                source_registry_failed: true,
                ..facts
            },
            R::SourceRegistryUnreadable,
        ),
        (
            GateFacts {
                model_halt: Some(&H::AccessRefused("denied".into())),
                ..facts
            },
            R::AiAccessRefused,
        ),
        (
            GateFacts {
                model_halt: Some(&H::RunQuota("quota".into())),
                ..facts
            },
            R::AiUnavailable,
        ),
        (
            GateFacts {
                ai_available: true,
                model_halt: Some(&H::WorkerStopped),
                ..facts
            },
            R::AiUnavailable,
        ),
    ] {
        assert_eq!(morning_block_reason(input), Some(expected));
    }
    let state = normal(&Fixture::selected());
    let (state, _) = update(
        state,
        Msg::LlmWorkerStopped {
            reason: "AI worker stopped".into(),
        },
    );
    assert_cycle_failed(state, R::AiUnavailable);
}

fn worker_fault() -> crate::LlmResultKind {
    crate::LlmResultKind::SystemFailure {
        reason: crate::SystemFailureReason::WorkerFault { stopping: false },
    }
}

#[test]
fn system_failed_article_waits() {
    for fetched in [Some(DATE), None, Some("unknown")] {
        let mut fixture = Fixture::new(&[("retry", Some(5), false, None)]);
        fixture.articles[0].fetched_utc = fetched.map(str::to_owned);
        let state = fail_article(
            normal(&fixture),
            &fixture.articles[0],
            FailedStage::Summary,
            worker_fault(),
        );
        let (state, effects) = request(state, date("2026-10-10T08:59:59.999Z"));
        assert!(saved_record(&effects).waiting.contains_key(RETRY));
        let (state, _) = acknowledge(state, &effects);
        assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
        assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    }
}

#[test]
fn success_clears_only_the_recovered_waiting_stage() {
    let fixture = Fixture::new(&[("retry", Some(5), false, None)]);
    let url = &fixture.articles[0].url;
    let success = crate::LlmResultKind::Success {
        output_json: "{}".into(),
        input_tokens: 10,
        output_tokens: 5,
        prompt_version: 1,
        resolved_model: "test-model".into(),
    };
    for recover_scoring in [false, true] {
        let mut state = normal(&fixture);
        let morning = state.morning_archive.as_mut().unwrap();
        for stage in [FailedStage::Summary, FailedStage::Scoring] {
            morning.note_result(url, stage, &worker_fault(), true);
        }
        morning.note_result(url, FailedStage::Summary, &success, false);
        if recover_scoring {
            morning.note_result(url, FailedStage::Scoring, &success, false);
        }
        let (state, effects) = request(state, now());
        assert_eq!(
            saved_record(&effects).waiting.contains_key(RETRY),
            !recover_scoring
        );
        let (state, _) = acknowledge(state, &effects);
        assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
        assert_eq!(
            state.batch_archive_outcome().unwrap().left_out.is_empty(),
            !recover_scoring
        );
    }
}

#[test]
fn week_old_system_failed_article_is_named() {
    let fixture = Fixture::new(&[("retry", Some(5), false, None)]);
    let state = fail_article(
        normal(&fixture),
        &fixture.articles[0],
        FailedStage::Summary,
        worker_fault(),
    );
    let (state, save) = request(state, date("2026-10-10T09:00:00Z"));
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out[0].reason,
        "failed:summary"
    );
}

#[test]
fn content_failure_overrides_waiting_in_either_order() {
    for first in [true, false] {
        let fixture = Fixture::new(&[("retry", Some(5), false, None)]);
        let mut state = normal(&fixture);
        for (stage, system) in [
            (FailedStage::Summary, first),
            (FailedStage::Scoring, !first),
        ] {
            let result = if system {
                worker_fault()
            } else {
                crate::LlmResultKind::Failed {
                    reason: "content".into(),
                }
            };
            state = fail_article(state, &fixture.articles[0], stage, result);
        }
        let (state, save) = request(state, now());
        let (state, _) = acknowledge(state, &save);
        assert_eq!(
            state.batch_archive_outcome().unwrap().left_out[0].reason,
            "failed:summary+scoring"
        );
    }
}

fn saved_record(effects: &[Effect]) -> &PortfolioRecord {
    let [Effect::SavePortfolioRecord { record, .. }] = effects else {
        panic!("expected a portfolio write")
    };
    record
}

#[test]
fn record_without_waiting_loads() {
    assert_eq!(pre_tracking_record(None), record(START, Some(LAST), None));
}

fn waiting_request(survivor: bool) -> (AppState, Vec<Effect>) {
    let mut rows = vec![("retry", Some(5), false, None)];
    if survivor {
        rows.push(("ready", Some(5), true, Some((99, "ready"))));
    }
    let f = Fixture::new(&rows);
    let state = fail_article(
        normal(&f),
        &f.articles[0],
        FailedStage::Summary,
        worker_fault(),
    );
    request(state, now())
}

const RETRY: &str = "https://meter.example/retry";

#[test]
fn waiting_article_is_not_left_out_and_is_saved_with_the_intent() {
    let (state, effects) = waiting_request(true);
    let r = saved_record(&effects);
    assert!(r.waiting.is_empty());
    assert!(r.pending_left_out.is_empty());
    assert_eq!(r.pending_waiting[RETRY].fetched_utc, Some(date(DATE)));
    let (state, _) = acknowledge(state, &effects);
    let (state, save) = published(release_publication(state), 1);
    let (state, _) = acknowledge(state, &save);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn waiting_articles_survive_every_completion_path() {
    let (state, intent) = waiting_request(true);
    let (state, _) = acknowledge(state, &intent);
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 1,
            unavailable: vec![],
        },
    );
    let checkpoint = persisted(A, saved_record(&save).clone());
    let (state, _) = acknowledge(state, &save);
    let (_, completed) = published(state, 1);
    let normal = saved_record(&completed);
    assert_eq!(normal.waiting[RETRY].fetched_utc, Some(date(DATE)));
    for matched in [true, false] {
        let seen = observation(
            SidecarObservation::Missing,
            matched.then(|| windowed(START, &now().to_rfc3339())),
        );
        let recovered = resolve_window(&checkpoint, &key(A), &seen, now())
            .unwrap()
            .record;
        if matched {
            assert_eq!(recovered, *normal);
        } else {
            assert_eq!(recovered, record(START, Some(LAST), None));
        }
    }
}

#[test]
fn nothing_new_run_records_waiting_articles() {
    let (state, effects) = waiting_request(false);
    let r = saved_record(&effects);
    assert!(r.left_out.is_empty());
    assert_eq!(r.waiting[RETRY].fetched_utc, Some(date(DATE)));
    let (state, _) = acknowledge(state, &effects);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
}

fn carried_record(fetched: Option<&str>) -> PortfolioRecord {
    let mut r = record(LAST, Some(LAST), None);
    r.waiting.insert(
        RETRY.into(),
        WaitingArticle {
            fetched_utc: fetched.map(date),
            first_wait_utc: now(),
            published_until_utc: None,
        },
    );
    r
}

fn retry_state(f: &Fixture, r: PortfolioRecord) -> AppState {
    ready(
        f,
        persisted(A, r),
        observation(SidecarObservation::Missing, None),
        true,
        LAST,
    )
}

#[test]
fn content_failure_after_a_system_failure_is_left_out() {
    let f = Fixture::new(&[("retry", Some(5), false, None)]);
    let state = fail_article(
        retry_state(&f, carried_record(Some(DATE))),
        &f.articles[0],
        FailedStage::Summary,
        crate::LlmResultKind::Failed {
            reason: "content".into(),
        },
    );
    let (state, save) = request(state, now());
    assert!(saved_record(&save).left_out.contains_key(RETRY));
    let (state, _) = acknowledge(state, &save);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out[0].reason,
        "failed:summary"
    );
}

#[test]
fn unprocessed_article_is_named_after_seven_days() {
    let f = Fixture::new(&[("retry", None, false, None)]);
    let mut state = retry_state(&f, carried_record(Some(DATE)));
    state.morning_archive.as_mut().unwrap().note_result(
        RETRY,
        FailedStage::Triage,
        &worker_fault(),
        true,
    );
    let (state, save) = request(state, date(DATE) + chrono::Duration::days(7));
    assert!(saved_record(&save).left_out.contains_key(RETRY));
    let (state, _) = acknowledge(state, &save);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out[0].reason,
        "failed:triage"
    );
}

#[test]
fn undated_waiting_article_counts_from_its_first_wait() {
    let f = Fixture::new_at(&[("retry", Some(5), false, None)], "unknown");
    let mut r = record(START, Some(LAST), None);
    for day in [0, 6, 7] {
        let state = ready(
            &f,
            persisted(A, r),
            observation(SidecarObservation::Missing, None),
            true,
            START,
        );
        let state = fail_article(state, &f.articles[0], FailedStage::Summary, worker_fault());
        let (_, save) = request(state, now() + chrono::Duration::days(day));
        r = saved_record(&save).clone();
        assert_eq!(r.left_out.contains_key(RETRY), day == 7);
    }
}

#[test]
fn processed_carried_article_is_never_named_for_age() {
    let f = Fixture::new(&[("retry", Some(5), true, Some((99, "ready")))]);
    let mut r = carried_record(Some(DATE));
    for day in [6, 9] {
        let (state, effect) = export(retry_state(&f, r), now() + chrono::Duration::days(day));
        assert!(
            matches!(effect,Effect::ArchiveRequested{ordered_urls,..} if ordered_urls==[RETRY])
        );
        let (state, save) = published(release_publication(state), 1);
        r = saved_record(&save).clone();
        let (state, _) = acknowledge(state, &save);
        assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    }
}

#[test]
fn carried_membership_spans_every_layer() {
    let old = "2026-09-29T09:00:00Z";
    let mut f = Fixture::new_at(
        &[
            ("retry", Some(5), true, Some((99, "event"))),
            ("old", Some(5), true, Some((98, "other"))),
            ("recent", Some(5), true, Some((97, "recent"))),
            ("today", Some(5), true, Some((96, "event"))),
        ],
        old,
    );
    let configured = replies(AppState::new());
    for (i, fetched, value, cluster) in [(2, DATE, 97, "recent"), (3, PENDING, 96, "event")] {
        let a = &mut f.articles[i];
        a.fetched_utc = Some(fetched.into());
        let summary_key = configured
            .current_summary_cache_key(&a.content_hash)
            .unwrap();
        let key = crate::update::signal_candidate::input_key_for_current_results(
            &configured,
            a,
            &triage(5),
            &summary_key,
            &summary(),
        )
        .unwrap();
        f.scores.insert(
            key,
            SignalCandidateCacheEntry {
                result: score(cluster, value),
                created_at_utc: DATE.into(),
            },
        );
    }
    let state = retry_state(&f, carried_record(Some(old)));
    assert!(state
        .saved_results_for_url(RETRY)
        .is_some_and(|entry| entry.in_window));
    assert!(
        !state
            .saved_results_for_url(&f.articles[2].url)
            .unwrap()
            .in_window
    );
    let (_, effect) = export(state, now());
    let Effect::ArchiveRequested {
        ordered_urls,
        folds,
        annotations,
        priority_snapshot,
        ..
    } = effect
    else {
        unreachable!()
    };
    assert_eq!(ordered_urls, [RETRY]);
    assert_eq!(folds[RETRY][0].url, f.articles[3].url);
    assert_eq!(annotations.len(), 2);
    assert_eq!(annotations[RETRY].priority, Some(5));
    assert_eq!(priority_snapshot.len(), 2);
    assert_eq!(priority_snapshot[RETRY], 5);
}

#[test]
fn confirmed_undated_carry_is_not_exported_again() {
    let f = Fixture::new_at(&[("retry", Some(5), true, Some((99, "ready")))], "unknown");
    let (state, _) = export(retry_state(&f, carried_record(None)), date(PENDING));
    let (_, save) = published(release_publication(state), 1);
    let r = saved_record(&save);
    assert_eq!(r.waiting[RETRY].published_until_utc, Some(date(PENDING)));
    let state = ready(
        &f,
        persisted(A, r.clone()),
        observation(sidecar(PENDING), Some(windowed(LAST, PENDING))),
        true,
        PENDING,
    );
    assert!(state
        .morning_archive
        .as_ref()
        .unwrap()
        .resolved_record()
        .waiting
        .is_empty());
    let (state, effects) = request(state, now());
    assert!(effects.is_empty());
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
}

#[test]
fn processed_carry_below_cutoff_ends_its_wait_on_empty_save() {
    let f = Fixture::new(&[("retry", Some(1), false, None)]);
    let (state, save) = request(retry_state(&f, carried_record(Some(DATE))), now());
    let r = saved_record(&save);
    assert!(r.waiting.is_empty());
    assert!(r.left_out.is_empty());
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn carried_article_below_cutoff_counts_only_in_coverage() {
    check_passed_over_carry(("retry", Some(1), false, None), false);
}

#[test]
fn carried_article_excluded_by_hand_counts_only_in_coverage() {
    check_passed_over_carry(("retry", Some(5), true, Some((95, "retry"))), true);
}

fn check_passed_over_carry(row: FixtureRow<'_>, exclude: bool) {
    let f = Fixture::new(&[row, ("ready", Some(5), true, Some((99, "ready")))]);
    let ready_url = &f.articles[1].url;
    let mut original = carried_record(Some(DATE));
    original
        .waiting
        .insert(ready_url.clone(), original.waiting[RETRY].clone());
    let mut state = retry_state(&f, original.clone());
    if exclude {
        let key = state.pre_triage().entry_for_url(RETRY).unwrap().key.clone();
        state
            .pre_triage_mut()
            .set_manual_decision(&key, crate::ManualDecision::Exclude)
            .unwrap();
        state.rebuild_saved_results();
        assert!(!state.saved_results_for_url(RETRY).unwrap().actionable);
    }
    let (state, effect) = export(state, now());
    let Effect::ArchiveRequested {
        ordered_urls,
        window,
        external: Some(target),
        summaries,
        annotations,
        priority_snapshot,
        folds,
        use_summaries,
        ..
    } = effect
    else {
        unreachable!()
    };
    assert_eq!(ordered_urls, std::slice::from_ref(ready_url));
    let dir = tempfile::tempdir().unwrap();
    for (i, article) in f.articles.iter().enumerate() {
        std::fs::write(dir.path().join(format!("{i}.md")), format!(
            "---\nurl: {:?}\ntitle: \"Test {i}\"\ntoken_count: 2\nfetched_utc: \"{DATE}\"\nencoding: \"UTF-8\"\n---\n\nBody {i}\n", article.url
        )).unwrap();
    }
    let archive = harvester_engine::prepare_triage_archive_with(
        dir.path(),
        harvester_engine::ArchiveTarget::External {
            path: &dir.path().join("archive.md"),
        },
        &ordered_urls,
        window,
        &target.membership,
        use_summaries,
        &summaries,
        &annotations,
        &priority_snapshot,
        Some(&folds),
        None,
        &mut |_| {},
    )
    .unwrap();
    let summary = archive.summary();
    assert_eq!(summary.doc_count, 1);
    assert_eq!(summary.window_count, Some(2));
    let mut counts = [0; 6];
    counts[usize::from(5 - row.1.unwrap())] = 1;
    assert_eq!(summary.unexported_by_priority, Some(counts));
    assert!(summary.unavailable.is_empty());
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: summary.doc_count,
            unavailable: summary.unavailable.clone(),
        },
    );
    let intent = saved_record(&save);
    assert_eq!(intent.waiting, original.waiting);
    let checkpoint = persisted(A, intent.clone());
    let recover = |end: &str| {
        resolve_window(
            &checkpoint,
            &key(A),
            &observation(SidecarObservation::Missing, Some(windowed(LAST, end))),
            now(),
        )
        .unwrap()
        .record
    };
    assert_eq!(recover(PENDING), original);
    let (state, _) = acknowledge(state, &save);
    let (state, completion) = published(state, 1);
    let completed = saved_record(&completion);
    assert!(!completed.waiting.contains_key(RETRY));
    assert!(completed.left_out.is_empty());
    assert_eq!(recover(&window.until_utc().to_rfc3339()), *completed);
    let (state, _) = acknowledge(state, &completion);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
    let (state, _) = export(
        retry_state(&f, completed.clone()),
        now() + chrono::Duration::days(1),
    );
    let (state, save) = published(release_publication(state), 1);
    let (state, _) = acknowledge(state, &save);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn carried_article_without_a_saved_result_is_named_unavailable() {
    let f = Fixture::new_at(&[("other", Some(1), false, None)], PENDING);
    let state = retry_state(&f, carried_record(Some(DATE)));
    assert!(state.saved_results_for_url(RETRY).is_none());
    let (state, save) = request(state, now());
    let r = saved_record(&save);
    assert!(r.waiting.is_empty());
    assert_eq!(r.left_out[RETRY], Some(date(DATE)));
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert_eq!(
        state.batch_archive_outcome().unwrap().left_out,
        [LeftOutArticle {
            url: RETRY.into(),
            title: None,
            reason: ARTICLE_UNAVAILABLE.into()
        }]
    );
}

#[test]
fn waiting_notice_keeps_the_original_url() {
    let mut f = Fixture::new(&[("retry", Some(5), false, None)]);
    f.articles[0].url.push_str("#original");
    let state = fail_article(
        normal(&f),
        &f.articles[0],
        FailedStage::Summary,
        worker_fault(),
    );
    let (state, save) = request(state, now());
    assert!(saved_record(&save).waiting.contains_key(RETRY));
    let (state, _) = acknowledge(state, &save);
    assert_eq!(
        state.batch_archive_waiting_urls(),
        std::slice::from_ref(&f.articles[0].url)
    );
}

#[test]
fn zero_survivors_save_waits_and_omissions_together() {
    let lost = "https://meter.example/ready";
    let mut f = Fixture::new(&[
        ("retry", Some(5), false, None),
        ("ready", Some(5), true, Some((99, "ready"))),
        ("low", Some(1), false, None),
    ]);
    f.articles[0].fetched_utc = Some(PENDING.into());
    let mut r = carried_record(Some(DATE));
    let carry = r.waiting.remove(RETRY).unwrap();
    for article in &f.articles[1..] {
        r.waiting.insert(article.url.clone(), carry.clone());
    }
    let state = fail_article(
        retry_state(&f, r),
        &f.articles[0],
        FailedStage::Summary,
        worker_fault(),
    );
    let (state, intent) = request(state, now());
    assert!(!saved_record(&intent).waiting.contains_key(RETRY));
    assert!(saved_record(&intent).pending_waiting[lost]
        .published_until_utc
        .is_some());
    let (state, _) = acknowledge(state, &intent);
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 0,
            unavailable: vec![lost.into()],
        },
    );
    let r = saved_record(&save);
    assert!(r.waiting.contains_key(RETRY));
    assert!(r
        .waiting
        .values()
        .all(|article| article.published_until_utc.is_none()));
    assert!(r.pending_until_utc.is_none());
    assert!(r.pending_waiting.is_empty());
    assert!(r.left_out.contains_key(lost));
    assert_eq!(r.waiting.len(), 1);
    assert_eq!(r.left_out.len(), 1);
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
}

#[test]
fn a_late_confirmation_of_the_first_carry_retires_its_replay() {
    let mut r = carried_record(Some(DATE));
    r.waiting.get_mut(RETRY).unwrap().published_until_utc = Some(date(PENDING));
    let f = Fixture::new(&[("retry", None, false, None)]);
    let mut state = retry_state(&f, r);
    state.morning_archive.as_mut().unwrap().note_result(
        RETRY,
        FailedStage::Triage,
        &worker_fault(),
        true,
    );
    let (state, effect) = export(state, now() + chrono::Duration::days(9));
    assert!(matches!(effect,Effect::ArchiveRequested{ordered_urls,..} if ordered_urls==[RETRY]));
    let (_, save) = published(release_publication(state), 1);
    let checkpoint = persisted(A, saved_record(&save).clone());
    let resolved = resolve_window(
        &checkpoint,
        &key(A),
        &observation(sidecar(PENDING), None),
        now() + chrono::Duration::days(10),
    )
    .unwrap();
    assert!(resolved.record.waiting.is_empty());
    assert!(resolved.record.left_out.is_empty());
}

fn has_exclusion(state: &AppState) -> bool {
    state
        .signal_exclusions()
        .excluded()
        .contains(&exclusion("excluded"))
}

fn assert_exclusion_ended(state: &AppState, effects: &[Effect]) {
    assert!(!has_exclusion(state));
    let writes: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::PersistSignalCandidateOverrides { overrides } => Some(overrides),
            _ => None,
        })
        .collect();
    assert_eq!(writes.len(), 1);
    assert!(writes[0].is_empty());
}

#[test]
fn morning_preparation_keeps_exclusions_until_publication_completes() {
    let (state, intent) = request(normal(&Fixture::selected()), now());
    let (state, effects) = acknowledge(state, &intent);
    assert!(has_exclusion(&state));
    assert!(!effects
        .iter()
        .any(|e| matches!(e, Effect::PersistSignalCandidateOverrides { .. })));
    assert!(has_exclusion(&release_publication(state)));
}

#[test]
fn morning_publication_failure_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let state = update(
        release_publication(state),
        Msg::BatchArchivePublicationFailed {
            request_id: 9,
            reason: "disk".into(),
            previous_kept: None,
            previous_superseded: false,
        },
    )
    .0;
    assert!(has_exclusion(&state));
}

#[test]
fn interrupted_morning_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let state = update(state, Msg::BatchArchiveInterrupted).0;
    let state = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 1,
            unavailable: vec![],
        },
    )
    .0;
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::Interrupted),
    );
    assert!(has_exclusion(&state));
}

#[test]
fn zero_document_morning_keeps_exclusions() {
    let (state, _) = export(normal(&Fixture::selected()), now());
    let (state, save) = update(
        state,
        Msg::BatchArchivePrepared {
            request_id: 9,
            doc_count: 0,
            unavailable: vec![],
        },
    );
    let (state, _) = acknowledge(state, &save);
    assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
    assert!(has_exclusion(&state));
}

#[test]
fn gate_blocked_morning_keeps_exclusions() {
    let state = update(normal(&Fixture::selected()), Msg::BatchArchiveInterrupted).0;
    let state = request(state, now()).0;
    assert_outcome(
        &state,
        BatchArchiveStatus::CycleFailed,
        Some(BatchArchiveReason::Interrupted),
    );
    assert!(has_exclusion(&state));
}

#[test]
fn morning_completion_ends_exclusions_after_the_record_write() {
    for saved in [true, false] {
        let (state, save) = completed(export(normal(&Fixture::selected()), now()).0);
        assert!(has_exclusion(&state));
        let (state, effects) = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: save_id(&save),
                result: if saved { Ok(()) } else { Err("disk".into()) },
            },
        );
        if saved {
            assert_exclusion_ended(&state, &effects)
        } else {
            assert_outcome(
                &state,
                BatchArchiveStatus::Exported,
                Some(BatchArchiveReason::CheckpointNotSaved),
            );
            assert!(has_exclusion(&state));
        }
    }
}

#[test]
fn startup_reconciliation_ends_exclusions_of_the_published_window() {
    for (bound, saved) in [(PENDING, true), (LAST, true), (PENDING, false)] {
        let (state, save) = set_up(
            metadata_replies(Fixture::selected().hydrate()),
            persisted(A, record(START, Some(LAST), Some(PENDING))),
            observation(SidecarObservation::Missing, Some(windowed(START, bound))),
            false,
        );
        assert!(has_exclusion(&state));
        let (state, effects) = update(
            state,
            Msg::PortfolioRecordSaved {
                save_id: save_id(&save),
                result: if saved { Ok(()) } else { Err("disk".into()) },
            },
        );
        if saved && bound == PENDING {
            assert_exclusion_ended(&state, &effects)
        } else {
            assert!(has_exclusion(&state))
        }
    }
}

#[test]
fn morning_compares_with_the_checkpoint_not_its_window_start() {
    let state = normal(&Fixture::selected());
    assert_eq!(state.briefing_since_utc(), Some(date(START)));
    let (state, effects) = update(
        state,
        Msg::SignalCandidateOverridesLoaded {
            overrides: vec![crate::SignalOverride {
                key: exclusion("excluded"),
                window: Some(crate::ExclusionWindow {
                    since_utc: Some(date(DESKTOP)),
                }),
            }],
        },
    );
    assert!(has_exclusion(&state));
    assert!(effects.is_empty());
    let (state, effect) = export(state, now());
    assert!(
        matches!(effect,Effect::ArchiveRequested{ordered_urls,..} if !ordered_urls.contains(&article("c").url))
    );
    assert!(has_exclusion(&state));
    let (state, save) = completed(state);
    let (state, effects) = acknowledge(state, &save);
    assert_exclusion_ended(&state, &effects);
}
