//! Which download times an archive covers, and the exceptions a morning run makes.

use std::collections::BTreeMap;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};

use crate::archive_url_key;
use chrono::Timelike;

/// Exceptions to the lower bound for one resolved morning target.
/// Desktop callers use the empty default. Keys are canonical archive URLs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MorningMembership {
    pub carried: BTreeMap<String, Option<DateTime<Utc>>>,
    pub confirmed_undated: std::collections::BTreeSet<String>,
}

impl MorningMembership {
    pub fn includes(
        &self,
        since: Option<DateTime<Utc>>,
        url: &str,
        fetched: Option<DateTime<Utc>>,
    ) -> bool {
        if !self.confirmed_undated.is_empty()
            && self.confirmed_undated.contains(&archive_url_key(url))
        {
            return false;
        }
        since.zip(fetched).is_none_or(|(since, date)| date >= since)
            || (!self.carried.is_empty() && self.carried.contains_key(&archive_url_key(url)))
    }

    pub fn contains(&self, window: ArchiveWindow, url: &str, raw: Option<&str>) -> bool {
        if self.carried.is_empty() && self.confirmed_undated.is_empty() {
            return window.contains(raw);
        }
        let fetched = raw
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|date| date.with_timezone(&Utc));
        fetched.is_none_or(|date| date < window.until_utc())
            && self.includes(window.since_utc(), url, fetched)
    }

    pub(super) fn read_since(&self, since: DateTime<Utc>) -> Option<DateTime<Utc>> {
        // With no usable carried date the hints cannot prove a safe lower bound.
        self.carried
            .values()
            .try_fold(since, |bound, date| date.map(|d| bound.min(d)))
    }
}

/// The exact fetch-time bounds of an archive request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveWindow {
    since_utc: Option<DateTime<Utc>>,
    until_utc: DateTime<Utc>,
}

impl ArchiveWindow {
    pub fn from_submission(since_utc: Option<DateTime<Utc>>, submitted_at: DateTime<Utc>) -> Self {
        let remainder = submitted_at.nanosecond() % 1_000_000_000;
        let until_utc = if remainder == 0 {
            submitted_at
        } else {
            submitted_at + TimeDelta::nanoseconds(i64::from(1_000_000_000 - remainder))
        };
        Self::from_bounds(since_utc, until_utc)
    }

    pub(crate) fn from_bounds(since_utc: Option<DateTime<Utc>>, until_utc: DateTime<Utc>) -> Self {
        Self {
            since_utc,
            until_utc,
        }
    }

    pub fn since_utc(self) -> Option<DateTime<Utc>> {
        self.since_utc
    }

    pub fn until_utc(self) -> DateTime<Utc> {
        self.until_utc
    }

    pub fn contains(self, fetched_utc: Option<&str>) -> bool {
        fetched_utc
            .and_then(|date| DateTime::parse_from_rfc3339(date).ok())
            .is_none_or(|date| {
                self.since_utc.is_none_or(|since| date >= since) && date < self.until_utc
            })
    }
}

pub fn format_archive_timestamp(instant: DateTime<Utc>) -> String {
    instant.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

pub(crate) fn fetched_before_checkpoint(fetched_utc: &str, since: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(fetched_utc).is_ok_and(|parsed| parsed.with_timezone(&Utc) < since)
}
