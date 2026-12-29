//! Which scored articles are picked, and which are folded into another article.

use std::collections::{HashMap, HashSet};

use harvester_engine::llm::dto::SignalCandidateResult;
use harvester_engine::llm::prompt::PromptVersion;
use harvester_engine::llm::EMPTY_CLEAN_TEXT_HASH;
use harvester_engine::{
    archive_url_key, ArchiveFoldReason, ArchiveFoldReport, ArchiveFoldedArticle,
};

use super::exclusions::{active_exclusions, OverrideKey};
use super::signal_key::canonical_signal_key;
use crate::signal_key_merge::{group_signal_keys, SignalKeyGroups};

pub const DEFAULT_SELECTION_THRESHOLD: u8 = 60;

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
        let excluded_keys: HashSet<_> =
            active_exclusions(&policy.excluded, policy.active_prompt_version)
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

#[cfg(test)]
mod tests;
