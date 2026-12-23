use crate::signal_key_merge::{group_signal_keys, SignalKeyGroups};
use harvester_engine::{
    archive_url_key, ArchiveFoldReason, ArchiveFoldReport, ArchiveFoldedArticle,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use harvester_engine::llm::dto::SignalCandidateResult;
use harvester_engine::llm::prompt::PromptVersion;
use harvester_engine::llm::EMPTY_CLEAN_TEXT_HASH;

use crate::cache_utils::hex_digest;

const ACTIVE_PROMPT_ID: &str = "ArticleSignalCandidate";
pub const DEFAULT_SELECTION_THRESHOLD: u8 = 60;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalCandidateDialogDefault {
    OnAllSettled,
    OffPartial,
    OffDisabled,
    OffEmpty,
}

/// Manual exclusion key. Versioned so a stale exclusion never silently drops a
/// future unrelated cluster that reused the same slug.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OverrideKey {
    pub signal_key: String,
    pub prompt_id: String,
    pub prompt_version: PromptVersion,
}

/// A known checkpoint. A missing date here means the checkpoint was cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionWindow {
    pub since_utc: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalOverride {
    pub key: OverrideKey,
    /// Unassigned until the first valid load, including files rewritten by older builds.
    pub window: Option<ExclusionWindow>,
}

impl From<OverrideKey> for SignalOverride {
    fn from(key: OverrideKey) -> Self {
        Self { key, window: None }
    }
}

/// Keep only entries belonging to the durable value, including for CLI edits.
pub fn end_for_checkpoint(entries: &mut Vec<SignalOverride>, current: ExclusionWindow) -> usize {
    let before = entries.len();
    entries.retain(|entry| entry.window == Some(current));
    before - entries.len()
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ExclusionReference {
    // Late file hydration must assign legacy keys to the original window.
    pub first_loaded: Option<ExclusionWindow>,
    pub current: Option<ExclusionWindow>,
    // Unlike the desktop status, track even superseded requests until they reply.
    pub pending: HashMap<u64, ExclusionWindow>,
    pub last_write: Option<u64>,
    pub stale: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SignalExclusions {
    excluded: HashSet<OverrideKey>,
    entries: Vec<SignalOverride>,
}

impl SignalExclusions {
    pub fn excluded(&self) -> &HashSet<OverrideKey> {
        &self.excluded
    }

    pub(crate) fn snapshot(&self) -> Vec<SignalOverride> {
        self.entries.clone()
    }

    pub(crate) fn replace(&mut self, entries: Vec<SignalOverride>) {
        self.excluded = entries.iter().map(|e| e.key.clone()).collect();
        self.entries = entries;
    }

    #[cfg(test)]
    pub(crate) fn set_excluded(&mut self, set: HashSet<OverrideKey>) {
        self.replace(set.into_iter().map(Into::into).collect());
    }

    #[cfg(test)]
    pub(crate) fn add_exclusion(&mut self, key: OverrideKey) {
        if self.excluded.insert(key.clone()) {
            self.entries.push(key.into());
        }
    }

    pub(crate) fn toggle(&mut self, key: OverrideKey, window: Option<ExclusionWindow>) {
        if self.excluded.remove(&key) {
            self.entries.retain(|entry| entry.key != key);
        } else {
            self.excluded.insert(key.clone());
            self.entries.push(SignalOverride { key, window });
        }
    }

    pub fn override_fingerprint(&self) -> String {
        use sha2::Digest;

        let mut entries: Vec<&OverrideKey> = self.excluded.iter().collect();
        entries.sort_by(|a, b| {
            a.signal_key
                .cmp(&b.signal_key)
                .then(a.prompt_id.cmp(&b.prompt_id))
                .then(a.prompt_version.cmp(&b.prompt_version))
        });

        let mut h = sha2::Sha256::new();
        for key in entries {
            h.update(key.signal_key.as_bytes());
            h.update(b"|");
            h.update(key.prompt_id.as_bytes());
            h.update(b"|");
            h.update(key.prompt_version.to_be_bytes());
            h.update(b";");
        }
        hex_digest(h.finalize())
    }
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

#[derive(Debug, Clone)]
pub struct ScoredCandidate {
    pub url: String,
    pub content_hash: Option<String>,
    pub result: SignalCandidateResult,
}

/// Corpus metadata stores the SHA-256 of clean text, even when extraction is empty.
/// Empty text and absent hashes provide no evidence that two articles are copies.
pub(crate) fn foldable_content_hash(hash: &str) -> Option<&str> {
    (!hash.is_empty() && hash != EMPTY_CLEAN_TEXT_HASH).then_some(hash)
}

fn election_order(a: &ScoredCandidate, b: &ScoredCandidate) -> std::cmp::Ordering {
    a.result
        .source_tier
        .cmp(&b.result.source_tier)
        .then(b.result.signal_score.cmp(&a.result.signal_score))
        .then(a.url.cmp(&b.url))
}

#[derive(Debug, Clone)]
pub struct SelectionPolicy {
    pub threshold: u8,
    pub active_prompt_version: PromptVersion,
    pub excluded: HashSet<OverrideKey>,
}

impl Default for SelectionPolicy {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_SELECTION_THRESHOLD,
            active_prompt_version: 1,
            excluded: HashSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalCandidateArchiveSelection {
    pub(crate) dialog_counts: ArchiveDialogCounts,
    pub selected_urls: Vec<String>,
    pub folds: ArchiveFoldReport,
    pub threshold: u8,
    pub override_fingerprint: String,
    pub cache_fingerprint: String,
    pub token_estimates: crate::ArchiveTokenEstimates,
    pub scoring_in_progress: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ArchiveDialogCounts {
    pub scored_selection_excluded: usize,
    pub full_archive_excluded: usize,
    pub scored: u32,
    pub failed: u32,
}

impl SignalCandidateArchiveSelection {
    pub fn new(
        selected_urls: Vec<String>,
        folds: ArchiveFoldReport,
        threshold: u8,
        override_fingerprint: String,
        cache_fingerprint: String,
        token_estimates: crate::ArchiveTokenEstimates,
        scoring_in_progress: bool,
    ) -> Self {
        Self {
            dialog_counts: ArchiveDialogCounts::default(),
            selected_urls,
            folds,
            threshold,
            override_fingerprint,
            cache_fingerprint,
            token_estimates,
            scoring_in_progress,
        }
    }
}

/// Membership for a group of above-threshold articles, including excluded articles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalCandidateGroupMembership {
    pub group_id: String,
    pub urls: Vec<String>,
    pub representative: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalCandidateSelection {
    pub(crate) excluded_count: usize,
    pub selected_urls: Vec<String>,
    pub folds: ArchiveFoldReport,
    key_groups: SignalKeyGroups,
    groups: HashMap<String, SignalCandidateGroupMembership>,
    export_groups: HashMap<String, SignalCandidateGroupMembership>,
    group_for_url: HashMap<String, String>,
}

impl Default for SignalCandidateSelection {
    fn default() -> Self {
        Self::compute(&[], SelectionPolicy::default())
    }
}

impl SignalCandidateSelection {
    pub fn compute(input: &[ScoredCandidate], policy: SelectionPolicy) -> Self {
        let mut above_threshold: Vec<_> = input
            .iter()
            .filter(|candidate| candidate.result.signal_score >= policy.threshold)
            .collect();
        above_threshold.sort_by(|a, b| election_order(a, b));
        let key_groups = group_signal_keys(above_threshold.iter().map(|c| &c.result.signal_key));
        let excluded_keys: HashSet<_> = policy
            .excluded
            .iter()
            .filter(|key| {
                key.prompt_id == ACTIVE_PROMPT_ID
                    && key.prompt_version == policy.active_prompt_version
            })
            .map(|key| canonical_signal_key(&key.signal_key))
            .collect();
        let mut candidates_by_group: HashMap<String, Vec<&ScoredCandidate>> = HashMap::new();
        for candidate in &above_threshold {
            let group_id = key_groups
                .group_id(&candidate.result.signal_key)
                .expect("grouped candidate key")
                .to_string();
            candidates_by_group
                .entry(group_id)
                .or_default()
                .push(candidate);
        }
        // Elect content representatives globally after exclusions, before using
        // the already computed key groups to elect same-event representatives.
        let eligible: Vec<_> = above_threshold
            .iter()
            .copied()
            .filter(|candidate| {
                !excluded_keys.contains(&canonical_signal_key(&candidate.result.signal_key))
            })
            .collect();
        let excluded_count = above_threshold.len() - eligible.len();
        let mut by_hash = HashMap::new();
        let mut content_rep_for_url = HashMap::new();
        let mut survivors_by_group: HashMap<_, Vec<_>> = HashMap::new();
        for candidate in &eligible {
            let hash = candidate
                .content_hash
                .as_deref()
                .and_then(foldable_content_hash);
            let rep = hash
                .map(|hash| *by_hash.entry(hash).or_insert(*candidate))
                .unwrap_or(*candidate);
            content_rep_for_url.insert(candidate.url.as_str(), rep);
            if rep.url == candidate.url {
                let group = key_groups
                    .group_id(&candidate.result.signal_key)
                    .expect("grouped key");
                survivors_by_group
                    .entry(group)
                    .or_default()
                    .push(*candidate);
            }
        }
        let mut final_rep_for_url = HashMap::new();
        let mut reps = Vec::new();
        for survivors in survivors_by_group.values() {
            let rep = survivors[0];
            reps.push(rep);
            for survivor in survivors {
                final_rep_for_url.insert(survivor.url.as_str(), rep);
            }
        }
        let mut folds = ArchiveFoldReport::new();
        for candidate in eligible {
            let content_rep = content_rep_for_url[candidate.url.as_str()];
            let final_rep = final_rep_for_url[content_rep.url.as_str()];
            final_rep_for_url.insert(candidate.url.as_str(), final_rep);
            if final_rep.url != candidate.url {
                let reason = if content_rep.url != candidate.url {
                    ArchiveFoldReason::IdenticalContent
                } else {
                    ArchiveFoldReason::SameEvent
                };
                folds
                    .entry(archive_url_key(&final_rep.url))
                    .or_default()
                    .push(ArchiveFoldedArticle {
                        url: candidate.url.clone(),
                        signal_key: Some(candidate.result.signal_key.clone()),
                        reason,
                    });
            }
        }
        let mut groups = HashMap::new();
        // Key membership remains about the original above-threshold key population.
        // URL membership follows the final exported document, including content
        // followers whose own slug belongs to a different key group.
        for (group_id, candidates) in candidates_by_group {
            let urls = candidates
                .iter()
                .map(|candidate| candidate.url.clone())
                .collect();
            let representative = survivors_by_group
                .get(group_id.as_str())
                .map(|survivors| survivors[0].url.clone())
                .or_else(|| {
                    candidates.iter().find_map(|candidate| {
                        final_rep_for_url
                            .get(candidate.url.as_str())
                            .map(|rep| rep.url.clone())
                    })
                });
            groups.insert(
                group_id.clone(),
                SignalCandidateGroupMembership {
                    group_id,
                    urls,
                    representative,
                },
            );
        }
        let mut export_groups: HashMap<String, SignalCandidateGroupMembership> = HashMap::new();
        let mut group_for_url = HashMap::new();
        let group_for_rep: HashMap<_, _> = reps
            .iter()
            .map(|rep| {
                (
                    rep.url.as_str(),
                    key_groups
                        .group_id(&rep.result.signal_key)
                        .expect("grouped representative"),
                )
            })
            .collect();
        for candidate in above_threshold {
            let original_group = key_groups
                .group_id(&candidate.result.signal_key)
                .expect("grouped key");
            let representative = final_rep_for_url
                .get(candidate.url.as_str())
                .map(|rep| rep.url.as_str())
                .or(groups[original_group].representative.as_deref());
            let Some(rep) = representative else {
                group_for_url.insert(candidate.url.clone(), original_group.to_string());
                continue;
            };
            let group_id = group_for_rep[rep];
            group_for_url.insert(candidate.url.clone(), group_id.to_string());
            export_groups
                .entry(group_id.to_string())
                .or_insert_with(|| SignalCandidateGroupMembership {
                    group_id: group_id.to_string(),
                    urls: Vec::new(),
                    representative: Some(rep.to_string()),
                })
                .urls
                .push(candidate.url.clone());
        }
        reps.sort_by(|a, b| {
            b.result
                .signal_score
                .cmp(&a.result.signal_score)
                .then(a.result.source_tier.cmp(&b.result.source_tier))
                .then(a.url.cmp(&b.url))
        });
        Self {
            excluded_count,
            selected_urls: reps.iter().map(|candidate| candidate.url.clone()).collect(),
            folds,
            key_groups,
            groups,
            export_groups,
            group_for_url,
        }
    }

    pub fn membership_for_url(&self, url: &str) -> Option<&SignalCandidateGroupMembership> {
        self.group_for_url.get(url).and_then(|group| {
            self.export_groups
                .get(group)
                .or_else(|| self.groups.get(group))
        })
    }

    /// Raw keys and canonical aliases share the same above-threshold membership.
    pub fn membership_for_signal_key(&self, key: &str) -> Option<&SignalCandidateGroupMembership> {
        self.key_groups
            .group_id(key)
            .and_then(|group| self.groups.get(group))
    }
}

pub fn canonical_signal_key(signal_key: &str) -> String {
    let tokens: Vec<&str> = signal_key
        .split('-')
        .filter(|token| !token.is_empty())
        .collect();

    if let Some(actor) = primary_actor_token(&tokens) {
        if is_model_access_restriction_event(&tokens) {
            return format!("{actor}-frontier-model-access-restriction");
        }
    }

    signal_key.to_string()
}

pub fn is_signal_key_excluded(
    excluded: &HashSet<OverrideKey>,
    signal_key: &str,
    active_prompt_version: PromptVersion,
) -> bool {
    let cluster_key = canonical_signal_key(signal_key);
    excluded.iter().any(|override_key| {
        override_key.prompt_id == ACTIVE_PROMPT_ID
            && override_key.prompt_version == active_prompt_version
            && canonical_signal_key(&override_key.signal_key) == cluster_key
    })
}

fn primary_actor_token<'a>(tokens: &'a [&str]) -> Option<&'a str> {
    tokens
        .iter()
        .copied()
        .find(|token| !crate::signal_key_merge::is_actor_noise_token(token))
}

fn is_model_access_restriction_event(tokens: &[&str]) -> bool {
    let has_model_scope = tokens.iter().any(|token| {
        matches!(
            *token,
            "claude" | "fable" | "frontier" | "model" | "models" | "mythos" | "opus"
        )
    });
    let has_access_restriction = tokens.iter().any(|token| {
        matches!(
            *token,
            "access"
                | "bar"
                | "barred"
                | "bars"
                | "block"
                | "blocked"
                | "blocks"
                | "disable"
                | "disabled"
                | "disables"
                | "restrict"
                | "restricted"
                | "restriction"
                | "shutdown"
                | "suspend"
                | "suspended"
                | "suspends"
                | "suspension"
        )
    });
    let has_strong_access_action = tokens.iter().any(|token| {
        matches!(
            *token,
            "bar"
                | "barred"
                | "bars"
                | "block"
                | "blocked"
                | "blocks"
                | "disable"
                | "disabled"
                | "disables"
                | "restrict"
                | "restricted"
                | "restriction"
                | "shutdown"
                | "suspend"
                | "suspended"
                | "suspends"
                | "suspension"
        )
    });
    let has_policy_scope = tokens.iter().any(|token| {
        matches!(
            *token,
            "control"
                | "controls"
                | "directive"
                | "export"
                | "foreign"
                | "foreigners"
                | "government"
                | "license"
                | "licensing"
                | "national"
                | "nationals"
                | "order"
                | "ordered"
                | "orders"
                | "regulation"
                | "regulatory"
                | "security"
                | "users"
        )
    });
    let has_export_controls = tokens.iter().any(|token| matches!(*token, "export"))
        && tokens
            .iter()
            .any(|token| matches!(*token, "control" | "controls"));

    has_model_scope
        && (has_policy_scope || has_strong_access_action)
        && (has_access_restriction || has_export_controls)
}

/// Why `archive_final_selection` chose the list it did.
///
/// Mirrors the settled outcomes of [`compute_dialog_default`]:
/// `OnAllSettled` -> `SignalFiltered`, `OffEmpty` -> `FullCorpusNoCandidates`,
/// `OffDisabled` -> `FullCorpusSignalUnavailable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveSelectionSource {
    /// The settled signal-candidate selection narrowed the base corpus.
    SignalFiltered,
    /// Scoring produced results but none met the threshold/exclusions; the full base corpus is used.
    FullCorpusNoCandidates,
    /// No candidates were scored at all; the full base corpus is used.
    FullCorpusSignalUnavailable,
}

/// The exact ordered URL list the Archive would export right now, plus the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveFinalSelection {
    pub ordered_urls: Vec<String>,
    pub folds: ArchiveFoldReport,
    pub source: ArchiveSelectionSource,
}

/// Full-mode export membership pinned independently of signal availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullArchiveSelection {
    pub ordered_urls: Vec<String>,
    pub folds: ArchiveFoldReport,
}

pub fn compute_dialog_default(
    settled: u32,
    in_progress: u32,
    failed: u32,
    selection_size: usize,
) -> SignalCandidateDialogDefault {
    if settled == 0 && failed == 0 {
        return SignalCandidateDialogDefault::OffDisabled;
    }
    if in_progress > 0 {
        return SignalCandidateDialogDefault::OffPartial;
    }
    if selection_size == 0 {
        return SignalCandidateDialogDefault::OffEmpty;
    }
    SignalCandidateDialogDefault::OnAllSettled
}

#[cfg(test)]
mod tests {
    use super::*;
    use harvester_engine::llm::dto::{Confidence, SourceTier};

    fn sample_result(score: u8, key: &str, tier: SourceTier) -> SignalCandidateResult {
        SignalCandidateResult {
            signal_score: score,
            signal_key: key.into(),
            themes: vec!["t".into()],
            draft_gist: "x".repeat(120),
            source_tier: tier,
            confidence: Confidence::High,
            reasoning: "r".into(),
            input_tokens: 100,
            output_tokens: 10,
        }
    }

    fn cand(url: &str, score: u8, key: &str, tier: SourceTier) -> ScoredCandidate {
        ScoredCandidate {
            url: url.into(),
            content_hash: None,
            result: sample_result(score, key, tier),
        }
    }

    fn policy(threshold: u8, excluded: HashSet<OverrideKey>) -> SelectionPolicy {
        SelectionPolicy {
            threshold,
            active_prompt_version: 1,
            excluded,
        }
    }

    fn hashed(mut candidate: ScoredCandidate, hash: &str) -> ScoredCandidate {
        candidate.content_hash = Some(hash.into());
        candidate
    }

    #[test]
    fn identical_content_elects_by_tier_score_url_before_same_event_grouping() {
        let input = vec![
            hashed(cand("tier2", 99, "other-slug", SourceTier::Tier2), "shared"),
            hashed(cand("z", 90, "unrelated-slug", SourceTier::Tier1), "shared"),
            hashed(cand("a", 90, "chosen-slug", SourceTier::Tier1), "shared"),
            hashed(
                cand("lower", 80, "fourth-slug", SourceTier::Tier1),
                "shared",
            ),
            hashed(cand("below", 40, "fifth-slug", SourceTier::Tier1), "shared"),
        ];
        let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(selection.selected_urls, vec!["a"]);
        let members = &selection.folds[&archive_url_key("a")];
        assert_eq!(
            members.iter().map(|m| m.url.as_str()).collect::<Vec<_>>(),
            vec!["z", "lower", "tier2"]
        );
        assert!(members
            .iter()
            .all(|m| m.reason == ArchiveFoldReason::IdenticalContent));
        assert_eq!(members[0].signal_key.as_deref(), Some("unrelated-slug"));
        for url in ["a", "z", "lower", "tier2"] {
            let membership = selection.membership_for_url(url).unwrap();
            assert_eq!(membership.representative.as_deref(), Some("a"));
            assert_eq!(membership.urls.len(), 4);
        }
        assert!(selection.membership_for_url("below").is_none());
        for shift in 0..input.len() {
            let mut permuted = input.clone();
            permuted.rotate_left(shift);
            assert_eq!(
                selection,
                SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
            );
            permuted.reverse();
            assert_eq!(
                selection,
                SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
            );
        }
    }

    #[test]
    fn unknown_content_hashes_never_fold() {
        let input = vec![
            cand("a", 90, "first", SourceTier::Tier1),
            cand("b", 80, "second", SourceTier::Tier1),
            hashed(cand("c", 70, "third", SourceTier::Tier1), ""),
            hashed(cand("d", 60, "fourth", SourceTier::Tier1), ""),
        ];
        let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(selection.selected_urls, vec!["a", "b", "c", "d"]);
        assert!(selection.folds.is_empty());
    }

    #[test]
    fn content_fold_does_not_pull_the_twins_other_same_event_members_into_its_group() {
        let input = vec![
            hashed(cand("a", 90, "first", SourceTier::Tier1), "shared"),
            hashed(cand("b", 85, "second", SourceTier::Tier2), "shared"),
            hashed(cand("c", 80, "second", SourceTier::Tier2), "unique"),
        ];
        let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(selection.selected_urls, vec!["a", "c"]);
        assert_eq!(selection.folds.len(), 1);
        assert_eq!(selection.folds[&archive_url_key("a")][0].url, "b");
        assert_eq!(
            selection.folds[&archive_url_key("a")][0].reason,
            ArchiveFoldReason::IdenticalContent
        );
        assert_eq!(
            selection
                .membership_for_url("b")
                .unwrap()
                .representative
                .as_deref(),
            Some("a")
        );
        assert_eq!(selection.membership_for_url("c").unwrap().urls, vec!["c"]);
        let key_membership = selection.membership_for_signal_key("second").unwrap();
        assert_eq!(key_membership.urls, vec!["b", "c"]);
        assert_eq!(key_membership.representative.as_deref(), Some("c"));
        let mut permuted = input.clone();
        permuted.reverse();
        assert_eq!(
            selection,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
    }

    #[test]
    fn empty_clean_text_hash_never_folds() {
        let empty_hash = harvester_engine::llm::replay::content_hash("");
        let input = vec![
            hashed(cand("a", 90, "first", SourceTier::Tier1), &empty_hash),
            hashed(cand("b", 80, "second", SourceTier::Tier1), &empty_hash),
        ];
        let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(selection.selected_urls, vec!["a", "b"]);
        assert!(selection.folds.is_empty());
    }

    #[test]
    fn excluded_identical_twin_does_not_remove_surviving_copy() {
        let input = vec![
            hashed(cand("a", 90, "excluded", SourceTier::Tier1), "shared"),
            hashed(cand("b", 80, "survivor", SourceTier::Tier2), "shared"),
        ];
        let excluded = HashSet::from([OverrideKey {
            signal_key: "excluded".into(),
            prompt_id: ACTIVE_PROMPT_ID.into(),
            prompt_version: 1,
        }]);
        let selection = SignalCandidateSelection::compute(&input, policy(60, excluded));
        assert_eq!(selection.selected_urls, vec!["b"]);
        assert!(selection.folds.is_empty());
    }

    #[test]
    fn identical_followers_follow_same_event_member_with_original_reason_and_election_order() {
        let input = vec![
            cand("rep", 80, "vistra-loan-nuclear-uprates", SourceTier::Tier1),
            hashed(
                cand(
                    "member",
                    95,
                    "doe-loan-vistra-nuclear-fleet-uprates",
                    SourceTier::Tier2,
                ),
                "shared",
            ),
            hashed(
                cand("twin", 90, "completely-different-slug", SourceTier::Tier2),
                "shared",
            ),
            cand(
                "event",
                85,
                "vistra-financing-nuclear-uprates",
                SourceTier::Tier2,
            ),
        ];
        let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(selection.selected_urls, vec!["rep"]);
        let members = &selection.folds[&archive_url_key("rep")];
        assert_eq!(
            members
                .iter()
                .map(|m| (m.url.as_str(), m.reason))
                .collect::<Vec<_>>(),
            vec![
                ("member", ArchiveFoldReason::SameEvent),
                ("twin", ArchiveFoldReason::IdenticalContent),
                ("event", ArchiveFoldReason::SameEvent),
            ]
        );
        assert_eq!(
            selection
                .membership_for_url("twin")
                .unwrap()
                .representative
                .as_deref(),
            Some("rep")
        );
        for shift in 0..input.len() {
            let mut permuted = input.clone();
            permuted.rotate_left(shift);
            permuted.reverse();
            assert_eq!(
                selection,
                SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
            );
        }
    }

    #[test]
    fn override_fingerprint_is_unchanged_for_the_same_set() {
        let keys = [
            ("z-last", "ArticleSignalCandidate", 1),
            ("a-first", "ArticleSignalCandidate", 256),
            ("a-first", "ArticleSignalCandidate", 1),
            ("a-first", "OtherPrompt", 2),
        ]
        .map(|(signal_key, prompt_id, prompt_version)| OverrideKey {
            signal_key: signal_key.into(),
            prompt_id: prompt_id.into(),
            prompt_version,
        });
        let mut exclusions = SignalExclusions::default();
        exclusions.set_excluded(keys.iter().cloned().collect());
        let expected = "108c81148d8c5645efec81512b167edd9aac03c9bb8803569660073f807775d5";
        assert_eq!(exclusions.override_fingerprint(), expected);
        exclusions.set_excluded(keys.into_iter().rev().collect());
        assert_eq!(exclusions.override_fingerprint(), expected);
    }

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

    #[test]
    fn threshold_filters_low_scores() {
        let input = vec![
            cand("a", 80, "k1", SourceTier::Tier1),
            cand("b", 40, "k2", SourceTier::Tier1),
        ];
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(sel.selected_urls, vec!["a"]);
    }

    #[test]
    fn merged_keys_elect_by_tier_score_url_and_exclusions_promote_only_named_articles() {
        let keys = [
            "vistra-4b-loan-nuclear-plant-upgrades",
            "doe-loan-vistra-nuclear-fleet-uprates",
            "us-lend-vistra-nuclear-output",
        ];
        let input = vec![
            cand("tier2", 99, keys[0], SourceTier::Tier2),
            cand("z", 90, keys[1], SourceTier::Tier1),
            cand("a", 90, keys[2], SourceTier::Tier1),
            cand("lower", 80, keys[1], SourceTier::Tier1),
            cand("below", 40, keys[0], SourceTier::Tier1),
        ];
        let original = SignalCandidateSelection::compute(&input, policy(60, HashSet::new()));
        assert_eq!(original.selected_urls, vec!["a"]);
        let members = &original.folds[&archive_url_key("a")];
        assert_eq!(
            members
                .iter()
                .map(|member| member.url.as_str())
                .collect::<Vec<_>>(),
            vec!["z", "lower", "tier2"]
        );
        assert_eq!(members[2].signal_key.as_deref(), Some(keys[0]));
        assert!(members
            .iter()
            .all(|member| member.reason == ArchiveFoldReason::SameEvent));
        assert!(original.membership_for_url("below").is_none());
        let mut excluded = HashSet::new();
        for (key, expected) in [
            (keys[2], vec!["z"]),
            (keys[1], vec!["tier2"]),
            (keys[0], vec![]),
        ] {
            excluded.insert(OverrideKey {
                signal_key: key.into(),
                prompt_id: ACTIVE_PROMPT_ID.into(),
                prompt_version: 1,
            });
            let selection = SignalCandidateSelection::compute(&input, policy(60, excluded.clone()));
            assert_eq!(selection.selected_urls, expected);
            assert_eq!(
                selection.membership_for_signal_key(key).unwrap().group_id,
                original.membership_for_signal_key(key).unwrap().group_id
            );
            assert_eq!(
                selection.membership_for_signal_key(key).unwrap().urls.len(),
                4
            );
            let reversed: Vec<_> = input.iter().rev().cloned().collect();
            assert_eq!(
                selection,
                SignalCandidateSelection::compute(&reversed, policy(60, excluded.clone()))
            );
            assert!(selection.folds.values().flatten().all(|member| !excluded
                .iter()
                .any(|key| Some(&key.signal_key) == member.signal_key.as_ref())));
            if expected.is_empty() {
                assert!(selection.folds.is_empty());
                assert!(selection
                    .membership_for_signal_key(key)
                    .unwrap()
                    .representative
                    .is_none());
            }
        }
    }

    #[test]
    fn dedup_by_signal_key_keeps_best_tier_then_score() {
        let input = vec![
            cand("a", 80, "same-key", SourceTier::Tier2),
            cand("b", 70, "same-key", SourceTier::Tier1),
            cand("c", 90, "same-key", SourceTier::Tier3),
        ];
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(
            sel.selected_urls,
            vec!["b"],
            "Tier1 representative wins over Tier2/Tier3"
        );
    }

    #[test]
    fn dedup_by_canonical_model_access_restriction_key() {
        let input = vec![
            cand(
                "a",
                92,
                "anthropic-model-access-suspension-foreign-national-order",
                SourceTier::Tier2,
            ),
            cand(
                "b",
                86,
                "anthropic-disables-fable-mythos-export-controls",
                SourceTier::Tier2,
            ),
            cand(
                "c",
                84,
                "anthropic-disable-advanced-models-foreign-access",
                SourceTier::Tier1,
            ),
            cand(
                "d",
                73,
                "anthropic-blocks-claude-fable-mythos-access",
                SourceTier::Tier3,
            ),
        ];

        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));

        assert_eq!(sel.selected_urls, vec!["c"]);
        assert_eq!(
            sel.membership_for_signal_key("anthropic-export-controls-mythos-fable")
                .unwrap()
                .urls
                .len(),
            4
        );
    }

    #[test]
    fn canonical_model_access_restriction_exclusion_removes_cluster() {
        let input = vec![
            cand(
                "a",
                92,
                "anthropic-model-access-suspension-foreign-national-order",
                SourceTier::Tier2,
            ),
            cand(
                "b",
                86,
                "anthropic-disables-fable-mythos-export-controls",
                SourceTier::Tier2,
            ),
        ];
        let mut excluded = HashSet::new();
        excluded.insert(OverrideKey {
            signal_key: "anthropic-export-controls-mythos-fable".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        });

        let sel = SignalCandidateSelection::compute(&input, policy(60, excluded));

        assert!(sel.selected_urls.is_empty());
    }

    #[test]
    fn model_release_key_does_not_cluster_with_access_restriction() {
        let input = vec![
            cand(
                "a",
                86,
                "anthropic-disables-fable-mythos-export-controls",
                SourceTier::Tier2,
            ),
            cand(
                "b",
                85,
                "anthropic-claude-fable-5-launch-pricing",
                SourceTier::Tier2,
            ),
        ];

        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));

        assert_eq!(sel.selected_urls.len(), 2);
    }

    #[test]
    fn dedup_tie_breaks_within_same_tier_by_score_then_url() {
        let input = vec![
            cand("z", 80, "same-key", SourceTier::Tier1),
            cand("a", 80, "same-key", SourceTier::Tier1),
            cand("m", 70, "same-key", SourceTier::Tier1),
        ];
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(sel.selected_urls, vec!["a"]);
    }

    #[test]
    fn manual_exclusion_removes_cluster() {
        let input = vec![
            cand("a", 90, "drop-this-cluster", SourceTier::Tier1),
            cand("b", 80, "keep-this-cluster", SourceTier::Tier2),
        ];
        let mut excluded = HashSet::new();
        excluded.insert(OverrideKey {
            signal_key: "drop-this-cluster".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        });
        let sel = SignalCandidateSelection::compute(&input, policy(60, excluded));
        assert_eq!(sel.selected_urls, vec!["b"]);
    }

    #[test]
    fn stale_manual_exclusion_version_does_not_remove_current_cluster() {
        let input = vec![cand("a", 90, "same-cluster", SourceTier::Tier1)];
        let mut excluded = HashSet::new();
        excluded.insert(OverrideKey {
            signal_key: "same-cluster".into(),
            prompt_id: "ArticleSignalCandidate".into(),
            prompt_version: 1,
        });
        let sel = SignalCandidateSelection::compute(
            &input,
            SelectionPolicy {
                threshold: 60,
                active_prompt_version: 2,
                excluded,
            },
        );
        assert_eq!(sel.selected_urls, vec!["a"]);
    }

    #[test]
    fn final_sort_is_score_desc_tier_asc_url() {
        let input = vec![
            cand("z", 80, "k1", SourceTier::Tier2),
            cand("a", 80, "k2", SourceTier::Tier1),
            cand("m", 90, "k3", SourceTier::Tier3),
        ];
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(sel.selected_urls, vec!["m", "a", "z"]);
    }

    #[test]
    fn cluster_counts_reported_for_dupes_column() {
        let input = vec![
            cand("a", 90, "shared", SourceTier::Tier1),
            cand("b", 80, "shared", SourceTier::Tier2),
            cand("c", 70, "shared", SourceTier::Tier3),
            cand("d", 60, "solo", SourceTier::Tier1),
        ];
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(sel.membership_for_url("a").unwrap().urls.len(), 3);
        assert_eq!(sel.membership_for_url("d").unwrap().urls.len(), 1);
        assert_eq!(
            sel.membership_for_url("b")
                .unwrap()
                .representative
                .as_deref(),
            Some("a")
        );
        assert_eq!(
            sel.membership_for_signal_key("shared"),
            sel.membership_for_url("c")
        );
        assert_eq!(sel.membership_for_url("a").unwrap().group_id, "shared");
        assert!(sel.membership_for_signal_key("unknown").is_none());
        assert!(sel.membership_for_url("unknown").is_none());
    }

    #[test]
    fn fold_membership_keeps_raw_keys_in_election_order_under_input_permutation() {
        let input = vec![
            cand(
                "z",
                90,
                "anthropic-model-access-suspension-foreign-national-order",
                SourceTier::Tier2,
            ),
            cand(
                "b",
                80,
                "anthropic-disables-fable-mythos-export-controls",
                SourceTier::Tier1,
            ),
            cand(
                "a",
                80,
                "anthropic-disables-fable-mythos-export-controls",
                SourceTier::Tier1,
            ),
            cand(
                "c",
                70,
                "anthropic-disable-advanced-models-foreign-access",
                SourceTier::Tier1,
            ),
            cand("below", 30, "another-key", SourceTier::Tier1),
        ];
        let expected = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(expected.selected_urls, vec!["a"]);
        let members = &expected.folds[&archive_url_key("a")];
        assert_eq!(
            members
                .iter()
                .map(|member| member.url.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "c", "z"]
        );
        assert_eq!(
            members[1].signal_key.as_deref(),
            Some("anthropic-disable-advanced-models-foreign-access")
        );
        assert!(members
            .iter()
            .all(|member| member.reason == ArchiveFoldReason::SameEvent));
        assert!(expected.membership_for_url("below").is_none());
        for shift in 0..input.len() {
            let mut permuted = input.clone();
            permuted.rotate_left(shift);
            assert_eq!(
                expected,
                SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
            );
            permuted.reverse();
            assert_eq!(
                expected,
                SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
            );
        }
    }

    #[test]
    fn excluded_exact_key_group_has_membership_but_no_representative_or_folds() {
        let input = vec![
            cand("a", 90, "shared", SourceTier::Tier1),
            cand("b", 80, "shared", SourceTier::Tier2),
        ];
        let excluded = [OverrideKey {
            signal_key: "shared".into(),
            prompt_id: ACTIVE_PROMPT_ID.into(),
            prompt_version: 1,
        }]
        .into_iter()
        .collect();
        let selection = SignalCandidateSelection::compute(&input, policy(60, excluded));
        assert!(selection.selected_urls.is_empty());
        assert!(selection.folds.is_empty());
        let membership = selection.membership_for_signal_key("shared").unwrap();
        assert_eq!(membership.urls, vec!["a", "b"]);
        assert_eq!(membership.representative, None);
    }

    #[test]
    fn dialog_default_zero_settled_zero_failed_is_off_disabled() {
        assert_eq!(
            compute_dialog_default(0, 0, 0, 0),
            SignalCandidateDialogDefault::OffDisabled
        );
    }

    #[test]
    fn dialog_default_scoring_in_progress_is_off_partial() {
        assert_eq!(
            compute_dialog_default(2, 1, 0, 2),
            SignalCandidateDialogDefault::OffPartial
        );
    }

    #[test]
    fn dialog_default_settled_but_empty_selection_is_off_empty() {
        assert_eq!(
            compute_dialog_default(5, 0, 0, 0),
            SignalCandidateDialogDefault::OffEmpty
        );
    }

    #[test]
    fn dialog_default_all_settled_with_selection_is_on_all_settled() {
        assert_eq!(
            compute_dialog_default(5, 0, 0, 3),
            SignalCandidateDialogDefault::OnAllSettled
        );
    }

    #[test]
    fn selection_keeps_all_clusters_without_cap() {
        // 30 distinct above-threshold clusters — more than the old cap of 25.
        let input: Vec<ScoredCandidate> = (0..30)
            .map(|i| {
                cand(
                    &format!("https://example.com/{i}"),
                    90,
                    &format!("key-{i}"),
                    SourceTier::Tier1,
                )
            })
            .collect();
        let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
        assert_eq!(
            sel.selected_urls.len(),
            30,
            "no cap: every distinct above-threshold cluster is selected"
        );
    }
}
