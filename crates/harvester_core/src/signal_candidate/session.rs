//! The scoring state of each article in the current run.

use std::collections::{HashMap, HashSet};

use harvester_engine::llm::dto::SignalCandidateResult;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoringFailureClass {
    Wait,
    Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalCandidateState {
    Pending,
    Scoring {
        request_id: u64,
    },
    Completed {
        result: SignalCandidateResult,
    },
    Failed {
        class: ScoringFailureClass,
        reason: String,
    },
}

/// Current-epoch signal-candidate state counts for batch observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalCandidateObservationCounts {
    pub total: usize,
    pub pending_or_in_flight: usize,
    pub completed: usize,
    pub failed: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SignalCandidateSession {
    states: HashMap<String, SignalCandidateState>,
    input_digests: HashMap<String, String>,
    admission_order: Vec<String>,
    pending_request_ids: HashMap<String, u64>,
    pending_urls_by_request: HashMap<u64, String>,
    enqueued: u32,
    completed: u32,
    failed: u32,
}

impl SignalCandidateSession {
    pub(crate) fn retain_urls(&mut self, urls: &HashSet<String>) {
        self.states.retain(|url, _| urls.contains(url));
        self.input_digests.retain(|url, _| urls.contains(url));
        self.admission_order.retain(|url| urls.contains(url));
        self.pending_request_ids.retain(|url, _| urls.contains(url));
        self.pending_urls_by_request
            .retain(|_, url| urls.contains(url));
    }
    pub fn enqueue(&mut self, url: String, input_digest: String) -> bool {
        if self.states.contains_key(&url)
            && self.input_digests.get(&url) == Some(&input_digest)
            && !matches!(
                self.states.get(&url),
                Some(SignalCandidateState::Failed { .. })
            )
        {
            return false;
        }
        if matches!(
            self.states.get(&url),
            Some(SignalCandidateState::Pending | SignalCandidateState::Scoring { .. })
        ) {
            return false;
        }
        self.admission_order.retain(|existing| existing != &url);
        self.admission_order.push(url.clone());
        self.input_digests.insert(url.clone(), input_digest);
        self.states.insert(url, SignalCandidateState::Pending);
        self.enqueued += 1;
        true
    }

    pub fn input_digest_for(&self, url: &str) -> Option<&str> {
        self.input_digests.get(url).map(String::as_str)
    }

    pub(crate) fn next_pending_url(&self) -> Option<&str> {
        self.admission_order
            .iter()
            .find(|url| matches!(self.states.get(*url), Some(SignalCandidateState::Pending)))
            .map(String::as_str)
    }

    pub(crate) fn fail_all_pending(
        &mut self,
        class: ScoringFailureClass,
        reason: &str,
    ) -> Vec<String> {
        let mut failed = Vec::new();
        while let Some(url) = self.next_pending_url().map(str::to_owned) {
            self.fail(&url, class, reason);
            failed.push(url);
        }
        failed
    }

    pub fn mark_scoring(&mut self, url: &str, request_id: u64) {
        if let Some(slot) = self.states.get_mut(url) {
            *slot = SignalCandidateState::Scoring { request_id };
            self.pending_request_ids.insert(url.to_string(), request_id);
            self.pending_urls_by_request
                .insert(request_id, url.to_string());
        }
    }

    pub fn complete(&mut self, url: &str, result: SignalCandidateResult) {
        if let Some(slot) = self.states.get_mut(url) {
            if matches!(
                slot,
                SignalCandidateState::Completed { .. } | SignalCandidateState::Failed { .. }
            ) {
                return;
            }
            *slot = SignalCandidateState::Completed { result };
            self.completed += 1;
            if let Some(request_id) = self.pending_request_ids.remove(url) {
                self.pending_urls_by_request.remove(&request_id);
            }
        }
    }

    pub fn fail(&mut self, url: &str, class: ScoringFailureClass, reason: impl Into<String>) {
        if let Some(slot) = self.states.get_mut(url) {
            if matches!(
                slot,
                SignalCandidateState::Completed { .. } | SignalCandidateState::Failed { .. }
            ) {
                return;
            }
            *slot = SignalCandidateState::Failed {
                class,
                reason: reason.into(),
            };
            self.failed += 1;
            if let Some(request_id) = self.pending_request_ids.remove(url) {
                self.pending_urls_by_request.remove(&request_id);
            }
        }
    }

    pub(crate) fn withdraw_pending(&mut self) -> Vec<String> {
        let withdrawn: Vec<_> = self
            .states
            .iter()
            .filter(|(_, state)| matches!(state, SignalCandidateState::Pending))
            .map(|(url, _)| url.clone())
            .collect();
        for url in &withdrawn {
            self.states.remove(url);
            self.input_digests.remove(url);
        }
        self.admission_order
            .retain(|url| self.states.contains_key(url));
        withdrawn
    }

    /// Returns a single-snapshot classification of the current state map.
    pub fn observation_counts(&self) -> SignalCandidateObservationCounts {
        let mut counts = SignalCandidateObservationCounts {
            total: self.states.len(),
            pending_or_in_flight: 0,
            completed: 0,
            failed: 0,
        };

        for state in self.states.values() {
            match state {
                SignalCandidateState::Pending | SignalCandidateState::Scoring { .. } => {
                    counts.pending_or_in_flight += 1;
                }
                SignalCandidateState::Completed { .. } => counts.completed += 1,
                SignalCandidateState::Failed { .. } => counts.failed += 1,
            }
        }

        counts
    }

    pub fn state_for(&self, url: &str) -> Option<&SignalCandidateState> {
        self.states.get(url)
    }

    pub fn request_id_for(&self, url: &str) -> Option<u64> {
        self.pending_request_ids.get(url).copied()
    }

    pub fn url_for_request(&self, request_id: u64) -> Option<&str> {
        self.pending_urls_by_request
            .get(&request_id)
            .map(String::as_str)
    }

    pub fn iter_completed(&self) -> impl Iterator<Item = (&str, &SignalCandidateResult)> {
        self.states.iter().filter_map(|(url, state)| match state {
            SignalCandidateState::Completed { result } => Some((url.as_str(), result)),
            _ => None,
        })
    }

    pub fn iter_states(&self) -> impl Iterator<Item = (&str, &SignalCandidateState)> {
        self.states.iter().map(|(url, state)| (url.as_str(), state))
    }

    pub fn enqueued_count(&self) -> u32 {
        self.enqueued
    }

    pub fn completed_count(&self) -> u32 {
        self.completed
    }

    pub fn failed_count(&self) -> u32 {
        self.failed
    }

    pub fn in_flight_count(&self) -> u32 {
        self.states
            .values()
            .filter(|state| {
                matches!(
                    state,
                    SignalCandidateState::Pending | SignalCandidateState::Scoring { .. }
                )
            })
            .count() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample_result;
    use super::*;
    use harvester_engine::llm::dto::SourceTier;

    #[test]
    fn pending_then_scoring_then_completed_transitions() {
        let mut s = SignalCandidateSession::default();
        s.enqueue("https://a/1".into(), "fixture-input".to_string());
        assert!(matches!(
            s.state_for("https://a/1"),
            Some(SignalCandidateState::Pending)
        ));

        s.mark_scoring("https://a/1", 42);
        assert!(matches!(
            s.state_for("https://a/1"),
            Some(SignalCandidateState::Scoring { request_id: 42 })
        ));

        s.complete("https://a/1", sample_result(80, "k-one", SourceTier::Tier1));
        assert!(matches!(
            s.state_for("https://a/1"),
            Some(SignalCandidateState::Completed { .. })
        ));
        assert_eq!(s.completed_count(), 1);
    }

    #[test]
    fn failure_increments_failed_counter() {
        let mut s = SignalCandidateSession::default();
        s.enqueue("u".into(), "fixture-input".to_string());
        s.mark_scoring("u", 1);
        s.fail("u", ScoringFailureClass::Content, "validation: bad");
        assert_eq!(s.failed_count(), 1);
        assert!(matches!(
            s.state_for("u"),
            Some(SignalCandidateState::Failed { .. })
        ));
    }

    #[test]
    fn duplicate_terminal_transitions_do_not_double_count() {
        let mut s = SignalCandidateSession::default();
        s.enqueue("u".into(), "fixture-input".to_string());
        s.mark_scoring("u", 1);
        s.complete("u", sample_result(80, "k-one", SourceTier::Tier1));
        s.complete("u", sample_result(70, "k-two", SourceTier::Tier2));
        s.fail("u", ScoringFailureClass::Content, "late failure");

        assert_eq!(s.enqueued_count(), 1);
        assert_eq!(s.completed_count(), 1);
        assert_eq!(s.failed_count(), 0);
        assert_eq!(s.in_flight_count(), 0);
    }

    #[test]
    fn fail_then_late_complete_does_not_double_count() {
        let mut s = SignalCandidateSession::default();
        s.enqueue("u".into(), "fixture-input".to_string());
        s.mark_scoring("u", 1);
        s.fail("u", ScoringFailureClass::Content, "validation: bad");
        s.complete("u", sample_result(80, "k-one", SourceTier::Tier1));

        assert_eq!(s.enqueued_count(), 1);
        assert_eq!(s.completed_count(), 0);
        assert_eq!(s.failed_count(), 1);
        assert_eq!(s.in_flight_count(), 0);
    }

    #[test]
    fn duplicate_enqueue_is_idempotent() {
        let mut s = SignalCandidateSession::default();
        s.enqueue("u".into(), "fixture-input".to_string());
        s.enqueue("u".into(), "fixture-input".to_string());
        assert_eq!(s.enqueued_count(), 1);
    }

    #[test]
    fn changed_digest_preserves_pending_and_scoring_admission() {
        let mut session = SignalCandidateSession::default();
        assert!(session.enqueue("pending".into(), "first".into()));
        assert!(!session.enqueue("pending".into(), "second".into()));
        assert_eq!(session.input_digest_for("pending"), Some("first"));
        assert_eq!(session.enqueued_count(), 1);

        assert!(session.enqueue("scoring".into(), "first".into()));
        session.mark_scoring("scoring", 7);
        assert!(!session.enqueue("scoring".into(), "second".into()));
        assert_eq!(session.url_for_request(7), Some("scoring"));
        assert_eq!(session.input_digest_for("scoring"), Some("first"));

        assert_eq!(session.enqueued_count(), 2);
    }

    #[test]
    fn observation_counts_classify_each_current_signal_state() {
        let mut session = SignalCandidateSession::default();
        session.enqueue("pending".into(), "fixture-input".to_string());
        session.enqueue("scoring".into(), "fixture-input".to_string());
        session.mark_scoring("scoring", 1);
        session.enqueue("completed".into(), "fixture-input".to_string());
        session.complete(
            "completed",
            sample_result(80, "complete", SourceTier::Tier1),
        );
        session.enqueue("failed".into(), "fixture-input".to_string());
        session.fail("failed", ScoringFailureClass::Content, "validation: bad");

        let counts = session.observation_counts();

        assert_eq!(counts.total, 4);
        assert_eq!(counts.pending_or_in_flight, 2);
        assert_eq!(counts.completed, 1);
        assert_eq!(counts.failed, 1);
        assert_eq!(
            counts.total,
            session.states.len(),
            "the current-map partition must include every signal URL exactly once"
        );
    }

    #[test]
    fn observation_counts_include_current_members_after_readmission() {
        let mut session = SignalCandidateSession::default();
        session.enqueue("completed".into(), "first".into());
        session.complete(
            "completed",
            sample_result(80, "complete", SourceTier::Tier1),
        );
        session.enqueue("failed".into(), "first".into());
        session.fail("failed", ScoringFailureClass::Content, "validation: bad");
        assert!(session.enqueue("completed".into(), "new-input".into()));
        assert!(session.enqueue("failed".into(), "new-input".into()));
        session.enqueue("new-member".into(), "first".into());
        let counts = session.observation_counts();
        assert_eq!(session.completed_count(), 1);
        assert_eq!(session.failed_count(), 1);
        assert_eq!(session.enqueued_count(), 5);
        assert_eq!(counts.total, 3);
        assert_eq!(counts.pending_or_in_flight, 3);
        assert_eq!(counts.completed, 0);
        assert_eq!(counts.failed, 0);
        assert_eq!(counts.total, session.states.len());
    }
}
