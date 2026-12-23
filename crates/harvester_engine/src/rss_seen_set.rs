use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};

const MAX_GUIDS_PER_FEED: usize = 10_000;
const EVICT_BATCH: usize = MAX_GUIDS_PER_FEED / 5;

/// Items this much older than a feed's first real poll never enter.
const FEED_START_GRACE_DAYS: i64 = 2;

/// What one poll of a feed may pass on.
#[derive(Clone, Copy, Debug)]
pub struct FeedPollRules {
    pub max_age: Duration,
    /// Links passed on per poll. Zero is a trial, which leaves no memory.
    pub limit: usize,
    pub now: DateTime<Utc>,
}

/// How one feed poll divided its entries.
#[derive(Debug, Default)]
pub struct FeedSelection {
    /// Emitted and marked seen.
    pub passed_on: Vec<crate::rss_parse::FeedEntry>,
    /// Unseen entries beyond the limit. They stay unseen for the next poll.
    pub held_back: Vec<crate::rss_parse::FeedEntry>,
    pub repeats: usize,
    /// Entries past the age limit or from before the feed was first used.
    pub too_old: usize,
}

/// Tracks seen GUIDs per RSS source to prevent reprocessing.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RssSeenSet {
    map: BTreeMap<String, SeenGuids>,
    /// First successful real poll per feed. A feed with GUIDs but no entry here
    /// was in use before starting points existed; only the age limit applies.
    #[serde(default)]
    started: BTreeMap<String, DateTime<Utc>>,
}

impl RssSeenSet {
    /// Creates an empty seen-set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns whether the GUID is recorded for `source_id`.
    pub fn is_seen(&self, source_id: &str, guid: &str) -> bool {
        self.map
            .get(source_id)
            .map(|guids| guids.contains(guid))
            .unwrap_or(false)
    }

    /// Enumerate persisted GUIDs for a canned poll through the normal filter.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.map.iter().flat_map(|(source, guids)| {
            guids
                .guids
                .iter()
                .map(move |guid| (source.as_str(), guid.as_str()))
        })
    }

    /// Forget a replayed URL across feeds in a private benchmark copy.
    pub fn forget_guid_everywhere(&mut self, guid: &str) {
        for guids in self.map.values_mut() {
            if guids.lookup.remove(guid) {
                guids.guids.retain(|existing| existing != guid);
            }
        }
    }

    /// Marks a GUID as seen for `source_id`. Returns true when the GUID was new.
    pub fn mark_seen(&mut self, source_id: &str, guid: &str) -> bool {
        self.map
            .entry(source_id.to_string())
            .or_default()
            .mark(guid)
    }

    /// Filters out entries whose GUIDs were previously marked seen.
    /// All GUIDs are marked seen regardless of the return value.
    pub fn filter_unseen_entries(
        &mut self,
        source_id: &str,
        entries: Vec<crate::rss_parse::FeedEntry>,
    ) -> Vec<crate::rss_parse::FeedEntry> {
        let mut unseen = Vec::new();

        for entry in entries {
            if self.mark_seen(source_id, &entry.guid) {
                unseen.push(entry);
            }
        }

        unseen
    }

    /// Select unseen entries young enough to be news, newest first, up to the
    /// limit. Entries beyond the limit stay unseen for the next poll, and
    /// entries that are too old are only counted. The first real poll sets the
    /// feed's permanent starting point. A trial (limit zero) changes nothing.
    pub fn select_entries(
        &mut self,
        source_id: &str,
        entries: Vec<crate::rss_parse::FeedEntry>,
        rules: &FeedPollRules,
    ) -> FeedSelection {
        let trial = rules.limit == 0;
        let first_real_poll =
            !trial && !self.map.contains_key(source_id) && !self.started.contains_key(source_id);
        if first_real_poll {
            self.started.insert(source_id.to_string(), rules.now);
        }
        let age_floor = rules.now - rules.max_age;
        let floor = self
            .started
            .get(source_id)
            .map(|started| *started - Duration::days(FEED_START_GRACE_DAYS))
            .map_or(age_floor, |start_floor| start_floor.max(age_floor));

        let mut selection = FeedSelection::default();
        let mut fresh = Vec::new();
        for entry in entries {
            if self.is_seen(source_id, &entry.guid) {
                selection.repeats += 1;
                continue;
            }
            let date = entry.date();
            if date.is_some_and(|date| date < floor) {
                selection.too_old += 1;
            } else if first_real_poll && date.is_none() {
                // Its age is unknown, so it may be history. One that appears
                // after the starting point is news.
                self.mark_seen(source_id, &entry.guid);
                selection.too_old += 1;
            } else if entry.url.is_none() {
                if !trial {
                    self.mark_seen(source_id, &entry.guid);
                }
            } else {
                // An undated or future-dated entry counts as published now.
                fresh.push((date.unwrap_or(rules.now).min(rules.now), entry));
            }
        }

        // Stable, so entries with equal dates keep the feed's own order.
        fresh.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
        for (_, entry) in fresh {
            if selection.passed_on.len() >= rules.limit {
                selection.held_back.push(entry);
            } else if self.mark_seen(source_id, &entry.guid) {
                selection.passed_on.push(entry);
            } else {
                selection.repeats += 1;
            }
        }

        selection
    }
}

impl PartialEq for RssSeenSet {
    fn eq(&self, other: &Self) -> bool {
        self.map == other.map && self.started == other.started
    }
}

#[derive(Clone, Debug, Default)]
struct SeenGuids {
    guids: VecDeque<String>,
    lookup: HashSet<String>,
}

impl SeenGuids {
    fn contains(&self, guid: &str) -> bool {
        self.lookup.contains(guid)
    }

    fn mark(&mut self, guid: &str) -> bool {
        if self.lookup.contains(guid) {
            return false;
        }

        let owned_guid = guid.to_string();
        if self.guids.len() >= MAX_GUIDS_PER_FEED {
            self.evict_oldest();
        }

        self.guids.push_back(owned_guid.clone());
        self.lookup.insert(owned_guid);
        true
    }

    fn evict_oldest(&mut self) {
        let to_remove = EVICT_BATCH.min(self.guids.len());
        for _ in 0..to_remove {
            if let Some(old_guid) = self.guids.pop_front() {
                self.lookup.remove(&old_guid);
            } else {
                break;
            }
        }
    }
}

impl Serialize for SeenGuids {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.guids.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SeenGuids {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let guids = VecDeque::deserialize(deserializer)?;
        let lookup = guids.iter().cloned().collect();
        Ok(SeenGuids { guids, lookup })
    }
}

impl PartialEq for SeenGuids {
    fn eq(&self, other: &Self) -> bool {
        self.guids == other.guids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rss_parse::FeedEntry;

    fn feed_entry(guid: &str, url: Option<&str>) -> FeedEntry {
        FeedEntry {
            guid: guid.to_string(),
            url: url.map(|value| value.to_string()),
            title: None,
            published: Some(now()),
            updated: None,
        }
    }

    fn now() -> DateTime<Utc> {
        "2026-12-22T06:00:00Z".parse().unwrap()
    }

    fn rules(limit: usize) -> FeedPollRules {
        FeedPollRules {
            max_age: Duration::days(7),
            limit,
            now: now(),
        }
    }

    #[test]
    fn filter_unseen_entries_returns_all_first_time() {
        let mut set = RssSeenSet::new();
        let entries = vec![
            feed_entry("guid-1", Some("https://example.com/1")),
            feed_entry("guid-2", Some("https://example.com/2")),
        ];

        let unseen = set.filter_unseen_entries("source-a", entries.clone());
        assert_eq!(unseen.len(), entries.len());
        assert!(set.is_seen("source-a", "guid-1"));
        assert!(set.is_seen("source-a", "guid-2"));
    }

    #[test]
    fn filter_unseen_entries_returns_empty_for_same_entries() {
        let mut set = RssSeenSet::new();
        let entries = vec![feed_entry("guid-1", Some("https://example.com/1"))];
        let _ = set.filter_unseen_entries("source-a", entries.clone());
        let second = set.filter_unseen_entries("source-a", entries);
        assert!(second.is_empty());
    }

    #[test]
    fn filter_unseen_entries_handles_mixed_seen_and_new() {
        let mut set = RssSeenSet::new();
        let first_batch = vec![feed_entry("guid-1", Some("https://example.com/1"))];
        let _ = set.filter_unseen_entries("source-a", first_batch);

        let second_batch = vec![
            feed_entry("guid-1", Some("https://example.com/1")),
            feed_entry("guid-2", Some("https://example.com/2")),
        ];
        let unseen = set.filter_unseen_entries("source-a", second_batch);
        assert_eq!(unseen.len(), 1);
        assert_eq!(unseen[0].guid, "guid-2");
    }

    #[test]
    fn no_url_entries_are_still_marked_seen() {
        let mut set = RssSeenSet::new();
        let no_url = feed_entry("no-url", None);
        let _ = set.filter_unseen_entries("source-a", vec![no_url.clone()]);
        let second = set.filter_unseen_entries("source-a", vec![no_url]);
        assert!(second.is_empty());
    }

    #[test]
    fn eviction_removes_oldest_guids_at_capacity() {
        let mut set = RssSeenSet::new();
        let source_id = "source-evict";
        let total = MAX_GUIDS_PER_FEED + 1;
        let entries: Vec<FeedEntry> = (0..total)
            .map(|index| feed_entry(&format!("guid-{}", index), Some("https://example.com/")))
            .collect();

        let _ = set.filter_unseen_entries(source_id, entries);
        assert!(!set.is_seen(source_id, "guid-0"));
        assert!(set.is_seen(source_id, &format!("guid-{}", total - 1)));
    }

    #[test]
    fn different_sources_have_independent_sets() {
        let mut set = RssSeenSet::new();
        let entry_a = feed_entry("shared", Some("https://example.com/"));
        let entry_b = feed_entry("shared", Some("https://example.com/"));

        let _ = set.filter_unseen_entries("source-a", vec![entry_a]);
        let unseen = set.filter_unseen_entries("source-b", vec![entry_b]);
        assert_eq!(unseen.len(), 1);
    }

    #[test]
    fn limited_poll_leaves_entries_after_the_limit_for_the_next_poll() {
        let mut set = RssSeenSet::new();
        let entries = || {
            vec![
                feed_entry("guid-1", Some("https://example.com/1")),
                feed_entry("guid-2", Some("https://example.com/2")),
                feed_entry("guid-3", Some("https://example.com/3")),
            ]
        };

        let first = set.select_entries("source", entries(), &rules(1));
        assert_eq!(
            first
                .passed_on
                .iter()
                .map(|entry| entry.guid.as_str())
                .collect::<Vec<_>>(),
            ["guid-1"]
        );
        assert_eq!((first.repeats, first.held_back.len()), (0, 2));

        let second = set.select_entries("source", entries(), &rules(1));
        assert_eq!(
            second
                .passed_on
                .iter()
                .map(|entry| entry.guid.as_str())
                .collect::<Vec<_>>(),
            ["guid-2"]
        );
        assert_eq!((second.repeats, second.held_back.len()), (1, 1));
    }

    /// Days are counted from `now()`; `None` leaves the entry undated.
    fn aged(guid: &str, age_days: Option<i64>) -> FeedEntry {
        FeedEntry {
            published: age_days.map(|days| now() - Duration::days(days)),
            ..feed_entry(guid, Some(&format!("https://example.com/{guid}")))
        }
    }

    /// One poll `day` days after `now()`, with the memory saved and loaded first.
    fn poll(set: &mut RssSeenSet, day: i64, limit: usize, entries: &[FeedEntry]) -> Vec<String> {
        *set = ron::from_str(&ron::to_string(set).unwrap()).unwrap();
        let rules = FeedPollRules {
            now: now() + Duration::days(day),
            ..rules(limit)
        };
        set.select_entries("feed", entries.to_vec(), &rules)
            .passed_on
            .into_iter()
            .map(|entry| entry.guid)
            .collect()
    }

    fn in_use() -> RssSeenSet {
        // The form older builds write: no starting points.
        ron::from_str(r#"(map: {"feed": ["earlier"]})"#).unwrap()
    }

    #[test]
    fn a_long_feed_passes_on_its_recent_items_and_never_refills_from_its_history() {
        let mut set = RssSeenSet::new();
        let mut entries: Vec<_> = (0..1_485)
            .map(|index| aged(&format!("old-{index}"), Some(8 + index)))
            .collect();
        entries.extend([
            aged("two-days", Some(2)),
            aged("today", Some(0)),
            aged("yesterday", Some(1)),
        ]);

        assert_eq!(
            poll(&mut set, 0, 10, &entries),
            ["today", "yesterday", "two-days"]
        );
        assert!(poll(&mut set, 1, 10, &entries).is_empty());
    }

    #[test]
    fn items_from_before_the_first_real_poll_never_enter_later() {
        let mut set = RssSeenSet::new();
        let entries = [aged("before", Some(4)), aged("fresh", Some(0))];

        assert_eq!(poll(&mut set, 0, 10, &entries), ["fresh"]);
        for day in 1..=5 {
            assert!(poll(&mut set, day, 10, &entries).is_empty(), "day {day}");
        }
    }

    #[test]
    fn an_empty_feed_sets_the_starting_point() {
        let mut set = RssSeenSet::new();
        assert!(poll(&mut set, 0, 10, &[]).is_empty());

        let entries = [aged("old", Some(3)), aged("new", Some(-1))];
        assert_eq!(poll(&mut set, 1, 10, &entries), ["new"]);
    }

    #[test]
    fn a_feed_already_in_use_has_only_the_age_limit() {
        let entries = [
            aged("eight", Some(8)),
            aged("six", Some(6)),
            aged("undated", None),
        ];

        assert_eq!(poll(&mut in_use(), 0, 10, &entries), ["undated", "six"]);
    }

    #[test]
    fn the_newest_items_come_first_and_the_rest_stay_for_the_next_poll() {
        let mut set = in_use();
        let update_only = FeedEntry {
            published: None,
            updated: Some(now() - Duration::days(1)),
            ..aged("updated", None)
        };
        let stale_update_only = FeedEntry {
            updated: Some(now() - Duration::days(9)),
            ..aged("stale", None)
        };
        let entries = [
            stale_update_only,
            aged("five", Some(5)),
            aged("three", Some(3)),
            update_only,
            aged("future", Some(-30)),
        ];

        assert_eq!(poll(&mut set, 0, 2, &entries), ["future", "updated"]);
        assert_eq!(poll(&mut set, 0, 2, &entries), ["three", "five"]);
    }

    #[test]
    fn undated_items_present_at_the_start_are_history_and_later_ones_are_news() {
        let mut set = RssSeenSet::new();
        assert!(poll(&mut set, 0, 10, &[aged("present", None)]).is_empty());

        let entries = [aged("present", None), aged("appeared", None)];
        assert_eq!(poll(&mut set, 1, 10, &entries), ["appeared"]);
    }

    #[test]
    fn a_trial_records_only_recent_items_and_leaves_the_first_poll_for_later() {
        let mut set = RssSeenSet::new();
        let entries = [
            aged("old", Some(9)),
            aged("undated", None),
            aged("new", Some(0)),
        ];

        let trial = set.select_entries("feed", entries.to_vec(), &rules(0));
        assert_eq!((trial.held_back.len(), trial.too_old), (2, 1));
        assert_eq!(set, RssSeenSet::new());

        assert_eq!(poll(&mut set, 0, 10, &entries), ["new"]);
        assert!(poll(&mut set, 1, 10, &entries).is_empty());
    }
}
