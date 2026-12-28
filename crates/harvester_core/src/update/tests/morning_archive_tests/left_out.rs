//! Which articles the outcome names as left out, and why.

use super::*;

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
