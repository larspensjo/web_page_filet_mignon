//! Manual exclusions: their keys, the checkpoint window they belong to, and which ones apply.

use std::collections::{HashMap, HashSet};

use harvester_engine::llm::prompt::PromptVersion;
use serde::{Deserialize, Serialize};

use super::signal_key::canonical_signal_key;
use crate::cache_utils::hex_digest;

pub(super) const ACTIVE_PROMPT_ID: &str = "ArticleSignalCandidate";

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

/// Exclusions made for the current scoring prompt; older ones no longer apply.
pub(super) fn active_exclusions(
    excluded: &HashSet<OverrideKey>,
    active_prompt_version: PromptVersion,
) -> impl Iterator<Item = &OverrideKey> {
    excluded.iter().filter(move |key| {
        key.prompt_id == ACTIVE_PROMPT_ID && key.prompt_version == active_prompt_version
    })
}

pub fn is_signal_key_excluded(
    excluded: &HashSet<OverrideKey>,
    signal_key: &str,
    active_prompt_version: PromptVersion,
) -> bool {
    let cluster_key = canonical_signal_key(signal_key);
    active_exclusions(excluded, active_prompt_version)
        .any(|override_key| canonical_signal_key(&override_key.signal_key) == cluster_key)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
