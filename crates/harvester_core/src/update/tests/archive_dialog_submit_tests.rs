//! The archive dialog: opening it, submitting it, and what is exported.

use super::*;

mod annotations;
mod exported_articles;
mod opening;
mod submitted_options;

/// Submits the dialog without summaries and without moving the checkpoint.
fn submit_archive(
    state: AppState,
    request_id: u64,
    submitted_at: chrono::DateTime<chrono::Utc>,
    use_signal_candidates: bool,
) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".to_string(),
            set_checkpoint: false,
            submitted_at,
            use_summaries: false,
            use_signal_candidates,
        },
    )
}
