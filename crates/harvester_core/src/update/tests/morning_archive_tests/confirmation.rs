//! When a consumer confirmation lets the next archive replace the previous one.

use super::*;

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
