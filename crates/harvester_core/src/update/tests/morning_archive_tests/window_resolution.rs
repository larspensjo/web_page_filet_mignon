//! How the stored record, the sidecar and the previous archive decide the next window.

use super::*;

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
