//! Archive meter contracts through production reducer messages; no view/IPC changes.
use crate::{
    update, AppState, ArchiveMeterStatus as Status, ArticleSummaryResult, ArticleTriageResult,
    CompletedJobSnapshot, Effect, LoadedArticle, Msg, OverrideKey, SavedResult,
    SignalCandidateCache, SignalCandidateCacheEntry, SignalCandidateCacheKey,
    SignalCandidateDialogDefault as DialogDefault, StartupReadinessStatus as Readiness,
    SummaryCache, SummaryCacheEntry, TriageCache, TriageCacheEntry, UnfinishedWork,
};
use harvester_engine::{
    llm::{
        dto::{Confidence, SignalCandidateResult, SourceTier},
        prompt::PromptId,
    },
    WindowArticle,
};
use std::collections::{HashMap, HashSet};

mod archive_dialog_counts;
mod count_updates;
mod counted_articles;
mod selected_article_restore;
mod startup_readiness;
mod waiting_row;

#[path = "exclusion_tests.rs"]
mod exclusion_tests;

#[path = "morning_archive_tests.rs"]
mod morning_archive_tests;

const DATE: &str = "2026-10-03T09:00:00Z";
fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-10-03T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc)
}
fn article(name: &str) -> LoadedArticle {
    article_at(name, DATE)
}
fn article_at(name: &str, fetched_utc: &str) -> LoadedArticle {
    LoadedArticle {
        url: format!("https://meter.example/{name}"),
        content_hash: format!("hash-{name}"),
        source_title: Some(name.into()),
        fetched_utc: Some(fetched_utc.into()),
        prepared_text: "body ".repeat(220),
    }
}
fn triage(priority: u8) -> ArticleTriageResult {
    ArticleTriageResult {
        category: "news".into(),
        priority,
        tags: vec![],
        rationale: "fixture".into(),
        input_tokens: 100,
        output_tokens: 5,
    }
}
fn summary() -> ArticleSummaryResult {
    ArticleSummaryResult {
        title: "Article".into(),
        summary: "summary".into(),
        key_points: vec!["point".into()],
        entities: Default::default(),
        input_tokens: 100,
        output_tokens: 20,
    }
}
fn score(cluster: &str, value: u8) -> SignalCandidateResult {
    SignalCandidateResult {
        signal_key: cluster.into(),
        signal_score: value,
        themes: vec!["ai".into()],
        draft_gist: "An outlet reports a concrete infrastructure event for the fixture.".into(),
        source_tier: SourceTier::Tier1,
        confidence: Confidence::High,
        reasoning: "fixture".into(),
        input_tokens: 100,
        output_tokens: 10,
    }
}
fn metadata() -> Msg {
    Msg::LlmMetadataLoaded {
        active_versions: [
            PromptId::ArticleTriage,
            PromptId::ArticleSummary,
            PromptId::ArticleSignalCandidate,
        ]
        .into_iter()
        .map(|id| (id, 1))
        .collect(),
        effective_models: [
            (PromptId::ArticleTriage, "triage-model"),
            (PromptId::ArticleSummary, "summary-model"),
            (PromptId::ArticleSignalCandidate, "score-model"),
        ]
        .into_iter()
        .map(|(id, model)| (id, model.into()))
        .collect(),
    }
}
fn exclusion(cluster: &str) -> OverrideKey {
    OverrideKey {
        signal_key: cluster.into(),
        prompt_id: PromptId::ArticleSignalCandidate.to_string(),
        prompt_version: 1,
    }
}
fn members(articles: &[LoadedArticle]) -> Vec<WindowArticle> {
    articles
        .iter()
        .map(|a| WindowArticle {
            url: a.url.clone(),
            content_hash: a.content_hash.clone(),
            source_title: a.source_title.clone(),
            fetched_utc: a.fetched_utc.clone(),
        })
        .collect()
}
fn scan(state: AppState, request_id: u64, articles: &[LoadedArticle]) -> AppState {
    update(
        state,
        Msg::SavedArticlesLoaded {
            request_id,
            articles: members(articles),
        },
    )
    .0
}
fn resolve(state: AppState, request_id: u64, articles: &[LoadedArticle]) -> AppState {
    let window = articles
        .iter()
        .filter(|a| {
            a.fetched_utc
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .is_none_or(|date| state.briefing_since_utc().is_none_or(|since| date >= since))
        })
        .cloned()
        .collect();
    update(
        state,
        Msg::TriageArticlesLoaded {
            request_id,
            delta: harvester_engine::TriageArticleDelta::full_window(window, 100_000),
        },
    )
    .0
}
fn request_load(mut state: AppState, articles: &[LoadedArticle]) -> (AppState, u64) {
    state = update(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|a| a.url.clone()).collect(),
            triggered_by_job_done: false,
        },
    )
    .0;
    for _ in 0..30 {
        let (next, effects) = update(state, Msg::tick_at(now()));
        state = next;
        if let Some(id) = effects.iter().find_map(|e| match e {
            Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
            _ => None,
        }) {
            return (state, id);
        }
    }
    panic!("article request did not dispatch")
}
fn load(state: AppState, articles: &[LoadedArticle]) -> AppState {
    let (state, id) = request_load(state, articles);
    resolve(scan(state, id, articles), id, articles)
}
fn replies(mut state: AppState) -> AppState {
    for msg in [
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
        Msg::PromptTemplateFilesLoaded,
        metadata(),
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    ] {
        state = update(state, msg).0;
    }
    state
}

#[derive(Clone)]
struct Fixture {
    articles: Vec<LoadedArticle>,
    triages: TriageCache,
    summaries: SummaryCache,
    scores: SignalCandidateCache,
    exclusions: HashSet<OverrideKey>,
}
type FixtureRow<'a> = (&'a str, Option<u8>, bool, Option<(u8, &'a str)>);
impl Fixture {
    // name, priority (None = missing triage), summary present, score/cluster
    fn new(rows: &[FixtureRow<'_>]) -> Self {
        Self::new_at(rows, DATE)
    }

    fn new_at(rows: &[FixtureRow<'_>], fetched_utc: &str) -> Self {
        let mut f = Self {
            articles: Vec::with_capacity(rows.len()),
            triages: TriageCache::new(),
            summaries: SummaryCache::new(),
            scores: SignalCandidateCache::default(),
            exclusions: HashSet::new(),
        };
        let configured = replies(AppState::new());
        for (name, priority, has_summary, signal) in rows {
            let a = article_at(name, fetched_utc);
            let tkey = configured
                .current_triage_cache_key(&a.content_hash)
                .unwrap();
            if let Some(priority) = priority {
                f.triages.insert_entry(
                    tkey,
                    TriageCacheEntry {
                        result: triage(*priority),
                        created_at_utc: DATE.into(),
                    },
                );
            }
            let skey = configured
                .current_summary_cache_key(&a.content_hash)
                .unwrap();
            if *has_summary {
                f.summaries.insert(
                    skey.clone(),
                    SummaryCacheEntry {
                        result: summary(),
                        created_at_utc: DATE.into(),
                    },
                );
            }
            if let Some((value, cluster)) = signal {
                let key = crate::update::signal_candidate::input_key_for_current_results(
                    &configured,
                    &a,
                    &triage(priority.unwrap()),
                    &skey,
                    &summary(),
                )
                .unwrap();
                f.scores.insert(
                    key,
                    SignalCandidateCacheEntry {
                        result: score(cluster, *value),
                        created_at_utc: DATE.into(),
                    },
                );
            }
            f.articles.push(a);
        }
        f
    }
    fn selected() -> Self {
        Self::selected_at(DATE)
    }
    fn selected_at(fetched_utc: &str) -> Self {
        let mut f = Self::new_at(
            &[
                ("a", Some(5), true, Some((95, "duplicate"))),
                ("b", Some(5), true, Some((90, "duplicate"))),
                ("c", Some(5), true, Some((85, "excluded"))),
                ("d", Some(5), true, Some((80, "other"))),
            ],
            fetched_utc,
        );
        f.exclusions.insert(exclusion("excluded"));
        f
    }
    fn hydrate(&self) -> AppState {
        self.hydrate_with_store_failure(None)
    }
    fn hydrate_with_store_failure(&self, failure: Option<&str>) -> AppState {
        let mut state = update(AppState::new(), Msg::StartupHydrationRequested).0;
        if let Some(reason) = failure {
            state = update(
                state,
                Msg::ResultStoreUnavailable {
                    reason: reason.into(),
                },
            )
            .0;
        }
        for msg in [
            Msg::RestoreCompletedJobs(
                self.articles
                    .iter()
                    .map(|a| CompletedJobSnapshot {
                        url: a.url.clone(),
                        final_url: None,
                        fetched_utc: a.fetched_utc.clone(),
                        tokens: Some(1000),
                        bytes: Some(10000),
                        links: vec![],
                    })
                    .collect(),
            ),
            Msg::SummaryCacheHydrated {
                cache: self.summaries.clone(),
            },
            Msg::TriageCacheHydrated {
                cache: self.triages.clone(),
            },
            Msg::SignalCandidateCacheLoaded {
                cache: self.scores.clone(),
            },
            Msg::SignalCandidateOverridesLoaded {
                overrides: self.exclusions.iter().cloned().map(Into::into).collect(),
            },
            Msg::RestoreDesktopView {
                mode: None,
                selected_article_url: None,
                now: now(),
            },
        ] {
            state = update(state, msg).0;
        }
        state
    }
    fn ready(&self) -> AppState {
        load(replies(self.hydrate()), &self.articles)
    }
}
fn assert_zero(state: &AppState, status: Status) {
    let meter = state.archive_meter_view();
    assert_eq!(meter.status, status);
    assert_eq!(
        (
            meter.selected_count,
            meter.token_estimate,
            meter.unsettled_count,
        ),
        (0, 0, 0)
    );
}
fn dialog(state: AppState, default: DialogDefault) -> AppState {
    let meter = state.archive_meter_view();
    let (state, effects) = update(state, Msg::ArchiveClicked);
    assert!(effects.iter().any(|e| matches!(e, Effect::OpenArchiveDialog { signal_candidate_default, signal_candidate_count, signal_candidate_token_estimates, .. }
        if *signal_candidate_default == default && *signal_candidate_count == meter.selected_count && signal_candidate_token_estimates.summary_tokens == meter.token_estimate)));
    state
}
fn key_for(state: &AppState, a: &LoadedArticle) -> SignalCandidateCacheKey {
    let summary_key = state.current_summary_cache_key(&a.content_hash).unwrap();
    crate::update::signal_candidate::input_key_for_current_results(
        state,
        a,
        state
            .triage_cache()
            .lookup(&state.current_triage_cache_key(&a.content_hash).unwrap())
            .unwrap()
            .1,
        &summary_key,
        state.try_reuse_summary(&summary_key).unwrap(),
    )
    .unwrap()
}
fn save_score(state: AppState, a: &LoadedArticle, cluster: &str) -> AppState {
    let key = key_for(&state, a);
    update(
        state,
        Msg::ValidatedResultReceived {
            record: Box::new(SavedResult::SignalCandidate(
                key,
                SignalCandidateCacheEntry {
                    result: score(cluster, 90),
                    created_at_utc: DATE.into(),
                },
            )),
        },
    )
    .0
}

fn move_checkpoint_past_fixture_articles(state: AppState) -> AppState {
    let (state, effects) = update(state, Msg::BriefingCheckpointSet(Some(now().to_rfc3339())));
    let save_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::SaveBriefingCheckpoint { save_id, .. } => Some(*save_id),
            _ => None,
        })
        .expect("checkpoint save requested");
    update(
        state,
        Msg::BriefingCheckpointSaveSucceeded {
            save_id,
            write_sequence: 1,
        },
    )
    .0
}
