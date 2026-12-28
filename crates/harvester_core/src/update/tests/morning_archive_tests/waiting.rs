//! Articles that wait for a retry after a system failure.

use super::*;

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
