use crate::{
    ActivityRecord, AppState, DownloadOutcome, Effect, FilterReason, IntakeOrigin, IntakeOutcome,
    JobResultKind, Msg, PipelineRunScope, RunEndOutcome,
};
use harvester_engine::{SourceId, SourceKind, TriageArticleDelta};

fn records(effects: &[Effect]) -> Vec<ActivityRecord> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::RecordActivity { records } => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn step(state: AppState, msg: Msg) -> (AppState, Vec<ActivityRecord>, Vec<Effect>) {
    let (state, effects) = crate::update(state, msg);
    let records = records(&effects);
    (state, records, effects)
}

fn start_run(state: AppState) -> (AppState, Vec<ActivityRecord>, Vec<Effect>) {
    let (state, records, effects) = step(
        state,
        Msg::PipelineRunRequested {
            scope: PipelineRunScope::Full,
        },
    );
    let (state, _) = crate::update(state, Msg::PollStarted { total: 1 });
    (state, records, effects)
}

fn poll(urls: &[&str]) -> Msg {
    Msg::SourcePollCompleted {
        source_id: SourceId::new("feed").unwrap(),
        urls: urls.iter().map(|url| url.to_string()).collect(),
        kind: SourceKind::Rss,
        parsed: urls.len(),
        dedup_filtered: 0,
    }
}

fn job_ids(effects: &[Effect]) -> Vec<crate::JobId> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .collect()
}

fn done(job_id: crate::JobId, result: JobResultKind, final_url: Option<&str>) -> Msg {
    Msg::JobDone {
        job_id,
        result,
        extracted_links: Vec::new(),
        fetched_utc: Some("2026-12-22T06:00:00Z".into()),
        final_url: final_url.map(str::to_owned),
    }
}

#[test]
fn polled_links_are_recorded_as_queued_known_or_blocked() {
    let (state, started, _) = start_run(AppState::new());
    assert!(matches!(started[..], [ActivityRecord::RunStarted { .. }]));
    let (mut state, ..) = step(state, poll(&["https://known.example/a"]));
    for _ in 0..3 {
        state.blacklist.record_for_url(
            "https://blocked.example/x",
            harvester_engine::FetchOutcomeClass::PermanentBlock,
            Some("HTTP 403"),
            chrono::Utc::now(),
        );
    }

    let (_, recorded, _) = step(
        state,
        poll(&[
            "https://new.example/n",
            "https://KNOWN.example/a/",
            "https://blocked.example/b",
        ]),
    );

    assert_eq!(
        recorded,
        [ActivityRecord::Intake {
            origin: IntakeOrigin::Source(SourceId::new("feed").unwrap()),
            links: vec![
                ("https://new.example/n".into(), IntakeOutcome::Queued),
                (
                    "https://KNOWN.example/a/".into(),
                    IntakeOutcome::AlreadyKnown
                ),
                ("https://blocked.example/b".into(), IntakeOutcome::Blocked),
            ],
        }]
    );
}

#[test]
fn links_polled_after_stop_wait_and_the_next_run_takes_them_in() {
    let (state, ..) = start_run(AppState::new());
    let (state, _) = crate::update(state, Msg::StopFinishClicked);
    let url = "https://late.example/a";

    let (state, recorded, _) = step(state, poll(&[url]));
    assert!(matches!(
        &recorded[..],
        [ActivityRecord::Intake { links, .. }] if links[..] == [(url.to_string(), IntakeOutcome::Waiting)]
    ));
    let (state, recorded, _) = step(state, Msg::AllSourcesPollEnded);
    assert!(matches!(
        recorded[..],
        [ActivityRecord::RunEnded {
            outcome: RunEndOutcome::Stopped,
            ..
        }]
    ));

    let (_, recorded, _) = start_run(state);
    assert!(recorded.contains(&ActivityRecord::Intake {
        origin: IntakeOrigin::EarlierRun,
        links: vec![(url.into(), IntakeOutcome::Queued)],
    }));
}

#[test]
fn every_download_gets_exactly_one_outcome() {
    let (state, ..) = start_run(AppState::new());
    let urls = [
        "https://d.example/saved",
        "https://d.example/failed",
        "https://d.example/cancelled",
        "https://d.example/deferred",
    ];
    let (state, _, effects) = step(state, poll(&urls));
    let ids = job_ids(&effects);
    let (state, _) = crate::update(
        state,
        Msg::JobProgress {
            job_id: ids[0],
            stage: crate::Stage::Tokenizing,
            tokens: Some(420),
            bytes: None,
        },
    );
    let failure = JobResultKind::Failed {
        reason: "HTTP 403".into(),
    };
    let mut state = state;
    let mut recorded = Vec::new();
    for msg in [
        done(
            ids[0],
            JobResultKind::Success,
            Some("https://d.example/after-redirect"),
        ),
        // A repeated reply must not count the download twice.
        done(ids[0], JobResultKind::Success, None),
        done(ids[1], failure, None),
        done(ids[2], JobResultKind::Cancelled, None),
        Msg::JobDeferred { job_id: ids[3] },
    ] {
        let (next, records, _) = step(state, msg);
        state = next;
        recorded.extend(records);
    }

    let download = |index: usize, final_url: Option<&str>, outcome| ActivityRecord::Download {
        url: urls[index].into(),
        final_url: final_url.map(str::to_owned),
        outcome,
    };
    assert_eq!(
        recorded,
        [
            download(
                0,
                Some("https://d.example/after-redirect"),
                DownloadOutcome::Saved { words: Some(420) }
            ),
            download(
                1,
                None,
                DownloadOutcome::Failed {
                    reason: "HTTP 403".into()
                }
            ),
            download(2, None, DownloadOutcome::Cancelled),
            download(3, None, DownloadOutcome::Deferred),
        ]
    );
}

#[test]
fn a_saved_article_is_recorded_as_usable_or_excluded_once_it_is_read() {
    let (state, ..) = start_run(AppState::new());
    let (state, _, effects) = step(state, poll(&["https://t.example/short"]));
    let stored = "https://t.example/stored";
    let (mut state, ..) = step(
        state,
        done(job_ids(&effects)[0], JobResultKind::Success, Some(stored)),
    );
    let article = |url: &str| crate::LoadedArticle {
        url: url.into(),
        source_title: None,
        prepared_text: "Subscribe to read.".into(),
        content_hash: url.into(),
        fetched_utc: None,
    };
    let load = |state: &mut AppState| {
        state.set_triage_in_flight(7);
        Msg::TriageArticlesLoaded {
            request_id: 7,
            delta: TriageArticleDelta::full_window(
                vec![article(stored), article("https://t.example/older")],
                10_000,
            ),
        }
    };

    let msg = load(&mut state);
    let (mut state, recorded, _) = step(state, msg);
    assert!(
        matches!(
            &recorded[..],
            [ActivityRecord::Text { url, usable: false, reasons }]
                if url == stored && reasons.contains(&FilterReason::VerySmallContent)
        ),
        "{recorded:?}"
    );

    let msg = load(&mut state);
    assert!(
        step(state, msg).1.is_empty(),
        "a reload records nothing new"
    );
}

fn ended(msg: Msg) -> RunEndOutcome {
    // Without AI the run settles as soon as intake is done.
    let (state, _) = crate::update(
        AppState::new(),
        Msg::AiAvailabilityDetected {
            availability: crate::AiAvailability::Unavailable {
                reason: crate::AiUnavailableReason::MissingApiKey,
            },
        },
    );
    let (state, ..) = start_run(state);
    let (state, _) = crate::update(state, msg);
    let (_, recorded, _) = step(state, Msg::AllSourcesPollEnded);
    match recorded[..] {
        [ActivityRecord::RunEnded { outcome, .. }] => outcome,
        _ => panic!("expected one run end, got {recorded:?}"),
    }
}

#[test]
fn one_failing_source_does_not_fail_the_run_but_an_unreadable_list_does() {
    assert_eq!(
        ended(Msg::SourcePollFailed {
            source_id: SourceId::new("feed").unwrap(),
            error: "HTTP 429".into(),
        }),
        RunEndOutcome::Finished
    );
    assert_eq!(
        ended(Msg::SourceRegistryProblem {
            path: ".sources.ron".into(),
            problem: crate::SourceRegistryProblem::Unreadable {
                error: "bad".into()
            },
        }),
        RunEndOutcome::Failed
    );
}
