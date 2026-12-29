//! Scoring articles as signal candidates and picking them for the brief.

mod archive_choice;
mod exclusions;
mod selection;
mod session;
mod signal_key;
#[cfg(test)]
mod test_support;

pub(crate) use archive_choice::ArchiveDialogCounts;
pub use archive_choice::{
    compute_dialog_default, ArchiveFinalSelection, ArchiveSelectionSource, FullArchiveSelection,
    SignalCandidateArchiveSelection, SignalCandidateDialogDefault,
};
pub(crate) use exclusions::ExclusionReference;
pub use exclusions::{
    end_for_checkpoint, is_signal_key_excluded, ExclusionWindow, OverrideKey, SignalExclusions,
    SignalOverride,
};
pub(crate) use selection::foldable_content_hash;
pub use selection::{
    ScoredCandidate, SelectionPolicy, SignalCandidateGroupMembership, SignalCandidateSelection,
    DEFAULT_SELECTION_THRESHOLD,
};
pub use session::{
    ScoringFailureClass, SignalCandidateObservationCounts, SignalCandidateSession,
    SignalCandidateState,
};
pub use signal_key::canonical_signal_key;
