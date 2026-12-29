//! What the archive dialog offers and the article lists an export can use.

use harvester_engine::ArchiveFoldReport;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalCandidateDialogDefault {
    OnAllSettled,
    OffPartial,
    OffDisabled,
    OffEmpty,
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
}
