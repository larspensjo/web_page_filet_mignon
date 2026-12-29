//! The save, publish and acknowledge sequence, and its failures.

use super::*;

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
