use super::*;
use crate::fixture_support::ManualPreTriageDecisions;
use crate::morning_archive::*;
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[path = "morning_archive_tests/confirmation.rs"]
mod confirmation;
#[path = "morning_archive_tests/exclusions.rs"]
mod exclusions;
#[path = "morning_archive_tests/gate.rs"]
mod gate;
#[path = "morning_archive_tests/left_out.rs"]
mod left_out;
#[path = "morning_archive_tests/publication.rs"]
mod publication;
#[path = "morning_archive_tests/source_list.rs"]
mod source_list;
#[path = "morning_archive_tests/startup.rs"]
mod startup;
#[path = "morning_archive_tests/waiting.rs"]
mod waiting;
#[path = "morning_archive_tests/whole_run.rs"]
mod whole_run;
#[path = "morning_archive_tests/window_resolution.rs"]
mod window_resolution;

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

fn pre_tracking_record(pending: Option<&str>) -> PortfolioRecord {
    serde_json::from_value(serde_json::json!({
        "confirmed_until_utc": START,
        "last_archive_until_utc": LAST,
        "pending_until_utc": pending,
    }))
    .unwrap()
}

fn set_up(
    state: AppState,
    checkpoint: BriefingCheckpoint,
    seen: TargetObservation,
    checkpoint_first: bool,
) -> (AppState, Vec<Effect>) {
    set_up_for(state, A, checkpoint, seen, checkpoint_first)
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
