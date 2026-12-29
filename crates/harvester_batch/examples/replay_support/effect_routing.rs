//! Answers polls and downloads from held articles; every other effect goes to the real runner.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use harvester_core::{Effect, JobResultKind, Msg};
use harvester_engine::{normalize_url_for_dedupe, SourceId, SourceKind, SourceType};
use harvester_io::{
    load_brave_seen_set, load_seen_set, load_sources, persist_brave_seen_set, persist_seen_set,
    EffectRunner, RuntimePaths,
};

use super::measurements::{
    record_harness_sync, record_write_from_path, Measurements, SkippedRssSources,
};
use super::HeldArticle;

const SOURCE_COUNT: usize = 29;
const BRAVE_SOURCE_COUNT: usize = 24;

pub(super) fn route_effects(
    effects: Vec<Effect>,
    effect_runner: &EffectRunner,
    msg_tx: &mpsc::Sender<Msg>,
    paths: &RuntimePaths,
    poll_urls: &[String],
    held_articles: &[HeldArticle],
    measurements: &Arc<Mutex<Measurements>>,
) {
    let held_by_url: HashMap<String, &HeldArticle> = held_articles
        .iter()
        .map(|article| (normalize_url_for_dedupe(&article.url), article))
        .collect();
    for effect in effects {
        let kind = effect_kind(&effect);
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_effect(kind);
        match effect {
            Effect::PollAllSources => {
                let started = Instant::now();
                dispatch_canned_poll(paths, poll_urls, msg_tx, measurements);
                record_harness_sync(measurements, "canned_poll", started.elapsed());
            }
            Effect::EnqueueUrl { job_id, url } => {
                match held_by_url.get(&normalize_url_for_dedupe(&url)) {
                    Some(article) => {
                        let started = Instant::now();
                        deliver_held_article(article, job_id, msg_tx, measurements);
                        record_harness_sync(
                            measurements,
                            "held_article_delivery",
                            started.elapsed(),
                        );
                    }
                    None => {
                        let reason = format!("no held article is available for EnqueueUrl {url}");
                        measurements
                            .lock()
                            .expect("benchmark measurements")
                            .record_error(reason.clone());
                        let _ = msg_tx.send(Msg::JobDone {
                            job_id,
                            result: JobResultKind::Failed { reason },
                            extracted_links: Vec::new(),
                            final_url: None,
                            fetched_utc: None,
                        });
                    }
                }
            }
            other => effect_runner.enqueue(vec![other]),
        }
    }
}

fn deliver_held_article(
    article: &HeldArticle,
    job_id: u64,
    msg_tx: &mpsc::Sender<Msg>,
    measurements: &Arc<Mutex<Measurements>>,
) {
    if let Err(error) = fs::write(&article.path, &article.markdown) {
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_error(format!(
                "write held article {}: {error}",
                article.path.display()
            ));
        let _ = msg_tx.send(Msg::JobDone {
            job_id,
            result: JobResultKind::Failed {
                reason: format!("synthetic article write failed: {error}"),
            },

            extracted_links: Vec::new(),
            final_url: None,
            fetched_utc: None,
        });
        return;
    }
    let bytes = article.markdown.len() as u64;
    let tokens = article.markdown.split_whitespace().count() as u32;
    let _ = msg_tx.send(Msg::JobProgress {
        job_id,
        stage: harvester_core::Stage::Downloading,
        tokens: Some(tokens),
        bytes: Some(bytes),
    });
    let _ = msg_tx.send(Msg::JobDone {
        job_id,
        result: JobResultKind::Success,
        extracted_links: article.links.clone(),
        final_url: None,
        fetched_utc: article.fetched_utc.clone(),
    });
}

fn dispatch_canned_poll(
    paths: &RuntimePaths,
    urls: &[String],
    msg_tx: &mpsc::Sender<Msg>,
    measurements: &Arc<Mutex<Measurements>>,
) {
    let mut sources = Vec::with_capacity(SOURCE_COUNT);
    for index in 0..SOURCE_COUNT {
        let kind = if index < BRAVE_SOURCE_COUNT {
            SourceKind::Brave
        } else {
            SourceKind::Rss
        };
        let source_id = SourceId::new(format!(
            "bench-{}-{index:02}",
            match kind {
                SourceKind::Brave => "brave",
                SourceKind::Rss => "rss",
                _ => unreachable!(),
            }
        ))
        .expect("synthetic source ID is valid");
        let source_urls = urls
            .iter()
            .enumerate()
            .filter(|(url_index, _)| url_index % SOURCE_COUNT == index)
            .map(|(_, url)| url.clone())
            .collect::<Vec<_>>();
        sources.push((source_id, kind, source_urls));
    }

    let mut rss_seen = load_seen_set(&paths.seen_set_path);
    let mut brave_seen = load_brave_seen_set(&paths.brave_seen_set_path);
    // Offer persisted seen-only URLs too. The real seen-set filters decide
    // which URLs reach SourcePollCompleted, as in the network polling path.
    let brave_offered = brave_seen.entries().map(str::to_owned).collect::<Vec<_>>();
    sources[0].2.extend(brave_offered);
    let mut rss_offered = BTreeMap::<String, Vec<String>>::new();
    for (source_id, guid) in rss_seen.entries() {
        rss_offered
            .entry(source_id.to_owned())
            .or_default()
            .push(guid.to_owned());
    }
    let path = &paths.sources_path;
    let loaded = match load_sources(path) {
        harvester_io::SourceRegistryLoad::Loaded(loaded) => loaded,
        harvester_io::SourceRegistryLoad::Missing => {
            panic!("Replay source list {} is missing", path.display());
        }
        harvester_io::SourceRegistryLoad::Unreadable { error } => {
            panic!(
                "Could not read replay source list {}: {error}",
                path.display()
            );
        }
    };
    let current_rss_ids = loaded
        .registry
        .sources
        .into_iter()
        .filter(|source| matches!(source.source_type, SourceType::Rss { .. }))
        .map(|source| source.id.to_string())
        .collect::<HashSet<_>>();
    let mut rss_offered = rss_offered.into_iter().collect::<Vec<_>>();
    rss_offered.sort_by(|(left_id, left_guids), (right_id, right_guids)| {
        current_rss_ids
            .contains(right_id)
            .cmp(&current_rss_ids.contains(left_id))
            .then_with(|| right_guids.len().cmp(&left_guids.len()))
            .then_with(|| left_id.cmp(right_id))
    });
    let mut skipped = SkippedRssSources::default();
    for (index, (source_id, guids)) in rss_offered.into_iter().enumerate() {
        if let Some(source) = sources.get_mut(BRAVE_SOURCE_COUNT + index) {
            source.0 = SourceId::new(source_id).expect("persisted RSS source ID is valid");
            source.2.extend(guids);
        } else {
            skipped.sources += 1;
            skipped.entries += guids.len();
        }
    }
    measurements
        .lock()
        .expect("benchmark measurements")
        .record_skipped_rss(skipped);
    let mut filtered_sources = Vec::with_capacity(SOURCE_COUNT);
    for (source_id, kind, offered_urls) in sources {
        let parsed = offered_urls.len();
        let urls = match kind {
            SourceKind::Brave => brave_seen.filter_unseen(offered_urls),
            SourceKind::Rss => {
                let entries = offered_urls
                    .into_iter()
                    .map(|url| harvester_engine::FeedEntry {
                        guid: url.clone(),
                        url: Some(url),
                        title: None,
                        published: None,
                        updated: None,
                    })
                    .collect();
                rss_seen
                    .filter_unseen_entries(source_id.as_str(), entries)
                    .into_iter()
                    .filter_map(|entry| entry.url)
                    .collect()
            }
            _ => unreachable!(),
        };
        filtered_sources.push((source_id, kind, parsed, urls));
    }
    let started = Instant::now();
    if let Err(error) = persist_seen_set(&rss_seen, &paths.seen_set_path) {
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_error(format!("persist synthetic RSS seen-set: {error}"));
    } else {
        record_write_from_path(measurements, &paths.seen_set_path, started.elapsed());
    }
    let started = Instant::now();
    if let Err(error) = persist_brave_seen_set(&brave_seen, &paths.brave_seen_set_path) {
        measurements
            .lock()
            .expect("benchmark measurements")
            .record_error(format!("persist synthetic Brave seen-set: {error}"));
    } else {
        record_write_from_path(measurements, &paths.brave_seen_set_path, started.elapsed());
    }

    let _ = msg_tx.send(Msg::PollStarted {
        total: SOURCE_COUNT,
    });
    for (source_id, kind, parsed, source_urls) in filtered_sources {
        let dedup_filtered = parsed - source_urls.len();
        let _ = msg_tx.send(Msg::SourcePollCompleted {
            source_id,
            urls: source_urls,
            kind,
            parsed,
            dedup_filtered,
        });
    }
    let _ = msg_tx.send(Msg::AllSourcesPollEnded);
}

fn effect_kind(effect: &Effect) -> &'static str {
    match effect {
        Effect::LogUnexpectedDownloadDeferral { .. } => "LogUnexpectedDownloadDeferral",
        Effect::RecordActivity { .. } => "RecordActivity",
        Effect::EnqueueUrl { .. } => "EnqueueUrl",
        Effect::LoadArticleLinks { .. } => "LoadArticleLinks",
        Effect::StoreArticleLinks { .. } => "StoreArticleLinks",
        Effect::LoadProcessingConfiguration { .. } => "LoadProcessingConfiguration",
        Effect::ResetCorpusScanIndex => "ResetCorpusScanIndex",
        Effect::LoadArticlesForTriage { .. } => "LoadArticlesForTriage",
        Effect::LoadPromptContexts => "LoadPromptContexts",
        Effect::LoadPromptTemplateFiles => "LoadPromptTemplateFiles",
        Effect::LoadLlmMetadata => "LoadLlmMetadata",
        Effect::PollAllSources => "PollAllSources",
        Effect::RequestLlmCompletion { .. } => "RequestLlmCompletion",
        Effect::StartSession => "StartSession",
        Effect::ResetRunQuotas => "ResetRunQuotas",
        Effect::StopFinish { .. } => "StopFinish",
        Effect::ArchiveRequested { .. } => "ArchiveRequested",
        Effect::PublishPreparedArchive { .. } => "PublishPreparedArchive",
        Effect::OpenArchiveDialog { .. } => "OpenArchiveDialog",
        Effect::ShowArchiveDialog { .. } => "ShowArchiveDialog",
        Effect::SaveResults { .. } => "SaveResults",
        Effect::FlushResults => "FlushResults",
        Effect::PersistSignalCandidateOverrides { .. } => "PersistSignalCandidateOverrides",
        Effect::LoadBriefingCheckpoint => "LoadBriefingCheckpoint",
        Effect::ObserveArchiveTarget { .. } => "ObserveArchiveTarget",
        Effect::SavePortfolioRecord { .. } => "SavePortfolioRecord",
        Effect::SaveBriefingCheckpoint { .. } => "SaveBriefingCheckpoint",
        Effect::OpenUrlInBrowser { .. } => "OpenUrlInBrowser",
        Effect::ImportSavedWebpages { .. } => "ImportSavedWebpages",
        Effect::PersistDesktopWindowSize { .. } => "PersistDesktopWindowSize",
        Effect::PersistRuntimeState { .. } => "PersistRuntimeState",
    }
}
