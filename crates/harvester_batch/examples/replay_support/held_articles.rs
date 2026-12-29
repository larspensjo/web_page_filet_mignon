//! Takes the newest articles out of the copy, so that the replay has work to do.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::DateTime;
use harvester_engine::{
    normalize_url_for_dedupe, parse_frontmatter, scan_archive_article_metadata, ArchiveArticleMeta,
    ExtractedLink, LinkKind,
};
use harvester_io::{
    load_brave_seen_set, load_seen_set, load_signal_candidate_cache, load_summary_cache,
    load_triage_cache, persist_brave_seen_set, persist_seen_set, RuntimePaths,
};

use super::HeldArticle;

#[derive(Clone)]
struct ArticleFile {
    url: String,
    source_title: Option<String>,
    title: String,
    fetched_utc: Option<String>,
    path: PathBuf,
    markdown: String,
    content_hash: String,
}

pub(super) fn hold_back_newest(
    paths: &RuntimePaths,
    count: usize,
    runtime: &mut harvester_io::RuntimeSession,
) -> Result<Vec<HeldArticle>, String> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut article_files = read_article_files(&paths.output_dir)?;
    article_files.sort_by(|left, right| {
        article_order(right)
            .cmp(&article_order(left))
            .then_with(|| left.path.cmp(&right.path))
    });
    article_files.truncate(count);
    if !article_files.is_empty() {
        // Admit held articles without accidentally reopening the whole historical
        // corpus. The source checkpoint and all source files remain untouched.
        if let (Some(checkpoint), Some(earliest)) = (
            harvester_io::load_briefing_checkpoint(&paths.briefing_checkpoint_path),
            article_files
                .iter()
                .filter_map(|a| a.fetched_utc.as_deref())
                .filter_map(|s| DateTime::parse_from_rfc3339(s).ok())
                .min(),
        ) {
            if DateTime::parse_from_rfc3339(&checkpoint).is_ok_and(|date| date > earliest) {
                harvester_io::save_briefing_checkpoint(
                    &paths.briefing_checkpoint_path,
                    Some(&earliest.to_rfc3339()),
                )
                .map_err(|error| format!("adjust benchmark-copy briefing checkpoint: {error}"))?;
            }
        }
    }
    let selected_urls: HashSet<_> = article_files
        .iter()
        .map(|article| normalize_url_for_dedupe(&article.url))
        .collect();
    let mut rss_seen = load_seen_set(&paths.seen_set_path);
    let mut brave_seen = load_brave_seen_set(&paths.brave_seen_set_path);
    for article in &article_files {
        rss_seen.forget_guid_everywhere(&article.url);
        brave_seen.forget_url(&article.url);
    }
    persist_seen_set(&rss_seen, &paths.seen_set_path)
        .map_err(|error| format!("reset held RSS entries in benchmark copy: {error}"))?;
    persist_brave_seen_set(&brave_seen, &paths.brave_seen_set_path)
        .map_err(|error| format!("reset held Brave entries in benchmark copy: {error}"))?;
    let snapshots = &mut runtime.snapshot.jobs;
    let mut held_articles = article_files
        .iter()
        .map(|article| {
            let links = snapshots
                .iter()
                .find(|job| {
                    normalize_url_for_dedupe(&job.url) == normalize_url_for_dedupe(&article.url)
                })
                .map(|job| {
                    if job.links.is_empty() {
                        return harvester_io::load_article_links(&paths.output_dir, &job.url);
                    }
                    // Pending migration still exposes the legacy job links.
                    job.links
                        .iter()
                        .map(|link| ExtractedLink {
                            url: link.url.clone(),
                            text: None,
                            kind: LinkKind::Hyperlink,
                        })
                        .collect()
                })
                .unwrap_or_default();
            HeldArticle {
                url: article.url.clone(),
                fetched_utc: article.fetched_utc.clone(),
                path: article.path.clone(),
                markdown: article.markdown.clone(),
                links,
            }
        })
        .collect::<Vec<_>>();
    let count_before = snapshots.len();
    snapshots.retain(|job| !selected_urls.contains(&normalize_url_for_dedupe(&job.url)));
    if snapshots.len() != count_before {
        runtime.writer.publish(
            &harvester_core::PersistenceSnapshot::from_history(&runtime.snapshot),
            |message| engine_logging::engine_info!("{message}"),
        )?;
    }

    remove_held_back_cache_entries(paths, &article_files)?;
    for article in &held_articles {
        fs::remove_file(&article.path)
            .map_err(|error| format!("remove held article {}: {error}", article.path.display()))?;
    }
    held_articles.shrink_to_fit();
    Ok(held_articles)
}

fn remove_held_back_cache_entries(
    paths: &RuntimePaths,
    articles: &[ArticleFile],
) -> Result<(), String> {
    if articles.is_empty() {
        return Ok(());
    }
    let content_hashes: HashSet<_> = articles
        .iter()
        .map(|article| article.content_hash.as_str())
        .collect();
    let triage = load_triage_cache(&paths.triage_cache_path).expect("load result store");
    let summary = load_summary_cache(&paths.summary_cache_path).expect("load result store");
    let mut removed_signal_inputs = HashSet::new();
    for article in articles {
        let triage_results: Vec<_> = triage
            .iter()
            .filter(|(key, _)| key.content_hash == article.content_hash)
            .map(|(key, entry)| (key.clone(), entry.result.clone()))
            .collect();
        let summaries: Vec<_> = summary
            .iter()
            .filter(|(key, _)| key.content_hash == article.content_hash)
            .map(|(key, entry)| (key.clone(), entry.result.clone()))
            .collect();
        for (triage_key, triage_result) in &triage_results {
            for (summary_key, summary_result) in &summaries {
                let mut tags = triage_result
                    .tags
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                tags.sort_unstable();
                let outlet = best_effort_outlet(article.source_title.as_deref(), &article.url);
                let bundle = harvester_core::SignalCandidateInputBundle {
                    url: &article.url,
                    outlet: &outlet,
                    title: &article.title,
                    // Archive frontmatter has no source publication time. A
                    // stale signal key using that time may remain in the copy.
                    published_at: article.fetched_utc.as_deref().unwrap_or_default(),
                    triage_priority: triage_result.priority,
                    triage_tags_sorted: tags,
                    summary: &summary_result.summary,
                    key_points: &summary_result.key_points,
                    upstream_summary_cache_digest: summary_key.digest(),
                };
                removed_signal_inputs.insert(bundle.hash());
            }
            let _ = triage_key;
        }
    }

    let mut new_triage = harvester_core::TriageCache::new();
    for (key, entry) in triage.iter() {
        if !content_hashes.contains(key.content_hash.as_str()) {
            new_triage.insert_entry(key.clone(), entry.clone());
        }
    }
    write_filtered_result_copy(&paths.triage_cache_path, new_triage.iter())
        .map_err(|error| format!("filter triage cache: {error}"))?;

    let mut new_summary = harvester_core::SummaryCache::new();
    for (key, entry) in summary.iter() {
        if !content_hashes.contains(key.content_hash.as_str()) {
            new_summary.insert(key.clone(), entry.clone());
        }
    }
    write_filtered_result_copy(&paths.summary_cache_path, new_summary.iter())
        .map_err(|error| format!("filter summary cache: {error}"))?;

    let signal = load_signal_candidate_cache(&paths.signal_candidate_cache_path)
        .map_err(|error| format!("load signal-candidate cache: {error}"))?;
    write_filtered_result_copy(
        &paths.signal_candidate_cache_path,
        signal
            .entries
            .iter()
            .filter(|(key, _)| !removed_signal_inputs.contains(&key.signal_input_hash)),
    )
    .map_err(|error| format!("filter signal-candidate cache: {error}"))?;
    Ok(())
}

// This prepares synthetic input in the harness's disposable copy, before the
// runner starts. Production stores never rewrite records, and RON backups in
// both the source and the copy remain untouched.
fn write_filtered_result_copy<'a, K: serde::Serialize + 'a, E: serde::Serialize + 'a>(
    path: &Path,
    records: impl Iterator<Item = (&'a K, &'a E)>,
) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    for record in records {
        serde_json::to_writer(&mut bytes, &record)?;
        bytes.push(b'\n');
    }
    fs::write(path, bytes)
}

fn read_article_files(output_dir: &Path) -> Result<Vec<ArticleFile>, String> {
    let metadata = scan_archive_article_metadata(output_dir)?;
    let by_url: HashMap<String, ArchiveArticleMeta> = metadata
        .into_iter()
        .map(|item| (normalize_url_for_dedupe(&item.url), item))
        .collect();
    let mut articles = Vec::new();
    for entry in fs::read_dir(output_dir)
        .map_err(|error| format!("list article files in {}: {error}", output_dir.display()))?
    {
        let entry = entry.map_err(|error| format!("read article file entry: {error}"))?;
        let path = entry.path();
        if !path.is_file()
            || path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.eq_ignore_ascii_case("md"))
                != Some(true)
        {
            continue;
        }
        let markdown = fs::read_to_string(&path)
            .map_err(|error| format!("read article {}: {error}", path.display()))?;
        let Some(fields) = parse_frontmatter(&markdown) else {
            continue;
        };
        let Some(url) = fields.url.filter(|url| !url.trim().is_empty()) else {
            continue;
        };
        let key = normalize_url_for_dedupe(&url);
        let Some(content_hash) = by_url.get(&key).and_then(|item| item.content_hash.clone()) else {
            continue;
        };
        let source_title = fields.title.filter(|title| !title.trim().is_empty());
        let title = best_effort_article_title(source_title.as_deref(), &url);
        articles.push(ArticleFile {
            url,
            source_title,
            title,
            fetched_utc: fields.fetched_utc,
            path,
            markdown,
            content_hash,
        });
    }
    Ok(articles)
}

fn best_effort_outlet(source_title: Option<&str>, url: &str) -> String {
    if let Some(source_title) = source_title
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return source_title.to_owned();
    }
    url_host(url)
}

fn best_effort_article_title(source_title: Option<&str>, url: &str) -> String {
    if let Some(title) = source_title
        .map(str::trim)
        .filter(|title| !title.is_empty())
    {
        return title.to_owned();
    }
    let without_scheme = url
        .find("://")
        .map(|index| &url[index + 3..])
        .unwrap_or(url);
    let without_query = without_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(without_scheme)
        .trim_end_matches('/');
    let slug = without_query
        .rsplit('/')
        .next()
        .unwrap_or(without_query)
        .trim();
    if slug.is_empty() || !slug.contains('-') {
        return url.to_owned();
    }
    slug.split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                format!(
                    "{}{}",
                    first.to_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                )
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn url_host(url: &str) -> String {
    let without_scheme = url
        .find("://")
        .map(|index| &url[index + 3..])
        .unwrap_or(url);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn article_order(article: &ArticleFile) -> i128 {
    article
        .fetched_utc
        .as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| i128::from(value.timestamp_millis()))
        .unwrap_or_else(|| {
            article
                .path
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as i128)
                .unwrap_or(0)
        })
}
