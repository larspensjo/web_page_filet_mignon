use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::SourceId;

/// Minimum gap between successful searches of one Brave source.
///
/// Brave bills per request, and extra same-day runs mostly return URLs the
/// seen-set already holds. 20 hours rather than 24 lets a daily run drift
/// earlier without skipping a day.
pub const BRAVE_MIN_SEARCH_INTERVAL_HOURS: i64 = 20;

/// Accepted requests after which no Brave source is searched for the rest of
/// the calendar month (UTC).
pub const BRAVE_MONTHLY_LIMIT: u32 = 1_000;
/// Trial searches stop earlier, to leave the rest for the real ones.
pub const BRAVE_TRIAL_MONTHLY_LIMIT: u32 = 850;

fn month_key(at: DateTime<Utc>) -> String {
    at.format("%Y-%m").to_string()
}

/// Records when each Brave source last completed a search Brave accepted.
///
/// Failed requests are never recorded, so a source that failed is searched
/// again on the next run. Every accepted request also counts towards its month.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BraveSearchLog {
    #[serde(default)]
    last_success_utc: BTreeMap<SourceId, DateTime<Utc>>,
    #[serde(default)]
    accepted_per_month: BTreeMap<String, u32>,
}

impl BraveSearchLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_success(&mut self, id: &SourceId, at: DateTime<Utc>) {
        self.last_success_utc.insert(id.clone(), at);
        *self.accepted_per_month.entry(month_key(at)).or_default() += 1;
    }

    /// Why no search may be made now because of the month's requests so far.
    pub fn monthly_stop(&self, trial: bool, now: DateTime<Utc>) -> Option<String> {
        let used = self
            .accepted_per_month
            .get(&month_key(now))
            .copied()
            .unwrap_or(0);
        if used >= BRAVE_MONTHLY_LIMIT {
            Some(format!(
                "{used} searches this month; all searches stop at {BRAVE_MONTHLY_LIMIT}"
            ))
        } else if trial && used >= BRAVE_TRIAL_MONTHLY_LIMIT {
            Some(format!(
                "{used} searches this month; trial searches stop at {BRAVE_TRIAL_MONTHLY_LIMIT}"
            ))
        } else {
            None
        }
    }

    /// Age of the source's last successful search when it is too recent to
    /// search again. A timestamp in the future (clock change) counts as due.
    pub fn recent_search_age(&self, id: &SourceId, now: DateTime<Utc>) -> Option<Duration> {
        let age = now.signed_duration_since(*self.last_success_utc.get(id)?);
        (age >= Duration::zero() && age < Duration::hours(BRAVE_MIN_SEARCH_INTERVAL_HOURS))
            .then_some(age)
    }
}

/// Human-readable reason for skipping a source searched `age` ago.
pub fn brave_skip_reason(age: Duration) -> String {
    let searched = match age.num_hours() {
        0 => format!("{} min ago", age.num_minutes()),
        1 => "1 hour ago".to_string(),
        hours => format!("{hours} hours ago"),
    };
    format!(
        "searched {searched}; Brave sources are searched at most once per \
         {BRAVE_MIN_SEARCH_INTERVAL_HOURS} hours"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> SourceId {
        SourceId::new(value).expect("valid")
    }

    fn at(hours: i64) -> DateTime<Utc> {
        DateTime::<Utc>::from_timestamp(1_800_000_000, 0).expect("valid") + Duration::hours(hours)
    }

    #[test]
    fn never_searched_source_is_due() {
        let log = BraveSearchLog::new();
        assert_eq!(log.recent_search_age(&id("brave-a"), at(0)), None);
    }

    #[test]
    fn source_searched_within_interval_is_skipped_with_its_age() {
        let mut log = BraveSearchLog::new();
        log.record_success(&id("brave-a"), at(0));
        assert_eq!(
            log.recent_search_age(&id("brave-a"), at(5)),
            Some(Duration::hours(5))
        );
        assert_eq!(log.recent_search_age(&id("brave-b"), at(5)), None);
    }

    #[test]
    fn source_is_due_again_once_the_interval_has_passed() {
        let mut log = BraveSearchLog::new();
        log.record_success(&id("brave-a"), at(0));
        assert!(log
            .recent_search_age(&id("brave-a"), at(BRAVE_MIN_SEARCH_INTERVAL_HOURS - 1))
            .is_some());
        assert_eq!(
            log.recent_search_age(&id("brave-a"), at(BRAVE_MIN_SEARCH_INTERVAL_HOURS)),
            None
        );
    }

    #[test]
    fn future_timestamp_counts_as_due() {
        let mut log = BraveSearchLog::new();
        log.record_success(&id("brave-a"), at(3));
        assert_eq!(log.recent_search_age(&id("brave-a"), at(0)), None);
    }

    fn log_with(accepted: u32, when: DateTime<Utc>) -> BraveSearchLog {
        let mut log = BraveSearchLog::new();
        for _ in 0..accepted {
            log.record_success(&id("brave-a"), when);
        }
        ron::from_str(&ron::to_string(&log).unwrap()).unwrap()
    }

    #[test]
    fn trials_stop_before_real_searches_and_both_resume_next_month() {
        let december: DateTime<Utc> = "2026-12-31T23:59:00Z".parse().unwrap();
        let january = december + Duration::minutes(2);

        let log = log_with(BRAVE_TRIAL_MONTHLY_LIMIT - 1, december);
        assert_eq!(log.monthly_stop(true, december), None);

        let log = log_with(BRAVE_TRIAL_MONTHLY_LIMIT, december);
        assert!(log.monthly_stop(true, december).unwrap().contains("trial"));
        assert_eq!(log.monthly_stop(false, december), None);
        assert_eq!(log.monthly_stop(true, january), None);

        let log = log_with(BRAVE_MONTHLY_LIMIT, december);
        assert!(log.monthly_stop(true, december).is_some());
        assert!(log.monthly_stop(false, december).is_some());
        assert_eq!(log.monthly_stop(false, january), None);
    }

    #[test]
    fn a_log_from_an_older_build_loads_with_nothing_counted() {
        let log: BraveSearchLog =
            ron::from_str(r#"(last_success_utc: {"brave-a": "2027-01-15T08:00:00Z"})"#).unwrap();
        assert!(log.recent_search_age(&id("brave-a"), at(5)).is_some());
        assert_eq!(log.monthly_stop(true, at(5)), None);
    }

    #[test]
    fn roundtrips_through_ron() {
        let mut log = BraveSearchLog::new();
        log.record_success(&id("brave-a"), at(0));
        let text = ron::to_string(&log).expect("serialize");
        let loaded: BraveSearchLog = ron::from_str(&text).expect("deserialize");
        assert_eq!(loaded, log);
    }

    #[test]
    fn skip_reason_names_the_age_and_the_interval() {
        assert_eq!(
            brave_skip_reason(Duration::hours(3) + Duration::minutes(20)),
            "searched 3 hours ago; Brave sources are searched at most once per 20 hours"
        );
        assert!(brave_skip_reason(Duration::minutes(12)).starts_with("searched 12 min ago;"));
        assert!(brave_skip_reason(Duration::minutes(75)).starts_with("searched 1 hour ago;"));
    }
}
