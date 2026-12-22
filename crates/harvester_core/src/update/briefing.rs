use super::morning;
use super::summary_cache_support::log_summary_cache_run_summary;
use crate::morning_archive::BriefingCheckpoint;
use crate::{AppState, Effect};
use engine_logging::{engine_info, engine_warn};
use std::path::Path;

pub(super) fn handle_checkpoint_loaded(
    state: &mut AppState,
    checkpoint: BriefingCheckpoint,
    valid: bool,
) -> Vec<Effect> {
    let parsed = checkpoint.since_utc.as_deref().and_then(|s| {
        match chrono::DateTime::parse_from_rfc3339(s) {
            Ok(dt) => Some(dt.with_timezone(&chrono::Utc)),
            Err(e) => {
                engine_warn!(
                    "[briefing-checkpoint] file contained invalid RFC3339: {}",
                    e
                );
                None
            }
        }
    });
    let mut effects = if valid && (checkpoint.since_utc.is_none() || parsed.is_some()) {
        super::signal_candidate::checkpoint_loaded(
            state,
            crate::ExclusionWindow { since_utc: parsed },
        )
    } else {
        vec![]
    };
    if state.morning_archive.is_some() {
        effects.extend(morning::checkpoint_loaded(state, checkpoint));
        return effects;
    }
    state.restored_checkpoint_ready = true;
    state.set_briefing_since_utc(parsed);
    state.set_briefing_portfolio(checkpoint.portfolio);
    state.clear_briefing_checkpoint_save_tracking();
    effects
}

pub(super) fn handle_checkpoint_load_failed(state: &mut AppState, reason: &str) -> Vec<Effect> {
    if state.morning_archive.is_some() {
        morning::checkpoint_load_failed(state, reason);
        return Vec::new();
    }
    handle_checkpoint_loaded(state, BriefingCheckpoint::default(), false)
}

pub(super) fn handle_malformed_checkpoint(
    state: &mut AppState,
    recovered_since_utc: Option<String>,
    position: &str,
) -> Vec<Effect> {
    if state.morning_archive.is_some() {
        return handle_checkpoint_load_failed(
            state,
            &format!("malformed .briefing_checkpoint.ron at {position}"),
        );
    }
    let effects = handle_checkpoint_loaded(
        state,
        BriefingCheckpoint {
            since_utc: recovered_since_utc,
            ..Default::default()
        },
        false,
    );
    let date_notice = if state.briefing_since_utc().is_some() {
        "The desktop uses its start date."
    } else {
        "The desktop could not recover its start date."
    };
    state.set_briefing_checkpoint_notice(format!(
        "The checkpoint file .briefing_checkpoint.ron is damaged (at {position}). \
         {date_notice} The morning run stops until the file is repaired. \
         The next checkpoint change keeps the damaged file as \
         .briefing_checkpoint.unreadable-<stamp>.ron and starts the morning record anew."
    ));
    effects
}

pub(super) fn handle_checkpoint_save_succeeded(
    state: &mut AppState,
    save_id: u64,
    write_sequence: u64,
    kept_copy: Option<&Path>,
) -> Vec<Effect> {
    let effects = super::signal_candidate::desktop_saved(state, save_id, write_sequence);
    if let Some(path) = kept_copy {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        state.set_briefing_checkpoint_notice(format!(
            "Checkpoint saved. The damaged file was kept as {name}."
        ));
    }
    if !state.finish_briefing_checkpoint_save_success(save_id) {
        return effects;
    }
    engine_info!("[briefing-checkpoint] save succeeded save_id={}", save_id);
    if kept_copy.is_some() {
        state.set_briefing_portfolio(Default::default());
    }
    state.mark_dirty();
    effects
}

pub(super) fn handle_checkpoint_save_failed(
    state: &mut AppState,
    save_id: u64,
    reason: String,
) -> Vec<Effect> {
    state.exclusion_reference.pending.remove(&save_id);
    if !state.finish_briefing_checkpoint_save_failure(save_id, &reason) {
        return vec![];
    }
    engine_warn!(
        "[briefing-checkpoint] save failed save_id={} reason={}; reverted in-memory checkpoint",
        save_id,
        reason
    );
    state.mark_dirty();
    vec![]
}

pub(super) fn handle_checkpoint_set(state: &mut AppState, since: Option<String>) -> Vec<Effect> {
    let parsed = since
        .as_deref()
        .and_then(|s| match chrono::DateTime::parse_from_rfc3339(s) {
            Ok(dt) => Some(dt.with_timezone(&chrono::Utc)),
            Err(_) => {
                engine_warn!("[briefing-checkpoint] ignoring invalid timestamp: {}", s);
                None
            }
        });
    // If caller passed Some(bad string), treat as no-op
    if since.is_some() && parsed.is_none() {
        return vec![];
    }
    let save_id = state.begin_briefing_checkpoint_save(parsed, false);
    state.mark_dirty();
    vec![Effect::SaveBriefingCheckpoint {
        save_id,
        since_utc: parsed,
    }]
}

pub(super) fn settle_summaries(state: &mut AppState, effects: &mut Vec<Effect>) {
    if state.briefing().pending_count() > 0 || state.briefing().in_progress_count() > 0 {
        return;
    }
    if state.briefing().completed_summary_count() == 0 {
        state
            .briefing_mut()
            .fail("all article summaries failed".to_string());
    } else {
        state.briefing_mut().complete_without_briefing();
    }
    state.mark_dirty();
    log_summary_cache_run_summary(state);
    effects.push(Effect::FlushResults);
}
