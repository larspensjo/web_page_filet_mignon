use crate::path_policy::is_confined_to;
use crate::rss_parse::{parse_feed_content, FeedEntry};
use crate::SourceId;
use crate::{FeedPollRules, RssSeenSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// What a poll did with one link a source offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOffer {
    PassedOn,
    /// New, but beyond the source's limit for this poll.
    HeldBack,
    /// Offered before by this or, for searches, any other search.
    Repeat,
    /// New, but the source runs with a limit of zero.
    Trial,
}

impl LinkOffer {
    pub(crate) fn beyond(limit: usize) -> Self {
        if limit == 0 {
            Self::Trial
        } else {
            Self::HeldBack
        }
    }
}

/// A link as the source presented it. Dates are the source's own claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedLink {
    pub url: String,
    pub title: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub offer: LinkOffer,
}

impl OfferedLink {
    fn bare(url: String, offer: LinkOffer) -> Self {
        Self {
            url,
            title: None,
            published: None,
            updated: None,
            offer,
        }
    }

    fn from_entry(entry: FeedEntry, offer: LinkOffer) -> Option<Self> {
        Some(Self {
            url: entry.url?,
            title: entry.title,
            published: entry.published.map(|date| date.to_rfc3339()),
            updated: entry.updated.map(|date| date.to_rfc3339()),
            offer,
        })
    }
}

fn offer_in_order(urls: Vec<String>, limit: usize) -> Vec<OfferedLink> {
    urls.into_iter()
        .enumerate()
        .map(|(index, url)| {
            let offer = if index < limit {
                LinkOffer::PassedOn
            } else {
                LinkOffer::beyond(limit)
            };
            OfferedLink::bare(url, offer)
        })
        .collect()
}

fn passed_on_urls(links: &[OfferedLink]) -> Vec<String> {
    links
        .iter()
        .filter(|link| link.offer == LinkOffer::PassedOn)
        .map(|link| link.url.clone())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePollResult {
    pub source_id: SourceId,
    pub urls: Vec<String>,
    /// Raw count from the feed/file before any filtering.
    pub parsed: usize,
    /// Count filtered by the seen-set (cross-cycle dedup). Zero for source types without dedup.
    pub dedup_filtered: usize,
    /// Feed items past the age limit or from before the feed was first used.
    pub too_old: usize,
    /// Every new link with its outcome, for the source record.
    pub links: Vec<OfferedLink>,
}

#[derive(Debug, thiserror::Error)]
pub enum SourcePollError {
    #[error("path {0} is outside allowed directories")]
    PathConfinementViolation(PathBuf),
    #[error("file not found: {0}")]
    FileNotFound(PathBuf),
    #[error("I/O error on {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("feed parse failed for {url}: {reason}")]
    FeedParseFailed { url: String, reason: String },
}

pub fn validate_source_file_path(
    config_dir: &Path,
    candidate: &Path,
    allowed_dirs: &[PathBuf],
) -> Result<PathBuf, SourcePollError> {
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        config_dir.join(candidate)
    };
    let canonical = match resolved.canonicalize() {
        Ok(path) => path,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(SourcePollError::FileNotFound(resolved))
        }
        Err(err) => {
            return Err(SourcePollError::Io {
                path: resolved,
                source: err,
            })
        }
    };

    if allowed_dirs
        .iter()
        .any(|allowed| is_confined_to(&canonical, allowed))
    {
        Ok(canonical)
    } else {
        Err(SourcePollError::PathConfinementViolation(canonical))
    }
}

pub fn poll_file_source(
    source_id: SourceId,
    path: &Path,
    config_dir: &Path,
    allowed_dirs: &[PathBuf],
    max_urls_per_poll: Option<usize>,
) -> Result<SourcePollResult, SourcePollError> {
    let canonical = validate_source_file_path(config_dir, path, allowed_dirs)?;
    let file = File::open(&canonical).map_err(|err| SourcePollError::Io {
        path: canonical.clone(),
        source: err,
    })?;
    let reader = BufReader::new(file);
    let limit = max_urls_per_poll.unwrap_or(usize::MAX);
    let mut all_urls = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|err| SourcePollError::Io {
            path: canonical.clone(),
            source: err,
        })?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        all_urls.push(trimmed.to_string());
    }
    let parsed = all_urls.len();
    let links = offer_in_order(all_urls, limit);
    Ok(SourcePollResult {
        source_id,
        urls: passed_on_urls(&links),
        parsed,
        dedup_filtered: 0,
        too_old: 0,
        links,
    })
}

pub fn poll_curated_source(
    source_id: SourceId,
    urls: &[String],
    max_urls_per_poll: Option<usize>,
) -> SourcePollResult {
    let parsed = urls.len();
    let links = offer_in_order(urls.to_vec(), max_urls_per_poll.unwrap_or(usize::MAX));
    SourcePollResult {
        source_id,
        urls: passed_on_urls(&links),
        parsed,
        dedup_filtered: 0,
        too_old: 0,
        links,
    }
}

pub fn poll_rss_source(
    source_id: SourceId,
    feed_bytes: &[u8],
    feed_url: &str,
    seen_set: &mut RssSeenSet,
    rules: &FeedPollRules,
) -> Result<SourcePollResult, SourcePollError> {
    let entries = parse_feed_content(feed_bytes, feed_url).map_err(|err| {
        SourcePollError::FeedParseFailed {
            url: feed_url.to_string(),
            reason: err.to_string(),
        }
    })?;

    let parsed = entries.len();
    let selection = seen_set.select_entries(source_id.as_str(), entries, rules);
    let dedup_filtered = selection.repeats;
    let too_old = selection.too_old;
    let links: Vec<_> = selection
        .passed_on
        .into_iter()
        .map(|entry| (entry, LinkOffer::PassedOn))
        .chain(
            selection
                .held_back
                .into_iter()
                .map(|entry| (entry, LinkOffer::beyond(rules.limit))),
        )
        .filter_map(|(entry, offer)| OfferedLink::from_entry(entry, offer))
        .collect();

    Ok(SourcePollResult {
        source_id,
        urls: passed_on_urls(&links),
        parsed,
        dedup_filtered,
        too_old,
        links,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn config_dir() -> TempDir {
        TempDir::new().expect("tempdir")
    }

    #[test]
    fn validate_relative_path_within_config_dir() {
        let temp = config_dir();
        let file = temp.path().join("urls.txt");
        fs::write(&file, "https://example.com\n").expect("write file");
        let allowed = [temp.path().to_path_buf()];
        let canonical = validate_source_file_path(temp.path(), Path::new("urls.txt"), &allowed)
            .expect("path ok");
        assert!(canonical.ends_with("urls.txt"));
    }

    #[test]
    fn validate_rejects_outside_dirs() {
        let temp = config_dir();
        let parent = temp.path().parent().unwrap().to_path_buf();
        let outside = parent.join("outside.txt");
        fs::write(&outside, "https://example.com\n").expect("write file");
        let err = validate_source_file_path(
            temp.path(),
            Path::new("../outside.txt"),
            &[temp.path().to_path_buf()],
        )
        .unwrap_err();
        assert!(matches!(err, SourcePollError::PathConfinementViolation(_)));
    }

    #[test]
    fn poll_file_source_respects_comments_and_limit() {
        let temp = config_dir();
        let file_path = temp.path().join("feeds.txt");
        fs::write(
            &file_path,
            "# comment\nhttps://one\n\nhttps://two\nhttps://three\n",
        )
        .expect("write file");

        let result = poll_file_source(
            SourceId::new("f").unwrap(),
            Path::new("feeds.txt"),
            temp.path(),
            &[temp.path().to_path_buf()],
            Some(2),
        )
        .expect("poll ok");
        assert_eq!(result.urls, vec!["https://one", "https://two"]);
    }

    #[test]
    fn poll_curated_source_limits_output() {
        let urls = vec![
            "https://a".to_string(),
            "https://b".to_string(),
            "https://c".to_string(),
        ];
        let result = poll_curated_source(SourceId::new("c").unwrap(), &urls, Some(2));
        assert_eq!(result.urls, vec!["https://a", "https://b"]);
    }

    fn rules(limit: usize) -> FeedPollRules {
        FeedPollRules {
            max_age: chrono::Duration::days(7),
            limit,
            now: "2026-12-20T06:00:00Z".parse().unwrap(),
        }
    }

    fn rss_feed_content(items: &[(&str, Option<&str>)]) -> Vec<u8> {
        let items_xml: String = items
            .iter()
            .map(|(guid, link)| {
                let link_xml = match link {
                    Some(link) => format!(r#"<link>{}</link>"#, link),
                    None => "".to_string(),
                };
                format!(
                    r#"
                <item>
                    <title>{guid}</title>
                    <guid>{guid}</guid>
                    <pubDate>Sat, 19 Dec 2026 08:00:00 +0000</pubDate>
                    {link}
                </item>
            "#,
                    guid = guid,
                    link = link_xml
                )
            })
            .collect();

        format!(
            r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Test</title><link>https://example.com/</link><description>desc</description>{items}</channel></rss>"#,
            items = items_xml
        )
        .into_bytes()
    }

    #[test]
    fn poll_rss_source_returns_unseen_urls() {
        let mut seen = RssSeenSet::new();
        let feed = rss_feed_content(&[("g1", Some("https://example.com/1"))]);
        let result = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &feed,
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        )
        .expect("poll success");
        assert_eq!(result.urls, vec!["https://example.com/1"]);
    }

    #[test]
    fn poll_rss_source_filters_seen_items() {
        let mut seen = RssSeenSet::new();
        let feed = rss_feed_content(&[
            ("g1", Some("https://example.com/1")),
            ("g2", Some("https://example.com/2")),
        ]);
        let _ = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &feed,
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        );

        let second = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &feed,
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        )
        .expect("poll success");
        assert!(second.urls.is_empty());
    }

    #[test]
    fn poll_rss_source_applies_max_after_dedup() {
        let mut seen = RssSeenSet::new();
        let next = rss_feed_content(&[
            ("g1", Some("https://example.com/1")),
            ("g2", Some("https://example.com/2")),
            ("g3", Some("https://example.com/3")),
            ("g4", Some("https://example.com/4")),
            ("g5", Some("https://example.com/5")),
        ]);
        let first = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &next,
            "https://example.com/feed",
            &mut seen,
            &rules(1),
        )
        .expect("poll success");
        assert_eq!(first.urls, vec!["https://example.com/1"]);

        let second = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &next,
            "https://example.com/feed",
            &mut seen,
            &rules(1),
        )
        .expect("second poll success");
        assert_eq!(second.urls, vec!["https://example.com/2"]);
    }

    #[test]
    fn poll_rss_source_marks_no_url_entries_as_seen() {
        let mut seen = RssSeenSet::new();
        let feed = rss_feed_content(&[("nolink", None)]);
        let result = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &feed,
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        )
        .expect("poll success");
        assert!(result.urls.is_empty());

        let again = poll_rss_source(
            SourceId::new("rss").unwrap(),
            &feed,
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        )
        .expect("poll success");
        assert!(again.urls.is_empty());
    }

    #[test]
    fn poll_rss_source_returns_parse_failure() {
        let mut seen = RssSeenSet::new();
        let err = poll_rss_source(
            SourceId::new("rss").unwrap(),
            b"not a feed",
            "https://example.com/feed",
            &mut seen,
            &rules(usize::MAX),
        )
        .unwrap_err();
        assert!(matches!(err, SourcePollError::FeedParseFailed { .. }));
    }

    #[test]
    fn a_failed_poll_sets_no_starting_point() {
        let mut seen = RssSeenSet::new();
        let id = SourceId::new("rss").unwrap();
        let url = "https://example.com/feed";
        poll_rss_source(id, b"not a feed", url, &mut seen, &rules(5)).unwrap_err();
        assert_eq!(seen, RssSeenSet::new());
    }

    const FEED: &[u8] = br#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>t</title><id>f</id><updated>2026-12-20T00:00:00Z</updated>
<entry><id>a</id><title>First</title><link href="https://example.com/a"/><published>2026-12-20T01:00:00Z</published><updated>2026-12-20T02:00:00Z</updated></entry>
<entry><id>no-address</id><title>Bare</title><updated>2026-12-20T00:00:00Z</updated></entry>
<entry><id>b</id><title>Second</title><link href="https://example.com/b"/><updated>2026-12-20T03:00:00Z</updated></entry>
</feed>"#;

    fn poll_feed(seen: &mut RssSeenSet, limit: usize) -> SourcePollResult {
        poll_rss_source(
            SourceId::new("feed").unwrap(),
            FEED,
            "https://example.com/feed",
            seen,
            &rules(limit),
        )
        .unwrap()
    }

    #[test]
    fn feed_poll_reports_passed_on_and_held_back_links_with_dates() {
        let result = poll_feed(&mut RssSeenSet::new(), 1);

        assert_eq!(result.urls, ["https://example.com/b"]);
        let offers: Vec<_> = result
            .links
            .iter()
            .map(|link| (link.url.as_str(), link.offer))
            .collect();
        assert_eq!(
            offers,
            [
                ("https://example.com/b", LinkOffer::PassedOn),
                ("https://example.com/a", LinkOffer::HeldBack),
            ]
        );
        let first = &result.links[1];
        assert_eq!(first.title.as_deref(), Some("First"));
        assert_eq!(
            first.published.as_deref(),
            Some("2026-12-20T01:00:00+00:00")
        );
        assert_eq!(first.updated.as_deref(), Some("2026-12-20T02:00:00+00:00"));
        assert_eq!(result.links[0].published, None);
    }

    #[test]
    fn trial_feed_poll_leaves_no_memory_even_for_items_without_an_address() {
        let mut seen = RssSeenSet::new();

        let trial = poll_feed(&mut seen, 0);

        assert!(trial.urls.is_empty());
        assert!(trial
            .links
            .iter()
            .all(|link| link.offer == LinkOffer::Trial));
        assert_eq!(trial.links.len(), 2);
        assert_eq!(seen, RssSeenSet::new());
        assert_eq!(poll_feed(&mut seen, 9).urls.len(), 2);
        assert!(seen.is_seen("feed", "no-address"));
    }
}
